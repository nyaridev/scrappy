//! Multiply: matrices times matrices, which is nearly all the model does, on one core. The compiler turns these loops
//! into the processor's wide instructions; on x86 there's a second copy for the ones every PC has had since about 2015.

// ── Constants ─────────────────────────────
/// Columns worked out together, and rows: as many as fit in the processor's registers.
const LANES: usize = 16;
const ROWS: usize = 4;

// ── Types ─────────────────────────────────
/// The matrix on the right, kept as strips of `LANES` columns, the last filled up with zeros.
pub struct Panels {
    rows: usize,
    columns: usize,
    strips: Vec<[f32; LANES]>,
}

// ── Private helpers ───────────────────────
#[inline(always)]
fn step<const FUSED: bool>(sum: f32, a: f32, b: f32) -> f32 {
    if FUSED { a.mul_add(b, sum) } else { sum + a * b }
}

/// `N` rows of the left matrix times one strip.
#[inline(always)]
fn strip<const FUSED: bool, const N: usize>(left: [&[f32]; N], strip: &[[f32; LANES]]) -> [[f32; LANES]; N] {
    let mut sums = [[0.0; LANES]; N];
    for (at, right) in strip.iter().enumerate() {
        for row in 0..N {
            let value = left[row][at];
            for lane in 0..LANES {
                sums[row][lane] = step::<FUSED>(sums[row][lane], value, right[lane]);
            }
        }
    }
    sums
}

#[inline(always)]
fn rows<const FUSED: bool, const N: usize>(left: &[f32], right: &Panels, out: &mut [f32]) {
    let left: [&[f32]; N] = std::array::from_fn(|row| &left[row * right.rows..][..right.rows]);
    for (index, panel) in right.strips.chunks_exact(right.rows).enumerate() {
        let from = index * LANES;
        let width = LANES.min(right.columns - from);
        for (row, sums) in strip::<FUSED, N>(left, panel).iter().enumerate() {
            out[row * right.columns + from..][..width].copy_from_slice(&sums[..width]);
        }
    }
}

#[inline(always)]
fn all<const FUSED: bool>(left: &[f32], right: &Panels, out: &mut [f32]) {
    let mut lefts = left.chunks_exact(right.rows * ROWS);
    let mut outs = out.chunks_exact_mut(right.columns * ROWS);
    for (left, out) in lefts.by_ref().zip(outs.by_ref()) {
        rows::<FUSED, ROWS>(left, right, out);
    }
    let (left, out) = (lefts.remainder(), outs.into_remainder());
    for (left, out) in left.chunks_exact(right.rows).zip(out.chunks_exact_mut(right.columns)) {
        rows::<FUSED, 1>(left, right, out);
    }
}

/// e to each value, for values up to 0; good to about 1e-6 of it.
#[inline(always)]
fn exp_all<const FUSED: bool>(values: &mut [f32]) {
    for value in values {
        let x = value.max(-87.0);
        let whole = (x * std::f32::consts::LOG2_E - 0.5) as i32;
        // What's left of it, in two steps so nothing is lost to rounding.
        let rest = x - whole as f32 * 0.693_359_4 + whole as f32 * 2.121_944_4e-4;
        let mut sum = 1.0 / 720.0;
        for part in [1.0 / 120.0, 1.0 / 24.0, 1.0 / 6.0, 0.5, 1.0, 1.0] {
            sum = step::<FUSED>(part, sum, rest);
        }
        *value = sum * f32::from_bits(((whole + 127) as u32) << 23);
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
fn all_wide(left: &[f32], right: &Panels, out: &mut [f32]) {
    all::<true>(left, right, out);
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
fn exp_wide(values: &mut [f32]) {
    exp_all::<true>(values);
}

/// Whether the wide copies run here.
#[cfg(target_arch = "x86_64")]
fn wide() -> bool {
    is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma")
}

// ── Public API ────────────────────────────
impl Panels {
    /// The matrix of `rows` × `columns` whose values `value(row, column)` gives.
    pub fn new(rows: usize, columns: usize, value: impl Fn(usize, usize) -> f32) -> Panels {
        let mut strips = Vec::with_capacity(rows * columns.div_ceil(LANES));
        for from in (0..columns).step_by(LANES) {
            let lane = |row: usize, lane: usize| if from + lane < columns { value(row, from + lane) } else { 0.0 };
            strips.extend((0..rows).map(|row| std::array::from_fn(|at| lane(row, at))));
        }
        Panels { rows, columns, strips }
    }
}

/// `left`, row after row, times `right`.
pub fn multiply(left: &[f32], right: &Panels) -> Vec<f32> {
    let mut out = vec![0.0; left.len() / right.rows * right.columns];
    #[cfg(target_arch = "x86_64")]
    if wide() {
        // SAFETY: the processor has what it was built for.
        unsafe { all_wide(left, right, &mut out) };
        return out;
    }
    all::<{ cfg!(target_arch = "aarch64") }>(left, right, &mut out);
    out
}

/// e to each value; they're all 0 or less.
pub fn exp(values: &mut [f32]) {
    #[cfg(target_arch = "x86_64")]
    if wide() {
        // SAFETY: the processor has what it was built for.
        return unsafe { exp_wide(values) };
    }
    exp_all::<{ cfg!(target_arch = "aarch64") }>(values);
}

#[cfg(test)]
mod tests {
    use super::{Panels, all, exp, exp_all, multiply};

    #[test]
    fn multiplies_any_size_the_same_on_every_processor() {
        for (rows, inner, columns) in [(1, 1, 1), (5, 3, 17), (4, 20, 16), (9, 7, 33)] {
            let left: Vec<f32> = (0..rows * inner).map(|at| (at % 11) as f32 - 5.0).collect();
            let value = |row: usize, column: usize| ((row * 7 + column * 3) % 13) as f32 - 6.0;
            let right = Panels::new(inner, columns, value);
            let sum =
                |at: usize| (0..inner).map(|i| left[at / columns * inner + i] * value(i, at % columns)).sum::<f32>();
            let plain: Vec<f32> = (0..rows * columns).map(sum).collect();
            assert_eq!(multiply(&left, &right), plain);
            let mut narrow = vec![0.0; rows * columns];
            all::<false>(&left, &right, &mut narrow);
            assert_eq!(narrow, plain);
        }
    }

    #[test]
    fn exp_is_close() {
        let values: Vec<f32> = (0..=870).map(|at| at as f32 / -10.0).collect();
        let (mut wide, mut narrow) = (values.clone(), values.clone());
        exp(&mut wide);
        exp_all::<false>(&mut narrow);
        for ((x, wide), narrow) in values.iter().zip(wide).zip(narrow) {
            let right = x.exp();
            assert!((wide - right).abs() <= right * 3e-6 && (narrow - right).abs() <= right * 3e-6, "{x}: {wide}");
        }
        let mut far = [-1000.0, f32::MIN];
        exp(&mut far);
        assert!(far.iter().all(|value| (0.0..1e-37).contains(value)));
    }
}

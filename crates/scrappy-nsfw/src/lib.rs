//! Scrappy-nsfw: says how likely a picture is NSFW, with Marqo's model (ADR-0046): a vision transformer that cuts the
//! picture into 24 × 24 patches and compares each with all the others, twelve times over. `pack.py` made `model.bin`.
//! A crate of its own, as it has to be built for speed and the rest of Scrappy is built for size.

mod multiply;

// ── Imports ───────────────────────────────
use multiply::{Panels, exp, multiply};

// ── Constants ─────────────────────────────
/// The picture's side, in pixels.
pub const SIDE: usize = 384;
/// Bytes of a picture: rows from the top, each pixel red, green and blue.
pub const BYTES: usize = SIDE * SIDE * 3;

const MODEL: &[u8] = include_bytes!("../model.bin");
const PATCH: usize = 16;
const ACROSS: usize = SIDE / PATCH;
const PATCH_VALUES: usize = PATCH * PATCH * 3;
/// Every patch, and the one before them that gathers the answer.
const TOKENS: usize = ACROSS * ACROSS + 1;
const WIDTH: usize = 192;
const HEADS: usize = 3;
const HEAD: usize = WIDTH / HEADS;
const BLOCKS: usize = 12;
const HIDDEN: usize = WIDTH * 4;
/// The table of GELU: from `-GELU_END` to `GELU_END`, this many steps to 1.
const GELU_END: f32 = 8.0;
const GELU_STEPS: f32 = 1000.0;

// ── Types ─────────────────────────────────
/// Reads the packed model from its start to its end.
struct Reader(&'static [u8]);

struct Layer {
    weight: Panels,
    bias: Vec<f32>,
}

struct Norm {
    weight: Vec<f32>,
    bias: Vec<f32>,
}

struct Block {
    before_attention: Norm,
    /// What each token asks, answers to and says.
    ask: Layer,
    gather: Layer,
    before_hidden: Norm,
    into_hidden: Layer,
    out_of_hidden: Layer,
}

/// The model, ready to look at pictures: about 25 MB of memory while it's kept.
pub struct Model {
    patches: Layer,
    first: Vec<f32>,
    places: Vec<f32>,
    blocks: Vec<Block>,
    norm: Norm,
    answer: Layer,
    gelu: Vec<f32>,
}

// ── Private helpers ───────────────────────
impl Reader {
    fn take(&mut self, bytes: usize) -> &'static [u8] {
        let (taken, rest) = self.0.split_at(bytes);
        self.0 = rest;
        taken
    }

    fn values(&mut self, count: usize) -> Vec<f32> {
        let (values, _) = self.take(count * 4).as_chunks::<4>();
        values.iter().map(|bytes| f32::from_le_bytes(*bytes)).collect()
    }

    /// A matrix, row after row: a scale for each row, then whole numbers.
    fn matrix(&mut self, rows: usize, columns: usize) -> Vec<f32> {
        let scales = self.values(rows);
        let whole = self.take(rows * columns);
        let row = |(scale, row): (f32, &'static [u8])| row.iter().map(move |value| f32::from(*value as i8) * scale);
        scales.into_iter().zip(whole.chunks_exact(columns)).flat_map(row).collect()
    }

    fn layer(&mut self, from: usize, to: usize) -> Layer {
        let weight = self.matrix(to, from);
        // Kept a row per output; multiplying wants them side by side.
        Layer { weight: Panels::new(from, to, |input, output| weight[output * from + input]), bias: self.values(to) }
    }

    fn norm(&mut self) -> Norm {
        Norm { weight: self.values(WIDTH), bias: self.values(WIDTH) }
    }
}

impl Layer {
    fn run(&self, tokens: &[f32]) -> Vec<f32> {
        let mut out = multiply(tokens, &self.weight);
        for token in out.chunks_exact_mut(self.bias.len()) {
            add(token, &self.bias);
        }
        out
    }
}

impl Norm {
    fn run(&self, tokens: &[f32]) -> Vec<f32> {
        let mut out = tokens.to_vec();
        for token in out.as_chunks_mut::<WIDTH>().0 {
            let mean = token.iter().sum::<f32>() / WIDTH as f32;
            let spread = token.iter().map(|value| (value - mean).powi(2)).sum::<f32>() / WIDTH as f32;
            let scale = (spread + 1e-6).sqrt().recip();
            for ((value, weight), bias) in token.iter_mut().zip(&self.weight).zip(&self.bias) {
                *value = (*value - mean) * scale * weight + bias;
            }
        }
        out
    }
}

fn add(to: &mut [f32], what: &[f32]) {
    for (to, what) in to.iter_mut().zip(what) {
        *to += what;
    }
}

/// Turns each row into shares of 1.
fn shares(rows: &mut [f32], columns: usize) {
    for row in rows.chunks_exact_mut(columns) {
        let most = row.iter().copied().fold(f32::MIN, f32::max);
        for value in row.iter_mut() {
            *value -= most;
        }
        exp(row);
        let whole = row.iter().sum::<f32>().recip();
        for value in row.iter_mut() {
            *value *= whole;
        }
    }
}

/// The error function, to about 1e-7 (Abramowitz and Stegun, 7.1.26 has 1.5e-7).
fn erf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let sum =
        t * (0.254_829_592 + t * (-0.284_496_736 + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
    (1.0 - sum * (-x * x).exp()).copysign(x)
}

fn gelu_table() -> Vec<f32> {
    let steps = (GELU_END * GELU_STEPS * 2.0) as usize;
    let gelu = |x: f64| (x * 0.5 * (1.0 + erf(x / std::f64::consts::SQRT_2))) as f32;
    (0..=steps).map(|at| gelu(at as f64 / f64::from(GELU_STEPS) - f64::from(GELU_END))).collect()
}

impl Block {
    fn read(reader: &mut Reader) -> Block {
        Block {
            before_attention: reader.norm(),
            ask: reader.layer(WIDTH, WIDTH * 3),
            gather: reader.layer(WIDTH, WIDTH),
            before_hidden: reader.norm(),
            into_hidden: reader.layer(WIDTH, HIDDEN),
            out_of_hidden: reader.layer(HIDDEN, WIDTH),
        }
    }

    fn attention(&self, tokens: &[f32]) -> Vec<f32> {
        let asked = self.ask.run(&self.before_attention.run(tokens));
        let mut heard = vec![0.0; TOKENS * WIDTH];
        for head in 0..HEADS {
            // Of a token: its questions, then its keys, then its values, each with a part per head.
            let value =
                |part: usize, token: usize, at: usize| asked[token * WIDTH * 3 + part * WIDTH + head * HEAD + at];
            let scale = (HEAD as f32).sqrt().recip();
            let questions: Vec<f32> =
                (0..TOKENS).flat_map(|token| (0..HEAD).map(move |at| value(0, token, at) * scale)).collect();
            let keys = Panels::new(HEAD, TOKENS, |at, token| value(1, token, at));
            let mut attention = multiply(&questions, &keys);
            shares(&mut attention, TOKENS);
            let values = Panels::new(TOKENS, HEAD, |token, at| value(2, token, at));
            let out = multiply(&attention, &values);
            for (heard, out) in heard.as_chunks_mut::<WIDTH>().0.iter_mut().zip(out.as_chunks::<HEAD>().0) {
                heard[head * HEAD..][..HEAD].copy_from_slice(out);
            }
        }
        self.gather.run(&heard)
    }

    fn run(&self, tokens: &mut [f32], gelu: &[f32]) {
        add(tokens, &self.attention(tokens));
        let mut hidden = self.into_hidden.run(&self.before_hidden.run(tokens));
        for value in &mut hidden {
            if *value <= GELU_END {
                *value = gelu[((*value + GELU_END) * GELU_STEPS + 0.5).max(0.0) as usize];
            }
        }
        add(tokens, &self.out_of_hidden.run(&hidden));
    }
}

/// The picture as rows of patches: the first pixel's red to blue, the next's…, each value from -1 to 1.
fn patches(picture: &[u8]) -> Vec<f32> {
    let mut values = Vec::with_capacity(BYTES);
    for patch in 0..ACROSS * ACROSS {
        let (top, left) = (patch / ACROSS * PATCH, patch % ACROSS * PATCH);
        for channel in 0..3 {
            for row in top..top + PATCH {
                let pixels = &picture[(row * SIDE + left) * 3..][..PATCH * 3];
                values.extend(pixels.iter().skip(channel).step_by(3).map(|value| f32::from(*value) / 127.5 - 1.0));
            }
        }
    }
    values
}

// ── Public API ────────────────────────────
impl Model {
    /// Unpacks the model.
    pub fn load() -> Model {
        let mut reader = Reader(MODEL);
        let model = Model {
            patches: reader.layer(PATCH_VALUES, WIDTH),
            first: reader.values(WIDTH),
            places: reader.matrix(TOKENS, WIDTH),
            blocks: (0..BLOCKS).map(|_| Block::read(&mut reader)).collect(),
            norm: reader.norm(),
            answer: reader.layer(WIDTH, 2),
            gelu: gelu_table(),
        };
        debug_assert!(reader.0.is_empty(), "the model is read to its end");
        model
    }

    /// How likely `picture`, `BYTES` long, is NSFW: from 0 to 1. Takes a fraction of a second on one core.
    pub fn score(&self, picture: &[u8]) -> f32 {
        assert_eq!(picture.len(), BYTES, "a picture of {SIDE} × {SIDE}");
        let mut tokens = self.first.clone();
        tokens.extend(self.patches.run(&patches(picture)));
        add(&mut tokens, &self.places);
        for block in &self.blocks {
            block.run(&mut tokens, &self.gelu);
        }
        let mut answer = self.answer.run(&self.norm.run(&tokens[..WIDTH]));
        shares(&mut answer, 2);
        answer[0]
    }
}

#[cfg(test)]
mod tests {
    use super::{Model, SIDE, erf};

    #[test]
    fn scores_as_the_original_does() {
        // The picture `pack.py` makes, and what it prints for it: worked out by numpy.
        let pixel = |(x, y): (usize, usize)| [x + y, 2 * x + 60, 3 * y + 20].map(|value| (value % 256) as u8);
        let picture: Vec<u8> = (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y))).flat_map(pixel).collect();
        let score = Model::load().score(&picture);
        assert!((score - 0.09307).abs() < 0.0005, "{score}");
    }

    #[test]
    fn erf_is_close() {
        for (x, right) in [(0.0, 0.0), (0.5, 0.520_499_9), (-1.0, -0.842_700_8), (2.5, 0.999_593)] {
            assert!((erf(x) - right).abs() < 1e-6, "{x}");
        }
    }
}

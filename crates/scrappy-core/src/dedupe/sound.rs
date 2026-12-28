//! Sound: tells whether two files hold the same recording (ADR-0047). `Listener` hears a file once and keeps a short
//! description, enough to rule most others out. What may be the same is compared sample by sample: `Match` takes both,
//! in line with each other, and judges by the worst moment. A copy in another format matches all along; an
//! instrumental, a live take or an edit is off somewhere.

// ── Imports ───────────────────────────────
use std::collections::VecDeque;
use std::f32::consts::PI;
use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use serde::{Deserialize, Serialize};

use super::group::Strictness;
use crate::media::{SOUND_RATE, Samples};

// ── Constants ─────────────────────────────
/// Changed with anything below that changes what's kept: files heard by an older way are heard again.
const VERSION: u8 = 1;
/// A moment, in samples (0.37 s), and how far the next one is.
const SIZE: usize = 4096;
const STEP: usize = SIZE / 2;
/// The bands a moment is split in, in hertz.
const EDGES: [f32; BANDS + 1] = [60.0, 120.0, 220.0, 380.0, 620.0, 1000.0, 1600.0, 2500.0, 4000.0];
const BANDS: usize = 8;
/// The sound starts and ends where a hundredth of a second is this loud, next to the loud parts: 40 dB less.
const BLOCK: usize = SOUND_RATE / 100;
const AUDIBLE: f32 = 1e-4;
/// Quieter than this all along, it's silence.
const SILENCE: f32 = 1e-7;
/// Less sound than this, in samples, says too little.
const SHORTEST: u64 = SOUND_RATE as u64;
/// Copies' sounds are as long as each other, but for this many samples.
const LENGTH: u64 = SOUND_RATE as u64 / 2;
/// How many parts the loudness over time is kept in.
const PARTS: usize = 64;
/// The most that two descriptions of the same recording differ on average, in decibels.
const CURVE: f32 = 1.5;
/// A band this far under the loudest, in decibels, says nothing.
const FLOOR: f32 = 40.0;
/// How far two starts may be off, and how much is looked at to put them in line, in samples.
const REACH: usize = SOUND_RATE / 2;
const HEAD: usize = SOUND_RATE * 10;
/// The match is judged over this many moments (0.7 s), levels over this many (3 s).
const JUDGED: usize = 3;
const LEVELED: usize = 16;
/// How loud a band is over that time to have a level, next to the loud moments: 26 dB less.
const LEVEL_FLOOR: f32 = 2.5e-3;

// ── Types ─────────────────────────────────
/// What's kept of a file's sound.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Heard {
    version: u8,
    /// Where the sound starts and ends, in samples.
    start: u64,
    stop: u64,
    /// Its power on average, and a loud moment's.
    level: f32,
    loud: f32,
    /// Its loudness over time and by band, in half decibels.
    curve: Vec<u8>,
    bands: Vec<u8>,
}

/// How alike two sounds are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Alike {
    /// The worst moment's match in its two worst bands: 1 is the same.
    pub worst: f32,
    /// The most a band's level strays, in decibels.
    pub stray: f32,
    /// How far the worst moment's match is under what's usual in these two: a poor encoder is as poor all along, an edit
    /// isn't.
    pub dip: f32,
}

/// Splits moments in bands.
struct Bands {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    /// Where each band starts and ends in a spectrum.
    bins: [usize; BANDS + 1],
}

/// Hears a file from its first sample to its last.
pub struct Listener {
    bands: Bands,
    held: Vec<f32>,
    /// Each hundredth of a second's power.
    blocks: Vec<f32>,
    block: (f32, usize),
    /// Each moment's power, and each band's in all.
    moments: Vec<f32>,
    sums: [f64; BANDS],
}

/// Two sounds compared as they come.
struct Match {
    bands: Bands,
    gain: [f32; 2],
    loud: f32,
    /// The last moments: each band's match and weight, and its power in both.
    judged: VecDeque<[(f32, f32); BANDS]>,
    leveled: VecDeque<[[f32; 2]; BANDS]>,
    alike: Alike,
    /// Every moment's match.
    matches: Vec<f32>,
}

// ── Private helpers ───────────────────────
/// The value that `share` of them are under.
fn percentile(values: &[f32], share: f32) -> f32 {
    let mut sorted = values.to_vec();
    if sorted.is_empty() {
        return 0.0;
    }
    let at = ((sorted.len() - 1) as f32 * share) as usize;
    *sorted.select_nth_unstable_by(at, f32::total_cmp).1
}

fn decibels(power: f32) -> f32 {
    10.0 * power.max(1e-12).log10()
}

/// A power next to `level`, from -60 to 67 dB in half decibels.
fn kept(power: f32, level: f32) -> u8 {
    ((decibels(power / level) + 60.0) * 2.0).round().clamp(0.0, 255.0) as u8
}

/// The mean difference of what's audible in either, in decibels.
fn apart(a: &[u8], b: &[u8]) -> f32 {
    let audible = ((60.0 - FLOOR) * 2.0) as u8;
    let pairs = a.iter().zip(b).map(|(a, b)| (*a.max(&audible), *b.max(&audible)));
    let (sum, count) = pairs
        .filter(|(a, b)| a.max(b) > &audible)
        .fold((0.0, 0), |(sum, n), (a, b)| (sum + f32::from(a.abs_diff(b)), n + 1));
    sum / 2.0 / count.max(1) as f32
}

impl Bands {
    fn new() -> Bands {
        let hann = |i: usize| 0.5 - 0.5 * (2.0 * PI * i as f32 / SIZE as f32).cos();
        Bands {
            fft: FftPlanner::new().plan_fft_forward(SIZE),
            window: (0..SIZE).map(hann).collect(),
            bins: EDGES.map(|edge| (edge * SIZE as f32 / SOUND_RATE as f32) as usize),
        }
    }

    /// Each band's power in `a` and in `b`, and how much of it they share whatever the two's phase.
    fn split(&self, a: &[f32], b: &[f32]) -> [[f32; 3]; BANDS] {
        // Two real signals go through one transform: one as its real part, the other as its imaginary one.
        let mut both: Vec<Complex<f32>> =
            self.window.iter().zip(a.iter().zip(b)).map(|(w, (a, b))| Complex::new(a * w, b * w)).collect();
        self.fft.process(&mut both);
        std::array::from_fn(|band| {
            let (mut a, mut b, mut cross) = (0.0, 0.0, Complex::new(0.0, 0.0));
            for k in self.bins[band]..self.bins[band + 1] {
                let (up, down) = (both[k], both[SIZE - k].conj());
                let (one, other) = ((up + down) * 0.5, (up - down) * Complex::new(0.0, -0.5));
                a += one.norm_sqr();
                b += other.norm_sqr();
                cross += one * other.conj();
            }
            [a, b, cross.norm()]
        })
    }
}

/// How many samples `b` starts after `a`, from 0 to twice `REACH`: where the two fit best.
fn lag(a: &[f32], b: &[f32]) -> usize {
    let size = (a.len() + b.len()).next_power_of_two();
    let mut planner = FftPlanner::new();
    let spectrum = |samples: &[f32], fft: &Arc<dyn Fft<f32>>| {
        let mut all: Vec<Complex<f32>> = samples.iter().map(|sample| Complex::new(*sample, 0.0)).collect();
        all.resize(size, Complex::new(0.0, 0.0));
        fft.process(&mut all);
        all
    };
    let forward = planner.plan_fft_forward(size);
    let mut both = spectrum(b, &forward);
    for (b, a) in both.iter_mut().zip(spectrum(a, &forward)) {
        *b *= a.conj();
    }
    planner.plan_fft_inverse(size).process(&mut both);
    (0..=2 * REACH).max_by(|x, y| both[*x].re.total_cmp(&both[*y].re)).unwrap_or(0)
}

/// Goes past `count` samples.
async fn skip(samples: &mut Samples, mut count: usize) {
    while count > 0 {
        let read = samples.next(count.min(SOUND_RATE * 10)).await.len();
        if read == 0 {
            return;
        }
        count -= read;
    }
}

impl Match {
    fn new(a: &Heard, b: &Heard) -> Match {
        Match {
            bands: Bands::new(),
            gain: [a, b].map(|heard| heard.level.sqrt().recip()),
            loud: (a.loud / a.level).max(b.loud / b.level),
            judged: VecDeque::new(),
            leveled: VecDeque::new(),
            alike: Alike { worst: 1.0, stray: 0.0, dip: 0.0 },
            matches: Vec::new(),
        }
    }

    /// The next moment of both.
    fn hear(&mut self, a: &[f32], b: &[f32]) {
        let gained = |samples: &[f32], gain: f32| samples.iter().map(|sample| sample * gain).collect::<Vec<_>>();
        let split = self.bands.split(&gained(a, self.gain[0]), &gained(b, self.gain[1]));
        self.judged.push_back(split.map(|[a, b, shared]| {
            // By how loud it is in decibels, so the bass doesn't speak for the voice.
            let weight = ((decibels(a.max(b) / self.loud) + FLOOR) / FLOOR).clamp(0.0, 1.0);
            // 1 when both are the same; less when they aren't, and when one is louder.
            (2.0 * shared / (a + b).max(1e-9), weight)
        }));
        self.leveled.push_back(split.map(|[a, b, _]| [a, b]));
        if self.judged.len() == JUDGED {
            let mut bands: Vec<f32> = (0..BANDS)
                .filter_map(|band| {
                    let (sum, weight) = self
                        .judged
                        .iter()
                        .fold((0.0, 0.0), |(s, w), one| (s + one[band].0 * one[band].1, w + one[band].1));
                    (weight > 0.3 * JUDGED as f32).then_some(sum / weight)
                })
                .collect();
            bands.sort_by(f32::total_cmp);
            if !bands.is_empty() {
                let two = &bands[..bands.len().min(2)];
                let two = two.iter().sum::<f32>() / two.len() as f32;
                self.alike.worst = self.alike.worst.min(two);
                self.matches.push(two);
            }
            self.judged.pop_front();
        }
        if self.leveled.len() == LEVELED {
            for band in 0..BANDS {
                let [a, b] = [0, 1].map(|side| self.leveled.iter().map(|one| one[band][side]).sum::<f32>());
                if a.max(b) > LEVELED as f32 * self.loud * LEVEL_FLOOR {
                    self.alike.stray = self.alike.stray.max((decibels(a) - decibels(b)).abs());
                }
            }
            self.leveled.pop_front();
        }
    }

    fn end(self) -> Alike {
        if self.matches.is_empty() {
            return Alike::NOT;
        }
        Alike { dip: percentile(&self.matches, 0.1) - self.alike.worst, ..self.alike }
    }
}

// ── Public API ────────────────────────────
impl Alike {
    pub const NOT: Alike = Alike { worst: 0.0, stray: f32::MAX, dip: 0.0 };

    /// Whether two sounds this alike are the same recording. On generated songs most copies down to 64 kbps matched by
    /// 0.84 and strayed by 1.3 dB at most; a voice 4 dB softer strayed by 3.2, and one muted for 0.15 s dipped by 0.05.
    /// Copies under that go unfound: better than taking another version for one.
    pub fn same(self, strictness: Strictness) -> bool {
        let (worst, stray, dip) = match strictness {
            Strictness::Strict => (0.93, 1.0, 0.04),
            Strictness::Normal => (0.86, 1.4, 0.05),
            Strictness::Loose => (0.83, 1.4, 0.06),
        };
        self.worst >= worst && self.stray <= stray && self.dip <= dip
    }
}

impl Heard {
    /// A file without a sound to compare: silent, too short, or not to be read.
    pub fn nothing() -> Heard {
        let (start, stop, level, loud) = (0, 0, 0.0, 0.0);
        Heard { version: VERSION, start, stop, level, loud, curve: Vec::new(), bands: Vec::new() }
    }

    /// It was heard by the way in use now.
    pub fn is_current(&self) -> bool {
        self.version == VERSION
    }

    pub fn is_nothing(&self) -> bool {
        self.curve.is_empty()
    }

    /// How long its sound is, in samples, without the silence around it.
    pub fn length(&self) -> u64 {
        self.stop - self.start
    }

    /// Whether the two may be the same recording, by what's kept of them.
    pub fn may_be(&self, other: &Heard) -> bool {
        !self.is_nothing()
            && !other.is_nothing()
            && self.length().abs_diff(other.length()) <= LENGTH
            && apart(&self.curve, &other.curve) <= CURVE
            && apart(&self.bands, &other.bands) <= CURVE
    }
}

impl Listener {
    pub fn new() -> Listener {
        Listener {
            bands: Bands::new(),
            held: Vec::new(),
            blocks: Vec::new(),
            block: (0.0, 0),
            moments: Vec::new(),
            sums: [0.0; BANDS],
        }
    }

    pub fn hear(&mut self, samples: &[f32]) {
        for sample in samples {
            self.block.0 += sample * sample;
            self.block.1 += 1;
            if self.block.1 == BLOCK {
                self.blocks.push(self.block.0 / BLOCK as f32);
                self.block = (0.0, 0);
            }
        }
        self.held.extend_from_slice(samples);
        let mut at = 0;
        while at + SIZE <= self.held.len() {
            let moment = &self.held[at..at + SIZE];
            let split = self.bands.split(moment, moment).map(|[power, ..]| power);
            self.moments.push(split.iter().sum());
            self.sums.iter_mut().zip(split).for_each(|(sum, power)| *sum += f64::from(power));
            at += STEP;
        }
        self.held.drain(..at);
    }

    /// What's kept of it.
    pub fn end(self) -> Heard {
        let loud = percentile(&self.blocks, 0.95);
        let audible = |power: &f32| *power > loud * AUDIBLE;
        let ends = self.blocks.iter().position(audible).zip(self.blocks.iter().rposition(audible));
        let Some((first, last)) = ends.filter(|_| loud > SILENCE) else { return Heard::nothing() };
        let (start, stop) = ((first * BLOCK) as u64, ((last + 1) * BLOCK) as u64);
        let sound = &self.blocks[first..=last];
        if stop - start < SHORTEST || self.moments.is_empty() {
            return Heard::nothing();
        }
        let level = sound.iter().sum::<f32>() / sound.len() as f32;
        let part = |i: usize| {
            let part = &sound[i * sound.len() / PARTS..(i + 1) * sound.len() / PARTS];
            kept(part.iter().sum::<f32>() / part.len() as f32, level)
        };
        let all = self.sums.iter().sum::<f64>().max(f64::MIN_POSITIVE);
        Heard {
            version: VERSION,
            start,
            stop,
            level,
            loud: percentile(&self.moments, 0.95),
            curve: (0..PARTS).map(part).collect(),
            bands: self.sums.iter().map(|sum| kept((sum / all) as f32, 1.0)).collect(),
        }
    }
}

/// Hears all of `samples`; stops early once `cancelled`.
pub async fn listen(mut samples: Samples, cancelled: impl Fn() -> bool) -> Heard {
    let mut listener = Listener::new();
    loop {
        let next = samples.next(SOUND_RATE * 4).await;
        if next.is_empty() || cancelled() {
            return listener.end();
        }
        listener.hear(&next);
    }
}

/// Compares two sounds sample by sample, up to where it's clear that they aren't the same.
pub async fn compare(a: (Samples, &Heard), b: (Samples, &Heard), cancelled: impl Fn() -> bool) -> Alike {
    let ((mut a, heard_a), (mut b, heard_b)) = (a, b);
    let mut left = heard_a.length().min(heard_b.length()) as usize;
    // Both from where their sound starts, `b` from a little before it.
    skip(&mut a, heard_a.start as usize).await;
    let early = REACH.min(heard_b.start as usize);
    skip(&mut b, heard_b.start as usize - early).await;
    let mut held_a = a.next(HEAD.min(left)).await;
    let mut held_b = vec![0.0; REACH - early];
    held_b.extend(b.next(HEAD.min(left) + REACH + early).await);
    let lag = lag(&held_a, &held_b).min(held_b.len());
    held_b.drain(..lag);

    let mut both = Match::new(heard_a, heard_b);
    loop {
        let ready = held_a.len().min(held_b.len()).min(left);
        let mut at = 0;
        while at + SIZE <= ready {
            both.hear(&held_a[at..at + SIZE], &held_b[at..at + SIZE]);
            at += STEP;
        }
        left -= at;
        held_a.drain(..at);
        held_b.drain(..at);
        let clear = !both.alike.same(Strictness::Loose);
        if clear || left < SIZE || cancelled() {
            return both.end();
        }
        let (more_a, more_b) = tokio::join!(a.next(SOUND_RATE * 4), b.next(SOUND_RATE * 4));
        if more_a.is_empty() && held_a.len() < SIZE || more_b.is_empty() && held_b.len() < SIZE {
            return both.end();
        }
        held_a.extend(more_a);
        held_b.extend(more_b);
    }
}

#[cfg(test)]
mod tests {
    use super::{Alike, Heard, compare, listen};
    use crate::dedupe::Strictness;
    use crate::media::{SOUND_RATE, Samples};
    use std::f32::consts::TAU;

    /// Numbers from -1 to 1 that look random, the same for a seed.
    fn noise(mut seed: u32) -> impl FnMut() -> f32 {
        move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        }
    }

    /// Eight seconds of bass, chords, a hiss on the beat and a voice this loud. Another `seed` is another piece.
    fn song(seed: u32, voice: f32) -> Vec<f32> {
        let mut random = noise(seed * 7919 + 1);
        let mut hiss = noise(seed * 104_729 + 5);
        let notes: Vec<[f32; 3]> = (0..32)
            .map(|_| [70.0, 260.0, 520.0].map(|low| low * 2.0_f32.powf((random() * 6.0).round() / 12.0)))
            .collect();
        let beat = SOUND_RATE / 4;
        let sound = |i: usize| {
            let (t, into) = (i as f32 / SOUND_RATE as f32, (i % beat) as f32 / beat as f32);
            let [bass, chord, sung] = notes[i / beat].map(|hz| (t * hz * TAU, hz));
            let keys =
                (chord.0.sin() + (chord.0 * 2.0).sin() * 0.5 + (chord.0 * 3.0).sin() * 0.3) * (-3.0 * into).exp();
            let edge = (into * 20.0).min((1.0 - into) * 20.0).min(1.0);
            let sung = (sung.0.sin() + (sung.0 * 2.0).sin() * 0.8 + (sung.0 * 3.0).sin() * 0.4) * edge;
            0.3 * bass.0.sin() + 0.15 * keys + 0.12 * voice * sung + 0.08 * hiss() * (-12.0 * into).exp()
        };
        (0..beat * 32).map(sound).collect()
    }

    /// As a poor encoder leaves it: noise that follows how loud it is.
    fn coarse(song: &[f32], share: f32) -> Vec<f32> {
        let mut random = noise(77);
        song.chunks(64)
            .flat_map(|part| {
                let loud = (part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32).sqrt();
                part.iter().map(|s| s + random() * loud * share).collect::<Vec<_>>()
            })
            .collect()
    }

    async fn heard(song: &[f32]) -> Heard {
        listen(Samples::of(song.to_vec()), || false).await
    }

    /// What two come to as a scan does it: by what's kept of them, then by the sound itself.
    async fn alike(a: &[f32], b: &[f32]) -> Alike {
        let (one, other) = (heard(a).await, heard(b).await);
        if !one.may_be(&other) {
            return Alike::NOT;
        }
        compare((Samples::of(a.to_vec()), &one), (Samples::of(b.to_vec()), &other), || false).await
    }

    #[tokio::test]
    async fn a_copy_is_the_same_whatever_was_done_to_the_file() {
        let song = song(1, 1.0);
        let silence = |seconds: f32| vec![0.0; (seconds * SOUND_RATE as f32) as usize];
        let quieter: Vec<f32> = song.iter().map(|s| s * 0.4).collect();
        let later = [silence(1.234), song.clone(), silence(2.5)].concat();
        for (what, copy) in [("encoded", coarse(&song, 0.03)), ("quieter", quieter), ("with silence", later)] {
            for (a, b) in [(&song, &copy), (&copy, &song)] {
                let alike = alike(a, b).await;
                assert!(alike.same(Strictness::Normal), "{what}: {alike:?}");
            }
        }
    }

    #[tokio::test]
    async fn another_version_is_not_the_same() {
        let whole = song(1, 1.0);
        let without = song(1, 0.0);
        let at = |seconds: f32| (seconds * SOUND_RATE as f32) as usize;
        // Half a second of it without the voice, as in a clean version.
        let clean = [&whole[..at(3.0)], &without[at(3.0)..at(3.5)], &whole[at(3.5)..]].concat();
        let muted = [&whole[..at(4.05)], &without[at(4.05)..at(4.2)], &whole[at(4.2)..]].concat();
        let other_middle = [&whole[..at(3.0)], &whole[at(1.0)..at(3.0)], &whole[at(5.0)..]].concat();
        let faster: Vec<f32> = (0..at(7.9)).map(|i| whole[(i as f32 * 1.01) as usize]).collect();
        let versions = [
            ("another song", song(2, 1.0)),
            ("instrumental", without),
            ("a softer voice", song(1, 0.6)),
            ("clean", clean),
            ("a word muted", muted),
            ("another middle", other_middle),
            ("a cut end", whole[..at(6.5)].to_vec()),
            ("a little faster", faster),
        ];
        for (what, version) in versions {
            for strictness in [Strictness::Strict, Strictness::Normal, Strictness::Loose] {
                let alike = alike(&whole, &version).await;
                assert!(!alike.same(strictness), "{what}, {strictness:?}: {alike:?}");
            }
        }
    }

    #[tokio::test]
    async fn sounds_that_go_on_alike_are_told_apart() {
        let long = SOUND_RATE * 8;
        let rain = |seed| noise(seed).take(long);
        let hum =
            |hz: f32| (0..long).map(|i| (i as f32 / SOUND_RATE as f32 * hz * TAU).sin() * 0.3).collect::<Vec<_>>();
        assert!(!alike(&rain(3), &rain(4)).await.same(Strictness::Loose), "two rains");
        assert!(alike(&rain(3), &coarse(&rain(3), 0.03)).await.same(Strictness::Normal), "one rain, twice");
        assert!(!alike(&hum(440.0), &hum(445.0)).await.same(Strictness::Loose), "two hums");
    }

    trait Take {
        fn take(self, count: usize) -> Vec<f32>;
    }

    impl<F: FnMut() -> f32> Take for F {
        fn take(mut self, count: usize) -> Vec<f32> {
            (0..count).map(|_| self() * 0.2).collect()
        }
    }

    #[tokio::test]
    async fn silence_and_a_blip_have_nothing_to_compare() {
        assert!(heard(&[]).await.is_nothing());
        assert!(heard(&vec![0.0; SOUND_RATE * 5]).await.is_nothing());
        assert!(heard(&song(1, 1.0)[..SOUND_RATE / 2]).await.is_nothing());
        let nothing = Heard::nothing();
        assert!(!nothing.may_be(&nothing), "two silences aren't copies");
    }
}

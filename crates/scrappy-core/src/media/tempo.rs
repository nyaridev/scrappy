//! Tempo: a sound faster or slower at its own pitch (ADR-0048), by the method known as WSOLA: the sound is cut in short
//! pieces that overlap, taken closer together or further apart than they lie, and each moved a little to where it best
//! continues the one before. The pieces are as long as in the music mode of SoX's `tempo`.

// ── Constants ─────────────────────────────
/// The longest piece, in seconds; faster than 1× they get shorter.
const PIECE: f64 = 0.082;
const SHORTER: f64 = 1.0;
/// The parts of a piece that overlap the one before, and that it may move in all.
const OVERLAP: f64 = 7.0;
const SEARCH: f64 = 6.0;

// ── Types ─────────────────────────────────
/// Where the samples come from: `(from, into)` fills `into` with the frames from `from` on, silence past either end.
pub trait Source: Fn(i64, &mut [f32]) {}
impl<F: Fn(i64, &mut [f32])> Source for F {}

/// The lengths at one speed, in frames.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lengths {
    piece: usize,
    overlap: usize,
    search: usize,
}

/// Goes through a sound at a speed that may change any time.
pub struct Tempo {
    rate: u32,
    channels: usize,
    factor: f64,
    lengths: Lengths,
    /// Where the sound stands: the frame that comes next, by the speed so far. At 1× it's exact.
    at: f64,
    /// The frame that would follow what was given last, were it to go on at 1×.
    follows: i64,
    /// A piece that isn't given yet, from `given` on.
    piece: Vec<f32>,
    given: usize,
    /// The speed it was made for: a change is heard from the next piece on.
    pace: f64,
    /// What it's looked for in, and what it's to continue: kept, so playing allocates nothing.
    around: Vec<f32>,
    before: Vec<f32>,
}

// ── Private helpers ───────────────────────
fn lengths(rate: u32, factor: f64) -> Lengths {
    let piece = PIECE / factor.powf(SHORTER).max(1.0) * f64::from(rate);
    let whole = |length: f64| (length.round() as usize).max(1);
    Lengths { piece: whole(piece), overlap: whole(piece / OVERLAP), search: whole(piece / SEARCH) }
}

/// How far two stretches are apart, or more than `least` once it's clear that they're further.
fn apart(one: &[f32], two: &[f32], least: f32) -> f32 {
    const LANES: usize = 16;
    let mut sum = 0.0;
    for (one, two) in one.chunks(LANES * 16).zip(two.chunks(LANES * 16)) {
        let mut lanes = [0.0f32; LANES];
        let (ones, one_rest) = one.as_chunks::<LANES>();
        let (twos, two_rest) = two.as_chunks::<LANES>();
        for (one, two) in ones.iter().zip(twos) {
            for lane in 0..LANES {
                let gap = one[lane] - two[lane];
                lanes[lane] += gap * gap;
            }
        }
        sum += lanes.iter().sum::<f32>();
        sum += one_rest.iter().zip(two_rest).map(|(one, two)| (one - two) * (one - two)).sum::<f32>();
        if sum > least {
            break;
        }
    }
    sum
}

impl Tempo {
    /// Makes the next piece. At 1× it's the last: it leads back to where the sound stands, which goes on untouched.
    fn step(&mut self, source: &impl Source) {
        let (channels, lengths) = (self.channels, self.lengths);
        let Lengths { piece, overlap, search } = lengths;
        self.before.resize(overlap * channels, 0.0);
        source(self.follows, &mut self.before);
        let first = self.at.round() as i64 - (search / 2) as i64;
        self.around.resize((search + piece) * channels, 0.0);
        source(first, &mut self.around);

        // The middle first: where nothing fits better, silence for one, a piece stays where it belongs.
        let far = |shift: usize, least: f32| {
            apart(&self.before, &self.around[shift * channels..][..overlap * channels], least)
        };
        let mut best = (far(search / 2, f32::INFINITY), search / 2);
        for shift in 0..search {
            let gap = far(shift, best.0);
            if gap < best.0 {
                best = (gap, shift);
            }
        }
        let from = best.1;

        // The end that the next piece overlaps isn't given: that one brings it.
        let new = piece - overlap;
        self.piece.clear();
        self.piece.extend_from_slice(&self.around[from * channels..][..new * channels]);
        let joined = self.piece.chunks_exact_mut(channels).zip(self.before.chunks_exact(channels));
        for (at, (own, before)) in joined.enumerate() {
            let share = (at as f32 + 0.5) / overlap as f32;
            for (own, before) in own.iter_mut().zip(before) {
                *own = before + (*own - before) * share;
            }
        }
        (self.given, self.pace) = (0, self.factor);
        self.follows = first + (from + new) as i64;
        if self.factor == 1.0 { self.at = self.follows as f64 } else { self.at += new as f64 * self.factor }
    }
}

// ── Public API ────────────────────────────
impl Tempo {
    pub fn new(rate: u32, channels: usize) -> Tempo {
        Tempo {
            rate,
            channels,
            factor: 1.0,
            lengths: lengths(rate, 1.0),
            at: 0.0,
            follows: 0,
            piece: Vec::new(),
            given: 0,
            pace: 1.0,
            around: Vec::new(),
            before: Vec::new(),
        }
    }

    pub fn factor(&self) -> f64 {
        self.factor
    }

    /// Goes on at `factor` times the speed, from the next piece on.
    pub fn set_factor(&mut self, factor: f64) {
        if factor != self.factor {
            (self.factor, self.lengths) = (factor, lengths(self.rate, factor));
        }
    }

    /// Goes on from `frame`; what was to come is dropped.
    pub fn jump(&mut self, frame: i64) {
        (self.at, self.follows) = (frame as f64, frame);
        self.piece.clear();
        self.given = 0;
    }

    /// The frame of the sound that's given next.
    pub fn at(&self) -> f64 {
        let left = (self.piece.len() / self.channels - self.given) as f64;
        self.at - left * self.pace
    }

    /// How fast what's given next goes.
    pub fn pace(&self) -> f64 {
        if self.given * self.channels < self.piece.len() { self.pace } else { self.factor }
    }

    /// The first and the last frame that giving `count` more may read.
    pub fn needs(&self, count: usize) -> (i64, i64) {
        let Lengths { piece, search, .. } = self.lengths;
        let room = (piece + search) as i64;
        let last = self.at.max(self.follows as f64) + count as f64 * self.factor;
        (self.follows.min(self.at as i64) - room, last as i64 + room)
    }

    /// Fills `out`.
    pub fn give(&mut self, out: &mut [f32], source: &impl Source) {
        let mut filled = 0;
        while filled < out.len() {
            let left = &self.piece[self.given * self.channels..];
            if !left.is_empty() {
                let count = left.len().min(out.len() - filled);
                out[filled..filled + count].copy_from_slice(&left[..count]);
                self.given += count / self.channels;
                filled += count;
            } else if self.factor == 1.0 && self.at == self.follows as f64 {
                let rest = &mut out[filled..];
                source(self.follows, rest);
                self.follows += (rest.len() / self.channels) as i64;
                self.at = self.follows as f64;
                filled = out.len();
            } else {
                self.step(source);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Tempo;

    const RATE: u32 = 48_000;
    const SPEEDS: [f64; 7] = [0.25, 0.5, 0.75, 1.25, 1.5, 1.75, 2.0];

    /// Reads `sound`, two channels.
    fn source(sound: &[f32]) -> impl Fn(i64, &mut [f32]) + '_ {
        |from, into| {
            for (at, frame) in into.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let own = usize::try_from(from + at as i64).ok().and_then(|at| sound.get(at * 2..at * 2 + 2));
                frame.copy_from_slice(own.unwrap_or(&[0.0, 0.0]));
            }
        }
    }

    /// A tone of 440 Hz, the right channel turned over.
    fn tone(seconds: usize) -> Vec<f32> {
        let wave = |at: usize| (at as f64 * 440.0 / f64::from(RATE) * std::f64::consts::TAU).sin() as f32 * 0.5;
        (0..seconds * RATE as usize).flat_map(|at| [wave(at), -wave(at)]).collect()
    }

    /// Gives `frames` in the pieces a device asks for.
    fn give(tempo: &mut Tempo, sound: &[f32], frames: usize) -> Vec<f32> {
        let mut out = vec![0.0; frames * 2];
        for part in out.chunks_mut(480 * 2) {
            tempo.give(part, &source(sound));
        }
        out
    }

    /// The left channel's upward crossings of zero a second, and its largest step from one sample to the next.
    fn measure(out: &[f32]) -> (f64, f32) {
        let left: Vec<f32> = out.iter().step_by(2).copied().collect();
        let crossings: Vec<f64> = left
            .windows(2)
            .enumerate()
            .filter(|(_, two)| two[0] < 0.0 && two[1] >= 0.0)
            .map(|(at, two)| at as f64 + f64::from(-two[0] / (two[1] - two[0])))
            .collect();
        let span = crossings[crossings.len() - 1] - crossings[0];
        let step = left.windows(2).map(|two| (two[1] - two[0]).abs()).fold(0.0, f32::max);
        ((crossings.len() - 1) as f64 / span * f64::from(RATE), step)
    }

    #[test]
    fn at_normal_speed_nothing_changes() {
        let sound = tone(1);
        assert_eq!(give(&mut Tempo::new(RATE, 2), &sound, 48_000), sound);
    }

    #[test]
    fn a_tone_keeps_its_pitch_at_every_speed_and_takes_as_long_as_it_should() {
        let sound = tone(12);
        let (_, step) = measure(&sound);
        for speed in SPEEDS {
            let mut tempo = Tempo::new(RATE, 2);
            tempo.set_factor(speed);
            let out = give(&mut tempo, &sound, 5 * RATE as usize);
            let (pitch, own) = measure(&out);
            assert!((pitch - 440.0).abs() < 0.5, "{speed}: {pitch} Hz");
            // No click where pieces join, and no gap: every 10 ms is as loud as the tone.
            assert!(own < step * 1.05, "{speed}: a step of {own}");
            for part in out.chunks(480 * 2) {
                let loud = (part.iter().map(|sample| sample * sample).sum::<f32>() / part.len() as f32).sqrt();
                assert!((loud - 0.3536).abs() < 0.03, "{speed}: {loud}");
            }
            // It stands where the speed says.
            assert!((tempo.at() - 5.0 * f64::from(RATE) * speed).abs() < 1.0, "{speed}: {}", tempo.at());
            // Both channels moved as one.
            assert!(out.chunks(2).all(|frame| frame[0] == -frame[1]), "{speed}");
        }
    }

    #[test]
    fn a_change_of_speed_is_heard_at_once_and_doesnt_click() {
        let sound = tone(12);
        let (_, step) = measure(&sound);
        let mut tempo = Tempo::new(RATE, 2);
        let mut out = Vec::new();
        for speed in [1.0, 2.0, 0.25, 1.0, 1.5, 0.5, 1.75, 1.0] {
            let from = tempo.at();
            tempo.set_factor(speed);
            assert_eq!(tempo.at(), from, "{speed}: the sound stands where it stood");
            // The piece under way, 70 ms at most, is the only one still at the speed before.
            out.extend(give(&mut tempo, &sound, 3_600));
            let from = tempo.at();
            out.extend(give(&mut tempo, &sound, 6_000));
            let went = (tempo.at() - from) / 6_000.0;
            assert!((went - speed).abs() < 1e-6, "{speed}: went at {went}");
        }
        assert!(measure(&out).1 < step * 1.05);
        // At normal speed again it's the sound itself.
        let at = tempo.at() as usize;
        assert_eq!(give(&mut tempo, &sound, 1_000), sound[at * 2..(at + 1_000) * 2]);
    }

    #[test]
    fn a_sound_shorter_than_a_piece_is_heard_to_its_end() {
        for frames in [480, 2_400, 4_800] {
            let sound = &tone(1)[..frames * 2];
            for speed in SPEEDS {
                let mut tempo = Tempo::new(RATE, 2);
                tempo.set_factor(speed);
                let count = (frames as f64 / speed).round() as usize;
                let out = give(&mut tempo, sound, count);
                assert!((tempo.at() - frames as f64).abs() < 1.0 + speed, "{frames} at {speed}: {}", tempo.at());
                let loud = (out.iter().map(|sample| sample * sample).sum::<f32>() / out.len() as f32).sqrt();
                assert!(loud > 0.15, "{frames} at {speed}: {loud}");
            }
        }
    }

    /// Reads `SCRAPPY_SOUND`, raw 32-bit floats of two channels at 48 kHz, and writes it beside itself at every speed,
    /// to compare with another program's; run with `--ignored`.
    #[test]
    #[ignore = "needs a sound in SCRAPPY_SOUND"]
    fn stretches_a_file() {
        let file = std::path::PathBuf::from(std::env::var("SCRAPPY_SOUND").expect("SCRAPPY_SOUND"));
        let bytes = std::fs::read(&file).unwrap();
        let sound: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
        for speed in SPEEDS {
            let mut tempo = Tempo::new(RATE, 2);
            tempo.set_factor(speed);
            let began = std::time::Instant::now();
            let out = give(&mut tempo, &sound, (sound.len() as f64 / 2.0 / speed) as usize);
            let share = began.elapsed().as_secs_f64() / (out.len() as f64 / 2.0 / f64::from(RATE)) * 100.0;
            println!("{speed}x takes {share:.2}% of one core");
            let bytes: Vec<u8> = out.iter().flat_map(|sample| sample.to_le_bytes()).collect();
            std::fs::write(file.with_extension(format!("{speed}.own")), bytes).unwrap();
        }
    }
}

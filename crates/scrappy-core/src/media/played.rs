//! Played: a file's sound as it plays (ADR-0048). FFmpeg reads it, and what's around the place that plays is kept, so a
//! short jump needs no new start. The window's sound output asks for it a few milliseconds at a time (`give`), at the
//! speed and as loud as it's set; every start, stop and jump fades, so none clicks.

// ── Imports ───────────────────────────────
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::ChildStdout;
use tokio::sync::Notify;

use super::tempo::Tempo;
use crate::tools;

// ── Constants ─────────────────────────────
/// How much is kept before and after the place that plays, in seconds.
const BEHIND: f64 = 12.0;
const AHEAD: f64 = 30.0;
/// FFmpeg goes on once this little is left ahead.
const LOW: f64 = 20.0;
/// How long a start, a stop and a jump fade, in seconds.
const FADE: f64 = 0.005;
/// What was given is kept this long, in seconds: the device can ask for it again.
const GIVEN: f64 = 0.5;
/// It can start once this much is there, in seconds.
const READY: f64 = 0.2;
/// FFmpeg says nothing of the file for this long: it can't be read.
const OPENED: Duration = Duration::from_secs(15);
const BYTES: usize = size_of::<f32>();
/// How much is taken from FFmpeg at once.
const CHUNK: usize = 64 << 10;

// ── Types ─────────────────────────────────
/// The sound of one file. Dropping it ends FFmpeg.
pub struct Played(Arc<Shared>);

/// What the sound output takes the sound from.
#[derive(Clone)]
pub struct Giver(Arc<Shared>);

struct Shared {
    rate: u32,
    channels: usize,
    /// As the file says, in seconds.
    said: Option<f64>,
    state: Mutex<State>,
    /// FFmpeg's side has something to do.
    asked: Notify,
}

/// Frames are counted from the file's start and on through its repeats: the second time round starts at its length.
struct State {
    /// The samples kept, and the frame of the first.
    kept: VecDeque<f32>,
    first: i64,
    /// Nothing follows what's kept.
    ended: bool,
    /// The file's length in frames, once it was read to its end.
    length: Option<i64>,
    /// How long one round is, when it's not as long as the sound: a video's own length, in frames.
    round: Option<i64>,
    looping: bool,
    /// Which reading this is: a jump out of what's kept starts another, from `first`.
    reading: u64,
    /// The reader waits until it's asked.
    waits: bool,
    stopped: bool,

    tempo: Tempo,
    playing: bool,
    volume: f32,
    /// How loud it is right now, on its way to `volume`.
    gain: f32,
    /// The end of what played before a stop or a jump, fading.
    fading: Vec<f32>,
    /// What was given last, up to the output's frame `given_to`.
    given: VecDeque<f32>,
    given_to: u64,
    /// Which frame each stretch given began with.
    marks: VecDeque<Mark>,
}

#[derive(Clone, Copy)]
struct Mark {
    output: u64,
    at: f64,
    speed: f64,
}

/// One run of FFmpeg.
struct Reader {
    out: ChildStdout,
    rate: u32,
    channels: usize,
    said: Option<f64>,
    _run: Box<tools::Started>,
}

// ── Private helpers ───────────────────────
/// The seconds in FFmpeg's `  Duration: 00:03:25.17, start: …`.
fn duration(line: &str) -> Option<f64> {
    let clock = line.trim().strip_prefix("Duration: ")?.split(',').next()?;
    clock.split(':').try_fold(0.0, |sum, part| Some(sum * 60.0 + part.parse::<f64>().ok()?))
}

/// The rate and channels in a WAV's head, read up to its first sample.
async fn head(out: &mut ChildStdout) -> Option<(u32, usize)> {
    let mut riff = [0; 12];
    out.read_exact(&mut riff).await.ok()?;
    let mut format = None;
    loop {
        let mut chunk = [0; 8];
        out.read_exact(&mut chunk).await.ok()?;
        let [name @ .., a, b, c, d] = chunk;
        if name == *b"data" {
            return format;
        }
        let mut inside = vec![0; (u32::from_le_bytes([a, b, c, d]).min(1 << 16) as usize).next_multiple_of(2)];
        out.read_exact(&mut inside).await.ok()?;
        if let (b"fmt ", [_, _, channels, channels_high, rate @ ..]) = (&name, &inside[..]) {
            let rate = u32::from_le_bytes(*rate.first_chunk()?);
            format = Some((rate, usize::from(u16::from_le_bytes([*channels, *channels_high]))));
        }
    }
}

impl Reader {
    /// Reads the first sound in `file` from `from` seconds on, at its own rate: one channel, or two.
    async fn start(ffmpeg: &Path, file: &Path, from: f64) -> Result<Reader, String> {
        let mut command = tools::command(ffmpeg);
        tools::prompt(&mut command);
        command.args(["-hide_banner", "-nostats", "-nostdin", "-protocol_whitelist", "file,pipe"]);
        if from > 0.0 {
            command.args(["-ss", &format!("{from:.6}")]);
        }
        command.arg("-i").arg(file).args(["-map", "0:a:0", "-vn", "-sn", "-dn"]);
        // Sound that starts late, or has a hole, gets silence there: it stays with its picture. Nothing else changes.
        let filters = "aresample=min_comp=0.02:min_hard_comp=0.02:first_pts=0,aformat=channel_layouts=mono|stereo";
        command.args(["-af", filters, "-c:a", "pcm_f32le", "-fflags", "+bitexact", "-f", "wav", "pipe:1"]);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut run = tools::start(&mut command).map_err(|e| format!("FFmpeg didn't start: {e}"))?;
        let mut out = run.child.stdout.take().ok_or("FFmpeg gives no output.")?;
        let mut lines = BufReader::new(run.child.stderr.take().ok_or("FFmpeg gives no output.")?).lines();
        let opened = async {
            let mut said = None;
            while let Ok(Some(line)) = lines.next_line().await {
                if line.trim_start().starts_with("Duration: ") {
                    said = duration(&line);
                    break;
                }
            }
            // It would stop once nobody took what else it says.
            tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });
            let (rate, channels) = head(&mut out).await?;
            (rate > 0 && channels > 0).then_some((said, rate, channels))
        };
        let opened = tokio::time::timeout(OPENED, opened).await.ok().flatten();
        let (said, rate, channels) = opened.ok_or("There's no sound to read.")?;
        Ok(Reader { out, rate, channels, said, _run: Box::new(run) })
    }

    /// The next samples, whole frames; none at the end.
    async fn next(&mut self) -> Vec<f32> {
        let frame = self.channels * BYTES;
        let mut bytes = vec![0; CHUNK.next_multiple_of(frame)];
        let mut filled = 0;
        while filled == 0 || filled % frame != 0 {
            match self.out.read(&mut bytes[filled..]).await {
                Ok(read) if read > 0 => filled += read,
                _ => break,
            }
        }
        let samples = bytes[..filled - filled % frame].as_chunks::<BYTES>().0.iter().map(|b| f32::from_le_bytes(*b));
        samples.map(|sample| if sample.is_finite() { sample } else { 0.0 }).collect()
    }
}

impl State {
    fn new(rate: u32, channels: usize) -> State {
        State {
            kept: VecDeque::new(),
            first: 0,
            ended: false,
            length: None,
            round: None,
            looping: false,
            reading: 0,
            waits: false,
            stopped: false,
            tempo: Tempo::new(rate, channels),
            playing: false,
            volume: 1.0,
            gain: 0.0,
            fading: Vec::new(),
            given: VecDeque::new(),
            given_to: 0,
            marks: VecDeque::new(),
        }
    }

    /// The frame after the last one kept.
    fn end(&self, channels: usize) -> i64 {
        self.first + (self.kept.len() / channels) as i64
    }

    /// Where `at` is in the file.
    fn in_file(&self, at: f64) -> f64 {
        match self.round.or(self.length) {
            Some(round) if self.looping && round > 0 => at.rem_euclid(round as f64),
            // The end of the last round is the file's end, not its start.
            Some(round) if round > 0 && at > round as f64 => at - ((at / round as f64).ceil() - 1.0) * round as f64,
            _ => at,
        }
        .max(0.0)
    }

    /// Where the frame `at` is in its round, to be read from the file.
    fn in_round(&self, at: i64) -> i64 {
        self.round.or(self.length).filter(|round| *round > 0).map_or(at, |round| at.rem_euclid(round))
    }

    /// Whether the next `count` frames can be given.
    fn has(&self, count: usize, channels: usize) -> bool {
        self.ended || self.tempo.needs(count).1 <= self.end(channels)
    }

    /// It played to its end.
    fn over(&self, channels: usize) -> bool {
        self.ended && self.tempo.at() >= self.end(channels) as f64
    }

    fn take(&mut self, out: &mut [f32], channels: usize) {
        let State { kept, first, tempo, .. } = self;
        let source = |from: i64, into: &mut [f32]| {
            // The frames before the first one kept and after the last are silence.
            let skipped = usize::try_from(*first - from).unwrap_or(0) * channels;
            let start = usize::try_from(from - *first).unwrap_or(0) * channels;
            let skipped = skipped.min(into.len());
            let count = (into.len() - skipped).min(kept.len().saturating_sub(start));
            into[..skipped].fill(0.0);
            into[skipped + count..].fill(0.0);
            let (one, two) = kept.as_slices();
            let from_one = one.get(start..).unwrap_or_default();
            let from_one = &from_one[..from_one.len().min(count)];
            into[skipped..skipped + from_one.len()].copy_from_slice(from_one);
            let rest = count - from_one.len();
            if rest > 0 {
                let start = start.saturating_sub(one.len());
                into[skipped + from_one.len()..skipped + count].copy_from_slice(&two[start..start + rest]);
            }
        };
        tempo.give(out, &source);
    }

    /// Takes the sound that's on away quickly: what comes next starts from silence.
    fn let_go(&mut self, rate: u32, channels: usize) {
        let frames = (FADE * f64::from(rate)) as usize;
        let sounds = self.playing && self.gain > 0.0 && self.has(frames, channels) && !self.over(channels);
        if sounds {
            let mut end = vec![0.0; frames * channels];
            self.take(&mut end, channels);
            for (at, frame) in end.chunks_exact_mut(channels).enumerate() {
                let left = self.gain * (1.0 - (at + 1) as f32 / frames as f32);
                frame.iter_mut().for_each(|sample| *sample *= left);
            }
            self.fading = end;
        }
        self.gain = 0.0;
    }

    /// Makes `out`, the sound from now on.
    fn make(&mut self, out: &mut [f32], rate: u32, channels: usize) {
        let frames = out.len() / channels;
        let on = self.playing && self.has(frames, channels) && !self.over(channels);
        self.marks.push_back(Mark {
            output: self.given_to,
            at: self.tempo.at(),
            speed: if on { self.tempo.pace() } else { 0.0 },
        });
        if on {
            self.take(out, channels);
            let step = 1.0 / (FADE * f64::from(rate)) as f32;
            for frame in out.chunks_exact_mut(channels) {
                if self.gain != self.volume {
                    self.gain += (self.volume - self.gain).clamp(-step, step);
                }
                if self.gain != 1.0 {
                    frame.iter_mut().for_each(|sample| *sample *= self.gain);
                }
            }
        } else {
            out.fill(0.0);
            self.gain = 0.0;
        }
        let ending = self.fading.len().min(out.len());
        out.iter_mut().zip(self.fading.drain(..ending)).for_each(|(sample, end)| *sample += end);
    }

    /// Where the sound the output plays as its frame `heard` is, in frames.
    fn heard(&self, heard: u64) -> f64 {
        let next = self.marks.iter().position(|mark| mark.output > heard).unwrap_or(self.marks.len());
        // After a jump nothing of the new place is heard yet.
        let Some(mark) = next.checked_sub(1).map(|at| self.marks[at]) else {
            return self.marks.front().map_or(self.tempo.at(), |mark| mark.at);
        };
        let at = mark.at + (heard - mark.output) as f64 * mark.speed;
        at.min(self.marks.get(next).map_or(self.tempo.at(), |mark| mark.at).max(mark.at))
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn frames(&self, seconds: f64) -> i64 {
        (seconds * f64::from(self.rate)).round() as i64
    }

    /// Keeps `samples`, and lets go of what's long past. Says whether the reading goes on.
    fn keep(&self, reading: u64, samples: &[f32]) -> bool {
        let mut state = self.state();
        if state.reading != reading || state.stopped {
            return false;
        }
        state.kept.extend(samples);
        let old = (state.tempo.at() as i64 - self.frames(BEHIND) - state.first).max(0);
        let old = (old as usize * self.channels).min(state.kept.len());
        // A little at a time isn't worth it.
        if old > self.frames(1.0) as usize * self.channels {
            state.kept.drain(..old);
            state.first += (old / self.channels) as i64;
        }
        true
    }

    /// Waits until more is wanted ahead. Says whether the reading goes on.
    async fn room(&self, reading: u64) -> bool {
        let mut full = AHEAD;
        loop {
            {
                let mut state = self.state();
                if state.reading != reading || state.stopped {
                    return false;
                }
                let ahead = state.end(self.channels) - state.tempo.at() as i64;
                state.waits = ahead > self.frames(full);
                if !state.waits {
                    return true;
                }
            }
            full = LOW;
            self.asked.notified().await;
        }
    }

    /// Keeps silence up to the frame `to`.
    async fn quiet(&self, reading: u64, mut from: i64, to: i64) -> bool {
        while from < to {
            let frames = (to - from).min(self.frames(1.0));
            if !self.room(reading).await || !self.keep(reading, &vec![0.0; frames as usize * self.channels]) {
                return false;
            }
            from += frames;
        }
        true
    }

    /// Reads one round from `from`, and says at which frame it ended; `None` when something else is wanted now.
    async fn round(&self, reading: u64, reader: &mut Reader, from: i64, own: &mut Option<Vec<f32>>) -> Option<i64> {
        let mut at = from;
        loop {
            if !self.room(reading).await {
                return None;
            }
            let mut samples = reader.next().await;
            let round = self.state().round;
            let left = round.map_or(usize::MAX, |round| (round - at).max(0) as usize * self.channels);
            let ends = samples.is_empty() || samples.len() >= left;
            samples.truncate(left);
            at += (samples.len() / self.channels) as i64;
            if let Some(whole) = own {
                whole.extend(&samples);
            }
            if own.as_ref().is_some_and(|whole| whole.len() > self.frames(AHEAD) as usize * self.channels) {
                *own = None;
            }
            if !self.keep(reading, &samples) {
                return None;
            }
            if ends {
                return Some(at);
            }
        }
    }

    /// Reads on for as long as the sound is used.
    async fn read(self: Arc<Shared>, ffmpeg: PathBuf, file: PathBuf, first: Reader) {
        let mut reader = Some(first);
        while let Some((reading, from)) = {
            let state = self.state();
            let from = state.in_round(state.end(self.channels));
            (!state.stopped).then_some((state.reading, from))
        } {
            self.rounds(reading, from, &ffmpeg, &file, reader.take()).await;
        }
    }

    /// Waits while nothing is to follow what's kept. Says whether the reading goes on.
    async fn on(&self, reading: u64) -> bool {
        loop {
            {
                let state = self.state();
                if state.reading != reading || state.stopped {
                    return false;
                }
                if !state.ended {
                    return true;
                }
            }
            self.asked.notified().await;
        }
    }

    /// One reading, until another is wanted: from the file's frame `from` to its end, then from its start again for as
    /// long as it repeats.
    async fn rounds(&self, reading: u64, mut from: i64, ffmpeg: &Path, file: &Path, mut first: Option<Reader>) {
        // A short file is kept whole, so repeating it takes no FFmpeg.
        let mut whole: Option<Vec<f32>> = None;
        while self.on(reading).await {
            let ended = if let Some(whole) = &whole {
                let mut on = true;
                for part in whole.chunks(CHUNK / BYTES / self.channels * self.channels) {
                    on = on && self.room(reading).await && self.keep(reading, part);
                }
                on.then_some((whole.len() / self.channels) as i64)
            } else {
                let opened = match first.take() {
                    Some(reader) => Ok(reader),
                    None => Reader::start(ffmpeg, file, from as f64 / f64::from(self.rate)).await,
                };
                let same = |reader: &Reader| (reader.rate, reader.channels) == (self.rate, self.channels);
                let mut own = (from == 0).then(Vec::new);
                let ended = match opened.ok().filter(same) {
                    Some(mut reader) => self.round(reading, &mut reader, from, &mut own).await,
                    // Past the end there's nothing to read.
                    None => Some(from),
                };
                whole = own.filter(|own| !own.is_empty());
                ended
            };
            let Some(at) = ended else { return };
            let round = {
                let mut state = self.state();
                if state.reading != reading {
                    return;
                }
                if at > from && state.round.is_none_or(|round| at < round) {
                    state.length = Some(at);
                }
                state.ended = !state.looping || at == 0;
                state.round.unwrap_or(at)
            };
            // At its end it waits: it may be set to repeat yet.
            if !self.on(reading).await || !self.quiet(reading, at, round).await {
                return;
            }
            from = 0;
        }
    }
}

// ── Public API ────────────────────────────
impl Played {
    /// Starts to read the first sound in `file`, paused at its start.
    pub async fn open(ffmpeg: &Path, file: &Path) -> Result<Played, String> {
        let reader = Reader::start(ffmpeg, file, 0.0).await?;
        let state = Mutex::new(State::new(reader.rate, reader.channels));
        let (rate, channels, said) = (reader.rate, reader.channels, reader.said);
        let shared = Arc::new(Shared { rate, channels, said, state, asked: Notify::new() });
        tokio::spawn(shared.clone().read(ffmpeg.into(), file.into(), reader));
        Ok(Played(shared))
    }

    pub fn rate(&self) -> u32 {
        self.0.rate
    }

    pub fn channels(&self) -> usize {
        self.0.channels
    }

    pub fn giver(&self) -> Giver {
        Giver(self.0.clone())
    }

    /// Its length in seconds: exact once it was read to its end.
    pub fn length(&self) -> Option<f64> {
        let known = self.0.state().length;
        known.map(|frames| frames as f64 / f64::from(self.0.rate)).or(self.0.said)
    }

    pub fn play(&self) {
        self.0.state().playing = true;
    }

    pub fn pause(&self) {
        let mut state = self.0.state();
        state.let_go(self.0.rate, self.0.channels);
        state.playing = false;
    }

    pub fn is_playing(&self) -> bool {
        self.0.state().playing
    }

    /// Whether there's enough read to go on.
    pub fn is_ready(&self) -> bool {
        self.0.state().has(self.0.frames(READY) as usize, self.0.channels)
    }

    /// Goes to `seconds` into the file.
    pub fn seek(&self, seconds: f64) {
        let mut state = self.0.state();
        state.let_go(self.0.rate, self.0.channels);
        state.marks.clear();
        let to = self.0.frames(seconds.max(0.0));
        // The same place in the round that plays.
        let start = state.tempo.at() - state.in_file(state.tempo.at());
        let near = to + start.round() as i64;
        let end = state.end(self.0.channels);
        if near >= state.first && (near < end || state.ended && near == end) {
            state.tempo.jump(near);
        } else {
            state.kept.clear();
            (state.first, state.ended) = (to, false);
            state.reading += 1;
            state.tempo.jump(to);
        }
        drop(state);
        self.0.asked.notify_one();
    }

    /// From the next few milliseconds on, at its own pitch.
    pub fn set_speed(&self, speed: f64) {
        self.0.state().tempo.set_factor(speed);
    }

    /// From 0 to 1.
    pub fn set_volume(&self, volume: f32) {
        self.0.state().volume = volume.clamp(0.0, 1.0);
    }

    /// Starts over at its end, for as long as it's on.
    pub fn set_looping(&self, looping: bool) {
        let mut state = self.0.state();
        if state.looping == looping {
            return;
        }
        let at = state.tempo.at();
        state.looping = looping;
        if looping {
            state.ended = false;
        } else if let Some(round) = state.round.or(state.length).filter(|round| *round > 0) {
            // What was read past the end of this round goes.
            let end = (at / round as f64).floor() as i64 * round + round;
            if end < state.end(self.0.channels) {
                let left = (end - state.first).max(0) as usize * self.0.channels;
                state.kept.truncate(left);
                state.ended = true;
                // It's read again from there when it's set to repeat again.
                state.reading += 1;
            }
        }
        drop(state);
        self.0.asked.notify_one();
    }

    /// Each round takes `seconds`, as the picture it belongs to does: with silence after the sound, or without its end.
    pub fn set_round(&self, seconds: f64) {
        let round = self.0.frames(seconds);
        self.0.state().round = (round > 0).then_some(round);
    }

    /// Where the output's frame `heard` is in the file, in seconds.
    pub fn heard(&self, heard: u64) -> f64 {
        let state = self.0.state();
        state.in_file(state.heard(heard)) / f64::from(self.0.rate)
    }

    /// How fast that was given: a new speed is heard only once the output has played what it had.
    pub fn heard_speed(&self, heard: u64) -> f64 {
        let state = self.0.state();
        let mark = state.marks.iter().take_while(|mark| mark.output <= heard).last();
        mark.map(|mark| mark.speed).filter(|speed| *speed > 0.0).unwrap_or(state.tempo.factor())
    }

    /// Whether the output's frame `heard` is past the sound's end.
    pub fn is_over(&self, heard: u64) -> bool {
        let state = self.0.state();
        state.over(self.0.channels) && state.heard(heard) >= state.end(self.0.channels) as f64
    }
}

impl Drop for Played {
    fn drop(&mut self) {
        self.0.state().stopped = true;
        self.0.asked.notify_one();
    }
}

impl Giver {
    /// Fills `out` with what the output plays from its frame `output` on: silence when nothing plays.
    pub fn give(&self, out: &mut [f32], output: u64) {
        let (rate, channels) = (self.0.rate, self.0.channels);
        let mut state = self.0.state();
        // What the device didn't take, or dropped before it was heard, is asked for again.
        let again = usize::try_from(state.given_to.saturating_sub(output)).unwrap_or(0) * channels;
        let again = again.min(state.given.len());
        let old = again.min(out.len());
        let from = state.given.len() - again;
        out.iter_mut().zip(state.given.range(from..from + old)).for_each(|(sample, given)| *sample = *given);
        if state.given_to < output {
            state.given_to = output;
        }
        let new = &mut out[old..];
        if new.is_empty() {
            return;
        }
        state.make(new, rate, channels);
        state.given.extend(new.iter());
        state.given_to += (new.len() / channels) as u64;
        let extra = state.given.len().saturating_sub((GIVEN * f64::from(rate)) as usize * channels);
        state.given.drain(..extra);
        let oldest = state.given_to.saturating_sub((GIVEN * f64::from(rate)) as u64);
        while state.marks.get(1).is_some_and(|mark| mark.output < oldest) {
            state.marks.pop_front();
        }
        let ahead = state.end(channels) - state.tempo.at() as i64;
        let wake = state.waits && !state.ended && ahead < self.0.frames(LOW);
        drop(state);
        if wake {
            self.0.asked.notify_one();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// A sound of one channel that isn't read from a file: its samples say where they are.
    fn ramp(frames: usize) -> Played {
        let mut state = State::new(RATE, 1);
        state.kept = (0..frames).map(|at| at as f32 / 1e6).collect();
        (state.ended, state.length) = (true, Some(frames as i64));
        Played(Arc::new(Shared { rate: RATE, channels: 1, said: None, state: Mutex::new(state), asked: Notify::new() }))
    }

    /// Gives `frames` in the pieces a device asks for, from the output's frame `at` on.
    fn give(played: &Played, at: &mut u64, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0; frames];
        for part in out.chunks_mut(480) {
            played.giver().give(part, *at);
            *at += part.len() as u64;
        }
        out
    }

    #[test]
    fn reads_the_length() {
        assert_eq!(duration("  Duration: 01:02:03.50, start: 0.000000, bitrate: 128 kb/s"), Some(3723.5));
        assert_eq!(duration("  Duration: N/A, bitrate: N/A"), None);
        assert_eq!(duration("  Stream #0:0: Audio"), None);
    }

    #[test]
    fn plays_the_samples_as_they_are_after_a_short_fade() {
        let (played, mut at) = (ramp(48_000), 0);
        assert!(give(&played, &mut at, 480).iter().all(|sample| *sample == 0.0), "paused at first");
        played.play();
        let out = give(&played, &mut at, 4_800);
        assert!(out[0].abs() < out[1].abs() + 1e-9);
        assert!((240..4_800).all(|frame| out[frame] == frame as f32 / 1e6));
        // What was heard so far: 480 of silence, then this many.
        assert_eq!(played.heard(480 + 2_400), 0.05);
        assert_eq!(played.heard(100), 0.0);
        played.set_speed(2.0);
        let before = at;
        give(&played, &mut at, 480);
        assert_eq!([played.heard_speed(before - 1), played.heard_speed(before)], [1.0, 2.0]);
    }

    #[test]
    fn what_the_device_asks_for_again_is_the_same() {
        let (played, mut at) = (ramp(48_000), 0);
        played.play();
        let out = give(&played, &mut at, 4_800);
        let mut again = 4_320;
        assert_eq!(give(&played, &mut again, 480), out[4_320..]);
        assert_eq!(give(&played, &mut again, 1)[0], 4_800.0 / 1e6);
    }

    #[test]
    fn pauses_jumps_and_mutes_without_a_click() {
        let played = {
            let mut state = State::new(RATE, 1);
            state.kept = (0..5 * RATE).map(|at| (at as f32 * 0.03).sin() * 0.5).collect();
            (state.ended, state.length) = (true, Some(5 * i64::from(RATE)));
            let shared = Shared { rate: RATE, channels: 1, said: None, state: Mutex::new(state), asked: Notify::new() };
            Played(Arc::new(shared))
        };
        let mut at = 0;
        let mut out = Vec::new();
        let steps: [fn(&Played); 9] = [
            Played::play,
            Played::pause,
            Played::play,
            |played| played.seek(2.0),
            |played| played.set_volume(0.0),
            |played| played.set_volume(1.0),
            |played| played.set_speed(2.0),
            |played| played.seek(0.5),
            |played| played.set_speed(1.0),
        ];
        for step in steps {
            step(&played);
            out.extend(give(&played, &mut at, 2_400));
        }
        // The steepest the wave gets by itself, and what a fade of 5 ms adds.
        let most = 0.5 * 0.03 + 0.5 / 240.0 * 2.0;
        let step = out.windows(2).map(|two| (two[1] - two[0]).abs()).fold(0.0, f32::max);
        assert!(step < most, "{step} against {most}");
    }

    #[test]
    fn ends_when_the_last_of_it_was_heard() {
        let (played, mut at) = (ramp(4_800), 0);
        played.play();
        give(&played, &mut at, 9_600);
        assert!(!played.is_over(4_799));
        assert!(played.is_over(4_801));
        assert_eq!(played.heard(9_000), 0.1);
    }

    /// Reads made sounds with FFmpeg. Needs it in `SCRAPPY_TOOLS` or on the `PATH`; run with `--ignored`.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs FFmpeg"]
    async fn plays_a_file_to_its_end_jumps_and_repeats() {
        let toolbox = tools::Toolbox::new(std::env::var("SCRAPPY_TOOLS").unwrap_or_default().into());
        let ffmpeg = toolbox.locate(tools::Tool::Ffmpeg).1.expect("FFmpeg");
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("steps.wav");
        // As loud as the time: 0.01 a second.
        let made = tools::command(&ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "aevalsrc=t/100:s=48000:d=60"])
            .args(["-c:a", "pcm_f32le"])
            .arg(&file)
            .status()
            .await
            .unwrap();
        assert!(made.success());
        let played = Played::open(&ffmpeg, &file).await.unwrap();
        assert_eq!((played.rate(), played.channels(), played.length()), (RATE, 1, Some(60.0)));
        played.play();
        let mut at = 0;
        // Waits until it's read, then says where it plays, by how loud it is.
        let place = async |played: &Played, at: &mut u64| {
            for _ in 0..400 {
                let last = give(played, at, 960)[959];
                if last > 0.0 {
                    return last * 100.0;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("nothing came");
        };
        assert!(place(&played, &mut at).await < 0.1);
        // Within what's kept, and far from it, also backwards.
        for to in [9.0, 55.0, 3.0, 40.0, 38.0] {
            played.seek(to);
            let found = place(&played, &mut at).await;
            assert!((found - to as f32 - 0.02).abs() < 0.002, "{to}: {found}");
        }
        // Over the end and round again, without a gap.
        played.set_looping(true);
        played.seek(59.9);
        assert!(place(&played, &mut at).await > 59.9);
        tokio::time::sleep(Duration::from_millis(500)).await;
        let over = give(&played, &mut at, 9_600);
        let turn = over.windows(2).position(|two| two[1] < two[0]).expect("it starts over");
        assert!(over[turn] > 0.5999 && over[turn + 1] < 0.0001, "{} then {}", over[turn], over[turn + 1]);
        assert!((over[9_599] * 100.0 - (9_599 - turn) as f32 / 48_000.0).abs() < 0.001);
        // Off again: it ends with this round, and once more on it goes round.
        played.set_looping(false);
        played.seek(59.95);
        assert!(place(&played, &mut at).await > 59.9);
        give(&played, &mut at, 9_600);
        assert!(played.is_over(at));
        played.set_looping(true);
        assert!(place(&played, &mut at).await < 1.0);
        // The same twice as fast.
        played.set_speed(2.0);
        played.seek(59.8);
        assert!(place(&played, &mut at).await > 59.7);
        tokio::time::sleep(Duration::from_millis(500)).await;
        give(&played, &mut at, 9_600);
        assert!((played.heard(at) - 0.24).abs() < 0.001, "{}", played.heard(at));
        played.set_looping(false);
        played.seek(59.8);
        assert!(place(&played, &mut at).await > 59.7);
        assert!(!played.is_over(at));
        // It's read anew, and over only once FFmpeg is.
        tokio::time::sleep(Duration::from_millis(500)).await;
        give(&played, &mut at, 9_600);
        assert!(played.is_over(at));
        assert_eq!(played.heard(at), 60.0);
    }
}

//! Sound: a file's sound as plain numbers, for the duplicate finder (ADR-0047): one channel, read a piece at a time as
//! FFmpeg decodes it, and what ffprobe says of its codec and bitrate.

// ── Imports ───────────────────────────────
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use tokio::io::AsyncReadExt;
use tokio::process::ChildStdout;

use crate::tools;

// ── Constants ─────────────────────────────
/// Samples a second. Enough for what's compared, which is under 4 kHz.
pub const SOUND_RATE: usize = 11_025;
/// FFmpeg gives nothing for this long: the file holds it up.
const STALLED: Duration = Duration::from_secs(30);
const FACTS_TIMEOUT: Duration = Duration::from_secs(30);
const BYTES: usize = size_of::<f32>();

// ── Types ─────────────────────────────────
/// A file's samples, from its start on. Dropping it ends FFmpeg.
pub struct Samples(Source);

enum Source {
    Tool {
        out: ChildStdout,
        _run: Box<tools::Started>,
    },
    #[cfg(test)]
    Memory(std::vec::IntoIter<f32>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SoundFacts {
    /// As ffprobe names it: `mp3`, `flac`.
    pub codec: String,
    /// What the file takes a second; for a lossless one, what its sound takes unpacked.
    pub kbps: u32,
}

#[derive(Deserialize)]
struct Probed {
    #[serde(default)]
    streams: Vec<Stream>,
    format: Option<Container>,
}

#[derive(Deserialize)]
struct Stream {
    codec_name: Option<String>,
    bit_rate: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u32>,
    bits_per_sample: Option<u32>,
    bits_per_raw_sample: Option<String>,
}

#[derive(Deserialize)]
struct Container {
    bit_rate: Option<String>,
}

// ── Private helpers ───────────────────────
fn parse(json: &str) -> Option<SoundFacts> {
    let probed: Probed = serde_json::from_str(json).ok()?;
    let stream = probed.streams.into_iter().next()?;
    let number = |text: Option<String>| text.and_then(|text| text.parse::<u64>().ok()).filter(|n| *n > 0);
    let codec = stream.codec_name?;
    let bits = if is_lossless(&codec) {
        let depth = number(stream.bits_per_raw_sample).or(stream.bits_per_sample.map(u64::from).filter(|n| *n > 0));
        number(stream.sample_rate)? * u64::from(stream.channels?) * depth.unwrap_or(16)
    } else {
        // An Ogg file's streams don't say theirs.
        number(stream.bit_rate).or(number(probed.format.and_then(|format| format.bit_rate)))?
    };
    Some(SoundFacts { codec, kbps: u32::try_from((bits + 500) / 1000).unwrap_or(u32::MAX) })
}

// ── Public API ────────────────────────────
/// Whether `codec` keeps the sound as it was.
pub fn is_lossless(codec: &str) -> bool {
    codec.starts_with("pcm_") || ["flac", "alac", "wavpack", "ape", "tta", "wmalossless"].contains(&codec)
}

/// The codec and bitrate of the first sound in `file`; `None` when there's none, or it can't be read.
pub async fn sound_facts(ffprobe: &Path, file: &Path) -> Option<SoundFacts> {
    const ASKED: &str =
        "stream=codec_name,bit_rate,sample_rate,channels,bits_per_sample,bits_per_raw_sample:format=bit_rate";
    let mut command = tools::command(ffprobe);
    command.args(["-v", "error", "-select_streams", "a:0", "-show_entries", ASKED, "-of", "json"]).arg(file);
    let output = tokio::time::timeout(FACTS_TIMEOUT, tools::output(&mut command)).await.ok()?.ok()?;
    parse(&String::from_utf8_lossy(&output.stdout))
}

impl Samples {
    /// Starts to read the first sound in `file`.
    pub fn read(ffmpeg: &Path, file: &Path) -> Result<Samples, String> {
        let mut command = tools::command(ffmpeg);
        command.args(["-hide_banner", "-loglevel", "quiet", "-nostdin", "-protocol_whitelist", "file,pipe"]);
        command.args(["-threads", "1"]).arg("-i").arg(file).args(["-map", "0:a:0", "-vn", "-ac", "1"]);
        command.args(["-ar", &SOUND_RATE.to_string(), "-f", "f32le", "pipe:1"]);
        command.stdout(Stdio::piped()).stderr(Stdio::null());
        let mut run = tools::start(&mut command).map_err(|e| format!("FFmpeg didn't start: {e}"))?;
        let out = run.child.stdout.take().ok_or("FFmpeg gives no output.")?;
        Ok(Samples(Source::Tool { out, _run: Box::new(run) }))
    }

    #[cfg(test)]
    pub fn of(samples: Vec<f32>) -> Samples {
        Samples(Source::Memory(samples.into_iter()))
    }

    /// The next `count` samples; fewer once the sound has ended.
    pub async fn next(&mut self, count: usize) -> Vec<f32> {
        let out = match &mut self.0 {
            Source::Tool { out, .. } => out,
            #[cfg(test)]
            Source::Memory(left) => return left.take(count).collect(),
        };
        let mut bytes = vec![0; count * BYTES];
        let mut filled = 0;
        while filled < bytes.len() {
            match tokio::time::timeout(STALLED, out.read(&mut bytes[filled..])).await {
                Ok(Ok(read)) if read > 0 => filled += read,
                _ => break,
            }
        }
        let samples = bytes[..filled].as_chunks::<BYTES>().0.iter().map(|b| f32::from_le_bytes(*b));
        // A broken file can hold numbers that are none.
        samples.map(|sample| if sample.is_finite() { sample.clamp(-8.0, 8.0) } else { 0.0 }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Samples, SoundFacts, parse};

    #[test]
    fn reads_the_codec_and_bitrate() {
        let facts = |json: &str| parse(json).map(|SoundFacts { codec, kbps }| (codec, kbps));
        let mp3 = r#"{"streams":[{"codec_name":"mp3","sample_rate":"44100","channels":2,"bit_rate":"320000"}],
            "format":{"bit_rate":"331000"}}"#;
        assert_eq!(facts(mp3), Some(("mp3".into(), 320)), "without its cover picture");
        let ogg = r#"{"streams":[{"codec_name":"opus","sample_rate":"48000"}],"format":{"bit_rate":"129400"}}"#;
        assert_eq!(facts(ogg), Some(("opus".into(), 129)));
        let flac = r#"{"streams":[{"codec_name":"flac","sample_rate":"96000","channels":2,"bits_per_sample":0,
            "bits_per_raw_sample":"24"}],"format":{"bit_rate":"2900000"}}"#;
        assert_eq!(facts(flac), Some(("flac".into(), 4608)));
        let wav = r#"{"streams":[{"codec_name":"pcm_s16le","sample_rate":"44100","channels":2,"bits_per_sample":16}]}"#;
        assert_eq!(facts(wav), Some(("pcm_s16le".into(), 1411)));
        assert_eq!(facts(r#"{"streams":[]}"#), None);
        assert_eq!(facts("not json"), None);
    }

    #[tokio::test]
    async fn gives_what_is_left_at_the_end() {
        let mut samples = Samples::of(vec![0.5; 5]);
        assert_eq!(samples.next(3).await.len(), 3);
        assert_eq!(samples.next(3).await.len(), 2);
        assert!(samples.next(3).await.is_empty());
    }
}

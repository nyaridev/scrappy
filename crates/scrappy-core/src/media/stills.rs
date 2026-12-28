//! Stills: small square pictures of a library file, for the NSFW check (ADR-0046): a picture itself, or frames spread
//! over a video. The common picture types are read here, the rest by FFmpeg.

// ── Imports ───────────────────────────────
use std::path::Path;
use std::time::Duration;

use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader};

use super::inspect;
use crate::tools::{self, Tool, Toolbox};

// ── Constants ─────────────────────────────
const TIMEOUT: Duration = Duration::from_secs(30);
/// How many frames a video gives, each from the middle of its share.
const FRAMES: u32 = 6;
/// A video shorter than this, in seconds, or without a length gives its first frame.
const SHORT: f64 = 1.0;

// ── Private helpers ───────────────────────
/// The picture cut to a square around its middle, as rows of red, green and blue; blocks while it's read.
fn picture(file: &Path, side: u32) -> Option<Vec<u8>> {
    let mut decoder = ImageReader::open(file).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let turned = decoder.orientation().ok();
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(turned) = turned {
        picture.apply_orientation(turned);
    }
    Some(picture.resize_to_fill(side, side, FilterType::CatmullRom).into_rgb8().into_raw())
}

/// The same with FFmpeg, from `at` seconds in.
async fn frame(ffmpeg: &Path, file: &Path, at: f64, side: u32) -> Option<Vec<u8>> {
    let mut command = tools::command(ffmpeg);
    command.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-protocol_whitelist", "file,pipe"]);
    let fill = format!("scale={side}:{side}:force_original_aspect_ratio=increase:flags=bicubic,crop={side}:{side}");
    command.args(["-ss", &format!("{at:.2}")]).arg("-i").arg(file);
    command.args(["-frames:v", "1", "-an", "-vf", &fill, "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"]);
    let output = tokio::time::timeout(TIMEOUT, tools::output(&mut command)).await.ok()?.ok()?;
    (output.stdout.len() == (side * side * 3) as usize).then_some(output.stdout)
}

// ── Public API ────────────────────────────
/// The pictures of `file`, `side` pixels each way: one, or a video's frames. Empty when it can't be read; `None` when
/// that takes FFmpeg and there's none.
pub async fn stills(toolbox: &Toolbox, file: &Path, video: bool, side: u32) -> Option<Vec<Vec<u8>>> {
    if !video {
        let own = file.to_path_buf();
        if let Ok(Some(picture)) = tokio::task::spawn_blocking(move || picture(&own, side)).await {
            return Some(vec![picture]);
        }
    }
    let ffmpeg = toolbox.locate(Tool::Ffmpeg).1?;
    let length = match toolbox.program(Tool::Ffmpeg, "ffprobe").filter(|_| video) {
        Some(ffprobe) => inspect::inspect(&ffprobe, file).await.ok().and_then(|info| info.duration),
        None => None,
    };
    let times: Vec<f64> = match length.filter(|length| *length >= SHORT) {
        Some(length) => (0..FRAMES).map(|n| length * (f64::from(n) + 0.5) / f64::from(FRAMES)).collect(),
        None => vec![0.0],
    };
    let mut found = Vec::new();
    for at in times {
        found.extend(frame(&ffmpeg, file, at, side).await);
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::{picture, stills};
    use crate::tools::Toolbox;
    use image::{Rgb, RgbImage};

    #[test]
    fn cuts_a_picture_to_its_middle() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("wide.png");
        // Red at both ends, blue in the middle.
        let wide =
            RgbImage::from_fn(
                300,
                100,
                |x, _| if (100..200).contains(&x) { Rgb([0, 0, 255]) } else { Rgb([255, 0, 0]) },
            );
        wide.save(&file).unwrap();
        let cut = picture(&file, 10).unwrap();
        assert_eq!(cut.len(), 300);
        assert!(cut.chunks(3).skip(3).step_by(10).all(|pixel| pixel == [0, 0, 255]), "{cut:?}");
        std::fs::write(&file, "not a picture").unwrap();
        assert_eq!(picture(&file, 10), None);
    }

    /// Takes the frames of a made video, and a picture only FFmpeg reads. Needs FFmpeg in `SCRAPPY_TOOLS` or on the
    /// `PATH`; run with `cargo test -p scrappy-core -- --ignored`.
    #[tokio::test]
    #[ignore = "needs FFmpeg"]
    async fn takes_frames_with_ffmpeg() {
        let toolbox = Toolbox::new(std::env::var("SCRAPPY_TOOLS").unwrap_or_default().into());
        let ffmpeg = toolbox.locate(crate::tools::Tool::Ffmpeg).1.expect("FFmpeg");
        let dir = tempfile::tempdir().unwrap();
        for (source, seconds, name) in
            [("testsrc=size=640x360:rate=10", "4", "clip.mp4"), ("testsrc=size=90x160", "0.04", "one.avif")]
        {
            let made = crate::tools::command(&ffmpeg)
                .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", source, "-t", seconds, "-y"])
                .arg(dir.path().join(name))
                .status()
                .await
                .unwrap();
            assert!(made.success(), "{name}");
        }
        let frames = stills(&toolbox, &dir.path().join("clip.mp4"), true, 32).await.unwrap();
        assert_eq!(frames.len(), 6);
        assert!(frames.windows(2).all(|two| two[0] != two[1]), "from different moments");
        assert_eq!(stills(&toolbox, &dir.path().join("one.avif"), false, 32).await.unwrap().len(), 1);
        assert!(stills(&toolbox, &dir.path().join("gone.mp4"), true, 32).await.unwrap().is_empty());
    }
}

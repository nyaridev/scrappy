//! Shown copy: a library file the system can't show or play itself, made into one it can by FFmpeg: Ogg sound on Windows,
//! WebM and MKV on macOS, AVIF and TIFF pictures. The copy is temporary; the library file stays as it is.

// ── Imports ───────────────────────────────
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::engine;
use crate::library::{self, MediaView};
use crate::tools::{self, Tool, Toolbox};

// ── Types ─────────────────────────────────
/// How the copy is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remake {
    /// The same picture or sound in another container: done at once, but the system may not know the codec either.
    Repack,
    /// Encoded again, to what every system plays: takes a part of a long video's length.
    Encode,
}

/// The copy; its file goes with it.
#[derive(Debug)]
pub struct ShownCopy {
    pub path: PathBuf,
    _dir: TempDir,
}

// ── Private helpers ───────────────────────
/// The copy's file name, and what FFmpeg makes it with.
fn recipe(view: MediaView, how: Remake) -> (&'static str, &'static [&'static str]) {
    match (view, how) {
        (MediaView::Picture, _) => ("picture.png", &["-frames:v", "1", "-update", "1"]),
        // Windows plays Ogg's codecs, but not from an Ogg file.
        (MediaView::Audio, Remake::Repack) if cfg!(windows) => ("sound.webm", &["-map", "0:a:0", "-c:a", "copy"]),
        (MediaView::Audio, _) => ("sound.m4a", &["-map", "0:a:0", "-c:a", "aac", "-b:a", "192k"]),
        (MediaView::Video, Remake::Repack) => {
            ("video.mp4", &["-map", "0:v:0", "-map", "0:a:0?", "-c:v", "copy", "-c:a", "aac"])
        }
        #[rustfmt::skip]
        (MediaView::Video, Remake::Encode) => ("video.mp4", &[
            "-map", "0:v:0", "-map", "0:a:0?", "-vf", "scale='min(1920,iw)':-2", "-c:v", "libx264", "-preset", "veryfast",
            "-crf", "20", "-pix_fmt", "yuv420p", "-c:a", "aac",
        ]),
    }
}

// ── Public API ────────────────────────────
/// Makes a copy of the library file at `path` (relative to `root`) that the system can show. Dropping the work stops
/// FFmpeg and leaves nothing behind.
pub async fn shown_copy(
    toolbox: &Toolbox,
    root: &Path,
    path: &str,
    view: MediaView,
    how: Remake,
) -> Result<ShownCopy, String> {
    let file = library::locate(root, path)?;
    let ffmpeg = toolbox.locate(Tool::Ffmpeg).1.ok_or("FFmpeg isn't installed.")?;
    let dir = tempfile::Builder::new().prefix("scrappy-view-").tempdir();
    let dir = dir.map_err(|e| format!("Can't make a copy to show: {e}"))?;
    let (name, args) = recipe(view, how);
    let out = dir.path().join(name);
    let mut command = tools::command(&ffmpeg);
    // The file can't make FFmpeg open anything but files.
    command.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-protocol_whitelist", "file", "-i"]);
    let ran = tools::output(command.arg(&file).args(args).arg("-y").arg(&out)).await;
    let ran = ran.map_err(|e| format!("FFmpeg didn't start: {e}"))?;
    if !ran.status.success() {
        let said: Vec<String> = String::from_utf8_lossy(&ran.stderr).lines().map(Into::into).collect();
        return Err(format!("FFmpeg couldn't convert it: {}", engine::error_text(&said)));
    }
    Ok(ShownCopy { path: out, _dir: dir })
}

#[cfg(test)]
mod tests {
    use super::{Remake, shown_copy};
    use crate::library::MediaView;
    use crate::tools::{Tool, Toolbox};

    /// Makes an Ogg sound, a Theora video and a TIFF with FFmpeg, then a copy of each. `SCRAPPY_TOOLS` names a tools
    /// folder that has FFmpeg; run with `cargo test -p scrappy-core -- --ignored`.
    #[tokio::test]
    #[ignore = "needs FFmpeg in SCRAPPY_TOOLS"]
    async fn makes_copies_the_system_shows() {
        let toolbox = Toolbox::new(std::env::var("SCRAPPY_TOOLS").expect("SCRAPPY_TOOLS").into());
        let ffmpeg = toolbox.locate(Tool::Ffmpeg).1.expect("FFmpeg");
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let files = [
            ("sine=duration=1", "sound.ogg", MediaView::Audio, Remake::Repack),
            ("sine=duration=1", "sound.opus", MediaView::Audio, Remake::Encode),
            ("testsrc=duration=1:size=320x180", "video.mkv", MediaView::Video, Remake::Repack),
            ("testsrc=duration=1:size=320x180", "video.ogv", MediaView::Video, Remake::Encode),
            ("testsrc=duration=0.04:size=320x180", "picture.tiff", MediaView::Picture, Remake::Repack),
        ];
        for (source, name, view, how) in files {
            let args = ["-loglevel", "error", "-f", "lavfi", "-i", source];
            let made = crate::tools::command(&ffmpeg).args(args).arg(root.join(name)).status().await.unwrap();
            assert!(made.success(), "{name}");
            let copy = shown_copy(&toolbox, root, name, view, how).await.unwrap();
            let path = copy.path.clone();
            assert!(path.metadata().unwrap().len() > 0, "{name}");
            drop(copy);
            assert!(!path.exists(), "{name}: it's gone with its owner");
        }
    }
}

//! Viewing: what the Gallery's viewer does with a library file, by its extension (ADR-0023). What the system can't show
//! or play itself, `media::shown_copy` makes into something it can.

// ── Imports ───────────────────────────────
use serde::Serialize;
use ts_rs::TS;

// ── Constants ─────────────────────────────
const PICTURE: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp", "svg", "avif", "tif", "tiff"];
const VIDEO: &[&str] = &["mp4", "m4v", "webm", "mov", "mkv", "ogv", "avi", "flv", "ts", "wmv"];
const AUDIO: &[&str] = &["mp3", "m4a", "aac", "ogg", "opus", "oga", "flac", "wav", "weba", "wma"];

// ── Types ─────────────────────────────────
/// What the viewer does with a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum MediaView {
    /// Shown whole.
    Picture,
    /// Played.
    Video,
    Audio,
}

// ── Public API ────────────────────────────
/// What the viewer can do with the file at `path`; `None`: it opens in its app.
pub(super) fn view_of(path: &str) -> Option<MediaView> {
    let ext = path.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase())?;
    let known = [(PICTURE, MediaView::Picture), (VIDEO, MediaView::Video), (AUDIO, MediaView::Audio)];
    known.into_iter().find(|(types, _)| types.contains(&ext.as_str())).map(|(_, view)| view)
}

#[cfg(test)]
mod tests {
    use super::{MediaView, view_of};

    #[test]
    fn says_what_the_viewer_does() {
        assert_eq!(view_of("a/b.JPG"), Some(MediaView::Picture));
        assert_eq!(view_of("a/b.mkv"), Some(MediaView::Video));
        assert_eq!(view_of("a/b.opus"), Some(MediaView::Audio));
        assert_eq!(view_of("a/b.pdf"), None);
        assert_eq!(view_of("a.mp4/notes"), None);
    }
}

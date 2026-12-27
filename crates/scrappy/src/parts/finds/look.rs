//! Look: each type of find's name, icon, badge color and what it is. The name always shows, so color is never the only
//! signal.

// ── Imports ───────────────────────────────
use iro_ui::rune::Icon;
use iro_ui::{BadgeTone, icons};
use scrappy_core::grab::FindKind;

// ── Types ─────────────────────────────────
pub struct KindLook {
    pub kind: FindKind,
    pub label: &'static str,
    pub icon: &'static Icon,
    pub tone: BadgeTone,
    /// What the type holds, on hover.
    pub about: &'static str,
}

// ── Public API ────────────────────────────
/// Every type, in the order the filters list them.
pub static KINDS: [KindLook; 5] = [
    KindLook {
        kind: FindKind::Video,
        label: "Video",
        icon: &icons::PLAY,
        tone: BadgeTone::Accent,
        about: "Video files: MP4, WebM, MOV and the like.",
    },
    KindLook {
        kind: FindKind::Stream,
        label: "Stream",
        icon: &icons::BROADCAST,
        tone: BadgeTone::Warning,
        about: "Video sent in pieces (HLS or DASH), saved as one MP4 through yt-dlp.",
    },
    KindLook {
        kind: FindKind::Audio,
        label: "Audio",
        icon: &icons::AUDIO_BARS,
        tone: BadgeTone::Info,
        about: "Sound files: MP3, M4A, OGG, WAV and the like.",
    },
    KindLook {
        kind: FindKind::Image,
        label: "Image",
        icon: &icons::IMAGE,
        tone: BadgeTone::Success,
        about: "Pictures: JPEG, PNG, WebP, GIF, AVIF, SVG and the like.",
    },
    KindLook {
        kind: FindKind::Other,
        label: "File",
        icon: &icons::FILE,
        tone: BadgeTone::Neutral,
        about: "Other downloads: PDFs, archives (ZIP, RAR, 7z), documents, installers and 3D models.",
    },
];

pub fn look_of(kind: FindKind) -> &'static KindLook {
    KINDS.iter().find(|look| look.kind == kind).expect("every type is listed")
}

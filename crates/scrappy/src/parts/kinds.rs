//! Kinds: the words and icon of each kind of file the catalog keeps (ADR-0004).

// ── Imports ───────────────────────────────
use iro_ui::icons;
use iro_ui::rune::Icon;

// ── Types ─────────────────────────────────
#[derive(Clone, Copy)]
pub struct Kind<'a> {
    /// For a group: "Videos".
    pub label: &'a str,
    /// For one file: "Video".
    pub one: &'a str,
    pub icon: &'static Icon,
}

// ── Public API ────────────────────────────
/// The kind's words and icon; an unknown kind shows its own name.
pub fn kind(name: &str) -> Kind<'_> {
    let (label, one, icon) = match name {
        "video" => ("Videos", "Video", &icons::PLAY),
        "audio" => ("Audio", "Audio", &icons::AUDIO_BARS),
        "social" => ("Social", "Social", &icons::PLAY),
        "image" => ("Images", "Image", &icons::IMAGE),
        "file" => ("Files", "File", &icons::FILE),
        "site" => ("Sites", "Site", &icons::GLOBE),
        other => (other, other, &icons::FILE),
    };
    Kind { label, one, icon }
}

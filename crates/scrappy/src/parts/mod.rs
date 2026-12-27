//! Parts: what several pages are made of.

pub mod fields;
pub mod files;
mod kinds;
pub mod menu;
pub mod room;
mod stop;
mod thumb;
pub mod tile;

pub use kinds::kind;
pub use stop::stop_button;
pub use thumb::Thumb;

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, row};
use iro_ui::style::Look;
use iro_ui::{Panel, SectionTitle, Within};

use crate::theme::{px, words};

// ── Public API ────────────────────────────
/// A section's title at the left, what goes with it at the right.
pub fn head(look: &impl Within, title: SectionTitle, end: Option<El>) -> El {
    let gap = px(look, "--iro-space-3");
    row().w_full().gap(gap).items_center().justify_between().child(title.build(look)).children(end)
}

/// Quiet words beside or under something.
pub fn note(within: &impl Within, s: impl Into<String>) -> El {
    words(within, s, "--iro-text-sm", "--iro-fg-3")
}

/// A card with `inside` under each other.
pub fn card(look: &Look, inside: Vec<El>) -> El {
    let gap = px(look, "--iro-space-4");
    Panel::new().build(look, |_| iro_ui::rune::col().w_full().gap(gap).children(inside)).w_full()
}

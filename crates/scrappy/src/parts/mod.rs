//! Parts: what several pages are made of.

pub mod ends;
pub mod fields;
pub mod files;
pub mod finds;
pub mod folder;
mod kinds;
pub mod leaving;
pub mod menu;
pub mod nsfw;
pub mod picked;
mod readout;
pub mod room;
pub mod rows;
mod stop;
mod thumb;
pub mod tile;
pub mod typed;

pub use kinds::kind;
pub use readout::calm;
pub use stop::stop_button;
pub use thumb::Thumb;

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, ScrollSpec, col, row};
use iro_ui::style::Look;
use iro_ui::{Button, EmptyState, Panel, SectionTitle, Variant, Within, icons};

use crate::app::{self, App, View};
use crate::format;
use crate::theme::{px, words};

// ── Public API ────────────────────────────
/// A section's title at the left, what goes with it at the right.
pub fn head(look: &impl Within, title: SectionTitle, end: Option<El>) -> El {
    let gap = px(look, "--iro-space-3");
    row()
        .w_full()
        .h(px(look, "--iro-control-sm"))
        .gap(gap)
        .items_center()
        .justify_between()
        .child(title.build(look))
        .children(end)
}

/// The button that downloads what's picked in a list: `Download 12`.
pub fn download_button(key: &str, picked: usize, starting: bool, off: bool) -> Button {
    let label = if picked > 0 { format!("Download {}", format::number(picked as u64)) } else { "Download".into() };
    let button = Button::new(label).key(format!("download-{key}")).icon(&icons::DOWNLOAD).variant(Variant::Primary);
    button.loading(starting).disabled(off)
}

/// What's in a dialog, scrolling once the window is too low for all of it.
// shortcut: iro-ui's Dialog keeps to no height and doesn't scroll its body, as the web's does; drop this once it does.
pub fn dialog_body(s: &App, inside: El) -> El {
    /// A dialog's title and buttons, and the room left around it.
    const AROUND: f32 = 210.0;
    const RING: f32 = 3.0;
    let height = (s.room.height() - AROUND).max(120.0);
    // Room for the focus rings of what's at its edges, which still line up with the dialog's title.
    let body = col().mx(-RING).my(-RING).max_h(height).scroll(ScrollSpec::default()).key("dialog-body");
    col().w_full().child(body.child(inside.w_full().px(RING).py(RING)))
}

/// Quiet words beside or under something.
pub fn note(within: &impl Within, s: impl Into<String>) -> El {
    words(within, s, "--iro-text-sm", "--iro-fg-3")
}

/// A library without a file yet, and the way to its first.
pub fn no_downloads(look: &Look) -> El {
    let go = Button::new("Download a link").key("first-download").variant(Variant::Primary).icon(&icons::DOWNLOAD);
    let go = go.on_press(|s: &mut App| app::show(s, View::Download));
    EmptyState::new("No downloads yet").icon(&icons::IMAGES).action(move |c| vec![go.build(c)]).build(look)
}

/// An empty list's words, in the middle of the page's width.
pub fn nothing(look: &Look, empty: EmptyState) -> El {
    row().w_full().justify_center().child(empty.build(look))
}

/// A card with `inside` under each other.
pub fn card(look: &Look, inside: Vec<El>) -> El {
    let gap = px(look, "--iro-space-3");
    Panel::new().build(look, |_| col().w_full().gap(gap).children(inside)).w_full()
}

/// A card with a title over it, and what goes with the title at its right. What's `inside` starts as far under the title
/// whether that's rows, fields or a chart.
pub fn titled(look: &Look, title: SectionTitle, end: Option<El>, inside: Vec<El>) -> El {
    let (close, gap) = (px(look, "--iro-space-1"), px(look, "--iro-space-3"));
    let body = (!inside.is_empty()).then(|| col().w_full().pt(gap).gap(gap).children(inside));
    let whole = col().w_full().gap(close).child(head(look, title, end)).children(body);
    Panel::new().build(look, |_| whole).w_full()
}

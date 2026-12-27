//! Tile: a library file with its picture, for Home, the Gallery and the duplicates: the picture (its kind on the corner)
//! is a button, under it the name and facts, and a button that shows it in the file manager.

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, IntoPressHandler, col, el, row};
use iro_ui::style::Look;
use iro_ui::{Badge, headless, tooltip};

use super::{Thumb, files, kind, note};
use crate::app::App;
use crate::pictures::Source;
use crate::theme::{color, px, words};

// ── Types ─────────────────────────────────
pub struct Tile<'a> {
    /// In the library.
    pub path: &'a str,
    pub name: &'a str,
    pub kind: &'a str,
    pub facts: String,
}

// ── Public API ────────────────────────────
impl Tile<'_> {
    /// The tile; `open` is what a press on its picture does.
    pub fn build<M: 'static>(self, s: &App, look: &Look, open: impl IntoPressHandler<M> + 'static) -> El {
        let kind = kind(self.kind);
        let space = |n: u8| px(look, &format!("--iro-space-{n}"));
        let thumb = Thumb::new(Some(Source::File(self.path.into())), kind.icon).whole().icon_size(28.0).build(s, look);
        // A badge lets what's under it through.
        let badge = Badge::new(kind.one).icon(kind.icon).build(look);
        let badge = row().radius(99.0).fill(color(look, "--iro-surface")).child(badge);
        let badge = el().pin(Some(space(2)), None, None, Some(space(2))).child(badge).inert();
        let radius = px(look, "--iro-radius-lg");
        let picture = el().w_full().radius(radius).focus_ring(2.0, 2.0, color(look, "--iro-focus"));
        let picture = picture.child(thumb.w_full()).child(badge);
        let press = headless::Button::new(picture.key(format!("open-{}", self.path)));
        let press = press.label(format!("Open {}", self.name)).on_press(open).build();
        let name = words(look, self.name, "--iro-text-sm", "--iro-fg").truncate();
        let text = col().grow(1.0).min_w(0.0).gap(space(1) / 2.0);
        let text = text.child(tooltip(name, self.path)).child(note(look, self.facts).truncate());
        let foot = row().w_full().gap(space(2)).items_center().child(text);
        let foot = foot.child(files::show_button(self.path).key(format!("show-{}", self.path)).build(look));
        col().w_full().min_w(0.0).gap(space(2)).role("listitem").child(press).child(foot)
    }
}

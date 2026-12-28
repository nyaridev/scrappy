//! Tile: a library file with its picture, for Home, the Gallery and the duplicates: the picture (its kind on the corner)
//! is a button, under it the name and facts, and a button that shows it in the file manager. An NSFW one is blurred and
//! says so.

// ── Imports ───────────────────────────────
use iro_ui::rune::{Anim, El, IntoPressHandler, Transition, col, el, row};
use iro_ui::style::Look;
use iro_ui::{Badge, IconSize, headless, icons, tooltip};

use super::ends::icon_end;
use super::{Thumb, files, finds, kind, note, nsfw};
use crate::app::App;
use crate::motion;
use crate::pictures::Source;
use crate::theme::{color, px, words};

// ── Types ─────────────────────────────────
pub struct Tile<'a> {
    /// In the library.
    pub path: &'a str,
    pub name: &'a str,
    pub kind: &'a str,
    pub facts: String,
    pub nsfw: bool,
    /// It's on its way out of the list.
    pub leaves: bool,
}

// ── Public API ────────────────────────────
impl Tile<'_> {
    /// The tile; `open` is what a press on its picture does.
    pub fn build<M: 'static>(self, s: &App, look: &Look, open: impl IntoPressHandler<M> + 'static) -> El {
        let kind = kind(self.kind);
        let space = |n: u8| px(look, &format!("--iro-space-{n}"));
        let source = nsfw::shown(s, self.path, self.nsfw);
        let covered = matches!(source, Source::Blurred(_));
        let swaps = source.other().is_some_and(|other| s.pictures.there(&other).is_some());
        let thumb = Thumb::new(Some(source), kind.icon).whole().icon_size(28.0).build_in_place(s, look);
        let badge = finds::solid(look, Badge::new(kind.one).icon(kind.icon));
        let badge = el().pin(Some(space(2)), None, None, Some(space(2))).child(badge).inert();
        let radius = px(look, "--iro-radius-lg");
        let picture = el().w_full().radius(radius).focus_ring(2.0, 2.0, color(look, "--iro-focus"));
        let picture = picture.child(thumb.w_full()).child(badge);
        let cover = covered.then(|| {
            let says = finds::solid(look, Badge::new("NSFW").icon(&icons::EYE_OFF));
            let middle = row().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).items_center().justify_center();
            let fade = motion::curve(look, "--iro-dur");
            let middle = middle.child(says.mount_whole()).inert().transition(Transition::opacity());
            middle.transition_motion(if swaps { fade } else { Anim::INSTANT }, fade).key("nsfw")
        });
        let picture = picture.children(cover);
        let press = headless::Button::new(picture.key(format!("open-{}", self.path)));
        let press =
            press.label(format!("Open {}{}", self.name, if covered { ", NSFW" } else { "" })).on_press(open).build();
        let name = words(look, self.name, "--iro-text-sm", "--iro-fg").truncate();
        let text = col().grow(1.0).min_w(0.0).gap(space(1) / 2.0);
        let text = text.child(tooltip(name, self.path)).child(note(look, self.facts).truncate());
        let foot = row().w_full().gap(space(2)).items_center().child(text);
        let show = files::show_button(self.path).key(format!("show-{}", self.path)).build(look);
        let foot = foot.child(icon_end(look, IconSize::Sm, show));
        let tile = col().w_full().min_w(0.0).gap(space(2)).role("listitem").child(press).child(foot);
        let tile = tile.opacity_motion(motion::curve(look, "--iro-dur"));
        if self.leaves { tile.opacity(0.0).inert() } else { tile }
    }
}

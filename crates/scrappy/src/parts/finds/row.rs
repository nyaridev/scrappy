//! Row: one find in the list, all of it a button that picks it: whether it's picked, its picture with how its saving is
//! going laid over it, its type, name and size.

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, Tx, el, row};
use iro_ui::style::Look;
use iro_ui::{Badge, headless, tooltip};
use scrappy_core::grab::{Find, FindKind};

use super::{Owner, look_of, status};
use crate::app::App;
use crate::format;
use crate::parts::{Thumb, note, picked};
use crate::pictures::Source;
use crate::theme::{color, px, words};

// ── Constants ─────────────────────────────
/// About how tall a row is.
pub const HEIGHT: f32 = 66.0;
/// A row's own room beside and over what's in it.
pub const ROOM: (f32, f32) = (8.0, 4.0);
const PICTURE: f32 = 96.0;
const KIND: f32 = 88.0;

// ── Public API ────────────────────────────
/// The find's picture, whole; sound and other files have none, only their type's icon.
pub fn picture(s: &App, look: &Look, find: &Find, icon: f32) -> El {
    let pictured = !matches!(find.kind, FindKind::Audio | FindKind::Other);
    let source = pictured.then(|| Source::Find(find.url.clone(), find.kind));
    el().child(Thumb::new(source, look_of(find.kind).icon).whole().icon_size(icon).build(s, look).w_full())
}

/// `inside` as a button that picks the find, or with Shift all of them since the last click.
pub fn pressable(owner: Owner, find: &Find, picked: bool, inside: El) -> El {
    let url = find.url.clone();
    let button = headless::Button::new(inside.key(format!("pick-{url}"))).label(format!("Select {}", find.name));
    let button = button.pressed(picked).on_press(move |s: &mut App, tx: &mut Tx| {
        owner.of_mut(s).toggle(&url, tx.mods().shift);
    });
    button.build().w_full()
}

pub fn view(s: &App, look: &Look, owner: Owner, find: &Find) -> El {
    let kind = look_of(find.kind);
    let picked = owner.of(s).picked.contains(&find.url);
    let space = |n: u8| px(look, &format!("--iro-space-{n}"));
    let box_ = picture(s, look, find, 16.0).w(PICTURE).children(status::view(s, look, owner, find));
    let badge = row().w(KIND).child(Badge::new(kind.label).tone(kind.tone).icon(kind.icon).build(look));
    let name = tooltip(words(look, find.name.as_str(), "--iro-text-sm", "--iro-fg").truncate(), find.url.as_str());
    let line = row().w_full().gap(space(3)).px(ROOM.0).py(ROOM.1).items_center().radius(px(look, "--iro-radius-md"));
    let line = line.hover(color(look, "--clean-picked"));
    let line = line.child(picked::circle(look, picked, "--iro-fg-3")).child(box_).child(badge);
    let line = line.child(row().grow(1.0).min_w(0.0).child(name));
    pressable(owner, find, picked, line.children(find.size.map(|size| note(look, format::bytes(size)))))
}

//! Tile: one find in the grid, all of it a button that picks it: its picture whole, its type and how its saving is going
//! laid over it, then its name and size.

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, col, el};
use iro_ui::style::Look;
use iro_ui::{Badge, tooltip};
use scrappy_core::grab::Find;

use super::{Owner, look_of, row, status};
use crate::app::App;
use crate::format;
use crate::parts::{note, picked};
use crate::theme::{px, words};

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Look, owner: Owner, find: &Find) -> El {
    let kind = look_of(find.kind);
    let picked = owner.of(s).picked.contains(&find.url);
    let space = px(look, "--iro-space-2");
    let badge = status::solid(look, Badge::new(kind.label).tone(kind.tone).icon(kind.icon));
    let badge = el().pin(Some(space), None, None, Some(space)).child(badge).inert();
    let box_ = row::picture(s, look, find, 28.0).w_full().child(badge);
    let box_ = box_.children(status::view(s, look, owner, find)).children(picked::over(look, picked));
    let size = find.size.map_or("Size unknown".into(), format::bytes);
    let name = tooltip(words(look, find.name.as_str(), "--iro-text-sm", "--iro-fg").truncate(), find.url.as_str());
    let text = col().w_full().gap(space / 4.0).child(name).child(note(look, size).truncate());
    row::pressable(owner, find, picked, col().w_full().min_w(0.0).gap(space).child(box_).child(text))
}

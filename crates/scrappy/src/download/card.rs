//! Card: what a link is: its picture, title, channel, length and site; for a list or a profile how much it holds, and
//! when its lists don't show, the names of the first entries.

// ── Imports ───────────────────────────────
use iro_ui::icons;
use iro_ui::rune::{El, col, row};
use iro_ui::style::Look;
use scrappy_core::media::Probe;

use crate::app::App;
use crate::format;
use crate::parts::{Thumb, note};
use crate::pictures::Source;
use crate::theme::{px, words};

// ── Constants ─────────────────────────────
const PICTURE: f32 = 176.0;

// ── Public API ────────────────────────────
/// The link's details; `more` when there may be more than it counts, `items` with the first entries' names.
pub fn view(s: &App, look: &Look, probe: &Probe, more: bool, items: bool) -> El {
    let noun = if probe.files { "file" } else { "video" };
    let facts = format::facts([
        probe.count.map(|count| format::count(count.into(), noun, more)),
        probe.channel.clone(),
        probe.duration.map(format::duration),
        probe.site.clone(),
    ]);
    let source = probe.thumbnail.as_deref().map(|url| Source::Data(url.into()));
    let picture = row().w(PICTURE).child(Thumb::new(source, &icons::PLAY).build(s, look).w_full());
    let mut text = col().grow(1.0).min_w(0.0).gap(px(look, "--iro-space-1"));
    text = text.child(words(look, probe.title.as_str(), "--iro-text-md", "--iro-fg").max_lines(2).selectable(true));
    text = text.child(note(look, facts).wrap());
    if items && !probe.items.is_empty() {
        let names = probe.items.iter().map(|item| words(look, item.as_str(), "--iro-text-sm", "--iro-fg-2").truncate());
        text = text.child(col().w_full().children(names).label("First entries"));
    }
    row().w_full().gap(px(look, "--iro-space-4")).items_center().child(picture).child(text)
}

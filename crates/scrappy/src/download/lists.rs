//! Lists: the lists a link has, a card each: a channel's Videos and Shorts, each with a switch, or a playlist's one. A
//! card has its first videos' pictures and how many are picked; a press opens the picker on that list.

// ── Imports ───────────────────────────────
use iro_ui::icons;
use iro_ui::rune::{El, GridTrack, col, el, row};
use iro_ui::style::Look;
use iro_ui::{Switch, SwitchSize, headless};

use super::{List, picker};
use crate::app::App;
use crate::format;
use crate::parts::room::tiles;
use crate::parts::{Thumb, note};
use crate::pictures::Source;
use crate::shell::page::COLUMN;
use crate::theme::{color, px, words};

// ── Constants ─────────────────────────────
/// How many pictures a card has: two rows of two wide ones, or one row of tall ones.
const PICTURES: usize = 4;
const CARD: f32 = 220.0;

// ── Private helpers ───────────────────────
/// `6 videos`, or `4 of 6 videos` when some are left out.
fn picked(s: &App, list: &List) -> String {
    let all = format::count(list.count.into(), "video", list.more);
    match s.download.skipped(list) {
        0 => all,
        off => format!("{} of {all}", list.count.saturating_sub(off)),
    }
}

/// The first videos' pictures in a 16:9 box.
fn mosaic(s: &App, look: &Look, list: &List) -> El {
    let gap = px(look, "--iro-space-1");
    let tall = list.entries.first().is_some_and(|entry| entry.tall);
    // A tall one's place is a quarter as wide as the box, a wide one's a half as wide and high.
    let (columns, rows, ratio) = if tall { (4, 1, 4.0 / 9.0) } else { (2, 2, 16.0 / 9.0) };
    let picture = |i: usize| {
        let source = list.entries.get(i).map(|entry| Source::Entry(entry.url.clone()));
        let ends = Thumb::new(source, &icons::PLAY).ratio(ratio).icon_size(16.0);
        ends.build(s, look).w_full()
    };
    let grid = el().w_full().gap(gap).grid_columns(&vec![GridTrack::new(0.0, 1.0); columns]);
    let radius = px(look, "--iro-radius-lg");
    let grid = grid.children((0..(columns * rows).min(PICTURES)).map(picture));
    el().w_full().radius(radius).focus_ring(2.0, 2.0, color(look, "--iro-focus")).child(grid)
}

fn card(s: &App, look: &Look, list: &List) -> El {
    let on = !s.download.lists_off.contains(list.url);
    let (url, own) = (list.url.to_string(), list.url.to_string());
    let open = headless::Button::new(mosaic(s, look, list).key(format!("list-{url}")));
    let open = open.label(format!("Choose from {}", list.title)).disabled(list.entries.is_empty());
    let open = open.on_press(move |s: &mut App| s.download.picker = Some(picker::State::new(url.clone())));
    let text = col().grow(1.0).min_w(0.0).gap(px(look, "--iro-space-1") / 2.0);
    let text = text.child(words(look, list.title, "--iro-text-sm", "--iro-fg").truncate());
    let text = text.child(note(look, picked(s, list)).truncate());
    let switch = s.download.has_sections().then(|| {
        let switch = Switch::new(on).key(format!("switch-{own}")).size(SwitchSize::Sm);
        switch.aria_label(format!("Download {}", list.title)).on_toggle(move |s: &mut App| {
            if !s.download.lists_off.remove(&own) {
                s.download.lists_off.insert(own.clone());
            }
        })
    });
    let foot = row().w_full().gap(px(look, "--iro-space-3")).items_center().child(text);
    let shade = if on { 1.0 } else { 0.45 };
    col()
        .w_full()
        .min_w(0.0)
        .gap(px(look, "--iro-space-2"))
        // The words of cards beside each other line up, whatever their pictures' height.
        .justify_between()
        .role("listitem")
        .child(el().w_full().opacity(shade).child(open.build()))
        .child(foot.children(switch.map(|switch| switch.build(look))))
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Look, lists: &[List]) -> El {
    let gap = px(look, "--iro-space-4");
    let columns = s.room.columns(gap * 4.0, COLUMN - gap * 2.0, CARD, gap).max(lists.len().min(2));
    let mut cards: Vec<El> = lists.iter().map(|list| card(s, look, list)).collect();
    cards.resize_with(cards.len().max(columns), el);
    tiles(columns, (gap, gap), cards).role("list").label("Lists")
}

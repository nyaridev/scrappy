//! Video: one video in the picker: its picture with its length, a check when it's picked, its title and views. A press
//! picks it or leaves it out.

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, col, el, row};
use iro_ui::style::Look;
use iro_ui::{headless, icons};
use scrappy_core::media::ListEntry;

use crate::app::App;
use crate::format;
use crate::parts::{Thumb, picked};
use crate::pictures::Source;
use crate::theme::{color, px, words};

// ── Public API ────────────────────────────
pub fn card(s: &App, look: &Look, entry: &ListEntry) -> El {
    let picked = !s.download.skip.contains(&entry.url);
    let space = |n: u8| px(look, &format!("--iro-space-{n}"));
    let ratio = if entry.tall { 9.0 / 16.0 } else { 16.0 / 9.0 };
    let thumb = Thumb::new(Some(Source::Entry(entry.url.clone())), &icons::PLAY).ratio(ratio).icon_size(20.0);
    let thumb = el().w_full().opacity(if picked { 1.0 } else { 0.4 }).child(thumb.build(s, look).w_full());

    let length = entry.duration.map(|seconds| {
        let length = words(look, format::duration(seconds), "--iro-text-xs", "--iro-fg");
        let length = row().px(space(1)).radius(px(look, "--iro-radius-sm")).fill(color(look, "--iro-bg")).child(length);
        el().pin(None, None, Some(space(2)), Some(space(2))).child(length).inert()
    });

    let radius = px(look, "--iro-radius-lg");
    let picture = el().w_full().radius(radius).focus_ring(2.0, 2.0, color(look, "--iro-focus"));
    let picture = picture.child(thumb).children(picked::over(look, picked)).children(length);
    let title = words(look, entry.title.as_str(), "--iro-text-sm", if picked { "--iro-fg" } else { "--iro-fg-3" });
    let views = entry.views.map(|views| words(look, format::views(views), "--iro-text-xs", "--iro-fg-3").truncate());
    let text = col().w_full().gap(space(1) / 2.0).child(title.wrap().max_lines(2)).children(views);
    let url = entry.url.clone();
    let card = col().w_full().min_w(0.0).gap(space(2)).child(picture).child(text);
    let press = headless::Button::new(card.key(format!("video-{url}")));
    let press = press.label(entry.title.clone()).pressed(picked).on_press(move |s: &mut App| {
        if !s.download.skip.remove(&url) {
            s.download.skip.insert(url.clone());
        }
    });
    press.build()
}

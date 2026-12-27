//! View: the Download page: the link, what it holds and how to save it, then the page's latest downloads.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{El, Key, KeyEvent, TextEdit, Tx, col, row};
use iro_ui::style::Look;
use iro_ui::{Button, Field, SectionTitle, SelectOption, Size, TextField, Variant, icons};
use scrappy_core::media::{DownloadEntry, DownloadSource, Probe};

use super::{ALL, BEST, card, check, enter, lists, max_height, picker, preset, quality, start};
use crate::app::{self, App, View};
use crate::downloads::queue;
use crate::format;
use crate::parts::{self, fields, head, note, stop_button};
use crate::shell::page::{COLUMN, scrolling};
use crate::theme::{px, words};

// ── Constants ─────────────────────────────
/// The "First N" choices for a playlist or profile.
const AMOUNTS: [u32; 8] = [10, 25, 50, 100, 150, 200, 300, 500];
/// How many of the page's downloads it lists.
const LATEST: usize = 10;
const OPTION: f32 = 180.0;

// ── Private helpers ───────────────────────
/// The link's field and its button; what's wrong shows under them.
fn link(s: &App, look: &Look) -> El {
    let d = &s.download;
    let checking = d.running && d.probe.is_none();
    let field = TextField::new("download-link", &d.link)
        .label("Link")
        .placeholder("https://")
        .start(&icons::LINK)
        .invalid(d.error.is_some())
        .on_edit(|s: &mut App| &mut s.download.link)
        .on_clear(|s: &mut App| s.download.link = TextEdit::new(""));
    let field = field.build(look).w_full().on_key_preview(|s: &mut App, key: &KeyEvent, _: &mut Tx| {
        let act = key.key == Key::Enter;
        if act {
            enter(s);
        }
        act
    });
    let go = Button::new("Check").key("check-link").loading(checking).disabled(d.typed().is_empty());
    let go = go.variant(if d.probe.is_some() { Variant::Secondary } else { Variant::Primary });
    let go = go.on_press(|s: &mut App| check(s, s.download.typed())).build(look);
    let line = row().w_full().gap(px(look, "--iro-space-2")).items_center();
    let line = line.child(row().grow(1.0).min_w(0.0).child(field)).child(go);
    let error = d.error.as_ref();
    let error =
        error.map(|why| words(look, why, "--iro-text-sm", "--iro-danger").wrap().selectable(true).role("alert"));
    col().w_full().gap(px(look, "--iro-space-2")).child(line).children(error)
}

fn labelled(look: &Look, label: &str, hint: Option<&str>, control: impl FnOnce() -> El) -> El {
    let field = Field::new(label);
    let field = if let Some(hint) = hint { field.hint(hint) } else { field };
    row().w(OPTION).child(field.build(look, &["iro-select"], |_, _| control()))
}

/// How much, as what and how good.
fn options(s: &App, look: &Look, probe: &Probe, layer: &mut Vec<El>) -> El {
    let mut parts = Vec::new();
    if let Some((count, more)) = s.download.count() {
        let all = if more { "All".into() } else { format!("All {count}") };
        let mut options = vec![SelectOption::new(ALL, all)];
        let fewer = AMOUNTS.into_iter().filter(|n| more || *n < count);
        options.extend(fewer.map(|n| SelectOption::new(n.to_string(), format!("First {n}"))));
        let several = (s.download.picked().len() > 1).then_some("Of each list");
        parts.push(labelled(look, "Amount", several, || {
            let pick = fields::select(s, "amount", &options, &s.download.amount, |s, n| s.download.amount = n.into());
            pick.label("Amount").width(OPTION).build(look, layer)
        }));
    }
    let preset = preset(s);
    if !probe.files {
        let options = s.download.presets.iter().map(|preset| {
            SelectOption::new(preset.id.as_str(), preset.name.as_str()).group(if preset.audio {
                "Audio"
            } else {
                "Video"
            })
        });
        let options: Vec<_> = options.collect();
        let now = preset.map_or("", |preset| preset.id.as_str());
        parts.push(labelled(look, "Preset", None, || {
            let pick = fields::select(s, "preset", &options, now, |s, id| s.download.preset = Some(id.into()));
            pick.label("Preset").width(OPTION).build(look, layer)
        }));
    }
    if !probe.files && !probe.heights.is_empty() && preset.is_some_and(|preset| !preset.audio) {
        let mut options = vec![SelectOption::new(BEST, "Best")];
        options.extend(probe.heights.iter().map(|height| SelectOption::new(height.to_string(), format!("{height}p"))));
        let now = quality(s);
        parts.push(labelled(look, "Quality", None, || {
            let pick =
                fields::select(s, "quality", &options, &now, |s, height| s.download.quality = Some(height.into()));
            pick.label("Quality").width(OPTION).build(look, layer)
        }));
    }
    row().w_full().flex_wrap().gap(px(look, "--iro-space-4")).items_start().children(parts)
}

/// Stop while it lists and "Just this video" at the left, the size and Download at the right.
fn actions(s: &App, look: &Look, probe: &Probe) -> El {
    let d = &s.download;
    let mut left = row().grow(1.0).gap(px(look, "--iro-space-2")).items_center();
    if let Some(id) = d.job.filter(|_| d.listing()) {
        left = left.child(stop_button(s, id).build(look));
    }
    if let Some(video) = probe.video.clone() {
        let only = Button::new("Just this video").key("just-this").variant(Variant::Ghost);
        left = left.child(
            only.on_press(move |s: &mut App| {
                s.download.link = TextEdit::new(video.as_str());
                check(s, video.clone());
            })
            .build(look),
        );
    }
    let count = d.count();
    let label = match (count, d.amount.as_str()) {
        (None, _) => "Download".into(),
        (_, ALL) => "Download all".into(),
        (_, n) => format!("Download {n}"),
    };
    // For the best the site may have more than the player shows, so it's about.
    let size = d.size.filter(|_| max_height(s).is_some() || count.is_none());
    let size = size.map(|size| note(look, format!("About {}", format::bytes(size))));
    let go = Button::new(label).key("download").variant(Variant::Primary).icon(&icons::DOWNLOAD).loading(d.starting);
    let go = go.disabled(preset(s).is_none() || count.is_some_and(|(count, _)| count == 0));
    let line = row().w_full().gap(px(look, "--iro-space-4")).items_center().child(left).children(size);
    line.child(go.on_press(start).build(look))
}

fn latest(s: &App, look: &Look) -> Option<El> {
    let own = s.downloads.entries.iter().filter(|entry| entry.source == DownloadSource::Download);
    let latest: Vec<&DownloadEntry> = own.take(LATEST).collect();
    let title = match latest.len() {
        0 => return None,
        1 => "Last download".into(),
        n => format!("Last {n} downloads"),
    };
    let all = Button::new("All downloads").key("all-downloads").size(Size::Sm).variant(Variant::Ghost);
    let all = all.on_press(|s: &mut App| app::show(s, View::Downloads)).build(look);
    let rows = latest.into_iter().map(|entry| queue::line(s, look, entry));
    let list = col().w_full().role("list").label("Downloads").children(rows);
    let head = head(look, SectionTitle::new(title).icon(&icons::HISTORY), Some(all));
    Some(col().w_full().gap(px(look, "--iro-space-1")).child(head).child(list))
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Rc<Look>, layer: &mut Vec<El>) -> El {
    let mut inside = vec![link(s, look)];
    if let Some(probe) = &s.download.probe {
        let lists = s.download.lists();
        let more = probe.more || lists.iter().any(|list| list.more);
        inside.push(card::view(s, look, probe, more, lists.is_empty()));
        if !lists.is_empty() {
            inside.push(lists::view(s, look, &lists));
        }
        inside.push(options(s, look, probe, layer));
        inside.push(actions(s, look, probe));
    }
    picker::view(s, look, s.room.height(), layer);
    let card = parts::card(look, inside);
    scrolling(s, look, View::Download, COLUMN, [Some(card), latest(s, look)].into_iter().flatten().collect())
}

//! Picker: a dialog with every video of a link's lists (a channel's Videos and Shorts behind a switch), with a search, a
//! sort and filters. A press picks a video or leaves it out; Select all and none act on every video the filters show.
//! A list still being listed grows in place (ADR-0030).

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{El, GrowthSpec, ScrollSpec, TextEdit, col, el, row};
use iro_ui::style::Look;
use iro_ui::{
    Button, Dialog, DialogSize, Segmented, SegmentedOption, SegmentedSize, SelectOption, Size, TextField, Variant,
    icons,
};

use super::filters::{Filter, LENGTHS, Length, SHOWS, SORTS, Sort};
use super::{List, video};
use crate::app::App;
use crate::parts::ends::words_end;
use crate::parts::room::tiles;
use crate::parts::{fields, note};
use crate::theme::px;

// ── Constants ─────────────────────────────
const WIDTH: f32 = 860.0;
const CARD: f32 = 170.0;
const TALL_CARD: f32 = 110.0;
/// A card's words, about, for the height of rows not drawn yet.
const WORDS: f32 = 64.0;
/// The room the dialog leaves free above and below it, with its title and footer.
const AROUND: f32 = 330.0;
/// What's beside the cards: the dialog's own room, and the window's beside it.
const BESIDE: f32 = 80.0;
/// The room around the cards for their focus rings.
const RING: f32 = 4.0;

// ── Types ─────────────────────────────────
pub struct State {
    /// The list shown, by its link.
    list: String,
    search: TextEdit,
    filter: Filter,
}

impl State {
    pub fn new(list: String) -> State {
        State { list, search: TextEdit::new(""), filter: Filter::default() }
    }
}

// ── Private helpers ───────────────────────
fn change(s: &mut App, change: impl FnOnce(&mut Filter)) {
    if let Some(picker) = &mut s.download.picker {
        change(&mut picker.filter);
    }
}

/// The places in the shown list of what its filters let through.
fn shown(s: &App, picker: &State, list: &List) -> Vec<usize> {
    picker.filter.shown(list.entries, &picker.search.text, &s.download.skip)
}

/// Picks every shown video, or leaves them all out.
fn pick_shown(s: &mut App, pick: bool) {
    let Some(picker) = &s.download.picker else { return };
    let lists = s.download.lists();
    let Some(list) = lists.iter().find(|list| list.url == picker.list) else { return };
    let urls: Vec<String> = shown(s, picker, list).into_iter().map(|i| list.entries[i].url.clone()).collect();
    for url in urls {
        if pick {
            s.download.skip.remove(&url)
        } else {
            s.download.skip.insert(url)
        };
    }
}

/// The list switch and the search, then the sort and filters with Select all and none.
fn bars(s: &App, look: &Look, picker: &State, lists: &[List], list: &List, shown: &[usize], layer: &mut Vec<El>) -> El {
    let gap = px(look, "--iro-space-2");
    let options: Vec<_> = lists.iter().map(|list| SegmentedOption::new(list.url, list.title)).collect();
    let switch = (lists.len() > 1).then(|| {
        let switch = Segmented::new("picker-list", &options, list.url).size(SegmentedSize::Sm).label("List");
        let switch = switch.on_pick(|s: &mut App, url: &str| {
            if let Some(picker) = &mut s.download.picker {
                picker.list = url.into();
                // A length means nothing for a list without lengths (Shorts).
                (picker.filter.length, picker.filter.sort) = (Length::Any, Sort::List);
            }
        });
        switch.build(look)
    });
    let search = TextField::new("picker-search", &picker.search)
        .size(Size::Sm)
        .label("Search titles")
        .placeholder("Search titles")
        .start(&icons::SEARCH)
        .on_edit(|s: &mut App| match &mut s.download.picker {
            Some(picker) => &mut picker.search,
            None => &mut s.download.link,
        })
        .search(|s: &mut App| {
            if let Some(picker) = &mut s.download.picker {
                picker.search = TextEdit::new("");
            }
        });
    let first = row().w_full().gap(gap).items_center().children(switch);
    let first = first.child(row().grow(1.0).min_w(0.0).child(search.build(look).w_full()));

    let (views, lengths) = (
        list.entries.iter().any(|entry| entry.views.is_some()),
        list.entries.iter().any(|entry| entry.duration.is_some()),
    );
    let sorts: Vec<_> = SORTS
        .iter()
        .filter(|(sort, _)| match sort {
            Sort::MostViewed | Sort::LeastViewed => views,
            Sort::Longest | Sort::Shortest => lengths,
            _ => true,
        })
        .map(|(_, label)| SelectOption::new(*label, *label))
        .collect();
    let sort = SORTS.iter().find(|(sort, _)| *sort == picker.filter.sort).map_or("", |(_, label)| label);
    let sort = fields::select(s, "picker-sort", &sorts, sort, |s, picked| {
        let sort = SORTS.iter().find(|(_, label)| *label == picked).map(|(sort, _)| *sort).unwrap_or_default();
        change(s, |filter| filter.sort = sort);
    });
    let sort = sort.label("Sort").size(Size::Sm).width(130.0).build(look, layer);
    let options = LENGTHS.map(|(_, label, ..)| SelectOption::new(label, label));
    let length = lengths.then(|| {
        let now = LENGTHS[picker.filter.length as usize].1;
        let length = fields::select(s, "picker-length", &options, now, |s, picked| {
            let length = LENGTHS.iter().find(|(_, label, ..)| *label == picked).map(|(length, ..)| *length);
            change(s, |filter| filter.length = length.unwrap_or_default());
        });
        length.label("Length").size(Size::Sm).width(130.0).build(look, layer)
    });
    let shows = SHOWS.map(|(_, label)| SegmentedOption::new(label, label));
    let show = Segmented::new("picker-show", &shows, SHOWS[picker.filter.show as usize].1);
    let show = show.size(SegmentedSize::Sm).label("Show").on_pick(|s: &mut App, picked: &str| {
        let show = SHOWS.iter().find(|(_, label)| *label == picked).map(|(show, _)| *show);
        change(s, |filter| filter.show = show.unwrap_or_default());
    });

    let on = shown.iter().filter(|i| !s.download.skip.contains(&list.entries[**i].url)).count();
    let all = |label: &str, pick: bool, off: bool| {
        let button = Button::new(label).key(format!("picker-{pick}")).size(Size::Sm).variant(Variant::Ghost);
        button.disabled(off).on_press(move |s: &mut App| pick_shown(s, pick)).build(look)
    };
    let count = picker.filter.narrows(&picker.search.text).then(|| note(look, format!("{} shown", shown.len())));
    let act = row().gap(px(look, "--iro-space-1")).items_center().children(count);
    let none = words_end(look, all("Select none", false, on == 0));
    let act = act.child(all("Select all", true, on == shown.len())).child(none);
    let filters = row().gap(gap).items_center().child(sort).children(length).child(show.build(look));
    let second = row().w_full().flex_wrap().gap(gap).items_center().justify_between().child(filters).child(act);
    col().w_full().gap(px(look, "--iro-space-3")).child(first).child(second)
}

/// The videos, a row of cards at a time.
fn grid(s: &App, look: &Rc<Look>, list: &List, shown: Vec<usize>) -> El {
    let gap = px(&**look, "--iro-space-4");
    let tall = list.entries.first().is_some_and(|entry| entry.tall);
    let card = if tall { TALL_CARD } else { CARD };
    let widest = WIDTH - px(&**look, "--iro-space-5") * 2.0;
    let columns = s.room.columns(BESIDE, widest, card, gap);
    let width = (widest - gap * (columns - 1) as f32) / columns as f32;
    let height = if tall { width * 16.0 / 9.0 } else { width * 9.0 / 16.0 } + WORDS + gap;
    let rows: Rc<[Vec<usize>]> = shown.chunks(columns).map(<[usize]>::to_vec).collect();
    let (look, url, count) = (look.clone(), list.url.to_string(), rows.len());
    col().w_full().key("picker-grid").growth(GrowthSpec::default()).virtual_rows(
        count,
        height,
        |_: &App, i| format!("row-{i}").into(),
        move |s: &App, i| {
            let lists = s.download.lists();
            let entries = lists.iter().find(|list| list.url == url).map_or(&[][..], |list| list.entries);
            let cards = rows[i].iter().filter_map(|at| entries.get(*at));
            let mut cards: Vec<El> = cards.map(|entry| video::card(s, &look, entry)).collect();
            cards.resize_with(columns, el);
            tiles(columns, (gap, gap), cards).pb(gap)
        },
    )
}

// ── Public API ────────────────────────────
/// Draws the picker while it's open. `height` is the window's.
pub fn view(s: &App, look: &Rc<Look>, height: f32, layer: &mut Vec<El>) {
    let Some(picker) = &s.download.picker else { return };
    let lists = s.download.lists();
    let Some(list) = lists.iter().find(|list| list.url == picker.list).or(lists.first()) else { return };
    let shown = shown(s, picker, list);
    let picked = list.entries.len() - s.download.skipped(list) as usize;

    // What its lists open is over the dialog.
    let mut over = Vec::new();
    let bars = bars(s, look, picker, &lists, list, &shown, &mut over);
    let grid = if shown.is_empty() {
        row().w_full().h_full().center().child(note(&**look, "Nothing matches"))
    } else {
        let scroll = col()
            .h_full()
            .mx(-RING)
            .px(RING)
            .pt(RING)
            .scroll(ScrollSpec::default())
            .key(format!("picker-{}", list.url));
        scroll.child(grid(s, look, list, shown))
    };
    // As tall whatever the filters leave, so it doesn't jump.
    let grid = col().w_full().h((height - AROUND).max(160.0)).mt(-RING).child(grid);
    let gap = px(&**look, "--iro-space-3");
    Dialog::new("picker", true)
        .title(list.title)
        .description(format!("{picked} of {} picked", list.entries.len()))
        .size(DialogSize::Lg)
        .width(WIDTH)
        .body(|_| col().w_full().gap(gap).child(bars).child(grid))
        .footer(|c| {
            let done = Button::new("Done").key("picker-done").variant(Variant::Primary);
            done.on_press(|s: &mut App| s.download.picker = None).build(c)
        })
        .on_close(|s: &mut App| s.download.picker = None)
        .build(&**look, layer);
    layer.extend(over);
}

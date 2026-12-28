//! Finds: a list of files found on pages to pick from, as Grab and a mirror's media show them (ADR-0033): type filters
//! with counts, a sort, tiles or rows, and Select all with the page's own actions beside it. A click picks a find, a
//! shift-click every one since the last click. Only what's in view is drawn, so a list of thousands scrolls whole.

mod look;
mod row;
mod status;
mod tile;

// ── Imports ───────────────────────────────
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use iro_ui::rune::{El, GrowthSpec, Tx, col, el, row as line};
use iro_ui::style::Look;
use iro_ui::{
    Checkbox, MenuAction, MenuEntry, Segmented, SegmentedOption, SegmentedSize, SelectOption, Size, Spinner, icons,
};
use scrappy_core::grab::{Find, FindKind, Kept, Picked};

use super::menu::{Menu, with_menu};
use super::room::tiles;
use super::{fields, files, note};
use crate::app::App;
use crate::format;
use crate::shell::page::WIDE;
use crate::theme::{self, px};

pub use look::{KINDS, look_of};
pub use status::solid;

// ── Constants ─────────────────────────────
const TILE: f32 = 172.0;
/// A tile's words, about, for the height of rows not drawn yet.
const WORDS: f32 = 50.0;
const SORTS: [(Sort, &str); 4] =
    [(Sort::Type, "Type"), (Sort::Name, "Name"), (Sort::Largest, "Largest"), (Sort::Smallest, "Smallest")];
const SELECT: &str = "Select";
const UNSELECT: &str = "Unselect";
const OPEN_LINK: &str = "Open link";

// ── Types ─────────────────────────────────
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Sort {
    /// By type, then name: how scrappy-core sends them.
    #[default]
    Type,
    Name,
    Largest,
    Smallest,
}

/// Whose list it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Grab,
    Scrape,
}

/// A page's finds and what's picked of them.
#[derive(Default)]
pub struct List {
    all: Vec<Find>,
    /// How saving each one went, by link.
    kept: HashMap<String, Kept>,
    /// Grab's picks that are downloads, by link.
    downloads: HashMap<String, Picked>,
    /// Those the page said are smaller, in bytes, are left out; one of unknown size stays (ADR-0029).
    least: u64,
    /// Only these types; empty for all.
    kinds: Vec<FindKind>,
    sort: Sort,
    rows: bool,
    picked: HashSet<String>,
    /// The one clicked last, where a shift-click starts.
    anchor: Option<String>,
    /// Places in `all` of those that are big enough, and of those of them the filters show, in order.
    big: Vec<usize>,
    shown: Rc<[usize]>,
}

// ── Private helpers ───────────────────────
impl Owner {
    pub fn of(self, s: &App) -> &List {
        match self {
            Owner::Grab => &s.grab.list,
            Owner::Scrape => &s.scrape.list,
        }
    }

    pub fn of_mut(self, s: &mut App) -> &mut List {
        match self {
            Owner::Grab => &mut s.grab.list,
            Owner::Scrape => &mut s.scrape.list,
        }
    }
}

impl List {
    /// Works out again what shows.
    fn sift(&mut self) {
        let (all, least, kinds) = (&self.all, self.least, &self.kinds);
        self.big = (0..all.len()).filter(|i| all[*i].size.is_none_or(|size| size >= least)).collect();
        let fits = |i: &usize| kinds.is_empty() || kinds.contains(&all[*i].kind);
        let mut shown: Vec<usize> = self.big.iter().copied().filter(fits).collect();
        match self.sort {
            Sort::Type => {}
            Sort::Name => shown.sort_by_cached_key(|i| all[*i].name.to_lowercase()),
            // Those of unknown size go last either way.
            Sort::Largest => shown.sort_by_key(|i| std::cmp::Reverse(all[*i].size.map_or(0, |size| size + 1))),
            Sort::Smallest => shown.sort_by_key(|i| all[*i].size.unwrap_or(u64::MAX)),
        }
        self.shown = shown.into();
    }

    fn toggle(&mut self, url: &str, range: bool) {
        let place = |url: &str| self.shown.iter().position(|i| self.all[*i].url == url);
        let run = self.anchor.as_deref().filter(|_| range).and_then(|from| Some((place(from)?, place(url)?)));
        if let Some((from, to)) = run {
            let run = &self.shown[from.min(to)..=from.max(to)];
            self.picked.extend(run.iter().map(|i| self.all[*i].url.clone()));
        } else if !self.picked.remove(url) {
            self.picked.insert(url.into());
        }
        self.anchor = Some(url.into());
    }

    /// Picks everything that shows, or drops it; what the filters hide stays as it is.
    fn pick_shown(&mut self, pick: bool) {
        for i in self.shown.iter() {
            let url = &self.all[*i].url;
            if pick {
                self.picked.insert(url.clone())
            } else {
                self.picked.remove(url)
            };
        }
    }
}

// ── Public API ────────────────────────────
impl List {
    /// Another page: nothing found, picked or filtered yet.
    pub fn clear(&mut self) {
        *self = List { least: self.least, sort: self.sort, rows: self.rows, ..List::default() };
    }

    /// The same page with what's found by now.
    pub fn set(&mut self, all: Vec<Find>, kept: HashMap<String, Kept>) {
        self.kept = kept;
        if self.all != all {
            self.all = all;
            self.sift();
        }
    }

    /// Leaves out those smaller than `kb` kilobytes.
    pub fn set_least(&mut self, kb: u32) {
        let least = u64::from(kb) * 1024;
        if self.least != least {
            self.least = least;
            self.sift();
        }
    }

    /// How many there are, and how many more are too small to show.
    pub fn found(&self) -> (usize, usize) {
        (self.big.len(), self.all.len() - self.big.len())
    }

    pub fn saved(&self) -> usize {
        self.kept.values().filter(|kept| **kept == Kept::Saved).count()
    }

    /// What's picked, in the order it was found.
    pub fn chosen(&self) -> impl Iterator<Item = &Find> {
        self.big.iter().map(|i| &self.all[*i]).filter(|find| self.picked.contains(&find.url))
    }

    /// The picks became downloads.
    pub fn started(&mut self, picks: Vec<Picked>) {
        self.downloads.extend(picks.into_iter().map(|pick| (pick.url.clone(), pick)));
        self.unpick();
    }

    /// Made-up picks in the list's rows, for a scene.
    #[cfg(any(test, debug_assertions))]
    pub fn pretend_picks(&mut self, rows: bool) {
        self.rows = rows;
        self.picked = self.big.iter().step_by(3).map(|i| self.all[*i].url.clone()).collect();
        let download = |(i, id): (usize, u32)| {
            let url: &String = &self.all[self.big[i]].url;
            (url.clone(), Picked { url: url.clone(), id: Some(id), error: None })
        };
        self.downloads = [(6, 19), (7, 20)].map(download).into();
    }

    pub fn unpick(&mut self) {
        self.picked.clear();
    }
}

fn menu(s: &App, owner: Owner, url: &str) -> Option<Menu> {
    let picked = owner.of(s).picked.contains(url);
    let entries = [
        MenuAction::new(if picked { UNSELECT } else { SELECT }).icon(&icons::CHECK_CIRCLE),
        MenuAction::new(OPEN_LINK).icon(&icons::EXTERNAL_LINK),
        files::copy_action(),
    ];
    let url = url.to_string();
    let act = move |s: &mut App, picked: &str, tx: &mut Tx| match picked {
        files::COPY_LINK => tx.copy(url.clone()),
        OPEN_LINK => {
            if let Err(error) = tx.open_url(&url) {
                s.fail("Couldn't open the link", error.to_string(), tx);
            }
        }
        _ => owner.of_mut(s).toggle(&url, false),
    };
    Some(Menu::new(entries.map(MenuEntry::Action).into(), act))
}

/// The types with how many there are of each, the sort, and tiles or rows.
fn filters(s: &App, look: &Look, owner: Owner, layer: &mut Vec<El>) -> El {
    let list = owner.of(s);
    let count = |kind| list.big.iter().filter(|i| list.all[**i].kind == kind).count();
    let kinds = KINDS.iter().map(|look| (look, count(look.kind))).filter(|(_, count)| *count > 0);
    let kinds = kinds.map(|(look, count)| fields::Toggle {
        label: look.label,
        icon: look.icon,
        about: look.about,
        count: Some(count),
        on: list.kinds.contains(&look.kind),
    });
    let kinds = fields::toggles(look, "find-kinds", "Types", false, kinds, move |s, picked| {
        let Some(look) = KINDS.iter().find(|look| look.label == picked) else { return };
        let list = owner.of_mut(s);
        fields::flip(&mut list.kinds, look.kind);
        list.sift();
    });
    let options = SORTS.map(|(_, label)| SelectOption::new(label, label));
    let sort = fields::select(s, "find-sort", &options, SORTS[list.sort as usize].1, move |s, picked| {
        let list = owner.of_mut(s);
        list.sort = SORTS.iter().find(|(_, label)| *label == picked).map(|(sort, _)| *sort).unwrap_or_default();
        list.sift();
    });
    let sort = sort.label("Sort").size(Size::Sm).width(120.0).build(look, layer);
    let layouts = [
        SegmentedOption::icon_only("grid", &icons::GRID, "Grid"),
        SegmentedOption::icon_only("list", &icons::LIST, "List"),
    ];
    let layout = Segmented::new("find-layout", &layouts, if list.rows { "list" } else { "grid" });
    let layout = layout.size(SegmentedSize::Sm).label("Layout");
    let layout = layout.on_pick(move |s: &mut App, picked: &str| owner.of_mut(s).rows = picked == "list").build(look);
    let gap = px(look, "--iro-space-2");
    let end = line().gap(gap).items_center().child(sort).child(layout);
    line().w_full().flex_wrap().gap(gap).items_center().justify_between().child(kinds).child(end)
}

/// A page of finds' head: what it's called, facts that move while it's `busy`, and what stops it.
pub fn heading(look: &Look, title: &str, busy: bool, facts: String, stop: Option<El>) -> El {
    let space = |n: u8| px(look, &format!("--iro-space-{n}"));
    let facts_line = line().gap(space(2)).items_center().children(busy.then(|| Spinner::new().build(look)));
    let title = theme::title(look, title).truncate();
    let text = col().grow(1.0).min_w(0.0).gap(space(1)).child(title);
    let text = text.child(facts_line.child(note(look, facts).truncate()));
    line().w_full().gap(space(3)).items_center().child(text).children(stop)
}

/// The finds with their filters; `actions` sit beside Select all.
pub fn view(s: &App, look: &Rc<Look>, owner: Owner, actions: Vec<El>, layer: &mut Vec<El>) -> Vec<El> {
    let list = owner.of(s);
    let gap = px(&**look, "--iro-space-4");
    let picked = list.shown.iter().filter(|i| list.picked.contains(&list.all[**i].url)).count();
    let every = !list.shown.is_empty() && picked == list.shown.len();
    let all = Checkbox::new(every).key("find-all").indeterminate(picked > 0 && !every);
    let all = all.label(format!("Select all {}", format::number(list.shown.len() as u64)));
    let all = all.on_toggle(move |s: &mut App| owner.of_mut(s).pick_shown(!every)).build(&**look);
    let between = px(&**look, "--iro-space-3");
    let actions = line().gap(between).items_center().children(actions);
    let act = line().w_full().flex_wrap().gap(between).items_center().justify_between().child(all).child(actions);

    let (columns, height) = if list.rows {
        (1, row::HEIGHT)
    } else {
        let columns = s.room.columns(gap * 2.0, WIDE, TILE, gap);
        (columns, (WIDE - gap * (columns - 1) as f32) / columns as f32 * 9.0 / 16.0 + WORDS)
    };
    let (shown, rows, look_) = (list.shown.clone(), list.rows, look.clone());
    let finds = col().role("list").label("Found on the page").growth(GrowthSpec::default());
    // A row lights up a little past what's in it, which lines up with everything else.
    let finds = if rows { finds.mx(-row::ROOM.0).mt(-row::ROOM.1) } else { finds };
    let finds = finds.key(if rows { "find-rows" } else { "find-tiles" }).virtual_rows(
        shown.len().div_ceil(columns),
        height,
        |_: &App, i| format!("finds-{i}").into(),
        move |s: &App, i| {
            let list = owner.of(s);
            // The list may be shorter already than the one these rows were counted for.
            let row = shown[i * columns..].iter().take(columns).filter_map(|at| list.all.get(*at));
            let mut cells: Vec<El> = row
                .map(|find| {
                    let cell =
                        if rows { row::view(s, &look_, owner, find) } else { tile::view(s, &look_, owner, find) };
                    let url = find.url.clone();
                    with_menu(cell, format!("find-{url}"), move |s| menu(s, owner, &url))
                })
                .collect();
            cells.resize_with(columns, el);
            tiles(columns, (gap, gap), cells).pb(if rows { 2.0 } else { gap })
        },
    );
    vec![filters(s, look, owner, layer), act, finds]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    fn list() -> List {
        let page = fake::page(40);
        let mut list = List::default();
        list.set(page.finds, page.kept);
        list
    }

    fn names(list: &List) -> Vec<&str> {
        list.chosen().map(|find| find.name.as_str()).collect()
    }

    #[test]
    fn a_shift_click_picks_every_find_since_the_last_click() {
        let mut list = list();
        let url = |i: usize| format!("https://example.com/files/clip_{i:02}.mp4");
        list.toggle(&url(4), true);
        assert_eq!(names(&list), ["clip_04.mp4"], "there was no click before");
        list.toggle(&url(2), true);
        assert_eq!(names(&list), ["clip_02.mp4", "clip_03.mp4", "clip_04.mp4"]);
        list.toggle(&url(3), false);
        assert_eq!(names(&list), ["clip_02.mp4", "clip_04.mp4"], "a click drops a picked one");
    }

    #[test]
    fn sorts_with_unknown_sizes_last() {
        let mut list = list();
        for (sort, order) in [(Sort::Largest, true), (Sort::Smallest, false)] {
            list.sort = sort;
            list.sift();
            let sizes: Vec<_> = list.shown.iter().map(|i| list.all[*i].size).collect();
            let known = sizes.iter().take_while(|size| size.is_some()).count();
            assert!(sizes[known..].iter().all(Option::is_none), "those of unknown size go last");
            assert!(sizes[..known].is_sorted_by(|a, b| if order { a >= b } else { a <= b }));
        }
    }
}

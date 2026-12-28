//! View: the Gallery page: the folders beside the search, the filters and the tiles. The tiles scroll on their own, and
//! only the rows in view are drawn.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{El, GrowthSpec, TextEdit, col, el, row};
use iro_ui::style::Look;
use iro_ui::{
    EmptyState, IconButton, IconSize, MenuAction, MenuEntry, SelectOption, Spinner, TextField, Variant, icons,
};
use scrappy_core::library::{GalleryItem, GallerySort};

use super::{ask_to_delete, delete, folders};
use crate::app::{App, View};
use crate::parts::ends::icon_end;
use crate::parts::menu::{Menu, with_menu};
use crate::parts::room::tiles;
use crate::parts::tile::Tile;
use crate::parts::{fields, files, kind, no_downloads, note, nsfw};
use crate::shell::{Confirm, center, page};
use crate::theme::px;
use crate::{duplicates, format, viewer};

// ── Constants ─────────────────────────────
const SORTS: [(GallerySort, &str); 4] = [
    (GallerySort::Newest, "Newest"),
    (GallerySort::Oldest, "Oldest"),
    (GallerySort::Largest, "Largest"),
    (GallerySort::Name, "Name"),
];
const ALL: &str = "All types";
const ALL_TAGS: &str = "All tags";
/// The tag filter lists this many, the most used; the search finds the rest.
const TAGS: usize = 300;
const TILE: f32 = 190.0;
/// A tile's words, about, for the height of rows not drawn yet.
const WORDS: f32 = 52.0;
/// How many rows past one that's drawn have their pictures loaded, so they're there when they scroll into view.
const AHEAD: usize = 3;
/// Beside the folders, a page narrower than this has the search on a line of its own once there's a tag filter.
const ONE_LINE: f32 = 680.0;
const DELETE: &str = "Delete";

// ── Private helpers ───────────────────────
fn toolbar(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let gap = px(look, "--iro-space-2");
    let search = TextField::new("gallery-search", &s.gallery.search)
        .label("Search")
        .placeholder("Search")
        .start(&icons::SEARCH)
        .on_edit(|s: &mut App| &mut s.gallery.search)
        .search(|s: &mut App| s.gallery.search = TextEdit::new(""));
    let mut kinds = vec![SelectOption::new("", ALL)];
    kinds.extend(s.gallery.kinds.iter().map(|name| SelectOption::new(name.as_str(), kind(name).label)));
    let picked = s.gallery.kind.as_deref().unwrap_or_default();
    let kinds = fields::select(s, "gallery-kind", &kinds, picked, |s, kind| {
        s.gallery.kind = (!kind.is_empty()).then(|| kind.into());
    });
    let kinds = kinds.label("Type").width(140.0).build(look, layer);
    let tags = (!s.gallery.tags.is_empty() || s.gallery.tag.is_some()).then(|| {
        let picked = s.gallery.tag.as_deref().unwrap_or_default();
        let mut tags = vec![SelectOption::new("", ALL_TAGS)];
        let listed = s.gallery.tags.iter().take(TAGS);
        tags.extend(listed.map(|(tag, files)| SelectOption::new(tag, tag).hint(format::number(u64::from(*files)))));
        if !tags.iter().any(|tag| tag.value == picked) {
            tags.push(SelectOption::new(picked, picked));
        }
        let tags = fields::select(s, "gallery-tag", &tags, picked, |s, tag| {
            s.gallery.tag = (!tag.is_empty()).then(|| tag.into());
        });
        tags.label("Tag").width(140.0).build(look, layer)
    });
    let options = SORTS.map(|(_, label)| SelectOption::new(label, label));
    let now = SORTS.iter().find(|(sort, _)| *sort == s.gallery.sort).map_or("", |(_, label)| label);
    let sort = fields::select(s, "gallery-sort", &options, now, |s, picked| {
        if let Some((sort, _)) = SORTS.iter().find(|(_, label)| *label == picked) {
            s.gallery.sort = *sort;
        }
    });
    let sort = sort.label("Sort").width(120.0).build(look, layer);
    let find = IconButton::new(&icons::DUPLICATE, "Find duplicates").size(IconSize::Md).key("find-duplicates");
    let find = icon_end(look, IconSize::Md, find.on_press(|s: &mut App| duplicates::open(s, None)).build(look));
    let search = row().grow(1.0).min_w(0.0).child(search.build(look).w_full());
    let line = || row().w_full().gap(gap).items_center();
    if tags.is_some() && s.room.width() - folders::WIDTH < ONE_LINE {
        // The three share the line evenly.
        let filters = [Some(kinds), tags, Some(sort)].into_iter().flatten();
        let filters = line().children(filters.map(|filter| filter.grow(1.0).flex_basis(0.0).min_w(0.0)));
        return col().w_full().gap(gap).child(line().child(search).child(find)).child(filters);
    }
    line().child(search).child(kinds).children(tags).child(sort).child(find)
}

fn menu(s: &App, path: &str, marked: bool) -> Menu {
    let mut entries = vec![MenuEntry::Action(files::open_action()), MenuEntry::Action(files::show_action())];
    entries.extend(nsfw::entry(s, marked));
    entries.push(MenuEntry::Separator);
    entries.push(MenuEntry::Action(MenuAction::new(DELETE).icon(&icons::TRASH).danger(true)));
    let path = path.to_string();
    Menu::new(entries, move |s, picked, tx| match picked {
        files::OPEN => files::open(s, &path),
        files::SHOW => files::show(s, &path),
        nsfw::IS | nsfw::IS_NOT => nsfw::mark(s, &path, picked == nsfw::IS, tx),
        _ => ask_to_delete(s, &path, false),
    })
}

fn tile(s: &App, look: &Look, item: &GalleryItem) -> El {
    let facts = [item.duration.map(format::duration), Some(format::bytes(item.bytes)), item.site.clone()];
    let (path, own, viewed) = (item.path.clone(), item.path.clone(), item.view.is_some());
    let (facts, marked) = (format::facts(facts), item.nsfw);
    let leaves = s.gallery.leaving.as_ref().is_some_and(|leaving| leaving.has(&item.path));
    let tile = Tile { path: &item.path, name: &item.name, kind: &item.kind, facts, nsfw: marked, leaves };
    let tile =
        tile.build(s, look, move |s: &mut App| if viewed { viewer::open(s, &path) } else { files::open(s, &path) });
    with_menu(tile, format!("tile-{}", item.path), move |s| Some(menu(s, &own, marked)))
}

fn grid(s: &App, look: &Rc<Look>, gap: f32) -> El {
    // The sidebar, the gaps around and between, and nothing that stops the tiles from filling a wide window.
    let beside = folders::WIDTH + gap * 3.0;
    let columns = s.room.columns(beside, f32::INFINITY, TILE, gap);
    let width = (s.room.width() - beside - gap * (columns - 1) as f32) / columns as f32;
    let look = look.clone();
    let list = col().w_full().role("list").label("Library files").growth(GrowthSpec::default()).key("gallery-tiles");
    list.virtual_rows(
        s.gallery.items.len().div_ceil(columns),
        width * 9.0 / 16.0 + WORDS + gap,
        |_: &App, i| format!("tiles-{i}").into(),
        move |s: &App, i| {
            let items = |row: usize| s.gallery.items.iter().skip(row * columns).take(columns);
            for row in [Some(i + AHEAD), i.checked_sub(AHEAD)].into_iter().flatten() {
                items(row).for_each(|item| s.pictures.ahead(nsfw::picture(s, &item.path, item.nsfw)));
            }
            let mut cells: Vec<El> = items(i).map(|item| tile(s, &look, item)).collect();
            cells.resize_with(columns, el);
            tiles(columns, (gap, gap), cells).pb(gap)
        },
    )
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Rc<Look>, layer: &mut Vec<El>) -> El {
    if let Some(page) = duplicates::view(s, look, View::Gallery, layer) {
        return page;
    }
    if let Some(page) = viewer::view(s, look, layer) {
        return page;
    }
    let gap = px(&**look, "--iro-space-4");
    let gallery = &s.gallery;
    let empty = |title: &str| EmptyState::new(title).icon(&icons::IMAGES);
    let main = if let Some(why) = &gallery.error {
        center(look, empty("Couldn't read the library").text(why.as_str()).build(&**look))
    } else if !gallery.loaded {
        center(look, Spinner::new().build(&**look))
    } else if gallery.items.is_empty() {
        center(look, if gallery.narrowed() { empty("Nothing matches").build(&**look) } else { no_downloads(look) })
    } else {
        page::scroller(s, View::Gallery).child(grid(s, look, gap).pr(gap).pt(2.0))
    };
    let count = (!gallery.items.is_empty()).then(|| {
        let count = note(&**look, format::count(gallery.items.len() as u64, "file", false));
        row().w_full().h(px(&**look, "--iro-space-6")).items_center().child(count)
    });
    let head = col().w_full().gap(gap / 4.0).pr(gap).child(toolbar(s, look, layer)).children(count);
    let main = col().grow(1.0).min_w(0.0).h_full().gap(gap / 4.0).child(head).child(main);
    if let Some(deleting) = &gallery.deleting {
        let name = deleting.path.rsplit('/').next().unwrap_or(&deleting.path);
        let (title, description) = if deleting.folder {
            let all = "Everything in it is deleted from the disk for good, not moved to the trash.";
            (format!("Delete the folder \"{name}\"?"), all)
        } else {
            (format!("Delete \"{name}\"?"), "It's deleted from the disk for good, not moved to the trash.")
        };
        let question = Confirm {
            key: "delete-file",
            title,
            description: description.into(),
            confirm: DELETE,
            variant: Variant::Danger,
            busy: deleting.busy,
        };
        question.build(look, layer, |s: &mut App| s.gallery.deleting = None, delete);
    }
    let page = row().w_full().grow(1.0).min_h(0.0).gap(gap).pl(gap).pt(px(&**look, "--iro-space-2")).items_stretch();
    page.child(folders::view(s, look)).child(main)
}

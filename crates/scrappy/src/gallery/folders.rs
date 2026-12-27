//! Folders: the Gallery's sidebar: All files, then the library's folders as a tree. A click on a folder picks it and
//! opens it; only its arrow closes it (ADR-0021), as ← does, with → to open it. A right click opens it in the file
//! manager, or deletes one below the top level (ADR-0022).

// ── Imports ───────────────────────────────
use std::collections::HashSet;
use std::ops::Range;

use iro_ui::rune::{El, Icon, Key, KeyEvent, ScrollPos, ScrollSpec, Tx, col, el, icon, row};
use iro_ui::style::Look;
use iro_ui::{MenuAction, MenuEntry, headless, icons};
use scrappy_core::library::GalleryFolder;

use super::{ask_to_delete, pick};
use crate::app::App;
use crate::format;
use crate::parts::files;
use crate::parts::menu::{Menu, with_menu};
use crate::theme::{color, px, words};

// ── Constants ─────────────────────────────
pub const WIDTH: f32 = 208.0;
const ROW: f32 = 30.0;
/// A row with the gap under it.
const STEP: f32 = ROW + 1.0;
/// The rows drawn change this many at a time, with as many more on both sides of those in view.
const CHUNK: usize = 16;
const INDENT: f32 = 14.0;
const DELETE: &str = "Delete";

// ── Types ─────────────────────────────────
struct Line<'a> {
    /// None for all files.
    path: Option<&'a str>,
    name: &'a str,
    icon: &'static Icon,
    depth: usize,
    files: Option<u32>,
    /// Whether its subfolders show; none when it has none.
    open: Option<bool>,
}

// ── Private helpers ───────────────────────
fn toggle(s: &mut App, path: &str) {
    if !s.gallery.open.remove(path) {
        s.gallery.open.insert(path.into());
    }
}

fn menu(path: &str) -> Menu {
    let mut entries = vec![MenuEntry::Action(MenuAction::new("Open folder").icon(&icons::EXTERNAL_LINK))];
    // The library's own folders, at the top, can't be deleted.
    if path.contains('/') {
        entries.push(MenuEntry::Separator);
        entries.push(MenuEntry::Action(MenuAction::new(DELETE).icon(&icons::TRASH).danger(true)));
    }
    let path = path.to_string();
    Menu::new(entries, move |s, picked, _| match picked {
        DELETE => ask_to_delete(s, &path, true),
        _ => files::open(s, &path),
    })
}

fn line(s: &App, look: &Look, line: &Line) -> El {
    let picked = s.gallery.folder.as_deref() == line.path;
    let (space, quiet) = (px(look, "--iro-space-1"), color(look, "--iro-fg-3"));
    let key = line.path.unwrap_or("all");
    let path = line.path.map(str::to_string);

    let arrow = line.open.map(|open| {
        let chevron = icon(if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, 12.0).color(quiet);
        let arrow = row().size(20.0, ROW).center().child(chevron).key(format!("arrow-{key}")).focusable(false);
        let path = path.clone().unwrap_or_default();
        let label = format!("{} {}", if open { "Close" } else { "Open" }, line.name);
        headless::Button::new(arrow).label(label).on_press(move |s: &mut App| toggle(s, &path)).build()
    });
    let arrow = arrow.unwrap_or_else(|| el().size(20.0, ROW));

    let tone = if picked { "--iro-fg" } else { "--iro-fg-2" };
    let name = words(look, line.name, "--iro-text-sm", tone).truncate();
    let files = line.files.map(|files| words(look, format::number(files.into()), "--iro-text-xs", "--iro-fg-4"));
    let main = row().grow(1.0).min_w(0.0).h(ROW).gap(space * 1.5).pr(space * 2.0).items_center();
    let main = main.radius(px(look, "--iro-radius-sm")).focus_ring(2.0, -2.0, color(look, "--iro-focus"));
    let main = main.child(icon(line.icon, 15.0).color(quiet));
    let main = main.child(row().grow(1.0).min_w(0.0).child(name)).children(files);
    let (pressed, open, keyed) = (path.clone(), line.open, path.clone());
    let main = headless::Button::new(main.key(format!("folder-{key}"))).label(line.name).pressed(picked);
    let main = main.on_press(move |s: &mut App| pick(s, pressed.as_deref())).build();
    let main = main.on_key(move |s: &mut App, key: &KeyEvent, _: &mut Tx| {
        let act = matches!((&key.key, open), (Key::Right, Some(false)) | (Key::Left, Some(true)));
        if act && let Some(path) = &keyed {
            toggle(s, path);
        }
        act
    });

    let line_ = row().w_full().pl(line.depth as f32 * INDENT).items_center().radius(px(look, "--iro-radius-sm"));
    let line_ = line_.hover(color(look, "--clean-picked")).child(arrow).child(main);
    let line_ = if picked { line_.fill(color(look, "--clean-picked")) } else { line_ };
    match path {
        Some(path) => with_menu(line_, format!("in-{path}"), move |_| Some(menu(&path))),
        None => line_.key("in-all"),
    }
}

fn is_in(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

/// The folders that show, those in a closed one left out. Each comes right before its own in `folders`.
fn lines<'a>(folders: &'a [GalleryFolder], open: &HashSet<String>) -> Vec<Line<'a>> {
    let mut lines =
        vec![Line { path: None, name: "All files", icon: &icons::IMAGES, depth: 0, files: None, open: None }];
    let mut closed: Option<&str> = None;
    for (i, folder) in folders.iter().enumerate() {
        let path = folder.path.as_str();
        if closed.is_some_and(|closed| is_in(path, closed)) {
            continue;
        }
        let has = folders.get(i + 1).is_some_and(|next| is_in(&next.path, path));
        let open = has && open.contains(path);
        closed = (has && !open).then_some(path);
        lines.push(Line {
            path: Some(path),
            name: path.rsplit('/').next().unwrap_or(path),
            icon: if open { &icons::FOLDER_OPEN } else { &icons::FOLDER },
            depth: path.matches('/').count(),
            files: Some(folder.files),
            open: has.then_some(open),
        });
    }
    lines
}

// ── Public API ────────────────────────────
/// The rows to draw with the list `down` from its top, in points, and `tall`.
pub fn drawn(down: f32, tall: f32) -> Range<usize> {
    let chunk = |at: f32| (at.max(0.0) / STEP) as usize / CHUNK;
    chunk(down).saturating_sub(1) * CHUNK..(chunk(down + tall) + 2) * CHUNK
}

pub fn view(s: &App, look: &Look) -> El {
    let all = lines(&s.gallery.folders, &s.gallery.open);
    // By hand: the window's one virtual list is the tiles.
    let (from, to) = (s.gallery.drawn.start.min(all.len()), s.gallery.drawn.end.min(all.len()));
    let space = |rows: usize| el().w_full().h(rows as f32 * STEP);
    let shown = all[from..to].iter().map(|one| line(s, look, one).mb(STEP - ROW));
    let list = col().w_full().role("navigation").label("Folders").focus_group();
    let list = list.child(space(from).key("above")).children(shown).child(space(all.len() - to).key("below"));
    let bottom = px(look, "--iro-space-4");
    let list = col().w(WIDTH).h_full().scroll(ScrollSpec::default()).key("folders").child(list.pb(bottom));
    list.on_scroll_offset_state(|s: &mut App, at: ScrollPos, tx: &mut Tx| {
        let drawn = drawn(at.offset[1], at.viewport[1]);
        if s.gallery.drawn == drawn {
            tx.live_only();
        }
        s.gallery.drawn = drawn;
    })
}

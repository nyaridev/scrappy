//! Tile: a recent download on Home: its picture opens it in its app, the button shows it in the file manager.

// ── Imports ───────────────────────────────
use iro_ui::MenuEntry;
use iro_ui::rune::El;
use iro_ui::style::Look;
use scrappy_core::library::RecentDownload;

use crate::app::App;
use crate::format;
use crate::parts::menu::{Menu, with_menu};
use crate::parts::{files, nsfw, tile::Tile};

/// The tile of `file`.
pub fn recent(s: &App, look: &Look, file: &RecentDownload) -> El {
    let facts = format::facts([
        Some(format::when(file.downloaded_at, format::now(), s.clock_24.get())),
        Some(format::bytes(file.bytes)),
        file.site.clone(),
    ]);
    let (path, own, marked) = (file.path.clone(), file.path.clone(), file.nsfw);
    let leaves = s.home.leaving.as_ref().is_some_and(|leaving| leaving.has(&file.path));
    let tile = Tile { path: &file.path, name: &file.name, kind: &file.kind, facts, nsfw: file.nsfw, leaves };
    let tile = tile.build(s, look, move |s: &mut App| files::open(s, &path));
    with_menu(tile, format!("recent-{}", file.path), move |s| {
        let path = own.clone();
        let mut entries: Vec<_> = [files::open_action(), files::show_action()].map(MenuEntry::Action).into();
        entries.extend(nsfw::entry(s, marked));
        Some(Menu::new(entries, move |s, picked, tx| match picked {
            files::OPEN => files::open(s, &path),
            nsfw::IS | nsfw::IS_NOT => nsfw::mark(s, &path, picked == nsfw::IS, tx),
            _ => files::show(s, &path),
        }))
    })
}

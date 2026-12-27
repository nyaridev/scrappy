//! Tile: a recent download on Home: its picture opens it in its app, the button shows it in the file manager.

// ── Imports ───────────────────────────────
use iro_ui::MenuEntry;
use iro_ui::rune::El;
use iro_ui::style::Look;
use scrappy_core::library::RecentDownload;

use crate::app::App;
use crate::format;
use crate::parts::menu::{Menu, with_menu};
use crate::parts::{files, tile::Tile};

/// The tile of `file`.
pub fn recent(s: &App, look: &Look, file: &RecentDownload) -> El {
    let facts = format::facts([
        Some(format::when(file.downloaded_at, format::now(), s.clock_24.get())),
        Some(format::bytes(file.bytes)),
        file.site.clone(),
    ]);
    let (path, own) = (file.path.clone(), file.path.clone());
    let tile = Tile { path: &file.path, name: &file.name, kind: &file.kind, facts };
    let tile = tile.build(s, look, move |s: &mut App| files::open(s, &path));
    with_menu(tile, format!("recent-{}", file.path), move |_| {
        let path = own.clone();
        let entries = [files::open_action(), files::show_action()].map(MenuEntry::Action);
        Some(Menu::new(entries.into(), move |s, picked, _| match picked {
            files::OPEN => files::open(s, &path),
            _ => files::show(s, &path),
        }))
    })
}

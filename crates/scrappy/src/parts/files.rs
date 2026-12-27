//! Files: what can be done with a library file from a tile, a row or its right-click menu: opening it, showing it in the
//! file manager. A failure shows as a toast.

// ── Imports ───────────────────────────────
use std::path::PathBuf;

use iro_ui::icons;
use iro_ui::rune::{OpenPathError, Tx};
use iro_ui::{IconButton, IconSize, MenuAction};
use scrappy_core::library;

use crate::app::App;

// ── Constants ─────────────────────────────
pub const OPEN: &str = "Open";
pub const SHOW: &str = "Show in folder";
pub const COPY_LINK: &str = "Copy link";

// ── Private helpers ───────────────────────
/// Finds the library file at `path`, then does `act` with it.
fn with_file(s: &App, path: &str, failed: &'static str, act: fn(&mut Tx, PathBuf) -> Result<(), OpenPathError>) {
    let path = path.to_string();
    s.backend.run(
        move |services| library::locate(&services.library()?, &path),
        move |s, file, tx| {
            if let Err(why) = file.and_then(|file| act(tx, file).map_err(|error| error.to_string())) {
                s.fail(failed, why, tx);
            }
        },
    );
}

// ── Public API ────────────────────────────
/// Opens a library file in its default app.
pub fn open(s: &App, path: &str) {
    with_file(s, path, "Couldn't open the file", |tx, file| tx.open_path(file));
}

/// Shows it in the system's file manager.
pub fn show(s: &App, path: &str) {
    with_file(s, path, "Couldn't show the file", |tx, file| tx.reveal_path(file));
}

/// The button that shows a library file in the file manager.
pub fn show_button(path: &str) -> IconButton {
    let path = path.to_string();
    IconButton::new(&icons::FOLDER_OPEN, SHOW).size(IconSize::Sm).on_press(move |s: &mut App| show(s, &path))
}

pub fn open_action() -> MenuAction {
    MenuAction::new(OPEN).icon(&icons::EXTERNAL_LINK)
}

pub fn show_action() -> MenuAction {
    MenuAction::new(SHOW).icon(&icons::FOLDER_OPEN)
}

pub fn copy_action() -> MenuAction {
    MenuAction::new(COPY_LINK).icon(&icons::COPY)
}

//! Folder: the system's folder picker, which the first-run screen opens, and the field a library folder is typed in or
//! filled from it, with what scrappy-core finds there, for the dialog that changes the library.

// ── Imports ───────────────────────────────
use std::path::PathBuf;

use iro_ui::rune::{El, FileDialogOptions, TextEdit, Tx};
use iro_ui::style::Look;
use iro_ui::{BannerTone, Button, Field, TextField, icons};
use scrappy_core::library::{self, FolderCheck};

use super::fields;
use crate::app::App;
use crate::shell::Notice;
use crate::wake::Wake;

// ── Constants ─────────────────────────────
/// How long typing pauses before the folder is looked at, in seconds.
const PAUSE: f64 = 0.3;

// ── Types ─────────────────────────────────
#[derive(Default)]
pub struct State {
    path: TextEdit,
    /// The path as it was at the last poll, and since when.
    last: String,
    since: f64,
    /// The path that was looked at last.
    asked: Option<String>,
    found: Option<Result<FolderCheck, String>>,
}

// ── Private helpers ───────────────────────
fn browse(_: &mut App, tx: &mut Tx) {
    pick(tx, |s, path| s.folder.path = TextEdit::new(path.to_string_lossy()));
}

/// It has files in it that aren't a library's.
fn filled(found: &FolderCheck) -> bool {
    found.exists && !found.library && !found.empty
}

// ── Public API ────────────────────────────
/// Asks for a folder in the system's picker; `then` gets the one picked.
pub fn pick(tx: &mut Tx, then: impl FnOnce(&mut App, PathBuf) + 'static) {
    let options = FileDialogOptions { title: "Choose a library folder".into(), ..FileDialogOptions::default() };
    tx.open_folder(options, |s: &mut App, picked, tx| match picked {
        Ok(Some(path)) => then(s, path),
        Ok(None) => {}
        Err(why) => s.fail("Couldn't open the folder picker", why.to_string(), tx),
    });
}

impl State {
    pub fn typed(&self) -> &str {
        self.path.text.trim()
    }

    /// What's at the typed path; `None` until it's looked at, or when it can't be a library.
    pub fn found(&self) -> Option<&FolderCheck> {
        self.found.as_ref()?.as_ref().ok()
    }

    /// Whether the folder can be used: when it's to be `empty`, a new or empty one.
    pub fn usable(&self, empty: bool) -> bool {
        self.found().is_some_and(|found| found.writable && !(empty && found.exists && !found.empty))
    }

    /// What using it is called.
    pub fn action(&self) -> &'static str {
        match self.found() {
            Some(found) if found.library => "Use this library",
            Some(found) if filled(found) => "Use this folder",
            _ => "Create library",
        }
    }

    #[cfg(any(test, debug_assertions))]
    pub fn pretend(path: &str, found: Result<FolderCheck, String>) -> State {
        let (last, asked) = (path.to_string(), Some(path.to_string()));
        State { path: TextEdit::new(path), last, since: 0.0, asked, found: Some(found) }
    }
}

/// Looks at the typed folder once typing pauses.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) {
    let folder = &mut s.folder;
    let path = folder.path.text.trim();
    if path != folder.last {
        (folder.last, folder.since, folder.found) = (path.into(), now, None);
    }
    if folder.last.is_empty() || (folder.asked.as_ref() == Some(&folder.last)) {
        // Typed away and back again: looked at once more.
        if folder.found.is_none() && folder.last.is_empty() {
            folder.asked = None;
        }
        return;
    }
    let left = folder.since + PAUSE - now;
    if left > 0.0 {
        return Wake::Folder.after(tx, left);
    }
    let path = folder.last.clone();
    folder.asked = Some(path.clone());
    let own = path.clone();
    s.backend.run(
        move |_| library::check(&path),
        move |s, found, _| {
            if s.folder.last == own {
                s.folder.found = Some(found);
            }
        },
    );
}

/// The field with its Browse button; `act` runs on Enter, and with `empty` a folder with files is refused.
pub fn field(s: &App, look: &Look, locked: bool, empty: bool, act: fn(&mut App)) -> El {
    let folder = &s.folder;
    let error = match &folder.found {
        Some(Err(why)) => Some(why.as_str()),
        Some(Ok(found)) if !found.writable => Some("Can't use this folder."),
        Some(Ok(found)) if empty && found.exists && !found.empty => Some("Choose an empty folder."),
        _ => None,
    };
    let input = TextField::new("library-folder", &folder.path)
        .label("Folder")
        .start(&icons::FOLDER)
        .invalid(error.is_some())
        .disabled(locked)
        .on_edit(|s: &mut App| &mut s.folder.path);
    let mut field = Field::new("Folder");
    if folder.found().is_some_and(|found| !found.exists) {
        field = field.hint("New folder.");
    }
    if let Some(error) = error {
        field = field.error(error);
    }
    let browse = Button::new("Browse").key("browse").icon(&icons::FOLDER_OPEN).disabled(locked).on_press(browse);
    field.build(look, &["iro-text-field"], move |within, _| {
        fields::with_button(look, fields::on_enter(input.build(within), act), browse, None)
    })
}

/// Says that a folder with files in it keeps them.
pub fn warning(s: &App, look: &Look) -> Option<El> {
    let filled = s.folder.found().is_some_and(|found| found.writable && filled(found));
    let line = "This folder isn't empty. Nothing in it is moved or deleted.";
    filled.then(|| Notice::new(BannerTone::Warning, line).build(look))
}

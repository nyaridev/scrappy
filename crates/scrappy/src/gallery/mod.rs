//! Gallery: every file in the library folder as tiles, read again as the folder changes: a folder sidebar, a search that
//! runs as you type, a type filter and a sort. Delete asks first, then deletes for good (ADR-0022).

mod folders;
mod view;

// ── Imports ───────────────────────────────
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use iro_ui::rune::{TextEdit, Tx};
use scrappy_core::library::{self, GalleryFolder, GalleryItem, GalleryQuery, GallerySort};

use crate::app::{App, View};
use crate::parts::files;
use crate::shell::page;

pub use view::view;

// ── Constants ─────────────────────────────
/// A changed folder is read again at most this often, in seconds: a grab saves a thousand files one by one.
const RELOAD_EVERY: f64 = 1.0;

// ── Types ─────────────────────────────────
/// What was asked to be deleted.
struct Deleting {
    path: String,
    folder: bool,
    busy: bool,
}

pub struct State {
    search: TextEdit,
    kind: Option<String>,
    folder: Option<String>,
    sort: GallerySort,
    pub items: Rc<[GalleryItem]>,
    kinds: Vec<String>,
    folders: Vec<GalleryFolder>,
    /// Folders whose subfolders show.
    open: HashSet<String>,
    /// What was read last; none before the first time.
    read: Option<GalleryQuery>,
    /// Something was read, so there's a list to show.
    loaded: bool,
    loading: bool,
    /// The folder changed since it was read.
    stale: bool,
    read_at: f64,
    error: Option<String>,
    deleting: Option<Deleting>,
}

impl Default for State {
    fn default() -> State {
        State {
            search: TextEdit::new(""),
            kind: None,
            folder: None,
            sort: GallerySort::Newest,
            items: Rc::new([]),
            kinds: Vec::new(),
            folders: Vec::new(),
            open: HashSet::new(),
            read: None,
            loaded: false,
            loading: false,
            stale: false,
            read_at: 0.0,
            error: None,
            deleting: None,
        }
    }
}

// ── Private helpers ───────────────────────
impl State {
    fn wanted(&self) -> GalleryQuery {
        let search = self.search.text.trim();
        GalleryQuery {
            kind: self.kind.clone(),
            folder: self.folder.clone(),
            search: (!search.is_empty()).then(|| search.into()),
            sort: self.sort,
        }
    }

    /// Something keeps files out of the list.
    fn narrowed(&self) -> bool {
        self.kind.is_some() || self.folder.is_some() || !self.search.text.trim().is_empty()
    }
}

fn load(s: &mut App) {
    let query = s.gallery.wanted();
    (s.gallery.loading, s.gallery.stale) = (true, false);
    let moved = s.gallery.read.replace(query.clone()).is_some_and(|before| before != query);
    s.backend.run(
        move |services| library::gallery(&services.library()?, &services.disk, &query),
        move |s, read, tx| {
            let gallery = &mut s.gallery;
            (gallery.loading, gallery.read_at) = (false, tx.clock());
            match read {
                Ok(read) => {
                    (gallery.items, gallery.kinds, gallery.folders) = (read.items.into(), read.kinds, read.folders);
                    (gallery.loaded, gallery.error) = (true, None);
                    if moved {
                        page::to_top(View::Gallery, tx);
                    }
                }
                Err(why) => gallery.error = Some(why),
            }
        },
    );
}

/// Opens a file in its app.
fn open(s: &mut App, path: &str) {
    files::open(s, path);
}

/// Picks a folder, and shows what's in it in the sidebar.
fn pick(s: &mut App, folder: Option<&str>) {
    s.gallery.folder = folder.map(Into::into);
    s.gallery.open.extend(folder.map(Into::into));
}

fn ask_to_delete(s: &mut App, path: &str, folder: bool) {
    s.gallery.deleting = Some(Deleting { path: path.into(), folder, busy: false });
}

fn delete(s: &mut App) {
    let Some(deleting) = s.gallery.deleting.as_mut().filter(|deleting| !deleting.busy) else { return };
    deleting.busy = true;
    let path = deleting.path.clone();
    let gone = path.clone();
    s.backend.run(
        move |services| library::remove(&services.library()?, &path),
        move |s, removed, tx| {
            (s.gallery.deleting, s.gallery.stale) = (None, true);
            match removed {
                // A deleted folder that was picked, or held the one picked, leaves nothing to show.
                Ok(()) => {
                    let inside = |folder: &String| {
                        folder.strip_prefix(&gone).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                    };
                    s.gallery.folder = s.gallery.folder.take().filter(|folder| !inside(folder));
                }
                Err(why) => s.fail("Couldn't delete it", why, tx),
            }
        },
    );
}

// ── Public API ────────────────────────────
/// The library folder changed: it's read again once the Gallery shows.
pub fn changed(s: &mut App) {
    s.gallery.stale = true;
}

pub fn poll(s: &mut App, now: f64, tx: &mut Tx) {
    if s.view != View::Gallery || !s.ready() || s.gallery.loading {
        return;
    }
    if s.gallery.read.as_ref() != Some(&s.gallery.wanted()) {
        return load(s);
    }
    if s.gallery.stale {
        let left = s.gallery.read_at + RELOAD_EVERY - now;
        if left > 0.0 {
            return tx.wake_after(Duration::from_secs_f64(left));
        }
        load(s);
    }
}

/// A made-up library, for scenes and tests.
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut App, items: Vec<GalleryItem>, folders: Vec<GalleryFolder>) {
    let kinds: std::collections::BTreeSet<String> = items.iter().map(|item| item.kind.clone()).collect();
    s.gallery.kinds = kinds.into_iter().collect();
    (s.gallery.items, s.gallery.folders, s.gallery.loaded) = (items.into(), folders, true);
    s.gallery.read = Some(s.gallery.wanted());
}

#[cfg(any(test, debug_assertions))]
pub fn pretend_folder(s: &mut App, folder: &str) {
    for (at, _) in folder.match_indices('/') {
        s.gallery.open.insert(folder[..at].into());
    }
    pick(s, Some(folder));
}

#[cfg(any(test, debug_assertions))]
pub fn pretend_delete(s: &mut App, path: &str) {
    ask_to_delete(s, path, true);
}

#[cfg(test)]
mod tests;

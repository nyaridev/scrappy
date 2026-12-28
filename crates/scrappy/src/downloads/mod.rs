//! Downloads: the kept downloads, from every page and the extension, and following each while it runs.

pub mod queue;
mod view;

// ── Imports ───────────────────────────────
use std::collections::HashSet;

use iro_ui::rune::Tx;
use scrappy_core::jobs::{JobId, JobProgress, JobResult};
use scrappy_core::media::{DownloadEntry, DownloadSource, DownloadState};

use crate::app::App;
use crate::wake::Wake;

pub use view::view;

// ── Constants ─────────────────────────────
/// The list is read again at most this often, in seconds: a grab of a thousand files ends a thousand times.
const RELOAD_EVERY: f64 = 0.5;

// ── Types ─────────────────────────────────
#[derive(Default)]
pub struct State {
    /// Newest first.
    pub entries: Vec<DownloadEntry>,
    /// The page shows only those from here.
    from: Option<DownloadSource>,
    /// Jobs the list was read again for already: tool installs report progress too and aren't downloads.
    looked_up: HashSet<JobId>,
    /// The list changed in scrappy-core since it was read.
    stale: bool,
    loading: bool,
    /// When it was read last.
    read_at: f64,
}

// ── Public API ────────────────────────────
impl State {
    pub fn of(&self, id: JobId) -> Option<&DownloadEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// Those that run or wait, the ones that run first.
    pub fn active(&self) -> impl Iterator<Item = &DownloadEntry> {
        let all = |state| self.entries.iter().filter(move |entry| entry.state == state);
        all(DownloadState::Running).chain(all(DownloadState::Queued))
    }

    /// How many still run or wait.
    pub fn busy(&self) -> usize {
        self.active().count()
    }

    /// Takes the list as scrappy-core has it, oldest first.
    pub fn keep(&mut self, mut entries: Vec<DownloadEntry>) {
        entries.reverse();
        self.entries = entries;
    }
}

/// Reads the list again.
pub fn load(s: &mut App) {
    s.downloads.loading = true;
    s.downloads.stale = false;
    s.backend.run(
        |services| services.downloads.list(),
        |s, entries, tx| {
            s.downloads.loading = false;
            s.downloads.read_at = tx.clock();
            s.downloads.keep(entries);
        },
    );
}

/// The page's own downloads changed: the list is read again.
pub fn changed(s: &mut App) {
    s.downloads.stale = true;
}

/// Takes a finished download out of the list; its file stays.
pub fn remove(s: &mut App, id: JobId) {
    s.downloads.entries.retain(|entry| entry.id != id);
    // A read under way may still have it.
    s.downloads.stale |= s.downloads.loading;
    s.backend.run(
        move |services| services.downloads.remove(id),
        |s, entries, tx| match entries {
            Ok(entries) => s.downloads.keep(entries),
            Err(why) => {
                s.downloads.stale = true;
                s.fail("Couldn't remove the download", why, tx);
            }
        },
    );
}

/// Takes out the finished ones, or only those from `source`.
pub fn clear(s: &mut App, source: Option<DownloadSource>) {
    s.downloads.stale |= s.downloads.loading;
    s.backend.run(move |services| services.downloads.clear(source), |s, entries, _| s.downloads.keep(entries));
}

/// A job reported: one that isn't in the list yet may be a download the extension started.
pub fn progressed(s: &mut App, progress: &JobProgress) {
    if s.downloads.of(progress.id).is_none() && s.downloads.looked_up.insert(progress.id) {
        s.downloads.stale = true;
    }
}

/// A job ended.
pub fn ended(s: &mut App, id: JobId, _: &JobResult) {
    s.downloads.looked_up.remove(&id);
    s.downloads.stale = true;
}

/// Reads the list again once it's due.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) {
    if !s.downloads.stale || s.downloads.loading {
        return;
    }
    let left = s.downloads.read_at + RELOAD_EVERY - now;
    if left > 0.0 {
        Wake::Downloads.after(tx, left);
    } else {
        load(s);
    }
}

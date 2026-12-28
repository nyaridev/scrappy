//! Duplicates: finds copies of the same picture in the whole library, from the Gallery, or in a hunt's folder: how alike
//! they must be, the scan, then each group with its best copy marked and the rest picked for the trash.

mod view;

// ── Imports ───────────────────────────────
use std::collections::HashSet;

use iro_ui::rune::Tx;
use scrappy_core::dedupe::{self, DuplicateRequest, Picture, Strictness};
use scrappy_core::jobs::{JobId, JobResult};

use crate::app::{App, View};
use crate::wake::Wake;
use crate::{format, gallery, reports};

pub use view::view;

// ── Constants ─────────────────────────────
/// How long a scan runs before its progress shows, in seconds: one that ends at once doesn't flash it.
const SHOW_AFTER: f64 = 0.3;

// ── Types ─────────────────────────────────
/// The page, open in place of the one it was opened from.
pub struct State {
    /// The page it was opened from.
    from: View,
    /// The folder looked through; none for the whole library.
    folder: Option<String>,
    strictness: Strictness,
    /// A scan runs, since when, and whether that shows.
    since: Option<f64>,
    running: bool,
    job: Option<JobId>,
    /// What the last scan found, the best copy of each group first; none before one ended.
    groups: Option<Vec<Vec<Picture>>>,
    error: Option<String>,
    /// Copies picked for the trash, by path.
    picked: HashSet<String>,
    /// Some copies went to the trash.
    cleaned: bool,
    asking: bool,
    trashing: bool,
}

// ── Private helpers ───────────────────────
fn start(s: &mut App, now: f64) {
    let Some(page) = s.duplicates.as_mut().filter(|page| page.since.is_none()) else { return };
    (page.since, page.error) = (Some(now), None);
    let request = DuplicateRequest { folder: page.folder.clone(), strictness: page.strictness };
    s.backend.run(
        |services| Ok(services.duplicates.start(&services.jobs, services.library()?, request)),
        |s, started: Result<JobId, String>, tx| match (started, &mut s.duplicates) {
            (Ok(id), Some(page)) => {
                page.job = Some(id);
                reports::when_done(s, id, tx, move |s, result, _| finish(s, id, result.clone()));
            }
            // The page closed meanwhile.
            (Ok(id), None) => reports::stop(s, id),
            (Err(why), Some(page)) => (page.since, page.running, page.error) = (None, false, Some(why)),
            (Err(_), None) => {}
        },
    );
}

fn finish(s: &mut App, id: JobId, result: JobResult) {
    s.backend.run(
        move |services| services.duplicates.take(id),
        move |s, groups, _| {
            let Some(page) = s.duplicates.as_mut().filter(|page| page.job == Some(id)) else { return };
            (page.since, page.running, page.job) = (None, false, None);
            match result {
                JobResult::Done => keep(page, groups.unwrap_or_default()),
                JobResult::Failed { message } => (page.groups, page.error) = (None, Some(message)),
                JobResult::Cancelled => page.groups = None,
            }
        },
    );
}

/// Shows the groups, every copy but each one's best picked.
fn keep(page: &mut State, groups: Vec<Vec<Picture>>) {
    page.picked = groups.iter().flat_map(|group| &group[1..]).map(|picture| picture.path.clone()).collect();
    (page.groups, page.cleaned) = (Some(groups), false);
}

fn toggle(s: &mut App, path: &str) {
    if let Some(page) = &mut s.duplicates
        && !page.picked.remove(path)
    {
        page.picked.insert(path.into());
    }
}

/// Drops `gone` from the groups; one copy left is no duplicate.
fn drop_gone(page: &mut State, gone: &HashSet<String>) {
    page.picked.retain(|path| !gone.contains(path));
    for group in page.groups.iter_mut().flatten() {
        group.retain(|picture| !gone.contains(&picture.path));
    }
    if let Some(groups) = &mut page.groups {
        groups.retain(|group| group.len() > 1);
    }
    page.cleaned |= !gone.is_empty();
}

fn trash(s: &mut App) {
    let Some(page) = s.duplicates.as_mut().filter(|page| !page.trashing) else { return };
    page.trashing = true;
    let paths: Vec<String> = page.picked.iter().cloned().collect();
    s.backend.run(
        move |services| {
            let root = services.library()?;
            let moved = dedupe::trash(&root, &paths);
            // Whether it worked or not, only those that went leave the list.
            let gone: HashSet<String> = paths.into_iter().filter(|path| !root.join(path).exists()).collect();
            Ok((moved, gone))
        },
        |s, answer: Result<(Result<u32, String>, HashSet<String>), String>, tx| {
            gallery::changed(s);
            let (moved, gone) = answer.unwrap_or_else(|why| (Err(why), HashSet::new()));
            if let Some(page) = &mut s.duplicates {
                (page.trashing, page.asking) = (false, false);
                drop_gone(page, &gone);
            }
            match moved {
                Ok(moved) => s.done(format!("Moved {} to the trash", format::count(moved.into(), "file", false)), tx),
                Err(why) => s.fail("Couldn't move every file", why, tx),
            }
        },
    );
}

fn close(s: &mut App) {
    if let Some(id) = s.duplicates.take().and_then(|page| page.job) {
        reports::stop(s, id);
    }
}

// ── Public API ────────────────────────────
/// A scan runs.
pub fn busy(s: &App) -> bool {
    s.duplicates.as_ref().is_some_and(|page| page.since.is_some())
}

/// Opens the page over the one that shows, for the whole library or one folder of it.
pub fn open(s: &mut App, folder: Option<String>) {
    close(s);
    s.duplicates = Some(State {
        from: s.view,
        folder,
        strictness: Strictness::Normal,
        since: None,
        running: false,
        job: None,
        groups: None,
        error: None,
        picked: HashSet::new(),
        cleaned: false,
        asking: false,
        trashing: false,
    });
}

/// Shows a scan's progress once it has run for a moment.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let Some(page) = s.duplicates.as_mut().filter(|page| !page.running) else { return false };
    let Some(since) = page.since else { return false };
    let left = since + SHOW_AFTER - now;
    if left > 0.0 {
        Wake::Duplicates.after(tx, left);
        return false;
    }
    page.running = true;
    true
}

/// Made-up groups, for scenes and tests.
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut App, groups: Vec<Vec<Picture>>) {
    open(s, None);
    if let Some(page) = &mut s.duplicates {
        keep(page, groups);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn a_group_goes_once_one_copy_is_left() {
        let mut s = fake::app();
        pretend(&mut s, fake::duplicates());
        let page = s.duplicates.as_mut().unwrap();
        assert_eq!(page.groups.as_ref().unwrap().len(), 3);
        let first: HashSet<String> =
            page.groups.as_ref().unwrap()[0][1..].iter().map(|picture| picture.path.clone()).collect();
        assert!(first.is_subset(&page.picked), "every copy but the best starts picked");
        drop_gone(page, &first);
        assert_eq!(page.groups.as_ref().unwrap().len(), 2);
        assert!(page.picked.is_disjoint(&first) && page.cleaned);
    }
}

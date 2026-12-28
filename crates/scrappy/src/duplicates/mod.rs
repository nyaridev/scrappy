//! Duplicates: finds copies of the same picture or recording in the whole library, from the Gallery, or of pictures in a
//! hunt's folder: how alike they must be, the scan, then each group with its best copy marked and the rest picked for
//! the trash. A recording's copies can be played first.

mod listen;
mod sounds;
mod view;

// ── Imports ───────────────────────────────
use std::collections::HashSet;

use iro_ui::rune::Tx;
use scrappy_core::dedupe::{self, DuplicateRequest, Found, Group, Kinds, Strictness};
use scrappy_core::jobs::{JobId, JobResult};

use crate::app::{App, View};
use crate::backend::Services;
use crate::wake::Wake;
use crate::{format, gallery, reports, viewer};

pub use listen::pause;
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
    kinds: Kinds,
    strictness: Strictness,
    /// A scan runs, since when, and whether that shows.
    since: Option<f64>,
    running: bool,
    job: Option<JobId>,
    /// What the last scan found, the best copy of each group first; none before one ended.
    groups: Option<Vec<Group>>,
    /// Audio files it couldn't compare without FFmpeg.
    unheard: usize,
    error: Option<String>,
    /// Copies picked for the trash, by path.
    picked: HashSet<String>,
    /// Some copies went to the trash.
    cleaned: bool,
    asking: bool,
    trashing: bool,
    /// The copy that plays, or did last.
    listening: Option<listen::Listening>,
}

// ── Private helpers ───────────────────────
fn start(s: &mut App, now: f64) {
    listen::end(s);
    let Some(page) = s.duplicates.as_mut().filter(|page| page.since.is_none()) else { return };
    (page.since, page.error) = (Some(now), None);
    let request = DuplicateRequest { folder: page.folder.clone(), kinds: page.kinds, strictness: page.strictness };
    s.backend.run(
        |services| {
            let Services { duplicates, jobs, toolbox, disk, .. } = services;
            Ok(duplicates.start(jobs, toolbox, disk, services.library()?, request))
        },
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
        move |s, found, _| {
            let Some(page) = s.duplicates.as_mut().filter(|page| page.job == Some(id)) else { return };
            (page.since, page.running, page.job) = (None, false, None);
            match result {
                JobResult::Done => keep(page, found.unwrap_or_default()),
                JobResult::Failed { message } => (page.groups, page.error) = (None, Some(message)),
                JobResult::Cancelled => page.groups = None,
            }
        },
    );
}

/// Shows the groups, every copy but each one's best picked.
fn keep(page: &mut State, found: Found) {
    let worse = found.groups.iter().flat_map(|group| &group.copies[1..]);
    page.picked = worse.map(|copy| copy.path().to_string()).collect();
    (page.groups, page.unheard, page.cleaned) = (Some(found.groups), found.unheard, false);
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
        // The reason was the first one's.
        if gone.contains(group.copies[0].path()) {
            group.best = None;
        }
        group.copies.retain(|copy| !gone.contains(copy.path()));
    }
    if let Some(groups) = &mut page.groups {
        groups.retain(|group| group.copies.len() > 1);
    }
    page.cleaned |= !gone.is_empty();
}

fn trash(s: &mut App) {
    let Some(page) = s.duplicates.as_mut().filter(|page| !page.trashing) else { return };
    page.trashing = true;
    let paths: Vec<String> = page.picked.iter().cloned().collect();
    let held = page.listening.as_ref().is_some_and(|copy| page.picked.contains(copy.path()));
    if held {
        listen::end(s);
    }
    s.backend.run(
        move |services| {
            if held {
                std::thread::sleep(viewer::RELEASED);
            }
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
    listen::end(s);
    if let Some(id) = s.duplicates.take().and_then(|page| page.job) {
        reports::stop(s, id);
    }
}

fn scanning(s: &mut App, now: f64, tx: &mut Tx) -> bool {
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
        // A hunt saves only pictures.
        kinds: if folder.is_some() { Kinds::Pictures } else { Kinds::All },
        folder,
        strictness: Strictness::Normal,
        since: None,
        running: false,
        job: None,
        groups: None,
        unheard: 0,
        error: None,
        picked: HashSet::new(),
        cleaned: false,
        asking: false,
        trashing: false,
        listening: None,
    });
}

/// Shows a scan's progress once it has run for a moment, and moves on what plays.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    scanning(s, now, tx) | listen::poll(s, now, tx)
}

/// Made-up groups, for scenes and tests.
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut App, groups: Vec<Group>) {
    open(s, None);
    if let Some(page) = &mut s.duplicates {
        keep(page, Found { groups, unheard: 0 });
    }
}

/// The first copy of the first group plays, for scenes and tests.
#[cfg(any(test, debug_assertions))]
pub fn pretend_playing(s: &mut App) {
    let first =
        s.duplicates.as_ref().and_then(|page| page.groups.as_ref()?.first()).map(|group| group.copies[0].path());
    let copy = first.map(listen::Listening::pretend);
    if let Some(page) = &mut s.duplicates {
        page.listening = copy;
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
            page.groups.as_ref().unwrap()[0].copies[1..].iter().map(|copy| copy.path().to_string()).collect();
        assert!(first.is_subset(&page.picked), "every copy but the best starts picked");
        drop_gone(page, &first);
        assert_eq!(page.groups.as_ref().unwrap().len(), 2);
        assert!(page.picked.is_disjoint(&first) && page.cleaned);
    }

    #[test]
    fn the_reason_goes_with_the_copy_it_was_for() {
        let mut s = fake::app();
        pretend(&mut s, fake::sound_duplicates());
        let page = s.duplicates.as_mut().unwrap();
        let paths = |group: &Group| group.copies.iter().map(|copy| copy.path().to_string()).collect::<Vec<_>>();
        let first = paths(&page.groups.as_ref().unwrap()[0]);
        assert!(!page.picked.contains(&first[0]) && page.picked.contains(&first[1]));

        drop_gone(page, &HashSet::from([first[1].clone()]));
        assert!(page.groups.as_ref().unwrap()[0].best.is_some(), "the best one is still there");
        pretend(&mut s, fake::sound_duplicates());
        let page = s.duplicates.as_mut().unwrap();
        drop_gone(page, &HashSet::from([first[0].clone()]));
        let group = &page.groups.as_ref().unwrap()[0];
        assert_eq!((paths(group), group.best), (first[1..].to_vec(), None));
    }

    #[test]
    fn one_copy_plays_at_a_time_and_stops_with_the_page() {
        let mut s = fake::app();
        pretend(&mut s, fake::sound_duplicates());
        pretend_playing(&mut s);
        let playing = |s: &App| s.duplicates.as_ref().unwrap().listening.as_ref().map(|copy| copy.path().to_string());
        let paths: Vec<String> = s.duplicates.as_ref().unwrap().groups.as_ref().unwrap()[0]
            .copies
            .iter()
            .map(|copy| copy.path().to_string())
            .collect();
        assert_eq!(playing(&s).as_ref(), Some(&paths[0]));
        listen::toggle(&mut s, &paths[1]);
        assert_eq!(playing(&s).as_ref(), Some(&paths[1]));
        assert!(s.duplicates.as_ref().unwrap().listening.as_ref().unwrap().is_loading());
        listen::toggle(&mut s, &paths[1]);
        assert_eq!(playing(&s), None, "a second click while it loads takes it back");
        pretend_playing(&mut s);
        close(&mut s);
        assert!(s.duplicates.is_none());
    }
}

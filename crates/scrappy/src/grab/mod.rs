//! Grab: a page's link is scanned with a headless browser, to a depth of linked pages, or the extension hands the page
//! over. Everything it can download shows as the scan finds it, to pick from (ADR-0019, ADR-0029); "Download as found"
//! saves the kept types while it scans (ADR-0031).

mod view;

// ── Imports ───────────────────────────────
use iro_ui::rune::{TextEdit, Tx};
use scrappy_core::grab::{self, FindKind, GrabRequest, PageScan, Pick, ScanRequest};
use scrappy_core::jobs::{JobId, JobResult};

use crate::app::App;
use crate::parts::finds::List;
use crate::reports::{self, Heard};
use crate::{downloads, format};

pub use view::view;

// ── Constants ─────────────────────────────
/// How often a running scan's finds are read again, in seconds; its reports come every half second.
const READ_EVERY: f64 = 0.25;

// ── Types ─────────────────────────────────
/// The page that's shown.
struct Page {
    url: String,
    title: Option<String>,
    /// How many pages the scan looked at.
    pages: u32,
}

pub struct State {
    link: TextEdit,
    depth: u32,
    save: bool,
    keep: Vec<FindKind>,
    files: u32,
    /// Changed on the page; none for what Settings starts on.
    min_kb: Option<u32>,
    remove_duplicates: Option<bool>,
    page: Option<Page>,
    pub list: List,
    /// The pages so far: an answer to one before the last is dropped.
    round: u32,
    job: Option<JobId>,
    scanning: bool,
    heard: Heard,
    error: Option<String>,
    starting: bool,
}

impl Default for State {
    fn default() -> State {
        State {
            link: TextEdit::new(""),
            depth: 1,
            save: false,
            keep: vec![FindKind::Image],
            files: 200,
            min_kb: None,
            remove_duplicates: None,
            page: None,
            list: List::default(),
            round: 0,
            job: None,
            scanning: false,
            heard: Heard::default(),
            error: None,
            starting: false,
        }
    }
}

// ── Private helpers ───────────────────────
fn min_kb(s: &App) -> u32 {
    s.grab.min_kb.unwrap_or(s.settings.preferences.starts.grab.min_kb)
}

fn remove_duplicates(s: &App) -> bool {
    s.grab.remove_duplicates.unwrap_or(s.settings.preferences.starts.grab.remove_duplicates)
}

/// The link can be scanned as it's set up.
fn can_scan(s: &App) -> bool {
    !s.grab.scanning && !s.grab.link.text.trim().is_empty() && (!s.grab.save || !s.grab.keep.is_empty())
}

/// Shows what's found by now.
fn keep(s: &mut App, page: PageScan) {
    s.grab.list.set(page.finds, page.kept);
    s.grab.page = Some(Page { url: page.url, title: page.title, pages: page.pages });
}

/// Starts over on another page; an answer to the scan before is dropped.
fn renew(s: &mut App) {
    s.grab.round += 1;
    s.grab.list.clear();
    (s.grab.page, s.grab.error, s.grab.job, s.grab.scanning) = (None, None, None, false);
}

fn scan(s: &mut App) {
    if !can_scan(s) {
        return;
    }
    let request = ScanRequest {
        url: s.grab.link.text.trim().into(),
        depth: s.grab.depth,
        save: s.grab.save,
        kinds: s.grab.keep.clone(),
        min_kb: min_kb(s),
        files: s.grab.files,
        remove_duplicates: remove_duplicates(s),
    };
    renew(s);
    s.grab.scanning = true;
    s.grab.page = Some(Page { url: request.url.clone(), title: None, pages: 0 });
    let round = s.grab.round;
    s.backend.run(
        move |services| {
            let root = services.settings.get().library_root;
            services.scans.start(&services.jobs, &services.downloads, root, request)
        },
        move |s, started, tx| match started {
            // Another page took its place meanwhile.
            Ok(id) if s.grab.round != round => reports::stop(s, id),
            Ok(id) => {
                s.grab.job = Some(id);
                reports::when_done(s, id, tx, move |s, result, _| finish(s, round, id, result.clone()));
            }
            Err(why) if s.grab.round == round => {
                (s.grab.scanning, s.grab.page, s.grab.error) = (false, None, Some(why));
            }
            Err(_) => {}
        },
    );
}

/// The scan ended: a stopped one keeps what it found.
fn finish(s: &mut App, round: u32, id: JobId, result: JobResult) {
    s.backend.run(
        move |services| services.scans.page(id),
        move |s, page, _| {
            if s.grab.round != round {
                return;
            }
            s.grab.scanning = false;
            if let Some(page) = page {
                keep(s, page);
            }
            if let JobResult::Failed { message } = result {
                s.grab.error = Some(message);
            }
        },
    );
}

/// Downloads what's picked.
fn start(s: &mut App) {
    let Some(page) = s.grab.page.as_ref().filter(|_| !s.grab.starting) else { return };
    let pick = |find: &grab::Find| Pick { url: find.url.clone(), kind: find.kind, name: find.name.clone() };
    let request = GrabRequest {
        page_url: page.url.clone(),
        title: page.title.clone(),
        finds: s.grab.list.chosen().map(pick).collect(),
        remove_duplicates: remove_duplicates(s),
    };
    if request.finds.is_empty() {
        return;
    }
    (s.grab.starting, s.grab.error) = (true, None);
    let round = s.grab.round;
    s.backend.ask(
        |services| async move { grab::save(&services.downloads, &services.jobs, services.library()?, request).await },
        move |s, started, _| {
            s.grab.starting = false;
            downloads::changed(s);
            match started {
                Ok(picks) if s.grab.round == round => s.grab.list.started(picks),
                Ok(_) => {}
                Err(why) => s.grab.error = Some(why),
            }
        },
    );
}

// ── Public API ────────────────────────────
/// A scan runs.
pub fn busy(s: &App) -> bool {
    s.grab.scanning
}

/// Shows a page the extension handed over, in place of the one there.
pub fn show(s: &mut App, page: PageScan) {
    // A scan that saves as it finds goes on: it's in the Downloads list, and its files are wanted.
    if let Some(id) = s.grab.job.filter(|_| s.grab.scanning && !s.grab.save) {
        reports::stop(s, id);
    }
    renew(s);
    s.grab.link = TextEdit::new(page.url.as_str());
    keep(s, page);
}

pub fn poll(s: &mut App, now: f64, tx: &mut Tx) {
    s.grab.list.set_least(min_kb(s));
    let Some(id) = s.grab.job.filter(|_| s.grab.scanning) else { return };
    if !s.grab.heard.due(&s.reports, id, READ_EVERY, now, tx) {
        return;
    }
    let round = s.grab.round;
    s.backend.run(
        move |services| services.scans.page(id),
        move |s, page, tx| match page {
            Some(page) if s.grab.round == round && s.grab.scanning => keep(s, page),
            _ => tx.live_only(),
        },
    );
}

/// A made-up page, for scenes and tests.
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut App, page: PageScan, scanning: bool) {
    show(s, page);
    (s.grab.scanning, s.grab.save) = (scanning, scanning);
    s.grab.list.set_least(min_kb(s));
}

/// `https://www.example.com/a` → `www.example.com`.
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

/// What the scan came to, in a line.
fn facts(s: &App, page: &Page) -> String {
    let (found, small) = s.grab.list.found();
    let saved = s.grab.list.saved();
    format::facts([
        s.grab.scanning.then(|| "Scanning".into()),
        (page.pages > 1).then(|| format::count(page.pages.into(), "page", false)),
        Some(format!("{} found", format::number(found as u64))),
        (saved > 0).then(|| format!("{} saved", format::number(saved as u64))),
        (small > 0).then(|| format!("{} under {} KB", format::number(small as u64), min_kb(s))),
        page.title.is_some().then(|| host(&page.url).into()),
    ])
}

#[cfg(test)]
mod tests;

//! Scrape: saves a whole site to read offline, or one page with everything it needs (ADR-0008). A mirror's images and
//! videos are listed as it crawls, to pick the ones to save into it (ADR-0033).

mod view;

// ── Imports ───────────────────────────────

use iro_ui::rune::{TextEdit, Tx};
use scrappy_core::crawl::{self, CrawlMode, CrawlRequest, CrawlStarted, MediaRequest};
use scrappy_core::jobs::{JobProgress, JobResult};

use crate::app::{App, View};
use crate::parts::finds::List;
use crate::wake::Wake;
use crate::{downloads, format, reports};

pub use view::view;

// ── Constants ─────────────────────────────
/// How often a mirror's media are read again while something works on it, in seconds.
const READ_EVERY: f64 = 1.0;

// ── Types ─────────────────────────────────
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Done,
    Stopped,
}

/// A crawl, running until it has its end.
struct Crawl {
    mode: CrawlMode,
    started: CrawlStarted,
    /// Its last report.
    progress: Option<JobProgress>,
    end: Option<End>,
}

pub struct State {
    link: TextEdit,
    mode: CrawlMode,
    /// Changed on the page; none for what Settings starts on.
    depth: Option<u32>,
    pages: Option<u32>,
    delay_ms: Option<u32>,
    max_video_mb: Option<u32>,
    starting: bool,
    crawl: Option<Crawl>,
    error: Option<String>,
    pub list: List,
    /// A save works on the mirror.
    busy: bool,
    /// The media changed since they were read.
    stale: bool,
    reading: bool,
    read_at: f64,
    saving: bool,
}

impl Default for State {
    fn default() -> State {
        State {
            link: TextEdit::new(""),
            mode: CrawlMode::Mirror,
            depth: None,
            pages: None,
            delay_ms: None,
            max_video_mb: None,
            starting: false,
            crawl: None,
            error: None,
            list: List::default(),
            busy: false,
            stale: false,
            reading: false,
            read_at: 0.0,
            saving: false,
        }
    }
}

/// The limits as they're set.
struct Limits {
    depth: u32,
    pages: u32,
    delay_ms: u32,
    max_video_mb: u32,
}

// ── Private helpers ───────────────────────
impl State {
    /// A crawl runs, or is about to.
    fn running(&self) -> bool {
        self.starting || self.crawl.as_ref().is_some_and(|crawl| crawl.end.is_none())
    }

    /// The site whose mirror's media show.
    fn mirror(&self) -> Option<&str> {
        self.crawl.as_ref().filter(|crawl| crawl.mode == CrawlMode::Mirror).map(|crawl| crawl.started.site.as_str())
    }

    fn can_start(&self) -> bool {
        !self.running() && !self.link.text.trim().is_empty()
    }
}

fn limits(s: &App) -> Limits {
    let starts = &s.settings.preferences.starts.scrape;
    Limits {
        depth: s.scrape.depth.unwrap_or(starts.depth),
        pages: s.scrape.pages.unwrap_or(starts.pages),
        delay_ms: s.scrape.delay_ms.unwrap_or(starts.delay_ms),
        max_video_mb: s.scrape.max_video_mb.unwrap_or(starts.max_video_mb),
    }
}

fn start(s: &mut App) {
    if !s.scrape.can_start() {
        return;
    }
    let Limits { depth, pages, delay_ms, .. } = limits(s);
    let mode = s.scrape.mode;
    let request = CrawlRequest { url: s.scrape.link.text.trim().into(), mode, depth, pages, delay_ms };
    (s.scrape.starting, s.scrape.crawl, s.scrape.error) = (true, None, None);
    (s.scrape.busy, s.scrape.stale) = (false, true);
    s.scrape.list.clear();
    s.backend.run(
        |services| crawl::crawl(&services.downloads, &services.jobs, &services.mirrors, services.library()?, request),
        move |s, started, tx| {
            s.scrape.starting = false;
            match started {
                Ok(started) => {
                    let id = started.id;
                    s.scrape.crawl = Some(Crawl { mode, started, progress: None, end: None });
                    reports::when_done(s, id, tx, |s, result, _| finish(s, result));
                }
                Err(why) => s.scrape.error = Some(why),
            }
        },
    );
}

fn finish(s: &mut App, result: &JobResult) {
    s.scrape.stale = true;
    if let JobResult::Failed { message } = result {
        (s.scrape.crawl, s.scrape.error) = (None, Some(message.clone()));
    } else if let Some(crawl) = &mut s.scrape.crawl {
        crawl.end = Some(if matches!(result, JobResult::Done) { End::Done } else { End::Stopped });
    }
}

fn stop(s: &mut App) {
    if let Some(id) = s.scrape.crawl.as_ref().filter(|crawl| crawl.end.is_none()).map(|crawl| crawl.started.id) {
        reports::stop(s, id);
    }
}

/// Saves the picked media into the mirror.
fn save(s: &mut App) {
    let Some(site) = s.scrape.mirror().map(str::to_string).filter(|_| !s.scrape.saving) else { return };
    let urls: Vec<String> = s.scrape.list.chosen().map(|find| find.url.clone()).collect();
    if urls.is_empty() {
        return;
    }
    let request = MediaRequest { site, urls, max_video_mb: limits(s).max_video_mb };
    s.scrape.saving = true;
    s.backend.run(
        |services| {
            crawl::save_media(&services.mirrors, &services.downloads, &services.jobs, services.library()?, request)
        },
        |s, started, tx| {
            s.scrape.saving = false;
            downloads::changed(s);
            match started {
                Ok(_) => {
                    s.scrape.list.unpick();
                    (s.scrape.busy, s.scrape.stale) = (true, true);
                }
                Err(why) => s.fail("Couldn't save the picks", why, tx),
            }
        },
    );
}

/// Where the crawl is, in a line.
fn facts(crawl: &Crawl) -> String {
    let state = match crawl.end {
        Some(End::Done) => "Done",
        Some(End::Stopped) => "Stopped",
        None if crawl.mode == CrawlMode::Page => "Saving",
        None => "Mirroring",
    };
    if crawl.mode == CrawlMode::Page {
        return state.into();
    }
    let Some(progress) = &crawl.progress else {
        return format::facts([Some(state.into()), crawl.end.is_none().then(|| "starting".into())]);
    };
    let pages = progress.message.clone().unwrap_or("0 pages".into());
    format::facts([Some(state.into()), Some(pages), Some(format::count(progress.done, "file", false))])
}

// ── Public API ────────────────────────────
/// A crawl runs.
pub fn busy(s: &App) -> bool {
    s.scrape.running()
}

pub fn poll(s: &mut App, now: f64, tx: &mut Tx) {
    if let Some(crawl) = s.scrape.crawl.as_mut().filter(|crawl| crawl.end.is_none())
        && let Some(report) = s.reports.of(crawl.started.id)
        && crawl.progress.as_ref() != Some(report)
    {
        crawl.progress = Some(report.clone());
    }
    let Some(site) = s.scrape.mirror().map(str::to_string) else { return };
    let working = s.scrape.running() || s.scrape.busy || s.scrape.stale;
    if s.view != View::Scrape || s.scrape.reading || !working {
        return;
    }
    let left = s.scrape.read_at + READ_EVERY - now;
    if left > 0.0 {
        return Wake::Scrape.after(tx, left);
    }
    (s.scrape.reading, s.scrape.stale) = (true, false);
    let asked = site.clone();
    s.backend.run(
        move |services| services.mirrors.media(&services.library()?, &asked),
        move |s, media, tx| {
            (s.scrape.reading, s.scrape.read_at) = (false, tx.clock());
            // A crawl that just started may not have its mirror yet: the next read finds it.
            if let Ok(media) = media
                && s.scrape.mirror() == Some(site.as_str())
            {
                s.scrape.busy = media.busy;
                s.scrape.list.set(media.finds, media.kept);
            }
        },
    );
}

/// A made-up mirror, for scenes and tests.
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut App, page: scrappy_core::grab::PageScan, done: bool) {
    s.scrape.link = TextEdit::new("https://example.com");
    let progress = JobProgress {
        id: 90,
        phase: scrappy_core::jobs::JobPhase::Items,
        done: 418,
        total: None,
        speed: None,
        eta: None,
        message: Some("37 of 100 pages".into()),
    };
    let started = CrawlStarted {
        id: 90,
        site: "example.com".into(),
        folder: "Sites/example.com".into(),
        open: Some("Sites/example.com/index.html".into()),
    };
    let end = done.then_some(End::Done);
    s.scrape.crawl = Some(Crawl { mode: CrawlMode::Mirror, started, progress: Some(progress), end });
    s.scrape.list.set(page.finds, page.kept);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn a_crawl_that_failed_can_start_again() {
        let mut s = fake::app();
        pretend(&mut s, fake::page(8), false);
        assert!(s.scrape.running() && !s.scrape.can_start());
        assert_eq!(facts(s.scrape.crawl.as_ref().unwrap()), "Mirroring · 37 of 100 pages · 418 files");
        finish(&mut s, &JobResult::Failed { message: "No answer".into() });
        assert!(s.scrape.can_start());
        assert_eq!(s.scrape.error.as_deref(), Some("No answer"));
    }
}

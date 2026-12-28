//! Hunt: images on a topic from across the web: from image search engines and from the sites of a pack, within limits per
//! source, with the duplicates removed at the end. The packs are edited in a dialog (`packs.rs`, ADR-0028); how each
//! source of the hunt is going shows under the form (`progress.rs`, ADR-0024).

mod packs;
mod progress;
mod view;

// ── Imports ───────────────────────────────
use iro_ui::icons;
use iro_ui::rune::{Icon, TextEdit, Tx};
use scrappy_core::hunt::{self, HuntRequest, HuntStatus, ImageEngine, ImageKind, Pack, Packs};
use scrappy_core::jobs::{JobId, JobProgress, JobResult};

use crate::app::App;
use crate::reports::{self, Heard};

pub use view::view;

// ── Constants ─────────────────────────────
/// How often the hunt's status is read while its job reports, in seconds.
const READ_EVERY: f64 = 0.25;
/// Every engine, in the order they're listed.
pub const ENGINES: [(ImageEngine, &str); 3] = [
    (ImageEngine::DuckDuckGo, "DuckDuckGo Images"),
    (ImageEngine::Bing, "Bing Images"),
    (ImageEngine::Yandex, "Yandex Images"),
];
/// The kinds of image a site's pages give, each with what it is.
const KINDS: [(ImageKind, &str, &Icon, &str); 6] = [
    (ImageKind::Img, "Images", &icons::IMAGE, "Pictures shown in the page's content."),
    (
        ImageKind::Responsive,
        "High-res",
        &icons::ZOOM_IN,
        "The larger and lazy-loaded versions a page has of its pictures. The largest is kept.",
    ),
    (ImageKind::Linked, "Full-size", &icons::LINK, "Links around pictures that open the full-size file."),
    (ImageKind::Background, "Backgrounds", &icons::LAYERS, "Pictures set as a background in the content."),
    (ImageKind::Preview, "Previews", &icons::SHARE, "The picture a page shows when it's shared (og:image)."),
    (
        ImageKind::Inline,
        "Inline",
        &icons::CODE,
        "Pictures written into the page itself: SVG drawings and data: images. Mostly icons and logos.",
    ),
];
/// The pack picked at first, and the heading of the user's own packs that name none.
const GENERAL: &str = "general";
const YOUR_PACKS: &str = "Your packs";

// ── Types ─────────────────────────────────
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Running,
    Done,
    Stopped,
    Failed,
}

/// A hunt, the last one that started.
struct Hunt {
    id: JobId,
    folder: String,
    stage: Stage,
    status: HuntStatus,
    /// Its last report.
    progress: Option<JobProgress>,
}

pub struct State {
    topic: TextEdit,
    packs: Option<Packs>,
    pack: String,
    /// Whether the pack's search of any site is on.
    web: bool,
    /// The pack's sites picked; none for those it has switched on.
    sites: Option<Vec<String>>,
    sources_open: bool,
    kinds: Vec<ImageKind>,
    remove_duplicates: bool,
    /// Changed on the page; none for what Settings starts on.
    engines: Option<Vec<ImageEngine>>,
    pages: Option<u32>,
    per_source: Option<u32>,
    min_kb: Option<u32>,
    starting: bool,
    hunt: Option<Hunt>,
    heard: Heard,
    error: Option<String>,
    editor: Option<packs::State>,
}

impl Default for State {
    fn default() -> State {
        use ImageKind::{Background, Img, Linked, Preview, Responsive};
        State {
            topic: TextEdit::new(""),
            packs: None,
            pack: GENERAL.into(),
            web: true,
            sites: None,
            sources_open: false,
            kinds: vec![Img, Responsive, Linked, Background, Preview],
            remove_duplicates: true,
            engines: None,
            pages: None,
            per_source: None,
            min_kb: None,
            starting: false,
            hunt: None,
            heard: Heard::default(),
            error: None,
            editor: None,
        }
    }
}

/// The hunt as it's set up.
struct Setup<'a> {
    pack: &'a Pack,
    engines: &'a [ImageEngine],
    /// The pack's sites picked.
    sites: Vec<&'a str>,
    /// Any site is searched too.
    web: bool,
    pages: u32,
    per_source: u32,
    min_kb: u32,
}

// ── Private helpers ───────────────────────
impl Setup<'_> {
    /// How many sources its pages come from; the engines give whole images.
    fn page_sources(&self) -> usize {
        self.sites.len() + usize::from(self.web)
    }

    fn sources(&self) -> usize {
        self.engines.len() + self.page_sources()
    }

    /// The most it saves: each source stops at its limit.
    fn most(&self) -> u64 {
        self.sources() as u64 * u64::from(self.per_source)
    }
}

/// The packs the list shows: hidden ones are left out.
fn shown_packs(s: &App) -> impl Iterator<Item = &Pack> {
    let packs = s.hunt.packs.as_ref().map_or(&[][..], |packs| &packs.packs);
    packs.iter().filter(|pack| !s.settings.hidden_packs.contains(&pack.id))
}

/// What's set up; `None` until the packs are read.
fn setup(s: &App) -> Option<Setup<'_>> {
    // A picked pack that's hidden gives way to the first shown one.
    let pack = shown_packs(s).find(|pack| pack.id == s.hunt.pack).or_else(|| shown_packs(s).next())?;
    let starts = &s.settings.preferences.starts.hunt;
    let on = |site: &&str| match &s.hunt.sites {
        Some(sites) => sites.iter().any(|one| one == site),
        None => !pack.off.iter().any(|one| one == site),
    };
    Some(Setup {
        pack,
        engines: s.hunt.engines.as_ref().unwrap_or(&starts.engines),
        sites: pack.sites.iter().map(String::as_str).filter(on).collect(),
        web: s.hunt.web && pack.web,
        pages: s.hunt.pages.unwrap_or(starts.pages),
        per_source: s.hunt.per_source.unwrap_or(starts.per_source),
        min_kb: s.hunt.min_kb.unwrap_or(starts.min_kb),
    })
}

/// A hunt runs, or is about to.
pub fn running(s: &App) -> bool {
    s.hunt.starting || s.hunt.hunt.as_ref().is_some_and(|hunt| hunt.stage == Stage::Running)
}

/// Only sites need a kind of image picked.
fn can_start(s: &App) -> bool {
    let ready = |setup: Setup| setup.sources() > 0 && (setup.page_sources() == 0 || !s.hunt.kinds.is_empty());
    !running(s) && !s.hunt.topic.text.trim().is_empty() && setup(s).is_some_and(ready)
}

fn start(s: &mut App) {
    let Some(setup) = setup(s).filter(|_| can_start(s)) else { return };
    let request = HuntRequest {
        query: s.hunt.topic.text.trim().into(),
        pack: setup.pack.id.clone(),
        web: setup.web,
        sites: setup.sites.iter().map(|site| (*site).to_string()).collect(),
        engines: setup.engines.to_vec(),
        kinds: s.hunt.kinds.clone(),
        pages: setup.pages,
        per_source: setup.per_source,
        min_kb: setup.min_kb,
        remove_duplicates: s.hunt.remove_duplicates,
    };
    (s.hunt.starting, s.hunt.hunt, s.hunt.error) = (true, None, None);
    s.backend.run(
        |services| {
            let folder = hunt::packs_folder(&services.folders.config)?;
            let root = services.library()?;
            hunt::hunt(&services.downloads, &services.jobs, &services.hunts, root, Some(&folder), request)
        },
        |s, started, tx| {
            s.hunt.starting = false;
            match started {
                Ok(started) => {
                    let id = started.id;
                    let status = HuntStatus { sources: Vec::new(), removing: false, removed: None };
                    s.hunt.hunt =
                        Some(Hunt { id, folder: started.folder, stage: Stage::Running, status, progress: None });
                    // The sources, all waiting, before the first report.
                    read(s, id);
                    reports::when_done(s, id, tx, move |s, result, _| finish(s, id, result.clone()));
                }
                Err(why) => s.hunt.error = Some(why),
            }
        },
    );
}

fn read(s: &App, id: JobId) {
    s.backend.run(
        move |services| services.hunts.status(id),
        move |s, status, _| {
            if let (Some(hunt), Some(status)) = (s.hunt.hunt.as_mut().filter(|hunt| hunt.id == id), status) {
                hunt.status = status;
            }
        },
    );
}

/// The hunt ended: its sources are read once more, so each one's last state shows.
fn finish(s: &mut App, id: JobId, result: JobResult) {
    read(s, id);
    let Some(hunt) = s.hunt.hunt.as_mut().filter(|hunt| hunt.id == id) else { return };
    hunt.stage = match result {
        JobResult::Failed { message } => {
            s.hunt.error = Some(message);
            Stage::Failed
        }
        JobResult::Done => Stage::Done,
        JobResult::Cancelled => Stage::Stopped,
    };
}

/// Picks another pack, with its own sites switched on.
fn choose(s: &mut App, pack: &str) {
    s.hunt.pack = pack.into();
    (s.hunt.sites, s.hunt.web) = (None, true);
}

// ── Public API ────────────────────────────
/// The page opens: the packs are read again, as they're files the user may have changed.
pub fn opened(s: &App) {
    s.backend.run(
        |services| hunt::packs(hunt::packs_folder(&services.folders.config).ok().as_deref()),
        |s, packs, _| s.hunt.packs = Some(packs),
    );
}

pub fn poll(s: &mut App, now: f64, tx: &mut Tx) {
    let Some(hunt) = s.hunt.hunt.as_mut().filter(|hunt| hunt.stage == Stage::Running) else { return };
    let id = hunt.id;
    if let Some(report) = s.reports.of(id)
        && hunt.progress.as_ref() != Some(report)
    {
        hunt.progress = Some(report.clone());
    }
    if s.hunt.heard.due(&s.reports, id, READ_EVERY, now, tx) {
        read(s, id);
    }
}

/// Made-up packs and a hunt, for scenes and tests.
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut App, packs: Packs, status: Option<HuntStatus>, done: bool) {
    s.hunt.packs = Some(packs);
    s.hunt.topic = TextEdit::new("lighthouses");
    s.hunt.hunt = status.map(|status| Hunt {
        id: 91,
        folder: "Hunts/lighthouses".into(),
        stage: if done { Stage::Done } else { Stage::Running },
        status,
        progress: Some(JobProgress {
            id: 91,
            phase: scrappy_core::jobs::JobPhase::Items,
            done: 96,
            total: Some(250),
            speed: None,
            eta: None,
            message: None,
        }),
    });
}

#[cfg(any(test, debug_assertions))]
pub fn pretend_open(s: &mut App) {
    s.hunt.sources_open = true;
}

#[cfg(any(test, debug_assertions))]
pub fn pretend_editor(s: &mut App) {
    packs::open(s);
}

#[cfg(test)]
mod tests;

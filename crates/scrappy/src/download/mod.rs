//! Download: paste a link, see what's there and download it. A link is checked by a job; what it has found so far shows
//! as it grows (ADR-0030), and stays until the next check. The page's own latest downloads are listed under it.

mod card;
mod filters;
mod lists;
mod picker;
mod video;
mod view;

// ── Imports ───────────────────────────────
use std::collections::HashSet;
use std::time::Duration;

use iro_ui::rune::{TextEdit, Tx};
use scrappy_core::jobs::{JobId, JobResult};
use scrappy_core::media::{self, DownloadRequest, ListEntry, PresetInfo, Probe};

use crate::app::App;
use crate::{downloads, reports};

pub use view::view;

// ── Constants ─────────────────────────────
/// How often a running check's list is read again, in seconds.
const READ_EVERY: f64 = 0.25;
/// The quality of a link that starts on its best, and every file of a list.
const BEST: &str = "best";
const ALL: &str = "all";

// ── Types ─────────────────────────────────
pub struct State {
    link: TextEdit,
    /// The link as it was checked: Enter downloads while the field still has it, and checks again once it changes.
    checked: String,
    /// The checks so far: an answer to one before the last is dropped.
    round: u32,
    /// The check's job, once it has one, and whether it still runs.
    job: Option<JobId>,
    running: bool,
    /// How much the check had listed when it was read last, and when that was.
    listed: u64,
    read_at: f64,
    error: Option<String>,
    probe: Option<Probe>,
    pub presets: Vec<PresetInfo>,
    /// The preset picked, by id; none for the one Settings starts on.
    preset: Option<String>,
    /// The height picked, or `BEST`; none for what Settings starts on.
    quality: Option<String>,
    /// `ALL`, or how many of each list.
    amount: String,
    /// A channel's lists turned off, by link; ones that show up while listing start on.
    lists_off: HashSet<String>,
    /// The videos left out, by link.
    skip: HashSet<String>,
    /// What a single video will weigh, once it's known, and what it was asked for.
    size: Option<u64>,
    sized: Option<(String, String, Option<u32>)>,
    starting: bool,
    picker: Option<picker::State>,
}

/// One of the lists a link has.
struct List<'a> {
    url: &'a str,
    title: &'a str,
    count: u32,
    /// There may be more than `count`.
    more: bool,
    entries: &'a [ListEntry],
}

impl Default for State {
    fn default() -> State {
        State {
            link: TextEdit::new(""),
            checked: String::new(),
            round: 0,
            job: None,
            running: false,
            listed: 0,
            read_at: 0.0,
            error: None,
            probe: None,
            presets: media::presets(),
            preset: None,
            quality: None,
            amount: ALL.into(),
            lists_off: HashSet::new(),
            skip: HashSet::new(),
            size: None,
            sized: None,
            starting: false,
            picker: None,
        }
    }
}

// ── Private helpers ───────────────────────
impl State {
    fn typed(&self) -> String {
        self.link.text.trim().to_string()
    }

    /// Still listing what the link has, with some of it here already.
    fn listing(&self) -> bool {
        self.running && self.probe.is_some()
    }

    /// The lists to show: a channel's sections, or a playlist as one list; none for anything else.
    fn lists(&self) -> Vec<List<'_>> {
        let Some(probe) = &self.probe else { return Vec::new() };
        let mut lists: Vec<List> = Vec::from_iter(probe.sections.iter().map(|section| List {
            url: &section.url,
            title: &section.title,
            count: section.count,
            more: section.more,
            entries: &section.entries,
        }));
        if lists.is_empty()
            && !probe.files
            && let Some(count) = probe.count
        {
            lists.push(List { url: &probe.url, title: "Videos", count, more: probe.more, entries: &probe.entries });
        }
        // While listing, one with no count of its own is counted as far as it's listed: more may come.
        let listing = self.listing();
        for list in &mut lists {
            list.more |= listing && list.entries.len() >= list.count as usize;
        }
        lists
    }

    /// Whether its lists can be turned off one by one.
    fn has_sections(&self) -> bool {
        self.probe.as_ref().is_some_and(|probe| !probe.sections.is_empty())
    }

    /// The lists that will be downloaded.
    fn picked(&self) -> Vec<List<'_>> {
        let mut lists = self.lists();
        if self.has_sections() {
            lists.retain(|list| !self.lists_off.contains(list.url));
        }
        lists
    }

    fn skipped(&self, list: &List) -> u32 {
        list.entries.iter().filter(|entry| self.skip.contains(&entry.url)).count() as u32
    }

    /// How many files there are to download, and whether there may be more; `None` for a single video.
    fn count(&self) -> Option<(u32, bool)> {
        let probe = self.probe.as_ref()?;
        if self.lists().is_empty() {
            return probe.count.map(|count| (count, probe.more));
        }
        let picked = self.picked();
        let count = picked.iter().map(|list| list.count - self.skipped(list).min(list.count)).sum();
        Some((count, picked.iter().any(|list| list.more)))
    }
}

fn preset(s: &App) -> Option<&PresetInfo> {
    let wanted = s.download.preset.as_ref().or(s.settings.preferences.media.preset.as_ref());
    let found = wanted.and_then(|id| s.download.presets.iter().find(|preset| preset.id == *id));
    found.or(s.download.presets.first())
}

/// The quality it's on: the one picked, else the highest the link has up to what Settings says, else the best.
fn quality(s: &App) -> String {
    let start = || {
        let most = s.settings.preferences.media.max_height?;
        let heights = &s.download.probe.as_ref()?.heights;
        heights.iter().filter(|height| **height <= most).max().map(u32::to_string)
    };
    s.download.quality.clone().or_else(start).unwrap_or(BEST.into())
}

/// The highest height to download; `None` for the best, and for sound.
fn max_height(s: &App) -> Option<u32> {
    if preset(s).is_none_or(|preset| preset.audio) { None } else { quality(s).parse().ok() }
}

/// Forgets what the last check found and stops it.
fn clear(s: &mut App) {
    if let Some(id) = s.download.job.take().filter(|_| s.download.running) {
        reports::stop(s, id);
    }
    let d = &mut s.download;
    d.round += 1;
    (d.probe, d.running, d.error, d.listed) = (None, false, None, 0);
    (d.size, d.sized, d.picker) = (None, None, None);
}

/// Checks `url`, in place of the check before.
fn check(s: &mut App, url: String) {
    if url.is_empty() {
        return;
    }
    clear(s);
    let d = &mut s.download;
    (d.checked, d.running, d.amount, d.quality) = (url.clone(), true, ALL.into(), None);
    d.lists_off.clear();
    d.skip.clear();
    let round = d.round;
    s.backend.run(
        move |services| services.downloads.probes().list_link(&services.jobs, &url),
        move |s, started, tx| match started {
            Ok(id) if s.download.round != round => reports::stop(s, id),
            Ok(id) => {
                s.download.job = Some(id);
                reports::when_done(s, id, tx, move |s, result, _| finish(s, round, id, result.clone()));
            }
            Err(why) if s.download.round == round => (s.download.running, s.download.error) = (false, Some(why)),
            Err(_) => {}
        },
    );
}

/// The check ended: a stopped one keeps what it listed.
fn finish(s: &mut App, round: u32, id: JobId, result: JobResult) {
    s.backend.run(
        move |services| services.downloads.probes().listed_link(id),
        move |s, probe, _| {
            if s.download.round != round {
                return;
            }
            let d = &mut s.download;
            d.running = false;
            d.probe = probe.or(d.probe.take());
            if let JobResult::Failed { message } = result {
                d.error = Some(message);
            }
        },
    );
}

/// Reads what a running check has listed since.
fn read(s: &mut App, now: f64, tx: &mut Tx) {
    let Some((id, listed)) = s.download.job.and_then(|id| Some((id, s.reports.of(id)?.done))) else { return };
    if !s.download.running || s.download.probe.is_some() && listed == s.download.listed {
        return;
    }
    let left = s.download.read_at + READ_EVERY - now;
    if left > 0.0 {
        return tx.wake_after(Duration::from_secs_f64(left));
    }
    (s.download.read_at, s.download.listed) = (now, listed);
    let round = s.download.round;
    s.backend.run(
        move |services| services.downloads.probes().listed_link(id),
        move |s, probe, tx| match probe {
            Some(probe) if s.download.round == round && s.download.running => s.download.probe = Some(probe),
            _ => tx.live_only(),
        },
    );
}

/// Asks what a single video weighs with what's picked; a list doesn't say.
fn weigh(s: &mut App) {
    let single = s.download.probe.as_ref().filter(|probe| probe.count.is_none() && !probe.files && !s.download.running);
    let wanted = single.and_then(|probe| Some((probe.url.clone(), preset(s)?.id.clone(), max_height(s))));
    if s.download.sized == wanted {
        return;
    }
    (s.download.size, s.download.sized) = (None, wanted.clone());
    let Some((url, preset, height)) = wanted.clone() else { return };
    s.backend.ask(
        move |services| async move { services.downloads.probes().size(&url, &preset, height).await },
        move |s, size, _| {
            if s.download.sized == wanted {
                s.download.size = size.ok().flatten();
            }
        },
    );
}

/// Downloads what's picked.
fn start(s: &mut App) {
    let (Some(probe), Some(preset)) = (&s.download.probe, preset(s)) else { return };
    if s.download.starting || s.download.count().is_some_and(|(count, _)| count == 0) {
        return;
    }
    let sections = if s.download.has_sections() { s.download.picked() } else { Vec::new() };
    let request = DownloadRequest {
        url: probe.url.clone(),
        preset: preset.id.clone(),
        max_height: max_height(s),
        limit: s.download.amount.parse().ok(),
        sections: sections.iter().map(|list| list.url.to_string()).collect(),
        skip: s.download.skip.iter().cloned().collect(),
    };
    (s.download.starting, s.download.error) = (true, None);
    s.backend.ask(
        |services| async move {
            services.downloads.start(&services.jobs, services.settings.get().library_root, request).await
        },
        |s, started, _| {
            s.download.starting = false;
            match started {
                Ok(_) => {
                    s.download.link = TextEdit::new("");
                    // One started while listing doesn't need the rest of the list (ADR-0030).
                    clear(s);
                    downloads::changed(s);
                }
                Err(why) => s.download.error = Some(why),
            }
        },
    );
}

/// Enter in the link's field.
fn enter(s: &mut App) {
    let typed = s.download.typed();
    if s.download.probe.is_some() && typed == s.download.checked { start(s) } else { check(s, typed) }
}

// ── Public API ────────────────────────────
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) {
    read(s, now, tx);
    weigh(s);
}

/// Made-up results of a check, for scenes and tests.
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut App, probe: Probe, listing: bool) {
    s.download.link = TextEdit::new(probe.url.as_str());
    s.download.checked = probe.url.clone();
    s.download.running = listing;
    s.download.probe = Some(probe);
    weigh(s);
    s.download.size = s.download.sized.is_some().then_some(48_300_000);
}

#[cfg(any(test, debug_assertions))]
pub fn pretend_picker(s: &mut App) {
    let first = s.download.lists()[0].url.to_string();
    s.download.picker = Some(picker::State::new(first));
}

#[cfg(test)]
mod tests;

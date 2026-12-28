//! Tools: yt-dlp, Deno, gallery-dl and FFmpeg as they are on this PC, and downloading the ones that are missing or old.
//! The first-run screen and Settings show the same list.

// ── Imports ───────────────────────────────
use std::collections::HashMap;

use iro_ui::rune::{El, Icon, Tx, col, icon, row};
use iro_ui::style::Look;
use iro_ui::{Badge, ProgressBar, icons, tooltip};
use scrappy_core::jobs::{JobId, JobPhase, JobProgress, JobResult};
use scrappy_core::tools::{Tool, ToolSource, ToolStatus};

use crate::app::App;
use crate::parts::{note, nsfw};
use crate::theme::{color, px, words};
use crate::{format, reports};

// ── Types ─────────────────────────────────
#[derive(Default)]
pub struct State {
    /// `None` until they're read.
    pub rows: Option<Vec<ToolStatus>>,
    /// Why each one's last download failed.
    errors: HashMap<Tool, String>,
    /// The downloads whose end is waited for.
    followed: Vec<JobId>,
    /// Asked to download; the jobs are on their way.
    starting: bool,
}

// ── Private helpers ───────────────────────
fn name(tool: Tool) -> &'static str {
    match tool {
        Tool::YtDlp => "yt-dlp",
        Tool::Deno => "Deno",
        Tool::GalleryDl => "gallery-dl",
        Tool::Ffmpeg => "FFmpeg",
    }
}

/// What it's for, so people know what they're downloading.
fn about(tool: Tool) -> &'static str {
    match tool {
        Tool::YtDlp => "Downloads video and audio from YouTube and other sites",
        Tool::Deno => "Lets yt-dlp read YouTube's player code",
        Tool::GalleryDl => "Downloads images and posts from X, Instagram and more",
        Tool::Ffmpeg => "Converts and checks video and audio files",
    }
}

/// A row's words, and its icon with the token of its color.
fn detail(
    status: &ToolStatus,
    progress: Option<&JobProgress>,
    error: Option<&String>,
) -> (String, Option<(&'static Icon, &'static str)>) {
    let version = status.version.as_deref().map(format::short_version);
    if status.job.is_some() {
        let said = match progress {
            Some(JobProgress { phase: JobPhase::Unpack, .. }) => "Unpacking".into(),
            Some(JobProgress { done, total: Some(total), .. }) => {
                format!("{} of {}", format::bytes(*done), format::bytes(*total))
            }
            _ => "Downloading".into(),
        };
        return (said, None);
    }
    if let Some(error) = error {
        return (error.clone(), Some((&icons::ALERT_CIRCLE, "--iro-danger")));
    }
    if status.outdated {
        let found = version.unwrap_or_else(|| "Doesn't run".into());
        let pinned = &status.pinned_version;
        let than = if status.downloadable { "update to" } else { "older than" };
        return (format!("{found}, {than} {pinned}"), Some((&icons::ALERT_TRIANGLE, "--iro-warning")));
    }
    match status.source {
        ToolSource::Missing if status.downloadable => ("Not installed".into(), None),
        ToolSource::Missing => ("Not found. Install it and add it to PATH.".into(), None),
        _ => (version.unwrap_or_else(|| "Installed".into()), Some((&icons::CHECK_CIRCLE, "--iro-success"))),
    }
}

fn line(s: &App, look: &Look, status: &ToolStatus) -> El {
    let gap = px(look, "--iro-space-2");
    let progress = status.job.and_then(|id| s.reports.of(id));
    let (said, mark) = detail(status, progress, s.tools.errors.get(&status.tool));
    let system = (status.source == ToolSource::System).then(|| Badge::new("System").build(look));
    let title = row().gap(gap).items_center().child(words(look, name(status.tool), "--iro-text-sm", "--iro-fg"));
    let mark = mark.map(|(glyph, tone)| icon(glyph, 15.0).color(color(look, tone)));
    let said = row().min_w(0.0).gap(gap * 0.75).items_center().children(mark).child(note(look, said).wrap());
    let said = match &status.version {
        Some(version) => tooltip(said, version.as_str()),
        None => said,
    };
    let top = row().w_full().gap(gap * 2.0).items_center().justify_between();
    let top = top.child(title.children(system)).child(said);
    let bar = status.job.map(|_| {
        let share = progress.and_then(|at| Some((at.done as f64 / at.total.filter(|total| *total > 0)? as f64) as f32));
        ProgressBar::new(share).small(true).label(format!("{} download", name(status.tool))).build(look).w_full()
    });
    let about = words(look, about(status.tool), "--iro-text-sm", "--iro-fg-3").wrap();
    col().w_full().gap(gap / 2.0).role("listitem").child(top).child(about).children(bar)
}

fn any(s: &App, wanted: impl Fn(&ToolStatus) -> bool) -> bool {
    s.tools.rows.iter().flatten().any(wanted)
}

/// Notes `id` as the download of `tool`: the list is read again once it ends.
fn follow(s: &mut App, tool: Tool, id: JobId, tx: &mut Tx) {
    if s.tools.followed.contains(&id) {
        return;
    }
    s.tools.followed.push(id);
    reports::when_done(s, id, tx, move |s, result, _| {
        s.tools.followed.retain(|followed| *followed != id);
        if let JobResult::Failed { message } = result {
            s.tools.errors.insert(tool, message.clone());
        }
        // What had no picture for want of FFmpeg may have one now.
        s.pictures.try_again();
        nsfw::check(s);
        read(s);
    });
}

// ── Public API ────────────────────────────
/// Reads how the tools are.
pub fn read(s: &mut App) {
    s.backend.ask(
        |services| async move { services.toolbox.status().await },
        |s, rows, tx| {
            for row in &rows {
                if let Some(id) = row.job {
                    follow(s, row.tool, id, tx);
                }
            }
            s.tools.rows = Some(rows);
        },
    );
}

/// Downloads the ones that are missing or old.
pub fn install(s: &mut App) {
    if s.tools.starting {
        return;
    }
    s.tools.starting = true;
    s.tools.errors.clear();
    s.backend.ask(
        |services| async move { services.toolbox.install_needed(&services.jobs).await },
        |s, started, tx| {
            s.tools.starting = false;
            for job in started {
                follow(s, job.tool, job.id, tx);
                for row in s.tools.rows.iter_mut().flatten().filter(|row| row.tool == job.tool) {
                    row.job = Some(job.id);
                }
            }
        },
    );
}

pub fn cancel(s: &mut App) {
    let running: Vec<JobId> = s.tools.rows.iter().flatten().filter_map(|row| row.job).collect();
    running.into_iter().for_each(|id| reports::stop(s, id));
}

/// For the first-run screen: one is missing, or Scrappy's own copy is old, and Scrappy can download it. An old copy on
/// `PATH` doesn't bring that screen back at every start; Settings offers its update.
pub fn needed(s: &App) -> bool {
    let old = |tool: &ToolStatus| tool.outdated && tool.source == ToolSource::Scrappy;
    any(s, |tool| tool.downloadable && (tool.source == ToolSource::Missing || old(tool)))
}

/// One is missing or old, and Scrappy can download it.
pub fn updatable(s: &App) -> bool {
    any(s, |tool| tool.downloadable && (tool.source == ToolSource::Missing || tool.outdated))
}

/// One that Scrappy can download is missing, so its button says Download, not Update.
pub fn missing(s: &App) -> bool {
    any(s, |tool| tool.downloadable && tool.source == ToolSource::Missing)
}

pub fn installing(s: &App) -> bool {
    s.tools.starting || any(s, |tool| tool.job.is_some())
}

pub fn failed(s: &App) -> bool {
    !s.tools.errors.is_empty()
}

/// The tools, one a row.
pub fn list(s: &App, look: &Look) -> El {
    let rows = s.tools.rows.iter().flatten().map(|status| line(s, look, status));
    col().w_full().gap(px(look, "--iro-space-4")).role("list").label("Tools").children(rows)
}

/// Made-up tools, for scenes and tests.
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut App, rows: Vec<ToolStatus>, errors: Vec<(Tool, String)>) {
    (s.tools.rows, s.tools.errors) = (Some(rows), errors.into_iter().collect());
}

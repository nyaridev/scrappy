//! Queue: a download's row: its picture, title and preset (for files kept as they are, their types), where it is, a bar
//! while it runs, and its buttons; a right click has the same, with Open and Copy link.

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, Icon, Tx, col, row};
use iro_ui::style::Look;
use iro_ui::{Glyph, IconButton, IconSize, MenuAction, MenuEntry, ProgressBar, icons, tooltip};
use scrappy_core::jobs::{JobId, JobPhase, JobProgress};
use scrappy_core::media::{DownloadEntry, DownloadSource, DownloadState};

use crate::app::App;
use crate::parts::ends::icon_end;
use crate::parts::menu::{Menu, with_menu};
use crate::parts::{Thumb, files, note};
use crate::pictures::Source;
use crate::theme::{color, px, words};
use crate::{format, reports};

// ── Constants ─────────────────────────────
/// The picture's width.
const PICTURE: f32 = 96.0;
/// About how tall a row is.
pub const ROW: f32 = 70.0;
const STOP: &str = "Stop";
const REMOVE: &str = "Remove";

// ── Private helpers ───────────────────────
/// Where it is, counting one that waits as running once its job reports: the list is read again only when a job ends.
fn state_of(entry: &DownloadEntry, progress: Option<&JobProgress>) -> DownloadState {
    match progress {
        Some(p) if entry.state == DownloadState::Queued && p.phase != JobPhase::Queued => DownloadState::Running,
        _ => entry.state,
    }
}

/// What a finished one saved: `48.3 MB · Videos/…`, or for a playlist or profile
/// `12 files · 1.2 GB · 3 already saved · Social/bluesky/bsky.app`.
fn saved(entry: &DownloadEntry) -> String {
    let size = entry.size.filter(|size| *size > 0).map(format::bytes);
    let Some(files) = entry.files else {
        return format::facts([size, Some(entry.file.clone().unwrap_or("Done".into()))]);
    };
    let skipped = entry.skipped.filter(|n| *n > 0).map(|n| format!("{n} already saved"));
    format::facts([Some(format::count(files.into(), "file", false)), size, skipped, entry.file.clone()])
}

/// Where it is, in words.
fn detail(entry: &DownloadEntry, progress: Option<&JobProgress>) -> String {
    match state_of(entry, progress) {
        DownloadState::Done => return format::facts([entry.error.clone(), Some(saved(entry))]),
        DownloadState::Failed => return entry.error.clone().unwrap_or("Failed".into()),
        DownloadState::Cancelled => return "Stopped".into(),
        DownloadState::Queued => return "Queued".into(),
        DownloadState::Running => {}
    }
    let Some(p) = progress else { return "Starting".into() };
    match (p.phase, p.total) {
        (JobPhase::Queued, _) => "Starting".into(),
        (JobPhase::Items, total) => {
            let of = |total| format!("{} of {}", format::number(p.done), format::count(total, "file", false));
            let done = total.map_or_else(|| format::count(p.done, "file", false), of);
            format::facts([Some(done), p.message.clone()])
        }
        (JobPhase::Encode, Some(total)) if total > 0 => format!("Converting {}%", p.done * 100 / total),
        (JobPhase::Encode, _) => "Converting".into(),
        (_, total) => {
            let done = match total {
                Some(total) => format!("{} of {}", format::bytes(p.done), format::bytes(total)),
                None => format::bytes(p.done),
            };
            let speed = p.speed.map(|speed| format!("{}/s", format::bytes(speed)));
            let left = p.eta.filter(|eta| *eta > 0).map(|eta| format!("{} left", format::duration(eta as f64)));
            format::facts([Some(done), speed, left])
        }
    }
}

/// The icon of the page it came from, for one without a picture.
fn icon_of(source: DownloadSource) -> &'static Icon {
    match source {
        DownloadSource::Download | DownloadSource::Extension => &icons::PLAY,
        DownloadSource::Grab => &icons::TARGET,
        DownloadSource::Scrape => &icons::GLOBE,
        DownloadSource::Hunt => &icons::SEARCH,
    }
}

fn menu(s: &App, id: JobId) -> Option<Menu> {
    let entry = s.downloads.of(id)?;
    let state = state_of(entry, s.reports.of(id));
    let running = matches!(state, DownloadState::Queued | DownloadState::Running);
    let file = entry.file.clone().filter(|_| matches!(state, DownloadState::Done | DownloadState::Failed));
    let mut entries = Vec::new();
    if file.is_some() {
        entries.extend([files::open_action(), files::show_action()]);
    }
    if !entry.url.is_empty() {
        entries.push(files::copy_action());
    }
    entries.push(if running {
        MenuAction::new(STOP).icon(&icons::STOP)
    } else {
        MenuAction::new(REMOVE).icon(&icons::CLOSE)
    });
    let (file, url) = (file.unwrap_or_default(), entry.url.clone());
    let act = move |s: &mut App, picked: &str, tx: &mut Tx| match picked {
        files::OPEN => files::open(s, &file),
        files::SHOW => files::show(s, &file),
        files::COPY_LINK => tx.copy(url.clone()),
        STOP => reports::stop(s, id),
        _ => super::remove(s, id),
    };
    Some(Menu::new(entries.into_iter().map(MenuEntry::Action).collect(), act))
}

// ── Public API ────────────────────────────
/// The row of `entry`. It keeps room for `buttons`, so what's before them lines up in a list where some have more.
pub fn line(s: &App, look: &Look, entry: &DownloadEntry, buttons: u8) -> El {
    let id = entry.id;
    let progress = s.reports.of(id);
    let state = state_of(entry, progress);
    let space = |n: u8| px(look, &format!("--iro-space-{n}"));
    let noted = state == DownloadState::Done && entry.error.is_some();
    let tone = match state {
        DownloadState::Done if noted => Some((&icons::ALERT_CIRCLE, "--iro-warning")),
        DownloadState::Done => Some((&icons::CHECK_CIRCLE, "--iro-success")),
        DownloadState::Failed => Some((&icons::ALERT_CIRCLE, "--iro-danger")),
        _ => None,
    };

    let picture = Thumb::new(entry.thumbnail.as_deref().map(|url| Source::Data(url.into())), icon_of(entry.source));
    let picture = row().w(PICTURE).child(picture.icon_size(18.0).build(s, look).w_full());

    let title = words(look, entry.title.as_str(), "--iro-text-sm", "--iro-fg").truncate();
    let title = if entry.url.is_empty() { title } else { tooltip(title, entry.url.as_str()) };
    let preset = if entry.types.is_empty() { entry.preset.clone() } else { entry.types.join(", ") };
    let first = row().w_full().gap(space(3)).items_center();
    let first = first.child(row().grow(1.0).min_w(0.0).child(title)).child(note(look, preset));

    let text = detail(entry, progress);
    let finished = matches!(state, DownloadState::Done | DownloadState::Failed);
    // One that went well says so by its mark alone, so the ones to look at stand out.
    let color_of = tone.map(|(_, tone)| tone).filter(|_| state != DownloadState::Done || noted);
    let mut said = words(look, text.as_str(), "--iro-text-sm", color_of.unwrap_or("--iro-fg-3")).truncate();
    if finished {
        said = tooltip(said.selectable(true), text);
    }
    let mark = tone.map(|(icon, tone)| Glyph::new(icon).size(14.0).build(look).color(color(look, tone)));
    let second =
        row().w_full().gap(space(1)).items_center().children(mark).child(row().min_w(0.0).shrink().child(said));

    let share =
        progress.filter(|p| p.phase != JobPhase::Queued).and_then(|p| Some((p.done, p.total.filter(|t| *t > 0)?)));
    let bar = (state == DownloadState::Running).then(|| {
        let share = share.map(|(done, total)| (done as f64 / total as f64) as f32);
        ProgressBar::new(share).small(true).label(format!("{} progress", entry.title)).build(look).w_full()
    });
    let middle = col().grow(1.0).min_w(0.0).gap(space(1)).child(first).child(second).children(bar);

    let button = |icon, label: &str| {
        IconButton::new(icon, label).size(IconSize::Sm).key(format!("{}-{id}", label.to_lowercase()))
    };
    let mut ends = Vec::new();
    if finished && let Some(file) = &entry.file {
        ends.push(files::show_button(file).key(format!("show-{id}")).build(look));
    }
    ends.push(if matches!(state, DownloadState::Queued | DownloadState::Running) {
        let stop = button(&icons::STOP, STOP).loading(s.reports.stopping(id));
        stop.on_press(move |s: &mut App| reports::stop(s, id)).build(look)
    } else {
        button(&icons::CLOSE, REMOVE).on_press(move |s: &mut App| super::remove(s, id)).build(look)
    });
    let line = row().w_full().gap(space(3)).items_center().py(space(2)).role("listitem");
    let room = (px(look, "--iro-control-sm") + space(1)) * f32::from(buttons) - space(1);
    let ends = row().min_w(room).justify_end().gap(space(1)).children(ends);
    let line = line.child(picture).child(middle).child(icon_end(look, IconSize::Sm, ends));
    with_menu(line, format!("download-{id}"), move |s| menu(s, id))
}

/// `rows` under each other; the room over the first and under the last is left to what's around them.
pub fn list(look: &Look, label: &str, rows: impl IntoIterator<Item = El>) -> El {
    col().w_full().my(-px(look, "--iro-space-2")).role("list").label(label).children(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn says_where_a_download_is() {
        let entries = fake::downloads();
        let of = |state| entries.iter().find(|entry| entry.state == state).expect("one of each");
        let progress =
            |phase, done, total| JobProgress { id: 1, phase, done, total, speed: None, eta: None, message: None };
        assert_eq!(detail(of(DownloadState::Queued), None), "Queued");
        let running = of(DownloadState::Running);
        assert_eq!(detail(running, None), "Starting");
        let p = progress(JobPhase::Download, 12_000_000, Some(48_000_000));
        assert_eq!(detail(running, Some(&p)), "12.0 MB of 48.0 MB");
        assert_eq!(detail(of(DownloadState::Queued), Some(&p)), "12.0 MB of 48.0 MB", "it started since");
        assert_eq!(detail(running, Some(&progress(JobPhase::Encode, 1, Some(4)))), "Converting 25%");
        assert_eq!(detail(running, Some(&progress(JobPhase::Items, 3, Some(12)))), "3 of 12 files");
        assert_eq!(detail(of(DownloadState::Cancelled), None), "Stopped");
    }
}

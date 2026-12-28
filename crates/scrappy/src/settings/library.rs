//! Library: the library folder, and changing it (ADR-0039): using another folder, or moving this library there as a job.
//! After a move it says where the old folder still is, for the user to remove when they're sure.

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, Tx, col, row};
use iro_ui::style::Look;
use iro_ui::{BannerTone, Button, Dialog, ProgressBar, Property, PropertyList, Size, Variant, icons};
use scrappy_core::jobs::{JobId, JobResult};
use scrappy_core::library::{self, LibraryStatus};

use super::section;
use crate::app::{self, App};
use crate::parts::{dialog_body, folder, note, stop_button};
use crate::shell::Notice;
use crate::theme::px;
use crate::{format, reports};

// ── Types ─────────────────────────────────
#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    /// Use another folder from now on.
    Switch,
    /// Take this library there.
    Move,
}

#[derive(Default)]
pub struct State {
    /// The dialog that's open.
    change: Option<Change>,
    busy: bool,
    /// The move under way.
    job: Option<JobId>,
    error: Option<String>,
    /// Where the library was before the last move.
    left: Option<String>,
}

// ── Private helpers ───────────────────────
fn root(s: &App) -> String {
    match &s.library {
        Some(LibraryStatus::Ready { root } | LibraryStatus::Missing { root }) => root.display().to_string(),
        _ => String::new(),
    }
}

fn open(s: &mut App, change: Change) {
    s.folder = folder::State::default();
    let left = s.preferences.library.left.take();
    s.preferences.library = State { change: Some(change), left, ..State::default() };
}

fn close(s: &mut App) {
    // A running move keeps the dialog: it's where its progress and Stop are.
    if s.preferences.library.job.is_none() {
        s.preferences.library.change = None;
    }
}

/// The library is somewhere else now.
fn changed(s: &mut App, status: LibraryStatus, moved_from: Option<String>, tx: &mut Tx) {
    let said = if moved_from.is_some() { "Library moved" } else { "Library changed" };
    s.preferences.library = State { left: moved_from, ..State::default() };
    app::library_is(s, status, tx);
    s.done(said, tx);
}

fn failed(s: &mut App, why: String) {
    let own = &mut s.preferences.library;
    (own.busy, own.job, own.error) = (false, None, Some(why));
}

fn confirm(s: &mut App) {
    let own = &s.preferences.library;
    let Some(change) = own.change.filter(|_| !own.busy) else { return };
    if !s.folder.usable(change == Change::Move) {
        return;
    }
    (s.preferences.library.busy, s.preferences.library.error) = (true, None);
    let path = s.folder.typed().to_string();
    match change {
        Change::Switch => s.backend.run(
            move |services| library::setup(&path, &services.settings),
            |s, made, tx| match made {
                Ok(status) => changed(s, status, None, tx),
                Err(why) => failed(s, why),
            },
        ),
        Change::Move => {
            let before = root(s);
            s.backend.run(
                move |services| {
                    let (settings, changed) = (services.settings.clone(), services.library_changed.clone());
                    let (busy, writing) = (services.downloads.busy(), services.nsfw.writing());
                    library::start_move(&services.jobs, settings, &path, busy, writing, changed)
                },
                move |s, started, tx| match started {
                    Ok(id) => {
                        s.preferences.library.job = Some(id);
                        reports::when_done(s, id, tx, move |s, result, _| moved(s, result, before));
                    }
                    Err(why) => failed(s, why),
                },
            );
        }
    }
}

fn moved(s: &mut App, result: &JobResult, before: String) {
    match result {
        JobResult::Done => s.backend.run(
            |services| library::status(services.settings.get().library_root.as_deref()),
            move |s, status, tx| changed(s, status, Some(before), tx),
        ),
        JobResult::Failed { message } => failed(s, message.clone()),
        JobResult::Cancelled => failed(s, format!("Stopped. The library stays in {before}.")),
    }
}

fn dialog(s: &App, look: &Look, change: Change, layer: &mut Vec<El>) {
    let own = &s.preferences.library;
    let moving = change == Change::Move;
    let [small, gap] = ["--iro-space-2", "--iro-space-3"].map(|space| px(look, space));
    let mut parts = vec![folder::field(s, look, own.job.is_some(), moving, confirm)];
    if !moving {
        parts.extend(folder::warning(s, look));
    }
    if let Some(id) = own.job {
        let at = s.reports.of(id).and_then(|at| Some((at.done, at.total.filter(|total| *total > 0)?)));
        let share = at.map(|(done, total)| (done as f64 / total as f64) as f32);
        let bar = ProgressBar::new(share).label("Copying the library").build(look).w_full();
        let said = at.map(|(done, total)| format!("{} of {}", format::bytes(done), format::bytes(total)));
        let said = note(look, said.unwrap_or_else(|| "Starting".into()));
        parts.push(col().w_full().gap(small).child(bar).child(said));
    }
    if let Some(why) = &own.error {
        let what = if moving { "Couldn't move the library" } else { "Couldn't use this folder" };
        parts.push(Notice::new(BannerTone::Danger, format!("{what}: {why}")).build(look));
    }
    let body = dialog_body(s, col().w_full().gap(gap).children(parts));
    let title = if moving { "Move library" } else { "Use another folder" };
    let mut dialog = Dialog::new("change-library", true).title(title).width(520.0);
    if moving {
        dialog = dialog.description("Copies the library there, then uses it. The old folder stays.");
    }
    let footer = match own.job {
        Some(id) => vec![stop_button(s, id)],
        None => {
            let label = if moving { "Move library" } else { s.folder.action() };
            let go = Button::new(label).key("change-library-go").variant(Variant::Primary).loading(own.busy);
            let go = go.disabled(!s.folder.usable(moving)).on_press(confirm);
            vec![Button::new("Cancel").key("change-library-cancel").on_press(close), go]
        }
    };
    let footer = move |c: &std::rc::Rc<iro_ui::Computed>| {
        let buttons = footer.into_iter().map(|button| button.build(c));
        row().w_full().justify_end().gap(small).children(buttons)
    };
    dialog.body(|_| body).footer(footer).on_close(close).build(look, layer);
}

// ── Public API ────────────────────────────
pub fn moving(s: &App) -> bool {
    s.preferences.library.job.is_some()
}

pub fn view(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let own = &s.preferences.library;
    let root = root(s);
    let folder = [Property::new("Folder", root.as_str()).mono().copy(root.as_str())];
    // Without its row's own room.
    let mut parts = vec![PropertyList::new("library", &folder).build(look).my(-px(look, "--iro-space-1"))];
    let button = |label: &str, key: &str| Button::new(label).key(key).size(Size::Sm);
    let other = button("Use another folder", "switch-library").icon(&icons::FOLDER_OPEN);
    let other = other.on_press(|s: &mut App| open(s, Change::Switch));
    let to = button("Move library", "move-library").icon(&icons::FOLDER_MOVE);
    let to = to.on_press(|s: &mut App| open(s, Change::Move));
    let buttons = row().w_full().flex_wrap().gap(px(look, "--iro-space-2"));
    parts.push(buttons.child(other.build(look)).child(to.build(look)));
    if let Some(left) = &own.left {
        let line = format!("The old folder is still there: {left}");
        parts.push(Notice::new(BannerTone::Info, line).build(look));
    }
    if let Some(change) = own.change {
        dialog(s, look, change, layer);
    }
    section(look, "Library", &icons::FOLDER, None, parts)
}

#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut App, moving: bool) {
    let own = &mut s.preferences.library;
    own.change = Some(if moving { Change::Move } else { Change::Switch });
    own.job = moving.then_some(1);
}

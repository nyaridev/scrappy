//! Setup: what the window shows before its pages do: the library, until there's one, then the tools, while one that
//! Scrappy can download is missing. Both look like the app's empty pages: an icon, a title and what to do.

// ── Imports ───────────────────────────────
use std::path::PathBuf;

use iro_ui::rune::{El, Tx, col, row};
use iro_ui::style::Look;
use iro_ui::{BannerTone, Button, EmptyState, Variant, icons};
use scrappy_core::library::{self, FolderCheck, LibraryStatus};

use crate::app::{self, App};
use crate::parts::folder;
use crate::shell::{Confirm, Notice, center};
use crate::theme::px;
use crate::tools;

// ── Constants ─────────────────────────────
const WIDTH: f32 = 560.0;
/// The tools' own width: without one they're measured at their narrowest, far taller than they show.
const TOOLS_WIDTH: f32 = 480.0;

// ── Types ─────────────────────────────────
/// What the user picked a folder for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wanted {
    New,
    Existing,
}

#[derive(Default)]
pub struct State {
    /// The picked folder, waiting for a yes before anything is written.
    asking: Option<(Wanted, FolderCheck)>,
    busy: bool,
    error: Option<String>,
    /// The tools were left for later, or there was nothing to download.
    tools_done: bool,
}

// ── Private helpers ───────────────────────
fn pick(tx: &mut Tx, wanted: Wanted) {
    folder::pick(tx, move |s, path| {
        s.setup.error = None;
        let path = path.to_string_lossy().into_owned();
        s.backend.run(move |_| library::check(&path), move |s, found, _| checked(s, wanted, found));
    });
}

/// Opens the library that was asked for; anything else is asked about first.
fn checked(s: &mut App, wanted: Wanted, found: Result<FolderCheck, String>) {
    match found {
        Err(why) => s.setup.error = Some(why),
        Ok(found) if !found.writable => {
            s.setup.error = Some(format!("Can't use this folder: {}", found.path.display()));
        }
        Ok(found) if found.library && wanted == Wanted::Existing => set_up(s, found.path),
        Ok(found) => s.setup.asking = Some((wanted, found)),
    }
}

fn set_up(s: &mut App, path: PathBuf) {
    if s.setup.busy {
        return;
    }
    (s.setup.busy, s.setup.error) = (true, None);
    s.backend.run(
        move |services| library::setup(&path.to_string_lossy(), &services.settings),
        |s, made, tx| {
            (s.setup.busy, s.setup.asking) = (false, None);
            match made {
                Ok(status) => app::library_is(s, status, tx),
                Err(why) => s.setup.error = Some(format!("Couldn't set up the library: {why}")),
            }
        },
    );
}

fn confirm(s: &mut App) {
    if let Some(path) = s.setup.asking.as_ref().map(|(_, found)| found.path.clone()) {
        set_up(s, path);
    }
}

fn question(s: &App, look: &Look, layer: &mut Vec<El>) {
    let Some((wanted, found)) = &s.setup.asking else { return };
    let path = found.path.display();
    let create = format!("Create a library in {path}?");
    let (title, first, yes) = match (found.library, wanted) {
        (true, _) => (format!("Use the library in {path}?"), "This folder is a library already.", "Use it"),
        (false, Wanted::New) => (create, "Scrappy adds its folders there.", "Create it"),
        (false, Wanted::Existing) => (create, "There's no library in this folder yet.", "Create it"),
    };
    let kept = !found.library && !found.empty;
    let kept = if kept { " The folder isn't empty, but nothing in it is moved or deleted." } else { "" };
    let question = Confirm {
        key: "setup",
        title,
        description: format!("{first}{kept}"),
        confirm: yes,
        variant: Variant::Primary,
        busy: s.setup.busy,
    };
    question.build(look, layer, |s: &mut App| s.setup.asking = None, confirm);
}

fn library(s: &App, look: &Look, status: &LibraryStatus) -> El {
    let busy = s.setup.busy;
    let new = Button::new("Create a library").key("create-library").disabled(busy);
    let new = new.on_press(|_: &mut App, tx: &mut Tx| pick(tx, Wanted::New));
    let own = Button::new("Use an existing one").key("use-library").loading(busy && s.setup.asking.is_none());
    let own = own.on_press(|_: &mut App, tx: &mut Tx| pick(tx, Wanted::Existing));
    let head = match status {
        // It's most likely somewhere still, so finding it comes first.
        LibraryStatus::Missing { root } => EmptyState::new("Library not found")
            .icon(&icons::ALERT_TRIANGLE)
            .warning(true)
            .text(root.display().to_string())
            .action(|c| vec![own.variant(Variant::Primary).build(c), new.build(c)]),
        _ => EmptyState::new("Scrappy")
            .icon(&icons::FOLDERS)
            .action(|c| vec![new.variant(Variant::Primary).build(c), own.build(c)]),
    };
    let error = s.setup.error.as_ref().map(|why| Notice::new(BannerTone::Danger, why.as_str()).build(look));
    center(look, col().max_w(WIDTH).gap(px(look, "--iro-space-4")).child(head.build(look)).children(error))
}

fn tools_step(s: &App, look: &Look) -> El {
    let installing = tools::installing(s);
    let leave = if installing {
        Button::new("Cancel").key("cancel-tools").on_press(tools::cancel)
    } else {
        let label = if tools::needed(s) { "Skip" } else { "Continue" };
        Button::new(label).key("skip-tools").on_press(|s: &mut App| s.setup.tools_done = true)
    };
    let label = match (tools::failed(s), tools::missing(s)) {
        (true, _) => "Try again",
        (_, true) => "Download",
        _ => "Update",
    };
    let get = tools::updatable(s).then(|| {
        let get = Button::new(label).key("get-tools").variant(Variant::Primary);
        get.loading(installing).on_press(tools::install).build(look)
    });
    let end = row().w_full().gap(px(look, "--iro-space-2")).justify_center();
    let end = end.children(get).child(leave.build(look));
    let inside = col().w(TOOLS_WIDTH).gap(px(look, "--iro-space-5")).child(tools::list(s, look)).child(end);
    let head = EmptyState::new("Download tools").icon(&icons::DOWNLOAD).action(|_| vec![inside]);
    // It has room of its own around it: without the page's, the buttons show in the smallest window too.
    center(look, head.build(look).w_full().max_w(WIDTH).my(-px(look, "--iro-space-6")))
}

// ── Public API ────────────────────────────
/// The step that's due; `None` once the pages can show.
pub fn view(s: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let status = s.library.as_ref()?;
    if !matches!(status, LibraryStatus::Ready { .. }) {
        question(s, look, layer);
        return Some(library(s, look, status).key("setup-library"));
    }
    tools_due(s).then(|| tools_step(s, look).key("setup-tools"))
}

/// Whether the tools' step is due, or under way.
pub fn tools_due(s: &App) -> bool {
    !s.setup.tools_done && (tools::needed(s) || tools::installing(s) || tools::failed(s))
}

/// Ends the tools' step for good once there's nothing to download: a tool that goes missing later is for Settings.
pub fn poll(s: &mut App) {
    if s.ready() && s.tools.rows.is_some() && !tools_due(s) {
        s.setup.tools_done = true;
    }
}

/// A folder was picked, for a `new` library or as an existing one; for scenes and tests.
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut App, new: bool, found: Result<FolderCheck, String>) {
    checked(s, if new { Wanted::New } else { Wanted::Existing }, found);
}

#[cfg(test)]
mod tests {
    use iro_ui::rune::{Env, Runtime};

    use super::*;
    use crate::{fake, shell};

    fn window() -> Runtime<App> {
        let s = App { library: Some(LibraryStatus::NotSet), ..fake::app() };
        let mut rt = Runtime::new(s, shell::view, (1200.0, 780.0), Env::new(false, 1.0));
        rt.frame(0.0);
        rt
    }

    /// After picking `found`: whether it's asked about, whether it's being set up, and whether something's wrong.
    fn picked(new: bool, found: FolderCheck) -> (bool, bool, bool) {
        let mut s = window().state;
        pretend(&mut s, new, Ok(found));
        (s.setup.asking.is_some(), s.setup.busy, s.setup.error.is_some())
    }

    #[test]
    fn only_a_library_that_was_asked_for_opens_without_a_question() {
        let (empty, library) = (fake::folder_check(true), FolderCheck { library: true, ..fake::folder_check(false) });
        assert_eq!(picked(true, empty.clone()), (true, false, false));
        assert_eq!(picked(true, library.clone()), (true, false, false), "a new one was asked for");
        assert_eq!(picked(false, empty.clone()), (true, false, false), "it isn't a library");
        assert_eq!(picked(false, library), (false, true, false));
        assert_eq!(picked(true, FolderCheck { writable: false, ..empty }), (false, false, true));
    }

    #[test]
    fn both_buttons_open_the_picker_and_nothing_is_written_before_a_yes() {
        for button in ["create-library", "use-library"] {
            let mut rt = window();
            rt.click(button);
            rt.frame(0.1);
            rt.resolve_file_dialog(None).expect("the picker is open");
            rt.update(|s, _| pretend(s, true, Ok(fake::folder_check(false))));
            rt.frame(0.2);
            rt.click("setup-cancel");
            assert!(rt.state.setup.asking.is_none() && !rt.state.setup.busy);
            rt.update(|s, _| pretend(s, true, Ok(fake::folder_check(false))));
            rt.frame(0.5);
            rt.click("setup-confirm");
            assert!(rt.state.setup.busy);
        }
    }

    #[test]
    fn the_tools_stand_in_the_middle_with_their_buttons_in_view() {
        let cancel = |height: f32| {
            let (_, fill) = fake::SCENES.iter().find(|(name, _)| *name == "setup-tools-running").expect("a scene");
            let mut s = fake::app();
            fill(&mut s);
            let mut rt = Runtime::new(s, shell::view, (820.0, height), Env::new(false, 1.0));
            rt.frame(0.0);
            rt.find("cancel-tools").expect("it's drawn").1
        };
        assert!(cancel(560.0) < 540.0, "the smallest window: {}", cancel(560.0));
        assert_eq!(cancel(1000.0) - cancel(800.0), 100.0, "half of what the window grows by");
    }
}

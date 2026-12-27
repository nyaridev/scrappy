//! Setup: what the window shows before its pages do: the library folder, until there's one, then the tools, while one that
//! Scrappy can download is missing.

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, col, row};
use iro_ui::style::Look;
use iro_ui::{BannerTone, Button, Variant, icons};
use scrappy_core::library::{self, LibraryStatus};

use crate::app::{self, App};
use crate::parts::{card, folder};
use crate::shell::{Notice, center};
use crate::theme::{px, words};
use crate::tools;

// ── Constants ─────────────────────────────
const WIDTH: f32 = 520.0;

// ── Types ─────────────────────────────────
#[derive(Default)]
pub struct State {
    busy: bool,
    error: Option<String>,
    /// The tools were left for later, or there was nothing to download.
    tools_done: bool,
}

// ── Private helpers ───────────────────────
fn create(s: &mut App) {
    if s.setup.busy || !s.folder.usable(false) {
        return;
    }
    (s.setup.busy, s.setup.error) = (true, None);
    let path = s.folder.typed().to_string();
    s.backend.run(
        move |services| library::setup(&path, &services.settings),
        |s, made, tx| {
            s.setup.busy = false;
            match made {
                Ok(status) => app::library_is(s, status, tx),
                Err(why) => s.setup.error = Some(why),
            }
        },
    );
}

fn screen(look: &Look, title: &str, inside: Vec<El>) -> El {
    let title = words(look, title, "--iro-text-xl", "--iro-fg").role("heading");
    let column = col().w_full().max_w(WIDTH).gap(px(look, "--iro-space-4")).items_center();
    center(look, column.child(title).child(card(look, inside)))
}

fn library(s: &App, look: &Look, status: &LibraryStatus) -> El {
    let mut parts = Vec::new();
    if let (LibraryStatus::Missing { root }, "") = (status, s.folder.typed()) {
        let line = format!("Library not found: {}", root.display());
        parts.push(Notice::new(BannerTone::Warning, line).build(look));
    }
    parts.push(folder::field(s, look, s.setup.busy, false, create));
    parts.extend(folder::warning(s, look));
    if let Some(why) = &s.setup.error {
        parts.push(Notice::new(BannerTone::Danger, format!("Couldn't set up the library: {why}")).build(look));
    }
    let go = Button::new(s.folder.action()).key("create-library").icon(&icons::FOLDER_PLUS).variant(Variant::Primary);
    let go = go.disabled(!s.folder.usable(false)).loading(s.setup.busy).on_press(create);
    parts.push(row().w_full().justify_end().child(go.build(look)));
    screen(look, "Choose a library folder", parts)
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
        let get = Button::new(label).key("get-tools").icon(&icons::DOWNLOAD).variant(Variant::Primary);
        get.loading(installing).on_press(tools::install).build(look)
    });
    let end = row().w_full().gap(px(look, "--iro-space-2")).justify_end();
    let end = end.child(leave.variant(Variant::Ghost).build(look)).children(get);
    screen(look, "Download tools", vec![tools::list(s, look), end])
}

// ── Public API ────────────────────────────
/// The step that's due; `None` once the pages can show.
pub fn view(s: &App, look: &Look) -> Option<El> {
    let status = s.library.as_ref()?;
    if !matches!(status, LibraryStatus::Ready { .. }) {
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

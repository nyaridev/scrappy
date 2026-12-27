//! Update: Scrappy's own updates (ADR-0037, ADR-0044). It looks for one after the start and every 6 hours while "Check for
//! updates" is on, and when the user asks; it installs only on the user's click. A strip under the header offers the newer
//! version, and Settings says where updates stand.

// ── Imports ───────────────────────────────
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use iro_ui::paint::{font, ink};
use iro_ui::rune::{El, col, row, text};
use iro_ui::style::Look;
use iro_ui::{BannerTone, Button, ProgressBar, Size, Variant};
use scrappy_core::app::{UpdateStatus, UpdateStep};
use scrappy_core::update::{self, After, Release, Way};

use crate::app::App;
use crate::backend::Services;
use crate::shell::Notice;
use crate::theme::{color, px};
use crate::{config, format};

// ── Constants ─────────────────────────────
/// The first look waits for the window and the tools to settle.
const FIRST: Duration = Duration::from_secs(10);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

// ── Types ─────────────────────────────────
pub struct State {
    pub status: UpdateStatus,
    /// How this copy was installed; `None` for one that can't update.
    way: Option<Way>,
    /// The newer version, once a check found one.
    release: Option<Release>,
    /// The version left for later: its strip stays away until the next start, or a still newer one.
    hidden: Option<String>,
}

impl Default for State {
    fn default() -> State {
        State { status: UpdateStatus::new(false), way: None, release: None, hidden: None }
    }
}

// ── Private helpers ───────────────────────
/// Where a downloaded version waits, in the app's own folder.
fn folder(services: &Services) -> PathBuf {
    services.folders.data.join("update")
}

/// Looks for a newer version in `wait`, then every 6 hours.
fn look_in(s: &App, wait: Duration) {
    s.backend.after(wait, |s, _| {
        if s.settings.preferences.check_updates {
            check(s);
        }
        look_in(s, EVERY);
    });
}

/// What this copy does now that the new one is in place: whether it starts again by itself, or only quits.
fn leave(after: After) -> Result<bool, String> {
    if let After::Start(program) = &after {
        // It waits for this copy to end, as one started by Rune does.
        let next = Command::new(program).env(config::RELAUNCHED, std::process::id().to_string()).spawn();
        next.map_err(|error| format!("The update is installed, but Scrappy didn't start again: {error}"))?;
    }
    Ok(after == After::Relaunch)
}

fn busy(status: &UpdateStatus) -> bool {
    matches!(status.step, Some(UpdateStep::Downloading | UpdateStep::Installing))
}

fn line(status: &UpdateStatus, latest: &str) -> String {
    match status.step {
        Some(UpdateStep::Downloading) => {
            let done = status.progress.map(|done| format!(" {}%", (done * 100.0).round()));
            format!("Downloading Scrappy {latest}{}", done.unwrap_or_default())
        }
        Some(UpdateStep::Installing) => "Installing; Scrappy restarts".into(),
        _ => format!("Scrappy {latest} is out. You have {}.", status.current),
    }
}

// ── Public API ────────────────────────────
/// One line on where updates stand, for Settings, and whether it says something went wrong.
pub fn standing(s: &App) -> (String, bool) {
    let status = &s.update.status;
    if let Some(error) = status.error.as_ref().filter(|_| status.step.is_none()) {
        return (error.clone(), true);
    }
    let said = match (&status.step, &status.latest, status.checked_at) {
        _ if !status.can_update => "This build doesn't update itself.".into(),
        (Some(UpdateStep::Checking), ..) => "Checking for updates".into(),
        (Some(_), latest, _) => line(status, latest.as_deref().unwrap_or_default()),
        (None, Some(latest), _) => format!("Scrappy {latest} is out."),
        (None, None, Some(at)) => {
            let when = format::when(at, format::now(), s.clock_24.get()).replace("Yesterday", "yesterday");
            format!("Up to date. Checked {when}.")
        }
        (None, None, None) => "Not checked yet.".into(),
    };
    (said, false)
}

/// Lets an installed copy update, and starts looking for one.
pub fn start(s: &mut App) {
    s.update.way = Way::find().filter(|_| config::INSTALLED);
    s.update.status.can_update = s.update.way.is_some();
    if s.update.way.is_none() {
        return;
    }
    s.backend.run(|services| update::clean(&folder(services)), |_, (), _| {});
    look_in(s, FIRST);
}

/// Asks GitHub whether there's a newer version, unless the updater is busy.
pub fn check(s: &mut App) {
    let Some(way) = s.update.way.clone().filter(|_| s.update.status.step.is_none()) else { return };
    (s.update.status.step, s.update.status.error) = (Some(UpdateStep::Checking), None);
    s.backend.ask(
        move |_| async move { update::check(env!("CARGO_PKG_VERSION"), &way).await },
        |s, found, _| {
            let status = &mut s.update.status;
            status.step = None;
            match found {
                Ok(release) => {
                    status.checked_at = Some(format::now());
                    status.latest = release.as_ref().map(|release| release.version.clone());
                    s.update.release = release;
                }
                Err(why) => status.error = Some(why),
            }
        },
    );
}

/// Downloads the newer version, puts it in place of this one and restarts.
pub fn install(s: &mut App) {
    let state = &mut s.update;
    let (Some(way), Some(release), None) = (state.way.clone(), state.release.clone(), state.status.step) else {
        return;
    };
    let Some(window) = s.backend.window() else { return };
    (state.status.step, state.status.progress) = (Some(UpdateStep::Downloading), Some(0.0));
    state.status.error = None;
    let work = move |services: Arc<Services>| async move {
        let (shown, mut told) = (window.clone(), 0);
        let report = move |done: f64| {
            // Chunks come by the thousand; one report a percent is enough.
            let percent = (done * 100.0) as u32;
            if percent > told {
                told = percent;
                shown.update(move |s, _| s.update.status.progress = Some(f64::from(percent) / 100.0));
            }
        };
        let file = update::download(&release, &way, &folder(&services), report).await?;
        window.update(|s, _| s.update.status.step = Some(UpdateStep::Installing));
        let installed = tokio::task::spawn_blocking(move || update::install(&file, &way)).await;
        installed.map_err(|error| error.to_string())?
    };
    s.backend.ask(work, |s, installed, tx| match installed.and_then(leave) {
        Ok(true) => tx.relaunch(),
        Ok(false) => tx.quit(),
        Err(why) => (s.update.status.step, s.update.status.progress, s.update.status.error) = (None, None, Some(why)),
    });
}

/// The strip; nothing until a newer version is out, or after Later.
pub fn strip(s: &App, look: &Look) -> Option<El> {
    let status = &s.update.status;
    let latest = status.latest.as_ref().filter(|_| status.can_update)?;
    if s.update.hidden.as_ref() == Some(latest) {
        return None;
    }
    let busy = busy(status);
    let mut lines = vec![(line(status, latest), None)];
    let running = s.downloads.busy();
    if running > 0 && !busy {
        let stop = if running == 1 { "1 download stops".into() } else { format!("{running} downloads stop") };
        lines.push((format!("{stop} when Scrappy restarts."), Some("--iro-fg-3")));
    }
    if let Some(error) = &status.error {
        lines.push((error.clone(), Some("--iro-danger")));
    }
    let progress = (status.step == Some(UpdateStep::Downloading)).then_some(status.progress.map(|done| done as f32));
    let notice = Notice::with(BannerTone::Accent, move |c| {
        let lines = lines.into_iter().map(|(said, tone)| {
            let tone = tone.map_or_else(|| ink(c, "color"), |tone| color(look, tone));
            text(said).font(font(c)).color(tone).wrap().selectable(true)
        });
        let bar =
            progress.map(|done| ProgressBar::new(done).small(true).label("Downloading the update").build(c).w_full());
        col().children(lines).children(bar)
    });
    let go = Button::new("Update and restart").key("update-now").size(Size::Sm).variant(Variant::Primary);
    let go = go.loading(busy).disabled(status.step.is_some()).on_press(install);
    let later = Button::new("Later").key("update-later").size(Size::Sm).variant(Variant::Ghost);
    let later = later.on_press(|s: &mut App| s.update.hidden = s.update.status.latest.clone());
    let actions = [Some(go), (!busy).then_some(later)].into_iter().flatten();
    let strip = notice.actions(actions).build(look);
    Some(row().w_full().px(px(look, "--iro-space-4")).pb(px(look, "--iro-space-2")).child(strip))
}

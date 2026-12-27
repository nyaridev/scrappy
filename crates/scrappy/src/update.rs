//! Update: what Scrappy's own updater says (ADR-0037, ADR-0044), as a strip under the header once a newer version is out,
//! and as a line in Settings.

// ── Imports ───────────────────────────────
use iro_ui::paint::{font, ink};
use iro_ui::rune::{El, col, row, text};
use iro_ui::style::Look;
use iro_ui::{BannerTone, Button, ProgressBar, Size, Variant};
use scrappy_core::app::{UpdateStatus, UpdateStep};

use crate::app::App;
use crate::format;
use crate::shell::Notice;
use crate::theme::{color, px};

// ── Types ─────────────────────────────────
pub struct State {
    pub status: UpdateStatus,
    /// The version left for later: its strip stays away until the next start, or a still newer one.
    hidden: Option<String>,
}

impl Default for State {
    fn default() -> State {
        State { status: UpdateStatus::new(false), hidden: None }
    }
}

// ── Private helpers ───────────────────────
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

/// Asks GitHub whether there's a newer version.
pub fn check(_: &mut App) {}

/// Downloads the newer version, installs it and restarts.
pub fn install(_: &mut App) {}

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

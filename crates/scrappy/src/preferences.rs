//! Preferences: changes the saved settings from the window. A change shows at once and is saved in the background, one
//! after the other; when the last is through, the window has what scrappy-core kept, which is the old value of one that
//! couldn't be saved.

// ── Imports ───────────────────────────────
use iro_ui::rune::{ColorScheme, Spring, Tx};
use scrappy_core::settings::{DownloadLimits, Look, Player, Preferences, Settings, Theme};

use crate::app::App;
use crate::backend::Services;
use crate::system::start;

// ── Private helpers ───────────────────────
/// Runs `save` after the saves before it. The window already shows the change.
fn save(s: &mut App, save: impl FnOnce(&Services) -> Result<Settings, String> + Send + 'static) {
    save_then(s, save, |s, refused, tx| {
        if let Some(error) = refused {
            s.fail("Couldn't save the settings", error, tx);
        }
    });
}

/// The same, with what to do once it's saved, or refused for the reason given.
fn save_then(
    s: &mut App,
    save: impl FnOnce(&Services) -> Result<Settings, String> + Send + 'static,
    then: impl FnOnce(&mut App, Option<String>, &mut Tx) + Send + 'static,
) {
    let asked = s.backend.save(
        |services| (save(services), services.settings.get()),
        |s, (saved, kept), tx| {
            s.saving -= 1;
            if s.saving == 0 {
                s.settings = kept;
            }
            then(s, saved.err(), tx);
        },
    );
    s.saving += u32::from(asked);
}

/// Makes the change to what's saved by now: a typed text saved before it isn't in the window's copy yet.
fn keep(services: &Services, change: impl FnOnce(&mut Preferences)) -> Result<Settings, String> {
    let mut preferences = services.settings.get().preferences;
    change(&mut preferences);
    let saved = services.settings.set_preferences(preferences)?;
    scrappy_core::app::apply(&saved);
    Ok(saved)
}

// ── Public API ────────────────────────────
/// Makes the system's own parts of the window (its title bar, its menus) light or dark too, whenever the theme changes,
/// and eases the window into the change.
pub fn poll(s: &mut App, tx: &mut Tx) {
    let theme = s.settings.look.theme;
    if s.painted == Some(theme) {
        return;
    }
    if s.painted.replace(theme).is_some() {
        // Every surface at one speed: each part's own would leave some of the window behind for a moment.
        tx.color_motion(Spring::new(0.24, 0.0));
    }
    tx.set_color_scheme(match theme {
        Theme::System => ColorScheme::System,
        Theme::Light => ColorScheme::Light,
        Theme::Dark => ColorScheme::Dark,
    });
}

/// Changes how the window looks.
pub fn set_look(s: &mut App, change: impl FnOnce(&mut Look)) {
    change(&mut s.settings.look);
    let look = s.settings.look.clone();
    save(s, |services| services.settings.set_look(look));
}

/// Changes how downloads run.
pub fn set_limits(s: &mut App, change: impl FnOnce(&mut DownloadLimits)) {
    change(&mut s.settings.downloads);
    let limits = s.settings.downloads.clone();
    save(s, |services| {
        let saved = services.settings.set_download_limits(limits)?;
        services.downloads.set_limits(&saved.downloads);
        Ok(saved)
    });
}

/// Keeps the player's sound.
pub fn set_player(s: &mut App, player: Player) {
    s.settings.player = player.clone();
    save(s, |services| services.settings.set_player(player));
}

/// Changes which Hunt packs its list leaves out.
pub fn set_hidden_packs(s: &mut App, ids: Vec<String>) {
    s.settings.hidden_packs = ids.clone();
    save(s, |services| services.settings.set_hidden_packs(ids));
}

/// Changes everything else in Settings.
pub fn set_preferences(s: &mut App, change: impl FnOnce(&mut Preferences) + Clone + Send + 'static) {
    let before = s.settings.preferences.start_with_system;
    change.clone()(&mut s.settings.preferences);
    let entry = Some(s.settings.preferences.start_with_system).filter(|on| *on != before);
    save(s, move |services| {
        if let Some(on) = entry {
            start::sync(on)?;
        }
        keep(services, change)
    });
}

/// Changes what can be refused, a typed text: it shows once it's saved, and `done` hears why it wasn't.
pub fn try_preferences(
    s: &mut App,
    change: impl FnOnce(&mut Preferences) + Send + 'static,
    done: impl FnOnce(&mut App, Option<String>) + Send + 'static,
) {
    save_then(s, |services| keep(services, change), |s, refused, _| done(s, refused));
}

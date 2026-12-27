//! Start: opening Scrappy, out of the way, when the user signs in. The preference wins: saving it turns the system's entry
//! on or off, and an installed build puts back an entry an upgrade removed. A development run leaves the system alone, so
//! the entry never points at it.

// ── Imports ───────────────────────────────
use scrappy_core::app::take_installer_choice;
use scrappy_core::settings::{Preferences, Settings, Store};

use crate::config::{INSTALLED, MINIMIZED};

// ── Constants ─────────────────────────────
/// The entry's name, the one every version used, so an update replaces the entry instead of doubling it.
const ENTRY: &str = match option_env!("SCRAPPY_TEST_ID") {
    Some(id) => id,
    None => "Scrappy",
};
const WHAT: &str = if cfg!(windows) { "start with Windows" } else { "open at login" };

// ── Private helpers ───────────────────────
#[cfg(not(target_os = "macos"))]
fn set(on: bool) -> Result<(), String> {
    use iro_ui::rune::login_item::{LoginItemOptions, LoginItemStatus, set_enabled_with};
    let entry = LoginItemOptions::new().app_id(ENTRY).display_name("Scrappy").arg(MINIMIZED);
    match set_enabled_with(on, &entry) {
        // Turned off in the system's own settings, which only the user can take back.
        Ok(LoginItemStatus::RequiresApproval) if on => {
            Err("it's turned off for Scrappy in the system's startup apps.".into())
        }
        Ok(_) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

/// The agent versions before this one wrote too: macOS's own login items take no arguments, and Scrappy would open its
/// window at every sign-in.
#[cfg(target_os = "macos")]
fn set(on: bool) -> Result<(), String> {
    let folder = std::env::home_dir().ok_or("there's no home folder.")?.join("Library/LaunchAgents");
    let file = folder.join(format!("{ENTRY}.plist"));
    let done = if on {
        let program = std::env::current_exe().map_err(|error| error.to_string())?;
        std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&file, agent(&program.to_string_lossy())))
    } else {
        std::fs::remove_file(&file)
    };
    match done {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
        _ => Ok(()),
    }
}

/// The agent's file: starts `program` out of the way at sign-in.
#[cfg(any(target_os = "macos", test))]
fn agent(program: &str) -> String {
    let program = program.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\
         <key>Label</key><string>{ENTRY}</string>\n\
         <key>ProgramArguments</key><array><string>{program}</string><string>{MINIMIZED}</string></array>\n\
         <key>RunAtLoad</key><true/>\n\
         </dict>\n</plist>\n"
    )
}

// ── Public API ────────────────────────────
/// Makes the system's start entry match `on`.
pub fn sync(on: bool) -> Result<(), String> {
    if !INSTALLED {
        return Ok(());
    }
    set(on).map_err(|why| format!("Couldn't change {WHAT}: {why}"))
}

/// At start: takes the installer's choice into the preference when there is one, and makes the entry match; otherwise
/// puts back an entry the preference wants. Gives the settings back when the installer changed them.
pub fn restore(store: &Store) -> Option<Settings> {
    if !INSTALLED {
        return None;
    }
    let preferences = store.get().preferences;
    let chosen = take_installer_choice();
    let on = chosen.unwrap_or(preferences.start_with_system);
    let changed = chosen.map(|on| store.set_preferences(Preferences { start_with_system: on, ..preferences }));
    // The app works without its start entry; Settings shows the error when the user changes it.
    if (on || chosen.is_some())
        && let Err(error) = sync(on)
    {
        tracing::warn!("{error}");
    }
    changed?.inspect_err(|error| tracing::warn!("{error}")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mac_agent_starts_it_out_of_the_way() {
        let agent = agent("/Applications/R&D/Scrappy.app/Contents/MacOS/scrappy");
        assert!(agent.contains("<string>/Applications/R&amp;D/Scrappy.app/Contents/MacOS/scrappy</string>"));
        assert!(agent.contains("<string>--minimized</string>"));
    }
}

//! Config: where the app keeps its files, what keeps a copy on data of its own apart from the user's, and whether this
//! is an installed build. The folders are the ones Scrappy has always used, so an update finds everything there.

// ── Imports ───────────────────────────────
use std::env;
use std::ffi::OsStr;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;

// ── Constants ─────────────────────────────
/// The app's id, which also names its folders. A build for trying the installer takes another, to stay apart from the
/// user's own copy.
pub const ID: &str = match option_env!("SCRAPPY_TEST_ID") {
    Some(id) => id,
    None => "com.nyaridev.scrappy",
};
/// A build made for an installer (the `installed` feature). Any other never updates or touches what starts with the
/// system.
pub const INSTALLED: bool = cfg!(feature = "installed");
/// The argument the system starts Scrappy with: open out of the way.
pub const MINIMIZED: &str = "--minimized";
/// Set by Rune in a copy that takes over from another; it waits for that one, this process id, to end.
pub const RELAUNCHED: &str = "RUNE_RELAUNCH_AFTER";
/// Ends the copy that's running, for `start-dev.bat`.
pub const QUIT: &str = "--quit";
/// Keeps everything in another folder, for tests: `--data-dir C:/path/to/folder`.
const DATA_DIR: &str = "--data-dir";

// ── Types ─────────────────────────────────
/// Where the app keeps its files.
#[derive(Clone, Debug, PartialEq)]
pub struct Folders {
    /// `settings.json` and the user's Hunt packs.
    pub config: PathBuf,
    /// The tools, the download list, the remembered sign-ins and the extension's files.
    pub data: PathBuf,
    pub logs: PathBuf,
}

// ── Private helpers ───────────────────────
fn asked() -> Option<PathBuf> {
    env::args_os().skip_while(|arg| arg != DATA_DIR).nth(1).map(PathBuf::from)
}

fn has(wanted: &str) -> bool {
    env::args_os().any(|arg| arg == wanted)
}

/// A folder the system names in a variable, or its usual place in the home folder.
fn place(variable: &str, usual: &str) -> PathBuf {
    let named = env::var_os(variable).map(PathBuf::from).filter(|dir| dir.is_absolute());
    // Without a home there's nowhere of the user's own to save; the folder of this run at least works.
    named.unwrap_or_else(|| env::home_dir().unwrap_or_default().join(usual))
}

// ── Public API ────────────────────────────
/// The app's folders, or the one `--data-dir` names for all of them.
pub fn folders() -> Folders {
    if let Some(dir) = asked() {
        return Folders { config: dir.clone(), logs: dir.join("logs"), data: dir };
    }
    if cfg!(windows) {
        let roaming = place("APPDATA", "AppData/Roaming").join(ID);
        let logs = place("LOCALAPPDATA", "AppData/Local").join(ID).join("logs");
        Folders { config: roaming.clone(), data: roaming, logs }
    } else if cfg!(target_os = "macos") {
        let home = env::home_dir().unwrap_or_default().join("Library");
        let support = home.join("Application Support").join(ID);
        Folders { config: support.clone(), data: support, logs: home.join("Logs").join(ID) }
    } else {
        let data = place("XDG_DATA_HOME", ".local/share").join(ID);
        Folders { config: place("XDG_CONFIG_HOME", ".config").join(ID), logs: data.join("logs"), data }
    }
}

/// What sets this copy apart from the user's: a name for the data folder it was given, or for a build with an id of its
/// own. `None` for Scrappy itself.
pub fn own() -> Option<String> {
    let mut hash = DefaultHasher::new();
    match asked() {
        Some(folder) => folder.hash(&mut hash),
        None if option_env!("SCRAPPY_TEST_ID").is_some() => ID.hash(&mut hash),
        None => return None,
    }
    Some(format!("t{:x}", hash.finish()))
}

/// Names the one copy that may run at a time: one for each data folder, so a test runs beside the user's own.
pub fn instance() -> String {
    own().map_or_else(|| ID.into(), |own| format!("{ID}.{own}"))
}

/// Whether the system started this run, at sign-in. A start after an update passes the same arguments on, but the user
/// asked for that one: Rune names the run before it in this variable.
pub fn at_sign_in() -> bool {
    has(MINIMIZED) && env::var_os(RELAUNCHED).is_none()
}

/// Whether these arguments ask the running copy to quit.
pub fn asks_to_quit(args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> bool {
    args.into_iter().any(|arg| arg.as_ref() == QUIT)
}

/// The arguments meant for Rune (`--scene`, `--snap`…): all but the app's own.
pub fn others() -> Vec<String> {
    let mut args = env::args().skip(1);
    let mut others = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            DATA_DIR => _ = args.next(),
            MINIMIZED | QUIT => {}
            _ => others.push(arg),
        }
    }
    others
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn the_folders_are_the_ones_1_0_3_used() {
        let folders = folders();
        assert!(folders.config.ends_with("Roaming/com.nyaridev.scrappy"), "{folders:?}");
        assert_eq!(folders.config, folders.data);
        assert!(folders.logs.ends_with("Local/com.nyaridev.scrappy/logs"), "{folders:?}");
    }

    #[test]
    fn only_quit_asks_to_quit() {
        assert!(asks_to_quit(["scrappy", "--quit"]));
        assert!(!asks_to_quit(["scrappy", "--minimized"]));
    }
}

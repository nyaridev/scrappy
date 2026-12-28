//! Nsfw: library files that are NSFW, in the window (ADR-0046): which are covered, and the menu entry that says a file is
//! one, or isn't.

// ── Imports ───────────────────────────────
use iro_ui::{MenuAction, MenuEntry, icons};
use scrappy_core::library::{self, NsfwShow};

use crate::app::{self, App};
use crate::pictures::Source;

// ── Constants ─────────────────────────────
pub const IS: &str = "Mark as NSFW";
pub const IS_NOT: &str = "Mark as not NSFW";

// ── Public API ────────────────────────────
/// Whether a file that's `nsfw` shows blurred.
pub fn covered(s: &App, nsfw: bool) -> bool {
    nsfw && s.settings.preferences.nsfw.show == NsfwShow::Blur
}

/// The picture of the library file at `path`: blurred when it's covered.
pub fn picture(s: &App, path: &str, nsfw: bool) -> Source {
    if covered(s, nsfw) { Source::Blurred(path.into()) } else { Source::File(path.into()) }
}

/// The menu entry for a file; none when it would change nothing that shows.
pub fn entry(s: &App, nsfw: bool) -> Option<MenuEntry> {
    let action =
        if nsfw { MenuAction::new(IS_NOT).icon(&icons::EYE) } else { MenuAction::new(IS).icon(&icons::EYE_OFF) };
    (s.settings.preferences.nsfw.show != NsfwShow::Show).then_some(MenuEntry::Action(action))
}

/// Keeps what the user says of the file at `path`.
pub fn mark(s: &App, path: &str, nsfw: bool) {
    let path = path.to_string();
    s.backend.run(
        move |services| library::mark_nsfw(&services.library()?, &path, nsfw),
        |s, kept, tx| match kept {
            Ok(()) => app::library_changed(s, tx),
            Err(why) => s.fail("Couldn't mark it", why, tx),
        },
    );
}

/// The library or the tools changed: there may be files to check.
pub fn check(s: &App) {
    s.backend.run(|services| services.nsfw.wake(), |_, (), _| {});
}

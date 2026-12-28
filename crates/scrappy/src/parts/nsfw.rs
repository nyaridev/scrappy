//! Nsfw: library files that are NSFW, in the window (ADR-0046): which are covered, and the menu entry that says a file is
//! one, or isn't.

// ── Imports ───────────────────────────────
use iro_ui::rune::Tx;
use iro_ui::{MenuAction, MenuEntry, icons};
use scrappy_core::library::{self, NsfwShow};

use crate::app::App;
use crate::pictures::{Picture, Source};
use crate::{gallery, home};

// ── Constants ─────────────────────────────
pub const IS: &str = "Mark as NSFW";
pub const IS_NOT: &str = "Mark as not NSFW";

// ── Private helpers ───────────────────────
/// The user's word is kept: the pages say the same, without reading the library again.
fn marked(s: &mut App, path: &str, nsfw: bool, tx: &mut Tx) {
    // Its tile stays or goes: hidden files aren't in a list.
    let hides = nsfw && s.settings.preferences.nsfw.show == NsfwShow::Hide;
    home::mark(s, path, nsfw, hides);
    gallery::mark(s, path, nsfw, hides);
    tx.animated();
}

// ── Public API ────────────────────────────
/// Whether a file that's `nsfw` shows blurred.
pub fn covered(s: &App, nsfw: bool) -> bool {
    nsfw && s.settings.preferences.nsfw.show == NsfwShow::Blur
}

/// The picture of the library file at `path`: blurred when it's covered.
pub fn picture(s: &App, path: &str, nsfw: bool) -> Source {
    if covered(s, nsfw) { Source::Blurred(path.into()) } else { Source::File(path.into()) }
}

/// The picture that shows of it now: the one it had, until the one it should have is there.
pub fn shown(s: &App, path: &str, nsfw: bool) -> Source {
    let wanted = picture(s, path, nsfw);
    let loads = matches!(s.pictures.get(wanted.clone()), Picture::Loading);
    wanted.other().filter(|other| loads && s.pictures.there(other).is_some()).unwrap_or(wanted)
}

/// The menu entry for a file; none when it would change nothing that shows.
pub fn entry(s: &App, nsfw: bool) -> Option<MenuEntry> {
    let action =
        if nsfw { MenuAction::new(IS_NOT).icon(&icons::EYE) } else { MenuAction::new(IS).icon(&icons::EYE_OFF) };
    (s.settings.preferences.nsfw.show != NsfwShow::Show).then_some(MenuEntry::Action(action))
}

/// Keeps what the user says of the file at `path`.
pub fn mark(s: &mut App, path: &str, nsfw: bool, tx: &mut Tx) {
    if !s.backend.is_live() {
        return marked(s, path, nsfw, tx);
    }
    let (path, own) = (path.to_string(), path.to_string());
    s.backend.run(
        move |services| library::mark_nsfw(&services.library()?, &path, nsfw),
        move |s, kept, tx| match kept {
            Ok(()) => marked(s, &own, nsfw, tx),
            Err(why) => s.fail("Couldn't mark it", why, tx),
        },
    );
}

/// The library or the tools changed: there may be files to check.
pub fn check(s: &App) {
    s.backend.run(|services| services.nsfw.wake(), |_, (), _| {});
}

#[cfg(test)]
mod tests;

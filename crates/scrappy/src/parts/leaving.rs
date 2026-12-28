//! Leaving: files that go from a page because they're NSFW and those are hidden. Their tiles fade where they are; only
//! then does the page show its new list.

// ── Imports ───────────────────────────────
use std::collections::HashSet;

use iro_ui::rune::Tx;

use crate::wake::Wake;

// ── Constants ─────────────────────────────
/// How long the old list stays, in seconds: a little longer than the look's longest fade.
const FADES: f64 = 0.25;

// ── Types ─────────────────────────────────
/// The list a page changes to, once the files that aren't in it have faded.
pub struct Leaving<T> {
    gone: HashSet<String>,
    next: T,
    until: f64,
}

// ── Public API ────────────────────────────
/// The paths of `old` that `new` no longer has.
pub fn gone<'a>(old: impl Iterator<Item = &'a str>, new: impl Iterator<Item = &'a str>) -> HashSet<String> {
    let new: HashSet<&str> = new.collect();
    old.filter(|path| !new.contains(path)).map(Into::into).collect()
}

impl<T> Leaving<T> {
    /// Lets the files at `gone` fade, before `next` takes the list's place.
    pub fn new(gone: HashSet<String>, next: T, tx: &mut Tx) -> Leaving<T> {
        tx.animated();
        Leaving { gone, next, until: tx.clock() + FADES }
    }

    pub fn has(&self, path: &str) -> bool {
        self.gone.contains(path)
    }
}

/// The new list, once it's time for it.
pub fn next<T>(leaving: &mut Option<Leaving<T>>, wake: Wake, now: f64, tx: &mut Tx) -> Option<T> {
    let left = leaving.as_ref()?.until - now;
    if left > 0.0 {
        wake.after(tx, left);
        return None;
    }
    leaving.take().map(|leaving| leaving.next)
}

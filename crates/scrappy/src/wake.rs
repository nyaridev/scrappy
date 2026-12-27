//! Wake: the times the app asks to be polled again, one for each thing that waits. Asking again moves that one; a plain
//! `Tx::wake_after` would add another at every poll meanwhile, and the polls would multiply.

// ── Imports ───────────────────────────────
use std::time::Duration;

use iro_ui::rune::{Tx, WakeKey};
use scrappy_core::jobs::JobId;

// ── Types ─────────────────────────────────
#[derive(Clone, Copy)]
pub enum Wake {
    Downloads,
    Duplicates,
    Folder,
    Gallery,
    Home,
    Pictures,
    Player,
    Scrape,
    Snapped,
    Sound,
    /// What a running job says of itself.
    Report(JobId),
}

// ── Public API ────────────────────────────
impl Wake {
    /// Polls again in `seconds`.
    pub fn after(self, tx: &mut Tx, seconds: f64) {
        let key = match self {
            Wake::Downloads => 0,
            Wake::Duplicates => 1,
            Wake::Folder => 2,
            Wake::Gallery => 3,
            Wake::Home => 4,
            Wake::Pictures => 5,
            Wake::Player => 6,
            Wake::Scrape => 7,
            Wake::Snapped => 8,
            Wake::Sound => 9,
            Wake::Report(id) => 100 + u64::from(id),
        };
        tx.wake_after_key(WakeKey::new(key), Duration::from_secs_f64(seconds));
    }
}

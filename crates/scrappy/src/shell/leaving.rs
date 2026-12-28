//! Leaving: quitting stops what's running for good, so Scrappy asks a person first. A script (`--quit`), an update and the
//! system signing out are never held up. However it quits, its jobs get a moment to stop and clean up after themselves.

// ── Imports ───────────────────────────────
use std::time::Duration;

use iro_ui::Variant;
use iro_ui::rune::{El, QuitCleanup, QuitReason, QuitResponse, Tx};
use iro_ui::style::Look;

use super::{Confirm, curtain};
use crate::app::{self, App};
use crate::{duplicates, grab, hunt, scrape, settings, tools};

// ── Constants ─────────────────────────────
/// How long jobs may take to stop. An update's installer waits for Scrappy much longer than this.
pub const PATIENCE: Duration = Duration::from_secs(5);

// ── Private helpers ───────────────────────
/// What's lost by quitting now, in words; none when nothing is.
fn work(s: &App) -> Option<String> {
    let downloads = match s.downloads.busy() {
        0 => None,
        1 => Some("1 download".into()),
        n => Some(format!("{n} downloads")),
    };
    let others = [
        (grab::busy(s), "a page scan"),
        (scrape::busy(s), "a scrape"),
        (hunt::running(s), "a hunt"),
        (duplicates::busy(s), "a duplicate scan"),
        (settings::moving(s), "the library's move"),
        (tools::installing(s), "a tool's download"),
    ];
    let others = others.into_iter().filter(|(runs, _)| *runs).map(|(_, name)| name.to_string());
    let all: Vec<String> = downloads.into_iter().chain(others).collect();
    (!all.is_empty()).then(|| all.join(", "))
}

fn stay(s: &mut App, tx: &mut Tx) {
    s.leaving = false;
    tx.cancel_quit();
}

fn go(s: &mut App, tx: &mut Tx) {
    s.leaving = false;
    curtain::go(s, tx);
}

// ── Public API ────────────────────────────
/// Asks whether to quit when that would lose something; false when it can quit at once.
pub fn asks(s: &mut App) -> bool {
    s.leaving = work(s).is_some();
    if s.leaving {
        // The question needs the window, which may be in the tray.
        app::open(s);
    }
    s.leaving
}

/// The system asks the app to quit: ⌘Q and the Dock on macOS, or signing out.
pub fn requested(s: &mut App, reason: QuitReason, _: &mut Tx) -> QuitResponse {
    if reason == QuitReason::User && asks(s) { QuitResponse::Defer } else { QuitResponse::Quit }
}

/// The app is quitting: `cleanup` holds it until every job has stopped, for `PATIENCE` at most.
pub fn clean_up(s: &mut App, cleanup: QuitCleanup, _: &mut Tx) {
    s.backend.ask(
        |services| async move {
            services.jobs.stop_all().await;
            cleanup.finish();
        },
        |_, (), _| {},
    );
}

/// Drops the question once what it was about has ended by itself.
pub fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let over = s.leaving && work(s).is_none();
    if over {
        stay(s, tx);
    }
    over
}

/// Draws the question while it's open.
pub fn view(s: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(work) = work(s).filter(|_| s.leaving) else { return };
    let question = Confirm {
        key: "leaving",
        title: "Quit Scrappy?".into(),
        description: format!("Still running: {work}. Quitting stops this, and it doesn't go on next time."),
        confirm: "Stop and quit",
        variant: Variant::Danger,
        busy: false,
    };
    question.build(look, layer, stay, go);
}

#[cfg(test)]
mod tests {
    use iro_ui::rune::{CloseResponse, Env, Runtime};

    use super::*;
    use crate::{fake, shell};

    /// `fake::app` has downloads that run.
    fn window(s: App) -> Runtime<App> {
        let mut rt = Runtime::new(s, shell::view, (1200.0, 780.0), Env::new(false, 1.0));
        rt.frame(0.0);
        rt
    }

    fn idle() -> App {
        let mut s = fake::app();
        s.downloads.entries.clear();
        s
    }

    #[test]
    fn quitting_asks_only_while_something_runs() {
        let mut rt = window(fake::app());
        rt.update(curtain::quit);
        assert!(rt.state.leaving);
        rt.frame(0.1);
        rt.click_by_role("button", "Cancel");
        assert!(!rt.state.leaving);

        let mut rt = window(idle());
        rt.update(curtain::quit);
        assert!(!rt.state.leaving);
    }

    #[test]
    fn the_question_goes_when_the_work_has_ended() {
        let mut rt = window(fake::app());
        rt.update(curtain::quit);
        rt.update(|s, tx| assert!(!poll(s, tx)));
        rt.update(|s, tx| {
            s.downloads.entries.clear();
            assert!(poll(s, tx));
        });
        assert!(!rt.state.leaving);
    }

    #[test]
    fn closing_asks_only_when_it_ends_the_app() {
        let mut rt = window(fake::app());
        rt.update(|s, tx| _ = curtain::asked(s, tx));
        assert!(!rt.state.leaving, "it goes on in the tray");

        let mut s = fake::app();
        s.settings.preferences.close_to_tray = false;
        let mut rt = window(s);
        rt.update(|s, tx| assert_eq!(curtain::asked(s, tx), CloseResponse::Defer));
        assert!(rt.state.leaving);
    }

    #[test]
    fn signing_out_and_updates_are_never_held_up() {
        let mut rt = window(fake::app());
        rt.update(|s, tx| {
            for reason in [QuitReason::SessionEnd, QuitReason::Update, QuitReason::Unknown] {
                assert_eq!(requested(s, reason, tx), QuitResponse::Quit);
            }
            assert_eq!(requested(s, QuitReason::User, tx), QuitResponse::Defer);
        });
    }
}

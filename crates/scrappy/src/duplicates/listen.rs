//! Listen: plays one of a recording's copies in the finder, so they can be told apart before any goes. One plays at a
//! time, as loud as the viewer's player; it pauses when the page no longer shows.

// ── Imports ───────────────────────────────
use iro_ui::rune::Tx;
use scrappy_core::library::MediaView;
use scrappy_core::media::Remake;
use tokio::sync::oneshot;

use crate::app::App;
use crate::viewer::{self, Playing};

// ── Types ─────────────────────────────────
pub struct Listening {
    path: String,
    shows: Shows,
    /// Where the slider was dragged to, done at the next poll: it says so without the time.
    seek_to: Option<f64>,
}

enum Shows {
    /// Dropped, it stops what's being loaded.
    Loading {
        _stop: oneshot::Sender<()>,
    },
    Playing(Box<Playing>),
    Failed,
}

// ── Private helpers ───────────────────────
/// Reads the file, or with `how` makes a copy of it to play.
fn load(s: &mut App, path: String, how: Option<Remake>) {
    end(s);
    let (stop, stopped) = oneshot::channel::<()>();
    let Some(page) = &mut s.duplicates else { return };
    page.listening = Some(Listening { path: path.clone(), shows: Shows::Loading { _stop: stop }, seek_to: None });
    let own = path.clone();
    s.backend.ask(
        move |services| async move {
            tokio::select! {
                file = viewer::located(&services, &path, MediaView::Audio, how) => Some(file),
                _ = stopped => None,
            }
        },
        move |s, file, tx| {
            let Some(file) = file else { return };
            let (level, now) = (&s.settings.player, tx.clock());
            let listening = s.duplicates.as_mut().and_then(|page| page.listening.as_mut());
            let Some(copy) = listening.filter(|copy| copy.path == own) else { return };
            match file {
                Ok((file, made)) => {
                    let playing = Playing::start(&s.backend, (file, made), true, how, level, 1.0, now);
                    copy.shows = Shows::Playing(Box::new(playing));
                }
                Err(_) => cant(s, own, how),
            }
        },
    );
}

/// It didn't work: tries the next way, or says so.
fn cant(s: &mut App, path: String, how: Option<Remake>) {
    if let Some(how) = viewer::next(how, MediaView::Audio) {
        return load(s, path, Some(how));
    }
    end(s);
    if let Some(page) = &mut s.duplicates {
        page.listening = Some(Listening { path, shows: Shows::Failed, seek_to: None });
    }
}

// ── Public API ────────────────────────────
impl Listening {
    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn playing(&self) -> Option<&Playing> {
        match &self.shows {
            Shows::Playing(playing) => Some(playing),
            _ => None,
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self.shows, Shows::Loading { .. })
    }

    pub fn failed(&self) -> bool {
        matches!(self.shows, Shows::Failed)
    }

    /// One that never plays, in the middle of its file.
    #[cfg(any(test, debug_assertions))]
    pub fn pretend(path: &str) -> Listening {
        Listening { path: path.into(), shows: Shows::Playing(Box::new(Playing::pretend(true))), seek_to: None }
    }
}

/// Plays the copy at `path` in place of another, or pauses it and goes on.
pub fn toggle(s: &mut App, path: &str) {
    viewer::pause(s);
    let listening = s.duplicates.as_mut().and_then(|page| page.listening.as_mut());
    match listening.filter(|copy| copy.path == path).map(|copy| &mut copy.shows) {
        Some(Shows::Playing(playing)) => playing.toggle(),
        Some(Shows::Loading { .. }) => end(s),
        _ => load(s, path.into(), None),
    }
}

pub fn seek(s: &mut App, to: f64) {
    if let Some(copy) = s.duplicates.as_mut().and_then(|page| page.listening.as_mut()) {
        copy.seek_to = Some(to);
    }
}

/// Stops what plays and lets go of its file.
pub fn end(s: &mut App) {
    let copy = s.duplicates.as_mut().and_then(|page| page.listening.take());
    if let Some(Listening { shows: Shows::Playing(playing), .. }) = copy {
        playing.end(&s.backend);
    }
}

/// What plays pauses: the window closed, as nothing is left to stop it with.
pub fn pause(s: &mut App) {
    let listening = s.duplicates.as_mut().and_then(|page| page.listening.as_mut());
    if let Some(Listening { shows: Shows::Playing(playing), .. }) = listening {
        playing.pause();
    }
}

/// Moves what plays on; says whether the page changed.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let (view, live) = (s.view, s.backend.is_live());
    let Some(page) = s.duplicates.as_mut().filter(|_| live) else { return false };
    let shown = page.from == view;
    let Some(copy) = &mut page.listening else { return false };
    let Shows::Playing(playing) = &mut copy.shows else { return false };
    if !shown {
        playing.pause();
    }
    if let Some(to) = copy.seek_to.take() {
        playing.drag(to, now);
    }
    let Some(changed) = playing.advance(now, tx) else {
        let (path, how) = (copy.path.clone(), playing.how);
        cant(s, path, how);
        return true;
    };
    shown && changed
}

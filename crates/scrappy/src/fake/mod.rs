//! Fake: the window on made-up data, for pictures (`--scene`) and tests. Nothing here reads or writes the disk.

mod made_up;

// ── Imports ───────────────────────────────
use scrappy_core::library::LibraryStatus;
use scrappy_core::settings::{Settings, Theme};

use crate::app::{App, Frame, Scene, View};
use crate::backend::Backend;
use crate::download;
use crate::shell::curtain;

pub use made_up::{channel, downloads, many_downloads, playlist, profile, video};

// ── Constants ─────────────────────────────
pub const SCENES: &[Scene] = &[
    ("home", |s| *s = app()),
    ("dark", |s| *s = dark(app())),
    // The window on its way open, and on its way out.
    ("opening", |s| {
        *s = dark(app());
        s.curtain = curtain::State::away();
    }),
    ("closing", |s| {
        *s = dark(app());
        s.window_act = Some(curtain::close);
    }),
    ("loading", |s| s.library = None),
    ("native", |s| *s = App { frame: Frame::Native, ..app() }),
    ("mac", |s| *s = App { frame: Frame::Overlay, ..app() }),
    ("liquid", |s| {
        *s = dark(app());
        s.settings.look.liquid = true;
    }),
    ("window-menu", |s| {
        *s = app();
        s.window_menu = Some((640.0, 24.0));
    }),
    ("window-menu-dark", |s| {
        *s = dark(app());
        s.window_menu = Some((640.0, 24.0));
    }),
    ("home-empty", |s| {
        *s = app();
        s.home.stats.as_mut().expect("the numbers").files = 0;
    }),
    ("download", |s| *s = checked(video(), false)),
    ("download-start", |s| *s = App { view: View::Download, ..app() }),
    ("download-dark", |s| *s = dark(checked(channel(), false))),
    ("download-channel", |s| *s = checked(channel(), true)),
    ("download-playlist", |s| *s = checked(playlist(), false)),
    ("download-profile", |s| *s = checked(profile(), false)),
    ("picker", |s| {
        *s = checked(channel(), false);
        download::pretend_picker(s);
    }),
    ("picker-dark", |s| {
        *s = dark(checked(playlist(), false));
        download::pretend_picker(s);
    }),
    ("downloads", |s| *s = App { view: View::Downloads, ..app() }),
    ("downloads-dark", |s| *s = dark(App { view: View::Downloads, ..app() })),
    ("downloads-many", |s| {
        *s = App { view: View::Downloads, ..app() };
        s.downloads.entries = many_downloads(1200);
    }),
    ("downloads-none", |s| {
        *s = App { view: View::Downloads, ..app() };
        s.downloads.entries.clear();
    }),
    ("settings", |s| *s = App { view: View::Settings, ..app() }),
];

// ── Private helpers ───────────────────────
fn dark(mut s: App) -> App {
    s.settings.look.theme = Theme::Dark;
    s
}

/// The Download page with a checked link.
fn checked(probe: scrappy_core::media::Probe, listing: bool) -> App {
    let mut s = App { view: View::Download, ..app() };
    download::pretend(&mut s, probe, listing);
    s
}

// ── Public API ────────────────────────────
/// The window with a library.
pub fn app() -> App {
    let mut settings = Settings::default();
    settings.look.theme = Theme::Light;
    settings.library_root = Some("C:/path/to/Scrappy".into());
    let mut s = App::new(Backend::default(), settings, Frame::Custom);
    s.library = Some(LibraryStatus::Ready { root: "C:/path/to/Scrappy".into() });
    (s.home.stats, s.home.recent) = (Some(made_up::stats()), made_up::recent());
    s.downloads.entries = downloads();
    made_up::progress().into_iter().for_each(|progress| s.reports.pretend(progress));
    s
}

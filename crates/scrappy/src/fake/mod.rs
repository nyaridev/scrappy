//! Fake: the window on made-up data, for pictures (`--scene`) and tests. Nothing here reads or writes the disk.

// ── Imports ───────────────────────────────
use scrappy_core::library::LibraryStatus;
use scrappy_core::settings::{Settings, Theme};

use crate::app::{App, Frame, Scene, View};
use crate::backend::Backend;
use crate::shell::curtain;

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
    ("settings", |s| *s = App { view: View::Settings, ..app() }),
];

// ── Private helpers ───────────────────────
fn dark(mut s: App) -> App {
    s.settings.look.theme = Theme::Dark;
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
    s
}

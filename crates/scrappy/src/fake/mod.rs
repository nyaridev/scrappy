//! Fake: the window on made-up data, for pictures (`--scene`) and tests. Nothing here reads or writes the disk.

mod made_up;

// ── Imports ───────────────────────────────
use scrappy_core::library::{LibraryStatus, MediaView};
use scrappy_core::settings::{Settings, Theme};

use crate::app::{App, Frame, Scene, View};
use crate::backend::Backend;
use crate::shell::curtain;
use crate::{download, grab, hunt, scrape};

pub use made_up::{
    channel, downloads, duplicates, gallery, hunt_status, many_downloads, packs, page, playlist, profile, video,
};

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
    ("grab", |s| *s = grabbed(48, false)),
    ("grab-picked", |s| {
        *s = grabbed(48, false);
        s.grab.list.pretend_picks(false);
    }),
    ("grab-list", |s| {
        *s = grabbed(48, false);
        s.grab.list.pretend_picks(true);
    }),
    ("grab-start", |s| *s = App { view: View::Grab, ..app() }),
    ("grab-scanning", |s| *s = grabbed(48, true)),
    ("grab-dark", |s| *s = dark(grabbed(48, false))),
    ("grab-many", |s| *s = grabbed(5000, false)),
    ("grab-none", |s| *s = grabbed(0, false)),
    ("scrape", |s| *s = scraped(true)),
    ("scrape-start", |s| *s = App { view: View::Scrape, ..app() }),
    ("scrape-dark", |s| *s = dark(scraped(false))),
    ("hunt", |s| *s = hunted(Some(hunt_status()))),
    ("hunt-start", |s| *s = hunted(None)),
    ("hunt-dark", |s| *s = dark(hunted(Some(hunt_status())))),
    ("packs", |s| {
        *s = hunted(None);
        hunt::pretend_editor(s);
    }),
    ("gallery", |s| *s = library(400)),
    ("gallery-dark", |s| *s = dark(library(400))),
    ("gallery-folder", |s| {
        *s = library(400);
        crate::gallery::pretend_folder(s, "Videos/example/Workshop");
    }),
    ("gallery-many", |s| *s = library(50_000)),
    ("gallery-none", |s| *s = library(0)),
    ("gallery-delete", |s| {
        *s = library(40);
        crate::gallery::pretend_delete(s, "Videos/example");
    }),
    ("picture", |s| viewed(s, MediaView::Picture)),
    ("video", |s| viewed(s, MediaView::Video)),
    ("video-dark", |s| {
        viewed(s, MediaView::Video);
        s.settings.look.theme = Theme::Dark;
    }),
    ("audio", |s| viewed(s, MediaView::Audio)),
    ("viewer-failed", |s| {
        *s = library(400);
        crate::viewer::pretend_failed(s);
    }),
    ("duplicates", |s| {
        *s = library(40);
        crate::duplicates::pretend(s, duplicates());
    }),
    ("duplicates-dark", |s| {
        *s = dark(library(40));
        crate::duplicates::pretend(s, duplicates());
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

/// The Grab page with a scanned page.
fn grabbed(finds: u32, scanning: bool) -> App {
    let mut s = App { view: View::Grab, ..app() };
    grab::pretend(&mut s, page(finds), scanning);
    s
}

fn scraped(done: bool) -> App {
    let mut s = App { view: View::Scrape, ..app() };
    scrape::pretend(&mut s, page(48), done);
    s
}

fn hunted(status: Option<scrappy_core::hunt::HuntStatus>) -> App {
    let mut s = App { view: View::Hunt, ..app() };
    let open = status.is_none();
    hunt::pretend(&mut s, packs(), status, false);
    if open {
        hunt::pretend_open(&mut s);
    }
    s
}

/// The Gallery with `count` files.
fn library(count: u32) -> App {
    let mut s = App { view: View::Gallery, ..app() };
    let (items, folders) = gallery(count);
    crate::gallery::pretend(&mut s, items, folders);
    s
}

/// The viewer on one of its files.
fn viewed(s: &mut App, view: MediaView) {
    *s = library(400);
    crate::viewer::pretend(s, view);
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

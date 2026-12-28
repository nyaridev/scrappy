//! Fake: the window on made-up data, for pictures (`--scene`) and tests. Nothing here reads or writes the disk.

mod made_up;

// ── Imports ───────────────────────────────
use scrappy_core::app::UpdateStep;
use scrappy_core::jobs::{JobPhase, JobProgress};
use scrappy_core::library::{FolderCheck, LibraryStatus, MediaView, NsfwShow};
use scrappy_core::settings::{Settings, Theme};
use scrappy_core::tools::Tool;

use crate::app::{App, Frame, Scene, View};
use crate::backend::Backend;
use crate::parts::folder;
use crate::shell::curtain;
use crate::{download, grab, hunt, scrape, tools};

pub use made_up::{
    channel, downloads, duplicates, folder_check, gallery, hunt_status, many_downloads, packs, page, playlist, profile,
    some_tools, sound_duplicates, update_status, video,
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
    ("leaving", |s| *s = App { leaving: true, ..app() }),
    ("leaving-dark", |s| *s = App { leaving: true, ..dark(app()) }),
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
        s.downloads.entries.clear();
    }),
    ("home-quiet", |s| {
        *s = app();
        s.downloads.entries.clear();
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
    ("gallery-tag", |s| {
        *s = library(400);
        crate::gallery::pretend_tag(s, "cooking");
    }),
    ("gallery-shown", |s| {
        *s = library(400);
        s.settings.preferences.nsfw.show = NsfwShow::Show;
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
    ("duplicates-audio", |s| {
        *s = library(40);
        crate::duplicates::pretend(s, sound_duplicates());
        crate::duplicates::pretend_playing(s);
    }),
    ("duplicates-audio-dark", |s| {
        *s = dark(library(40));
        crate::duplicates::pretend(s, sound_duplicates());
        crate::duplicates::pretend_playing(s);
    }),
    ("settings", |s| {
        *s = settings("Library");
        s.nsfw_left = 1240;
    }),
    ("settings-downloads", |s| {
        *s = settings("Downloads");
        s.settings.preferences.media.subtitles = true;
    }),
    ("settings-tools", |s| *s = settings("Tools")),
    ("settings-browser", |s| *s = settings("Browser")),
    ("settings-views", |s| *s = settings("Views")),
    ("settings-app", |s| *s = settings("App")),
    ("settings-dark", |s| *s = dark(settings("App"))),
    ("library-move", |s| {
        *s = settings("Library");
        s.folder = folder::State::pretend("C:/path/to/new", Ok(folder_check(true)));
        crate::settings::pretend_move(s, true);
        s.reports.pretend(JobProgress {
            id: 1,
            phase: JobPhase::Download,
            done: 3_400_000_000,
            total: Some(9_100_000_000),
            speed: None,
            eta: None,
            message: None,
        });
    }),
    ("library-switch", |s| {
        *s = settings("Library");
        s.folder = folder::State::pretend("C:/path/to/media", Ok(folder_check(false)));
        crate::settings::pretend_move(s, false);
    }),
    ("setup", |s| *s = unset()),
    ("setup-dark", |s| *s = dark(unset())),
    ("setup-missing", |s| {
        *s = app();
        s.library = Some(LibraryStatus::Missing { root: "D:/Scrappy".into() });
    }),
    ("setup-asking", |s| {
        *s = unset();
        crate::setup::pretend(s, true, Ok(folder_check(false)));
    }),
    ("setup-asking-dark", |s| {
        *s = dark(unset());
        let long = "C:\\path\\to\\a-folder-with-a-long-name\\and-another-one-inside-it\\My library".into();
        crate::setup::pretend(s, true, Ok(FolderCheck { path: long, ..folder_check(true) }));
    }),
    ("setup-no-library", |s| {
        *s = unset();
        crate::setup::pretend(s, false, Ok(folder_check(true)));
    }),
    ("setup-is-library", |s| {
        *s = unset();
        crate::setup::pretend(s, true, Ok(FolderCheck { library: true, ..folder_check(false) }));
    }),
    ("setup-opening", |s| {
        *s = unset();
        crate::setup::pretend(s, false, Ok(FolderCheck { library: true, ..folder_check(false) }));
    }),
    ("setup-refused", |s| {
        *s = unset();
        crate::setup::pretend(s, true, Ok(FolderCheck { writable: false, ..folder_check(false) }));
    }),
    ("setup-tools", |s| {
        *s = app();
        tools::pretend(s, some_tools(true), Vec::new());
    }),
    ("setup-tools-dark", |s| {
        *s = dark(app());
        tools::pretend(s, some_tools(true), Vec::new());
    }),
    ("setup-tools-running", |s| {
        *s = app();
        let mut rows = some_tools(true);
        rows[0].job = Some(1);
        rows[3].job = Some(2);
        tools::pretend(s, rows, Vec::new());
        s.reports.pretend(JobProgress {
            id: 1,
            phase: JobPhase::Download,
            done: 7_000_000,
            total: Some(18_000_000),
            speed: None,
            eta: None,
            message: None,
        });
    }),
    ("setup-tools-failed", |s| {
        *s = app();
        let failed = (Tool::Deno, "Couldn't reach github.com.".into());
        tools::pretend(s, some_tools(true), vec![failed]);
    }),
    ("update", |s| {
        *s = app();
        s.update.status = update_status(None);
    }),
    ("update-running", |s| {
        *s = dark(app());
        s.update.status = update_status(Some(UpdateStep::Downloading));
    }),
];

// ── Private helpers ───────────────────────
fn dark(mut s: App) -> App {
    s.settings.look.theme = Theme::Dark;
    s
}

/// The first start: no library yet.
fn unset() -> App {
    App { library: Some(LibraryStatus::NotSet), ..app() }
}

/// Settings on one of its tabs.
fn settings(tab: &str) -> App {
    let mut s = app();
    s.update.status = update_status(None);
    s.update.status.latest = None;
    tools::pretend(&mut s, some_tools(false), Vec::new());
    crate::settings::pretend(&mut s, tab);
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

/// The key of what has the keyboard's focus.
#[cfg(test)]
pub fn focused(rt: &mut iro_ui::rune::Runtime<App>) -> Option<String> {
    let mut key = None;
    rt.update(|_, tx| key = tx.focused().map(str::to_string));
    key
}

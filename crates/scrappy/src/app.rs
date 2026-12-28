//! App: what the window shows, and what happens to it from outside: the start, the system, a second start, a change in
//! the library folder.

// ── Imports ───────────────────────────────
use std::cell::Cell;
use std::rc::Rc;

use iro_ui::rune::{LaunchArgs, Tx};
use iro_ui::{Toast, ToastTone, Toasts};
use scrappy_core::library::{self, LibraryStatus};
use scrappy_core::settings::{Settings, Theme};

use crate::backend::Backend;
use crate::parts::room::Room;
use crate::parts::{fields, folder, menu, nsfw, typed};
use crate::pictures::Pictures;
use crate::shell::{curtain, leaving, page, text_menu};
use crate::system::{edge, start};
use crate::{
    config, download, downloads, duplicates, gallery, grab, home, hunt, pictures, preferences, reports, scrape,
    settings, setup, tools, update, viewer,
};

// ── Types ─────────────────────────────────
/// How the window is framed: `Custom` draws its own title bar, `Overlay` has macOS's buttons over the header,
/// `Native` has the system's title bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    Custom,
    Overlay,
    Native,
}

/// The pages the header switches between.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum View {
    #[default]
    Home,
    Download,
    Grab,
    Scrape,
    Hunt,
    Gallery,
    Downloads,
    Settings,
}

/// What the tray's menu and a second start can ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Open,
    Show(View),
    Quit,
}

/// A named state of the window, for a picture.
pub type Scene = (&'static str, fn(&mut App));

/// Everything the window shows.
pub struct App {
    pub backend: Backend,
    pub settings: Settings,
    /// Changed settings still on their way to the disk.
    pub saving: u32,
    /// The frame the window got at start; a changed setting applies at the next one.
    pub frame: Frame,
    /// The window is snapped to a part of the screen.
    pub snapped: bool,
    pub view: View,
    /// `None` until it's read.
    pub library: Option<LibraryStatus>,
    pub reports: reports::State,
    pub downloads: downloads::State,
    pub pictures: Pictures,
    pub home: home::State,
    pub download: download::State,
    pub grab: grab::State,
    pub scrape: scrape::State,
    pub hunt: hunt::State,
    pub gallery: gallery::State,
    /// Files the NSFW check still has to look at.
    pub nsfw_left: usize,
    /// The duplicate finder, while it's open.
    pub duplicates: Option<duplicates::State>,
    /// The Gallery file shown large.
    pub viewer: Option<viewer::State>,
    pub fields: fields::State,
    pub typed: typed::State,
    /// The library folder being typed, on the first-run screen or in Settings.
    pub folder: folder::State,
    pub tools: tools::State,
    pub setup: setup::State,
    pub preferences: settings::State,
    pub update: update::State,
    /// The right-click menu of a tile or a row.
    pub menu: Option<menu::State>,
    /// Where each page is scrolled to, so coming back finds it as it was.
    pub scrolled: page::Scrolled,
    /// The page just changed; it's scrolled at the next poll.
    pub arrived: bool,
    /// Whether the view runs at each step of a resize (`shell::view`).
    pub follows_size: Cell<bool>,
    pub room: Rc<Room>,
    /// The user's clock goes to 24.
    pub clock_24: Cell<bool>,
    /// The theme the system's own parts of the window have; `None` before the first poll.
    pub painted: Option<Theme>,
    pub toasts: Toasts,
    /// Where the header's right-click menu is open.
    pub window_menu: Option<(f32, f32)>,
    /// What was picked there, done at the next poll: the menu can't reach the window.
    pub window_act: Option<fn(&mut App, &mut Tx)>,
    /// How the window opens and closes.
    pub curtain: curtain::State,
    /// The right-click menu of a text field or of selected text.
    pub text_menu: Option<text_menu::State>,
    /// Whether to quit while something runs is being asked.
    pub leaving: bool,
}

// ── Public API ────────────────────────────
impl App {
    pub fn new(backend: Backend, settings: Settings, frame: Frame) -> App {
        App {
            pictures: Pictures::new(backend.clone()),
            backend,
            settings,
            saving: 0,
            frame,
            snapped: false,
            view: View::default(),
            library: None,
            reports: reports::State::default(),
            downloads: downloads::State::default(),
            home: home::State::default(),
            download: download::State::default(),
            grab: grab::State::default(),
            scrape: scrape::State::default(),
            hunt: hunt::State::default(),
            gallery: gallery::State::default(),
            nsfw_left: 0,
            duplicates: None,
            viewer: None,
            fields: fields::State::default(),
            typed: typed::State::default(),
            folder: folder::State::default(),
            tools: tools::State::default(),
            setup: setup::State::default(),
            preferences: settings::State::default(),
            update: update::State::default(),
            menu: None,
            scrolled: page::Scrolled::default(),
            arrived: false,
            follows_size: Cell::new(true),
            room: Rc::default(),
            clock_24: Cell::new(true),
            painted: None,
            toasts: Toasts::default(),
            window_menu: None,
            window_act: None,
            curtain: curtain::State::default(),
            text_menu: None,
            leaving: false,
        }
    }

    /// Reads everything the window opens with.
    pub fn start(&mut self, _: &mut Tx) {
        self.backend.run(
            |services| library::status(services.settings.get().library_root.as_deref()),
            |s, status, _| s.library = Some(status),
        );
        downloads::load(self);
        tools::read(self);
        update::start(self);
        self.backend.run(
            |services| start::restore(&services.settings),
            |s, changed, _| {
                if let Some(settings) = changed {
                    s.settings = settings;
                }
            },
        );
    }

    /// The library is there and the tools' step is over, so the pages can show.
    pub fn ready(&self) -> bool {
        matches!(self.library, Some(LibraryStatus::Ready { .. })) && !setup::tools_due(self)
    }

    /// Says for a moment that something was done.
    pub fn done(&mut self, what: impl Into<String>, tx: &mut Tx) {
        self.toasts.show(Toast::new(what).tone(ToastTone::Success), tx.clock());
    }

    /// Says for a moment that something failed, and why.
    pub fn fail(&mut self, what: impl Into<String>, why: String, tx: &mut Tx) {
        self.toasts.show(Toast::new(what).description(why).tone(ToastTone::Error), tx.clock());
    }
}

/// Opens a page, scrolled as it was left.
pub fn show(s: &mut App, view: View) {
    s.arrived |= s.view != view;
    s.view = view;
    if view == View::Hunt {
        hunt::opened(s);
    }
    if view == View::Settings {
        settings::opened(s);
    }
}

/// Brings the window to the front.
pub fn open(s: &mut App) {
    if let Some(window) = s.backend.window() {
        curtain::stay(s);
        window.open();
    }
}

/// Does what was picked in the tray's menu; all but Quit bring the window to the front.
pub fn pick(s: &mut App, pick: Pick, tx: &mut Tx) {
    if pick == Pick::Quit {
        return curtain::quit(s, tx);
    }
    open(s);
    if let Pick::Show(view) = pick {
        show(s, view);
    }
}

/// Scrappy was started again while it runs.
pub fn started_again(s: &mut App, start: LaunchArgs, tx: &mut Tx) {
    if config::asks_to_quit(start.args) {
        // A script waits for it, so nobody is there to answer a question.
        curtain::go(s, tx);
    } else {
        open(s);
    }
}

/// The extension handed a page over: it opens in Grab.
pub fn handed(s: &mut App, tx: &mut Tx) {
    pick(s, Pick::Show(View::Grab), tx);
    s.backend.run(
        |services| services.inbox.take(),
        |s, page, _| {
            if let Some(page) = page {
                grab::show(s, page);
            }
        },
    );
}

/// The library is somewhere else from now on.
pub fn library_is(s: &mut App, status: LibraryStatus, tx: &mut Tx) {
    s.library = Some(status);
    s.gallery = gallery::State::default();
    s.pictures.forget_files();
    library_changed(s, tx);
    nsfw::check(s);
}

/// Something in the library folder changed.
pub fn library_changed(s: &mut App, _: &mut Tx) {
    s.pictures.try_again();
    home::changed(s);
    gallery::changed(s);
}

/// The NSFW check looked at some files; `left` are still to do.
pub fn checked(s: &mut App, left: usize, tx: &mut Tx) {
    s.nsfw_left = left;
    library_changed(s, tx);
}

/// The window closed, however it was: without "Close to tray" that ends the app.
pub fn closed(s: &mut App, tx: &mut Tx) {
    curtain::closed(s);
    viewer::pause(s);
    duplicates::pause(s);
    if !s.settings.preferences.close_to_tray {
        tx.quit();
    }
}

/// Runs after every event and whenever something's time is up; says whether the window changed.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    preferences::poll(s, tx);
    let acted = s.window_act.take().map(|act| act(s, tx)).is_some();
    text_menu::poll(s, tx);
    menu::poll(s, tx);
    page::poll(s, tx);
    let toasts = s.toasts.poll(now, tx);
    let snapped = std::mem::replace(&mut s.snapped, edge::snapped()) != s.snapped;
    let curtain = curtain::poll(s, now, tx) | leaving::poll(s, tx);
    folder::poll(s, now, tx);
    settings::poll(s);
    setup::poll(s);
    downloads::poll(s, now, tx);
    let recent = home::poll(s, now, tx);
    download::poll(s, now, tx);
    grab::poll(s, now, tx);
    scrape::poll(s, now, tx);
    hunt::poll(s, now, tx);
    let files = gallery::poll(s, now, tx);
    let scan = duplicates::poll(s, now, tx);
    let played = viewer::poll(s, now, tx);
    let pictures = pictures::poll(s, now, tx);
    recent | files | pictures | scan | played | toasts | snapped | curtain | acted
}

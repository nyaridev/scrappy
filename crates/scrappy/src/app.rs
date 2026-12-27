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
use crate::shell::{curtain, page, text_menu};
use crate::system::{edge, start};
use crate::{config, downloads, preferences, reports};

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
    /// Where each page is scrolled to, so coming back finds it as it was.
    pub scrolled: page::Scrolled,
    /// The page just changed; it's scrolled at the next poll.
    pub arrived: bool,
    /// Whether the view runs at each step of a resize (`shell::view`).
    pub follows_size: Cell<bool>,
    /// The window is too narrow for the header's icons.
    pub narrow: Rc<Cell<bool>>,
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
}

// ── Public API ────────────────────────────
impl App {
    pub fn new(backend: Backend, settings: Settings, frame: Frame) -> App {
        App {
            backend,
            settings,
            saving: 0,
            frame,
            snapped: false,
            view: View::default(),
            library: None,
            reports: reports::State::default(),
            downloads: downloads::State::default(),
            scrolled: page::Scrolled::default(),
            arrived: false,
            follows_size: Cell::new(true),
            narrow: Rc::default(),
            painted: None,
            toasts: Toasts::default(),
            window_menu: None,
            window_act: None,
            curtain: curtain::State::default(),
            text_menu: None,
        }
    }

    /// Reads everything the window opens with.
    pub fn start(&mut self, _: &mut Tx) {
        self.backend.run(
            |services| library::status(services.settings.get().library_root.as_deref()),
            |s, status, _| s.library = Some(status),
        );
        downloads::load(self);
        self.backend.run(
            |services| start::restore(&services.settings),
            |s, changed, _| {
                if let Some(settings) = changed {
                    s.settings = settings;
                }
            },
        );
    }

    /// The library is there, so the pages can show.
    pub fn ready(&self) -> bool {
        matches!(self.library, Some(LibraryStatus::Ready { .. }))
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
}

/// Does what was picked in the tray's menu; all but Quit bring the window to the front.
pub fn pick(s: &mut App, pick: Pick, tx: &mut Tx) {
    if pick == Pick::Quit {
        return curtain::quit(s, tx);
    }
    if let Some(window) = s.backend.window() {
        curtain::stay(s);
        window.open();
    }
    if let Pick::Show(view) = pick {
        show(s, view);
    }
}

/// Scrappy was started again while it runs.
pub fn started_again(s: &mut App, start: LaunchArgs, tx: &mut Tx) {
    pick(s, if config::asks_to_quit(start.args) { Pick::Quit } else { Pick::Open }, tx);
}

/// The extension handed a page over: it opens in Grab.
pub fn handed(s: &mut App, tx: &mut Tx) {
    pick(s, Pick::Show(View::Grab), tx);
}

/// Something in the library folder changed.
pub fn library_changed(_: &mut App, _: &mut Tx) {}

/// The window closed, however it was: without "Close to tray" that ends the app.
pub fn closed(s: &mut App, tx: &mut Tx) {
    curtain::closed(s);
    if !s.settings.preferences.close_to_tray {
        tx.quit();
    }
}

/// Runs after every event and whenever something's time is up; says whether the window changed.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    preferences::poll(s, tx);
    let acted = s.window_act.take().map(|act| act(s, tx)).is_some();
    text_menu::poll(s, tx);
    page::poll(s, tx);
    let toasts = s.toasts.poll(now, tx);
    let snapped = std::mem::replace(&mut s.snapped, edge::snapped()) != s.snapped;
    let curtain = curtain::poll(s, now, tx);
    downloads::poll(s, now, tx);
    toasts | snapped | curtain | acted
}

//! Menu: the right-click menu of a tile or a row. A long list builds its rows too late to draw a menu of their own over
//! the window, so there's one for all of them: what was right-clicked says what's in it.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{El, Tx, el};
use iro_ui::style::Look;
use iro_ui::{ContextMenu, MenuEntry};

use crate::app::App;

// ── Types ─────────────────────────────────
type Act = Rc<dyn Fn(&mut App, &str, &mut Tx)>;

/// What a menu has, and what a pick from it does.
pub struct Menu {
    pub entries: Vec<MenuEntry>,
    pub act: Act,
}

/// The menu that's open.
pub struct State {
    menu: Menu,
    at: (f32, f32),
    /// What was right-clicked, which gets the focus back.
    area: String,
    /// What was picked, or none to close: done at the next poll, which can reach the clipboard.
    done: Option<Option<String>>,
}

// ── Public API ────────────────────────────
impl Menu {
    pub fn new(entries: Vec<MenuEntry>, act: impl Fn(&mut App, &str, &mut Tx) + 'static) -> Menu {
        Menu { entries, act: Rc::new(act) }
    }
}

/// `area`, keyed `key`, with the menu `make` gives on a right click; none when that's `None`.
pub fn with_menu(area: El, key: impl Into<String>, make: impl Fn(&App) -> Option<Menu> + 'static) -> El {
    let key = key.into();
    let own = key.clone();
    area.key(key).on_secondary_press(move |s: &mut App, at, tx: &mut Tx| {
        let Some(menu) = make(s).filter(|menu| !menu.entries.is_empty()) else { return };
        s.menu = Some(State { menu, at: (at.x, at.y), area: own.clone(), done: None });
        // From the mouse no row is picked yet: the list takes the keys, so ↓ goes to the first one.
        if !tx.by_keys() {
            tx.focus("row-menu", false);
        }
    })
}

/// Does what was picked, and closes the menu.
pub fn poll(s: &mut App, tx: &mut Tx) {
    let Some(menu) = s.menu.take_if(|menu| menu.done.is_some()) else { return };
    tx.focus(menu.area, false);
    if let Some(picked) = menu.done.flatten() {
        (menu.menu.act)(s, &picked, tx);
    }
}

/// Draws the menu while it's open.
pub fn view(s: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let state = s.menu.as_ref().filter(|menu| menu.done.is_none())?;
    let choose = |s: &mut App, picked: &str| {
        if let Some(menu) = &mut s.menu {
            menu.done = Some(Some(picked.into()));
        }
    };
    let close = |s: &mut App, at: Option<(f32, f32)>| {
        if let (Some(menu), None) = (&mut s.menu, at) {
            menu.done = Some(None);
        }
    };
    let menu = ContextMenu::new("row", &state.menu.entries, Some(state.at), el()).on_choose(close, choose);
    Some(menu.build(look, layer).focusable(false))
}

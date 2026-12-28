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
    /// What gets the focus back: the button that had it when a key opened the menu, else what was right-clicked.
    back: String,
    by_keys: bool,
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
        let by_keys = tx.by_keys();
        let had = tx.focused().filter(|_| by_keys).map(str::to_string);
        s.menu = Some(State { menu, at: (at.x, at.y), back: had.unwrap_or_else(|| own.clone()), by_keys, done: None });
        // From the mouse no row is picked yet: the list takes the keys, so ↓ goes to the first one.
        if !by_keys {
            tx.focus("row-menu", false);
        }
    })
}

/// Does what was picked, and closes the menu.
pub fn poll(s: &mut App, tx: &mut Tx) {
    let Some(menu) = s.menu.take_if(|menu| menu.done.is_some()) else { return };
    tx.focus(menu.back, menu.by_keys);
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

#[cfg(test)]
mod tests {
    use iro_ui::rune::{Env, Key, KeyEvent, Runtime};

    use super::*;
    use crate::app::View;
    use crate::{fake, gallery, grab, shell};

    fn window(s: App) -> Runtime<App> {
        let mut rt = Runtime::new(s, shell::view, (1200.0, 780.0), Env::new(false, 1.0));
        rt.frame(0.0);
        rt
    }

    fn turn(rt: &mut Runtime<App>) {
        for _ in 0..3 {
            rt.update(poll);
            rt.frame(0.1);
        }
    }

    fn focused(rt: &mut Runtime<App>) -> Option<String> {
        let mut key = None;
        rt.update(|_, tx| key = tx.focused().map(str::to_string));
        key
    }

    /// Where the focus is after the menu of the control `on` opened from the keyboard and closed with Escape.
    fn after_the_menu(rt: &mut Runtime<App>, on: &str) -> Option<String> {
        rt.update(|_, tx| tx.focus(on, true));
        turn(rt);
        assert_eq!(focused(rt).as_deref(), Some(on), "it takes the focus");
        rt.key(KeyEvent::from(Key::ContextMenu));
        turn(rt);
        assert!(rt.state.menu.is_some(), "{on} has a menu");
        rt.key(KeyEvent::from(Key::Escape));
        turn(rt);
        assert!(rt.state.menu.is_none());
        focused(rt)
    }

    #[test]
    fn the_focus_returns_to_what_had_it() {
        let mut lost = Vec::new();
        let mut check = |rt: &mut Runtime<App>, on: &str| {
            let after = after_the_menu(rt, on);
            if after.as_deref() != Some(on) {
                lost.push(format!("{on} -> {after:?}"));
            }
        };

        let mut s = App { view: View::Gallery, ..fake::app() };
        let (items, folders) = fake::gallery(40);
        let file = items[5].path.clone();
        gallery::pretend(&mut s, items, folders);
        let mut rt = window(s);
        check(&mut rt, &format!("open-{file}"));
        check(&mut rt, &format!("show-{file}"));
        check(&mut rt, "folder-Videos");

        let mut s = App { view: View::Downloads, ..fake::app() };
        s.downloads.keep(fake::downloads());
        let id = s
            .downloads
            .entries
            .iter()
            .find(|entry| entry.state == scrappy_core::media::DownloadState::Done)
            .unwrap()
            .id;
        check(&mut window(s), &format!("remove-{id}"));

        for rows in [false, true] {
            let mut s = App { view: View::Grab, ..fake::app() };
            grab::pretend(&mut s, fake::page(20), false);
            s.grab.list.pretend_picks(rows);
            let first = s.grab.list.chosen().next().unwrap().url.clone();
            let mut rt = window(s);
            check(&mut rt, &format!("find-{first}"));
        }
        assert!(lost.is_empty(), "{lost:#?}");
    }
}

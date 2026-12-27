//! Tray menu: what a right click on the tray icon opens on Windows, in the app's own look: a small window of its own at
//! the pointer. Elsewhere the system draws the tray's menu, as people expect there. Its rows are always the same: Rune
//! opens the window as large as what it showed last, so a row more would be cut off.

// ── Imports ───────────────────────────────
use iro_ui::paint::{Looks, decorate, font, ink};
use iro_ui::rune::{
    self, AppHandle, ContentSizing, Cx, El, Icon, Key, KeyEvent, KeyPolicy, OverlayHandle, OverlayInput,
    OverlayOptions, OverlayPlacement, OverlaySpec, PointerEdgePolicy, Tx, col, row, text,
};
use iro_ui::style::Look;
use iro_ui::{Glyph, Node, headless, icons};
use scrappy_core::settings::Theme;

use crate::app::{self, App, Pick, View};
use crate::theme;

// ── Constants ─────────────────────────────
/// The clear room around the menu, for its shadow.
const ROOM: f32 = 24.0;
/// The list's key, which takes the arrow keys while the menu is open.
const LIST: &str = "tray-menu";

/// The menu's states on made-up data: `cargo run -- --window tray-menu --scene dark --snap menu.png`.
#[cfg(debug_assertions)]
const SCENES: &[Scene] = &[("light", |m| m.theme = Theme::Light), ("dark", |m| m.theme = Theme::Dark)];
#[cfg(not(debug_assertions))]
const SCENES: &[Scene] = &[];

// ── Types ─────────────────────────────────
/// What the menu shows, as the app was when it opened.
#[derive(Default)]
pub struct TrayMenu {
    /// The app and the menu's own window; none on made-up data.
    live: Option<(AppHandle<App>, OverlayHandle<TrayMenu>)>,
    theme: Theme,
}

/// A named state of the menu, for a picture.
type Scene = (&'static str, fn(&mut TrayMenu));

/// A row: what it does, or a line between two groups.
enum Row {
    Act(&'static Icon, &'static str, Pick),
    Line,
}

// ── Private helpers ───────────────────────
fn rows() -> [Row; 6] {
    [
        Row::Act(&icons::APP_WINDOW, "Open Scrappy", Pick::Open),
        Row::Line,
        Row::Act(&icons::TRAY_IN, "Downloads", Pick::Show(View::Downloads)),
        Row::Act(&icons::SETTINGS, "Settings", Pick::Show(View::Settings)),
        Row::Line,
        Row::Act(&icons::POWER, "Quit Scrappy", Pick::Quit),
    ]
}

fn hide(m: &TrayMenu) {
    if let Some((_, menu)) = &m.live {
        menu.hide();
    }
}

fn choose(m: &mut TrayMenu, index: usize) {
    if let (Some(Row::Act(_, _, pick)), Some((window, _))) = (rows().into_iter().nth(index), &m.live) {
        window.update(move |s, tx| app::pick(s, pick, tx));
    }
    hide(m);
}

/// One row as iro-ui's Menu draws it.
fn draw(list: &Looks, row_of: &Row) -> El {
    let Row::Act(icon, label, _) = row_of else {
        return decorate(col(), &list.part(Node::new(&["div", "iro-popup-separator"])));
    };
    let node = |lit| Node::new(&["div", "iro-option"]).flag("data-highlighted", lit);
    let look = list.part(node(false));
    let lead = look.part(Node::new(&["span", "iro-option-slot", "iro-option-lead"]));
    let words = look.part(Node::new(&["span", "iro-option-label"]));
    decorate(row(), &look)
        .focus_highlight(ink(&list.part(node(true)).rest, "background-color"))
        .child(decorate(row(), &lead).child(Glyph::new(icon).size(16.0).build(&lead.rest)))
        .child(decorate(row(), &words).child(text(*label).font(font(&words.rest)).color(ink(&words.rest, "color"))))
}

// shortcut: iro-ui's Menu only opens inside the window its trigger is in, so this one is drawn here from the same nodes;
// use it once it can fill a window.
fn menu(look: &Look) -> El {
    let popup = Node::new(&["div", "iro-popup", "iro-popup-list", "iro-menu"]);
    let list = Looks::of(look.root(), popup);
    let rows = rows();
    let items: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(i, row)| match row {
            Row::Act(_, label, _) => headless::MenuItem::new(i.to_string(), *label),
            Row::Line => headless::MenuItem::new(i.to_string(), "").disabled(true),
        })
        .collect();
    headless::Menu::new("tray")
        .label("Scrappy")
        .container(decorate(col(), &list).focusable(true).no_focus_ring().hit())
        .items(items)
        .on_choose(|m: &mut TrayMenu, index, _| choose(m, index))
        .render_item(move |item| draw(&list, &rows[item.index]))
        .build()
}

fn view(m: &TrayMenu, cx: &mut Cx<TrayMenu>) -> El {
    let look = theme::look(m.theme, cx);
    col().padding(ROOM).child(menu(&look))
}

fn key(m: &mut TrayMenu, event: &KeyEvent, _: &mut Tx) -> bool {
    let close = event.key == Key::Escape;
    if close {
        hide(m);
    }
    close
}

/// A click anywhere else takes the focus, which closes it.
fn focused(m: &mut TrayMenu, front: bool, _: &mut Tx) {
    if !front {
        hide(m);
    }
}

// ── Public API ────────────────────────────
/// Makes the menu, hidden until `show`.
pub fn add(window: &mut rune::App<App>) -> OverlayHandle<TrayMenu> {
    let app = window.handle();
    let spec = OverlaySpec::new(LIST, (240.0, 240.0), view)
        .options(OverlayOptions {
            // The menu's corner, not its shadow's, is at the pointer, on the side with room.
            placement: Some(OverlayPlacement::AtPointer { offset: (-ROOM, -ROOM) }),
            keys: KeyPolicy::OnDemand,
            input: OverlayInput::Regions,
            // Ready from the start, so the first right click opens it at once.
            prewarm: true,
            ..OverlayOptions::default()
        })
        .pointer_edge(PointerEdgePolicy::Flip)
        .sizing(ContentSizing::Fit)
        .on_key(key)
        .on_focus(focused)
        .scenes(SCENES);
    let menu = window.overlay(spec, TrayMenu::default());
    let own = menu.clone();
    menu.update(move |m, _| m.live = Some((app, own)));
    menu
}

/// Opens the menu at the pointer, with the app as it is now.
pub fn show(s: &App, menu: &OverlayHandle<TrayMenu>) {
    let theme = s.settings.look.theme;
    menu.update(move |m, tx| {
        m.theme = theme;
        // No row is picked yet: the list takes the keys, so ↓ goes to the first one.
        tx.focus(LIST, false);
    });
    menu.show();
    menu.request_keys();
}

#[cfg(test)]
mod tests {
    use iro_ui::rune::{Env, Runtime};

    use super::*;

    #[test]
    fn it_opens_the_app_its_settings_and_quits() {
        let mut rt = Runtime::new(TrayMenu::default(), view, (300.0, 300.0), Env::new(false, 1.0));
        rt.frame(0.0);
        for label in ["Open Scrappy", "Downloads", "Settings", "Quit Scrappy"] {
            rt.click_by_role("menuitem", label);
        }
        let picks: Vec<_> = rows()
            .into_iter()
            .filter_map(|row| match row {
                Row::Act(_, _, pick) => Some(pick),
                Row::Line => None,
            })
            .collect();
        let shown = [View::Downloads, View::Settings].map(Pick::Show);
        assert_eq!(picks, [Pick::Open, shown[0], shown[1], Pick::Quit]);
    }
}

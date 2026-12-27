//! Text menu: the right-click menu of a text field and of selected text, in the app's own look. macOS keeps its own, which
//! has more in it there.

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, FieldMenuRequest, Icon, PopupEntry, PopupItem, PopupMenu, PopupMenuRequest, Tx, el};
use iro_ui::style::Look;
use iro_ui::{ContextMenu, MenuAction, MenuEntry, icons};

use crate::app::App;

// ── State ─────────────────────────────────
/// The menu that's open.
pub struct State {
    /// The text field it's for; none for selected text.
    field: Option<String>,
    in_field: bool,
    at: (f32, f32),
    menu: PopupMenu,
    /// What was picked, by its id, or none to close: done at the next poll, which can reach the text.
    done: Option<Option<String>>,
}

// ── Private helpers ───────────────────────
fn icon_of(id: &str) -> &'static Icon {
    match id {
        "cut" => &icons::SCISSORS,
        "copy" => &icons::COPY,
        "paste" => &icons::CLIPBOARD_PASTE,
        "select-all" => &icons::SELECT_ALL,
        "open-link" => &icons::EXTERNAL_LINK,
        "copy-link" => &icons::LINK,
        _ => &icons::SPELL_CHECK,
    }
}

/// Its words, written as the app's own menus are.
fn label(item: &PopupItem) -> &str {
    if item.id() == "select-all" { "Select all" } else { item.title() }
}

/// The menu's rows: copying first, then selecting everything.
// shortcut: iro-ui's menu opens no submenu, so the spell checker's languages are left out; nothing here is spell-checked.
fn entries(menu: &PopupMenu) -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    for entry in menu.entries() {
        match entry {
            PopupEntry::Item(item) => {
                if item.id() == "select-all" && !entries.is_empty() {
                    entries.push(MenuEntry::Separator);
                }
                let action = MenuAction::new(label(item)).icon(icon_of(item.id())).disabled(!item.is_enabled());
                entries.push(MenuEntry::Action(action));
            }
            PopupEntry::Separator => entries.push(MenuEntry::Separator),
            _ => {}
        }
    }
    entries
}

// ── Public API ────────────────────────────
/// Opens the menu of a text field.
pub fn field(s: &mut App, asked: FieldMenuRequest, _: &mut Tx) {
    let (field, at) = (asked.field_key().map(String::from), asked.point());
    s.text_menu = Some(State { field, in_field: true, at: (at.x, at.y), menu: asked.into_menu(), done: None });
}

/// Opens the menu of selected text.
pub fn selection(s: &mut App, asked: PopupMenuRequest, _: &mut Tx) {
    let at = asked.point();
    s.text_menu = Some(State { field: None, in_field: false, at: (at.x, at.y), menu: asked.into_menu(), done: None });
}

/// Does what was picked, and closes the menu.
pub fn poll(s: &mut App, tx: &mut Tx) {
    let Some(menu) = s.text_menu.take_if(|menu| menu.done.is_some()) else { return };
    let picked = menu.done.flatten();
    match menu.in_field {
        true => tx.resolve_field_menu(picked.as_deref()),
        false => tx.resolve_popup_menu(picked.as_deref()),
    }
    if let Some(field) = menu.field {
        tx.focus(field, false);
    }
}

/// Draws the menu while it's open.
pub fn view(s: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let state = s.text_menu.as_ref().filter(|menu| menu.done.is_none())?;
    let choose = |s: &mut App, picked: &str| {
        if let Some(menu) = &mut s.text_menu {
            let found = menu.menu.entries().iter().find_map(|entry| match entry {
                PopupEntry::Item(item) if label(item) == picked => Some(item.id().to_string()),
                _ => None,
            });
            menu.done = Some(found);
        }
    };
    let close = |s: &mut App, at: Option<(f32, f32)>| {
        if let (Some(menu), None) = (&mut s.text_menu, at) {
            menu.done = Some(None);
        }
    };
    let entries = entries(&state.menu);
    let menu = ContextMenu::new("text", &entries, Some(state.at), el()).on_choose(close, choose);
    Some(menu.build(look, layer).focusable(false))
}

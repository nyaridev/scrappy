//! Rows: one setting on one line: its name and what it does, then its control at the end, with a line between two.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{El, col};
use iro_ui::style::Look;
use iro_ui::{Computed, ListItem, Switch, Within};

use crate::app::App;
use crate::theme::{px, words};

// ── Public API ────────────────────────────
/// Quiet words under a row's name, on as many lines as they need.
pub fn hint(within: &impl Within, s: impl Into<String>) -> El {
    words(within, s, "--iro-text-xs", "--iro-fg-3").wrap()
}

/// A setting with any control; the control carries its own name.
pub fn setting<'a>(label: &str, about: Option<&str>, control: impl FnOnce(&Rc<Computed>) -> El + 'a) -> ListItem<'a> {
    let row = ListItem::new(label).actions(control);
    match about.map(str::to_string) {
        Some(about) => row.description_more(move |c| hint(c, about)),
        None => row,
    }
}

/// A setting that's on or off.
pub fn switch(
    key: &'static str,
    label: &'static str,
    about: Option<&str>,
    on: bool,
    set: fn(&mut App, bool),
) -> ListItem<'static> {
    setting(label, about, move |c| {
        Switch::new(on).key(key).aria_label(label).on_toggle(move |s: &mut App| set(s, !on)).build(c)
    })
}

/// `rows` under each other, as wide as what's around them: their own room around the names is left out.
pub fn list(look: &Look, rows: Vec<ListItem>) -> El {
    let lined = |(at, row): (usize, ListItem)| if at == 0 { row } else { row.follows(false) }.build(look);
    around(look, rows.into_iter().enumerate().map(lined))
}

/// The same for rows that are built already.
pub fn around(look: &Look, rows: impl IntoIterator<Item = El>) -> El {
    let space = -px(look, "--iro-space-3");
    col().mx(space).my(space).children(rows)
}

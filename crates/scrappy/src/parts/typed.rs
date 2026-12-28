//! Typed: a text setting, saved once Enter is pressed or the focus leaves it, with why scrappy-core refused it under it.

// ── Imports ───────────────────────────────
use std::collections::HashMap;

use iro_ui::rune::{TextEdit, Tx, el};
use iro_ui::{Field, ListItem, TextField};
use scrappy_core::settings::Preferences;

use crate::app::App;
use crate::preferences;
use crate::theme::px;

// ── Types ─────────────────────────────────
/// The half-typed text of each, by its key.
#[derive(Default)]
pub struct State(HashMap<&'static str, Typed>);

struct Typed {
    edit: TextEdit,
    /// What's saved, as it was when the text last followed it.
    saved: String,
    error: Option<String>,
}

pub struct Setting {
    pub key: &'static str,
    pub label: &'static str,
    pub hint: Option<String>,
    pub placeholder: &'static str,
    /// Puts the text into the settings.
    pub keep: fn(&mut Preferences, &str),
}

// ── Private helpers ───────────────────────
fn commit(s: &mut App, key: &'static str, keep: fn(&mut Preferences, &str)) {
    let Some(typed) = s.typed.0.get_mut(key) else { return };
    if typed.edit.text == typed.saved {
        typed.error = None;
        return;
    }
    let text = typed.edit.text.clone();
    preferences::try_preferences(
        s,
        move |all| keep(all, &text),
        move |s, refused| {
            if let Some(typed) = s.typed.0.get_mut(key) {
                typed.error = refused;
            }
        },
    );
}

// ── Public API ────────────────────────────
/// Keeps the text on `saved` when that changes; called for each at every poll its page shows.
pub fn follow(s: &mut App, key: &'static str, saved: &str) {
    match s.typed.0.get_mut(key) {
        Some(typed) if typed.saved == saved => {}
        Some(typed) => {
            typed.edit.replace_text(saved);
            (typed.saved, typed.error) = (saved.into(), None);
        }
        None => {
            let typed = Typed { edit: TextEdit::new(saved), saved: saved.into(), error: None };
            s.typed.0.insert(key, typed);
        }
    }
}

/// The text as it's typed; `None` before the first `follow`.
pub fn text<'a>(s: &'a App, key: &str) -> Option<&'a str> {
    s.typed.0.get(key).map(|typed| typed.edit.text.as_str())
}

impl Setting {
    /// Its row, the field under its name; nothing before the first `follow`.
    pub fn build(self, s: &App) -> Option<ListItem<'_>> {
        let Setting { key, label, hint, placeholder, keep } = self;
        let typed = s.typed.0.get(key)?;
        let input = TextField::new(key, &typed.edit)
            .label(label)
            .placeholder(placeholder)
            .invalid(typed.error.is_some())
            .on_edit(move |s: &mut App| &mut s.typed.0.get_mut(key).expect("it's drawn").edit)
            .on_commit(move |s: &mut App, _: &mut Tx| commit(s, key, keep));
        let mut field = Field::new(label);
        if let Some(hint) = hint {
            field = field.hint(hint);
        }
        if let Some(error) = &typed.error {
            field = field.error(error.as_str());
        }
        Some(ListItem::new(label).description_more(move |c| {
            let mut field = field.build(c, &["iro-text-field"], |within, _| input.build(within).w_full());
            // The row has the name already.
            field.children.remove(0);
            el().w_full().pt(px(c, "--iro-space-1")).child(field.w_full())
        }))
    }
}

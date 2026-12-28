//! Fields: lists to pick from, numbers to type, a link with its button, and choices to switch on and off. The open and
//! half-typed state of each is kept by its key, so a page only says what they show and what a change does.

// ── Imports ───────────────────────────────
use std::collections::HashMap;

use iro_ui::headless::{NumberFieldState, SelectState};
use iro_ui::rune::{El, Icon, Key, KeyEvent, Tx, col, el, row};
use iro_ui::style::Look;
use iro_ui::{Button, Chip, Field, NumberField, SelectOption, SingleSelect, Within, tooltip};

use crate::app::App;
use crate::theme::{px, words};

// ── Constants ─────────────────────────────
/// The width of a number's field.
pub const NUMBER: f32 = 150.0;

// ── Types ─────────────────────────────────
#[derive(Default)]
pub struct State {
    selects: HashMap<&'static str, SelectState>,
    numbers: HashMap<&'static str, NumberFieldState>,
    /// What one that was never touched has.
    select: SelectState,
    number: NumberFieldState,
}

/// One of several choices that are each on or off.
pub struct Toggle {
    pub label: &'static str,
    pub icon: &'static Icon,
    /// What it is, on hover.
    pub about: &'static str,
    pub count: Option<usize>,
    pub on: bool,
}

// ── Public API ────────────────────────────
/// A list to pick one of, keyed `key`.
pub fn select<'a>(
    s: &'a App,
    key: &'static str,
    options: &'a [SelectOption],
    value: &'a str,
    pick: impl Fn(&mut App, &str) + Clone + 'static,
) -> SingleSelect<'a> {
    let state = s.fields.selects.get(key).unwrap_or(&s.fields.select);
    SingleSelect::new(key, options, state).value(Some(value)).on_choose(
        move |s: &mut App| s.fields.selects.entry(key).or_default(),
        move |s: &mut App, value, _| pick(s, value),
    )
}

/// A number from `least` to `most`, keyed `key`; an emptied field keeps the number it had.
pub fn decimal<'a>(
    s: &'a App,
    key: &'static str,
    label: &str,
    value: f64,
    [least, most]: [f64; 2],
    change: impl Fn(&mut App, f64) + 'static,
) -> NumberField<'a> {
    let state = s.fields.numbers.get(key).unwrap_or(&s.fields.number);
    NumberField::new(key, state).label(label).value(Some(value)).range(least, most).on_change(
        move |s: &mut App| s.fields.numbers.entry(key).or_default(),
        move |s: &mut App, value: Option<f64>| {
            if let Some(value) = value {
                change(s, value.clamp(least, most));
            }
        },
    )
}

/// The same for whole numbers.
pub fn number<'a>(
    s: &'a App,
    key: &'static str,
    label: &str,
    value: u32,
    range: [u32; 2],
    change: impl Fn(&mut App, u32) + 'static,
) -> NumberField<'a> {
    decimal(s, key, label, value.into(), range.map(f64::from), move |s, value| change(s, value.round() as u32))
}

/// `control` with its name over it and a hint under it, `width` wide.
pub fn labelled(within: &impl Within, width: f32, label: &str, hint: Option<&str>, control: El) -> El {
    let field = Field::new(label);
    let field = if let Some(hint) = hint { field.hint(hint) } else { field };
    row().w(width).child(field.build(within, &["iro-select"], |_, _| control.w_full()).w_full())
}

/// Fields beside each other, wrapping, as far apart as a card's lines.
pub fn beside(within: &impl Within, fields: impl IntoIterator<Item = El>) -> El {
    row().w_full().flex_wrap().gap(px(within, "--iro-space-3")).items_start().children(fields)
}

/// `field`, a built text field, with `act` on Enter.
pub fn on_enter(field: El, act: impl Fn(&mut App) + 'static) -> El {
    // The input inside keeps its keys to itself, so they're heard on the way in.
    field.on_key_preview(move |s: &mut App, key: &KeyEvent, _: &mut Tx| {
        let entered = key.key == Key::Enter;
        if entered {
            act(s);
        }
        entered
    })
}

/// A field with its button beside it, and what went wrong under them.
// shortcut: iro-ui's TextField takes no button in its end slot; put it there once it does.
pub fn with_button(look: &impl Within, field: El, button: Button, error: Option<&str>) -> El {
    let gap = px(look, "--iro-space-2");
    let line = row().w_full().gap(gap).items_center().child(row().grow(1.0).min_w(0.0).child(field.w_full()));
    let error =
        error.map(|why| words(look, why, "--iro-text-sm", "--iro-danger").wrap().selectable(true).role("alert"));
    col().w_full().gap(gap).child(line.child(button.build(look))).children(error)
}

/// The choices beside each other, wrapping; `change` hears the label of the one that was pressed.
pub fn toggles(
    look: &Look,
    key: &str,
    label: &str,
    locked: bool,
    options: impl IntoIterator<Item = Toggle>,
    change: impl Fn(&mut App, &'static str) + Clone + 'static,
) -> El {
    let chips = options.into_iter().map(|option| {
        let mut chip = Chip::new(option.label).key(format!("{key}-{}", option.label)).icon(option.icon);
        if let Some(count) = option.count {
            chip = chip.count(count);
        }
        let (label, change) = (option.label, change.clone());
        let chip = chip.selected(option.on).on_press(move |s: &mut App| change(s, label));
        tooltip(chip.build(look), option.about)
    });
    let chips = row().flex_wrap().gap(px(look, "--iro-space-2")).role("group").label(label).children(chips);
    if locked { el().opacity(0.5).inert().child(chips) } else { chips }
}

/// Puts `one` in the list, or takes it out when it's there.
pub fn flip<T: PartialEq>(list: &mut Vec<T>, one: T) {
    match list.iter().position(|other| *other == one) {
        Some(at) => _ = list.remove(at),
        None => list.push(one),
    }
}

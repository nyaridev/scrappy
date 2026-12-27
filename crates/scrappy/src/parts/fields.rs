//! Fields: lists to pick from and numbers to type, with the open and half-typed state of each kept by its key, so a page
//! only says what they show and what a change does.

// ── Imports ───────────────────────────────
use std::collections::HashMap;

use iro_ui::headless::{NumberFieldState, SelectState};
use iro_ui::rune::El;
use iro_ui::{NumberField, SelectOption, SingleSelect, Within};

use crate::app::App;

// ── Types ─────────────────────────────────
#[derive(Default)]
pub struct State {
    selects: HashMap<&'static str, SelectState>,
    numbers: HashMap<&'static str, NumberFieldState>,
    /// What one that was never touched has.
    select: SelectState,
    number: NumberFieldState,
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

/// A whole number from `least` to `most`, keyed `key`; an emptied field keeps the number it had.
pub fn number(
    s: &App,
    within: &impl Within,
    key: &'static str,
    label: &str,
    value: u32,
    [least, most]: [u32; 2],
    change: impl Fn(&mut App, u32) + 'static,
) -> El {
    let state = s.fields.numbers.get(key).unwrap_or(&s.fields.number);
    NumberField::new(key, state)
        .label(label)
        .value(Some(value.into()))
        .range(least.into(), most.into())
        .on_change(
            move |s: &mut App| s.fields.numbers.entry(key).or_default(),
            move |s: &mut App, value: Option<f64>| {
                if let Some(value) = value {
                    change(s, value.round().clamp(least.into(), most.into()) as u32);
                }
            },
        )
        .build(within)
}

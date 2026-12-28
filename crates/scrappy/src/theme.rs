//! Theme: iro-ui's clean look as the settings ask for it, and small helpers for the app's own parts. Those take their
//! sizes and colors from the look's tokens, never raw values.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::paint::{Looks, font, ink};
use iro_ui::rune::{Color, Cx, El, TextStyle, text};
use iro_ui::style::{Env, Look};
use iro_ui::{Computed, Node, Settings, Style, Within};
use scrappy_core::settings::Theme;

// ── Public API ────────────────────────────
/// A window's look, light or dark as Settings says, or as the system does.
pub fn look<S>(theme: Theme, cx: &mut Cx<S>) -> Rc<Look> {
    let dark = match theme {
        Theme::System => cx.system_dark(),
        Theme::Light => false,
        Theme::Dark => true,
    };
    let look = iro_ui::look(
        Style::Clean,
        &Settings {
            theme: Some(if dark { "dark" } else { "light" }.into()),
            env: Env { reduced_motion: cx.is_reduced_motion(), ..Env::default() },
            ..Settings::default()
        },
    );
    cx.help_look(iro_ui::help_look(&*look));
    look
}

/// A token's length in points: `px(c, "--iro-space-2")`.
pub fn px(within: &impl Within, token: &str) -> f32 {
    let length = within.computed().length(token, 0.0);
    // One that isn't there would leave the room it's for at nothing, without a word.
    debug_assert!(length.is_some(), "{token} isn't one of the look's sizes");
    length.unwrap_or(0.0)
}

/// A token's color.
pub fn color(within: &impl Within, token: &str) -> Color {
    ink(within.computed(), token)
}

/// `node` with these style values, `var()` allowed. The style engine reads single properties only, so the shorthands the
/// app uses are spelled out here.
pub fn styled(node: Node, style: &[(&'static str, &str)]) -> Node {
    style.iter().fold(node, |node, (prop, value)| {
        let single: &[&'static str] = match *prop {
            "padding-block" => &["padding-top", "padding-bottom"],
            "padding-inline" => &["padding-left", "padding-right"],
            "border-radius" => &[
                "border-top-left-radius",
                "border-top-right-radius",
                "border-bottom-right-radius",
                "border-bottom-left-radius",
            ],
            one => return node.style(one, *value),
        };
        single.iter().fold(node, |node, prop| node.style(prop, *value))
    })
}

/// The app's own part with these style values; `iro_ui::paint::decorate` paints it.
pub fn part(within: &impl Within, tag: &'static str, style: &[(&'static str, &str)]) -> Looks {
    Looks::of(within.computed(), styled(Node::new(&[tag]), style))
}

/// The font a part with these `font-*` values has.
pub fn face(within: &impl Within, style: &[(&'static str, &str)]) -> TextStyle {
    font(&part(within, "span", style).rest)
}

/// Text in a `--iro-text-*` size and a color token.
pub fn words(within: &impl Within, s: impl Into<String>, size: &str, tone: &str) -> El {
    debug_assert!(within.computed().length(size, 0.0).is_some(), "{size} isn't one of the look's sizes");
    let size = format!("var({size})");
    text(s.into()).font(face(within, &[("font-size", &size)])).color(color(within, tone))
}

/// The name of what a page or a card is about: a video, a site, an open file.
pub fn title(within: &impl Within, s: impl Into<String>) -> El {
    let font = face(within, &[("font-size", "var(--iro-text-base)"), ("font-weight", "600")]);
    text(s.into()).font(font).color(color(within, "--iro-fg"))
}

/// Text as `c` has it: its font and its color.
pub fn plain(c: &Computed, s: impl Into<String>) -> El {
    text(s.into()).font(font(c)).color(ink(c, "color"))
}

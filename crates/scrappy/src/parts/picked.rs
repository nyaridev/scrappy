//! Picked: how a tile that can be picked shows it: a circle at its corner, checked and with a ring around the picture
//! once it's picked.

// ── Imports ───────────────────────────────
use iro_ui::Within;
use iro_ui::icons;
use iro_ui::rune::{El, el, icon};

use crate::theme::{color, px};

// ── Constants ─────────────────────────────
const CIRCLE: f32 = 20.0;

// ── Public API ────────────────────────────
/// The circle alone, for a row.
pub fn circle(within: &impl Within, picked: bool, edge: &str) -> El {
    let circle = el().size(CIRCLE, CIRCLE).radius(CIRCLE / 2.0).center();
    if !picked {
        return circle.border(1.5, color(within, edge));
    }
    let ink = color(within, "--iro-on-accent");
    circle.border(1.5, ink).fill(color(within, "--iro-accent")).child(icon(&icons::CHECK, 12.0).color(ink))
}

/// Over a picture with iro-ui's Image corners: the ring, and the circle at its top left.
pub fn over(within: &impl Within, picked: bool) -> Vec<El> {
    let space = px(within, "--iro-space-2");
    let corner = el().pin(Some(space), Some(space), None, None);
    // Seen on a light picture and on a dark one.
    let shade = el().radius(CIRCLE / 2.0).fill(color(within, "--iro-surface").alpha(0.55));
    let circle = corner.child(shade.child(circle(within, picked, "--iro-fg-3"))).inert();
    if !picked {
        return vec![circle];
    }
    let ring = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(px(within, "--iro-radius-lg"));
    vec![ring.border(2.0, color(within, "--iro-accent")).inert(), circle]
}

//! Motion: how the app's own parts open, close and take each other's place, on the look's timings. With motion reduced in
//! the system they change at once.

// ── Imports ───────────────────────────────
use iro_ui::paint::{anim, transition};
use iro_ui::rune::{Anim, El, Transition, col};
use iro_ui::style::Look;

use crate::theme::part;

// ── Public API ────────────────────────────
/// The look's own curve, as long as `token` says (`--iro-dur`).
pub fn curve(look: &Look, token: &str) -> Anim {
    let timing = format!("opacity var({token}) var(--iro-ease)");
    anim(transition(&part(look, "div", &[("transition", &timing)]).rest, "opacity"))
}

/// `inside` unfolding to its height while it fades in, and folding away once it's gone. Draw it with nothing inside too:
/// Rune only animates what a click changes, and a fold that comes with its content is open from its first frame.
pub fn fold(look: &Look, key: impl Into<String>, inside: Option<El>) -> El {
    let motion = curve(look, "--iro-dur");
    let open = inside.is_some();
    let inside = inside.map(|inside| {
        let fade = Transition::opacity();
        col().w_full().transition(fade).transition_motion(motion, motion).child(inside).key("inside")
    });
    col().w_full().clip_y().animated_height_auto(open, motion).children(inside).key(key.into())
}

/// `content` that fades in, and out once it's gone.
pub fn fade(look: &Look, content: El) -> El {
    let motion = curve(look, "--iro-dur");
    content.transition(Transition::opacity()).transition_motion(motion, motion)
}

/// A page that takes another's place: the old one is gone quickly, then the new one rises a little as it fades in. Each
/// needs a `key` of its own, or its parts turn into the other's.
pub fn page(look: &Look, key: impl Into<String>, content: El) -> El {
    let rise = Transition::offset(0.0, 8.0).combined(Transition::opacity());
    let change = Transition::asymmetric(rise, Transition::none());
    content.transition(change).transition_motion(curve(look, "--iro-dur"), Anim::INSTANT).key(key.into())
}

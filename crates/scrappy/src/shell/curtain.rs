//! Curtain: how the window opens and closes, with iro-ui's CRT: it switches on and off as an old television does.
//! Closing and minimizing wait for that: the window goes once it's drawn nothing. Only where the window is transparent
//! (`plays`); elsewhere it opens and closes as the system has it.

// ── Imports ───────────────────────────────
use std::cell::Cell;
use std::time::Duration;

use iro_ui::rune::{CloseResponse, Cx, El, Live, ShaderSpec, ShaderStatus, Tx, el};
use iro_ui::style::Look;
use iro_ui::{WindowEffect, window_effect};

use super::leaving;
use crate::app::{App, Frame};
use crate::system::edge;

// ── Constants ─────────────────────────────
const EFFECT: WindowEffect = WindowEffect::Crt;
/// How long the effect may take to get ready the first time, in seconds, before the window shows without waiting for it.
const PATIENCE: f64 = 0.6;

// ── State ─────────────────────────────────
/// What the window does once it has closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Leave {
    /// Into the taskbar.
    Minimize,
    /// As its close button does: into the tray, or for good.
    Close,
    Quit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Shown {
    #[default]
    Open,
    /// Drawn as nothing until it's on screen.
    Away,
    Opening,
    Closing(Leave),
}

pub struct State {
    shown: Shown,
    /// How far the effect is, from 0 to 1.
    progress: Live<f32>,
    /// When it was asked for, and when it began: once it's ready to be drawn.
    asked: f64,
    began: Option<f64>,
    round: u32,
    /// What the view last said: whether the effect can be drawn, and how long closing and opening take.
    ready: Cell<bool>,
    seconds: Cell<[f64; 2]>,
}

impl Default for State {
    fn default() -> State {
        State {
            shown: Shown::default(),
            progress: Live::new(0.0),
            asked: 0.0,
            began: None,
            round: 0,
            ready: Cell::default(),
            seconds: Cell::default(),
        }
    }
}

impl State {
    /// A window that opens once it's on screen.
    pub fn away() -> State {
        State { shown: Shown::Away, ..State::default() }
    }
}

// ── Private helpers ───────────────────────
fn plays(s: &App) -> bool {
    cfg!(windows) && s.frame == Frame::Custom
}

fn start(s: &mut App, shown: Shown, tx: &mut Tx) {
    let c = &mut s.curtain;
    (c.shown, c.asked, c.began) = (shown, tx.clock(), None);
    c.round += 1;
    c.progress.set(0.0);
    tx.wake_after(Duration::ZERO);
}

/// Starts the way out; false when there's nothing to see of it, so the window can go at once.
fn leave(s: &mut App, how: Leave, tx: &mut Tx) -> bool {
    match s.curtain.shown {
        // Asked twice: the one that goes further wins.
        Shown::Closing(before) => s.curtain.shown = Shown::Closing(before.max(how)),
        Shown::Open | Shown::Opening if plays(s) && tx.window_visible() => start(s, Shown::Closing(how), tx),
        _ => return false,
    }
    true
}

/// Closing ends the app, and it asks first.
fn held(s: &mut App) -> bool {
    !s.settings.preferences.close_to_tray && leaving::asks(s)
}

// ── Public API ────────────────────────────
/// The effect's shader, to be made ready before it's needed.
// shortcut: found by its text, since iro-ui names no effect's own; ask `WindowEffect` for it once it gives it.
pub fn shader() -> Option<ShaderSpec> {
    iro_ui::shader_specs().into_iter().find(|spec| spec.source().contains("web/src/effects/window/crt.ts"))
}

pub fn minimize(s: &mut App, tx: &mut Tx) {
    if !leave(s, Leave::Minimize, tx) {
        tx.minimize();
    }
}

/// Closes the window as its close button does.
pub fn close(s: &mut App, tx: &mut Tx) {
    if !held(s) && !leave(s, Leave::Close, tx) {
        tx.close_window();
    }
}

/// Quits, after asking when something runs.
pub fn quit(s: &mut App, tx: &mut Tx) {
    if !leaving::asks(s) {
        go(s, tx);
    }
}

/// Quits without asking.
pub fn go(s: &mut App, tx: &mut Tx) {
    if !leave(s, Leave::Quit, tx) {
        tx.quit();
    }
}

/// The system asks the window to close (Alt+F4, the taskbar).
pub fn asked(s: &mut App, tx: &mut Tx) -> CloseResponse {
    if held(s) || leave(s, Leave::Close, tx) { CloseResponse::Defer } else { CloseResponse::Close }
}

/// The window closed: it opens the next time it's on screen.
pub fn closed(s: &mut App) {
    if plays(s) {
        s.curtain.shown = Shown::Away;
    }
}

/// The window came on screen, or left it.
pub fn seen(s: &mut App, on: bool, tx: &mut Tx) {
    if on && s.curtain.shown == Shown::Away {
        start(s, Shown::Opening, tx);
    }
}

/// The window is wanted after all: one on its way out stays.
pub fn stay(s: &mut App) {
    if matches!(s.curtain.shown, Shown::Closing(_)) {
        s.curtain.shown = Shown::Open;
    }
}

/// Moves the effect on; says whether the view has to run again.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let c = &mut s.curtain;
    let opening = match c.shown {
        Shown::Open => return false,
        Shown::Away => {
            // The first time nobody says it came on screen. A window that has just closed is still there for a moment.
            let settled = c.round == 0 || now - c.asked > 2.0;
            if settled && tx.window_visible() {
                start(s, Shown::Opening, tx);
                return true;
            }
            return false;
        }
        Shown::Opening => true,
        Shown::Closing(_) => false,
    };
    let Some(began) = c.began else {
        if c.ready.get() || now - c.asked > PATIENCE {
            c.began = Some(now);
        }
        tx.wake_after(Duration::ZERO);
        return false;
    };
    let seconds = c.seconds.get()[usize::from(opening)];
    if now - began < seconds {
        c.progress.set(((now - began) / seconds) as f32);
        tx.wake_after(Duration::ZERO);
        return false;
    }
    c.progress.set(1.0);
    let done = std::mem::replace(&mut c.shown, if opening { Shown::Open } else { Shown::Away });
    c.asked = now;
    match done {
        // Until it's back and open, the system's own animation would play over this one.
        Shown::Closing(Leave::Minimize) => {
            edge::still(true);
            tx.minimize();
        }
        Shown::Opening => edge::still(false),
        Shown::Closing(Leave::Close) => tx.close_window(),
        Shown::Closing(Leave::Quit) => tx.quit(),
        _ => {}
    }
    true
}

/// `window` as the effect has it now; `radius` is its corners'. It sits as deep in every state, so it keeps what it's
/// scrolled to.
pub fn draw(s: &App, look: &Look, cx: &mut Cx<App>, radius: f32, window: El) -> El {
    let c = &s.curtain;
    c.seconds.set([false, true].map(|opening| EFFECT.seconds(look, opening, 1.0)));
    if c.shown == Shown::Open {
        let full = |inside: El| el().w_full().h_full().child(inside);
        return full(full(full(window)));
    }
    if c.began.is_none() {
        c.ready.set(shader().is_none_or(|spec| cx.shader_status(&spec) != ShaderStatus::Pending));
    }
    let (width, height) = cx.window_size();
    let window = window.w(width).h(height);
    let played = match c.shown {
        Shown::Closing(_) => EFFECT.close(c.round),
        Shown::Opening => EFFECT.open(c.round),
        _ => return window_effect::hidden(window),
    };
    played.size(width, height).radius(radius).progress(&c.progress).build(look, window)
}

#[cfg(test)]
mod tests {
    use iro_ui::rune::{Env, Runtime};

    use super::*;
    use crate::{fake, shell};

    fn window() -> Runtime<App> {
        let mut rt = Runtime::new(fake::app(), shell::view, (1200.0, 780.0), Env::new(false, 1.0));
        rt.frame(0.0);
        rt
    }

    /// Polls as the window does, `for_seconds` long.
    #[cfg(windows)]
    fn wait(rt: &mut Runtime<App>, from: f64, for_seconds: f64) {
        for i in 0..=(for_seconds * 60.0) as usize {
            rt.update(|s, tx| _ = poll(s, from + i as f64 / 60.0, tx));
            rt.frame(1.0 / 60.0);
        }
    }

    #[test]
    #[cfg(windows)]
    fn closing_waits_for_the_effect_and_the_next_opening_plays_it() {
        let mut rt = window();
        rt.update(|s, tx| assert_eq!(asked(s, tx), CloseResponse::Defer));
        wait(&mut rt, 0.0, 0.2);
        assert_eq!(rt.state.curtain.shown, Shown::Closing(Leave::Close));
        wait(&mut rt, 1.0, 2.0);
        assert_eq!(rt.state.curtain.shown, Shown::Away);
        rt.update(|s, _| closed(s));
        rt.update(|s, tx| seen(s, true, tx));
        assert_eq!(rt.state.curtain.shown, Shown::Opening);
        wait(&mut rt, 10.0, 2.0);
        assert_eq!(rt.state.curtain.shown, Shown::Open);
    }

    #[test]
    #[cfg(windows)]
    fn a_minimized_window_opens_with_the_effect_as_it_comes_back() {
        let mut rt = window();
        rt.update(minimize);
        assert_eq!(rt.state.curtain.shown, Shown::Closing(Leave::Minimize));
        rt.update(close);
        rt.update(minimize);
        assert_eq!(rt.state.curtain.shown, Shown::Closing(Leave::Close), "closing goes further");
        rt.state.curtain.shown = Shown::Closing(Leave::Minimize);
        wait(&mut rt, 0.0, 2.0);
        assert_eq!(rt.state.curtain.shown, Shown::Away);
        rt.update(|s, tx| seen(s, true, tx));
        assert_eq!(rt.state.curtain.shown, Shown::Opening);
    }

    #[test]
    #[cfg(windows)]
    fn a_window_wanted_again_stays() {
        let mut rt = window();
        rt.update(close);
        rt.update(|s, _| stay(s));
        wait(&mut rt, 0.0, 2.0);
        assert_eq!(rt.state.curtain.shown, Shown::Open);
    }

    #[test]
    fn a_window_with_the_systems_frame_goes_at_once() {
        let mut rt = window();
        rt.update(|s, tx| {
            s.frame = Frame::Native;
            assert_eq!(asked(s, tx), CloseResponse::Close);
        });
    }

    #[test]
    fn the_effects_shader_is_found() {
        assert!(shader().is_some());
    }
}

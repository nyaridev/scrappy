//! Page: what every page has around it: it scrolls, its content stays readable in a wide window, and it's found again as
//! it was left.

// ── Imports ───────────────────────────────
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use iro_ui::rune::{El, ScrollSpec, Tx, col};
use iro_ui::style::Look;

use crate::app::{App, View};
use crate::theme::px;

// ── Constants ─────────────────────────────
/// How wide a page's content gets, in points: one with tiles, and one to read down.
pub const WIDE: f32 = 1120.0;
pub const COLUMN: f32 = 760.0;

// ── Types ─────────────────────────────────
/// How far down each page is.
pub type Scrolled = Rc<RefCell<HashMap<View, f32>>>;

// ── Private helpers ───────────────────────
fn key(view: View) -> String {
    format!("page-{view:?}")
}

// ── Public API ────────────────────────────
/// The page of `view`, scrolling, its `parts` under each other and at most `widest`.
pub fn scrolling(s: &App, look: &Look, view: View, widest: f32, parts: Vec<El>) -> El {
    let gap = px(look, "--iro-space-4");
    let column =
        col().w_full().max_w(widest + gap * 2.0).px(gap).pt(px(look, "--iro-space-2")).pb(px(look, "--iro-space-6"));
    scroller(s, view).items_center().child(column.gap(gap).children(parts))
}

/// What scrolls on the page of `view`; it's as far down as it was left when the page opens again.
pub fn scroller(s: &App, view: View) -> El {
    let scrolled = s.scrolled.clone();
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .on_scroll_offset(move |at| _ = scrolled.borrow_mut().insert(view, at.offset[1]))
        .key(key(view))
}

/// Another list took the page's place: it starts at its top.
pub fn to_top(view: View, tx: &mut Tx) {
    tx.scroll_to_instant(key(view), 0.0, 0.0);
}

/// Scrolls the page that just opened to where it was.
pub fn poll(s: &mut App, tx: &mut Tx) {
    if !std::mem::take(&mut s.arrived) {
        return;
    }
    let at = s.scrolled.borrow().get(&s.view).copied().unwrap_or(0.0);
    if at > 0.0 {
        tx.scroll_to_instant(key(s.view), 0.0, at);
    }
}

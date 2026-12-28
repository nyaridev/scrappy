//! Readout: a bar chart whose box of values fades in and out beside its bar, and glides from bar to bar.

// ── Imports ───────────────────────────────
use iro_ui::rune::El;
use iro_ui::style::Look;

use crate::motion;

// ── Public API ────────────────────────────
/// `chart`, a built `BarChart`, with a calm readout; `open` while it shows one.
// shortcut: iro-ui 1.1.4 keeps its closed readout as an empty box at the plot's corner, and Rune moves what's the same
// element to its new place: it flew in from there and back. Here it's an element only while it's open. It's found by its
// role, so drop this once iro-ui's readout fades in place.
pub fn calm(look: &Look, mut chart: El, open: bool) -> El {
    settle(look, &mut chart, open);
    chart
}

// ── Private helpers ───────────────────────
fn settle(look: &Look, part: &mut El, open: bool) -> bool {
    let Some(at) = part.children.iter().position(|child| child.role_name() == "status") else {
        return part.children.iter_mut().any(|child| settle(look, child, open));
    };
    let readout = part.children.remove(at);
    if open {
        part.children.insert(at, motion::fade(look, readout).key("readout"));
    }
    true
}

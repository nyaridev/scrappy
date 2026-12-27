//! Room: how many tiles fit beside each other. The view runs again on a resize only when such a number changes: between
//! those, the tiles stretch by themselves.

// ── Imports ───────────────────────────────
use std::cell::{Cell, RefCell};

use iro_ui::rune::{El, GridTrack, el};

// ── Types ─────────────────────────────────
/// The window's width, and what the view took from it.
pub struct Room {
    width: Cell<f32>,
    height: Cell<f32>,
    asked: RefCell<Vec<Asked>>,
}

#[derive(Clone, Copy)]
struct Asked {
    /// What's beside the tiles, how wide they may get together, and one's least width with its gap.
    beside: f32,
    widest: f32,
    least: f32,
    gap: f32,
    columns: usize,
}

// ── Private helpers ───────────────────────
fn fitting(width: f32, asked: &Asked) -> usize {
    let room = (width - asked.beside).min(asked.widest);
    (((room + asked.gap) / (asked.least + asked.gap)).floor() as usize).max(1)
}

// ── Public API ────────────────────────────
impl Default for Room {
    fn default() -> Room {
        Room { width: Cell::new(1200.0), height: Cell::new(780.0), asked: RefCell::default() }
    }
}

impl Room {
    /// The view starts over.
    pub fn begin(&self) {
        self.asked.borrow_mut().clear();
    }

    /// How many tiles at least `least` wide fit, `gap` apart, in the window without `beside`, together at most `widest`.
    pub fn columns(&self, beside: f32, widest: f32, least: f32, gap: f32) -> usize {
        let mut asked = Asked { beside, widest, least, gap, columns: 0 };
        asked.columns = fitting(self.width.get(), &asked);
        self.asked.borrow_mut().push(asked);
        asked.columns
    }

    /// Whether the window is narrower than `width`.
    pub fn under(&self, width: f32) -> bool {
        // Two halves of it only fit from there on.
        self.columns(0.0, width, width / 2.0, 0.0) < 2
    }

    /// The window's width, for the height of rows not drawn yet; `columns` says when the view runs again.
    pub fn width(&self) -> f32 {
        self.width.get()
    }

    /// The window's height, for what opens over it: the view runs at each step of a resize then.
    pub fn height(&self) -> f32 {
        self.height.get()
    }

    /// The window has another size: says whether the view has to run for it.
    pub fn resize(&self, width: f32, height: f32) -> bool {
        self.width.set(width);
        self.height.set(height);
        self.asked.borrow().iter().any(|asked| fitting(width, asked) != asked.columns)
    }
}

/// Tiles beside each other in `columns` of one width.
pub fn tiles(columns: usize, gaps: (f32, f32), tiles: Vec<El>) -> El {
    el().w_full().grid_columns(&vec![GridTrack::new(0.0, 1.0); columns]).gaps(gaps.0, gaps.1).children(tiles)
}

#[cfg(test)]
mod tests {
    use super::Room;

    #[test]
    fn the_view_runs_again_only_when_a_number_changes() {
        let room = Room::default();
        assert_eq!(room.columns(40.0, 700.0, 100.0, 10.0), 6);
        assert!(!room.under(1000.0));
        assert!(!room.resize(1100.0, 780.0));
        assert!(!room.resize(1001.0, 780.0));
        assert!(room.resize(999.0, 780.0), "narrow now");
        room.begin();
        assert!(room.under(1000.0));
        assert_eq!(room.columns(40.0, 700.0, 100.0, 10.0), 6);
        assert!(!room.resize(710.0, 780.0));
        assert!(room.resize(680.0, 780.0), "a tile less");
    }
}

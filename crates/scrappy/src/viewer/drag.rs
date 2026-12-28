//! Drag: the places the picture is sent to while the bar is dragged. Only the frame at such a place shows, never one on
//! the way there, so a file that takes long for each shows fewer of them.

// ── Types ─────────────────────────────────
/// A drag along the bar.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    /// Where the pointer is, in seconds.
    pub to: f64,
    /// Where the picture was last sent.
    sent: Option<f64>,
}

// ── Public API ────────────────────────────
impl Drag {
    pub fn at(to: f64) -> Drag {
        Drag { to, sent: None }
    }

    /// Where the picture goes now, if anywhere. While the bar is `held` it's sent on only once it isn't `busy` getting to
    /// a place: sent on before that, it would never show anything. The first place and the last one don't wait.
    pub fn next(&mut self, busy: bool, held: bool) -> Option<f64> {
        let waits = busy && held && self.sent.is_some();
        if waits || self.sent == Some(self.to) {
            return None;
        }
        self.sent = Some(self.to);
        self.sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drags to a new place every 10 ms and lets go. A place takes `takes` steps to get to. Returns what was shown.
    fn shown(places: &[f64], takes: usize) -> Vec<f64> {
        let (mut drag, mut under_way, mut shown) = (Drag::at(places[0]), None::<(f64, usize)>, Vec::new());
        for step in 0..places.len() + takes + 1 {
            if let Some((at, _)) = under_way.take_if(|(_, since)| step - *since >= takes) {
                shown.push(at);
            }
            drag.to = places[step.min(places.len() - 1)];
            if let Some(at) = drag.next(under_way.is_some(), step < places.len()) {
                under_way = Some((at, step));
            }
        }
        shown
    }

    #[test]
    fn a_click_goes_there_once() {
        let mut drag = Drag::at(20.0);
        assert_eq!(drag.next(true, true), Some(20.0), "what was under way before isn't waited for");
        assert_eq!(drag.next(true, true), None);
        assert_eq!(drag.next(true, false), None, "letting go at the same place changes nothing");
        assert_eq!(drag.next(false, false), None);
    }

    #[test]
    fn a_drag_shows_places_in_their_order_and_ends_at_the_last() {
        let ahead: Vec<f64> = (0..50).map(f64::from).collect();
        let back: Vec<f64> = ahead.iter().rev().copied().collect();
        for takes in [1, 3, 20, 200] {
            let (on, off) = (shown(&ahead, takes), shown(&back, takes));
            assert!(on.is_sorted() && off.iter().rev().is_sorted(), "{takes}: {on:?} {off:?}");
            assert_eq!((on.last(), off.last()), (Some(&49.0), Some(&0.0)), "{takes}");
            // One at a time, each seen to its end, but the last goes ahead of what's under way.
            assert!(on.len() >= 49 / takes.max(1), "{takes}: {on:?}");
        }
    }
}

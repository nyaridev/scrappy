//! Ends: a button without an edge of its own at the end of a line. Its words or its icon end where the line does, as the
//! cards and tiles around it do; the room that's pressed goes on past that.

// ── Imports ───────────────────────────────
use iro_ui::rune::El;
use iro_ui::{IconSize, Within};

use crate::theme::px;

// ── Public API ────────────────────────────
/// `button`, a small ghost one, last in its line.
pub fn words_end(within: &impl Within, button: El) -> El {
    // Its padding and its border, which doesn't show.
    button.mr(-px(within, "--iro-control-pad-sm") - 1.0)
}

/// `button`, an icon alone in this size, or a row of those, last in its line.
pub fn icon_end(within: &impl Within, size: IconSize, button: El) -> El {
    let size = if size == IconSize::Sm { "sm" } else { "md" };
    let [side, icon] = ["control", "control-icon"].map(|part| px(within, &format!("--iro-{part}-{size}")));
    button.mr((icon - side) / 2.0)
}

/// `button`, a small one in a line of words: the line stays as tall as its words.
pub fn low(within: &impl Within, button: El) -> El {
    button.my(-px(within, "--iro-space-1"))
}

#[cfg(test)]
mod tests {
    use iro_ui::rune::{Env, Runtime};

    use crate::app::{App, View};
    use crate::{fake, shell};

    /// Presses `past` points right of `end`, where the line of the button `key` ends.
    fn pressed(view: View, key: &str, end: f32, past: f32) -> App {
        let mut rt = Runtime::new(App { view, ..fake::app() }, shell::view, (1200.0, 780.0), Env::new(false, 1.0));
        rt.frame(0.0);
        let (_, y) = rt.find(key).expect("it's drawn");
        rt.pointer_move(end + past, y);
        rt.pointer_down(end + past, y);
        rt.pointer_up(end + past, y);
        rt.frame(0.1);
        rt.state
    }

    #[test]
    fn a_press_past_the_end_of_the_line_counts() {
        assert_eq!(pressed(View::Home, "home-gallery", 1160.0, 8.0).view, View::Gallery);
        assert_eq!(pressed(View::Home, "home-gallery", 1160.0, 14.0).view, View::Home, "that's beside the button");
        assert!(pressed(View::Gallery, "find-duplicates", 1184.0, 6.0).duplicates.is_some());
    }
}

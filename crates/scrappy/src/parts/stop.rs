//! Stop: a running job's button. A job takes a moment to wind down, so the click shows at once: "Stopping", until the job
//! ends and the page takes the button away.

// ── Imports ───────────────────────────────
use iro_ui::{Button, icons};
use scrappy_core::jobs::JobId;

use crate::app::App;
use crate::reports;

// ── Public API ────────────────────────────
/// Stop for job `id`.
pub fn stop_button(s: &App, id: JobId) -> Button {
    let stopping = s.reports.stopping(id);
    Button::new(if stopping { "Stopping" } else { "Stop" })
        .key(format!("stop-{id}"))
        .icon(&icons::STOP)
        .loading(stopping)
        .on_press(move |s: &mut App| reports::stop(s, id))
}

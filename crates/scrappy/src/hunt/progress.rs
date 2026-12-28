//! Progress: a hunt under the form: its state, the images saved, its sources done and failed, the duplicates removed
//! (ADR-0027), its folder, and a line for each source (ADR-0024).

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, col, row};
use iro_ui::style::Look;
use iro_ui::{Button, DotTone, IconSize, ProgressBar, ProgressTone, Pulse, Size, StatusDot, icons, tooltip};
use scrappy_core::hunt::{HuntSource, SourceState};

use super::{Hunt, Stage};
use crate::app::App;
use crate::parts::ends::{icon_end, low};
use crate::parts::{card, files, note};
use crate::theme::{px, words};
use crate::{duplicates, format};

// ── Constants ─────────────────────────────
const NAME: f32 = 160.0;
const BAR: f32 = 110.0;
const COUNT: f32 = 76.0;

// ── Private helpers ───────────────────────
fn facts(hunt: &Hunt) -> String {
    let status = &hunt.status;
    let count = |state| status.sources.iter().filter(|source| source.state == state).count() as u64;
    let (done, failed) = (count(SourceState::Done), count(SourceState::Failed));
    let saved: u32 = status.sources.iter().map(|source| source.saved).sum();
    let state = match hunt.stage {
        _ if status.removing => "Removing duplicates",
        Stage::Running => "Hunting",
        Stage::Done => "Finished",
        Stage::Stopped => "Stopped",
        Stage::Failed => "Failed",
    };
    let sources = match hunt.stage {
        Stage::Running => format!("{done} of {} done", format::count(status.sources.len() as u64, "source", false)),
        _ => format!("{} done", format::count(done, "source", false)),
    };
    format::facts([
        Some(state.into()),
        Some(format!("{} saved", format::count(saved.into(), "image", false))),
        Some(sources),
        (failed > 0).then(|| format!("{failed} failed")),
        status.removed.map(|removed| format!("{} removed", format::count(removed.into(), "duplicate", false))),
    ])
}

/// Where a source is, in words.
fn says(source: &HuntSource) -> String {
    match source.state {
        SourceState::Waiting => "Waiting".into(),
        SourceState::Searching => "Searching".into(),
        SourceState::Reading => format!("Reading {} of {} results", source.read, source.found),
        SourceState::Done if source.found == 0 => "No results".into(),
        SourceState::Done => "Done".into(),
        SourceState::Failed => source.problem.clone().unwrap_or("Failed".into()),
        SourceState::Stopped => "Stopped".into(),
    }
}

fn line(look: &Look, source: &HuntSource) -> El {
    let (dot, bar) = match source.state {
        SourceState::Waiting => (DotTone::Neutral, ProgressTone::Accent),
        SourceState::Searching | SourceState::Reading => (DotTone::Info, ProgressTone::Accent),
        SourceState::Done => (DotTone::Success, ProgressTone::Success),
        SourceState::Failed => (DotTone::Danger, ProgressTone::Danger),
        SourceState::Stopped => (DotTone::Warning, ProgressTone::Accent),
    };
    let dot = StatusDot::new(dot);
    let active = matches!(source.state, SourceState::Searching | SourceState::Reading);
    let dot = if active { dot.pulse(Pulse::Steady) } else { dot };
    let tone = if source.state == SourceState::Failed { "--iro-danger" } else { "--iro-fg-3" };
    let state = words(look, says(source), "--iro-text-sm", tone).truncate();
    let state = match &source.problem {
        Some(problem) => tooltip(state, problem.as_str()),
        None => state,
    };
    // An engine that's asked gives everything at once.
    let share = (source.state != SourceState::Searching).then(|| source.saved as f32 / source.limit.max(1) as f32);
    let bar = ProgressBar::new(share).small(true).tone(bar).label(format!("{}: images saved", source.name));
    let count = note(look, format!("{} of {}", source.saved, source.limit));
    let name = words(look, source.name.as_str(), "--iro-text-sm", "--iro-fg").truncate();
    row()
        .w_full()
        .gap(px(look, "--iro-space-3"))
        .items_center()
        .role("listitem")
        .key(format!("source-{}", source.name))
        .child(dot.build(look).a11y_hidden())
        .child(row().w(NAME).child(name))
        .child(row().grow(1.0).min_w(0.0).child(state))
        .child(row().w(BAR).child(bar.build(look).w_full()))
        .child(row().w(COUNT).justify_end().child(count))
}

// ── Public API ────────────────────────────
pub(super) fn view(look: &Look, hunt: &Hunt) -> El {
    let gap = px(look, "--iro-space-3");
    let bar = (hunt.stage == Stage::Running).then(|| {
        let share =
            hunt.progress.as_ref().and_then(|p| Some(p.done as f32 / p.total.filter(|total| *total > 0)? as f32));
        let label = if hunt.status.removing { "Removing duplicates" } else { "Images saved" };
        ProgressBar::new(share).label(label).build(look).w_full()
    });
    let folder = words(look, hunt.folder.as_str(), "--iro-text-sm", "--iro-fg-3").truncate().selectable(true);
    let head = row().w_full().gap(gap).items_center();
    let head = head.child(words(look, facts(hunt), "--iro-text-sm", "--iro-fg"));
    let head = head.child(row().grow(1.0).min_w(0.0).child(folder));
    let show = files::show_button(&hunt.folder).key("show-hunt").build(look);
    let saved: u32 = hunt.status.sources.iter().map(|source| source.saved).sum();
    let find = (hunt.stage == Stage::Done && saved > 1).then(|| {
        let folder = hunt.folder.clone();
        let find = Button::new("Find duplicates").key("hunt-duplicates").size(Size::Sm).icon(&icons::DUPLICATE);
        find.on_press(move |s: &mut App| duplicates::open(s, Some(folder.clone()))).build(look)
    });
    let head = match find {
        Some(find) => head.child(show).child(find),
        None => head.child(low(look, icon_end(look, IconSize::Sm, show))),
    };
    let sources = hunt.status.sources.iter().map(|source| line(look, source));
    let sources = (!hunt.status.sources.is_empty())
        .then(|| col().w_full().gap(gap).role("list").label("Sources").children(sources));
    card(look, bar.into_iter().chain([head]).chain(sources).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn adds_up_the_sources() {
        let hunt = |stage| Hunt { id: 1, folder: String::new(), stage, status: fake::hunt_status(), progress: None };
        assert_eq!(facts(&hunt(Stage::Running)), "Hunting · 96 images saved · 1 of 6 sources done · 1 failed");
        let mut done = hunt(Stage::Done);
        done.status.removed = Some(1);
        assert_eq!(facts(&done), "Finished · 96 images saved · 1 source done · 1 failed · 1 duplicate removed");
    }
}

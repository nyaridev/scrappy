//! View: the Downloads page: every download in one list, newest first (ADR-0018), those of one page alone if asked, and
//! Clear all for the finished ones it shows.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{El, GrowthSpec, col, row};
use iro_ui::style::Look;
use iro_ui::{Button, EmptyState, Segmented, SegmentedOption, SegmentedSize, Size, Variant, icons};
use scrappy_core::jobs::JobId;
use scrappy_core::media::{DownloadSource, DownloadState};

use super::{clear, queue};
use crate::app::{App, View};
use crate::parts::ends::words_end;
use crate::shell::center;
use crate::shell::page::{COLUMN, scrolling};
use crate::theme::px;

// ── Constants ─────────────────────────────
const SOURCES: [(DownloadSource, &str); 5] = [
    (DownloadSource::Download, "Download"),
    (DownloadSource::Grab, "Grab"),
    (DownloadSource::Scrape, "Scrape"),
    (DownloadSource::Hunt, "Hunt"),
    (DownloadSource::Extension, "Extension"),
];

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Rc<Look>) -> El {
    let from = s.downloads.from;
    let name = SOURCES.iter().find(|(source, _)| Some(*source) == from).map_or("All", |(_, name)| name);
    let shown: Vec<_> = s.downloads.entries.iter().filter(|e| from.is_none_or(|from| e.source == from)).collect();
    let finished = shown.iter().any(|e| !matches!(e.state, DownloadState::Queued | DownloadState::Running));

    let options: Vec<_> = std::iter::once("All").chain(SOURCES.map(|(_, name)| name)).collect();
    let options: Vec<_> = options.into_iter().map(|name| SegmentedOption::new(name, name)).collect();
    let filter = Segmented::new("downloads-from", &options, name).size(SegmentedSize::Sm).label("Show downloads from");
    let filter = filter.on_pick(|s: &mut App, picked| {
        s.downloads.from = SOURCES.iter().find(|(_, name)| *name == picked).map(|(source, _)| *source);
    });
    let clear = Button::new("Clear all").key("clear-downloads").size(Size::Sm).variant(Variant::Ghost);
    let clear = finished.then(|| words_end(&**look, clear.on_press(clear_shown).build(&**look)));
    let bar = row().w_full().flex_wrap().gap(px(&**look, "--iro-space-2")).items_center().justify_between();
    // As tall without its button.
    let bar = bar.min_h(px(&**look, "--iro-control-sm")).child(filter.build(&**look)).children(clear);

    if shown.is_empty() {
        let title = if from.is_some() { format!("No downloads from {name}") } else { "No downloads".into() };
        let empty = EmptyState::new(title).icon(&icons::TRAY_IN).build(&**look);
        let gap = px(&**look, "--iro-space-4");
        let bar = col().w_full().max_w(COLUMN + gap * 2.0).px(gap).pt(gap / 2.0).child(bar);
        return col().w_full().grow(1.0).min_h(0.0).items_center().child(bar).child(center(look, empty));
    }
    let ids: Rc<[JobId]> = shown.iter().map(|entry| entry.id).collect();
    let (keys, own) = (ids.clone(), look.clone());
    let list = col().w_full().role("list").label("Downloads").growth(GrowthSpec::default()).key("downloads");
    // The first row's own room is part of the gap over it.
    let list = list.mt(-px(&**look, "--iro-space-2")).virtual_rows(
        ids.len(),
        queue::ROW,
        move |_: &App, i| keys[i].to_string().into(),
        move |s: &App, i| s.downloads.of(ids[i]).map_or_else(col, |entry| queue::line(s, &own, entry, 2)),
    );
    scrolling(s, look, View::Downloads, COLUMN, vec![bar, list])
}

fn clear_shown(s: &mut App) {
    clear(s, s.downloads.from);
}

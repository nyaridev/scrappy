//! Home: what's being downloaded now and the latest files, under the library's totals; then the last 30 days, and what
//! types and sites it holds.

// ── Imports ───────────────────────────────

use iro_ui::rune::{El, Tx, col, el, row};
use iro_ui::style::Look;
use iro_ui::{
    BarChart, Button, ChartPart, ChartSeries, DonutChart, EmptyState, SectionTitle, Size, Spinner, Stat, Variant, icons,
};
use scrappy_core::library::{self, Day, NsfwShow, RecentDownload, Stats};

use crate::app::{self, App, View};
use crate::downloads::queue;
use crate::format;
use crate::motion;
use crate::parts::ends::words_end;
use crate::parts::leaving::{self, Leaving};
use crate::parts::room::tiles;
use crate::parts::{calm, card, head, kind, no_downloads, note, titled};
use crate::shell::center;
use crate::shell::page::{WIDE, scrolling};
use crate::theme::px;
use crate::wake::Wake;

mod tile;

// ── Constants ─────────────────────────────
const RECENT: u32 = 8;
/// How many running downloads it lists; the rest are a click away.
const ACTIVE: usize = 4;
const TOP_SITES: usize = 6;
const WEEK: usize = 7;
/// Read again at most this often, in seconds: a grab of a thousand files ends a thousand times.
const RELOAD_EVERY: f64 = 1.0;
const TILE: f32 = 240.0;
/// A window narrower than this has the numbers in two rows.
const NARROW: f32 = 640.0;
const CHART: f32 = 150.0;

// ── Types ─────────────────────────────────
type Read = (Stats, Vec<RecentDownload>);

#[derive(Default)]
pub struct State {
    pub stats: Option<Stats>,
    pub recent: Vec<RecentDownload>,
    /// The library changed since it was read.
    stale: bool,
    loading: bool,
    read_at: f64,
    /// Files that fade before what was read last shows.
    leaving: Option<Leaving<Read>>,
    /// Why the last read failed.
    error: Option<String>,
    /// The bar and the part the pointer is on.
    day: Option<usize>,
    part: Option<usize>,
    site: Option<usize>,
}

// ── Private helpers ───────────────────────
/// The files and bytes of some days together.
fn total(days: &[Day]) -> (u64, u64) {
    days.iter().fold((0, 0), |(files, bytes), day| (files + u64::from(day.files), bytes + day.bytes))
}

fn take(home: &mut State, (stats, recent): Read) {
    (home.stats, home.recent, home.error) = (Some(stats), recent, None);
}

fn land(s: &mut App, read: Result<Read, String>, tx: &mut Tx) {
    (s.home.loading, s.home.read_at, s.home.leaving) = (false, tx.clock(), None);
    match read {
        Ok(read) => {
            let (old, new) = (&s.home.recent, &read.1);
            let gone = leaving::gone(old.iter().map(|file| &*file.path), new.iter().map(|file| &*file.path));
            // A newer file pushes the oldest out, which isn't hiding it.
            let newer = new.first().is_none_or(|first| old.iter().all(|file| file.path != first.path));
            if gone.is_empty() || newer || s.settings.preferences.nsfw.show != NsfwShow::Hide {
                return take(&mut s.home, read);
            }
            s.home.leaving = Some(Leaving::new(gone, read, tx));
        }
        Err(why) => s.home.error = Some(why),
    }
}

fn load(s: &mut App) {
    (s.home.loading, s.home.stale) = (true, false);
    let nsfw = s.settings.preferences.nsfw;
    s.backend.run(
        move |services| {
            let root = services.library()?;
            Ok((library::stats(&root)?, library::recent(&root, RECENT, nsfw)?))
        },
        land,
    );
}

/// The library's numbers, each with its size under it.
fn totals(s: &App, look: &Look, stats: &Stats) -> El {
    let gap = px(look, "--iro-space-4");
    let [today, week, month] =
        [1, WEEK, stats.days.len()].map(|n| total(&stats.days[stats.days.len().saturating_sub(n)..]));
    let stat = |icon, label: &str, (files, bytes): (u64, u64)| {
        Stat::new(label, format::number(files)).icon(icon).hint(format::bytes(bytes)).plain().build(look)
    };
    let cells = vec![
        stat(&icons::FOLDER, "Library", (stats.files.into(), stats.bytes)),
        stat(&icons::SUN, "Today", today),
        stat(&icons::CLOCK, "Last 7 days", week),
        stat(&icons::CALENDAR, "Last 30 days", month),
    ];
    let columns = if s.room.under(NARROW) { 2 } else { 4 };
    card(look, vec![tiles(columns, (gap, gap), cells)])
}

/// What's running and waiting, as the Downloads page shows it.
fn active(s: &App, look: &Look) -> Option<El> {
    let busy = s.downloads.busy();
    if busy == 0 {
        return None;
    }
    let more = if busy > ACTIVE { format!("{} more", busy - ACTIVE) } else { "All downloads".into() };
    let all = Button::new(more).key("home-downloads").size(Size::Sm).variant(Variant::Ghost);
    let all = all.on_press(|s: &mut App| app::show(s, View::Downloads)).build(look);
    let rows = s.downloads.active().take(ACTIVE).map(|entry| queue::line(s, look, entry, 1));
    let list = queue::list(look, "Downloading now", rows);
    let title = SectionTitle::new("Downloading now").icon(&icons::TRAY_IN);
    Some(titled(look, title, Some(words_end(look, all)), vec![list]))
}

fn month(s: &App, look: &Look, stats: &Stats) -> El {
    let days = &stats.days;
    let month = total(days);
    let facts = format::facts([Some(format::count(month.0, "file", false)), Some(format::bytes(month.1))]);
    let chart = BarChart::new(
        "home-days",
        "Downloads per day, last 30 days",
        days.iter().map(|day| format::day(&day.day)),
        vec![ChartSeries::new("Downloads", days.iter().map(|day| f64::from(day.files)))],
    );
    let chart = chart.height(CHART).active(s.home.day).on_active(|s: &mut App, day| s.home.day = day);
    let title = SectionTitle::new("Last 30 days").icon(&icons::CALENDAR);
    titled(look, title, Some(note(look, facts)), vec![calm(look, chart.build(look), s.home.day.is_some())])
}

fn recent(s: &App, look: &Look) -> El {
    let gap = px(look, "--iro-space-4");
    let columns = s.room.columns(gap * 2.0, WIDE, TILE, gap);
    // Whole rows only.
    let shown = (s.home.recent.len() / columns).max(1) * columns;
    let all = Button::new("Gallery").key("home-gallery").size(Size::Sm).variant(Variant::Ghost);
    let all = all.on_press(|s: &mut App| app::show(s, View::Gallery)).build(look);
    let mut cells: Vec<El> = s.home.recent.iter().take(shown).map(|file| tile::recent(s, look, file)).collect();
    cells.resize_with(cells.len().max(columns), el);
    let title = SectionTitle::new("Recent").icon(&icons::CLOCK);
    col()
        .w_full()
        .gap(px(look, "--iro-space-1"))
        .child(head(look, title, Some(words_end(look, all))))
        .child(tiles(columns, (gap, gap), cells).role("list").label("Recent downloads"))
}

fn types(s: &App, look: &Look, stats: &Stats) -> El {
    let parts = stats.kinds.iter().map(|each| ChartPart::new(kind(&each.name).label, each.bytes as f64)).collect();
    let chart = DonutChart::new("Library size by type", parts)
        .center_value(format::bytes(stats.bytes))
        .center_label("Size")
        .size(140.0)
        .format(|bytes| format::bytes(bytes as u64))
        .active(s.home.part)
        .on_active(|s: &mut App, part| s.home.part = part);
    // At once: the words in its middle would slide to their new width.
    let chart = chart.build(look).instant_changes();
    titled(look, SectionTitle::new("Types").icon(&icons::LAYERS), None, vec![chart])
}

fn sites(s: &App, look: &Look, stats: &Stats) -> El {
    let top = &stats.sites[..stats.sites.len().min(TOP_SITES)];
    let chart = BarChart::new(
        "home-sites",
        "Downloads per site",
        top.iter().map(|site| site.name.clone()),
        vec![ChartSeries::new("Downloads", top.iter().map(|site| f64::from(site.files)))],
    );
    let chart = chart.horizontal(true).active(s.home.site).on_active(|s: &mut App, site| s.home.site = site);
    let chart = calm(look, chart.build(look), s.home.site.is_some());
    titled(look, SectionTitle::new("Sites").icon(&icons::GLOBE), None, vec![chart])
}

// ── Public API ────────────────────────────
/// A job ended or the library changed: the numbers are read again.
pub fn changed(s: &mut App) {
    s.home.stale = true;
}

/// The user said whether a file is NSFW. With `hides` it goes, and another takes its place.
pub fn mark(s: &mut App, path: &str, nsfw: bool, hides: bool) {
    for file in s.home.recent.iter_mut().filter(|file| file.path == path) {
        file.nsfw = nsfw;
    }
    // What's being read may not know it yet.
    s.home.stale |= hides || s.home.loading;
    if hides {
        s.home.read_at = f64::NEG_INFINITY;
    }
}

/// Reads the library when it changed, while the page shows. Says whether the page changed.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let next = leaving::next(&mut s.home.leaving, Wake::Home, now, tx);
    let changed = next.is_some();
    if let Some(next) = next {
        take(&mut s.home, next);
    }
    reload(s, now, tx);
    changed
}

fn reload(s: &mut App, now: f64, tx: &mut Tx) {
    let first = s.home.stats.is_none() && s.home.error.is_none();
    let busy = s.home.loading || s.home.leaving.is_some();
    if s.view != View::Home || !s.ready() || busy || !(s.home.stale || first) {
        return;
    }
    let left = s.home.read_at + RELOAD_EVERY - now;
    if !first && left > 0.0 {
        return Wake::Home.after(tx, left);
    }
    load(s);
}

pub fn view(s: &App, look: &Look) -> El {
    if let Some(why) = &s.home.error {
        let failed = EmptyState::new("Couldn't read the library").icon(&icons::ALERT_CIRCLE).text(why.as_str());
        return center(look, failed.build(look));
    }
    // A new library's first download shows before its first file does.
    let active = active(s, look);
    let Some(stats) = &s.home.stats else {
        return center(look, Spinner::new().build(look));
    };
    if stats.files == 0 && active.is_none() {
        return center(look, no_downloads(look));
    }
    let gap = px(look, "--iro-space-4");
    let types = (stats.files > 0).then(|| types(s, look, stats).grow(1.0));
    let beside = row().w_full().gap(gap).items_stretch().children(types);
    let beside = beside.children((!stats.sites.is_empty()).then(|| sites(s, look, stats).grow(1.0)));
    let recent = (!s.home.recent.is_empty()).then(|| recent(s, look));
    // It opens and closes over the files, so they don't jump. Its room under it goes with it.
    let active = motion::fold(look, "home-active", active.map(|active| col().w_full().pb(gap).child(active)));
    let first = col().w_full().child(active).children(recent);
    let parts = vec![totals(s, look, stats), first, month(s, look, stats), beside];
    scrolling(s, look, View::Home, WIDE, parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn a_library_that_cant_be_read_is_read_again_only_once_it_changed() {
        let mut s = fake::app();
        (s.view, s.home) = (View::Home, State::default());
        let mut tx = Tx::default();
        poll(&mut s, 10.0, &mut tx);
        assert!(s.home.loading, "the first read");
        land(&mut s, Err("It's locked".into()), &mut tx);
        poll(&mut s, 20.0, &mut tx);
        assert!(!s.home.loading);
        changed(&mut s);
        poll(&mut s, 30.0, &mut tx);
        assert!(s.home.loading);
    }
}

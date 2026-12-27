//! Home: the library at a glance: its totals over the last 30 days per day, the latest downloads as tiles, and what
//! types and sites it holds.

// ── Imports ───────────────────────────────
use std::time::Duration;

use iro_ui::rune::{El, Tx, col, el, row};
use iro_ui::style::Look;
use iro_ui::{
    BarChart, Button, ChartPart, ChartSeries, DonutChart, EmptyState, SectionTitle, Size, Spinner, Stat, Variant, icons,
};
use scrappy_core::library::{self, Day, RecentDownload, Stats};

use crate::app::{self, App, View};
use crate::format;
use crate::parts::room::tiles;
use crate::parts::{card, head, kind, note};
use crate::shell::center;
use crate::shell::page::{WIDE, scrolling};
use crate::theme::px;

mod tile;

// ── Constants ─────────────────────────────
const RECENT: u32 = 8;
const TOP_SITES: usize = 6;
const WEEK: usize = 7;
/// Read again at most this often, in seconds: a grab of a thousand files ends a thousand times.
const RELOAD_EVERY: f64 = 1.0;
const TILE: f32 = 240.0;
const CHART: f32 = 150.0;

// ── Types ─────────────────────────────────
#[derive(Default)]
pub struct State {
    pub stats: Option<Stats>,
    pub recent: Vec<RecentDownload>,
    /// The library changed since it was read.
    stale: bool,
    loading: bool,
    read_at: f64,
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

fn load(s: &mut App) {
    (s.home.loading, s.home.stale) = (true, false);
    s.backend.run(
        |services| {
            let root = services.library()?;
            Ok((library::stats(&root)?, library::recent(&root, RECENT)?))
        },
        |s, read: Result<_, String>, tx| {
            (s.home.loading, s.home.read_at) = (false, tx.clock());
            match read {
                Ok((stats, recent)) => (s.home.stats, s.home.recent) = (Some(stats), recent),
                Err(why) => s.fail("Couldn't read the library", why, tx),
            }
        },
    );
}

fn totals(s: &App, look: &Look, stats: &Stats) -> El {
    let gap = px(look, "--iro-space-4");
    let stat = |icon, label: &str, value: String| Stat::new(label, value).icon(icon).plain();
    let ([today, week], days) =
        ([1, WEEK].map(|n| total(&stats.days[stats.days.len().saturating_sub(n)..])), &stats.days);
    let cells = vec![
        stat(&icons::FILE, "Files", format::number(stats.files.into())).build(look),
        stat(&icons::FOLDER, "Size", format::bytes(stats.bytes)).build(look),
        stat(&icons::SUN, "Today", format::number(today.0)).hint(format::bytes(today.1)).build(look),
        stat(&icons::CALENDAR, "Last 7 days", format::number(week.0)).hint(format::bytes(week.1)).build(look),
    ];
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
    card(look, vec![tiles(4, (gap, gap), cells), head(look, title, Some(note(look, facts))), chart.build(look)])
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
        .gap(px(look, "--iro-space-3"))
        .child(head(look, title, Some(all)))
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
    card(look, vec![SectionTitle::new("Types").icon(&icons::LAYERS).build(look), chart.build(look)])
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
    card(look, vec![SectionTitle::new("Sites").icon(&icons::GLOBE).build(look), chart.build(look)])
}

// ── Public API ────────────────────────────
/// A job ended or the library changed: the numbers are read again.
pub fn changed(s: &mut App) {
    s.home.stale = true;
}

/// Reads the library when it changed, while the page shows.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) {
    if s.view != View::Home || !s.ready() || s.home.loading || !(s.home.stale || s.home.stats.is_none()) {
        return;
    }
    let left = s.home.read_at + RELOAD_EVERY - now;
    if s.home.stats.is_some() && left > 0.0 {
        return tx.wake_after(Duration::from_secs_f64(left));
    }
    load(s);
}

pub fn view(s: &App, look: &Look) -> El {
    let Some(stats) = &s.home.stats else {
        return center(look, Spinner::new().build(look));
    };
    if stats.files == 0 {
        return center(look, EmptyState::new("No downloads yet").icon(&icons::HOME).build(look));
    }
    let gap = px(look, "--iro-space-4");
    let beside = row().w_full().gap(gap).items_stretch().child(types(s, look, stats).grow(1.0));
    let beside = beside.children((!stats.sites.is_empty()).then(|| sites(s, look, stats).grow(1.0)));
    let recent = (!s.home.recent.is_empty()).then(|| recent(s, look));
    let parts = [Some(totals(s, look, stats)), recent, Some(beside)].into_iter().flatten().collect();
    scrolling(s, look, View::Home, WIDE, parts)
}

//! View: the Scrape page: a whole site or one page, the site and a mirror's limits, how the crawl is going and where it
//! saves to, then the mirror's images and videos.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{El, TextEdit, col, row};
use iro_ui::style::Look;
use iro_ui::{
    Button, EmptyState, IconButton, IconSize, ProgressBar, Segmented, SegmentedOption, Size, TextField, Variant, icons,
};
use scrappy_core::crawl::CrawlMode;

use super::{Crawl, End, facts, limits, save, start, stop};
use crate::app::{App, View};
use crate::format;
use crate::parts::finds::{self, Owner};
use crate::parts::{self, fields, files, note, stop_button};
use crate::shell::page::scrolling;
use crate::theme::{px, words};

// ── Constants ─────────────────────────────
const MAX_DEPTH: u32 = 10;
const MAX_PAGES: u32 = 10_000;
const MAX_DELAY: f64 = 60.0;
const MAX_VIDEO_MB: u32 = 100_000;

// ── Private helpers ───────────────────────
fn form(s: &App, look: &Look) -> Vec<El> {
    let locked = s.scrape.running();
    let page = s.scrape.mode == CrawlMode::Page;
    let modes = [
        SegmentedOption::new("mirror", "Mirror site").icon(&icons::GLOBE).disabled(locked && page),
        SegmentedOption::new("page", "Save page").icon(&icons::SAVE).disabled(locked && !page),
    ];
    let mode = Segmented::new("scrape-mode", &modes, if page { "page" } else { "mirror" }).full(true).label("Mode");
    let mode = mode.on_pick(|s: &mut App, picked: &str| {
        s.scrape.mode = if picked == "page" { CrawlMode::Page } else { CrawlMode::Mirror };
    });

    let field = TextField::new("scrape-link", &s.scrape.link)
        .label("Site")
        .placeholder("https://")
        .start(&icons::LINK)
        .invalid(s.scrape.error.is_some())
        .disabled(locked)
        .on_edit(|s: &mut App| &mut s.scrape.link)
        .on_clear(|s: &mut App| s.scrape.link = TextEdit::new(""));
    let field = fields::on_enter(field.build(look), start);
    let go = Button::new(if page { "Save" } else { "Mirror" }).key("scrape").variant(Variant::Primary);
    let go = go.icon(if page { &icons::SAVE } else { &icons::GLOBE }).disabled(!s.scrape.can_start()).on_press(start);
    let running = s.scrape.crawl.as_ref().filter(|crawl| crawl.end.is_none());
    let go = match running {
        Some(crawl) => stop_button(s, crawl.started.id).on_press(stop),
        None => go.loading(s.scrape.starting),
    };
    let mut parts = vec![mode.build(look).w_full(), fields::with_button(look, field, go, s.scrape.error.as_deref())];
    if !page {
        let now = limits(s);
        let field = |label, control| fields::labelled(look, fields::NUMBER, label, None, control);
        let depth =
            fields::number(s, "scrape-depth", "Depth", now.depth, [1, MAX_DEPTH], |s, n| s.scrape.depth = Some(n));
        let pages =
            fields::number(s, "scrape-pages", "Pages", now.pages, [1, MAX_PAGES], |s, n| s.scrape.pages = Some(n));
        let seconds = f64::from(now.delay_ms) / 1000.0;
        let delay = fields::decimal(s, "scrape-delay", "Delay (s)", seconds, [0.0, MAX_DELAY], |s, seconds| {
            s.scrape.delay_ms = Some((seconds * 1000.0).round() as u32);
        });
        parts.push(
            row()
                .w_full()
                .flex_wrap()
                .gap(px(look, "--iro-space-4"))
                .child(field("Depth", depth.disabled(locked).build(look)))
                .child(field("Pages", pages.step(10.0).disabled(locked).build(look)))
                .child(field("Delay (s)", delay.step(0.1).disabled(locked).build(look))),
        );
    }
    parts
}

/// How the crawl is going and the file or folder it saves to.
fn status(look: &Look, crawl: &Crawl) -> El {
    let gap = px(look, "--iro-space-3");
    let path = crawl.started.open.clone().unwrap_or(crawl.started.folder.clone());
    let saved = words(look, path.as_str(), "--iro-text-sm", "--iro-fg-3").truncate().selectable(true);
    let open = (crawl.end == Some(End::Done) && crawl.started.open.is_some()).then(|| {
        let page = path.clone();
        let open = IconButton::new(&icons::EXTERNAL_LINK, "Open in the browser").size(IconSize::Sm).key("open-page");
        open.on_press(move |s: &mut App| files::open(s, &page)).build(look)
    });
    let line = row().w_full().gap(gap).items_center();
    let line = line.child(words(look, facts(crawl), "--iro-text-sm", "--iro-fg"));
    let line = line.child(row().grow(1.0).min_w(0.0).child(saved));
    let line = line.child(files::show_button(&path).key("show-crawl").build(look)).children(open);
    let bar = crawl.end.is_none().then(|| {
        let label = if crawl.mode == CrawlMode::Page { "Saving" } else { "Mirroring" };
        ProgressBar::new(None).small(true).label(label).build(look).w_full()
    });
    parts::card(look, vec![col().w_full().gap(gap).children(bar).child(line)])
}

/// The mirror's images and videos.
fn media(s: &App, look: &Rc<Look>, crawling: bool, layer: &mut Vec<El>) -> Vec<El> {
    let list = &s.scrape.list;
    let busy = crawling || s.scrape.busy;
    let (found, saved) = (list.found().0, list.saved());
    let state = if crawling { Some("Listing") } else { s.scrape.busy.then_some("Saving") };
    let facts = format::facts([
        state.map(Into::into),
        Some(format!("{} found", format::number(found as u64))),
        (saved > 0).then(|| format!("{} saved", format::number(saved as u64))),
    ]);
    let mut parts = vec![finds::heading(look, "Images and videos", busy, facts, None)];
    if found == 0 {
        let none = EmptyState::new("No images or videos on these pages").icon(&icons::IMAGE);
        parts.extend((!busy).then(|| row().w_full().justify_center().child(none.build(&**look))));
        return parts;
    }
    let most = limits(s).max_video_mb;
    let most = fields::number(s, "scrape-video", "Max video size (MB)", most, [1, MAX_VIDEO_MB], |s, n| {
        s.scrape.max_video_mb = Some(n);
    });
    let gap = px(&**look, "--iro-space-2");
    let most = row().w(110.0).child(most.size(Size::Sm).step(50.0).build(&**look).w_full());
    let most = row().gap(gap).items_center().child(note(&**look, "Max video size (MB)")).child(most);
    let chosen = list.chosen().count();
    let go = parts::download_button("scrape", chosen, s.scrape.saving, chosen == 0 || busy).on_press(save);
    parts.extend(finds::view(s, look, Owner::Scrape, vec![most, go.build(&**look)], layer));
    parts
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Rc<Look>, layer: &mut Vec<El>) -> El {
    let mut all = vec![parts::card(look, form(s, look))];
    if let Some(crawl) = &s.scrape.crawl {
        all.push(status(look, crawl));
        if crawl.mode == CrawlMode::Mirror {
            all.extend(media(s, look, crawl.end.is_none(), layer));
        }
    }
    scrolling(s, look, View::Scrape, finds::WIDTH, all)
}

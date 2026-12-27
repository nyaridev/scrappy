//! View: the Hunt page: the topic, the pack with its Edit button, the sources (closed until opened), the kinds of image a
//! site gives, the limits, and the most images they add up to.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{El, TextEdit, col, el, row};
use iro_ui::style::Look;
use iro_ui::{
    BannerTone, Button, Checkbox, Collapsible, CollapsibleTone, IconButton, IconSize, SelectOption, TextField, Variant,
    icons,
};
use scrappy_core::hunt::Pack;

use super::{
    ENGINES, KINDS, Setup, YOUR_PACKS, can_start, choose, packs, progress, running, setup, shown_packs, start,
};
use crate::app::{App, View};
use crate::parts::room::tiles;
use crate::parts::{self, fields, note, stop_button};
use crate::shell::Notice;
use crate::shell::page::{COLUMN, scrolling};
use crate::theme::{px, words};
use crate::{duplicates, format};

// ── Constants ─────────────────────────────
const MAX_PAGES: u32 = 50;
const MAX_IMAGES: u32 = 1000;
const MAX_KB: u32 = 100_000;
const PACK: f32 = 220.0;
/// A source's checkbox, at least.
const SOURCE: f32 = 190.0;

// ── Private helpers ───────────────────────
/// The packs to pick from, under their headings.
pub(super) fn options<'a>(packs: impl Iterator<Item = &'a Pack>) -> Vec<SelectOption> {
    let group = |pack: &Pack| pack.group.clone().unwrap_or(YOUR_PACKS.into());
    packs.map(|pack| SelectOption::new(pack.id.as_str(), pack.name.as_str()).group(group(pack))).collect()
}

/// The topic, and the pack beside it.
fn top(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let locked = running(s);
    let gap = px(look, "--iro-space-2");
    let topic = TextField::new("hunt-topic", &s.hunt.topic)
        .label("Topic")
        .start(&icons::SEARCH)
        .invalid(s.hunt.error.is_some())
        .disabled(locked)
        .on_edit(|s: &mut App| &mut s.hunt.topic)
        .on_clear(|s: &mut App| s.hunt.topic = TextEdit::new(""));
    let topic = fields::on_enter(topic.build(look).w_full(), start);
    let options = options(shown_packs(s));
    let picked = setup(s).map_or("", |setup| setup.pack.id.as_str());
    let pack = fields::select(s, "hunt-pack", &options, picked, choose).label("Pack").width(PACK);
    let edit = IconButton::new(&icons::PENCIL, "Edit packs").size(IconSize::Md).key("edit-packs");
    let edit = edit.disabled(locked || s.hunt.packs.is_none()).on_press(packs::open).build(look);
    let pack = pack.disabled(locked || options.is_empty()).build(look, layer);
    let field = |label: &str, control: El| col().gap(gap).child(note(look, label)).child(control);
    let line = row().w_full().gap(px(look, "--iro-space-4")).items_end();
    let line = line.child(field("Topic", topic).grow(1.0).min_w(0.0));
    let line = line.child(field("Pack", row().gap(gap).items_center().child(pack).child(edit)));
    let error = s.hunt.error.as_ref();
    let error =
        error.map(|why| words(look, why, "--iro-text-sm", "--iro-danger").wrap().selectable(true).role("alert"));
    col().w_full().gap(gap).child(line).children(error)
}

/// A checkbox for each engine and each of the pack's sites.
fn sources(s: &App, look: &Look, setup: &Setup) -> El {
    let locked = running(s);
    let gap = px(look, "--iro-space-3");
    let mut boxes = Vec::new();
    for (engine, label) in ENGINES {
        let on = setup.engines.contains(&engine);
        let one = Checkbox::new(on).key(format!("engine-{label}")).label(label).disabled(locked);
        let one = one.on_toggle(move |s: &mut App| {
            let mut engines = super::setup(s).map(|setup| setup.engines.to_vec()).unwrap_or_default();
            fields::flip(&mut engines, engine);
            s.hunt.engines = Some(engines);
        });
        boxes.push(one.build(look));
    }
    if setup.pack.web {
        let web = Checkbox::new(s.hunt.web).key("hunt-web").label("Any site (web search)").disabled(locked);
        boxes.push(web.on_toggle(|s: &mut App| s.hunt.web = !s.hunt.web).build(look));
    }
    for site in &setup.pack.sites {
        let on = setup.sites.contains(&site.as_str());
        let one = Checkbox::new(on).key(format!("site-{site}")).label(site.as_str()).disabled(locked);
        let site = site.clone();
        let one = one.on_toggle(move |s: &mut App| {
            let sites = super::setup(s).map(|setup| setup.sites.iter().map(|site| (*site).to_string()).collect());
            let mut sites: Vec<String> = sites.unwrap_or_default();
            fields::flip(&mut sites, site.clone());
            s.hunt.sites = Some(sites);
        });
        boxes.push(one.build(look));
    }
    let columns = s.room.columns(gap * 10.0, COLUMN - gap * 6.0, SOURCE, gap);
    boxes.resize_with(boxes.len().max(columns), el);
    let count = format!("{} picked", setup.sources());
    Collapsible::new("hunt-sources", "Sources", s.hunt.sources_open)
        .summary(count)
        .tone(CollapsibleTone::Inset)
        .on_toggle(|s: &mut App| s.hunt.sources_open = !s.hunt.sources_open)
        .body(|_| tiles(columns, (gap, gap), boxes))
        .build(look)
        .w_full()
}

fn limits(s: &App, look: &Look, setup: &Setup) -> El {
    let locked = running(s);
    let field = |label, control| fields::labelled(look, fields::NUMBER, label, None, control);
    let pages = fields::number(s, "hunt-pages", "Pages per source", setup.pages, [1, MAX_PAGES], |s, n| {
        s.hunt.pages = Some(n);
    });
    let images = fields::number(s, "hunt-images", "Images per source", setup.per_source, [1, MAX_IMAGES], |s, n| {
        s.hunt.per_source = Some(n);
    });
    let least = fields::number(s, "hunt-least", "Smallest (KB)", setup.min_kb, [0, MAX_KB], |s, n| {
        s.hunt.min_kb = Some(n);
    });
    row()
        .w_full()
        .flex_wrap()
        .gap(px(look, "--iro-space-4"))
        .child(field("Pages per source", pages.disabled(locked).build(look)))
        .child(field("Images per source", images.step(10.0).disabled(locked).build(look)))
        .child(field("Smallest (KB)", least.step(5.0).disabled(locked).build(look)))
}

fn actions(s: &App, look: &Look, setup: &Setup) -> El {
    let dedupe = Checkbox::new(s.hunt.remove_duplicates)
        .key("hunt-dedupe")
        .label("Remove duplicates")
        .description("Keeps the best copy of each picture; the rest go to the trash.")
        .disabled(running(s))
        .on_toggle(|s: &mut App| s.hunt.remove_duplicates = !s.hunt.remove_duplicates);
    let hunt = s.hunt.hunt.as_ref().filter(|hunt| hunt.stage == super::Stage::Running);
    let go = match hunt {
        Some(hunt) => stop_button(s, hunt.id),
        None => Button::new("Hunt").key("hunt").icon(&icons::SEARCH).variant(Variant::Primary).on_press(start),
    };
    let go = if hunt.is_none() { go.loading(s.hunt.starting).disabled(!can_start(s)) } else { go };
    let most = note(look, format!("Up to {}", format::count(setup.most(), "image", false)));
    let line = row().w_full().gap(px(look, "--iro-space-4")).items_center();
    line.child(row().grow(1.0).min_w(0.0).child(dedupe.build(look))).child(most).child(go.build(look))
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Rc<Look>, layer: &mut Vec<El>) -> El {
    if let Some(page) = duplicates::view(s, look, View::Hunt, layer) {
        return page;
    }
    let mut all = Vec::new();
    let problems = s.hunt.packs.as_ref().map_or(&[][..], |packs| &packs.problems);
    if !problems.is_empty() {
        let line = format!("Some packs couldn't be read: {}", problems.join(" "));
        all.push(Notice::new(BannerTone::Warning, line).build(look).mx(0.0).mb(0.0));
    }
    let mut inside = vec![top(s, look, layer)];
    if let Some(setup) = setup(s) {
        inside.push(sources(s, look, &setup));
        let kinds = KINDS.iter().map(|(kind, label, icon, about)| fields::Toggle {
            label,
            icon,
            about,
            count: None,
            on: s.hunt.kinds.contains(kind),
        });
        let kinds = fields::toggles(look, "hunt-kinds", "Image kinds", running(s), kinds, |s, picked| {
            if let Some((kind, ..)) = KINDS.iter().find(|(_, label, ..)| *label == picked) {
                fields::flip(&mut s.hunt.kinds, *kind);
            }
        });
        inside.push(col().w_full().gap(px(&**look, "--iro-space-2")).child(note(&**look, "Image kinds")).child(kinds));
        inside.push(limits(s, look, &setup));
        inside.push(actions(s, look, &setup));
    }
    all.push(parts::card(look, inside));
    all.extend(s.hunt.hunt.as_ref().map(|hunt| progress::view(look, hunt)));
    packs::view(s, look, layer);
    scrolling(s, look, View::Hunt, COLUMN, all)
}

//! View: the Grab page: the link with how far a scan goes and what it saves on its own, then the page's finds.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{El, TextEdit, row};
use iro_ui::style::Look;
use iro_ui::{Button, Checkbox, EmptyState, Switch, TextField, Variant, icons};
use scrappy_core::grab::FindKind;

use super::{can_scan, facts, host, min_kb, remove_duplicates, scan, start};
use crate::app::{App, View};
use crate::parts::finds::{self, KINDS, Owner};
use crate::parts::{self, fields, stop_button};
use crate::shell::page::scrolling;
use crate::theme::px;

// ── Constants ─────────────────────────────
/// The deepest scan; scrappy-core holds to it too.
const MAX_DEPTH: u32 = 10;
const MAX_KB: u32 = 100_000;
const MAX_FILES: u32 = 10_000;

// ── Private helpers ───────────────────────
fn link(s: &App, look: &Look) -> El {
    let field = TextField::new("grab-link", &s.grab.link)
        .label("Page")
        .placeholder("https://")
        .start(&icons::LINK)
        .invalid(s.grab.error.is_some())
        .disabled(s.grab.scanning)
        .on_edit(|s: &mut App| &mut s.grab.link)
        .on_clear(|s: &mut App| s.grab.link = TextEdit::new(""));
    let field = fields::on_enter(field.build(look), scan);
    let go = Button::new("Scan").key("scan").loading(s.grab.scanning).disabled(!s.grab.scanning && !can_scan(s));
    let go = go.variant(if s.grab.page.is_some() { Variant::Secondary } else { Variant::Primary });
    fields::with_button(look, field, go.on_press(scan), s.grab.error.as_deref())
}

/// How far the scan goes, the smallest file shown, and saving as it finds. What a running scan can't change is locked.
fn options(s: &App, look: &Look) -> Vec<El> {
    let locked = s.grab.scanning;
    let gap = px(look, "--iro-space-4");
    let field = |label, control| fields::labelled(look, fields::NUMBER, label, None, control);
    let depth = fields::number(s, "grab-depth", "Depth", s.grab.depth, [1, MAX_DEPTH], |s, n| s.grab.depth = n);
    let least =
        fields::number(s, "grab-least", "Smallest (KB)", min_kb(s), [0, MAX_KB], |s, n| s.grab.min_kb = Some(n));
    let limits = row().w_full().flex_wrap().gap(gap).items_end();
    let limits = limits.child(field("Depth", depth.disabled(locked).build(look)));
    let limits = limits.child(field("Smallest (KB)", least.step(5.0).build(look)));
    let save = Switch::new(s.grab.save).key("grab-save").label("Download as found");
    let save = if locked { save } else { save.on_toggle(|s: &mut App| s.grab.save = !s.grab.save) };
    let dedupe = s.grab.save.then(|| {
        let on = remove_duplicates(s);
        let dedupe = Switch::new(on).key("grab-dedupe").label("Remove duplicates");
        if locked { dedupe } else { dedupe.on_toggle(move |s: &mut App| s.grab.remove_duplicates = Some(!on)) }
            .build(look)
    });
    // In the middle of the fields' height, beside them.
    let switches = row().h(px(look, "--iro-control-md")).pl(gap / 2.0).gap(px(look, "--iro-space-5")).items_center();
    let mut parts = vec![limits.child(switches.child(save.build(look)).children(dedupe))];
    if s.grab.save {
        // Streams go through yt-dlp, so they're picked.
        let kinds = KINDS.iter().filter(|look| look.kind != FindKind::Stream).map(|look| fields::Toggle {
            label: look.label,
            icon: look.icon,
            about: look.about,
            count: None,
            on: s.grab.keep.contains(&look.kind),
        });
        let kinds = fields::toggles(look, "grab-keep", "Keep", locked, kinds, |s, picked| {
            if let Some(look) = KINDS.iter().find(|look| look.label == picked) {
                fields::flip(&mut s.grab.keep, look.kind);
            }
        });
        let files = fields::number(s, "grab-files", "Files", s.grab.files, [1, MAX_FILES], |s, n| s.grab.files = n);
        let line = row().w_full().flex_wrap().gap(gap).items_start();
        let line = line.child(fields::labelled(look, 360.0, "Keep", None, kinds));
        parts.push(line.child(field("Files", files.step(10.0).disabled(locked).build(look))));
    }
    parts
}

fn found(s: &App, look: &Rc<Look>, layer: &mut Vec<El>) -> Vec<El> {
    let Some(page) = &s.grab.page else { return Vec::new() };
    let title = page.title.as_deref().unwrap_or(host(&page.url));
    let stop = s.grab.job.filter(|_| s.grab.scanning).map(|id| stop_button(s, id).build(&**look));
    let mut parts = vec![finds::heading(look, title, s.grab.scanning, facts(s, page), stop)];
    match s.grab.list.found() {
        (0, _) if s.grab.scanning => {}
        (0, small) => {
            let title = if small > 0 {
                format!("Everything found is under {} KB", min_kb(s))
            } else {
                "Nothing to download on this page".into()
            };
            parts.push(
                row().w_full().justify_center().child(EmptyState::new(title).icon(&icons::TARGET).build(&**look)),
            );
        }
        _ => {
            let on = remove_duplicates(s);
            let dedupe = Checkbox::new(on).key("grab-dedupe-picked").label("Remove duplicates");
            let dedupe = dedupe.on_toggle(move |s: &mut App| s.grab.remove_duplicates = Some(!on)).build(&**look);
            let chosen = s.grab.list.chosen().count();
            let go = parts::download_button("grab", chosen, s.grab.starting, chosen == 0).on_press(start);
            parts.extend(finds::view(s, look, Owner::Grab, vec![dedupe, go.build(&**look)], layer));
        }
    }
    parts
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Rc<Look>, layer: &mut Vec<El>) -> El {
    let mut inside = vec![link(s, look)];
    inside.extend(options(s, look));
    let mut all = vec![parts::card(look, inside)];
    all.extend(found(s, look, layer));
    scrolling(s, look, View::Grab, finds::WIDTH, all)
}

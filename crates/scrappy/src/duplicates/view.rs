//! View: the duplicate finder's page: Back, what to look through, how alike copies must be and the scan, then the groups
//! of copies, pictures side by side and sounds as rows (`sounds.rs`), the best first and marked. A click on a copy picks
//! it for the trash or keeps it.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{El, GrowthSpec, Tx, col, el, row};
use iro_ui::style::Look;
use iro_ui::{
    Badge, BadgeTone, Button, Divider, EmptyState, IconButton, IconSize, MenuEntry, ProgressBar, Segmented,
    SegmentedOption, SegmentedSize, Variant, headless, icons, tooltip,
};
use scrappy_core::dedupe::{Copy, Group, Kinds, Picture, Strictness};

use super::{State, close, sounds, start, toggle, trash};
use crate::app::{App, View};
use crate::format;
use crate::parts::menu::{Menu, with_menu};
use crate::parts::room::tiles;
use crate::parts::{Thumb, files, finds, note, picked, stop_button};
use crate::pictures::Source;
use crate::shell::Confirm;
use crate::shell::page::{WIDE, scrolling};
use crate::theme::{color, px, title, words};

// ── Constants ─────────────────────────────
const STRICTNESS: [(Strictness, &str); 3] =
    [(Strictness::Strict, "Strict"), (Strictness::Normal, "Normal"), (Strictness::Loose, "Loose")];
const KINDS: [(Kinds, &str); 3] = [(Kinds::All, "All"), (Kinds::Pictures, "Pictures"), (Kinds::Audio, "Audio")];
const COPY: f32 = 200.0;
/// A copy's words and the line under its group, about, for the height of groups not drawn yet.
const WORDS: f32 = 90.0;
/// The same for a group of two sounds.
const SOUNDS: f32 = 140.0;

// ── Private helpers ───────────────────────
fn bar(s: &App, look: &Look, page: &State) -> El {
    let gap = px(look, "--iro-space-3");
    let back = IconButton::new(&icons::ARROW_LEFT, "Back").size(IconSize::Md).key("close-duplicates").on_press(close);
    let options = STRICTNESS.map(|(_, label)| SegmentedOption::new(label, label));
    let now = STRICTNESS.iter().find(|(one, _)| *one == page.strictness).map_or("", |(_, label)| label);
    let alike = Segmented::new("duplicates-alike", &options, now).size(SegmentedSize::Sm).label("How alike");
    let alike = alike.disabled(page.since.is_some()).on_pick(|s: &mut App, picked: &str| {
        let found = STRICTNESS.iter().find(|(_, label)| *label == picked);
        if let (Some(page), Some((one, _))) = (&mut s.duplicates, found) {
            page.strictness = *one;
        }
    });
    let now = KINDS.iter().find(|(one, _)| *one == page.kinds).map_or("", |(_, label)| label);
    let options = KINDS.map(|(_, label)| SegmentedOption::new(label, label));
    let kinds = Segmented::new("duplicates-kinds", &options, now);
    let kinds = kinds.size(SegmentedSize::Sm).label("Look through").disabled(page.since.is_some());
    let kinds = kinds.on_pick(|s: &mut App, picked: &str| {
        let found = KINDS.iter().find(|(_, label)| *label == picked);
        if let (Some(page), Some((one, _))) = (&mut s.duplicates, found) {
            page.kinds = *one;
        }
    });
    let kinds = page.folder.is_none().then(|| kinds.build(look));
    let go = match page.job.filter(|_| page.running) {
        Some(id) => stop_button(s, id),
        None => {
            let go = Button::new("Find duplicates").key("scan-duplicates").icon(&icons::DUPLICATE);
            let found = page.groups.as_ref().is_some_and(|groups| !groups.is_empty());
            let go = go.variant(if found { Variant::Secondary } else { Variant::Primary });
            go.on_press(|s: &mut App, tx: &mut Tx| start(s, tx.clock()))
        }
    };
    let title = title(look, "Duplicates");
    let folder = page.folder.as_ref().map(|folder| note(look, folder.as_str()).truncate());
    let title = row().grow(1.0).min_w(0.0).gap(gap).items_center().child(title).children(folder);
    let line = row().w_full().gap(gap).items_center().child(back.build(look)).child(title);
    line.children(kinds).child(alike.build(look)).child(go.build(look))
}

/// `el` with the menu of the file at `path`.
pub(super) fn with_file_menu(el: El, path: &str) -> El {
    let own = path.to_string();
    with_menu(el, format!("copy-menu-{own}"), move |_| {
        let path = own.clone();
        let entries = [files::open_action(), files::show_action()].map(MenuEntry::Action);
        Some(Menu::new(entries.into(), move |s, picked, _| match picked {
            files::OPEN => files::open(s, &path),
            _ => files::show(s, &path),
        }))
    })
}

fn copy(s: &App, look: &Look, page: &State, picture: &Picture, best: bool) -> El {
    let space = px(look, "--iro-space-2");
    let on = page.picked.contains(&picture.path);
    let source = Source::File(picture.path.clone());
    let thumb = Thumb::new(Some(source), &icons::IMAGE).whole().build(s, look).w_full();
    let best = best.then(|| {
        let badge = finds::solid(look, Badge::new("Best").tone(BadgeTone::Success).icon(&icons::CHECK_CIRCLE));
        el().pin(Some(space), None, None, Some(space)).child(badge).inert()
    });
    let box_ = el().w_full().radius(px(look, "--iro-radius-lg")).focus_ring(2.0, 2.0, color(look, "--iro-focus"));
    let box_ = box_.child(thumb).children(best).children(picked::over(look, on));
    let quality = picture.quality.map_or(picture.format.clone(), |quality| format!("{} {quality}%", picture.format));
    let size = format!("{}×{}", picture.width, picture.height);
    let facts = format::facts([Some(size), Some(quality), Some(format::bytes(picture.bytes))]);
    let name = words(look, picture.name.as_str(), "--iro-text-sm", "--iro-fg").truncate();
    let text = col().w_full().child(tooltip(name, picture.path.as_str())).child(note(look, facts).truncate());
    let tile = col().w_full().min_w(0.0).gap(space).child(box_).child(text);
    let (path, own) = (picture.path.clone(), picture.path.clone());
    let tile = headless::Button::new(tile.key(format!("copy-{path}"))).label(format!("Trash {}", picture.name));
    let tile = tile.pressed(on).on_press(move |s: &mut App| toggle(s, &path)).build().w_full();
    with_file_menu(tile, &own)
}

/// The groups under each other, a line between them.
fn groups(s: &App, look: &Rc<Look>, found: &[Group]) -> El {
    let gap = px(&**look, "--iro-space-4");
    let columns = s.room.columns(gap * 2.0, WIDE, COPY, gap);
    let width = (WIDE - gap * (columns - 1) as f32) / columns as f32;
    let keys: Rc<[String]> = found.iter().map(|group| format!("group-{}", group.copies[0].path())).collect();
    let pictures = found.iter().any(|group| group.best.is_none());
    let about = if pictures { width * 9.0 / 16.0 + WORDS } else { SOUNDS };
    let look = look.clone();
    col().w_full().role("list").label("Copies").growth(GrowthSpec::default()).key("groups").virtual_rows(
        keys.len(),
        about,
        move |_: &App, i| keys[i].clone().into(),
        move |s: &App, i| {
            let page = s.duplicates.as_ref();
            let Some((page, group)) = page.and_then(|page| Some((page, page.groups.as_ref()?.get(i)?))) else {
                return el();
            };
            let mut pictures = Vec::new();
            let mut heard = Vec::new();
            for (at, one) in group.copies.iter().enumerate() {
                match one {
                    Copy::Picture(picture) => pictures.push(copy(s, &look, page, picture, at == 0)),
                    Copy::Sound(sound) => heard.push(sound),
                }
            }
            let copies = if heard.is_empty() {
                pictures.resize_with(pictures.len().max(columns), el);
                tiles(columns, (gap, gap), pictures)
            } else {
                sounds::group(&look, page, &heard, group.best)
            };
            let line = Divider::new().build(&*look);
            col().w_full().gap(gap).pb(gap).role("listitem").child(copies).child(line)
        },
    )
}

fn summary(look: &Look, page: &State, count: usize) -> El {
    let picked = page.picked.len();
    let facts = [
        Some(format::count(count as u64, "group", false)),
        Some(format!("{} picked", format::count(picked as u64, "file", false))),
    ];
    let trash = Button::new(format!("Move {} to trash", format::number(picked as u64))).key("trash-copies");
    let trash = trash.variant(Variant::Danger).icon(&icons::TRASH).disabled(picked == 0).on_press(|s: &mut App| {
        if let Some(page) = &mut s.duplicates {
            page.asking = true;
        }
    });
    let line = row().w_full().items_center().justify_between();
    line.child(note(look, format::facts(facts))).child(trash.build(look))
}

fn progress(s: &App, look: &Look, page: &State) -> El {
    let report = page.job.and_then(|id| s.reports.of(id));
    let total = report.and_then(|report| Some((report.done, report.total.filter(|total| *total > 0)?)));
    let share = total.map(|(done, total)| (done as f64 / total as f64) as f32);
    let said =
        total.map(|(done, total)| format!("{} of {}", format::number(done), format::count(total, "file", false)));
    let said = [Some(said.unwrap_or("Starting".into())), report.and_then(|report| report.message.clone())];
    let bar = ProgressBar::new(share).label("Scan progress").build(look).w_full();
    col().w_full().gap(px(look, "--iro-space-2")).child(bar).child(note(look, format::facts(said)).truncate())
}

// ── Public API ────────────────────────────
/// The page, when it was opened from `from`.
pub fn view(s: &App, look: &Rc<Look>, from: View, layer: &mut Vec<El>) -> Option<El> {
    let page = s.duplicates.as_ref().filter(|page| page.from == from)?;
    let mut parts = vec![bar(s, look, page)];
    let centered = |empty: EmptyState| {
        let space = px(&**look, "--iro-space-6");
        row().w_full().justify_center().py(space).child(empty.build(&**look))
    };
    let unheard = (page.unheard > 0).then(|| {
        let files = format::count(page.unheard as u64, "audio file", false);
        note(&**look, format!("{files} left out: FFmpeg is missing"))
    });
    if page.running {
        parts.push(progress(s, look, page));
    } else if let Some(why) = &page.error {
        parts.push(centered(EmptyState::new("The scan failed").text(why.as_str()).icon(&icons::ALERT_CIRCLE)));
    } else if let Some(found) = &page.groups {
        if found.is_empty() {
            let title = if page.cleaned { "No duplicates left" } else { "No duplicates found" };
            parts.push(centered(EmptyState::new(title).icon(&icons::CHECK_CIRCLE)));
            parts.extend(unheard.map(|unheard| row().w_full().justify_center().child(unheard)));
        } else {
            parts.push(summary(look, page, found.len()));
            parts.extend(unheard);
            parts.push(groups(s, look, found));
        }
    }
    if page.asking {
        let question = Confirm {
            key: "trash-sure",
            title: format!("Move {} to the trash?", format::count(page.picked.len() as u64, "file", false)),
            description: "They leave the library. You can restore them from the system trash.".into(),
            confirm: "Move to trash",
            variant: Variant::Danger,
            busy: page.trashing,
        };
        let cancel = |s: &mut App| {
            if let Some(page) = &mut s.duplicates {
                page.asking = false;
            }
        };
        question.build(look, layer, cancel, trash);
    }
    Some(scrolling(s, look, from, WIDE, parts))
}

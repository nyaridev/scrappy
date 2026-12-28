//! Sounds: a group of a recording's copies, one under the other: each with what tells it from the others, the best with
//! why, and a button that plays it. A click on a copy picks it for the trash or keeps it.

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, col, el, row};
use iro_ui::style::Look;
use iro_ui::{Badge, BadgeTone, IconButton, IconSize, Slider, headless, icons, tooltip};
use scrappy_core::dedupe::{Best, Sound};

use super::{State, listen, toggle, view};
use crate::app::App;
use crate::format;
use crate::parts::ends::icon_end;
use crate::parts::{finds, note, picked};
use crate::theme::{color, px, words};

// ── Constants ─────────────────────────────
const SEEK: f32 = 160.0;

// ── Private helpers ───────────────────────
/// Why it's the one that's kept.
fn reason(best: Option<Best>) -> &'static str {
    match best {
        Some(Best::Lossless) => "Best: lossless",
        Some(Best::Quality) => "Best: higher quality",
        Some(Best::Longer) => "Best: longer",
        Some(Best::Smaller) => "Best: same sound, smaller file",
        Some(Best::Larger) => "Best: larger file",
        Some(Best::Same) => "Best: all the same",
        None => "Best",
    }
}

fn facts(sound: &Sound) -> String {
    let format = sound.kbps.map_or(sound.format.clone(), |kbps| format!("{} {kbps} kbps", sound.format));
    let folder = sound.path.rsplit_once('/').map(|(folder, _)| folder.to_string());
    format::facts([Some(format::duration(sound.length)), Some(format), Some(format::bytes(sound.bytes)), folder])
}

/// Where it plays, and the button that plays it.
fn player(look: &Look, page: &State, sound: &Sound) -> El {
    let own = page.listening.as_ref().filter(|copy| copy.path() == sound.path);
    let now = own.and_then(|copy| copy.playing()).map(|playing| playing.now);
    let along = now.map(|now| {
        let seek = Slider::new("listen-seek", now.time as f32)
            .range(0.0, (now.duration as f32).max(0.1))
            .step(if now.duration > 60.0 { 1.0 } else { 0.1 })
            .aria_label("Position")
            .format(|at| format::duration(at.into()))
            .on_change(|s: &mut App, at| listen::seek(s, at.into()));
        let time = format!("{} / {}", format::duration(now.time), format::duration(now.duration));
        let time = words(look, time, "--iro-text-xs", "--iro-fg-2").font_features([(*b"tnum", 1)]);
        row().gap(px(look, "--iro-space-3")).items_center().child(el().w(SEEK).child(seek.build(look))).child(time)
    });
    let failed = own.is_some_and(listen::Listening::failed).then(|| note(look, "Can't be played"));
    let playing = now.is_some_and(|now| now.playing);
    let (icon, does) = if playing { (&icons::PAUSE, "Pause") } else { (&icons::PLAY, "Play") };
    let path = sound.path.clone();
    let play = IconButton::new(icon, format!("{does} {}", sound.name)).size(IconSize::Sm).key(format!("play-{path}"));
    let play = play.loading(own.is_some_and(listen::Listening::is_loading));
    let play = play.on_press(move |s: &mut App| listen::toggle(s, &path)).build(look);
    row().shrink().gap(px(look, "--iro-space-3")).items_center().children(along).children(failed).child(icon_end(
        look,
        IconSize::Sm,
        play,
    ))
}

fn copy(look: &Look, page: &State, sound: &Sound, best: Option<Option<Best>>) -> El {
    let on = page.picked.contains(&sound.path);
    let small = px(look, "--iro-space-2");
    let name = words(look, sound.name.as_str(), "--iro-text-sm", "--iro-fg").truncate();
    let badge = best.map(|best| {
        let badge = Badge::new(reason(best)).tone(BadgeTone::Success).icon(&icons::CHECK_CIRCLE);
        el().shrink().child(finds::solid(look, badge))
    });
    let name = row().w_full().min_w(0.0).gap(small).items_center().child(tooltip(name, sound.path.as_str()));
    let text = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(small / 4.0)
        .child(name.children(badge))
        .child(note(look, facts(sound)).truncate());
    let circle = el().shrink().child(picked::circle(look, on, "--iro-fg-3"));
    let pick = row().w_full().gap(px(look, "--iro-space-3")).items_center().py(small).child(circle).child(text);
    let pick = pick.radius(px(look, "--iro-radius-md")).focus_ring(2.0, 2.0, color(look, "--iro-focus"));
    let path = sound.path.clone();
    let pick = headless::Button::new(pick.key(format!("copy-{path}"))).label(format!("Trash {}", sound.name));
    let pick = pick.pressed(on).on_press(move |s: &mut App| toggle(s, &path)).build();
    let line = row().w_full().gap(px(look, "--iro-space-4")).items_center().key(format!("sound-{}", sound.path));
    let line = line.child(el().grow(1.0).min_w(0.0).child(pick)).child(player(look, page, sound));
    view::with_file_menu(line, &sound.path)
}

// ── Public API ────────────────────────────
/// The copies under each other, the best first.
pub fn group(look: &Look, page: &State, sounds: &[&Sound], best: Option<Best>) -> El {
    let copies = sounds.iter().enumerate().map(|(at, sound)| copy(look, page, sound, (at == 0).then_some(best)));
    // Their own room over the first and under the last is part of the gaps around the group.
    col().w_full().my(-px(look, "--iro-space-2")).children(copies)
}

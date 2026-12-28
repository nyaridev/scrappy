//! View: the viewer's page: the file's name and place over the file, a button to each side, and the player's controls.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{Cursor, El, Icon, IntoPressHandler, KeyEvent, SurfaceFit, Tx, col, el, icon, row};
use iro_ui::style::Look;
use iro_ui::{
    Button, IconButton, IconSize, Menu, MenuAction, MenuEntry, Size, Slider, Spinner, Variant, icons, tooltip,
};

use super::player::{self, JUMP, Playing, SPEEDS};
use super::{Shows, State, close, place, step};
use crate::app::App;
use crate::format;
use crate::motion;
use crate::parts::ends::icon_end;
use crate::parts::files;
use crate::parts::note;
use crate::theme::{color, px, title, words};

// ── Constants ─────────────────────────────
/// How wide an audio file's card gets, and the controls over a video.
const CARD: f32 = 480.0;
const CONTROLS: f32 = 720.0;
const VOLUME: f32 = 72.0;
const NORMAL: &str = "Normal";
/// What holds the keyboard until a control takes it.
pub const PAGE: &str = "viewer-page";

// ── Private helpers ───────────────────────
/// A button whose tooltip names its key.
fn act<M: 'static>(
    look: &Look,
    icon: &'static Icon,
    label: &str,
    key: &str,
    size: IconSize,
    press: impl IntoPressHandler<M> + 'static,
) -> El {
    let button = IconButton::new(icon, label).key(format!("viewer-{label}")).size(size).tooltip(key.is_empty());
    let button = button.on_press(press).build(look).keyboard_focus_only();
    if key.is_empty() { button } else { tooltip(button, format!("{label} ({key})")) }
}

fn speed_label(speed: f32) -> String {
    if speed == 1.0 { NORMAL.into() } else { format!("{speed}×") }
}

/// Whether a press at `point` of a box of `size` misses the picture of `natural` size, shown whole in its middle.
fn beside(point: (f32, f32), size: (f32, f32), natural: (f32, f32)) -> bool {
    let share = (size.0 / natural.0).min(size.1 / natural.1);
    let away = |at: f32, room: f32, own: f32| (at - room / 2.0).abs() > own * share / 2.0;
    away(point.0, size.0, natural.0) || away(point.1, size.1, natural.1)
}

fn speeds(look: &Look, viewer: &State, layer: &mut Vec<El>) -> El {
    let entries = SPEEDS
        .map(|speed| MenuEntry::Action(MenuAction::new(speed_label(speed)).checked(speed == viewer.speed)))
        .to_vec();
    let trigger = Button::new(format!("{}×", viewer.speed)).key("viewer-speed").size(Size::Sm).variant(Variant::Ghost);
    let trigger = tooltip(trigger.build(look), "Speed");
    Menu::new("viewer-speeds", &entries, viewer.speeds_open, trigger)
        .on_choose(
            |s: &mut App, open| {
                if let Some(viewer) = &mut s.viewer {
                    viewer.speeds_open = open;
                }
            },
            |s: &mut App, picked| {
                if let Some(speed) = SPEEDS.into_iter().find(|speed| speed_label(*speed) == picked) {
                    player::set_speed(s, speed);
                }
            },
        )
        .build(look, layer)
}

fn controls(s: &App, look: &Look, viewer: &State, playing: &Playing, layer: &mut Vec<El>) -> El {
    let gap = px(look, "--iro-space-1");
    let (now, sound) = (playing.now, &s.settings.player);
    let small = IconSize::Sm;
    let seek = Slider::new("viewer-seek", now.time as f32)
        .range(0.0, (now.duration as f32).max(0.1))
        // An arrow key goes a second.
        .step(if now.duration > 60.0 { 1.0 } else { 0.1 })
        .aria_label("Position")
        .format(|at| format::duration(at.into()))
        .on_change(|s: &mut App, at| {
            if let Some(viewer) = &mut s.viewer {
                viewer.seek_to = Some(at.into());
            }
        });
    let quiet = sound.muted || sound.volume == 0.0;
    let volume = if quiet { 0.0 } else { (sound.volume * 100.0).round() as f32 };
    let volume = Slider::new("viewer-volume", volume).aria_label("Volume").on_change(|s: &mut App, volume| {
        if let Some(viewer) = &mut s.viewer {
            viewer.volume_to = Some(f64::from(volume) / 100.0);
        }
    });

    let (play, label) = if now.playing { (&icons::PAUSE, "Pause") } else { (&icons::PLAY, "Play") };
    let mut buttons = vec![
        act(look, play, label, "Space", small, player::toggle),
        act(look, &icons::REWIND, "Back 10 seconds", "J", small, |s: &mut App| player::jump(s, -JUMP)),
    ];
    if !playing.audio {
        let (back, on) = (&icons::SKIP_BACK, &icons::SKIP_FORWARD);
        buttons.push(act(look, back, "Previous frame", ",", small, |s: &mut App| player::frame(s, -1)));
        buttons.push(act(look, on, "Next frame", ".", small, |s: &mut App| player::frame(s, 1)));
    }
    buttons
        .push(act(look, &icons::FAST_FORWARD, "Forward 10 seconds", "L", small, |s: &mut App| player::jump(s, JUMP)));
    let time = format!("{} / {}", format::duration(now.time), format::duration(now.duration));
    let time = words(look, time, "--iro-text-xs", "--iro-fg-2").font_features([(*b"tnum", 1)]);
    buttons.push(el().pl(gap).child(time));
    buttons.push(el().grow(1.0));

    let (speaker, label) = if quiet { (&icons::VOLUME_OFF, "Unmute") } else { (&icons::VOLUME, "Mute") };
    let mute = |s: &mut App, tx: &mut Tx| player::toggle_mute(s, tx.clock());
    buttons.push(act(look, speaker, label, "M", small, mute));
    buttons.push(el().w(VOLUME).child(volume.build(look).min_w(0.0).w_full()));
    buttons.push(speeds(look, viewer, layer));
    let again = IconButton::new(&icons::REPEAT, "Loop").key("viewer-loop").size(small);
    let again = again.active(playing.looping).on_press(player::toggle_loop);
    buttons.push(again.build(look).keyboard_focus_only());
    if !playing.audio {
        let (corners, label) =
            if viewer.full { (&icons::SHRINK, "Leave full screen") } else { (&icons::EXPAND, "Full screen") };
        buttons.push(act(look, corners, label, "F", small, player::toggle_full));
    }
    let row = row().w_full().gap(gap).items_center().children(buttons);
    col().w_full().gap(gap).child(seek.build(look).w_full()).child(row)
}

/// An audio file has no picture: a card with its name over the controls.
fn audio(s: &App, look: &Look, viewer: &State, playing: &Playing, name: &str, layer: &mut Vec<El>) -> El {
    let pad = px(look, "--iro-space-4");
    let head = col().w_full().gap(pad / 2.0).items_center().py(pad);
    let head = head.child(icon(&icons::AUDIO_BARS, 48.0).color(color(look, "--iro-fg-3")));
    let head = head.child(words(look, name, "--iro-text-sm", "--iro-fg-2").truncate().max_w_full());
    let card = col().w_full().max_w(CARD).px(pad).py(pad).radius(px(look, "--iro-radius-lg"));
    card.fill(color(look, "--iro-sunken")).child(head).child(controls(s, look, viewer, playing, layer)).key("card")
}

fn video(s: &App, look: &Look, viewer: &State, playing: &Playing, name: &str, layer: &mut Vec<El>) -> El {
    let gap = px(look, "--iro-space-3");
    // A solid bar: it reads on any frame.
    let bar = (!playing.resting).then(|| {
        let bar = el().w_full().max_w(CONTROLS).px(gap).py(gap * 0.75).radius(px(look, "--iro-radius-lg"));
        let bar = bar.fill(color(look, "--iro-surface")).on_background_press(|_: &mut App, tx: &mut Tx| tx.live_only());
        let bar = bar.child(controls(s, look, viewer, playing, layer)).key("bar");
        let place = row().justify_center().pin(Some(gap), None, Some(gap), Some(gap));
        motion::fade(look, place.child(bar)).key("controls")
    });
    let radius = if viewer.full { 0.0 } else { px(look, "--iro-radius-lg") };
    let picture = playing.player.as_ref().map(|player| el().w_full().h_full().video(player, SurfaceFit::Fit));
    let screen = el().w_full().h_full().clip_rounded(radius).fill(color(look, "--iro-sunken"));
    let screen = screen.role("group").label(name).children(picture).children(bar);
    let screen = screen.on_pointer_move_local(|s: &mut App, _, tx| player::moved(s, tx));
    let screen = screen.on_background_press(player::toggle).on_double_press(player::toggle_full);
    let screen = if playing.resting { screen.cursor(Cursor::Hidden) } else { screen };
    screen.key("screen")
}

/// The file itself, as large as its room.
fn content(s: &App, look: &Look, viewer: &State, name: &str, layer: &mut Vec<El>) -> El {
    let gap = px(look, "--iro-space-3");
    match &viewer.shows {
        Shows::Loading { converting } => {
            let what = converting.then(|| note(look, "Converting"));
            col().gap(gap).items_center().child(Spinner::new().build(look)).children(what)
        }
        Shows::Picture(image) => {
            let [width, height] = image.intrinsic_size().unwrap_or([1.0, 1.0]);
            let picture = el().w_full().h_full().max_w(width).max_h(height).radius(px(look, "--iro-radius-md"));
            let picture = picture.pixels_fit(image.pixels(), SurfaceFit::Fit).role("img").label(name);
            // The room beside the picture is its box's too.
            let press = move |s: &mut App, tx: &mut Tx| match tx.press_point() {
                Some(at) if beside((at.x, at.y), (at.w, at.h), (width, height)) => close(s, tx),
                _ => tx.live_only(),
            };
            picture.on_background_press(press).key("picture")
        }
        Shows::Playing(playing) if playing.audio => audio(s, look, viewer, playing, name, layer),
        Shows::Playing(playing) => video(s, look, viewer, playing, name, layer),
        Shows::Failed => {
            let path = viewer.path.clone();
            let open = Button::new("Open in app").key("viewer-open-failed");
            let open = open.on_press(move |s: &mut App| files::open(s, &path)).build(look);
            col().gap(gap).items_center().child(note(look, "This file can't show here.")).child(open)
        }
    }
}

// ── Public API ────────────────────────────
/// The page, while a file is open.
pub fn view(s: &App, look: &Rc<Look>, layer: &mut Vec<El>) -> Option<El> {
    let look = &**look;
    let viewer = s.viewer.as_ref()?;
    let (at, count) = place(s, &viewer.path)?;
    let (gap, pad) = (px(look, "--iro-space-2"), px(look, "--iro-space-4"));
    let name = viewer.path.rsplit('/').next().unwrap_or(&viewer.path);
    let title = title(look, name).truncate().selectable(true);
    let md = IconSize::Md;
    let (open, show) = (viewer.path.clone(), viewer.path.clone());
    let open = move |s: &mut App| {
        super::pause(s);
        files::open(s, &open);
    };
    let bar = row().w_full().gap(gap).items_center().child(row().grow(1.0).min_w(0.0).child(title));
    let bar = bar
        .child(note(look, format!("{} of {}", format::number(at as u64 + 1), format::number(count as u64))))
        .child(act(look, &icons::EXTERNAL_LINK, "Open in app", "", md, open))
        .child(act(look, &icons::FOLDER_OPEN, files::SHOW, "", md, move |s: &mut App| files::show(s, &show)))
        .child(icon_end(look, md, act(look, &icons::CLOSE, "Close", "Esc", md, close)));

    // Without a file that way the arrow goes but keeps its place, so the file doesn't move.
    let side = |on: bool, arrow: El| if on { arrow } else { arrow.opacity(0.0).inert() };
    let before = act(look, &icons::CHEVRON_LEFT, "Previous", "←", md, |s: &mut App| step(s, -1));
    let after = act(look, &icons::CHEVRON_RIGHT, "Next", "→", md, |s: &mut App| step(s, 1));
    let inside = col().grow(1.0).min_w(0.0).h_full().items_center().justify_center();
    let inside = inside.child(content(s, look, viewer, name, layer)).key("inside");
    let stage = row().w_full().grow(1.0).min_h(0.0).gap(gap).items_center().on_background_press(close);
    let stage = stage.child(side(at > 0, before)).child(inside).child(side(at + 1 < count, after));
    let page = col().w_full().grow(1.0).min_h(0.0).gap(pad * 0.75).px(pad).pt(gap).pb(pad).role("dialog").label(name);
    // Rune gives Space to what has the keyboard, even when that does nothing with it.
    let keys = |s: &mut App, event: &KeyEvent, tx: &mut Tx| tx.focused() == Some(PAGE) && super::key(s, event, tx);
    let page = page.focusable(true).no_focus_ring().on_key(keys).child(bar).child(stage).key(PAGE);
    Some(col().w_full().grow(1.0).min_h(0.0).child(page))
}

/// Only the video, while it's over the whole screen.
pub fn full_screen(s: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let viewer = s.viewer.as_ref().filter(|viewer| viewer.full)?;
    let Shows::Playing(playing) = &viewer.shows else { return None };
    let name = viewer.path.rsplit('/').next().unwrap_or(&viewer.path);
    Some(video(s, look, viewer, playing, name, layer).key("full-screen"))
}

#[cfg(test)]
mod tests {
    use super::beside;

    #[test]
    fn a_press_beside_the_picture_is_told_from_one_on_it() {
        // A wide picture in a square box: 100×50 in its middle.
        let room = (100.0, 100.0);
        assert!(!beside((50.0, 50.0), room, (400.0, 200.0)));
        assert!(!beside((2.0, 30.0), room, (400.0, 200.0)));
        assert!(beside((50.0, 20.0), room, (400.0, 200.0)));
        assert!(beside((50.0, 80.0), room, (400.0, 200.0)));
    }
}

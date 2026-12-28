//! Viewer: a Gallery file large, in the Gallery's place: a picture whole, or a video or audio file in the player
//! (ADR-0023). ← and → go through the files it can show, Escape or a click beside the file closes it. A file the system
//! can't show is shown from a copy FFmpeg makes (`scrappy_core::media::shown_copy`). A blurred file shows only when it's
//! the one that was opened, or was gone to from one (ADR-0046).

mod drag;
mod player;
mod sound;
mod step;
mod view;

// ── Imports ───────────────────────────────
use std::path::PathBuf;
use std::sync::Arc;

use iro_ui::rune::{Image, ImageCache, ImageLimits, Key, KeyEvent, Tx};
use scrappy_core::library::{self, GalleryItem, MediaView};
use scrappy_core::media::{Remake, ShownCopy, shown_copy};
use tokio::sync::oneshot;

use crate::app::{App, View};
use crate::backend::Services;
use crate::parts::nsfw;

pub use player::{Playing, RELEASED};
pub use view::{full_screen, view};

// ── Constants ─────────────────────────────
/// An SVG is drawn at this size, in points, twice as sharp.
const SVG_SIZE: f32 = 1600.0;
/// An animation larger than this decodes as it plays, in bytes.
const STREAMED: u64 = 64 << 20;

// ── Types ─────────────────────────────────
pub struct State {
    /// The file shown, by its path in the library, and the one it was opened on.
    path: String,
    opened: String,
    /// It was opened on a blurred file, so it goes through those too.
    all: bool,
    /// Kept from one file to the next while the viewer is open.
    speed: f32,
    shows: Shows,
    /// Dropped, it stops what's being loaded.
    loading: Option<oneshot::Sender<()>>,
    /// It just opened: the keyboard goes to it, or it would go to the control beside the tile that's gone.
    arrived: bool,
    /// Another page, a menu or a question is in front of it.
    behind: bool,
    /// Only the video shows, over the whole screen.
    full: bool,
    speeds_open: bool,
    /// Where the sliders were dragged to, done at the next poll: they say so without the time.
    seek_to: Option<f64>,
    volume_to: Option<f64>,
    /// When the volume last changed; it's saved once it stays.
    sound_changed: Option<f64>,
}

enum Shows {
    /// Being read, or `converting`: a copy the system can show is being made, which can take a while.
    Loading {
        converting: bool,
    },
    Picture(Image),
    Playing(Box<player::Playing>),
    Failed,
}

/// A file ready to be shown.
enum Found {
    Picture(Image),
    /// The library file, or the copy that plays instead.
    File(PathBuf, Option<ShownCopy>),
}

// ── Private helpers ───────────────────────
async fn find(
    services: Arc<Services>,
    images: Arc<ImageCache>,
    path: String,
    view: MediaView,
    how: Option<Remake>,
) -> Result<Found, String> {
    let (file, copy) = located(&services, &path, view, how).await?;
    if view != MediaView::Picture {
        return Ok(Found::File(file, copy));
    }
    let decode = move || {
        let limits = ImageLimits::new().with_mips(true).with_stream_animations_over(STREAMED);
        let image = images.file_with_limits(file, SVG_SIZE, 2.0, limits);
        let shown = image.wait().map(drop).map_err(|why| why.to_string());
        // Read by now, so its copy can go.
        drop(copy);
        shown.map(|()| Found::Picture(image))
    };
    tokio::task::spawn_blocking(decode).await.map_err(|why| why.to_string())?
}

/// The library file at `path`, or with `how` a copy of it that the system can show, which is to be kept meanwhile.
pub async fn located(
    services: &Services,
    path: &str,
    view: MediaView,
    how: Option<Remake>,
) -> Result<(PathBuf, Option<ShownCopy>), String> {
    let root = services.library()?;
    let Some(how) = how else { return Ok((library::locate(&root, path)?, None)) };
    let copy = shown_copy(&services.toolbox, &root, path, view, how).await?;
    Ok((copy.path.clone(), Some(copy)))
}

/// What to try once `how` didn't work.
pub fn next(how: Option<Remake>, view: MediaView) -> Option<Remake> {
    match how {
        None => Some(Remake::Repack),
        Some(Remake::Repack) if view != MediaView::Picture => Some(Remake::Encode),
        Some(_) => None,
    }
}

/// The files the viewer goes through.
fn shown(s: &App) -> impl Iterator<Item = &GalleryItem> {
    let (all, path) = s.viewer.as_ref().map_or((true, ""), |viewer| (viewer.all, &viewer.path));
    // The file that shows stays one of them when the check finds it NSFW meanwhile.
    let clear = move |item: &GalleryItem| all || item.path == path || !nsfw::covered(s, item.nsfw);
    s.gallery.items.iter().filter(move |item| item.view.is_some() && clear(item))
}

/// The file it shows, with its place among them and how many there are.
fn place(s: &App, path: &str) -> Option<(usize, usize)> {
    let at = shown(s).position(|item| item.path == path)?;
    Some((at, shown(s).count()))
}

/// Takes down what's shown; a copy that played goes once the player has let go of it.
fn put_away(s: &mut App) {
    let Some(viewer) = &mut s.viewer else { return };
    viewer.loading = None;
    let before = std::mem::replace(&mut viewer.shows, Shows::Loading { converting: false });
    if let Shows::Playing(playing) = before {
        playing.end(&s.backend);
    }
}

/// Reads the file, or with `how` makes a copy of it to show.
fn load(s: &mut App, view: MediaView, how: Option<Remake>) {
    put_away(s);
    let Some(viewer) = &mut s.viewer else { return };
    let (stop, stopped) = oneshot::channel::<()>();
    (viewer.loading, viewer.shows) = (Some(stop), Shows::Loading { converting: how.is_some() });
    let (images, path) = (s.pictures.images(), viewer.path.clone());
    let own = path.clone();
    s.backend.ask(
        move |services| async move {
            tokio::select! {
                found = find(services, images, path, view, how) => Some(found),
                _ = stopped => None,
            }
        },
        move |s, found, tx| {
            let same = s.viewer.as_ref().is_some_and(|viewer| viewer.path == own);
            let Some(found) = found.filter(|_| same) else { return };
            land(s, view, how, found, tx);
        },
    );
}

fn land(s: &mut App, view: MediaView, how: Option<Remake>, found: Result<Found, String>, tx: &mut Tx) {
    let Some(viewer) = &mut s.viewer else { return };
    viewer.shows = match found {
        Ok(Found::Picture(image)) => Shows::Picture(image),
        Ok(Found::File(file, copy)) => {
            let level = &s.settings.player;
            let audio = view == MediaView::Audio;
            let (speed, now) = (viewer.speed, tx.clock());
            Shows::Playing(Box::new(Playing::start(&s.backend, (file, copy), audio, how, level, speed, now)))
        }
        Err(_) => return cant(s, view, how),
    };
    viewer.loading = None;
}

/// It didn't work: tries the next way, or says so.
fn cant(s: &mut App, view: MediaView, how: Option<Remake>) {
    if let Some(how) = next(how, view) {
        return load(s, view, Some(how));
    }
    put_away(s);
    if let Some(viewer) = &mut s.viewer {
        viewer.shows = Shows::Failed;
        viewer.full = false;
    }
}

fn show(s: &mut App, item: &GalleryItem) {
    if let (Some(viewer), Some(view)) = (&mut s.viewer, item.view) {
        viewer.path = item.path.clone();
        viewer.speeds_open = false;
        load(s, view, None);
    }
}

/// Goes to the next file, or the one before.
fn step(s: &mut App, by: isize) {
    let Some((at, _)) = s.viewer.as_ref().and_then(|viewer| place(s, &viewer.path)) else { return };
    let to = at.checked_add_signed(by).and_then(|to| shown(s).nth(to)).cloned();
    if let Some(item) = to {
        show(s, &item);
    }
}

fn set_full(s: &mut App, full: bool, tx: &mut Tx) {
    if let Some(viewer) = &mut s.viewer {
        viewer.full = full;
        tx.set_full_screen(full);
    }
}

/// The keyboard goes to the viewer.
fn take_keys(s: &App, tx: &mut Tx) {
    match &s.viewer {
        // The page isn't there; what no control takes reaches `key` too.
        Some(viewer) if viewer.full => tx.blur(),
        Some(_) => tx.focus(view::PAGE, false),
        None => {}
    }
}

/// It just opened, or what was in front of it went. That gives the keyboard to the page's tab or a menu's button, where
/// an arrow leaves the page.
fn wants_keys(s: &mut App, tx: &Tx) -> bool {
    let over = s.window_menu.is_some() || s.text_menu.is_some() || s.leaving;
    let away = s.view != View::Gallery;
    let Some(viewer) = &mut s.viewer else { return false };
    let behind = away || over || viewer.speeds_open;
    let back = std::mem::replace(&mut viewer.behind, behind) && !behind;
    // Whoever goes along the tabs with the arrows, or picks a speed with them, goes on from there.
    std::mem::take(&mut viewer.arrived) || back && !tx.focus_visible()
}

fn close(s: &mut App, tx: &mut Tx) {
    put_away(s);
    player::keep_sound(s);
    let Some(viewer) = s.viewer.take() else { return };
    if viewer.full {
        tx.set_full_screen(false);
    }
    // The Gallery comes back where it was left, with the tile it was opened from ready for the keyboard.
    s.arrived = true;
    tx.focus(format!("open-{}", viewer.opened), tx.by_keys());
}

// ── Public API ────────────────────────────
/// Shows a file of the Gallery.
pub fn open(s: &mut App, path: &str) {
    let Some(item) = s.gallery.items.iter().find(|item| item.path == path && item.view.is_some()).cloned() else {
        return;
    };
    s.viewer = Some(State {
        path: String::new(),
        opened: item.path.clone(),
        all: nsfw::covered(s, item.nsfw),
        speed: 1.0,
        shows: Shows::Loading { converting: false },
        loading: None,
        arrived: true,
        behind: false,
        full: false,
        speeds_open: false,
        seek_to: None,
        volume_to: None,
        sound_changed: None,
    });
    show(s, &item);
}

/// What plays pauses: the window closed and nothing is left to stop it with, or something else starts to play.
pub fn pause(s: &mut App) {
    if let Some(State { shows: Shows::Playing(playing), .. }) = &mut s.viewer {
        playing.pause();
    }
}

/// Keys no control took, while the viewer shows and no question is in front of it.
pub fn key(s: &mut App, event: &KeyEvent, tx: &mut Tx) -> bool {
    let shows = s.view == View::Gallery && !s.leaving;
    let Some(viewer) = s.viewer.as_ref().filter(|_| shows) else { return false };
    let mods = event.mods;
    if mods.ctrl || mods.alt || mods.cmd {
        return false;
    }
    match &event.key {
        Key::Escape if viewer.full => set_full(s, false, tx),
        Key::Escape => close(s, tx),
        Key::Left | Key::Right => {
            step(s, if event.key == Key::Left { -1 } else { 1 });
            // The control that had it goes with its file, and "Next" would get it: Space would skip a file.
            take_keys(s, tx);
        }
        key => return player::key(s, key, tx),
    }
    true
}

/// Moves what plays on; says whether the viewer changed.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let Some(path) = s.viewer.as_ref().map(|viewer| viewer.path.clone()) else { return false };
    let found = s.gallery.items.iter().find(|item| item.path == path);
    let Some(view) = found.and_then(|item| item.view) else {
        // It was deleted, or moved away.
        close(s, tx);
        return true;
    };
    if wants_keys(s, tx) {
        take_keys(s, tx);
    }
    player::poll(s, view, now, tx)
}

/// The viewer on a made-up file, for scenes and tests.
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut App, view: MediaView) {
    let Some(item) = s.gallery.items.iter().filter(|item| item.view == Some(view)).nth(1).cloned() else { return };
    open(s, &item.path);
    let shows = match view {
        MediaView::Picture => match s.pictures.get(crate::pictures::Source::File("a lighthouse".into())) {
            crate::pictures::Picture::Ready(image) => Shows::Picture(image),
            _ => Shows::Failed,
        },
        _ => Shows::Playing(Box::new(player::Playing::pretend(view == MediaView::Audio))),
    };
    if let Some(viewer) = &mut s.viewer {
        viewer.shows = shows;
    }
}

/// A file that can't be shown.
#[cfg(any(test, debug_assertions))]
pub fn pretend_failed(s: &mut App) {
    pretend(s, MediaView::Video);
    if let Some(viewer) = &mut s.viewer {
        viewer.shows = Shows::Failed;
    }
}

#[cfg(test)]
mod tests;

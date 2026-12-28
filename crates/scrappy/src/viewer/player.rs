//! Player: what plays in the viewer, on the system's own decoders, and what its controls and keys do: play, seek, ±10 s,
//! a frame back or on, volume and mute (kept between runs), speed, loop and full screen. The controls hide while a video
//! plays and the pointer rests.

// ── Imports ───────────────────────────────
use std::path::PathBuf;
use std::time::Duration;

use iro_ui::rune::{Key, MediaKey, Player, PlayerState, Tx};
use scrappy_core::library::MediaView;
use scrappy_core::media::{Remake, ShownCopy};
use scrappy_core::settings::Player as Sound;

use super::{Shows, State, cant, set_full};
use crate::app::{App, View};
use crate::backend::Backend;
use crate::preferences;
use crate::wake::Wake;

// ── Constants ─────────────────────────────
pub const SPEEDS: [f32; 8] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
pub const JUMP: f64 = 10.0;
const VOLUME_STEP: f64 = 0.05;
/// How long the pointer rests before the controls hide, in seconds.
const REST: f64 = 2.5;
/// The time shown moves on this often, in seconds.
const EVERY: f64 = 0.1;
/// A playing video whose time stands still this long, in seconds, is drawn again.
const STILL: f64 = 0.15;
/// How close to its end a video counts as there, in seconds.
const END: f64 = 0.2;
/// A drag along the bar jumps between key frames; the exact place comes once it has rested this long, in seconds.
const SETTLED: f64 = 0.15;
/// A changed volume is saved once it has stayed this long, in seconds.
const SAVED: f64 = 0.5;
/// How long the player gets to let go of a file before it's deleted.
pub const RELEASED: Duration = Duration::from_secs(1);

// ── Types ─────────────────────────────────
pub struct Playing {
    pub player: Player,
    pub audio: bool,
    copy: Option<ShownCopy>,
    /// How the file got to what the player takes.
    pub how: Option<Remake>,
    /// When the pointer or a key was last used, and whether that's long ago.
    moved: f64,
    pub resting: bool,
    /// It played to its end.
    over: bool,
    /// When what the controls show last changed.
    changed: f64,
    /// Where a drag is, and since when.
    seeking: Option<(f64, f64)>,
    pub now: Now,
}

/// What the controls show.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    pub playing: bool,
    pub time: f64,
    pub duration: f64,
}

// ── Private helpers ───────────────────────
/// What plays, while something does.
fn playing(s: &mut App) -> Option<&mut Playing> {
    match s.viewer.as_mut().map(|viewer| &mut viewer.shows) {
        Some(Shows::Playing(playing)) => Some(playing),
        _ => None,
    }
}

impl Playing {
    fn clamp(&self, at: f64) -> f64 {
        at.clamp(0.0, self.player.duration().unwrap_or(self.now.duration).max(0.0))
    }

    fn time(&self) -> f64 {
        match self.seeking {
            Some((to, _)) => to,
            None if self.over => self.now.duration,
            None => self.player.time(),
        }
    }

    fn seek(&mut self, at: f64) {
        let at = self.clamp(at);
        (self.seeking, self.over, self.now.time) = (None, false, at);
        self.player.seek(at);
    }

    fn wake(&mut self, now: f64) {
        (self.moved, self.resting) = (now, false);
    }
}

fn set_sound(s: &mut App, sound: Sound, now: f64) {
    if let Some(playing) = playing(s) {
        playing.player.set_volume(sound.volume as f32);
        playing.player.set_muted(sound.muted);
    }
    s.settings.player = sound;
    if let Some(viewer) = &mut s.viewer {
        viewer.sound_changed = Some(now);
    }
}

// ── Public API ────────────────────────────
impl Playing {
    /// Plays `file` from its start.
    pub fn start(
        file: PathBuf,
        copy: Option<ShownCopy>,
        audio: bool,
        how: Option<Remake>,
        sound: &Sound,
        speed: f32,
        now: f64,
    ) -> Playing {
        let player = if audio { Player::audio(file) } else { Player::file(file) };
        player.set_volume(sound.volume as f32);
        player.set_muted(sound.muted);
        player.set_rate(speed);
        player.play();
        let now_ = Now { playing: true, ..Now::default() };
        Playing {
            player,
            audio,
            copy,
            how,
            moved: now,
            resting: false,
            over: false,
            changed: now,
            seeking: None,
            now: now_,
        }
    }

    /// Pauses it where it is.
    pub fn pause(&self) {
        if !self.player.is_playing() {
            return;
        }
        let at = self.player.time();
        self.player.pause();
        // shortcut: Rune's player on Windows goes back to the start when a sound is paused; drop this once it stays.
        if self.audio {
            self.player.seek(at);
        }
    }

    /// Plays or pauses; from the start again once it's over.
    pub fn toggle(&mut self) {
        if self.player.is_playing() {
            return self.pause();
        }
        if self.over {
            self.seek(0.0);
        }
        self.player.play();
    }

    /// Follows a drag along the bar.
    pub fn drag(&mut self, to: f64, now: f64) {
        let to = self.clamp(to);
        (self.seeking, self.over) = (Some((to, now)), false);
        self.player.seek_fast(to);
    }

    /// Moves what the controls show on, and says whether that changed; `None` when the system can't play the file.
    pub fn advance(&mut self, now: f64, tx: &mut Tx) -> Option<bool> {
        let state = self.player.state();
        if let PlayerState::Failed(_) = state {
            return None;
        }
        if let Some((to, since)) = self.seeking.filter(|(_, since)| now - since >= SETTLED) {
            self.player.seek(to);
            self.seeking = None;
            self.moved = self.moved.max(since);
        }
        // shortcut: Rune stalls for seconds at the end of a video whose last frame is as late as its length, its time
        // back at zero; drop the second half once it ends those at once.
        let near = self.now.duration > 0.0 && self.now.time >= self.now.duration - END;
        let moving = self.seeking.is_some() || self.player.is_seeking() || self.player.looping();
        if state == PlayerState::Ended || (near && !moving && self.player.is_playing() && self.player.time() < END) {
            self.player.pause();
            self.over = true;
        }
        let playing = self.player.is_playing();
        if playing || state == PlayerState::Loading || self.seeking.is_some() || self.player.is_seeking() {
            Wake::Player.after(tx, EVERY);
        }
        let duration = self.player.duration().unwrap_or(0.0);
        let next = Now { playing, time: self.time().min(duration), duration };
        let changed = std::mem::replace(&mut self.now, next) != next;
        if changed {
            self.changed = now;
        }
        Some(changed)
    }

    /// Ends it; the copy it played goes once the player has let go of the file.
    pub fn end(self, backend: &Backend) {
        self.player.pause();
        let Playing { player, copy, .. } = self;
        drop(player);
        if copy.is_some() {
            backend.run(
                move |_| {
                    std::thread::sleep(RELEASED);
                    drop(copy);
                },
                |_, (), tx| tx.live_only(),
            );
        }
    }

    /// One that never plays, in the middle of its file.
    #[cfg(any(test, debug_assertions))]
    pub fn pretend(audio: bool) -> Playing {
        let player = if audio { Player::audio(PathBuf::new()) } else { Player::file(PathBuf::new()) };
        let now = Now { playing: true, time: 83.0, duration: 254.0 };
        Playing {
            player,
            audio,
            copy: None,
            how: None,
            moved: 0.0,
            resting: false,
            over: false,
            changed: 0.0,
            seeking: None,
            now,
        }
    }
}

pub fn toggle(s: &mut App) {
    if let Some(playing) = playing(s) {
        playing.toggle();
    }
}

/// Goes `by` seconds on, or back.
pub fn jump(s: &mut App, by: f64) {
    if let Some(playing) = playing(s) {
        playing.seek(playing.time() + by);
    }
}

/// Stops on the next frame, or the one before.
pub fn frame(s: &mut App, by: i32) {
    if let Some(playing) = playing(s).filter(|playing| !playing.audio) {
        playing.player.pause();
        playing.over = false;
        playing.player.step(by);
    }
}

pub fn set_volume(s: &mut App, volume: f64, now: f64) {
    let volume = volume.clamp(0.0, 1.0);
    set_sound(s, Sound { volume, muted: volume == 0.0 }, now);
}

pub fn toggle_mute(s: &mut App, now: f64) {
    let Sound { volume, muted } = s.settings.player;
    // Muted by turning it all the way down: there's no volume to go back to.
    let volume = if muted && volume == 0.0 { 0.5 } else { volume };
    set_sound(s, Sound { volume, muted: !muted }, now);
}

pub fn set_speed(s: &mut App, speed: f32) {
    if let Some(viewer) = &mut s.viewer {
        viewer.speed = speed;
    }
    if let Some(playing) = playing(s) {
        playing.player.set_rate(speed);
    }
}

pub fn toggle_loop(s: &mut App) {
    if let Some(playing) = playing(s) {
        playing.player.set_looping(!playing.player.looping());
    }
}

pub fn toggle_full(s: &mut App, tx: &mut Tx) {
    let video = playing(s).is_some_and(|playing| !playing.audio);
    if let Some(full) = s.viewer.as_ref().map(|viewer| viewer.full).filter(|_| video) {
        set_full(s, !full, tx);
    }
}

/// The pointer moved over the video: the controls come back.
pub fn moved(s: &mut App, tx: &mut Tx) {
    let Some(playing) = playing(s) else { return };
    let resting = playing.resting;
    playing.wake(tx.clock());
    if !resting {
        tx.live_only();
    }
}

/// Saves a changed volume.
pub fn keep_sound(s: &mut App) {
    if s.viewer.as_mut().and_then(|viewer| viewer.sound_changed.take()).is_some() {
        let sound = s.settings.player.clone();
        preferences::set_player(s, sound);
    }
}

pub fn key(s: &mut App, key: &Key, tx: &mut Tx) -> bool {
    let volume = s.settings.player.volume;
    let Some(own) = playing(s) else { return false };
    let now = tx.clock();
    own.wake(now);
    let letter = match key {
        Key::Text(text) => text.to_lowercase(),
        _ => String::new(),
    };

    match (key, letter.as_str()) {
        (Key::Media(MediaKey::PlayPause), _) | (_, " " | "k") => toggle(s),
        (Key::Media(MediaKey::Play), _) => own.player.play(),
        (Key::Media(MediaKey::Pause | MediaKey::Stop), _) => own.pause(),
        (_, "j") => jump(s, -JUMP),
        (_, "l") => jump(s, JUMP),
        (_, ",") => frame(s, -1),
        (_, ".") => frame(s, 1),
        (_, "m") => toggle_mute(s, now),
        (_, "f") => toggle_full(s, tx),
        (Key::Up, _) => set_volume(s, volume + VOLUME_STEP, now),
        (Key::Down, _) => set_volume(s, volume - VOLUME_STEP, now),
        (Key::Home, _) => own.seek(0.0),
        (Key::End, _) => own.seek(f64::INFINITY),
        _ => return false,
    }
    true
}

pub fn poll(s: &mut App, view: MediaView, now: f64, tx: &mut Tx) -> bool {
    let asked = s.viewer.as_mut().map(|viewer| (viewer.seek_to.take(), viewer.volume_to.take()));
    let (seek, volume) = asked.unwrap_or_default();
    if let Some((to, playing)) = seek.zip(playing(s)) {
        playing.drag(to, now);
    }
    if let Some(volume) = volume {
        set_volume(s, volume, now);
    }
    let asked = seek.is_some() || volume.is_some();
    if let Some(changed) = s.viewer.as_ref().and_then(|viewer| viewer.sound_changed) {
        let left = changed + SAVED - now;
        if left > 0.0 { Wake::Sound.after(tx, left) } else { keep_sound(s) }
    }
    let live = s.backend.is_live();
    let shown = s.view == View::Gallery;
    let Some(State { shows: Shows::Playing(own), speeds_open, .. }) = s.viewer.as_mut().filter(|_| live) else {
        return asked;
    };
    let Some(changed) = own.advance(now, tx) else {
        let how = own.how;
        cant(s, view, how);
        return true;
    };
    let playing = own.now.playing;
    let resting = playing && !own.audio && !*speeds_open && now - own.moved > REST;
    let rested = std::mem::replace(&mut own.resting, resting) != resting;
    // Rune only sees that a video ended as it draws once more after the last frame.
    let still = playing && !own.audio && now - own.changed > STILL;
    // Hidden controls don't move, and neither does a page that isn't open.
    shown && (asked || rested || still || changed && !resting)
}

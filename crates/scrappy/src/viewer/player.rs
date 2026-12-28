//! Player: what plays in the viewer, and what its controls and keys do: play, seek, ±10 s, a frame back or on, volume and
//! mute (kept between runs), speed, loop and full screen. The picture is the system's, the sound Scrappy's own
//! (`sound.rs`); they start together, and the picture follows the sound. The controls hide while a video plays and the
//! pointer rests.

// ── Imports ───────────────────────────────
use std::path::PathBuf;
use std::time::Duration;

use iro_ui::rune::{Key, MediaKey, Player, PlayerState, Tx};
use scrappy_core::library::MediaView;
use scrappy_core::media::{Remake, ShownCopy};
use scrappy_core::settings::Player as Level;

use super::drag::Drag;
use super::sound::{Coming, Sound};
use super::step::{Pace, Shown, Step};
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
/// What starts is looked at this often, in seconds, until its picture and its sound are there, but not for longer than
/// `PATIENCE`: a picture nobody draws doesn't come.
const SOON: f64 = 0.015;
const PATIENCE: f64 = 1.0;
/// A picture far from its sound jumps to it this often at most, in seconds, to where the sound will be by then.
const JUMPS: f64 = 2.0;
const LANDS: f64 = 0.1;
/// A playing video whose time stands still this long, in seconds, is drawn again.
const STILL: f64 = 0.15;
/// How close to its end a video counts as there, in seconds.
const END: f64 = 0.2;
/// A changed volume is saved once it has stayed this long, in seconds.
const SAVED: f64 = 0.5;
/// How long the player gets to let go of a file before it's deleted.
pub const RELEASED: Duration = Duration::from_secs(1);
/// How long a sound's output stays open after its end, for the fade to be heard.
const FADED: Duration = Duration::from_millis(200);

// ── Types ─────────────────────────────────
pub struct Playing {
    /// The picture; or a sound by itself that only the system can play. None while it isn't known which it takes.
    pub player: Option<Player>,
    pub audio: bool,
    sound: Option<Sound>,
    coming: Option<Coming>,
    file: PathBuf,
    copy: Option<ShownCopy>,
    /// How the file got to what the player takes.
    pub how: Option<Remake>,
    level: Level,
    speed: f32,
    pub looping: bool,
    /// It's to play, though it may still have to start.
    pub on: bool,
    start: Start,
    step: Step,
    /// When the player says the first picture is; not a number when it was sent on before that showed.
    first: Option<f64>,
    /// What was heard when the two were last compared.
    heard: f64,
    /// When the picture last jumped to the sound.
    jumped: f64,
    /// When the pointer or a key was last used, and whether that's long ago.
    moved: f64,
    pub resting: bool,
    /// It played to its end.
    over: bool,
    /// When what the controls show last changed.
    changed: f64,
    /// The bar is held.
    drag: Option<Drag>,
    pub now: Now,
}

/// How far a start is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Start {
    /// Both wait until the picture and the sound are there, since they were first looked at.
    Waits(Option<f64>),
    /// The sound started, and the picture does once that's heard: the sound stood at `from`.
    Heard {
        from: f64,
        since: f64,
    },
    Done,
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
    fn new(file: PathBuf, copy: Option<ShownCopy>, audio: bool, how: Option<Remake>, now: f64) -> Playing {
        Playing {
            player: None,
            audio,
            sound: None,
            coming: None,
            file,
            copy,
            how,
            level: Level::default(),
            speed: 1.0,
            looping: false,
            on: true,
            start: Start::Waits(None),
            step: Step::default(),
            first: None,
            heard: f64::NAN,
            jumped: f64::NEG_INFINITY,
            moved: now,
            resting: false,
            over: false,
            changed: now,
            drag: None,
            now: Now { playing: true, ..Now::default() },
        }
    }

    fn duration(&self) -> f64 {
        let own = self.player.as_ref().and_then(Player::duration);
        let sound = || self.sound.as_ref().and_then(Sound::length);
        own.or_else(|| sound().filter(|_| self.audio)).unwrap_or(0.0)
    }

    fn clamp(&self, at: f64) -> f64 {
        at.clamp(0.0, self.duration().max(self.now.duration))
    }

    /// Whether the time shown last is at the end.
    fn is_near_end(&self) -> bool {
        self.now.duration > END * 2.0 && self.now.time >= self.now.duration - END
    }

    fn time(&self) -> f64 {
        match (self.drag, &self.player, &self.sound) {
            (Some(drag), ..) => drag.to,
            _ if self.over => self.now.duration,
            // The player's time goes round at the file's end, before it says that it ended.
            (_, Some(player), _) if self.is_near_end() && !self.looping && player.time() < END => self.now.duration,
            (_, Some(player), _) => player.time(),
            (_, None, Some(sound)) => sound.time(),
            _ => self.now.time,
        }
    }

    /// Stops both where they are.
    fn hold(&mut self) {
        if let Some(sound) = &mut self.sound {
            sound.pause();
        }
        let Some(player) = self.player.as_ref().filter(|player| player.is_playing()) else { return };
        let at = player.time();
        player.pause();
        // shortcut: Rune's player on Windows goes back to the start when a sound is paused; drop this once it stays.
        if self.audio {
            player.seek(at);
        }
    }

    fn seek(&mut self, at: f64) {
        let at = self.clamp(at);
        self.hold();
        self.first.get_or_insert(f64::NAN);
        if let Some(player) = &self.player {
            player.seek(at);
        }
        self.go_on_from(at);
    }

    /// Both start at `at`, where the picture was sent.
    fn go_on_from(&mut self, at: f64) {
        (self.drag, self.over, self.now.time) = (None, false, at);
        self.start = Start::Waits(None);
        if let Some(sound) = &self.sound {
            sound.seek(at);
        }
    }

    /// Sends the picture along with the bar, and goes on from there once that isn't `held` any more.
    fn follow_bar(&mut self, held: bool) {
        let Some(drag) = &mut self.drag else { return };
        let (to, busy) = (drag.to, self.player.as_ref().is_some_and(Player::is_seeking));
        if let Some((at, player)) = drag.next(busy, held).zip(self.player.as_ref()) {
            player.seek(at);
        }
        if !held {
            self.go_on_from(to);
        }
    }

    fn play(&mut self) {
        if self.on {
            return;
        }
        if self.over {
            self.seek(0.0);
        }
        (self.on, self.start) = (true, Start::Waits(None));
    }

    /// Lets the sound count as the picture's player does, once that showed its first picture.
    fn count_alike(&mut self) {
        let shown = self.player.as_ref().filter(|player| !player.is_seeking()).and_then(Player::presented_time);
        self.first = self.first.or(shown);
        if let Some((sound, first)) = self.sound.as_mut().zip(self.first.filter(|first| first.is_finite())) {
            sound.count_with(first);
        }
    }

    /// Takes the sound once it's there. When it can't be read, the system's player plays it.
    fn take_sound(&mut self) {
        let Some(sound) = self.coming.as_mut().and_then(Coming::take) else { return };
        self.coming = None;
        self.sound = sound;
        if self.sound.is_some() {
            self.count_alike();
            // It joins a picture that didn't wait for it.
            let at = self.time();
            self.hold();
            self.start = Start::Waits(None);
            if let Some(sound) = self.sound.as_ref().filter(|_| at > 0.0) {
                sound.seek(at);
            }
        } else if self.audio {
            let player = Player::audio(self.file.clone());
            player.preload();
            player.seek(self.now.time);
            self.player = Some(player);
        }
        let duration = self.duration();
        if let Some(sound) = self.sound.as_ref().filter(|_| !self.audio) {
            sound.set_round(duration);
        }
        let (level, speed, looping) = (self.level.clone(), self.speed, self.looping);
        self.set_level(&level);
        self.set_speed(speed);
        self.set_looping(looping);
    }

    /// Whether the picture and the sound can go on without waiting.
    fn is_ready(&self) -> bool {
        let shown = |player: &Player| {
            // A sound of the system's opens as it plays.
            self.audio || player.state() != PlayerState::Loading && !player.is_seeking()
        };
        self.coming.is_none()
            && self.player.as_ref().is_none_or(shown)
            && self.sound.as_ref().is_none_or(Sound::is_ready)
    }

    /// Starts both once they can, the picture as the sound is heard. Says whether that's still to happen.
    fn begin(&mut self, now: f64) -> bool {
        let late = |since: f64| now - since > PATIENCE;
        if let Start::Waits(since) = &mut self.start {
            let since = *since.get_or_insert(now);
            if !self.is_ready() && !late(since) {
                return true;
            }
            let picture = self.player.as_ref().map(Player::time);
            self.start = Start::Done;
            if let Some(sound) = &mut self.sound {
                // Where the picture stood still, or was stepped to.
                if let Some(at) = picture.filter(|at| (at - sound.time()).abs() > END / 4.0) {
                    sound.seek(at);
                }
                self.start = Start::Heard { from: sound.time(), since: now };
                sound.play();
            } else if let Some(player) = &self.player {
                player.play();
            }
        }
        if let (Start::Heard { from, since }, Some(sound)) = (self.start, &self.sound)
            && (sound.time() > from || sound.is_over() || late(since))
        {
            self.start = Start::Done;
            self.step.begin();
            if let Some(player) = &self.player {
                player.set_rate(self.speed);
                player.play();
            }
        }
        self.start != Start::Done
    }

    /// Keeps the picture with the sound.
    fn follow(&mut self, now: f64) {
        let (Some(player), Some(sound)) = (&self.player, &self.sound) else { return };
        if player.is_seeking() || player.state() == PlayerState::Loading {
            return self.step.begin();
        }
        let Some(at) = player.presented_time() else { return };
        let shown = Shown { at, lasts: player.frame_duration().unwrap_or_default() };
        let (heard, speed) = (sound.time(), sound.speed());
        // The player's time goes round at the file's end, also when it doesn't repeat.
        let pace = self.step.look(now, shown, heard, speed, self.duration());
        // A sound may stand still: it ended before its picture, or has no device.
        if std::mem::replace(&mut self.heard, heard) == heard || sound.is_over() {
            return player.set_rate(speed as f32);
        }
        match pace {
            Some(Pace::Run(share)) => player.set_rate((speed * share) as f32),
            Some(Pace::Jump) if now - self.jumped > JUMPS => {
                self.jumped = now;
                player.set_rate(speed as f32);
                player.seek(heard + LANDS * speed);
                self.step.begin();
            }
            _ => player.set_rate(speed as f32),
        }
    }

    /// Whether it came to its end.
    fn has_ended(&self, now: f64) -> bool {
        let sound_over = self.sound.as_ref().is_some_and(Sound::is_over);
        let Some(player) = &self.player else { return sound_over };
        let state = player.state();
        // shortcut: Rune stalls for seconds at the end of a video whose last frame is as late as its length, its time
        // back at zero; drop the second half once it ends those at once.
        let moving = self.drag.is_some() || player.is_seeking() || self.looping || self.start != Start::Done;
        let back = self.is_near_end() && !moving && player.is_playing() && player.time() < END;
        // Nobody draws it, so the picture never gets there.
        let length = self.sound.as_ref().and_then(Sound::length).unwrap_or_default();
        let unseen = sound_over && now - self.step.moved() > PATIENCE && length >= self.now.duration - END;
        state == PlayerState::Ended || back || unseen
    }

    fn wake(&mut self, now: f64) {
        (self.moved, self.resting) = (now, false);
    }
}

fn set_sound(s: &mut App, level: Level, now: f64) {
    if let Some(playing) = playing(s) {
        playing.set_level(&level);
    }
    s.settings.player = level;
    if let Some(viewer) = &mut s.viewer {
        viewer.sound_changed = Some(now);
    }
}

// ── Public API ────────────────────────────
impl Playing {
    /// Plays `file` from its start.
    pub fn start(
        backend: &Backend,
        (file, copy): (PathBuf, Option<ShownCopy>),
        audio: bool,
        how: Option<Remake>,
        level: &Level,
        speed: f32,
        now: f64,
    ) -> Playing {
        let mut own = Playing::new(file, copy, audio, how, now);
        // A video is silent by itself until it turns out that its sound can't be read.
        own.player = (!audio).then(|| Player::file(own.file.clone()));
        own.coming = Coming::open(backend, own.file.clone());
        own.set_level(level);
        own.set_speed(speed);
        own
    }

    pub fn set_level(&mut self, level: &Level) {
        self.level = level.clone();
        if let Some(sound) = &self.sound {
            sound.set_level(level);
        } else if let Some(player) = self.player.as_ref().filter(|_| self.coming.is_none()) {
            player.set_volume(level.volume as f32);
            player.set_muted(level.muted);
        }
    }

    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed;
        if let Some(sound) = &self.sound {
            // The picture gets it once it's heard (`follow`).
            sound.set_speed(speed);
        } else if let Some(player) = &self.player {
            player.set_rate(speed);
        }
    }

    pub fn set_looping(&mut self, looping: bool) {
        self.looping = looping;
        if let Some(sound) = &self.sound {
            sound.set_looping(looping);
        }
        if let Some(player) = &self.player {
            player.set_looping(looping);
        }
    }

    /// Pauses it where it is.
    pub fn pause(&mut self) {
        if self.on {
            self.on = false;
            self.hold();
        }
    }

    /// Plays or pauses; from the start again once it's over.
    pub fn toggle(&mut self) {
        if self.on { self.pause() } else { self.play() }
    }

    /// Stops `by` frames on, or back.
    fn step(&mut self, by: i32) {
        self.pause();
        self.over = false;
        if let Some(player) = &self.player {
            player.step(by);
        }
    }

    /// The bar is at `to`: the next `advance` sends the picture there.
    pub fn drag(&mut self, to: f64, now: f64) {
        let to = self.clamp(to);
        self.hold();
        self.first.get_or_insert(f64::NAN);
        self.drag.get_or_insert(Drag::at(to)).to = to;
        (self.moved, self.over) = (now, false);
    }

    /// Moves what the controls show on, and says whether that changed; `None` when the system can't play the file.
    pub fn advance(&mut self, now: f64, tx: &mut Tx) -> Option<bool> {
        self.count_alike();
        self.take_sound();
        if self.player.as_ref().is_some_and(|player| matches!(player.state(), PlayerState::Failed(_))) {
            return None;
        }
        self.follow_bar(tx.pressing());
        let duration = self.duration();
        if let Some(sound) = self.sound.as_ref().filter(|_| !self.audio && duration != self.now.duration) {
            sound.set_round(duration);
        }
        let mut starts = false;
        if self.on && self.drag.is_none() {
            starts = self.begin(now);
            if !starts {
                self.follow(now);
            }
            if self.has_ended(now) {
                self.pause();
                self.over = true;
            }
        }
        let fading = self.sound.as_mut().is_some_and(|sound| sound.rest(now));
        let sought = self.player.as_ref().is_some_and(Player::is_seeking);
        if starts || sought && self.drag.is_some() {
            Wake::Player.after(tx, SOON);
        } else if self.on || fading || sought || self.drag.is_some() || self.coming.is_some() {
            Wake::Player.after(tx, EVERY);
        }
        // A sound's length is only a guess until it was read to its end.
        let time = self.time();
        let duration = if self.audio { duration.max(time) } else { duration };
        let next = Now { playing: self.on, time: time.min(duration), duration };
        let changed = std::mem::replace(&mut self.now, next) != next;
        if changed {
            self.changed = now;
        }
        Some(changed)
    }

    /// Ends it; the copy it played goes once the player has let go of the file.
    pub fn end(mut self, backend: &Backend) {
        self.hold();
        let Playing { player, sound, copy, .. } = self;
        drop(player);
        if sound.is_some() {
            // It fades before its output closes.
            backend.after(FADED, move |_, tx| {
                drop(sound);
                tx.live_only();
            });
        }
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
        let mut own = Playing::new(PathBuf::new(), None, audio, None, 0.0);
        own.player = (!audio).then(|| Player::file(PathBuf::new()));
        own.now = Now { playing: true, time: 83.0, duration: 254.0 };
        own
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
        playing.step(by);
    }
}

pub fn set_volume(s: &mut App, volume: f64, now: f64) {
    let volume = volume.clamp(0.0, 1.0);
    set_sound(s, Level { volume, muted: volume == 0.0 }, now);
}

pub fn toggle_mute(s: &mut App, now: f64) {
    let Level { volume, muted } = s.settings.player;
    // Muted by turning it all the way down: there's no volume to go back to.
    let volume = if muted && volume == 0.0 { 0.5 } else { volume };
    set_sound(s, Level { volume, muted: !muted }, now);
}

pub fn set_speed(s: &mut App, speed: f32) {
    if let Some(viewer) = &mut s.viewer {
        viewer.speed = speed;
    }
    if let Some(playing) = playing(s) {
        playing.set_speed(speed);
    }
}

pub fn toggle_loop(s: &mut App) {
    if let Some(playing) = playing(s) {
        playing.set_looping(!playing.looping);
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
        (Key::Media(MediaKey::Play), _) => own.play(),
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

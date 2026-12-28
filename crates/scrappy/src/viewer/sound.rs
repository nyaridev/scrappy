//! Sound: the sound of what plays, read and stretched by scrappy-core and given to the system's sound output (ADR-0048).

// ── Imports ───────────────────────────────
use std::path::PathBuf;
use std::time::Duration;

use iro_ui::rune::{AudioOutput, AudioOutputSpec, AudioRenderInfo, SampleFormat};
use scrappy_core::media::{Played, first_picture};
use scrappy_core::settings::Player as Level;
use scrappy_core::tools::Tool;
use tokio::sync::oneshot::{self, Receiver, error::TryRecvError};

use crate::backend::Backend;

// ── Constants ─────────────────────────────
/// How much the output holds: a processor busy with thumbnails for this long isn't heard.
const HELD: Duration = Duration::from_millis(80);
/// The output rests once it has been silent this long, in seconds: all that was given has been heard by then.
const IDLE: f64 = 0.5;

// ── Types ─────────────────────────────────
/// A sound that can play.
pub struct Sound {
    played: Played,
    output: AudioOutput,
    /// When the file shows its first picture, and how much later than the file the picture's player counts, in seconds.
    picture: f64,
    later: f64,
    /// Since when it's been silent, once it is.
    silent: Option<f64>,
}

/// A sound being opened: `None` once it turned out that it can't be.
pub struct Coming(Receiver<Option<Sound>>);

// ── Private helpers ───────────────────────
impl Sound {
    /// Opens the output for `played`, whose file shows its first picture at `picture`.
    fn over(played: Played, picture: f64) -> Option<Sound> {
        let (rate, channels, giver) = (played.rate(), u16::try_from(played.channels()).ok()?, played.giver());
        let spec = AudioOutputSpec::new(SampleFormat::F32, rate, channels).target_latency(HELD);
        let spec = spec.app_name("Scrappy").on_render(move |out: &mut [f32], info: AudioRenderInfo| {
            giver.give(out, info.frame_index());
            out.len() / usize::from(info.channels())
        });
        let output = AudioOutput::open(spec).inspect_err(|why| tracing::warn!("No sound output: {why}")).ok()?;
        Some(Sound { played, output, picture, later: 0.0, silent: None })
    }
}

// ── Public API ────────────────────────────
impl Coming {
    /// Starts to read the sound of `file`; `None` on made-up data.
    pub fn open(backend: &Backend, file: PathBuf) -> Option<Coming> {
        let (send, receive) = oneshot::channel();
        backend.ask(
            move |services| async move {
                let tools = &services.toolbox;
                let picture = async {
                    match tools.program(Tool::Ffmpeg, "ffprobe") {
                        Some(ffprobe) => first_picture(&ffprobe, &file).await,
                        None => None,
                    }
                };
                let sound = match tools.locate(Tool::Ffmpeg).1 {
                    Some(ffmpeg) => {
                        let (played, picture) = tokio::join!(Played::open(&ffmpeg, &file), picture);
                        played.ok().and_then(|played| Sound::over(played, picture.unwrap_or(0.0)))
                    }
                    None => None,
                };
                let _ = send.send(sound);
            },
            |_, (), tx| tx.live_only(),
        );
        backend.is_live().then_some(Coming(receive))
    }

    /// The sound, once it's there; `Some(None)` when there's none.
    pub fn take(&mut self) -> Option<Option<Sound>> {
        match self.0.try_recv() {
            Ok(sound) => Some(sound),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Closed) => Some(None),
        }
    }
}

impl Sound {
    /// The picture's player calls the file's first picture `first`: from now on all is said in its time. Windows leaves
    /// out the start an MP4 is to have, so with most H.264 it counts two or three pictures later than the file.
    pub fn count_with(&mut self, first: f64) {
        self.later = first - self.picture;
    }

    pub fn set_level(&self, level: &Level) {
        self.played.set_volume(if level.muted { 0.0 } else { level.volume as f32 });
    }

    pub fn set_speed(&self, speed: f32) {
        self.played.set_speed(speed.into());
    }

    pub fn set_looping(&self, looping: bool) {
        self.played.set_looping(looping);
    }

    /// Repeats as long as the picture it belongs to.
    pub fn set_round(&self, seconds: f64) {
        self.played.set_round(seconds);
    }

    pub fn play(&mut self) {
        self.silent = None;
        self.played.play();
        self.output.play();
    }

    pub fn pause(&self) {
        self.played.pause();
    }

    /// Lets the output rest once nothing is heard; says whether it's still to.
    pub fn rest(&mut self, now: f64) -> bool {
        if self.played.is_playing() || !self.output.is_playing() {
            self.silent = None;
            return false;
        }
        let since = *self.silent.get_or_insert(now);
        let done = now - since > IDLE;
        if done {
            self.output.pause();
        }
        !done
    }

    pub fn seek(&self, seconds: f64) {
        self.played.seek(seconds - self.later);
    }

    /// Whether it can go on from where it stands without waiting for the file.
    pub fn is_ready(&self) -> bool {
        self.played.is_ready()
    }

    pub fn length(&self) -> Option<f64> {
        self.played.length()
    }

    /// What's heard right now, in seconds into the file.
    pub fn time(&self) -> f64 {
        self.played.heard(self.output.heard_frames()) + self.later
    }

    /// How fast that goes.
    pub fn speed(&self) -> f64 {
        self.played.heard_speed(self.output.heard_frames())
    }

    pub fn is_over(&self) -> bool {
        self.played.is_over(self.output.heard_frames())
    }
}

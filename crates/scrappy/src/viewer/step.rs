//! Step: keeps a picture in step with its sound (ADR-0048). The sound leads; the picture runs a little faster or slower
//! until it's with it.

// ── Constants ─────────────────────────────
/// Further apart than this, in seconds, the picture jumps to the sound; closer, it catches up.
const FAR: f64 = 0.35;
/// Closer than this, in seconds, they're together.
const NEAR: f64 = 0.01;
/// The picture catches up over this long, in seconds, at most this much faster or slower.
const OVER: f64 = 0.5;
const MOST: f64 = 0.25;
/// How slowly the pictures drawn correct where the picture's clock is thought to be, in seconds: a busy computer draws
/// them late for a while, though the clock runs on.
const TRUST: f64 = 4.0;
/// A picture that stood still this long, in seconds, wasn't drawn: its clock is found again once it moves.
const STILL: f64 = 0.5;
/// Rune stops a picture's clock once its decoder is this far behind, in seconds, and says so nowhere.
const STOPS: f64 = 0.1;

// ── Types ─────────────────────────────────
/// The picture that shows: when it's due in the file, and how long it lasts, in seconds.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    pub at: f64,
    pub lasts: f64,
}

/// What the picture does to stay with the sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    /// Runs this many times as fast as the sound.
    Run(f64),
    Jump,
}

/// Where the picture's clock is, as far as the pictures drawn say.
#[derive(Debug, Default)]
pub struct Step {
    /// Its place in the file, and when it was there; none until it runs.
    clock: Option<(f64, f64)>,
    /// How fast it runs beside the sound.
    share: f64,
    seen: Option<f64>,
    moved: f64,
}

// ── Private helpers ───────────────────────
/// `gap` the shorter way round a file that repeats every `round` seconds; 0 for one that doesn't.
fn around(gap: f64, round: f64) -> f64 {
    if round > 0.0 { (gap + round / 2.0).rem_euclid(round) - round / 2.0 } else { gap }
}

fn pace(ahead: f64) -> Pace {
    match ahead.abs() {
        off if off > FAR => Pace::Jump,
        off if off < NEAR => Pace::Run(1.0),
        _ => Pace::Run(1.0 + (ahead / OVER).clamp(-MOST, MOST)),
    }
}

// ── Public API ────────────────────────────
impl Step {
    /// The picture was started, or put somewhere else.
    pub fn begin(&mut self) {
        *self = Step { share: 1.0, ..Step::default() };
    }

    /// When the picture last moved.
    pub fn moved(&self) -> f64 {
        self.moved
    }

    /// Looks at what shows while `heard` is heard, both played at `speed`. Says what the picture is to do; `None` until
    /// it's known where it is.
    pub fn look(&mut self, now: f64, shown: Shown, heard: f64, speed: f64, round: f64) -> Option<Pace> {
        let on = self.seen.replace(shown.at).map_or(0.0, |before| around(shown.at - before, round));
        let (moves, stood) = (on != 0.0, now - self.moved);
        if moves {
            self.moved = now;
        }
        // Its clock stopped when the next picture goes on from the last; had it only been drawn late, it would be further.
        let stopped = moves && stood > STOPS + shown.lasts / speed && on / speed < stood / 2.0;
        // It's as likely to be just drawn as about to go.
        let middle = shown.at + shown.lasts / 2.0;
        let known = !stopped && now - self.moved < STILL.max(shown.lasts / speed * 2.0);
        let Some((at, from)) = self.clock.filter(|_| known) else {
            self.clock = moves.then_some((middle, now));
            return None;
        };
        let passed = now - from;
        let at = at + passed * speed * self.share;
        let late = around(at - middle, round);
        // A picture is drawn late at times, but never early.
        let off = if late < -shown.lasts { late } else { late * (passed / TRUST).min(1.0) };
        let at = at - off;
        self.clock = Some((at, now));
        // In time as it passes: at a quarter of the speed 10 ms of the file last 40.
        let pace = pace(around(heard - at, round) / speed);
        if let Pace::Run(share) = pace {
            self.share = share;
        }
        Some(pace)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f64 = 1.0 / 30.0;

    /// Plays a made-up picture that starts `off` seconds behind the sound, for `seconds`. `late` says how late it's
    /// drawn at each moment; the clock stops for the seconds in `stops`. Returns how far apart the two really are, every
    /// 10 ms.
    fn play(off: f64, speed: f64, seconds: f64, late: impl Fn(f64) -> f64, stops: std::ops::Range<f64>) -> Vec<f64> {
        let (mut step, mut picture, mut share) = (Step::default(), 10.0 - off, 1.0);
        step.begin();
        let mut apart = Vec::new();
        for tick in 0..(seconds * 100.0) as usize {
            let now = tick as f64 / 100.0;
            let heard = 10.0 + now * speed;
            apart.push((heard - picture) / speed);
            let drawn = ((picture - late(now) * speed) / FRAME).floor() * FRAME;
            match step.look(now, Shown { at: drawn, lasts: FRAME }, heard, speed, 0.0) {
                Some(Pace::Run(to)) => share = to,
                Some(Pace::Jump) => {
                    (picture, share) = (heard, 1.0);
                    step.begin();
                }
                None => {}
            }
            if !stops.contains(&now) {
                picture += speed * share / 100.0;
            }
        }
        apart
    }

    #[test]
    fn a_picture_that_is_off_is_with_the_sound_soon_and_stays() {
        for speed in [0.25, 1.0, 2.0] {
            for off in [0.0, 0.08, -0.08, 0.3, -0.3, 5.0] {
                let apart = play(off * speed, speed, 20.0, |_| 0.0, 0.0..0.0);
                let worst = apart[300..].iter().fold(0.0, |worst: f64, off| worst.max(off.abs()));
                // Half of what a picture lasts can't be told.
                assert!(worst < 0.02 + FRAME / 2.0 / speed, "{off} at {speed}: {worst}");
            }
        }
    }

    #[test]
    fn pictures_drawn_late_for_a_while_dont_send_it_ahead() {
        // For a second the computer is busy, and they come up to half a second late.
        let busy = |now: f64| if (5.0..6.0).contains(&now) { 0.5 * ((now - 5.0) * 3.0).min(1.0) } else { 0.0 };
        let apart = play(0.0, 1.0, 12.0, busy, 0.0..0.0);
        let worst = apart.iter().fold(0.0, |worst: f64, off| worst.max(off.abs()));
        assert!(worst < 0.16, "{worst}");
        assert!(apart[900..].iter().all(|off| off.abs() < 0.04), "and it's back at once");
    }

    #[test]
    fn a_picture_whose_clock_stopped_is_back_soon() {
        for (speed, stops) in [(1.0, 5.0..5.4), (2.0, 5.0..5.25), (1.0, 5.0..5.2)] {
            let apart = play(0.0, speed, 12.0, |_| 0.0, stops);
            assert!(apart[500..560].iter().any(|off| *off > 0.1), "it's behind at first");
            let worst = apart[720..].iter().fold(0.0, |worst: f64, off| worst.max(off.abs()));
            assert!(worst < 0.04, "{speed}: {worst}");
        }
    }

    #[test]
    fn a_picture_nobody_drew_is_found_again() {
        let mut step = Step::default();
        step.begin();
        let mut look = |now: f64, at: f64, heard: f64| step.look(now, Shown { at, lasts: FRAME }, heard, 1.0, 0.0);
        assert_eq!([look(0.0, 0.0, 0.0), look(0.04, 0.033, 0.04)], [None, None]);
        assert!(look(0.08, 0.066, 0.08).is_some());
        // Another page was open for a minute.
        assert_eq!(look(60.0, 0.066, 60.0), None);
        assert_eq!(look(60.04, 0.1, 60.04), None);
        assert_eq!(look(60.08, 0.133, 60.08), Some(Pace::Jump));
    }

    #[test]
    fn the_end_and_the_start_of_a_repeat_are_near() {
        assert!((around(0.1 - 9.9, 10.0) - 0.2).abs() < 1e-9);
        assert!((around(9.9 - 0.1, 10.0) + 0.2).abs() < 1e-9);
        assert_eq!(around(3.0, 0.0), 3.0);
    }
}

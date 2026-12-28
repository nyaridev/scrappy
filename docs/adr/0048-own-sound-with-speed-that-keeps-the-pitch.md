# ADR-0048: Scrappy plays the sound itself, at any speed with its pitch kept

**Status:** Accepted
**Date:** 2026-12-28
**Amends:** ADR-0023 and ADR-0044 (Rune's player still shows the picture; its sound is only used without FFmpeg)

## Context

Rune's player on Windows makes sound only at exactly 1×: at every other speed its sound thread waits, so a video or a
song is silent. Its sound also follows the picture's clock, so when the picture is held up (a thumbnail or the NSFW
check takes the processor), the sound breaks off too. Neither can be changed from outside, and Rune is pinned at
iro-ui's revision.

Speech at another speed should sound as in Recon, whose method Nari picked by ear: SoX's `tempo -s`, which keeps the
pitch, over FFmpeg's `atempo` and Rubber Band.

## Decision

- **FFmpeg reads the sound, Scrappy plays it.** `media::Played` in core runs FFmpeg on the file and keeps the samples
  around the place that plays: 30 seconds ahead and 12 behind, so a jump of 10 seconds needs no new start. The window
  gives them to Rune's `AudioOutput`, which asks for them as the device needs them.
- **Speed is `media::tempo`,** a small version of the method SoX's `tempo` uses (WSOLA): pieces of the sound overlap,
  each joined where it matches the one before best. The pieces are as long as in SoX's speech mode, and depend on the
  speed: 35 ms divided by the speed to the power of 0.33 (never longer than 35), the overlap a 2.5th of that, the
  search a 2.14th. It's written from the method's description; SoX's code (LGPL) isn't copied, and SoX isn't needed.
- **At 1× the samples pass untouched.** A new speed starts at the next piece, which is joined like any other, so it's
  heard at once and doesn't click.
- **The sound leads and the picture follows.** Rune's player runs muted. They start together once both are
  there, and are compared as they play: the picture goes up to a quarter faster or slower until they agree. Far apart,
  as after another page was open, it jumps there. The sound never waits for a picture that's late.
- **The sound counts as the picture's player does.** Windows leaves out the start an MP4 is to have, so it calls the
  first picture of most H.264 0.03 to 0.1 seconds. What it calls the first picture is compared with where ffprobe says
  it is, and the sound is moved by the difference. A player that keeps the start needs no change.
- **A seek goes to the exact place only.** The nearest key frame is quicker but can be 10 seconds away. While the bar is
  dragged, the picture is sent on only once it got to a place, so a slow file shows fewer places, never a wrong one.
- **The window's thread goes before other programs' work,** and the tools Scrappy starts go after it, except the FFmpeg
  that plays.
- **Without FFmpeg, or when it can't read the sound,** Rune plays it as before: at 1× only.

## Options considered

- **Making a copy of the file at the new speed with FFmpeg or SoX:** waits for each change of speed, and SoX would be
  another program to ship.
- **Rune's `AudioClip`:** holds the whole sound in memory (12 minutes at most), and raises the pitch with the speed.
- **Waiting for Rune:** a change there reaches Scrappy only through a new iro-ui release.

## Consequences

- One FFmpeg runs while something plays. It stops reading once enough is ahead.
- Every sound FFmpeg reads plays, also those the system can't.
- Speed is made for speech. Music at 0.25× and 0.5× has the slight echo this method always has.

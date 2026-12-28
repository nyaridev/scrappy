# ADR-0045: Quitting asks first and cleans up

**Status:** Accepted
**Date:** 2026-12-28
**Amends:** ADR-0038 (Quit Scrappy no longer always quits at once)

## Context

Nothing Scrappy runs goes on at the next start. Quitting during a download lost it without a word, and left its partial
file in the library. Stopping one left the partial file too: yt-dlp's program only starts the real one, so ending it left
the other at work for a moment, with the file locked. An FFmpeg that prints nothing went on after Scrappy was gone.

## Decision

- **Quit asks while something runs:** downloads, a page scan, a scrape, a hunt, a duplicate scan, the library's move, a
  tool's download. So do closing without "Close to tray", and ⌘Q and the Dock on macOS. The question brings the window
  back from the tray, and goes when the work ends by itself. Checking a link doesn't count.
- **Nobody is asked** by `--quit` (scripts), "Update and restart" (its strip says how many downloads stop) and signing
  out.
- **However it quits, its jobs are stopped as Stop does,** with up to 5 seconds to clean up. Not when the system signs
  out.
- **A tool is ended with everything it started.** On Windows each run is a job object, which the system also ends when
  Scrappy crashes. yt-dlp's own update stays out of one: what it starts removes its old program afterwards.

## Options considered

- **Resume at the next start:** a download could, from yt-dlp's partial file, but its sign-in, headers and place in a list
  would have to be kept, and scans, hunts and moves couldn't. A question is enough while closing goes to the tray.
- **Ask only about downloads:** a hunt or a move takes as long to do again.

## Consequences

- **Easier:** no work is lost by a slip, and no partial files stay in the library.
- **Harder:** a new kind of long work has to be named in `shell/leaving.rs`.
- **Not covered:** after a crash or signing out, a partial file stays. On macOS and Linux only the tool itself is ended.
- **Rules:** `core.md`, `window.md`.

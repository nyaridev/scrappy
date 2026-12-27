# ADR-0044: A native window in Rust, on Rune and iro-ui

**Status:** Accepted
**Date:** 2026-12-27
**Supersedes:** ADR-0011 (frame), ADR-0037 (Tauri's updater), and the Tauri, React and generated-window-types parts of
ADR-0001, 0005, 0010, 0014, 0023, 0036, 0038 and 0041. What those decide about behavior still holds.

## Context

All of Scrappy's logic is Rust already. Around it sit a Tauri shell, a React window and a browser engine per system, with
80 commands and a generated type for everything the two sides say to each other. iro-ui now draws the same components
natively, on [Rune](https://github.com/anomalyco/rune), a GPU-drawn Rust framework for Windows, macOS and Linux, and
Nari's Workstation app moved to it first.

## Decision

- **Three crates,** kept apart by Cargo: `scrappy-core` (everything Scrappy does, no window code), `scrappy` (the window,
  tray, start entry and scenes) and `scrappy-host` (the browser's relay, unchanged).
- **One process, no bridge.** The window calls core directly. Its thread only draws: `backend.rs` holds core's services
  and a Tokio runtime, runs each call there, and hands the answer back to the window. Core's job reports arrive the
  same way, in batches.
- **iro-ui in the clean style,** light or dark as the system is, unless Settings says otherwise. Rune comes at the one
  revision iro-ui is tested on.
- **Videos and audio play through Rune's player:** Media Foundation on Windows, AVFoundation on macOS and GStreamer on
  Linux. It opens the library file itself, once core has checked the path, so the `scrappy:` protocol goes. What the
  system can't read (Ogg on Windows, WebM and MKV on macOS, AVIF pictures) shows from a temporary copy FFmpeg makes:
  repacked when that's enough, else encoded again. Only a file FFmpeg can't read either offers Open in app.
- **The liquid background stays a setting, off at first.** It's the one thing that draws all the time, and clean is a
  still look. A saved choice isn't read back from the old look: the old default was on.
- **Everything the user has stays where it was:** the id `com.nyaridev.scrappy`, its settings, data and log folders, the
  keychain entry, the socket and the browsers' manifests, the start entry's name, the install folder, and the names
  `scrappy.exe` and `scrappy-host.exe`.
- **Updates keep the format 1.0.3 reads.** `latest.json` names each system's file with its minisign signature, whose
  signed comment carries the version, by the same key. So 1.0.3 updates itself to the native version, and one feed serves
  every version. Core's `update` module does what Tauri's plugin did: check, download, verify, replace. It never runs a
  file whose signature or signed version is wrong.
- **The Windows installer is our own NSIS script,** which takes the arguments Tauri's updater passes (`/P /R /UPDATE
  /ARGS`) and Tauri's place in the registry. macOS and Linux packages
  come from two scripts of our own (`scripts/package-mac.sh`, `package-linux.sh`): `rune bundle` can only put
  `scrappy-host` in another folder than the app, and the browsers an earlier version connected look for it beside it.
- **Scenes in place of the browser preview:** the window on made-up data, drawn to a picture without a window, in tests
  and for agents. `--data-dir <folder>` runs the real app on data of its own, with its own socket, single copy and a
  vault that never opens the keychain.

## Options considered

- **Stay on Tauri:** proven, with live reload in a browser. The browser engine, its memory and the bridge stay too.
- **Rune's own updater:** signed as well, in a format 1.0.3 can't read, so everyone would install by hand once.
- **FFmpeg as the player's decoder:** plays more files, but sound, sync and seeking would be ours to write.

## Consequences

- **Easier:** one language from the disk to the screen, no generated types or command list for the window, one program
  to ship, and any screen renders to a picture without a window.
- **Harder:** Rune has no releases yet, so a fix reaches the app through an iro-ui update. What plays depends on the
  system's codecs. No live preview in a browser.
- The extension stays WXT and TypeScript. Node and pnpm are needed for it alone.

# AGENTS.md — Scrappy

Guide for AI agents (Claude Code, Cursor, Codex…) working in this repo. In Claude Code, the workspace and category
rules load from the `CLAUDE.md` files above this folder; this file covers only what's specific here.

## What this is

A desktop app (Windows, macOS, Linux) for Nari. It downloads videos and media from YouTube, X, Instagram, Facebook and
any other site, finds everything downloadable on a page (including chunked streams), crawls and mirrors sites, hunts
for images by topic with duplicate removal, and keeps a gallery and stats of it all. A small browser extension sends a
page's videos and images to the app. `docs/adr/README.md` has the architecture and tracks the milestones.

## Commands

| Command | What |
|---|---|
| `start-dev.bat` | Builds and opens the app from this folder, on the user's own settings and library |
| `cargo run -p scrappy -- --data-dir <folder>` | The same on data of its own, beside the user's copy |
| `cargo run -p scrappy -- --scene <name> --snap <file.png>` | Draws a scene to a picture, without a window (`crates/scrappy/src/fake/mod.rs` lists them) |
| `pnpm check` | Sizes, formats, lints, the extension's types and every test. Must pass before a task is done |
| `pnpm smoke` | Runs the real app on a hidden desktop: windows, tray, single copy (Windows only) |
| `build.bat` | Builds for Windows into `release\`: the installer and the extension's Chrome and Firefox zips (needs NSIS) |
| `/release <version>` | Cuts a release (`.claude/skills/release/SKILL.md`). Pushing the tag builds the signed installers on GitHub into a draft release (`.github/workflows/release.yml`); publishing it lets every installed copy update (ADR-0044) |
| `cargo test -p scrappy-core -- --ignored` | Downloads every pinned tool from GitHub (about 300 MB) and searches the three image engines: run it after changing a pin, or when a Hunt engine source fails |
| `pnpm types` | Regenerates `extension/lib/types/` from the Rust types (ts-rs) |
| `cargo fmt --all`, `pnpm format` | Format the Rust, and the extension and scripts |
| `pnpm -C extension build` / `build:firefox` | Builds the extension into `extension/.output/` (`zip` / `zip:firefox` for the zips) |
| `pnpm register-host` | Registers the debug scrappy-host with Chrome, Brave, Edge, Chromium and Firefox (`--remove` undoes it); the app does it from Settings → Browser |

Rust builds put their intermediate files in the workspace's `_cache/`; the final binaries land in `target/`.

## Layout

| Folder | What |
|---|---|
| `crates/scrappy-core/` | All logic, one module per system. No window code |
| `crates/scrappy/` | The native window on Rune and iro-ui: header, pages, tray, start entry, scenes |
| `crates/scrappy-host/` | The native-messaging relay the browser starts |
| `crates/scrappy-nsfw/` | Says how likely a picture is NSFW: the model, the code that runs it, and `pack.py`, which made it from the original (ADR-0046) |
| `extension/` | The WXT browser extension: a background script, one popup, and the in-page buttons (`entrypoints/buttons.content.ts`, `lib/buttons/`, one file per site in `lib/sites/`); `lib/types/` is generated |
| `packs/` | Hunt's built-in source packs |
| `build/` | The icons, the Windows installer, and what the macOS and Linux packages hold |
| `docs/adr/` | Architecture overview, decisions and milestone tracker |
| `docs/assets/` | The README's pictures of the app: the `gallery` and `gallery-dark` scenes at 1100x760 |
| `scripts/` | Checks, the smoke test, packaging, signing, `register-host.mjs` |
| `assets/brand/` | The README's banners, dark and light, and `icon.svg`, the app icon |

## Architecture

All logic lives in the core crate; the window shows what core says and passes clicks on. Read `docs/adr/README.md` first.

| Rules | Applies to |
|---|---|
| `.claude/rules/architecture/overview.md` | everything |
| `.claude/rules/architecture/code-organization.md` | `crates/**`, `extension/entrypoints/**`, `extension/lib/**`, `scripts/**` |
| `.claude/rules/architecture/core.md` | `crates/scrappy-core/**`, `packs/**` |
| `.claude/rules/architecture/window.md` | `crates/scrappy/**`, `build/**` |
| `.claude/rules/architecture/extension.md` | `extension/**`, `crates/scrappy-host/**` |
| `.claude/rules/architecture/security.md` | `crates/**`, `extension/**` |

## Rules

- UI text is short and plain, with no flavor text: `.claude/rules/ui-text.md`.
- iro-ui comes from a release tag, never a path or a branch, and Rune at the revision that release names.
- `extension/lib/types/` is generated: change the Rust type and run `pnpm types`.
- The app draws its own title bar (ADR-0011). If it misbehaves on a machine, turn on Settings → App → "Use the system
  title bar".
- The external tools (yt-dlp, Deno, gallery-dl, ffmpeg) are never committed; `scrappy-core::tools` downloads them.
- Never commit cookies, cookies.txt files, logs or a test library folder.
- Never test on the user's installed copy: no `connect` or `disconnect` of browsers, no installer or updater under
  Scrappy's own name.

---
paths:
  - "crates/scrappy/**"
  - "build/**"
---

# Window (Rune + iro-ui)

One process: the window calls `scrappy-core` directly (ADR-0044). It doesn't decide, parse or touch files.

## Threads

- The window's thread only draws and answers clicks. Everything that touches files, the catalog, the network or a process
  goes through `backend.rs`: `run` for work that blocks, `ask` for work that waits (it also gives core its Tokio
  runtime, which starting a job needs), `save` for settings, one after the other.
- Their second closure gets the answer back on the window's thread, with the whole `App`. Check there that it's still
  wanted: the user may have typed something else by then.
- Jobs report through `reports.rs`: `when_done` for the end, `of` for the progress. No page listens by itself.
- Ask to be polled later through `wake.rs`, never with `tx.wake_after`, in anything that runs at each poll: plain
  waits pile up. A window at rest draws nothing; the smoke test and `RUNE_PERF_WARN` show when one does.

## Layout

- `main.rs` wires things up, `app.rs` holds the one `App` and its `poll`, `config.rs` the folders and arguments.
- `shell/`: the header, the page it shows, notices, confirmations, text menus, the opening and closing effect,
  the question before quitting (`leaving.rs`: name any new kind of long work there).
- `<page>/`: `mod.rs` (its state and what clicks do), `view.rs` (how it looks), `tests.rs`. `settings/` has a file per
  card; `setup.rs` the first-run screens; `tools.rs` and `update.rs` what both Settings and those show.
- `parts/`: what several pages are made of. Look there before drawing something new. `system/`: tray, start entry,
  window edge, taskbar icon, going before other programs.
- `fake/`: made-up data and the scenes.

## Drawing

- Build from iro-ui's components. A control it lacks is drawn here from its nodes and tokens, with a `shortcut:`
  comment naming what iro-ui would need.
- Colors and sizes come from `--iro-*` tokens through `theme.rs`, never raw values.
- Spacing is the same on every page, and the same as Broshot's: `space-2` under the header, `space-4` from the window's
  sides, between a page's parts and between tiles, `space-2` between a toolbar's controls, `space-3` between a card's
  lines. `page::scrolling`, `parts::card`, `parts::titled` and `fields::beside` have it, so use those. A page is `WIDE`,
  `COLUMN` or the whole window.
- A setting is a row from `parts/rows.rs`: its name and hint, then its control at the end. What has room of its own
  around it (a row, a list) gives that back, so what's seen lines up with the cards; a button without an edge at a
  line's end goes through `parts/ends.rs` for that.
- Nothing jumps: `motion::fold` for what appears above other things, `motion::page` for one page after another. What
  takes another thing's place goes in at once and the old one fades off it: Rune draws what leaves on top.
- A change nobody pressed for (an answer from core) moves nothing by itself: call `tx.animated()` where it lands.
- A long list draws only its visible rows (`virtual_rows`), and a window has one such list at a time (Rune draws two
  wrongly). A second one picks its rows by hand from the scroll offset, as `gallery/folders.rs` does.
- Read `cx.window_size()` in no view: it lays everything out at each step of a resize. `s.room` has the size.
- Every control has a label, works from the keyboard and never relies on color alone. The window buttons stay out of the
  Tab order. When a focused control goes away Rune focuses its neighbour, so a view that replaces another says where the
  keyboard goes. A button that turns itself off does too. Change a field's text with `replace_text`: a new `TextEdit`
  loses the focus.
- Rows and tiles the user acts on have a right-click menu with the same actions as their buttons (`parts/menu.rs`,
  `parts/files.rs`); text has the app's own (`shell/text_menu.rs`).
- Every page works from 820 × 560 up to a wide screen, light and dark.

## Checking a change

- A handler takes `&mut App` first, also when it only needs `Tx`: Rune reads a lone argument as the app's state, and ends
  the app when it's pressed. `shell/press_tests.rs` presses what the scenes show, so give a new control a scene.
- `cargo run -p scrappy -- --scene <name> --snap <file.png> [--size 820x560]` draws a scene to a picture, without a
  window. Scenes are in `fake/mod.rs`: add one for a new state, on made-up data only.
- Tests run a page without a window (`Runtime` in the `tests.rs` files): click by key, then look at the state.
- `cargo run -p scrappy -- --data-dir <folder>` runs the real app on data of its own beside the user's.
- `pnpm smoke` runs the real app on a hidden desktop (Windows). Never open a test window on the user's screen.

## How to add a page

1. Add a `View` in `app.rs` and its place in the header (`shell/header.rs`: `PAGES` or `BUTTONS`, with its icon).
2. Write `<page>/mod.rs` and `view.rs`, keep its state in `App`, and draw it in `shell/mod.rs::page`.
3. Give it a scene in light and dark, and a test for what its clicks do.

## Installers and updates

- `build/installer.nsi` is the Windows installer. Versions since 0.2.0 update into it through Tauri's updater, so its
  switches, folder, file names, registry entries and its shortcuts' id stay as they are (ADR-0044).
- `build.bat` first runs `scripts/test-installer.py`: a first install, an update, an install over it and uninstalling,
  under a name of its own. An update skips the shortcuts, so trying only updates misses what a new user gets.
- `scripts/package-mac.sh` and `package-linux.sh` make the others; `scripts/sign-release.mjs` writes `latest.json`.
- Try any change to them under another name: build with `SCRAPPY_TEST_ID`, `SCRAPPY_TEST_UPDATES` and
  `SCRAPPY_TEST_UPDATE_KEY` set, and give `makensis` the names its header lists. Never over the user's own copy.

## Updating iro-ui

Change the tag and Rune's revision together in the root `Cargo.toml` (iro-ui's own `Cargo.toml` names it), and read
iro-ui's `CHANGELOG.md` first. The extension's `package.json` takes the same tag, so both look alike. Never use a path or
a branch.

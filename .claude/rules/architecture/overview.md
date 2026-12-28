# Architecture overview

All logic is in `scrappy-core`. The window is a native Rust app on Rune and iro-ui that shows what core says and passes
clicks on. Read `docs/adr/README.md` first.

## Modules

| Module | Owns | May depend on |
|---|---|---|
| `crates/scrappy-core/` | every behavior | `scrappy-nsfw`, crates.io crates; never `rune` or `iro-ui` |
| `crates/scrappy/` | the window, tray, start entry, scenes | `scrappy-core`, `iro-ui`, `rune` |
| `crates/scrappy-host/` | relaying extension frames to the app | std, a local-socket crate; not `scrappy-core` |
| `crates/scrappy-nsfw/` | how likely a picture is NSFW, from its pixels | std only |
| `extension/` | listing a page's media, sending a pick | WXT, React; the app only through native messaging |

## Where new things go

| New thing | Goes in | Recipe |
|---|---|---|
| Logic of any kind (parsing, files, network, processes) | a module in `crates/scrappy-core/src/` | `core.md` |
| A site, preset or source pack | data in core, or `packs/` | `core.md` |
| A page, or a part of one | `crates/scrappy/src/<page>/` | `window.md` |
| A part several pages use | `crates/scrappy/src/parts/` | `window.md` |
| Something of the system (tray, start entry, window frame) | `crates/scrappy/src/system/` | `window.md` |
| Anything in the browser popup | `extension/entrypoints/` or `extension/lib/` | `extension.md` |
| Cookies, secrets, user input checks, logging | `vault`, `bridge`, `logging` in core | `security.md` |

## Never

- File, network or process work on the window's thread, or logic in the window or the extension. They show and send;
  core decides and does.
- Window code in `scrappy-core` (Cargo refuses it: core has no such dependency).
- A second copy of Rune: it comes at the revision iro-ui's release names, in the root `Cargo.toml`.

## Changing the architecture

A change to modules, dependencies, layout or any ADR's decision needs a new ADR in `docs/adr/` (the old one is marked
superseded, never deleted), an update to `docs/adr/README.md` and to these rules, before the code changes.

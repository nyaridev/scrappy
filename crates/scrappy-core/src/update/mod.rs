//! Update: Scrappy's own updates from its GitHub releases (ADR-0037, ADR-0044). `release` finds a newer version and
//! downloads it, `install` puts it in this one's place. The files are the ones the Tauri versions read, so every version
//! since 0.2.0 updates from the same release.

mod install;
mod release;

pub use install::{After, Way, clean, install};
pub use release::{Release, check, download};

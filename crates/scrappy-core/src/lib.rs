//! scrappy-core: everything Scrappy does, with no window code: the app in `crates/scrappy` calls it off its window's thread
//! and shows what it reports (ADR-0044).

pub mod app;
pub mod bridge;
pub mod crawl;
pub mod dedupe;
pub mod grab;
pub mod hunt;
pub mod jobs;
pub mod library;
pub mod logging;
pub mod media;
pub mod net;
pub mod nsfw;
pub mod settings;
pub mod tools;
pub mod update;
pub mod vault;

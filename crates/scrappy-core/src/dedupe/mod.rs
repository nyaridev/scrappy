//! Dedupe: finds copies in the library, keeps the best of each and moves the others to the system trash: pictures by
//! perceptual hash (ADR-0009), and audio by comparing the sound itself (ADR-0047).

mod fingerprint;
mod group;
mod scan;
mod sound;
mod sounds;

pub use fingerprint::{fingerprint, jpeg_quality};
pub use group::{Picture, Strictness, groups};
pub use scan::{Copy, DuplicateRequest, Duplicates, Found, Group, Kinds, remove_copies, set_auto_strictness, trash};
pub use sounds::{Best, Sound};

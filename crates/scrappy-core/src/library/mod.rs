//! Library: the download folder the user picked, its folder layout, path templates, the catalog in
//! `<root>/.scrappy/library.db` and what it says has been downloaded (ADR-0004), and the folder as it is on disk for
//! the Gallery (ADR-0015), where a file or a downloaded folder can be deleted (ADR-0022), and what its viewer does
//! with a file (ADR-0023). It also keeps which files are NSFW, and videos' tags (ADR-0046).

mod catalog;
mod disk;
mod folder;
mod gallery;
mod history;
mod images;
mod marks;
mod relocate;
mod remove;
mod sounds;
pub mod template;
mod viewing;

pub use catalog::{Record, record};
pub use disk::{Disk, DiskFile, OnChange};
pub use folder::{FolderCheck, LibraryStatus, check, setup, status};
pub use gallery::{Gallery, GalleryFolder, GalleryItem, GalleryQuery, GallerySort, gallery, kind_of};
pub use history::{Day, RecentDownload, Stats, Tally, locate, recent, sources, stats, today};
pub use images::{ImageRow, forget, images, set_fingerprints};
pub use marks::{NsfwOptions, NsfwShow, NsfwStrictness, describe, mark_nsfw, score, set_scores, unchecked};
pub use relocate::{check_move, start_move};
pub use remove::remove;
pub use sounds::{SoundPairs, set_sound_pairs, set_sounds, sound_pairs, sounds};
pub use viewing::MediaView;

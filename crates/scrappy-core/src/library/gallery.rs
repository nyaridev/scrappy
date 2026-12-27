//! Gallery: the library folder's files one page at a time for the Gallery view, filtered by kind, folder and a
//! search, sorted by date, size or name, with the folders for its sidebar, and a picture whole for the lightbox. The
//! folder says what's there; the catalog adds what it knows of each file (ADR-0015, ADR-0021).

// ── Imports ───────────────────────────────
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::catalog;
use super::disk::{Disk, DiskFile};
use super::viewing::{MediaView, view_of};

// ── Constants ─────────────────────────────
/// A file's kind by its extension, when the catalog doesn't know it.
const VIDEO: &[&str] = &["mp4", "mkv", "webm", "mov", "avi", "m4v", "ogv", "flv", "ts", "wmv"];
const AUDIO: &[&str] = &["mp3", "m4a", "opus", "ogg", "oga", "weba", "flac", "wav", "aac", "wma"];
const IMAGE: &[&str] =
    &["jpg", "jpeg", "png", "webp", "gif", "avif", "bmp", "svg", "tif", "tiff", "heic", "heif", "jxl"];

// ── Types ─────────────────────────────────
/// How the gallery is sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GallerySort {
    Newest,
    Oldest,
    Largest,
    Name,
}

/// What the gallery shows: what to filter by and how to sort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GalleryQuery {
    pub kind: Option<String>,
    /// Only files in this folder (relative, `/` separators) and its subfolders.
    pub folder: Option<String>,
    /// Matched anywhere in the file's path, ignoring case.
    pub search: Option<String>,
    pub sort: GallerySort,
}

/// One file in the gallery.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryItem {
    /// Relative to the library root, with `/` separators.
    pub path: String,
    pub name: String,
    pub kind: String,
    pub site: Option<String>,
    pub user: Option<String>,
    pub bytes: u64,
    /// Seconds.
    pub duration: Option<f64>,
    /// When it was downloaded, or changed on disk when the catalog doesn't know it. Unix seconds.
    pub downloaded_at: i64,
    /// What the viewer does with it; `None`: it opens in its app (ADR-0023).
    pub view: Option<MediaView>,
}

/// A folder of the library that holds files, for the sidebar.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryFolder {
    /// Relative to the library root, with `/` separators.
    pub path: String,
    /// Files in it and its subfolders.
    pub files: u32,
}

/// The files that match, the kinds the library holds (for the filter) and its folders, each followed by its own (for the
/// sidebar).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gallery {
    pub items: Vec<GalleryItem>,
    pub kinds: Vec<String>,
    pub folders: Vec<GalleryFolder>,
}

/// What the catalog knows of a file.
struct Known {
    kind: String,
    site: Option<String>,
    user: Option<String>,
    duration: Option<f64>,
    downloaded_at: i64,
}

// ── Private helpers ───────────────────────
fn error(e: rusqlite::Error) -> String {
    format!("Can't read the library catalog: {e}")
}

/// What the catalog knows, by path.
fn known(root: &Path) -> Result<HashMap<String, Known>, String> {
    let connection = catalog::open(root)?;
    let mut statement = connection
        .prepare("SELECT path, kind, site, user, duration_secs, downloaded_at FROM downloads")
        .map_err(error)?;
    let rows = statement
        .query_map([], |row| {
            let known = Known {
                kind: row.get(1)?,
                site: row.get(2)?,
                user: row.get(3)?,
                duration: row.get(4)?,
                downloaded_at: row.get(5)?,
            };
            Ok((row.get::<_, String>(0)?, known))
        })
        .map_err(error)?;
    rows.collect::<Result<_, _>>().map_err(error)
}

/// A file's kind from its extension: a mirror's start page or saved page is a `site`.
fn kind_of(path: &str) -> &'static str {
    let ext = path.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        ext if VIDEO.contains(&ext) => "video",
        ext if AUDIO.contains(&ext) => "audio",
        ext if IMAGE.contains(&ext) => "image",
        "html" if path.starts_with("Sites/") => "site",
        _ => "file",
    }
}

/// Every folder that holds a file, with its count of files (subfolders' included), sorted by name a level at a time: each
/// is followed by all of its own.
fn folders(items: &[GalleryItem]) -> Vec<GalleryFolder> {
    let mut counts: HashMap<&str, u32> = HashMap::new();
    for item in items {
        let ends = item.path.match_indices('/').map(|(at, _)| at);
        for end in ends {
            *counts.entry(&item.path[..end]).or_default() += 1;
        }
    }
    let mut folders: Vec<GalleryFolder> =
        counts.into_iter().map(|(path, files)| GalleryFolder { path: path.to_string(), files }).collect();
    // The name as it is too: two that differ only in case, as Linux has them, each keep theirs together.
    let name = |part: &str| (part.to_lowercase(), part.to_string());
    folders.sort_by_cached_key(|folder| folder.path.split('/').map(name).collect::<Vec<_>>());
    folders
}

fn item(file: &DiskFile, known: Option<&Known>) -> GalleryItem {
    GalleryItem {
        name: file.path.rsplit('/').next().unwrap_or(&file.path).to_string(),
        path: file.path.clone(),
        kind: known.map_or_else(|| kind_of(&file.path).to_string(), |known| known.kind.clone()),
        site: known.and_then(|known| known.site.clone()),
        user: known.and_then(|known| known.user.clone()),
        bytes: file.bytes,
        duration: known.and_then(|known| known.duration),
        downloaded_at: known.map_or(file.modified, |known| known.downloaded_at),
        view: view_of(&file.path),
    }
}

// ── Public API ────────────────────────────
/// The files of the library at `root` that `query` asks for, from what `disk` finds there.
pub fn gallery(root: &Path, disk: &Disk, query: &GalleryQuery) -> Result<Gallery, String> {
    let files = disk.files(root)?;
    let known = known(root)?;
    let all: Vec<GalleryItem> = files.iter().map(|file| item(file, known.get(&file.path))).collect();
    let kinds: BTreeSet<String> = all.iter().map(|item| item.kind.clone()).collect();
    let folders = folders(&all);

    let kind = query.kind.as_deref().filter(|kind| !kind.is_empty());
    let inside = query.folder.as_deref().filter(|folder| !folder.is_empty()).map(|folder| format!("{folder}/"));
    let search = query.search.as_deref().map(|search| search.trim().to_lowercase()).filter(|search| !search.is_empty());
    let mut items: Vec<GalleryItem> = all
        .into_iter()
        .filter(|item| kind.is_none_or(|kind| item.kind == kind))
        .filter(|item| inside.as_deref().is_none_or(|inside| item.path.starts_with(inside)))
        .filter(|item| search.as_deref().is_none_or(|search| item.path.to_lowercase().contains(search)))
        .collect();
    match query.sort {
        GallerySort::Newest => {
            items.sort_by(|a, b| b.downloaded_at.cmp(&a.downloaded_at).then_with(|| a.path.cmp(&b.path)))
        }
        GallerySort::Oldest => {
            items.sort_by(|a, b| a.downloaded_at.cmp(&b.downloaded_at).then_with(|| a.path.cmp(&b.path)))
        }
        GallerySort::Largest => items.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path))),
        GallerySort::Name => items.sort_by_cached_key(|item| (item.name.to_lowercase(), item.path.clone())),
    }
    Ok(Gallery { items, kinds: kinds.into_iter().collect(), folders })
}

#[cfg(test)]
mod tests {
    use super::{GalleryQuery, GallerySort, gallery};
    use crate::library::catalog::{self, Record};
    use crate::library::disk::Disk;
    use std::fs;
    use std::sync::Arc;

    fn add(root: &std::path::Path, path: &str, kind: &'static str, site: &str, size: u64) {
        let record = Record {
            path: path.into(),
            kind,
            source_url: "https://example.com".into(),
            site: Some(site.into()),
            user: None,
            size_bytes: size,
            duration_secs: None,
            codec: None,
            transferred_bytes: size,
        };
        catalog::record(root, &record).unwrap();
    }

    fn query(sort: GallerySort) -> GalleryQuery {
        GalleryQuery { kind: None, folder: None, search: None, sort }
    }

    #[test]
    fn shows_the_folder_with_what_the_catalog_knows() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join(".scrappy")).unwrap();
        fs::create_dir_all(root.join("Videos/b")).unwrap();
        fs::create_dir_all(root.join("Images/a")).unwrap();
        fs::write(root.join("Images/a/zebra.jpg"), "x".repeat(300)).unwrap();
        fs::write(root.join("Videos/b/Apple 100%.mp4"), "x".repeat(900)).unwrap();
        fs::write(root.join("Videos/b/mango_1.mp4"), "x".repeat(100)).unwrap();
        fs::write(root.join("Videos/b/added by hand.mkv"), "x").unwrap();
        add(root, "Images/a/zebra.jpg", "image", "a", 300);
        add(root, "Videos/b/Apple 100%.mp4", "social", "b", 900);
        add(root, "Videos/b/mango_1.mp4", "video", "b", 100);
        // In the catalog, but deleted: not shown.
        add(root, "Videos/b/gone.mp4", "video", "b", 50);
        let disk = Disk::new(Arc::new(|| {}));
        let names = |query: &GalleryQuery| {
            gallery(root, &disk, query).unwrap().items.into_iter().map(|item| item.name).collect::<Vec<_>>()
        };

        assert_eq!(
            names(&query(GallerySort::Name)),
            ["added by hand.mkv", "Apple 100%.mp4", "mango_1.mp4", "zebra.jpg"]
        );
        assert_eq!(names(&query(GallerySort::Largest))[0], "Apple 100%.mp4");
        let videos = GalleryQuery { kind: Some("video".into()), ..query(GallerySort::Name) };
        assert_eq!(names(&videos), ["added by hand.mkv", "mango_1.mp4"], "the catalog's kind wins (social)");
        let percent = GalleryQuery { search: Some("100%".into()), ..query(GallerySort::Name) };
        assert_eq!(names(&percent), ["Apple 100%.mp4"]);
        let folder = GalleryQuery { folder: Some("Videos/b".into()), ..query(GallerySort::Name) };
        assert_eq!(names(&folder), ["added by hand.mkv", "Apple 100%.mp4", "mango_1.mp4"]);
        let prefix = GalleryQuery { folder: Some("Videos/".into()), ..query(GallerySort::Name) };
        assert!(names(&prefix).is_empty(), "a folder is matched whole, not as text");

        let found = gallery(root, &disk, &percent).unwrap();
        assert_eq!(found.kinds, ["image", "social", "video"]);
        let folders: Vec<_> = found.folders.iter().map(|folder| (folder.path.as_str(), folder.files)).collect();
        assert_eq!(folders, [("Images", 1), ("Images/a", 1), ("Videos", 3), ("Videos/b", 3)]);
    }
}

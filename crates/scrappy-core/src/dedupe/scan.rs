//! Scan: duplicate removal over the library as a job. Each picture in the catalog is hashed once (the hash is kept in
//! the catalog), then grouped; audio files are compared by `sounds`; the window takes the groups when the job ends. Copies the user lets go move to the
//! system trash and leave the catalog; nothing is deleted outright (ADR-0009). A hunt can remove its folder's copies
//! itself, with strict matching (ADR-0027).

// ── Imports ───────────────────────────────
use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use serde::Deserialize;

use super::fingerprint::{fingerprint, jpeg_quality};
use super::group::{Picture, Strictness, groups};
use super::sounds::{self, Best, Sound};
use crate::jobs::{Job, JobId, Jobs};
use crate::library::{self, Disk, DiskFile, ImageRow};
use crate::tools::Toolbox;

// ── Constants ─────────────────────────────
/// Pictures hashed at once: each holds its decoded picture (a 24-megapixel photo is about 100 MB) while it's hashed.
const MAX_WORKERS: usize = 8;

// ── Types ─────────────────────────────────
/// A picture's perceptual hash, width and height, as the catalog keeps them.
type Fingerprint = (u64, u32, u32);

/// What to look through, and how alike copies must be.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateRequest {
    /// A folder relative to the library root; `None` for the whole library.
    pub folder: Option<String>,
    pub kinds: Kinds,
    pub strictness: Strictness,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kinds {
    #[default]
    All,
    Pictures,
    Audio,
}

/// One of a group's files.
#[derive(Debug, Clone, PartialEq)]
pub enum Copy {
    Picture(Picture),
    Sound(Sound),
}

/// Two or more copies, the best first.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub copies: Vec<Copy>,
    /// Why the first is the best, for sounds.
    pub best: Option<Best>,
}

/// What a scan found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Found {
    /// Pictures, then sounds, the biggest groups of each first.
    pub groups: Vec<Group>,
    /// How many audio files were left out, as there's no FFmpeg.
    pub unheard: usize,
}

/// Finished scans' groups, until the window takes them.
#[derive(Clone, Default)]
pub struct Duplicates {
    found: Arc<Mutex<HashMap<JobId, Found>>>,
}

// ── State ─────────────────────────────────
/// How alike copies must be when a hunt or a grab removes them on its own (ADR-0034): `Strictness` as a number.
static AUTO: AtomicU8 = AtomicU8::new(0);

// ── Private helpers ───────────────────────
/// A catalog row as a picture, hashed when the catalog has no hash for it yet (the new hash comes back to be kept).
/// `None` for a file that's gone or can't be read. Blocking: decoding a picture is CPU work.
fn picture(root: &Path, row: ImageRow) -> Option<(Picture, Option<Fingerprint>)> {
    let file = root.join(&row.path);
    if !file.is_file() {
        return None;
    }
    let (known, made) = match row.fingerprint {
        Some(known) => (known, None),
        None => match fingerprint(&file) {
            Ok(made) => (made, Some(made)),
            Err(error) => {
                tracing::warn!("Skipped a picture duplicate removal can't read: {error}");
                return None;
            }
        },
    };
    let name = row.path.rsplit('/').next().unwrap_or(&row.path).to_string();
    let format = row.path.rsplit_once('.').map(|(_, ext)| ext.to_ascii_uppercase()).unwrap_or_default();
    let (hash, width, height) = known;
    let quality = jpeg_quality(&file);
    Some((Picture { path: row.path, name, width, height, bytes: row.bytes, format, quality, hash }, made))
}

/// Hashes what isn't hashed yet, on every core, keeps the new hashes (also when cancelled, so the work isn't lost)
/// and groups everything. Blocking: decoding pictures is CPU work.
fn find(root: &Path, folder: Option<&str>, strictness: Strictness, job: &Job) -> Result<Vec<Vec<Picture>>, String> {
    let rows = library::images(root, folder)?;
    let total = rows.len() as u64;
    let (next, done) = (AtomicUsize::new(0), AtomicU64::new(0));
    let cores = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let cores = cores.min(MAX_WORKERS).min(rows.len()).max(1);
    let mut read: Vec<(usize, Picture, Option<Fingerprint>)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..cores)
            .map(|_| {
                scope.spawn(|| {
                    let mut read = Vec::new();
                    while !job.cancelled() {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(row) = rows.get(index) else { break };
                        let name = row.path.rsplit('/').next().map(str::to_string);
                        if let Some((picture, made)) = picture(root, row.clone()) {
                            read.push((index, picture, made));
                        }
                        job.items(done.fetch_add(1, Ordering::Relaxed) + 1, Some(total), name);
                    }
                    read
                })
            })
            .collect();
        workers.into_iter().flat_map(|worker| worker.join().unwrap_or_default()).collect()
    });
    let made: Vec<(String, Fingerprint)> =
        read.iter().filter_map(|(_, picture, made)| made.map(|made| (picture.path.clone(), made))).collect();
    library::set_fingerprints(root, &made)?;
    if job.cancelled() {
        return Err("Cancelled.".into());
    }
    job.items(total, Some(total), None);
    read.sort_by_key(|(index, ..)| *index);
    Ok(groups(read.into_iter().map(|(_, picture, _)| picture).collect(), strictness))
}

/// The audio files the Gallery shows, of the whole library or `folder`.
fn audio(disk: &Disk, root: &Path, folder: Option<&str>) -> Result<Vec<DiskFile>, String> {
    let prefix = folder.map(|folder| format!("{}/", folder.trim_matches('/')));
    let wanted = |file: &&DiskFile| {
        library::kind_of(&file.path) == "audio" && prefix.as_deref().is_none_or(|prefix| file.path.starts_with(prefix))
    };
    Ok(disk.files(root)?.iter().filter(wanted).cloned().collect())
}

/// Everything that was asked for, pictures first.
async fn look(
    toolbox: Toolbox,
    disk: Disk,
    root: PathBuf,
    request: DuplicateRequest,
    job: Job,
) -> Result<Found, String> {
    let DuplicateRequest { folder, kinds, strictness } = request;
    let mut found = Found::default();
    let stopped = |e: tokio::task::JoinError| format!("The scan stopped: {e}");
    if kinds != Kinds::Audio {
        let (root, folder, job) = (root.clone(), folder.clone(), job.clone());
        let pictures = move || find(&root, folder.as_deref(), strictness, &job);
        let pictures = tokio::task::spawn_blocking(pictures).await.map_err(stopped)??;
        let group =
            |copies: Vec<Picture>| Group { copies: copies.into_iter().map(Copy::Picture).collect(), best: None };
        found.groups.extend(pictures.into_iter().map(group));
    }
    if kinds != Kinds::Pictures {
        let own = root.clone();
        let files =
            tokio::task::spawn_blocking(move || audio(&disk, &own, folder.as_deref())).await.map_err(stopped)??;
        if files.len() > 1 && !sounds::can_hear(&toolbox) {
            found.unheard = files.len();
        } else if files.len() > 1 {
            let sounds = sounds::find(&toolbox, &root, files, strictness, &job).await?;
            let group = |(best, copies): (Best, Vec<Sound>)| Group {
                copies: copies.into_iter().map(Copy::Sound).collect(),
                best: Some(best),
            };
            found.groups.extend(sounds.into_iter().map(group));
        }
    }
    Ok(found)
}

/// Every copy but the best of each group in `folder`, matched as strictly as set: the ones a hunt removes.
fn extra_copies(root: &Path, folder: &str, job: &Job) -> Result<Vec<String>, String> {
    let set = usize::from(AUTO.load(Ordering::Relaxed));
    let strictness = [Strictness::Strict, Strictness::Normal, Strictness::Loose][set];
    Ok(find(root, Some(folder), strictness, job)?
        .into_iter()
        .flat_map(|group| group.into_iter().skip(1).map(|picture| picture.path))
        .collect())
}

// ── Public API ────────────────────────────
/// How alike copies must be when a hunt or a grab removes them on its own.
pub fn set_auto_strictness(strictness: Strictness) {
    let index = match strictness {
        Strictness::Strict => 0,
        Strictness::Normal => 1,
        Strictness::Loose => 2,
    };
    AUTO.store(index, Ordering::Relaxed);
}

impl Copy {
    /// Relative to the library root.
    pub fn path(&self) -> &str {
        match self {
            Copy::Picture(picture) => &picture.path,
            Copy::Sound(sound) => &sound.path,
        }
    }
}

impl Duplicates {
    /// Starts a scan of the library at `root` as a job and returns its id; take the groups with `take` once it ends.
    /// Must be called inside a Tokio runtime.
    pub fn start(
        &self,
        jobs: &Arc<Jobs>,
        toolbox: &Toolbox,
        disk: &Disk,
        root: PathBuf,
        request: DuplicateRequest,
    ) -> JobId {
        let (found, toolbox, disk) = (self.found.clone(), toolbox.clone(), disk.clone());
        jobs.start(move |job| async move {
            let id = job.id();
            let all = look(toolbox, disk, root, request, job).await?;
            tracing::info!("Found {} groups of duplicates", all.groups.len());
            found.lock().unwrap_or_else(PoisonError::into_inner).insert(id, all);
            Ok(())
        })
    }

    /// What a finished scan found; once.
    pub fn take(&self, id: JobId) -> Option<Found> {
        self.found.lock().unwrap_or_else(PoisonError::into_inner).remove(&id)
    }
}

/// Moves every copy but the best of each group of strict duplicates in `folder` (relative to the library `root`) to
/// the system trash; returns how many moved. Reports hashing progress on `job`. Blocking: decoding pictures is CPU
/// work.
pub fn remove_copies(root: &Path, folder: &str, job: &Job) -> Result<u32, String> {
    let copies = extra_copies(root, folder, job)?;
    if copies.is_empty() {
        return Ok(0);
    }
    trash(root, &copies)
}

/// Moves the library files at `paths` to the system trash and drops them from the catalog. Returns how many moved;
/// one that can't move stops the rest, and those already moved stay forgotten.
pub fn trash(root: &Path, paths: &[String]) -> Result<u32, String> {
    let mut moved = Vec::new();
    let mut failed = None;
    for path in paths {
        let result = library::locate(root, path)
            .and_then(|file| ::trash::delete(&file).map_err(|e| format!("Can't move {path} to the trash: {e}")));
        match result {
            Ok(()) => moved.push(path.clone()),
            Err(error) => {
                failed = Some(error);
                break;
            }
        }
    }
    library::forget(root, &moved)?;
    tracing::info!("Moved {} duplicates to the trash", moved.len());
    match failed {
        Some(error) => Err(error),
        None => Ok(u32::try_from(moved.len()).unwrap_or(u32::MAX)),
    }
}

#[cfg(test)]
mod tests {
    use super::{Copy, DuplicateRequest, Duplicates, Kinds};
    use crate::dedupe::Strictness;
    use crate::jobs::{JobEvent, JobResult, Jobs};
    use crate::library::{self, Disk, Record};
    use crate::tools::Toolbox;
    use image::{ImageFormat, Rgb, RgbImage};
    use std::fs;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// Soft rings, or with `stripes` a different picture: bold diagonal bands.
    fn picture(stripes: bool) -> RgbImage {
        RgbImage::from_fn(320, 240, |x, y| {
            if stripes {
                let band = if (x + y) / 40 % 2 == 0 { 230 } else { 20 };
                return Rgb([band, band, band]);
            }
            let ring = ((x as f32 - 200.0).hypot(y as f32 - 90.0) / 14.0).sin().abs();
            Rgb([(x * 255 / 320) as u8, (ring * 255.0) as u8, (y * 255 / 240) as u8])
        })
    }

    fn add(root: &std::path::Path, path: &str, image: &RgbImage, format: ImageFormat) {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        image.save_with_format(&file, format).unwrap();
        let size = fs::metadata(&file).unwrap().len();
        let record = Record {
            path: path.into(),
            kind: "image",
            source_url: "https://example.com".into(),
            site: None,
            user: None,
            size_bytes: size,
            duration_secs: None,
            codec: None,
            transferred_bytes: size,
        };
        library::record(root, &record).unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn finds_copies_and_keeps_their_hashes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        fs::create_dir_all(root.join(".scrappy")).unwrap();
        add(&root, "Images/a/cat.png", &picture(false), ImageFormat::Png);
        add(&root, "Images/b/cat.jpg", &picture(false), ImageFormat::Jpeg);
        add(&root, "Images/a/other.png", &picture(true), ImageFormat::Png);

        let ended = Arc::new(Mutex::new(Vec::new()));
        let sink = ended.clone();
        let jobs = Jobs::new(Arc::new(move |event| {
            if let JobEvent::Finished(end) = event {
                sink.lock().unwrap().push(end.result);
            }
        }));
        let duplicates = Duplicates::default();
        let request = DuplicateRequest { folder: None, kinds: Kinds::Pictures, strictness: Strictness::Normal };
        let (toolbox, disk) = (Toolbox::new(root.join("tools")), Disk::new(Arc::new(|| {})));
        let id = duplicates.start(&jobs, &toolbox, &disk, root.clone(), request);
        while ended.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(ended.lock().unwrap()[0], JobResult::Done);
        let groups = duplicates.take(id).unwrap().groups;
        let names: Vec<Vec<&str>> = groups.iter().map(|g| g.copies.iter().map(Copy::path).collect()).collect();
        assert_eq!(names, [["Images/a/cat.png", "Images/b/cat.jpg"]]);
        assert!(matches!(&groups[0].copies[1], Copy::Picture(picture) if picture.quality.is_some()));
        assert!(duplicates.take(id).is_none());
        assert!(library::images(&root, None).unwrap().iter().all(|row| row.fingerprint.is_some()));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn picks_a_folders_extra_copies() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        fs::create_dir_all(root.join(".scrappy")).unwrap();
        add(&root, "Images/cats/cat.png", &picture(false), ImageFormat::Png);
        add(&root, "Images/cats/cat.jpg", &picture(false), ImageFormat::Jpeg);
        add(&root, "Images/cats/other.png", &picture(true), ImageFormat::Png);
        add(&root, "Images/dogs/cat.jpg", &picture(false), ImageFormat::Jpeg);

        let (send, mut found) = tokio::sync::mpsc::unbounded_channel();
        let jobs = Jobs::new(Arc::new(|_| {}));
        let folder_root = root.clone();
        jobs.start(move |job| async move {
            let extra = tokio::task::spawn_blocking(move || super::extra_copies(&folder_root, "Images/cats", &job))
                .await
                .unwrap();
            let _ = send.send(extra);
            Ok(())
        });
        // The PNG is kept over the JPEG; the other folder's copy isn't looked at.
        assert_eq!(found.recv().await.unwrap().unwrap(), ["Images/cats/cat.jpg"]);
    }

    #[test]
    fn refuses_paths_outside_the_library() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".scrappy")).unwrap();
        assert!(super::trash(dir.path(), &["../secret.png".to_string()]).is_err());
        assert_eq!(super::trash(dir.path(), &[]).unwrap(), 0);
    }
}

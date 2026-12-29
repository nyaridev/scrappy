//! Nsfw: checks the library's pictures and videos in the background, the newest first, and keeps how likely each is NSFW
//! in the catalog (ADR-0046). On one core, resting as long as it works. It writes a few files at a time, so what's found
//! shows as it goes, and never while the library is being moved.

// ── Imports ───────────────────────────────
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use scrappy_nsfw::{Model, SIDE};
use tokio::sync::{Mutex, Notify};

use crate::library::{self, Disk, DiskFile, LibraryStatus, NsfwShow};
use crate::media::stills;
use crate::settings::Store;
use crate::tools::{Tool, Toolbox};

// ── Constants ─────────────────────────────
/// Files are kept and shown together until this much time has passed.
const TOGETHER: Duration = Duration::from_secs(3);
/// The longest rest after a file.
const REST: Duration = Duration::from_secs(1);
/// A video with this many frames counts by its second highest, so one odd frame doesn't decide.
const ENOUGH_FRAMES: usize = 3;

// ── Types ─────────────────────────────────
/// Called after files were checked, with how many are left.
pub type OnChecked = Arc<dyn Fn(usize) + Send + Sync>;

/// The background check; clones share it.
#[derive(Clone)]
pub struct Checker {
    toolbox: Toolbox,
    wake: Arc<Notify>,
    writing: Arc<Mutex<()>>,
    on_checked: OnChecked,
}

// ── Private helpers ───────────────────────
/// What a file's pictures come to together; `None` without any.
fn together(mut scores: Vec<f32>) -> Option<f32> {
    scores.sort_by(|a, b| b.total_cmp(a));
    let at = usize::from(scores.len() >= ENOUGH_FRAMES);
    scores.get(at).copied()
}

/// The library folder, while it's there.
fn library_of(settings: &Store) -> Option<PathBuf> {
    match library::status(settings.get().library_root.as_deref()) {
        LibraryStatus::Ready { root } => Some(root),
        _ => None,
    }
}

/// Whether the settings ask for the check: with "Show" nothing is hidden, so nothing is looked at.
fn wanted(settings: &Store) -> bool {
    settings.get().preferences.nsfw.show != NsfwShow::Show
}

fn is_video(file: &DiskFile) -> bool {
    library::kind_of(&file.path) == "video"
}

impl Checker {
    /// How likely `file` is NSFW: `Some(None)` when it can't be read, `None` when it can't be told for now.
    async fn score(&self, model: &Arc<Model>, root: &Path, file: &DiskFile) -> Option<Option<f32>> {
        let path = library::locate(root, &file.path).ok()?;
        let pictures = stills(&self.toolbox, &path, is_video(file), SIDE as u32).await?;
        let model = model.clone();
        let look = move || together(pictures.iter().map(|picture| model.score(picture)).collect());
        tokio::task::spawn_blocking(look).await.ok()
    }

    /// The files of `root` to check, newest first. Without FFmpeg videos wait for it.
    fn left(&self, root: &Path, disk: &Disk) -> Result<Vec<DiskFile>, String> {
        let ffmpeg = self.toolbox.locate(Tool::Ffmpeg).1.is_some();
        let mut left = library::unchecked(root, &disk.files(root)?)?;
        left.retain(|file| library::kind_of(&file.path) == "image" || ffmpeg && is_video(file));
        Ok(left)
    }

    /// Checks files until none are left, or the settings no longer ask for it.
    async fn check(&self, settings: &Store, disk: &Disk) -> Result<(), String> {
        let mut model = None;
        // What couldn't be told this time, which would come up again and again.
        let mut skipped: Vec<DiskFile> = Vec::new();
        loop {
            if !wanted(settings) {
                return Ok(());
            }
            // Only in a library: reading the catalog of another folder would make one there.
            let Some(root) = library_of(settings) else { return Ok(()) };
            let (own, at, disk) = (self.clone(), root.clone(), disk.clone());
            let left = tokio::task::spawn_blocking(move || own.left(&at, &disk)).await.map_err(|e| e.to_string())??;
            let left: Vec<DiskFile> = left.into_iter().filter(|file| !skipped.contains(file)).collect();
            if left.is_empty() {
                return Ok(());
            }
            let model = model.get_or_insert_with(|| Arc::new(Model::load()));
            let (start, mut scores, gave_up) = (Instant::now(), Vec::new(), skipped.len());
            for file in &left {
                // Asked at each file: the answer may have changed while they were listed, or since the last one.
                if !wanted(settings) {
                    break;
                }
                let began = Instant::now();
                match self.score(model, &root, file).await {
                    Some(score) => scores.push((file.clone(), score)),
                    None => skipped.push(file.clone()),
                }
                if start.elapsed() > TOGETHER {
                    break;
                }
                tokio::time::sleep(began.elapsed().min(REST)).await;
            }
            // What was given up on for now isn't waited for.
            let still_to_do = left.len() - scores.len() - (skipped.len() - gave_up);
            let _writing = self.writing.lock().await;
            // The library may have moved while this waited: it's checked where it is now.
            if settings.library_root().as_ref() == Ok(&root) {
                let keep = move || library::set_scores(&root, &scores);
                tokio::task::spawn_blocking(keep).await.map_err(|e| e.to_string())??;
                (self.on_checked)(still_to_do);
            }
        }
    }
}

// ── Public API ────────────────────────────
impl Checker {
    pub fn new(toolbox: Toolbox, on_checked: OnChecked) -> Checker {
        Checker { toolbox, wake: Arc::default(), writing: Arc::default(), on_checked }
    }

    /// The library, the settings or the tools changed: there may be something to check.
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    /// Held while the checker writes to the catalog; the library's move takes it.
    pub fn writing(&self) -> Arc<Mutex<()>> {
        self.writing.clone()
    }

    /// Checks the library now, and again after every `wake`; never ends.
    pub async fn run(self, settings: Store, disk: Disk) {
        loop {
            if let Err(error) = self.check(&settings, &disk).await {
                tracing::warn!("The NSFW check stopped: {error}");
            }
            self.wake.notified().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Checker, together};
    use crate::library::{self, Disk, NsfwShow};
    use crate::settings::Store;
    use crate::tools::Toolbox;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    #[test]
    fn one_odd_frame_does_not_decide() {
        assert_eq!(together(vec![]), None);
        assert_eq!(together(vec![0.9]), Some(0.9));
        assert_eq!(together(vec![0.1, 0.9]), Some(0.9));
        assert_eq!(together(vec![0.1, 0.9, 0.2, 0.0, 0.1, 0.0]), Some(0.2));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn checks_what_is_there_and_what_comes() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Store::load(&dir.path().join("config"));
        let root = dir.path().join("Library");
        library::setup(root.to_str().unwrap(), &settings).unwrap();
        let picture = image::RgbImage::from_fn(64, 48, |x, y| image::Rgb([x as u8, y as u8, 90]));
        picture.save(root.join("Images/one.png")).unwrap();
        std::fs::write(root.join("Images/broken.png"), "x").unwrap();
        std::fs::write(root.join("Audio/song.mp3"), "x").unwrap();

        let told = Arc::new(Mutex::new(Vec::new()));
        let sink = told.clone();
        let checker =
            Checker::new(Toolbox::new(dir.path().join("tools")), Arc::new(move |left| sink.lock().unwrap().push(left)));
        let disk = Disk::new(Arc::new(|| {}));
        tokio::spawn(checker.clone().run(settings.clone(), disk));
        let checked = |path: &'static str| {
            let root = root.clone();
            async move {
                for _ in 0..400 {
                    if library::score(&root, path).unwrap().is_some() {
                        return true;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                false
            }
        };
        assert!(checked("Images/one.png").await);
        // It's told right after the score is kept.
        for _ in 0..400 {
            if !told.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(told.lock().unwrap().last(), Some(&0));

        // One that comes later, once it's woken; with "Show" it isn't looked at.
        let mut all = settings.get();
        all.preferences.nsfw.show = NsfwShow::Show;
        settings.set_preferences(all.preferences.clone()).unwrap();
        picture.save(root.join("Images/two.png")).unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        checker.wake();
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(library::score(&root, "Images/two.png").unwrap(), None);
        all.preferences.nsfw.show = NsfwShow::Hide;
        settings.set_preferences(all.preferences).unwrap();
        checker.wake();
        assert!(checked("Images/two.png").await);
    }

    #[tokio::test]
    async fn makes_no_catalog_in_a_folder_that_is_no_library() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Store::load(&dir.path().join("config"));
        let root = dir.path().join("Folder");
        std::fs::create_dir_all(root.join(".scrappy")).unwrap();
        std::fs::write(root.join("one.png"), "x").unwrap();
        settings.set_library_root(root.clone()).unwrap();
        let checker = Checker::new(Toolbox::new(dir.path().join("tools")), Arc::new(|_| {}));
        checker.check(&settings, &Disk::new(Arc::new(|| {}))).await.unwrap();
        assert_eq!(std::fs::read_dir(root.join(".scrappy")).unwrap().count(), 0);
    }

    /// Prints how likely each picture and video in `SCRAPPY_PICTURES` is NSFW; run with `--ignored --nocapture`.
    #[tokio::test]
    #[ignore = "needs a folder of pictures in SCRAPPY_PICTURES"]
    async fn scores_a_folder() {
        let folder = std::path::PathBuf::from(std::env::var("SCRAPPY_PICTURES").expect("SCRAPPY_PICTURES"));
        let checker = Checker::new(Toolbox::new(folder.join("tools")), Arc::new(|_| {}));
        let model = Arc::new(super::Model::load());
        for file in Disk::new(Arc::new(|| {})).files(&folder).unwrap().iter() {
            let start = std::time::Instant::now();
            let score = checker.score(&model, &folder, file).await;
            println!("{score:?}\t{} ms\t{}", start.elapsed().as_millis(), file.path);
        }
    }
}

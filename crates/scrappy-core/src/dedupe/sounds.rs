//! Sounds: finds copies of the same recording among the library's audio files (ADR-0047). Each file is heard once, then
//! those that may be the same are compared, the best first: a file joins a group only when it's the same as the one
//! that's kept, never through a third.

// ── Imports ───────────────────────────────
use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use futures_util::StreamExt;
use futures_util::stream;
use serde::{Deserialize, Serialize};

use super::group::Strictness;
use super::sound::{Alike, Heard, compare, listen};
use crate::jobs::Job;
use crate::library::{self, DiskFile, SoundPairs};
use crate::media::{SOUND_RATE, Samples, is_lossless, sound_facts};
use crate::tools::{Tool, Toolbox};

// ── Constants ─────────────────────────────
/// Files heard, or groups compared, at once: each runs FFmpeg on a core or two.
const MAX_AT_ONCE: usize = 4;
/// What's heard is kept this many files at a time, so a scan that's stopped or ends with the app isn't for nothing.
const KEEP_EVERY: usize = 25;
/// Bitrates and lengths closer than this are the same: 8 kbps, a tenth of a second.
const SAME_KBPS: u32 = 8;
const SAME_LENGTH: u64 = SOUND_RATE as u64 / 10;

// ── Types ─────────────────────────────────
/// An audio file that has copies.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    /// Relative to the library root.
    pub path: String,
    pub name: String,
    pub bytes: u64,
    /// As people call it: `MP3`, `FLAC`.
    pub format: String,
    /// None for a lossless one: its size says nothing of its quality.
    pub kbps: Option<u32>,
    /// Of what's heard, in seconds, without the silence around it.
    pub length: f64,
}

/// Why the first of a group is the one to keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Best {
    Lossless,
    /// More of the sound kept, by its codec and bitrate.
    Quality,
    Longer,
    /// The same, packed better: both are lossless.
    Smaller,
    Larger,
    /// The others are as good.
    Same,
}

/// What the catalog keeps of a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Kept {
    codec: String,
    kbps: u32,
    #[serde(flatten)]
    heard: Heard,
}

/// A file with what's kept of it.
struct Known {
    file: DiskFile,
    kept: Kept,
}

/// What a scan needs all along.
struct Scan<'a> {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
    root: &'a Path,
    job: &'a Job,
}

// ── Private helpers ───────────────────────
/// What people call a codec.
fn format_name(codec: &str, path: &str) -> String {
    match codec {
        codec if codec.starts_with("pcm_") => path.rsplit_once('.').map_or("PCM".into(), |(_, ext)| ext.to_uppercase()),
        "vorbis" => "Ogg Vorbis".into(),
        "opus" => "Opus".into(),
        "wmav1" | "wmav2" | "wmapro" => "WMA".into(),
        other => other.to_uppercase(),
    }
}

/// How good a lossy bitrate sounds, as the MP3 bitrate that sounds alike: newer codecs need less.
fn as_mp3(codec: &str, kbps: u32) -> u32 {
    let tenths = match codec {
        "opus" => 16,
        "aac" | "vorbis" | "wmapro" => 13,
        _ => 10,
    };
    kbps.saturating_mul(tenths) / 10
}

impl Kept {
    /// Higher is better: lossless first, then by what's in it.
    fn quality(&self) -> (bool, u32) {
        let lossless = is_lossless(&self.codec);
        (lossless, if lossless { self.kbps } else { as_mp3(&self.codec, self.kbps) } / SAME_KBPS)
    }

    fn length(&self) -> u64 {
        self.heard.length() / SAME_LENGTH
    }
}

impl Known {
    /// The best sorts first.
    fn rank(&self) -> impl Ord + use<'_> {
        let bytes = i128::from(self.file.bytes);
        // Of two lossless ones with the same in them the smaller is only packed better.
        let size = if self.kept.quality().0 { bytes } else { -bytes };
        (Reverse(self.kept.quality()), Reverse(self.kept.length()), size, &self.file.path)
    }

    fn sound(&self) -> Sound {
        let (path, codec) = (&self.file.path, &self.kept.codec);
        Sound {
            path: path.clone(),
            name: path.rsplit('/').next().unwrap_or(path).to_string(),
            bytes: self.file.bytes,
            format: format_name(codec, path),
            kbps: (!is_lossless(codec)).then_some(self.kept.kbps),
            length: self.kept.heard.length() as f64 / SOUND_RATE as f64,
        }
    }
}

/// Why `first` is better than `second`, the next best.
fn why(first: &Known, second: &Known) -> Best {
    let ((lossless, quality), (also, other)) = (first.kept.quality(), second.kept.quality());
    match () {
        () if lossless && !also => Best::Lossless,
        () if quality != other => Best::Quality,
        () if first.kept.length() != second.kept.length() => Best::Longer,
        () if first.file.bytes < second.file.bytes => Best::Smaller,
        () if first.file.bytes > second.file.bytes => Best::Larger,
        () => Best::Same,
    }
}

/// Files that may be the same as another, together with every one they may be the same as.
fn clusters(mut known: Vec<Known>) -> Vec<Vec<Known>> {
    known.sort_by_key(|one| one.kept.heard.length());
    let mut parents: Vec<usize> = (0..known.len()).collect();
    for i in 0..known.len() {
        // By length, so the first that's too long ends it.
        for j in i + 1..known.len() {
            if known[j].kept.heard.length() - known[i].kept.heard.length() > SOUND_RATE as u64 {
                break;
            }
            let (a, b) = (super::group::root(&mut parents, i), super::group::root(&mut parents, j));
            if a != b && known[i].kept.heard.may_be(&known[j].kept.heard) {
                parents[a] = b;
            }
        }
    }
    let mut together: HashMap<usize, Vec<Known>> = HashMap::new();
    for (i, one) in known.into_iter().enumerate() {
        together.entry(super::group::root(&mut parents, i)).or_default().push(one);
    }
    together.into_values().filter(|cluster| cluster.len() > 1).collect()
}

fn pair(a: &str, b: &str) -> (String, String) {
    if a < b { (a.into(), b.into()) } else { (b.into(), a.into()) }
}

impl Scan<'_> {
    /// Hears one file. `None` when the scan was stopped.
    async fn hear(&self, file: DiskFile) -> Option<(DiskFile, Kept)> {
        let nothing = Kept { codec: String::new(), kbps: 0, heard: Heard::nothing() };
        let Ok(path) = library::locate(self.root, &file.path) else { return Some((file, nothing)) };
        let Some(facts) = sound_facts(&self.ffprobe, &path).await else { return Some((file, nothing)) };
        let heard = match Samples::read(&self.ffmpeg, &path) {
            Ok(samples) => listen(samples, || self.job.cancelled()).await,
            Err(error) => {
                tracing::warn!("A sound wasn't compared: {error}");
                return None;
            }
        };
        (!self.job.cancelled()).then_some((file, Kept { codec: facts.codec, kbps: facts.kbps, heard }))
    }

    /// Compares two files, or takes what they came to before.
    async fn compared(&self, a: &Known, b: &Known, before: &SoundPairs, new: &Mutex<SoundPairs>) -> Alike {
        let key = pair(&a.file.path, &b.file.path);
        if let Some([worst, stray, dip]) = before.get(&key) {
            return Alike { worst: *worst, stray: *stray, dip: *dip };
        }
        let samples = |one: &Known| Samples::read(&self.ffmpeg, &library::locate(self.root, &one.file.path)?);
        let (Ok(from_a), Ok(from_b)) = (samples(a), samples(b)) else { return Alike::NOT };
        let alike = compare((from_a, &a.kept.heard), (from_b, &b.kept.heard), || self.job.cancelled()).await;
        if self.job.cancelled() {
            return Alike::NOT;
        }
        new.lock().unwrap_or_else(PoisonError::into_inner).insert(key, [alike.worst, alike.stray, alike.dip]);
        alike
    }

    /// The groups among files that may be the same.
    async fn groups(
        &self,
        mut cluster: Vec<Known>,
        strictness: Strictness,
        before: &SoundPairs,
        new: &Mutex<SoundPairs>,
        done: impl Fn(&str),
    ) -> Vec<Vec<Known>> {
        cluster.sort_by(|a, b| a.rank().cmp(&b.rank()));
        let mut groups: Vec<Vec<Known>> = Vec::new();
        for one in cluster {
            let mut into = None;
            for (at, group) in groups.iter().enumerate() {
                if group[0].kept.heard.may_be(&one.kept.heard)
                    && self.compared(&group[0], &one, before, new).await.same(strictness)
                {
                    into = Some(at);
                    break;
                }
            }
            if self.job.cancelled() {
                break;
            }
            done(&one.file.path);
            match into {
                Some(at) => groups[at].push(one),
                None => groups.push(vec![one]),
            }
        }
        groups.retain(|group| group.len() > 1);
        groups
    }
}

fn keep(root: &Path, heard: &mut Vec<(DiskFile, Kept)>) -> Result<(), String> {
    let written = |(file, kept): (DiskFile, Kept)| Some((file, serde_json::to_string(&kept).ok()?));
    let texts: Vec<(DiskFile, String)> = heard.drain(..).filter_map(written).collect();
    library::set_sounds(root, &texts)
}

// ── Public API ────────────────────────────
/// Whether what finding copies of sounds takes is there.
pub(super) fn can_hear(toolbox: &Toolbox) -> bool {
    toolbox.locate(Tool::Ffmpeg).1.is_some() && toolbox.program(Tool::Ffmpeg, "ffprobe").is_some()
}

/// The groups of two or more copies among `files`, each best first and why, the biggest groups first. Files that didn't
/// change since the last time aren't read again.
pub(super) async fn find(
    toolbox: &Toolbox,
    root: &Path,
    files: Vec<DiskFile>,
    strictness: Strictness,
    job: &Job,
) -> Result<Vec<(Best, Vec<Sound>)>, String> {
    let tools = toolbox.locate(Tool::Ffmpeg).1.zip(toolbox.program(Tool::Ffmpeg, "ffprobe"));
    let (ffmpeg, ffprobe) = tools.ok_or("FFmpeg isn't installed.")?;
    let scan = Scan { ffmpeg, ffprobe, root, job };
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let at_once = (cores / 2).clamp(1, MAX_AT_ONCE);
    let name = |path: &str| path.rsplit('/').next().map(str::to_string);

    let texts = library::sounds(root, &files)?;
    let current = |file: &DiskFile| {
        let kept: Kept = serde_json::from_str(texts.get(&file.path)?).ok()?;
        kept.heard.is_current().then_some(kept)
    };
    let mut known = Vec::new();
    let mut left = Vec::new();
    for file in files {
        match current(&file) {
            Some(kept) => known.push(Known { file, kept }),
            None => left.push(file),
        }
    }
    let total = left.len() as u64;
    let mut hearing = stream::iter(left).map(|file| scan.hear(file)).buffer_unordered(at_once);
    let (mut heard, mut done) = (Vec::new(), 0);
    while let Some(one) = hearing.next().await {
        if job.cancelled() {
            break;
        }
        done += 1;
        let Some((file, kept)) = one else { continue };
        job.items(done, Some(total), name(&file.path));
        heard.push((file.clone(), kept.clone()));
        known.push(Known { file, kept });
        if heard.len() >= KEEP_EVERY {
            keep(root, &mut heard)?;
        }
    }
    drop(hearing);
    keep(root, &mut heard)?;
    if job.cancelled() {
        return Err("Cancelled.".into());
    }

    let clusters = clusters(known);
    let (total, done) = (clusters.iter().map(Vec::len).sum::<usize>() as u64, AtomicU64::new(0));
    let (before, new) = (library::sound_pairs(root)?, Mutex::new(SoundPairs::new()));
    let step = |path: &str| {
        job.items(
            done.fetch_add(1, Ordering::Relaxed) + 1,
            Some(total),
            name(path).map(|name| format!("Comparing {name}")),
        );
    };
    let mut comparing = stream::iter(clusters)
        .map(|cluster| scan.groups(cluster, strictness, &before, &new, step))
        .buffer_unordered(at_once);
    let mut groups: Vec<Vec<Known>> = Vec::new();
    while let Some(found) = comparing.next().await {
        groups.extend(found);
        if job.cancelled() {
            break;
        }
    }
    drop(comparing);
    library::set_sound_pairs(root, &new.into_inner().unwrap_or_else(PoisonError::into_inner))?;
    if job.cancelled() {
        return Err("Cancelled.".into());
    }
    groups.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a[0].file.path.cmp(&b[0].file.path)));
    Ok(groups.iter().map(|group| (why(&group[0], &group[1]), group.iter().map(Known::sound).collect())).collect())
}

#[cfg(test)]
mod tests {
    use super::{Best, Heard, Kept, Known, as_mp3, why};
    use crate::dedupe::{Copy, DuplicateRequest, Duplicates, Found, Kinds, Strictness};
    use crate::jobs::{JobEvent, Jobs};
    use crate::library::{Disk, DiskFile};
    use crate::tools::{self, Tool, Toolbox};
    use std::path::Path;
    use std::sync::Arc;
    use std::time::Duration;

    fn known(path: &str, codec: &str, kbps: u32, bytes: u64) -> Known {
        let file = DiskFile { path: path.into(), bytes, modified: 0 };
        Known { file, kept: Kept { codec: codec.into(), kbps, heard: Heard::nothing() } }
    }

    #[test]
    fn keeps_the_best_and_says_why() {
        let best = |mut all: Vec<Known>| {
            all.sort_by(|a, b| a.rank().cmp(&b.rank()));
            (all[0].file.path.clone(), why(&all[0], &all[1]))
        };
        let (flac, wav) = (|| known("a.flac", "flac", 1411, 30), || known("a.wav", "pcm_s16le", 1411, 50));
        let mp3 = |path, kbps, bytes| known(path, "mp3", kbps, bytes);
        assert_eq!(best(vec![mp3("b.mp3", 320, 90), flac()]), ("a.flac".into(), Best::Lossless));
        assert_eq!(best(vec![wav(), flac()]), ("a.flac".into(), Best::Smaller), "packed better");
        assert_eq!(best(vec![mp3("a.mp3", 128, 90), mp3("b.mp3", 320, 80)]), ("b.mp3".into(), Best::Quality));
        assert_eq!(best(vec![known("a.opus", "opus", 128, 9), mp3("b.mp3", 160, 20)]).0, "a.opus");
        assert_eq!(best(vec![mp3("a.mp3", 192, 80), mp3("b.mp3", 193, 90)]), ("b.mp3".into(), Best::Larger));
        assert_eq!(best(vec![mp3("b.mp3", 192, 80), mp3("a.mp3", 192, 80)]), ("a.mp3".into(), Best::Same));
        assert_eq!(as_mp3("opus", 128), 204);
    }

    async fn scan(root: &Path, toolbox: &Toolbox, strictness: Strictness) -> (Found, u64) {
        let (send, mut ended) = tokio::sync::mpsc::unbounded_channel();
        let jobs = Jobs::new(Arc::new(move |event| drop(send.send(event))));
        let duplicates = Duplicates::default();
        let request = DuplicateRequest { folder: None, kinds: Kinds::Audio, strictness };
        let id = duplicates.start(&jobs, toolbox, &Disk::new(Arc::new(|| {})), root.to_path_buf(), request);
        let mut heard = 0;
        loop {
            match tokio::time::timeout(Duration::from_secs(300), ended.recv()).await.unwrap().unwrap() {
                JobEvent::Progress(p) if !p.message.as_deref().unwrap_or_default().starts_with("Comparing") => {
                    heard = heard.max(p.done);
                }
                JobEvent::Progress(_) => {}
                JobEvent::Finished(end) => {
                    return (duplicates.take(id).unwrap_or_else(|| panic!("{:?}", end.result)), heard);
                }
            }
        }
    }

    fn names(found: &Found) -> Vec<Vec<String>> {
        let name = |copy: &Copy| copy.path().rsplit('/').next().unwrap().to_string();
        found.groups.iter().map(|group| group.copies.iter().map(name).collect()).collect()
    }

    /// Finds copies of a made sound in several formats, and hears nothing twice. Needs FFmpeg in `SCRAPPY_TOOLS` or on
    /// the `PATH`; run with `cargo test -p scrappy-core -- --ignored`.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs FFmpeg"]
    async fn finds_copies_in_other_formats() {
        let toolbox = Toolbox::new(std::env::var("SCRAPPY_TOOLS").unwrap_or_default().into());
        let ffmpeg = toolbox.locate(Tool::Ffmpeg).1.expect("FFmpeg");
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join(".scrappy")).unwrap();
        std::fs::create_dir_all(root.join("Audio")).unwrap();
        // Two pieces of noise in bands that come and go, and one of them with something more in it.
        let piece = |seed: u32| format!("anoisesrc=d=12:c=pink:r=44100:a=0.4:seed={seed},tremolo=f=3:d=0.7");
        let more = format!("{},volume=1[a];sine=f=700:d=12,volume=0.3[b];[a][b]amix=normalize=0", piece(1));
        for (name, source, how) in [
            ("one.flac", piece(1), &["-c:a", "flac"][..]),
            ("one again.mp3", piece(1), &["-b:a", "192k", "-metadata", "title=Another"]),
            ("one later.ogg", format!("{},adelay=1700:all=1", piece(1)), &["-c:a", "libvorbis", "-b:a", "128k"]),
            ("one and more.flac", more, &["-c:a", "flac"]),
            ("two.mp3", piece(2), &["-b:a", "192k"]),
            ("silence.mp3", "anullsrc=d=12".into(), &[]),
            ("silence too.mp3", "anullsrc=d=12".into(), &[]),
        ] {
            let mut command = tools::command(&ffmpeg);
            command.args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", &source]).args(how);
            let made = command.arg(root.join("Audio").join(name)).status().await.unwrap();
            assert!(made.success(), "{name}");
        }
        std::fs::write(root.join("Audio/broken.mp3"), "no song").unwrap();
        let (found, heard) = scan(root, &toolbox, Strictness::Normal).await;
        assert_eq!(names(&found), [["one.flac", "one again.mp3", "one later.ogg"]]);
        assert_eq!((found.groups[0].best, heard, found.unheard), (Some(Best::Lossless), 8, 0));
        let (again, heard) = scan(root, &toolbox, Strictness::Normal).await;
        assert_eq!((again, heard), (found, 0), "nothing changed, so nothing is heard");
        let nowhere = Toolbox::new(root.join("none"));
        if nowhere.locate(Tool::Ffmpeg).1.is_none() {
            assert_eq!(scan(root, &nowhere, Strictness::Normal).await.0.unheard, 8);
        }
    }

    /// Prints what a scan of the audio in `SCRAPPY_SONGS`, a library, comes to; for trying the limits on real files.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "needs a folder of songs"]
    async fn tries_a_folder() {
        let Ok(root) = std::env::var("SCRAPPY_SONGS") else { return };
        let toolbox = Toolbox::new(std::env::var("SCRAPPY_TOOLS").unwrap_or_default().into());
        for strictness in [Strictness::Strict, Strictness::Normal, Strictness::Loose] {
            let start = std::time::Instant::now();
            let (found, heard) = scan(Path::new(&root), &toolbox, strictness).await;
            println!("{strictness:?}: {} groups, {heard} files heard, {:.1?}", found.groups.len(), start.elapsed());
            for group in &found.groups {
                println!("  {:?}: {}", group.best, group.copies.iter().map(Copy::path).collect::<Vec<_>>().join(" | "));
            }
        }
    }
}

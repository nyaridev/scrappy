//! Made up: a library, downloads and links that don't exist, for scenes and tests.

// ── Imports ───────────────────────────────
use scrappy_core::app::{UpdateStatus, UpdateStep};
use scrappy_core::dedupe::{Best, Copy, Group, Picture, Sound};
use scrappy_core::grab::{Find, FindKind, Kept, PageScan};
use scrappy_core::hunt::{HuntSource, HuntStatus, Pack, Packs, SourceState};
use scrappy_core::jobs::{JobPhase, JobProgress};
use scrappy_core::library::{Day, FolderCheck, GalleryFolder, GalleryItem, MediaView, RecentDownload, Stats, Tally};
use scrappy_core::media::{DownloadEntry, DownloadSource, DownloadState, ListEntry, Probe, Section};
use scrappy_core::tools::{Tool, ToolSource, ToolStatus};

use crate::format;

// ── Constants ─────────────────────────────
const TITLES: [&str; 8] = [
    "How a lighthouse lamp is made",
    "Building a wooden kayak, part 2",
    "Night train through the mountains",
    "Ten soups for a cold week",
    "The quietest room in the world",
    "Restoring a 1962 film projector",
    "A walk along the frozen coast",
    "Synth jam no. 14",
];

// ── Private helpers ───────────────────────
fn tally(name: &str, files: u32, megabytes: u64) -> Tally {
    Tally { name: name.into(), files, bytes: megabytes * 1_000_000 }
}

fn entry(id: u32, state: DownloadState, title: &str) -> DownloadEntry {
    let done = state == DownloadState::Done;
    DownloadEntry {
        id,
        source: DownloadSource::Download,
        url: format!("https://example.com/watch/{id}"),
        title: title.into(),
        preset: "Video (MP4)".into(),
        state,
        thumbnail: (!id.is_multiple_of(4)).then(|| format!("data:image/png;base64,{id}")),
        file: Some(if done { format!("Videos/example/Channel/{title}.mp4") } else { "Videos/example".into() }),
        files: None,
        skipped: None,
        size: done.then_some(48_300_000 + u64::from(id) * 1_700_000),
        error: None,
        types: Vec::new(),
    }
}

// ── Public API ────────────────────────────
pub fn stats() -> Stats {
    let day = |i: u32| Day {
        day: format!("2026-{:02}-{:02}", if i < 4 { 11 } else { 12 }, if i < 4 { 27 + i } else { i - 3 }),
        files: [3, 0, 7, 12, 5, 1, 0, 9, 22, 4][(i % 10) as usize],
        bytes: u64::from(i % 10) * 84_000_000,
    };
    Stats {
        files: 12_408,
        bytes: 184_300_000_000,
        kinds: vec![
            tally("video", 1_204, 131_000),
            tally("social", 2_980, 31_400),
            tally("image", 7_900, 14_100),
            tally("audio", 310, 6_800),
            tally("site", 14, 1_000),
        ],
        sites: vec![
            tally("youtube", 1_010, 0),
            tally("bluesky", 760, 0),
            tally("instagram", 522, 0),
            tally("example.com", 210, 0),
            tally("vimeo", 48, 0),
        ],
        days: (0..30).map(day).collect(),
    }
}

const TAGS: [&str; 7] = ["music", "travel", "cooking", "how-to & style", "cats", "trains", "film & animation"];

pub fn recent() -> Vec<RecentDownload> {
    let kinds = ["video", "social", "image", "audio", "video", "file", "image", "site"];
    let files = TITLES.iter().zip(kinds).enumerate();
    let file = |(i, (title, kind)): (usize, (&&str, &str))| RecentDownload {
        path: format!("Videos/example/{title}.mp4"),
        name: (*title).into(),
        kind: kind.into(),
        site: Some("example.com".into()),
        bytes: 48_300_000 + i as u64 * 9_100_000,
        downloaded_at: format::now() - i as i64 * 40_000,
        nsfw: i == 2,
    };
    files.map(file).collect()
}

/// One of each state, newest first.
pub fn downloads() -> Vec<DownloadEntry> {
    use DownloadState::{Cancelled, Done, Failed, Queued, Running};
    let mut entries: Vec<_> = [Queued, Running, Running, Running, Done, Done, Failed, Cancelled, Done]
        .into_iter()
        .enumerate()
        .map(|(i, state)| entry(20 - i as u32, state, TITLES[i % TITLES.len()]))
        .collect();
    let profile = &mut entries[2];
    (profile.source, profile.title) = (DownloadSource::Grab, "bsky.app/profile/example".into());
    (profile.types, profile.thumbnail) = (vec!["JPG".into(), "MP4".into()], None);
    entries[4].error = Some("Kept without audio".into());
    let list = &mut entries[5];
    (list.source, list.files, list.skipped) = (DownloadSource::Scrape, Some(212), Some(3));
    list.file = Some("Sites/example.com".into());
    entries[6].error = Some("The site says this video is private.".into());
    entries
}

/// How far the running ones are.
pub fn progress() -> Vec<JobProgress> {
    let of = |id, phase, done, total, message: Option<&str>| JobProgress {
        id,
        phase,
        done,
        total,
        speed: Some(6_400_000),
        eta: Some(42),
        message: message.map(Into::into),
    };
    vec![
        of(19, JobPhase::Download, 61_000_000, Some(148_000_000), None),
        of(18, JobPhase::Items, 34, Some(120), Some("photo_0034.jpg")),
        of(17, JobPhase::Encode, 71, Some(100), None),
    ]
}

/// Many finished ones, for the list's length.
pub fn many_downloads(count: u32) -> Vec<DownloadEntry> {
    (0..count).rev().map(|i| entry(100 + i, DownloadState::Done, TITLES[(i % 8) as usize])).collect()
}

fn videos(count: u32, tall: bool) -> Vec<ListEntry> {
    let video = |i: u32| ListEntry {
        url: format!("https://example.com/{}/{i}", if tall { "short" } else { "video" }),
        title: format!("{}, part {}", TITLES[(i % 8) as usize], i + 1),
        duration: (!tall).then(|| f64::from(80 + i * 97 % 2400)),
        views: Some(u64::from(i) * 7_919 % 2_000_000),
        tall,
    };
    (0..count).map(video).collect()
}

/// A single video.
pub fn video() -> Probe {
    Probe {
        url: "https://example.com/watch/1".into(),
        title: TITLES[0].into(),
        channel: Some("Example Workshop".into()),
        duration: Some(1_284.0),
        site: Some("Example".into()),
        thumbnail: Some("data:image/png;base64,1".into()),
        heights: vec![2160, 1440, 1080, 720, 480, 360],
        count: None,
        more: false,
        files: false,
        items: Vec::new(),
        sections: Vec::new(),
        entries: Vec::new(),
        video: None,
    }
}

/// A playlist read from one of its videos.
pub fn playlist() -> Probe {
    let (title, video) = ("Everything about boats".into(), Some("https://example.com/watch/1".into()));
    Probe { title, video, duration: None, count: Some(40), entries: videos(40, false), ..self::video() }
}

/// A channel with two lists.
pub fn channel() -> Probe {
    let list = |title: &str, count: u32, tall| Section {
        url: format!("https://example.com/@workshop/{}", title.to_lowercase()),
        title: title.into(),
        count,
        more: false,
        entries: videos(count, tall),
    };
    let sections = vec![list("Videos", 320, false), list("Shorts", 64, true)];
    Probe { title: "Example Workshop".into(), duration: None, count: Some(384), sections, ..self::video() }
}

/// A profile whose files are kept as they are.
pub fn profile() -> Probe {
    Probe {
        title: "example.bsky.social".into(),
        channel: None,
        duration: None,
        site: Some("Bluesky".into()),
        thumbnail: None,
        heights: Vec::new(),
        count: Some(50),
        more: true,
        files: true,
        items: vec!["photo_0001.jpg".into(), "photo_0002.jpg".into(), "clip_0003.mp4".into()],
        ..self::video()
    }
}

/// A page with `count` finds, sorted as scrappy-core sends them.
pub fn page(count: u32) -> PageScan {
    let find = |i: u32| {
        let (kind, name) = match (i * 10).checked_div(count).unwrap_or(0) {
            0 | 1 => (FindKind::Video, format!("clip_{:02}.mp4", i + 1)),
            2 => (FindKind::Audio, format!("track_{:02}.mp3", i + 1)),
            3 => (FindKind::Stream, format!("live_{:02}.m3u8", i + 1)),
            9 => (FindKind::Other, format!("manual_{:02}.pdf", i + 1)),
            _ => (FindKind::Image, format!("photo_{:04}_long_name_from_the_page.jpg", i + 1)),
        };
        // Every seventh is under the smallest size, every fifth doesn't say.
        let size = if i % 7 == 6 { Some(4_000) } else { (i % 5 != 4).then_some(90_000 + u64::from(i) * 71_000) };
        Find { url: format!("https://example.com/files/{name}"), kind, name, size }
    };
    let finds: Vec<Find> = (0..count).map(find).collect();
    let states = [Kept::Saving, Kept::Saved, Kept::Known, Kept::Big, Kept::Failed { message: "404 Not Found".into() }];
    let kept = finds.iter().zip(states).map(|(find, state)| (find.url.clone(), state)).collect();
    let (url, title) = ("https://example.com/lighthouses".into(), Some("Lighthouses of the north".into()));
    PageScan { url, title, finds, pages: 4, kept }
}

/// Two packs that come with Scrappy and one of the user's.
pub fn packs() -> Packs {
    let pack = |id: &str, name: &str, group: Option<&str>, web, sites: &[&str]| Pack {
        id: id.into(),
        name: name.into(),
        group: group.map(Into::into),
        web,
        sites: sites.iter().map(|site| (*site).into()).collect(),
        off: vec!["pixabay.com".into()],
        built_in: group.is_some(),
    };
    let general = ["unsplash.com", "commons.wikimedia.org", "flickr.com", "pixabay.com"];
    let packs = vec![
        pack("general", "General", Some("Basics"), true, &general),
        pack("photos", "Photos", Some("Basics"), false, &["500px.com", "flickr.com"]),
        pack("mine", "Harbours", None, false, &["example.com"]),
    ];
    Packs { packs, problems: Vec::new() }
}

/// A hunt halfway: one source of each state.
pub fn hunt_status() -> HuntStatus {
    let source = |name: &str, state, [read, found, saved]: [u32; 3], problem: Option<&str>| HuntSource {
        name: name.into(),
        state,
        read,
        found,
        saved,
        limit: 50,
        problem: problem.map(Into::into),
    };
    let sources = vec![
        source("DuckDuckGo Images", SourceState::Done, [100, 100, 50], None),
        source("Bing Images", SourceState::Reading, [31, 100, 24], None),
        source("Yandex Images", SourceState::Failed, [0, 0, 0], Some("The engine asked for a captcha.")),
        source("unsplash.com", SourceState::Reading, [12, 40, 22], None),
        source("flickr.com", SourceState::Searching, [0, 0, 0], None),
        source("Any site", SourceState::Waiting, [0, 0, 0], None),
    ];
    HuntStatus { sources, removing: false, removed: None }
}

/// A library of `count` files and its folders: videos have tags, and every ninth file is NSFW.
pub fn gallery(count: u32) -> (Vec<GalleryItem>, Vec<GalleryFolder>) {
    let item = |i: u32| {
        let title = TITLES[(i % 8) as usize];
        let (folder, extension, kind, view) = match i % 5 {
            0 | 1 => ("Videos/example/Workshop", "mp4", "video", Some(MediaView::Video)),
            2 => ("Images/lighthouses", "jpg", "image", Some(MediaView::Picture)),
            3 => ("Social/bluesky/example", "jpg", "social", Some(MediaView::Picture)),
            _ => ("Audio/example", "mp3", "audio", Some(MediaView::Audio)),
        };
        let name = format!("{title} {i:05}.{extension}");
        GalleryItem {
            path: format!("{folder}/{name}"),
            name,
            kind: kind.into(),
            site: Some("example".into()),
            user: None,
            bytes: 2_300_000 + u64::from(i % 97) * 1_900_000,
            duration: (i % 5 < 2 || i % 5 == 4).then(|| f64::from(40 + i % 3_000)),
            downloaded_at: format::now() - i64::from(i) * 900,
            view,
            tags: if i % 5 < 2 { vec![TAGS[(i % 7) as usize].into(), "workshop".into()] } else { Vec::new() },
            nsfw: i % 9 == 7,
        }
    };
    let folder = |(path, share): (&str, u32)| GalleryFolder { path: path.into(), files: count * share / 5 };
    let folders = [
        ("Audio", 1),
        ("Audio/example", 1),
        ("Images", 1),
        ("Images/lighthouses", 1),
        ("Social", 1),
        ("Social/bluesky", 1),
        ("Social/bluesky/example", 1),
        ("Videos", 2),
        ("Videos/example", 2),
        ("Videos/example/Workshop", 2),
    ];
    ((0..count).map(item).collect(), folders.map(folder).into())
}

/// Three groups of copies, each one's best first.
pub fn duplicates() -> Vec<Group> {
    let copy = |group: usize, i: u32| {
        Copy::Picture(Picture {
            path: format!("Images/lighthouses/{} {i}.jpg", TITLES[group]),
            name: format!("{} {i}.jpg", TITLES[group]),
            width: 2400 / (i + 1),
            height: 1600 / (i + 1),
            bytes: 1_840_000 / u64::from(i + 1),
            format: "JPG".into(),
            quality: Some(94 - (i * 9) as u8),
            hash: 0,
        })
    };
    let group = |(group, copies)| Group { copies: (0..copies).map(|i| copy(group, i)).collect(), best: None };
    [2, 6, 3].into_iter().enumerate().map(group).collect()
}

/// Recordings with copies in other formats.
pub fn sound_duplicates() -> Vec<Group> {
    let sound = |path: &str, format: &str, kbps, length, bytes| {
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        Copy::Sound(Sound { path: path.into(), name, bytes, format: format.into(), kbps, length })
    };
    let group = |best, copies: Vec<Copy>| Group { copies, best: Some(best) };
    vec![
        group(
            Best::Lossless,
            vec![
                sound("Audio/Lighthouse at Dawn.flac", "FLAC", None, 254.0, 31_400_000),
                sound("Audio/Lighthouse at Dawn (Official Audio).mp3", "MP3", Some(320), 254.0, 10_200_000),
                sound("Audio/old/lighthouse-dawn-final-2.m4a", "AAC", Some(128), 254.1, 4_100_000),
            ],
        ),
        group(
            Best::Quality,
            vec![
                sound(
                    "Audio/Rain on the Harbour, one hour of rain for sleeping and studying.opus",
                    "Opus",
                    Some(128),
                    3600.0,
                    57_600_000,
                ),
                sound("Audio/Rain on the Harbour.mp3", "MP3", Some(128), 3600.0, 57_700_000),
            ],
        ),
        group(
            Best::Same,
            vec![
                sound("Audio/Interview, part 1.mp3", "MP3", Some(192), 1804.0, 43_300_000),
                sound("Audio/Interview, part 1 (1).mp3", "MP3", Some(192), 1804.0, 43_300_000),
            ],
        ),
    ]
}

/// The four tools: two missing and one old, or all there with one from the system.
pub fn some_tools(needed: bool) -> Vec<ToolStatus> {
    let tool = |tool, source, version: Option<&str>, pinned: &str, outdated| ToolStatus {
        tool,
        source,
        version: version.map(Into::into),
        pinned_version: pinned.into(),
        outdated,
        downloadable: true,
        job: None,
    };
    let (yt_dlp, deno) = if needed { (ToolSource::Missing, None) } else { (ToolSource::Scrappy, Some("2.5.4")) };
    vec![
        tool(Tool::YtDlp, yt_dlp, (!needed).then_some("2026.05.01"), "2026.05.01", false),
        tool(Tool::Deno, yt_dlp, deno, "2.5.4", false),
        tool(Tool::GalleryDl, ToolSource::Scrappy, Some("1.30.1"), "1.31.0", needed),
        tool(Tool::Ffmpeg, ToolSource::System, Some("8.0"), "8.0", false),
    ]
}

/// A folder that's there, empty or with files in it.
pub fn folder_check(empty: bool) -> FolderCheck {
    FolderCheck { path: "C:/path/to/media".into(), exists: true, writable: true, empty, library: false }
}

/// Version 9.9.9 is out.
pub fn update_status(step: Option<UpdateStep>) -> UpdateStatus {
    let progress = step.map(|_| 0.42);
    let checked_at = Some(format::now() - 3600);
    UpdateStatus { latest: Some("9.9.9".into()), step, progress, checked_at, ..UpdateStatus::new(true) }
}

//! Pictures: the small pictures of the window: library files, a list's videos, finds and downloads. A page asks for one
//! as it draws it; the last asked for loads first, so what's on screen comes before what was scrolled past. A page that
//! scrolls asks for what's near too, which loads after the rest. The ones used last are kept.

// ── Imports ───────────────────────────────
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;

use iro_ui::rune::{Image, ImageCache, ImageLimits, Tx};
use scrappy_core::grab::{self, FindKind};
use scrappy_core::media::picture_bytes;

use crate::app::App;
use crate::backend::{Backend, Services};
use crate::wake::Wake;

// ── Constants ─────────────────────────────
/// How many load at once.
const AT_ONCE: usize = 8;
/// How many wait: those before were scrolled past, and are asked for again when they come back.
const WAITING: usize = 200;
/// How many are kept, and how many go at once when it's more.
const KEPT: usize = 300;
const DROPPED: usize = 50;
/// Pictures that arrive this close together, in seconds, show together, so a full page draws a few times, not a hundred.
const TOGETHER: f64 = 0.03;

// ── Types ─────────────────────────────────
/// Where a picture comes from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// A library file, by its path in the library.
    File(String),
    /// The same, blurred: it shows only that something is there.
    Blurred(String),
    /// A listed video, by its link.
    Entry(String),
    Find(String, FindKind),
    /// One that came along as a `data:` URL.
    Data(Arc<str>),
}

/// A picture as it is now.
#[derive(Clone)]
pub enum Picture {
    Loading,
    /// There's none, or it can't be shown.
    None,
    Ready(Image),
}

struct Slot {
    picture: Picture,
    /// When it was asked for last, counted in askings.
    used: u64,
    /// A page draws it, so its arrival shows; else it was only asked for ahead.
    drawn: bool,
    /// It had no picture and may have one by now.
    again: bool,
}

/// What a source came to: a file to read, or its bytes.
enum Found {
    File(PathBuf),
    Bytes(Vec<u8>),
}

pub struct Pictures {
    backend: Backend,
    images: Arc<ImageCache>,
    slots: RefCell<HashMap<Source, Slot>>,
    waiting: RefCell<Vec<Source>>,
    loading: Cell<usize>,
    asked: Cell<u64>,
    /// The libraries so far: a file's picture from one before the last is dropped.
    library: u32,
    /// When the first that isn't shown yet arrived.
    arrived: Option<f64>,
    /// One of those takes the place of the same file's other picture, which shows meanwhile.
    swaps: bool,
}

// ── Private helpers ───────────────────────
impl Source {
    fn in_library(&self) -> bool {
        self.other().is_some()
    }

    /// The same library file's other picture: blurred when this is the clear one, or the clear one.
    pub fn other(&self) -> Option<Source> {
        match self {
            Source::File(path) => Some(Source::Blurred(path.clone())),
            Source::Blurred(path) => Some(Source::File(path.clone())),
            _ => None,
        }
    }
}

async fn find(services: &Services, source: Source) -> Option<Found> {
    let link = match source {
        Source::File(path) => {
            let found = services.thumbnails.of_file(&services.library().ok()?, &path).await;
            return found.ok().flatten().map(Found::File);
        }
        Source::Blurred(path) => {
            return services.thumbnails.blurred(&services.library().ok()?, &path).await.map(Found::Bytes);
        }
        Source::Entry(url) => services.downloads.probes().preview(&url).await,
        Source::Find(url, kind) => grab::thumbnail(&services.thumbnails, &url, kind).await,
        Source::Data(url) => Some(url.to_string()),
    };
    picture_bytes(&link?).map(Found::Bytes)
}

/// Decodes a found picture; blocks until it's done.
fn decode(images: &ImageCache, found: Found) -> Option<Image> {
    let still = ImageLimits::new().with_first_frame_only(true);
    let image = match found {
        Found::File(path) => images.file_with_limits(path, 320.0, 1.0, still),
        Found::Bytes(bytes) => images.load_with_limits(bytes, still),
    };
    image.wait().is_ok().then_some(image)
}

/// A made-up picture: a gradient of the source's own, for scenes.
fn made_up(images: &ImageCache, source: &Source) -> Picture {
    const SIZE: (u32, u32) = (160, 90);
    let mut hash = DefaultHasher::new();
    let blurred = matches!(source, Source::Blurred(_));
    // A file's two pictures are of the same thing.
    if blurred {
        source.other().hash(&mut hash)
    } else {
        Some(source).hash(&mut hash)
    }
    let [r, g, b, ..] = hash.finish().to_le_bytes();
    // One in eight has none.
    if r % 8 == 0 {
        return Picture::None;
    }
    // Stripes on the clear one, so the two can be told apart.
    let stripe = |x: u32, y: u32| if !blurred && (x + y) % 16 < 3 { 50 } else { 0 };
    let shade = |from: u8, x: u32, y: u32| (u32::from(from) / 2 + 40 + x / 2 + y / 3 + stripe(x, y)).min(255) as u8;
    let pixels = (0..SIZE.1).flat_map(|y| (0..SIZE.0).map(move |x| (x, y)));
    let pixels: Vec<u8> = pixels.flat_map(|(x, y)| [shade(r, x, y), shade(g, y, x), shade(b, x, x), 255]).collect();
    let image = images.rgba(SIZE.0, SIZE.1, pixels);
    let _ = image.wait();
    Picture::Ready(image)
}

// ── Public API ────────────────────────────
impl Pictures {
    pub fn new(backend: Backend) -> Pictures {
        Pictures {
            backend,
            // Each is waited for off the window's thread, so nothing needs waking.
            images: Arc::new(ImageCache::new(Arc::new(|| {}))),
            slots: RefCell::default(),
            waiting: RefCell::default(),
            loading: Cell::default(),
            asked: Cell::default(),
            library: 0,
            arrived: None,
            swaps: false,
        }
    }

    /// The picture as far as it is, starting to load it when it's new.
    pub fn get(&self, source: Source) -> Picture {
        let used = self.asked.replace(self.asked.get() + 1);
        let mut slots = self.slots.borrow_mut();
        if let Some(slot) = slots.get_mut(&source) {
            slot.used = used;
            if !std::mem::replace(&mut slot.drawn, true) && matches!(slot.picture, Picture::Loading) {
                // It was asked for ahead and is wanted now: before the others.
                let mut waiting = self.waiting.borrow_mut();
                if let Some(at) = waiting.iter().position(|one| *one == source) {
                    waiting.remove(at);
                    waiting.push(source.clone());
                }
            }
            let picture = slot.picture.clone();
            // It keeps its icon meanwhile: a page of songs would pulse at every change.
            if std::mem::take(&mut slot.again) {
                self.waiting.borrow_mut().push(source);
                drop(slots);
                self.load();
            }
            return picture;
        }
        let picture = if self.backend.is_live() { Picture::Loading } else { made_up(&self.images, &source) };
        slots.insert(source.clone(), Slot { picture: picture.clone(), used, drawn: true, again: false });
        if self.backend.is_live() {
            let mut waiting = self.waiting.borrow_mut();
            waiting.push(source);
            if waiting.len() > WAITING {
                slots.remove(&waiting.remove(0));
            }
            drop((waiting, slots));
            self.load();
        }
        picture
    }

    /// The picture, if it's there already.
    pub fn there(&self, source: &Source) -> Option<Image> {
        match &self.slots.borrow().get(source)?.picture {
            Picture::Ready(image) => Some(image.clone()),
            _ => None,
        }
    }

    /// Loads a picture that's about to scroll into view, after those that are.
    pub fn ahead(&self, source: Source) {
        let used = self.asked.replace(self.asked.get() + 1);
        let mut slots = self.slots.borrow_mut();
        if let Some(slot) = slots.get_mut(&source) {
            slot.used = used;
            return;
        }
        let mut waiting = self.waiting.borrow_mut();
        if waiting.len() >= WAITING || !self.backend.is_live() {
            return;
        }
        slots.insert(source.clone(), Slot { picture: Picture::Loading, used, drawn: false, again: false });
        waiting.insert(0, source);
        drop((waiting, slots));
        self.load();
    }

    #[cfg(test)]
    pub fn asked_for(&self, source: &Source) -> bool {
        self.slots.borrow().contains_key(source)
    }

    /// Where pictures are decoded, for what shows one large.
    pub fn images(&self) -> Arc<ImageCache> {
        self.images.clone()
    }

    /// Forgets the library's files: they're another library's from now on.
    pub fn forget_files(&mut self) {
        let file = |source: &Source| source.in_library();
        self.waiting.get_mut().retain(|source| !file(source));
        self.slots.get_mut().retain(|source, _| !file(source));
        self.library += 1;
    }

    /// Asks again for the files that had no picture: the library or the tools changed.
    pub fn try_again(&mut self) {
        for slot in self.slots.get_mut().values_mut() {
            slot.again = matches!(slot.picture, Picture::None);
        }
    }

    /// Starts as many as may load at once.
    fn load(&self) {
        while self.loading.get() < AT_ONCE {
            let Some(source) = self.waiting.borrow_mut().pop() else { return };
            self.loading.set(self.loading.get() + 1);
            let (images, asked, library) = (self.images.clone(), source.clone(), self.library);
            self.backend.ask(
                |services| async move {
                    let found = find(&services, asked).await?;
                    tokio::task::spawn_blocking(move || decode(&images, found)).await.ok().flatten()
                },
                move |s, image, tx| s.pictures.land(source, library, image, tx),
            );
        }
    }

    fn land(&mut self, source: Source, library: u32, image: Option<Image>, tx: &mut Tx) {
        self.loading.set(self.loading.get() - 1);
        self.load();
        let old = library != self.library && source.in_library();
        let swaps = source.other().is_some_and(|other| self.there(&other).is_some());
        let slots = self.slots.get_mut();
        let mut shows = false;
        if let Some(slot) = slots.get_mut(&source).filter(|_| !old) {
            let had_none = matches!(slot.picture, Picture::None);
            slot.picture = image.map_or(Picture::None, Picture::Ready);
            shows = slot.drawn && !(had_none && matches!(slot.picture, Picture::None));
        }
        if slots.len() > KEPT {
            let mut used: Vec<u64> = slots.values().map(|slot| slot.used).collect();
            used.sort_unstable();
            let oldest = used[DROPPED];
            slots.retain(|_, slot| slot.used >= oldest || matches!(slot.picture, Picture::Loading));
        }
        if shows {
            self.swaps |= swaps;
            self.arrived.get_or_insert(tx.clock());
        }
        tx.live_only();
    }
}

/// Shows what arrived; says whether something did.
pub fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let Some(arrived) = s.pictures.arrived else { return false };
    let left = arrived + TOGETHER - now;
    if left > 0.0 {
        Wake::Pictures.after(tx, left);
        return false;
    }
    s.pictures.arrived = None;
    if std::mem::take(&mut s.pictures.swaps) {
        tx.animated();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_loaded_ahead_redraws_nothing_until_a_page_draws_it() {
        let mut pictures = Pictures::new(Backend::default());
        for (name, drawn) in [("near", false), ("seen", true)] {
            let source = Source::File(name.into());
            pictures
                .slots
                .get_mut()
                .insert(source.clone(), Slot { picture: Picture::Loading, used: 0, drawn, again: false });
            pictures.loading.set(1);
            pictures.land(source.clone(), 0, None, &mut Tx::default());
            assert_eq!(pictures.arrived.is_some(), drawn, "{name}");
            assert!(matches!(pictures.get(source), Picture::None), "{name} is there once it's asked for");
        }
    }

    #[test]
    fn a_file_without_a_picture_keeps_its_icon_while_its_asked_for_again() {
        let mut pictures = Pictures::new(Backend::default());
        let source = Source::File("song.mp3".into());
        let slot = Slot { picture: Picture::None, used: 0, drawn: true, again: false };
        pictures.slots.get_mut().insert(source.clone(), slot);
        // As if others were loading, so it waits.
        pictures.loading.set(AT_ONCE);
        pictures.try_again();
        for _ in 0..2 {
            assert!(matches!(pictures.get(source.clone()), Picture::None));
            assert_eq!(pictures.waiting.get_mut().len(), 1, "it's asked for once");
        }
        pictures.waiting.get_mut().clear();
        pictures.land(source, 0, None, &mut Tx::default());
        assert!(pictures.arrived.is_none(), "still none, so nothing is drawn");
    }
}

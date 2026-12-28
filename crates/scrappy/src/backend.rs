//! Backend: scrappy-core's parts, kept for as long as the app runs, and how the window asks them for something. All of
//! it happens off the window's thread; an answer comes back to the state. A window on made-up data (a scene, a test) has
//! no backend, so nothing there touches the disk or the network.

// ── Imports ───────────────────────────────
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use iro_ui::rune::{AppHandle, Tx};
use scrappy_core::bridge::{self, Bridge};
use scrappy_core::crawl::Mirrors;
use scrappy_core::dedupe::Duplicates;
use scrappy_core::grab::{Inbox, Scans};
use scrappy_core::hunt::Hunts;
use scrappy_core::jobs::{JobEvent, Jobs, Reporter};
use scrappy_core::library::{Disk, OnChange};
use scrappy_core::media::{Downloads, Thumbnails};
use scrappy_core::nsfw::Checker;
use scrappy_core::settings::Store;
use scrappy_core::tools::Toolbox;
use scrappy_core::vault::{KeySource, Vault};
use tokio::runtime::Runtime;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::app::{self, App};
use crate::config::{self, Folders};
use crate::reports;

// ── Constants ─────────────────────────────
/// Reports of jobs reach the window together, this far apart: twenty downloads would otherwise draw it 200 times a
/// second.
const REPORT_EVERY: Duration = Duration::from_millis(100);
/// Keeps the sign-ins of a copy on data of its own (`--data-dir`), which is for tests and never opens the keychain.
const TEST_KEY: [u8; 32] = [7; 32];

// ── Types ─────────────────────────────────
/// Everything the window can ask of scrappy-core.
pub struct Services {
    pub folders: Folders,
    pub settings: Store,
    pub toolbox: Toolbox,
    pub vault: Vault,
    pub downloads: Downloads,
    pub jobs: Arc<Jobs>,
    pub inbox: Inbox,
    pub duplicates: Duplicates,
    pub scans: Scans,
    pub mirrors: Mirrors,
    pub hunts: Hunts,
    pub disk: Disk,
    pub thumbnails: Thumbnails,
    pub nsfw: Checker,
    /// Tells the window that the library changed.
    pub library_changed: OnChange,
}

/// Made on a background thread as the app starts; whoever needs it sooner waits there.
type Shared = Arc<LazyLock<Arc<Services>, Box<dyn FnOnce() -> Arc<Services> + Send>>>;
type Save = Box<dyn FnOnce(&Services) + Send>;

/// The way to the services; clones share it.
#[derive(Clone, Default)]
pub struct Backend(Option<Live>);

#[derive(Clone)]
struct Live {
    window: AppHandle<App>,
    services: Shared,
    saves: UnboundedSender<Save>,
}

// ── State ─────────────────────────────────
/// Runs the background work. Never dropped, so quitting doesn't wait for work that's under way.
fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| Runtime::new().expect("the background runtime"))
}

// ── Private helpers ───────────────────────
/// Gathers what jobs report and hands it over in one go, only the latest of each job's progress.
fn reporter(window: AppHandle<App>) -> Reporter {
    let waiting: Arc<Mutex<Vec<JobEvent>>> = Arc::default();
    Arc::new(move |event| {
        let mut queue = waiting.lock().unwrap_or_else(PoisonError::into_inner);
        let first = queue.is_empty();
        if let JobEvent::Progress(new) = &event {
            queue.retain(|old| !matches!(old, JobEvent::Progress(old) if old.id == new.id));
        }
        queue.push(event);
        if first {
            let (waiting, window) = (waiting.clone(), window.clone());
            runtime().spawn(async move {
                tokio::time::sleep(REPORT_EVERY).await;
                let events = std::mem::take(&mut *waiting.lock().unwrap_or_else(PoisonError::into_inner));
                window.update(move |s, tx| reports::take(s, events, tx));
            });
        }
    })
}

fn services(window: &AppHandle<App>, folders: Folders, settings: Store) -> Services {
    if let Err(error) = scrappy_core::logging::init(&folders.logs) {
        eprintln!("scrappy: no log: {error}");
    }
    let saved = settings.get();
    scrappy_core::app::apply(&saved);
    let toolbox = Toolbox::new(folders.data.join("tools"));
    let key = if config::own().is_some() { KeySource::Fixed(TEST_KEY) } else { KeySource::Keychain };
    let vault = Vault::open(&folders.data, key);
    let downloads = Downloads::new(toolbox.clone(), vault.clone()).kept_in(&folders.data).limited(&saved.downloads);
    let jobs = Jobs::new(reporter(window.clone()));
    jobs.continue_after(downloads.last_id());
    let (handed, changed, checked) = (window.clone(), window.clone(), window.clone());
    let nsfw =
        Checker::new(toolbox.clone(), Arc::new(move |left| checked.update(move |s, tx| app::checked(s, left, tx))));
    let checker = nsfw.clone();
    let library_changed: OnChange = Arc::new(move || {
        changed.update(app::library_changed);
        checker.wake();
    });
    Services {
        inbox: Inbox::new(Arc::new(move || handed.update(app::handed))),
        disk: Disk::new(library_changed.clone()),
        library_changed,
        nsfw,
        thumbnails: Thumbnails::new(toolbox.clone()),
        duplicates: Duplicates::default(),
        scans: Scans::default(),
        mirrors: Mirrors::default(),
        hunts: Hunts::default(),
        folders,
        settings,
        toolbox,
        vault,
        downloads,
        jobs,
    }
}

/// What goes on by itself: the extension's listener, the NSFW check, and the tools' versions read ahead before yt-dlp updates itself.
fn begin(services: &Arc<Services>) {
    let bridge = Bridge {
        downloads: services.downloads.clone(),
        jobs: services.jobs.clone(),
        settings: services.settings.clone(),
        vault: services.vault.clone(),
        inbox: services.inbox.clone(),
    };
    tokio::spawn(bridge::serve(bridge, bridge::socket_name(config::own().as_deref())));
    tokio::spawn(services.nsfw.clone().run(services.settings.clone(), services.disk.clone()));
    let (toolbox, update) = (services.toolbox.clone(), services.settings.get().preferences.update_yt_dlp);
    tokio::spawn(async move {
        toolbox.status().await;
        if update {
            toolbox.update_yt_dlp().await;
        }
    });
}

// ── Public API ────────────────────────────
impl Services {
    /// The library folder, or an error before there is one.
    pub fn library(&self) -> Result<PathBuf, String> {
        self.settings.library_root()
    }
}

impl Backend {
    /// Starts scrappy-core for `window`.
    pub fn start(window: AppHandle<App>, folders: Folders, settings: Store) -> Backend {
        let handle = window.clone();
        let make: Box<dyn FnOnce() -> Arc<Services> + Send> =
            Box::new(move || Arc::new(services(&handle, folders, settings)));
        let services: Shared = Arc::new(LazyLock::new(make));
        let (saves, mut asked) = unbounded_channel::<Save>();
        let own = services.clone();
        runtime().spawn_blocking(move || begin(&own));
        let own = services.clone();
        // One after the other, so the last change is the one that stays.
        runtime().spawn(async move {
            while let Some(save) = asked.recv().await {
                let own = own.clone();
                let _ = tokio::task::spawn_blocking(move || save(&own)).await;
            }
        });
        Backend(Some(Live { window, services, saves }))
    }

    /// Runs `work`, which may block, then `done` with its answer on the window's thread.
    pub fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Services) -> T + Send + 'static,
        done: impl FnOnce(&mut App, T, &mut Tx) + Send + 'static,
    ) {
        let Some(Live { window, services, .. }) = self.0.clone() else { return };
        runtime().spawn_blocking(move || {
            let answer = work(&services);
            window.update(move |s, tx| done(s, answer, tx));
        });
    }

    /// The same for work that waits, for the network or a tool.
    pub fn ask<T: Send + 'static, F: Future<Output = T> + Send + 'static>(
        &self,
        work: impl FnOnce(Arc<Services>) -> F + Send + 'static,
        done: impl FnOnce(&mut App, T, &mut Tx) + Send + 'static,
    ) {
        let Some(Live { window, services, .. }) = self.0.clone() else { return };
        runtime().spawn(async move {
            let Ok(services) = tokio::task::spawn_blocking(move || LazyLock::force(&services).clone()).await else {
                return;
            };
            let answer = work(services).await;
            window.update(move |s, tx| done(s, answer, tx));
        });
    }

    /// Runs `done` in `wait`, also while the window is closed.
    pub fn after(&self, wait: Duration, done: impl FnOnce(&mut App, &mut Tx) + Send + 'static) {
        let Some(Live { window, .. }) = self.0.clone() else { return };
        runtime().spawn(async move {
            tokio::time::sleep(wait).await;
            window.update(done);
        });
    }

    /// Runs `work` after every save asked for before it, then `done`. Says whether there's anything to save to.
    pub fn save<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Services) -> T + Send + 'static,
        done: impl FnOnce(&mut App, T, &mut Tx) + Send + 'static,
    ) -> bool {
        let Some(Live { window, saves, .. }) = self.0.clone() else { return false };
        saves
            .send(Box::new(move |services| {
                let answer = work(services);
                window.update(move |s, tx| done(s, answer, tx));
            }))
            .is_ok()
    }

    /// Whether there's a scrappy-core behind it: not on made-up data.
    pub fn is_live(&self) -> bool {
        self.0.is_some()
    }

    /// The window; `None` on made-up data.
    pub fn window(&self) -> Option<AppHandle<App>> {
        self.0.as_ref().map(|live| live.window.clone())
    }
}

//! Scrappy: downloads media from any site and keeps a gallery of it. Only wires things up; each part is its own module.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod backend;
mod config;
mod download;
mod downloads;
mod duplicates;
#[cfg(any(test, debug_assertions))]
mod fake;
mod format;
mod gallery;
mod grab;
mod home;
mod hunt;
mod motion;
mod parts;
mod pictures;
mod preferences;
mod reports;
mod scrape;
mod settings;
mod setup;
mod shell;
mod system;
mod theme;
mod tools;
mod update;
mod viewer;
mod wake;

use iro_ui::rune::{self, AppSpec, Titlebar};
use scrappy_core::settings::{Look, Settings, Store};

use app::{App, Frame};
use backend::Backend;
use shell::{curtain, leaving};
use system::{edge, taskbar_icon, tray, tray_menu};

// ── Constants ─────────────────────────────
const SIZE: (f32, f32) = (1200.0, 780.0);
const MIN_SIZE: (f32, f32) = (820.0, 560.0);

/// The window's states on made-up data, for pictures and checks: `cargo run -- --scene home --snap home.png`.
#[cfg(debug_assertions)]
const SCENES: &[app::Scene] = fake::SCENES;
#[cfg(not(debug_assertions))]
const SCENES: &[app::Scene] = &[];

// ── Private helpers ───────────────────────
// The frame for this system: its own when the look asks for it, else overlay on macOS and custom elsewhere.
fn frame_for(look: &Look) -> Frame {
    match look.native_frame {
        true => Frame::Native,
        false if cfg!(target_os = "macos") => Frame::Overlay,
        false => Frame::Custom,
    }
}

fn main() {
    // shortcut: under the system's title bar Rune shows a playing video on a layer of its own, and a seek then uncovers
    // a picture from before it; drop this once it puts the last one there first.
    #[cfg(windows)]
    // SAFETY: nothing else runs yet, and on Windows other threads may read variables meanwhile anyway.
    unsafe {
        std::env::set_var("RUNE_VIDEO_LAYER", "0");
    }
    rune::set_app_id(config::ID);
    // The icon `build.rs` puts in the program.
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    let quits = config::asks_to_quit(std::env::args_os());
    // A second start brings the running copy forward and ends here.
    if !rune::is_headless() && !rune::single_instance(&config::instance()) {
        if !quits {
            // From a terminal this looks like the new build opening, while it's the running copy's window.
            eprintln!("scrappy: another copy is running, so this start went to it. Quit it from its tray icon first.");
        }
        return;
    }
    system::first::go();
    // There's no running copy to quit.
    if quits {
        return;
    }
    let folders = config::folders();
    // A picture shows its scene, not this PC's library.
    let store = (!rune::is_headless()).then(|| Store::load(&folders.config));
    let settings = store.as_ref().map_or_else(Settings::default, Store::get);
    let frame = frame_for(&settings.look);

    let mut window = rune::App::new(AppSpec {
        min_size: Some(MIN_SIZE),
        scenes: SCENES,
        fonts: iro_ui::fonts::FILES,
        families: iro_ui::fonts::FAMILIES,
        poll: Some(app::poll),
        on_key: Some(viewer::key),
        ..AppSpec::without_init("Scrappy", SIZE, shell::view)
    });
    if frame != Frame::Native {
        let (x, y) = shell::TRAFFIC_LIGHTS;
        let bar = Titlebar::new(shell::HEIGHT).traffic_lights(x, y).controls(frame == Frame::Overlay);
        window = window.titlebar(bar);
    }
    let handle = window.handle();
    let menu = cfg!(windows).then(|| tray_menu::add(&mut window));
    let mut icon = None;
    let mut backend = Backend::default();
    if let Some(store) = store {
        backend = Backend::start(handle.clone(), folders, store);
        icon = tray::add(handle.clone(), menu).map_err(|error| eprintln!("scrappy: no tray icon: {error}")).ok();
        if config::at_sign_in() {
            window = window.windowless();
            // Without "Close to tray" the window is where the app lives, so it waits in the taskbar.
            if !settings.preferences.close_to_tray || icon.is_none() {
                handle.show();
                handle.minimize();
            }
        }
        handle.update(App::start);
    }
    let app = handle.clone();
    window
        .on_window(move |window: &rune::WindowHandle| {
            taskbar_icon::attach(window);
            if frame == Frame::Custom {
                let app = app.clone();
                edge::attach(window, move || app.update(curtain::minimize));
            }
        })
        // The view rounds the window's corners, larger than the system's, and leaves the rest of them open.
        .transparent(cfg!(windows) && frame == Frame::Custom)
        // What's inside keeps step with the window's edge while it's dragged; without this the two reach the screen apart
        // and it shakes. `RUNE_RESIZE_SYNC=0` turns it off, to compare. A transparent window, as the app's own frame
        // on Windows, goes without it.
        .resize_sync(rune::ResizeSync::On)
        .init(move || {
            let mut app = App::new(backend, settings, frame);
            if cfg!(windows) && frame == Frame::Custom {
                app.curtain = curtain::State::away();
            }
            app
        })
        .prewarm_shaders(curtain::shader())
        .on_visibility(curtain::seen)
        .on_close_request(curtain::asked)
        .args(config::others())
        .centered()
        .media_keys()
        // Whether closing the window ends the app is `app::closed`'s call.
        .keep_running()
        .on_close(app::closed)
        .on_quit_request_with_reason(leaving::requested)
        .on_quit_cleanup(leaving::PATIENCE, leaving::clean_up)
        .on_open_args(app::started_again)
        // The right-click menus of text are the app's own too; macOS's have more in them.
        .in_window_popup_menus(cfg!(windows))
        .on_field_menu(shell::text_menu::field)
        .on_popup_menu(shell::text_menu::selection)
        .run();
    drop(icon);
}

//! Browser: the sites whose sign-in Scrappy remembers, each with Forget, also on a right click; then the extension: which
//! browsers reach this app, and the extension's files for this version, downloaded for the user to load (ADR-0040).

// ── Imports ───────────────────────────────
use std::path::{Path, PathBuf};

use iro_ui::rune::{El, Tx, col};
use iro_ui::style::Look;
use iro_ui::{Button, MenuAction, MenuEntry, Property, PropertyList, Size, Variant, icons};
use scrappy_core::bridge::{self, HostStatus};
use scrappy_core::vault::RememberedSite;

use super::section;
use crate::app::App;
use crate::backend::Services;
use crate::parts::ends::words_end;
use crate::parts::menu::{Menu, with_menu};
use crate::parts::note;
use crate::parts::rows::{around, setting};
use crate::theme::px;
use crate::{config, format};

// ── Constants ─────────────────────────────
const FORGET: &str = "Forget";

// ── Types ─────────────────────────────────
#[derive(Default)]
pub struct State {
    sites: Option<Vec<RememberedSite>>,
    host: Option<HostStatus>,
    connecting: bool,
    files: Option<PathBuf>,
    fetching: bool,
}

// ── Private helpers ───────────────────────
/// The app's folder, where scrappy-host sits.
fn beside() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|error| format!("Can't find the app: {error}"))?;
    exe.parent().map(Path::to_path_buf).ok_or_else(|| "Can't find the app's folder.".into())
}

fn sites(services: &Services) -> Result<Vec<RememberedSite>, String> {
    services.vault.sites()
}

fn forget(s: &mut App, site: String) {
    s.backend.run(
        move |services| services.vault.forget(&site).and_then(|()| sites(services)),
        |s, left, tx| match left {
            Ok(left) => s.preferences.browser.sites = Some(left),
            Err(why) => s.fail("Couldn't forget the sign-in", why, tx),
        },
    );
}

/// Connects the browsers to this app, or takes them off it.
fn connect(s: &mut App, on: bool) {
    s.preferences.browser.connecting = true;
    s.backend.run(
        move |services| {
            // The browsers belong to the installed app: a copy on data of its own must not take them.
            if config::own().is_some() {
                return Err("A copy with its own data can't connect browsers.".into());
            }
            let (app, data) = (beside()?, &services.folders.data);
            if on { bridge::connect(&app, data) } else { Ok(bridge::disconnect(&app, data)) }
        },
        move |s, status, tx| {
            s.preferences.browser.connecting = false;
            match status {
                Ok(status) => s.preferences.browser.host = Some(status),
                Err(why) if on => s.fail("Couldn't connect the browsers", why, tx),
                Err(why) => s.fail("Couldn't disconnect the browsers", why, tx),
            }
        },
    );
}

/// Downloads the extension when it isn't there yet, then opens its folder.
fn get_files(s: &mut App) {
    s.preferences.browser.fetching = true;
    s.backend.ask(
        |services| async move { bridge::fetch_extension(&services.folders.data, env!("CARGO_PKG_VERSION")).await },
        |s, folder, tx: &mut Tx| {
            s.preferences.browser.fetching = false;
            let opened = folder.and_then(|folder| {
                s.preferences.browser.files = Some(folder.clone());
                tx.open_path(folder).map_err(|error| error.to_string())
            });
            if let Err(why) = opened {
                s.fail("Couldn't get the extension", why, tx);
            }
        },
    );
}

fn site(s: &App, look: &Look, first: bool, site: &RememberedSite) -> El {
    let count = if site.cookies == 1 { "1 cookie".into() } else { format!("{} cookies", site.cookies) };
    let when = format::when(site.saved_at, format::now(), s.clock_24.get());
    let (press, menu) = (site.site.clone(), site.site.clone());
    let button = Button::new(FORGET).key(format!("forget-{press}")).size(Size::Sm).variant(Variant::Ghost);
    let button = button.on_press(move |s: &mut App| forget(s, press.clone()));
    let line = setting(&site.site, Some(&format!("{count} · {when}")), |c| words_end(c, button.build(c)));
    let line = if first { line } else { line.follows(false) };
    with_menu(line.build(look).role("listitem"), format!("site-{menu}"), move |_| {
        let site = menu.clone();
        let entry = MenuEntry::Action(MenuAction::new(FORGET).icon(&icons::TRASH).danger(true));
        Some(Menu::new(vec![entry], move |s, _, _| forget(s, site.clone())))
    })
}

fn extension(s: &App, look: &Look) -> El {
    let own = &s.preferences.browser;
    let connected = own.host.as_ref().map_or(&[][..], |host| &host.connected);
    let button = if connected.is_empty() {
        let ready = own.host.as_ref().is_some_and(|host| host.available);
        let button = Button::new("Connect browsers").key("connect").variant(Variant::Primary);
        button.disabled(!ready).on_press(|s: &mut App| connect(s, true))
    } else {
        Button::new("Disconnect").key("connect").on_press(|s: &mut App| connect(s, false))
    };
    let about = match &own.host {
        Some(host) if !host.available => "scrappy-host isn't next to the app.",
        _ => "Lets the Scrappy extension in Chrome, Brave, Edge, Chromium and Firefox reach this app.",
    };
    let names = if connected.is_empty() { "None".into() } else { connected.join(", ") };
    let mut facts = vec![Property::new("Connected", names)];
    if let Some(files) = &own.files {
        let files = files.display().to_string();
        facts.push(Property::new("Extension files", files.as_str()).mono().copy(files));
    }
    let (label, icon) = match own.files {
        Some(_) => ("Open extension folder", &icons::FOLDER_OPEN),
        None => ("Download extension", &icons::DOWNLOAD),
    };
    let files = Button::new(label).key("extension-files").size(Size::Sm).icon(icon).loading(own.fetching);
    let how = "In Chrome, Brave or Edge: open the extensions page, turn on Developer mode, then Load unpacked and pick \
               this folder.";
    let parts = vec![
        note(look, about).wrap(),
        // Without its first and last row's own room.
        PropertyList::new("extension", &facts).build(look).my(-px(look, "--iro-space-1")),
        col().w_full().items_start().child(files.on_press(get_files).build(look)),
        note(look, how).wrap(),
    ];
    section(look, "Browser extension", &icons::PUZZLE, Some(button.loading(own.connecting)), parts)
}

// ── Public API ────────────────────────────
/// Reads the sign-ins, the connected browsers and the extension's files.
pub fn read(s: &mut App) {
    s.backend.run(sites, |s, found, tx| match found {
        Ok(found) => s.preferences.browser.sites = Some(found),
        Err(why) => s.fail("Couldn't read the sign-ins", why, tx),
    });
    s.backend.run(
        |services| {
            let data = &services.folders.data;
            let host = beside().ok().map(|app| bridge::host_status(&app, data));
            (host, bridge::extension_files(data, env!("CARGO_PKG_VERSION")))
        },
        |s, (host, files), _| (s.preferences.browser.host, s.preferences.browser.files) = (host, files),
    );
}

pub fn view(s: &App, look: &Look) -> [El; 2] {
    let inside = match s.preferences.browser.sites.as_deref() {
        None => None,
        Some([]) => Some(note(look, "None")),
        Some(sites) => {
            let rows = sites.iter().enumerate().map(|(at, one)| site(s, look, at == 0, one));
            Some(around(look, rows).role("list").label("Signed-in sites"))
        }
    };
    [section(look, "Signed-in sites", &icons::KEY, None, inside.into_iter().collect()), extension(s, look)]
}

impl State {
    #[cfg(any(test, debug_assertions))]
    pub fn pretend() -> State {
        let site = |site: &str, cookies, days: i64| RememberedSite {
            site: site.into(),
            cookies,
            saved_at: format::now() - days * 86_400,
        };
        State {
            sites: Some(vec![
                site("example.com", 12, 0),
                site("video.example.org", 1, 1),
                site("photos.example", 34, 40),
            ]),
            host: Some(HostStatus { connected: vec!["Chrome".into(), "Firefox".into()], available: true }),
            files: Some("C:/path/to/Scrappy extension".into()),
            ..State::default()
        }
    }
}

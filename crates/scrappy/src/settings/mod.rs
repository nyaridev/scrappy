//! Settings: tabs of cards (ADR-0034): Library (its folder, NSFW files), Downloads (how they run, the proxy, what they save), Tools, Browser (the
//! sign-ins and the extension), Views (what Grab, Scrape and Hunt start with) and App (the look, updates, the tray).

mod about;
mod browser;
mod downloads;
mod library;
mod nsfw;
mod starts;

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{El, Icon, col, row};
use iro_ui::style::Look;
use iro_ui::{Button, SectionTitle, Size, Switch, Tab, Tabs, icons};

use crate::app::{App, View};
use crate::motion;
use crate::parts::{card, head, note, typed};
use crate::shell::page::{COLUMN, scrolling};
use crate::theme::px;
use crate::tools;

// ── Constants ─────────────────────────────
const TABS: [(&str, &Icon); 6] = [
    ("Library", &icons::FOLDER),
    ("Downloads", &icons::DOWNLOAD),
    ("Tools", &icons::WRENCH),
    ("Browser", &icons::GLOBE),
    ("Views", &icons::SLIDERS),
    ("App", &icons::INFO),
];

// ── Types ─────────────────────────────────
pub struct State {
    tab: &'static str,
    library: library::State,
    browser: browser::State,
}

impl Default for State {
    fn default() -> State {
        State { tab: TABS[0].0, library: library::State::default(), browser: browser::State::default() }
    }
}

// ── Private helpers ───────────────────────
/// A card: its title with a button at the right, then what's in it.
fn section(look: &Look, title: &str, icon: &'static Icon, action: Option<Button>, inside: Vec<El>) -> El {
    let action = action.map(|action| action.size(Size::Sm).build(look));
    let mut parts = vec![head(look, SectionTitle::new(title).icon(icon), action)];
    parts.extend(inside);
    card(look, parts)
}

/// Fields beside each other, wrapping.
fn fields(look: &Look, fields: impl IntoIterator<Item = El>) -> El {
    row().w_full().flex_wrap().gap(px(look, "--iro-space-4")).children(fields)
}

/// A setting that's on or off.
fn switch(look: &Look, key: &str, label: &str, on: bool, set: fn(&mut App, bool)) -> El {
    Switch::new(on).key(key).label(label).on_toggle(move |s: &mut App| set(s, !on)).build(look)
}

/// The same with a line about it, under its name.
fn switch_with(look: &Look, switch: El, about: &str) -> El {
    // Past the switch itself, where its name starts.
    let about = row().pl(px(look, "--iro-space-6") + px(look, "--iro-space-4")).child(note(look, about).wrap());
    col().w_full().gap(px(look, "--iro-space-1")).items_start().child(switch).child(about)
}

fn switches(look: &Look, switches: impl IntoIterator<Item = El>) -> El {
    col().w_full().gap(px(look, "--iro-space-3")).items_start().children(switches)
}

fn tools_tab(s: &App, look: &Look) -> El {
    let busy = tools::installing(s);
    let label = if tools::missing(s) { "Download missing" } else { "Update" };
    let get = (tools::updatable(s) || busy)
        .then(|| Button::new(label).key("get-tools").icon(&icons::DOWNLOAD).loading(busy).on_press(tools::install));
    let on = s.settings.preferences.update_yt_dlp;
    let update = switch(look, "update-yt-dlp", "Update yt-dlp when Scrappy starts", on, |s, on| {
        crate::preferences::set_preferences(s, move |all| all.update_yt_dlp = on);
    });
    section(look, "Tools", &icons::WRENCH, get, vec![tools::list(s, look), update])
}

// ── Public API ────────────────────────────
/// The library is being moved.
pub fn moving(s: &App) -> bool {
    library::moving(s)
}

/// Settings opened: what it shows of the system and the sign-ins is read again.
pub fn opened(s: &mut App) {
    tools::read(s);
    browser::read(s);
}

pub fn poll(s: &mut App) {
    if s.view != View::Settings {
        return;
    }
    let all = &s.settings.preferences;
    let (proxy, name, languages) =
        (all.proxy.clone(), all.media.name_template.clone(), all.media.subtitle_languages.clone());
    typed::follow(s, downloads::PROXY, &proxy);
    typed::follow(s, downloads::NAME, &name);
    typed::follow(s, downloads::LANGUAGES, &languages);
}

pub fn view(s: &App, look: &Rc<Look>, layer: &mut Vec<El>) -> El {
    let tabs = TABS.map(|(name, icon)| Tab::new(name, name).icon(icon));
    let tabs = Tabs::new("settings-tabs", &tabs, s.preferences.tab).label("Settings").on_pick(|s: &mut App, picked| {
        if let Some((name, _)) = TABS.iter().find(|(name, _)| *name == picked) {
            s.preferences.tab = name;
        }
    });
    let tabs = tabs.build(&**look, layer).w_full();
    let mut parts = Vec::new();
    match s.preferences.tab {
        "Library" => parts.extend([library::view(s, look, layer), nsfw::view(s, look)]),
        "Downloads" => parts.extend(downloads::view(s, look, layer)),
        "Tools" => parts.push(tools_tab(s, look)),
        "Browser" => parts.extend(browser::view(s, look)),
        "Views" => {
            parts.push(note(&**look, "What each view starts with when it opens."));
            parts.extend(starts::view(s, look));
        }
        _ => parts.extend(about::view(s, look)),
    }
    let tab = col().w_full().gap(px(&**look, "--iro-space-4")).children(parts);
    let tab = motion::page(look, format!("settings-{}", s.preferences.tab), tab);
    scrolling(s, look, View::Settings, COLUMN, vec![tabs, tab])
}

/// Settings on one of its tabs, for scenes and tests.
#[cfg(any(test, debug_assertions))]
pub fn pretend(s: &mut App, tab: &str) {
    s.view = View::Settings;
    s.preferences.tab = TABS.iter().find(|(name, _)| *name == tab).expect("a tab").0;
    s.preferences.browser = browser::State::pretend();
    let all = s.settings.preferences.clone();
    typed::follow(s, downloads::PROXY, &all.proxy);
    typed::follow(s, downloads::NAME, &all.media.name_template);
    typed::follow(s, downloads::LANGUAGES, &all.media.subtitle_languages);
}

/// The dialog that moves the library, `at` how far of the way.
#[cfg(any(test, debug_assertions))]
pub fn pretend_move(s: &mut App, moving: bool) {
    pretend(s, "Library");
    library::pretend(s, moving);
}

#[cfg(test)]
mod tests;

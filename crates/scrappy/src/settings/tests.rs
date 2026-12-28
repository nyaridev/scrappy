//! Settings and the first-run screens, run without a window.

use iro_ui::rune::{Env, Key, KeyEvent, Mods, Runtime};
use scrappy_core::library::{FolderCheck, LibraryStatus};
use scrappy_core::settings::Theme;

use super::*;
use crate::parts::folder;
use crate::{fake, shell};

fn window(change: impl FnOnce(&mut App)) -> Runtime<App> {
    let mut s = fake::app();
    change(&mut s);
    let mut rt = Runtime::new(s, shell::view, (1200.0, 1400.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt
}

fn found(empty: bool) -> FolderCheck {
    FolderCheck { path: "C:/path/to/media".into(), exists: true, writable: true, empty, library: false }
}

#[test]
fn a_switch_changes_the_setting() {
    let mut rt = window(|s| pretend(s, "App"));
    let before = rt.state.settings.preferences.close_to_tray;
    rt.click("close-to-tray");
    assert_eq!(rt.state.settings.preferences.close_to_tray, !before);
    rt.click_by_role("radio", "Dark");
    assert_eq!(rt.state.settings.look.theme, Theme::Dark);
}

#[test]
fn a_typed_setting_waits_for_enter() {
    let mut rt = window(|s| pretend(s, "Downloads"));
    rt.focus_by_role("textbox", "Proxy");
    rt.frame(0.1);
    for letter in "x".chars() {
        rt.key(KeyEvent { key: Key::Text(letter.into()), mods: Mods::default() });
        rt.frame(0.2);
    }
    assert_eq!(typed::text(&rt.state, downloads::PROXY), Some("x"));
    assert_eq!(rt.state.settings.preferences.proxy, "", "nothing is saved while typing");
}

#[test]
fn a_move_needs_an_empty_folder_and_a_switch_does_not() {
    let full = folder::State::pretend("C:/path/to/media", Ok(found(false)));
    assert!(full.usable(false) && !full.usable(true));
    assert_eq!(full.action(), "Use this folder");
    let empty = folder::State::pretend("C:/path/to/media", Ok(found(true)));
    assert!(empty.usable(true));
    assert_eq!(empty.action(), "Create library");
    assert!(!folder::State::pretend("media", Err("Type a full path.".into())).usable(false));
}

#[test]
fn the_first_run_screen_shows_until_there_is_a_library() {
    let mut rt = window(|s| s.library = Some(LibraryStatus::NotSet));
    assert!(rt.find("create-library").is_some());
    rt.update(|s, _| s.library = Some(LibraryStatus::Ready { root: "C:/path/to/media".into() }));
    rt.frame(0.5);
    assert!(rt.find("create-library").is_none());
}

#[test]
fn browse_fills_in_the_picked_folder() {
    let mut rt = window(|s| {
        pretend(s, "Library");
        pretend_move(s, false);
    });
    for (picked, typed) in [(None, ""), (Some("C:/path/to/media"), "C:/path/to/media")] {
        rt.click("browse");
        rt.frame(0.1);
        rt.resolve_file_dialog(picked.map(Into::into)).expect("the picker is open");
        rt.frame(0.2);
        assert_eq!(rt.state.folder.typed(), typed);
    }
}

#[test]
fn a_typed_setting_keeps_the_focus_once_saved() {
    let mut rt = window(|s| pretend(s, "Downloads"));
    rt.focus_by_role("textbox", "Proxy");
    rt.frame(0.1);
    let proxy = fake::focused(&mut rt);
    assert!(proxy.is_some());
    rt.update(|s, _| typed::follow(s, downloads::PROXY, "http://127.0.0.1:8080"));
    rt.frame(0.2);
    rt.frame(0.3);
    assert_eq!(typed::text(&rt.state, downloads::PROXY), Some("http://127.0.0.1:8080"));
    assert_eq!(fake::focused(&mut rt), proxy);
}

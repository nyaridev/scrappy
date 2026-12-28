//! The Download page, run without a window.

use iro_ui::rune::{Env, Key, KeyEvent, Mods, Runtime};

use super::*;
use crate::app::View;
use crate::{fake, shell};

fn page(probe: Probe) -> Runtime<App> {
    let mut s = App { view: View::Download, ..fake::app() };
    pretend(&mut s, probe, false);
    let mut rt = Runtime::new(s, shell::view, (1200.0, 780.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt
}

#[test]
fn a_list_counts_what_is_picked() {
    let mut rt = page(fake::channel());
    assert_eq!(rt.state.download.count(), Some((384, false)));
    rt.click_by_role("switch", "Download Shorts");
    assert_eq!(rt.state.download.count(), Some((320, false)));
    rt.frame(0.1);
    rt.click_by_role("button", "Choose from Videos");
    rt.frame(0.2);
    rt.click_by_role("button", "Select none");
    assert_eq!(rt.state.download.count(), Some((0, false)));
    rt.frame(0.3);
    rt.click_by_role("button", "Night train through the mountains, part 3");
    assert_eq!(rt.state.download.count(), Some((1, false)));
    rt.frame(0.4);
    rt.click_by_role("button", "Done");
    assert!(rt.state.download.picker.is_none());
}

#[test]
fn quality_starts_on_what_settings_say() {
    let mut s = fake::app();
    pretend(&mut s, fake::video(), false);
    assert_eq!((quality(&s).as_str(), max_height(&s)), (BEST, None));
    s.settings.preferences.media.max_height = Some(1200);
    assert_eq!(max_height(&s), Some(1080));
    s.download.quality = Some("480".into());
    assert_eq!(max_height(&s), Some(480));
    let sound = s.download.presets.iter().find(|preset| preset.audio).expect("one for sound").id.clone();
    s.download.preset = Some(sound);
    assert_eq!(max_height(&s), None, "sound has no height");
}

#[test]
fn enter_checks_a_changed_link_and_downloads_a_checked_one() {
    let mut rt = page(fake::video());
    rt.focus_by_role("textbox", "Link");
    rt.frame(0.1);
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
    // A key arrives with the next frame.
    rt.frame(0.15);
    assert!(rt.state.download.starting, "the link is still the checked one");
    rt.state.download.starting = false;
    rt.state.download.link = TextEdit::new("https://example.com/other");
    rt.frame(0.2);
    rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() });
    rt.frame(0.25);
    assert!(rt.state.download.running && !rt.state.download.starting);
    assert_eq!(rt.state.download.checked, "https://example.com/other");
}

#[test]
fn the_link_keeps_the_focus_once_its_download_started() {
    let mut rt = page(fake::video());
    rt.focus_by_role("textbox", "Link");
    rt.frame(0.1);
    let link = fake::focused(&mut rt);
    let round = rt.state.download.round;
    rt.update(move |s, _| begun(s, round));
    rt.frame(0.2);
    rt.frame(0.3);
    assert_eq!(rt.state.download.typed(), "");
    assert_eq!(fake::focused(&mut rt), link, "the next link can be typed at once");
}

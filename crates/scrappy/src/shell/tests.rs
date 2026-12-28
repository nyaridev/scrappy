//! The window's own behavior, run without a window.

use iro_ui::rune::{Env, Key, KeyEvent, Runtime, TitlebarAction};

use super::*;
use crate::app::{Frame, View};
use crate::fake;

fn window(state: App) -> Runtime<App> {
    let mut rt = Runtime::new(state, view, (1200.0, 780.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt
}

#[test]
fn settings_opens_and_a_second_click_goes_home() {
    let mut rt = window(fake::app());
    rt.click_by_role("button", "Settings");
    assert_eq!(rt.state.view, View::Settings);
    rt.frame(0.1);
    rt.click_by_role("button", "Settings");
    assert_eq!(rt.state.view, View::Home);
    rt.frame(0.2);
    rt.click_by_role("button", "Downloads");
    rt.frame(0.3);
    rt.click_by_role("button", "Scrappy");
    assert_eq!(rt.state.view, View::Home, "the name opens Home, as a site's logo does");
}

#[test]
fn the_empty_header_moves_the_window_unless_the_system_has_its_own_title_bar() {
    for (frame, drags) in [(Frame::Custom, true), (Frame::Overlay, true), (Frame::Native, false)] {
        let mut rt = window(App { frame, ..fake::app() });
        rt.pointer_move(900.0, 24.0);
        rt.pointer_down(900.0, 24.0);
        // Some systems wait for the pointer to move first.
        rt.pointer_move(920.0, 24.0);
        assert_eq!(matches!(rt.take_titlebar_action(), Some(TitlebarAction::Drag)), drags, "{frame:?}");
    }
}

#[test]
fn a_right_click_on_the_header_opens_the_apps_own_menu() {
    let mut rt = window(fake::app());
    let open = |rt: &mut Runtime<App>| {
        rt.secondary_down(900.0, 24.0);
        rt.secondary_up(900.0, 24.0);
        rt.frame(0.1);
    };
    open(&mut rt);
    assert_eq!(rt.state.window_menu, Some((900.0, 24.0)));
    assert_eq!(rt.take_window_menu(), None, "the system's menu stays away");
    rt.click_by_role("menuitem", "Gallery");
    rt.frame(0.1);
    assert_eq!((rt.state.view, rt.state.window_menu), (View::Gallery, None));
    open(&mut rt);
    rt.click_by_role("menuitem", "Minimize");
    assert!(rt.state.window_act.is_some());
}

/// The left and right ends of the element with this key.
fn ends(rt: &Runtime<App>, key: &str) -> [f32; 2] {
    let found = rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key));
    let [x, _, w, _] = found.unwrap_or_else(|| panic!("no {key}")).rect;
    [x, x + w]
}

#[test]
fn the_pages_stand_in_the_windows_middle_and_touch_nothing() {
    for frame in [Frame::Custom, Frame::Overlay, Frame::Native] {
        for width in [820.0, 999.0, 1000.0, 1200.0, 1920.0] {
            let mut rt = Runtime::new(App { frame, ..fake::app() }, view, (width, 780.0), Env::new(false, 1.0));
            (0..3).for_each(|_| _ = rt.frame(0.5));
            let [left, right] = [ends(&rt, "pages-Home")[0], ends(&rt, "pages-Gallery")[1]];
            assert!(((left + right) / 2.0 - width / 2.0).abs() < 1.0, "{frame:?} {width}: {left} to {right}");
            assert!(
                ends(&rt, "home")[1] + 8.0 < left && right + 8.0 < ends(&rt, "open-Downloads")[0],
                "{frame:?} {width}"
            );
            // All of it fits, so a drag on it moves nothing.
            rt.pointer_move(left + 10.0, 24.0);
            rt.pointer_down(left + 10.0, 24.0);
            (1..10).for_each(|i| rt.pointer_move(left + 10.0 - 10.0 * i as f32, 24.0));
            rt.frame(0.1);
            assert_eq!(ends(&rt, "pages-Home")[0], left, "{frame:?} {width}");
        }
    }
}

#[test]
fn pages_with_too_little_room_scroll_instead_of_covering_the_sides() {
    let mut rt = Runtime::new(fake::app(), view, (560.0, 780.0), Env::new(false, 1.0));
    (0..3).for_each(|_| _ = rt.frame(0.5));
    let [left, right] = ends(&rt, "pages-scroller");
    assert!(ends(&rt, "home")[1] < left && right < ends(&rt, "open-Downloads")[0]);
    assert!(ends(&rt, "window-close")[1] <= 560.0);
}

#[test]
fn a_page_opens_by_a_click_and_by_the_arrow_keys() {
    let mut rt = window(fake::app());
    rt.click_by_role("tab", "Grab");
    rt.frame(0.1);
    assert_eq!(rt.state.view, View::Grab);
    rt.focus_by_role("tab", "Grab");
    rt.key(KeyEvent::from(Key::Right));
    rt.frame(0.2);
    assert_eq!(rt.state.view, View::Scrape);
    assert_eq!(fake::focused(&mut rt).as_deref(), Some("pages-Scrape"));
}

#[test]
fn the_mark_glides_to_a_page_however_its_picked() {
    // As a hand does it: moved there, seen, then pressed. All within one frame Rune skips the glide.
    fn press(rt: &mut Runtime<App>, role: &str) {
        let found = rt.elements().into_iter().find(|e| e.role == role && e.label.as_deref() == Some("Download"));
        let [x, y, w, h] = found.expect("Download").rect;
        rt.pointer_move(x + w / 2.0, y + h / 2.0);
        rt.frame(0.016);
        rt.pointer_down(x + w / 2.0, y + h / 2.0);
        rt.pointer_up(x + w / 2.0, y + h / 2.0);
    }
    fn open_menu(rt: &mut Runtime<App>) {
        rt.secondary_down(900.0, 24.0);
        rt.secondary_up(900.0, 24.0);
        rt.frame(0.5);
    }
    let picks: [fn(&mut Runtime<App>); 4] = [
        |rt| press(rt, "tab"),
        |rt| {
            rt.focus_by_role("tab", "Home");
            rt.key(KeyEvent::from(Key::Right));
        },
        |rt| {
            open_menu(rt);
            press(rt, "menuitem");
        },
        |rt| {
            open_menu(rt);
            // Past Maximize and Minimize.
            for key in [Key::Down, Key::Down, Key::Down, Key::Enter] {
                rt.key(KeyEvent::from(key));
            }
        },
    ];
    for (i, pick) in picks.into_iter().enumerate() {
        let mut rt = window(fake::app());
        rt.frame(0.5);
        pick(&mut rt);
        (0..4).for_each(|_| _ = rt.frame(0.016));
        assert_eq!(rt.state.view, View::Download);
        let [home, download] = [ends(&rt, "pages-Home")[0], ends(&rt, "pages-Download")[0]];
        let elements = rt.elements();
        let gliding = elements.iter().any(|e| e.flying && e.rect[0] > home && e.rect[0] < download);
        assert!(gliding, "pick {i}");
    }
}

#[test]
fn a_resize_draws_the_view_again_only_as_its_parts_change_places() {
    let mut rt = window(App { view: View::Downloads, ..fake::app() });
    let resize = |rt: &mut Runtime<App>, width: f32| {
        let before = rt.stats.rebuilds;
        rt.set_viewport((width, 700.0), 1.0);
        rt.frame(0.01);
        let after = rt.stats.rebuilds;
        // While something fades out Rune draws the view at every step.
        (0..40).for_each(|i| _ = rt.frame(f64::from(i) / 40.0));
        after - before
    };
    // The first one after the window opened draws it once more.
    resize(&mut rt, 1150.0);
    assert_eq!(resize(&mut rt, 1100.0), 0);
    assert_eq!(resize(&mut rt, 1010.0), 0);
    resize(&mut rt, 980.0);
    assert_eq!(resize(&mut rt, 900.0), 0);
}

/// Where the parts for which `is` says so are, from left and top.
fn places(rt: &Runtime<App>, is: impl Fn(&str, &str) -> bool) -> Vec<[f32; 4]> {
    let all = rt.elements().into_iter();
    all.filter(|e| is(e.role, e.key.as_deref().unwrap_or_default())).map(|e| e.rect).collect()
}

#[test]
fn a_charts_readout_comes_and_goes_beside_its_bar() {
    let mut rt = Runtime::new(fake::app(), view, (1200.0, 1800.0), Env::new(false, 1.0));
    (0..3).for_each(|_| _ = rt.frame(0.5));
    let readout = |rt: &Runtime<App>| places(rt, |_, key| key == "readout");
    for chart in ["Downloads per day", "Downloads per site"] {
        let found =
            rt.elements().into_iter().find(|e| e.label.as_deref().is_some_and(|label| label.starts_with(chart)));
        let [x, y, w, h] = found.expect(chart).rect;
        rt.pointer_move(x + w * 0.4, y + h * 0.4);
        rt.frame(0.016);
        let first = readout(&rt);
        rt.frame(1.0);
        assert_eq!((first.len(), &first), (1, &readout(&rt)), "{chart} opens in its place");
        rt.pointer_move(600.0, 5.0);
        rt.frame(0.016);
        assert!(readout(&rt).iter().all(|place| *place == first[0]), "{chart} closes in its place");
        rt.frame(1.0);
        assert!(readout(&rt).is_empty(), "{chart} is gone");
    }
}

#[test]
fn a_settings_tab_brings_its_own_parts() {
    let mut rt = window(fake::app());
    rt.click_by_role("button", "Settings");
    rt.frame(1.0);
    for tab in ["Downloads", "App", "Views", "Library"] {
        rt.click_by_role("tab", tab);
        rt.frame(0.016);
        let parts = |rt: &Runtime<App>| places(rt, |role, _| ["switch", "textbox", "spinbutton"].contains(&role));
        let first = parts(&rt);
        rt.frame(1.0);
        let last = parts(&rt);
        assert_eq!(first.len(), last.len(), "{tab}");
        // They only rise a little.
        let near = |(a, b): (&[f32; 4], &[f32; 4])| a[0] == b[0] && a[2] == b[2] && (a[1] - b[1]).abs() <= 8.0;
        assert!(first.iter().zip(&last).all(near), "{tab}: {first:?} {last:?}");
    }
}

//! The window's own behavior, run without a window.

use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

use iro_ui::rune::{Env, Runtime, TitlebarAction};

use super::*;
use crate::app::{self, Frame, View};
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

/// Rune takes a handler for any state and only notices one for the wrong state when it's pressed: it ends the app.
#[test]
fn every_control_takes_a_press() {
    let (scenes, pressed, broken) =
        (Mutex::new(fake::SCENES.iter()), Mutex::new(HashSet::new()), Mutex::new(Vec::new()));
    let work = || {
        loop {
            let Some((name, scene)) = scenes.lock().unwrap().next() else { return };
            let made = || {
                let mut s = fake::app();
                scene(&mut s);
                window(s)
            };
            let controls = made().elements().into_iter().filter(|e| e.focusable && !e.disabled && !e.exiting);
            for path in controls.map(|control| control.path) {
                // A control many scenes have is pressed in one.
                if !pressed.lock().unwrap().insert(path.clone()) {
                    continue;
                }
                let press = || {
                    let mut rt = made();
                    _ = rt.try_click(&path);
                    rt.update(|s, tx| _ = app::poll(s, 1.0, tx));
                    rt.frame(0.1);
                };
                if catch_unwind(AssertUnwindSafe(press)).is_err() {
                    broken.lock().unwrap().push(format!("{name}: {path}"));
                }
            }
        }
    };
    std::thread::scope(|threads| (0..8).for_each(|_| _ = threads.spawn(work)));
    let (pressed, broken) = (pressed.into_inner().unwrap(), broken.into_inner().unwrap());
    assert!(pressed.len() > 400, "only {} controls were found", pressed.len());
    assert!(broken.is_empty(), "{broken:#?}");
}

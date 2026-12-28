//! The viewer, run without a window.

use iro_ui::rune::{Env, Mods, Runtime};

use super::*;
use crate::{fake, gallery, shell};

fn page(view: MediaView) -> Runtime<App> {
    let mut s = App { view: View::Gallery, ..fake::app() };
    let (items, folders) = fake::gallery(20);
    gallery::pretend(&mut s, items, folders);
    pretend(&mut s, view);
    let mut rt = Runtime::new(s, shell::view, (1200.0, 780.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt
}

fn press(rt: &mut Runtime<App>, code: Key) {
    rt.update(move |s, tx| {
        assert!(key(s, &KeyEvent { key: code, mods: Mods::default() }, tx));
    });
    rt.frame(0.1);
}

/// As in the window: after every event the app is polled, then drawn.
fn turn(rt: &mut Runtime<App>) {
    for _ in 0..4 {
        rt.update(|s, tx| _ = crate::app::poll(s, tx.clock(), tx));
        rt.frame(0.3);
    }
}

fn click(rt: &mut Runtime<App>, x: f32, y: f32) {
    rt.pointer_move(x, y);
    rt.frame(0.016);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    turn(rt);
}

/// A click on the control with this name.
fn click_on(rt: &mut Runtime<App>, role: &str, label: &str) {
    let found = rt.elements().into_iter().find(|e| e.role == role && e.label.as_deref() == Some(label));
    let [x, y, w, h] = found.expect(label).rect;
    click(rt, x + w / 2.0, y + h / 2.0);
}

/// A key as the window gets it: what nothing has the keyboard for goes to the viewer.
fn type_key(rt: &mut Runtime<App>, code: Key) {
    match fake::focused(rt) {
        Some(_) => rt.key(KeyEvent::from(code)),
        None => rt.update(move |s, tx| _ = key(s, &KeyEvent::from(code), tx)),
    }
    turn(rt);
}

/// → goes to the next file, Space pauses, and Escape closes it.
fn takes_the_keys(rt: &mut Runtime<App>, after: &str) {
    let plays = |rt: &Runtime<App>| match rt.state.viewer.as_ref().map(|viewer| &viewer.shows) {
        Some(Shows::Playing(own)) => Some(own.on),
        _ => None,
    };
    let (start, before) = (at(rt).unwrap(), plays(rt));
    type_key(rt, Key::Text(" ".into()));
    // The next file isn't there yet: nothing reads it here.
    assert_eq!(plays(rt), before.map(|on| !on), "Space {after}");
    type_key(rt, Key::Right);
    assert_eq!((rt.state.view, at(rt)), (View::Gallery, Some(start + 1)), "→ {after}");
    type_key(rt, Key::Left);
    assert_eq!((rt.state.view, at(rt)), (View::Gallery, Some(start)), "← {after}");
    type_key(rt, Key::Escape);
    assert!(rt.state.viewer.is_none() && rt.state.view == View::Gallery, "Escape {after}");
}

fn at(rt: &Runtime<App>) -> Option<usize> {
    let viewer = rt.state.viewer.as_ref()?;
    place(&rt.state, &viewer.path).map(|(at, _)| at)
}

#[test]
fn the_arrows_go_through_the_files_and_stop_at_the_ends() {
    let mut rt = page(MediaView::Picture);
    let start = at(&rt).unwrap();
    press(&mut rt, Key::Right);
    assert_eq!(at(&rt), Some(start + 1));
    for _ in 0..30 {
        press(&mut rt, Key::Left);
    }
    assert_eq!(at(&rt), Some(0));
}

#[test]
fn escape_closes_it_and_brings_the_gallery_back() {
    let mut rt = page(MediaView::Video);
    assert!(rt.find("viewer-Close").is_some() && rt.find("gallery-tiles").is_none());
    press(&mut rt, Key::Escape);
    assert!(rt.state.viewer.is_none());
    assert!(rt.find("gallery-tiles").is_some());
}

#[test]
fn the_volume_keys_change_the_kept_sound() {
    let mut rt = page(MediaView::Video);
    press(&mut rt, Key::Down);
    assert!((rt.state.settings.player.volume - 0.95).abs() < 1e-9);
    press(&mut rt, Key::Text("m".into()));
    assert!(rt.state.settings.player.muted);
    press(&mut rt, Key::Up);
    assert!(!rt.state.settings.player.muted, "turning it up is heard");
}

#[test]
fn each_way_to_show_a_file_is_tried_once() {
    let ways = |view| std::iter::successors(next(None, view), |how| next(Some(*how), view)).collect::<Vec<_>>();
    assert_eq!(ways(MediaView::Video), [Remake::Repack, Remake::Encode]);
    assert_eq!(ways(MediaView::Picture), [Remake::Repack]);
}

#[test]
fn the_arrows_pass_over_blurred_files_unless_one_was_opened() {
    let mut rt = page(MediaView::Picture);
    let count = |rt: &Runtime<App>| shown(&rt.state).count();
    let blurred = rt.state.gallery.items.iter().filter(|item| item.nsfw && item.view.is_some()).count();
    assert!(blurred > 1);
    let clear = count(&rt);
    assert_eq!(clear + blurred, rt.state.gallery.items.iter().filter(|item| item.view.is_some()).count());

    // The check finds the one that shows: it stays, with its place.
    let path = rt.state.viewer.as_ref().unwrap().path.clone();
    let mut items = rt.state.gallery.items.to_vec();
    items.iter_mut().find(|item| item.path == path).unwrap().nsfw = true;
    rt.state.gallery.items = items.into();
    assert!(at(&rt).is_some());

    let first = rt.state.gallery.items.iter().find(|item| item.nsfw && item.view.is_some()).unwrap().path.clone();
    rt.update(move |s, _| open(s, &first));
    assert_eq!(count(&rt), clear + blurred, "opened on one, it goes through them all");
    rt.state.settings.preferences.nsfw.show = scrappy_core::library::NsfwShow::Show;
    rt.update(|s, _| s.viewer = None);
    assert_eq!(count(&rt), clear + blurred);
}

#[test]
fn it_has_the_keyboard_once_nothing_is_in_front_of_it() {
    let menu = |rt: &mut Runtime<App>| {
        rt.pointer_move(900.0, 24.0);
        rt.frame(0.016);
        rt.secondary_down(900.0, 24.0);
        rt.secondary_up(900.0, 24.0);
        turn(rt);
        assert!(rt.state.window_menu.is_some());
    };
    type Way<'a> = (&'a str, &'a dyn Fn(&mut Runtime<App>));
    let ways: [Way; 8] = [
        ("after opening", &|_| {}),
        ("after another page", &|rt| {
            click_on(rt, "tab", "Home");
            assert_eq!(rt.state.view, View::Home);
            click_on(rt, "tab", "Gallery");
        }),
        ("after Settings", &|rt| {
            rt.click("open-Settings");
            turn(rt);
            click_on(rt, "tab", "Gallery");
        }),
        ("after full screen", &|rt| {
            type_key(rt, Key::Text("f".into()));
            assert!(rt.state.viewer.as_ref().unwrap().full);
            type_key(rt, Key::Escape);
            assert!(!rt.state.viewer.as_ref().unwrap().full);
        }),
        ("after the header's menu", &|rt| {
            menu(rt);
            rt.key(KeyEvent::from(Key::Escape));
            turn(rt);
            menu(rt);
            click(rt, 600.0, 600.0);
            assert!(rt.state.window_menu.is_none());
        }),
        ("after the speeds", &|rt| {
            rt.click("viewer-speed");
            turn(rt);
            assert!(rt.state.viewer.as_ref().unwrap().speeds_open);
            type_key(rt, Key::Escape);
        }),
        ("after the question before quitting", &|rt| {
            rt.update(shell::curtain::quit);
            turn(rt);
            assert!(rt.state.leaving);
            // The question's button passes these on.
            for code in [Key::Right, Key::Escape] {
                rt.update(move |s, tx| assert!(!key(s, &KeyEvent::from(code), tx)));
            }
            rt.click_by_role("button", "Cancel");
            turn(rt);
        }),
        ("after Next", &|rt| {
            rt.click("viewer-Next");
            turn(rt);
        }),
    ];
    for (after, way) in ways {
        let mut rt = page(MediaView::Video);
        turn(&mut rt);
        way(&mut rt);
        takes_the_keys(&mut rt, after);
    }
}

#[test]
fn a_control_of_the_file_before_leaves_the_keyboard_to_the_viewer() {
    for on in ["viewer-Pause", "viewer-speed", "viewer-loop"] {
        let mut rt = page(MediaView::Video);
        turn(&mut rt);
        rt.update(move |_, tx| tx.focus(on, true));
        turn(&mut rt);
        rt.update(|s, tx| _ = key(s, &KeyEvent::from(Key::Right), tx));
        turn(&mut rt);
        assert_eq!(fake::focused(&mut rt).as_deref(), Some(view::PAGE), "{on}");
    }
}

#[test]
fn the_keyboard_stays_with_whoever_uses_it() {
    // Along the tabs with the arrows, through the Gallery with its open file.
    let mut rt = page(MediaView::Video);
    turn(&mut rt);
    rt.focus_by_role("tab", "Gallery");
    for (code, view) in [(Key::Left, View::Hunt), (Key::Right, View::Gallery), (Key::Left, View::Hunt)] {
        rt.key(KeyEvent::from(code));
        turn(&mut rt);
        assert_eq!(rt.state.view, view);
        assert_eq!(fake::focused(&mut rt), Some(format!("pages-{view:?}")));
    }

    // In the search field, with no file open.
    let mut rt = page(MediaView::Video);
    turn(&mut rt);
    type_key(&mut rt, Key::Escape);
    rt.click("gallery-search");
    turn(&mut rt);
    let field = fake::focused(&mut rt);
    for letter in ["k", " ", "f"] {
        rt.key(KeyEvent::from(Key::Text(letter.into())));
        turn(&mut rt);
        assert_eq!(fake::focused(&mut rt), field);
    }
    assert_eq!(rt.state.gallery.search.text, "k f");
}

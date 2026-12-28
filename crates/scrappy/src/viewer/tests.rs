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

//! Marking files on the pages, run without a window.

use iro_ui::rune::{Env, Runtime};
use scrappy_core::library::Gallery;

use super::*;
use crate::app::View;
use crate::parts::leaving::{self, Leaving};
use crate::{fake, shell};

fn page(view: View) -> Runtime<App> {
    let mut s = App { view, ..fake::app() };
    let (items, folders) = fake::gallery(400);
    gallery::pretend(&mut s, items, folders);
    let mut rt = Runtime::new(s, shell::view, (1200.0, 780.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt
}

fn say(rt: &mut Runtime<App>, path: &str, nsfw: bool) {
    let path = path.to_string();
    rt.update(move |s, tx| mark(s, &path, nsfw, tx));
    rt.frame(0.0);
}

#[test]
fn a_marked_file_changes_where_it_is_and_the_library_isnt_read_again() {
    let mut rt = page(View::Gallery);
    let item = rt.state.gallery.items.iter().find(|item| !item.nsfw).unwrap().clone();
    let other = rt.state.gallery.items.iter().filter(|one| one.path != item.path).cloned().collect::<Vec<_>>();
    let open = format!("open-{}", item.path);
    let place = |rt: &Runtime<App>| rt.find(&open).expect("its tile");
    let key = open.clone();
    rt.update(move |_, tx| tx.focus(&*key, false));
    rt.frame(0.1);
    let before = place(&rt);
    for nsfw in [true, false] {
        say(&mut rt, &item.path, nsfw);
        assert_eq!(shown(&rt.state, &item.path, nsfw), picture(&rt.state, &item.path, nsfw));
        let key = open.clone();
        rt.update(move |_, tx| assert_eq!(tx.focused(), Some(&*key), "the keyboard stays on it"));
        rt.update(|s, tx| assert!(!gallery::poll(s, 100.0, tx) && !s.gallery.reads()));
        for _ in 1..30 {
            rt.frame(1.0 / 60.0);
            assert_eq!(place(&rt), before, "its tile stands still");
        }
    }
    assert!(other.iter().all(|one| rt.state.gallery.items.contains(one)), "no other changed");
}

/// How much of a part of a file's tile shows now, from 0 to 1: as much as the faintest thing in it.
fn alpha(rt: &Runtime<App>, open: &str, part: &str) -> f32 {
    let mut all = Vec::new();
    rt.motion_elements(&mut all);
    // Rune writes a key with slashes this way in a path.
    let open = open.replace('/', "%2F");
    let own = |path: &str| path.split_once(&open).is_some_and(|(_, inside)| inside.split('/').any(|key| key == part));
    let parts = all.iter().filter(|one| rt.element_path(one.id).is_some_and(|(path, _)| own(path)));
    parts.map(|one| one.opacity).reduce(f32::min).unwrap_or(0.0)
}

#[test]
fn the_picture_a_file_had_fades_off_the_one_it_gets() {
    let gallery = page(View::Gallery);
    let items = gallery.state.gallery.items.iter().map(|item| (item.path.clone(), item.nsfw)).collect();
    fades(gallery, items);
    let home = page(View::Home);
    let recent = home.state.home.recent.iter().map(|file| (file.path.clone(), file.nsfw)).collect();
    fades(home, recent);
}

/// Marks the first of `files` that has a clear picture, and takes it back.
fn fades(mut rt: Runtime<App>, files: Vec<(String, bool)>) {
    let there = |path: &String| rt.state.pictures.there(&Source::File(path.clone())).is_some();
    let (path, _) = files.into_iter().find(|(path, nsfw)| !nsfw && there(path)).unwrap();
    let open = format!("open-{path}");
    assert_eq!([alpha(&rt, &open, "clear"), alpha(&rt, &open, "blurred")], [1.0, 0.0]);
    for (nsfw, old, new) in [(true, "clear", "blurred"), (false, "blurred", "clear")] {
        say(&mut rt, &path, nsfw);
        let mut seen = Vec::new();
        for _ in 0..30 {
            seen.push([old, new, "nsfw"].map(|part| alpha(&rt, &open, part)));
            rt.frame(1.0 / 60.0);
        }
        let between = seen.iter().filter(|[old, ..]| (0.05..0.95).contains(old)).count();
        assert!(between >= 4, "{nsfw}: it fades: {seen:?}");
        for [old, new, badge] in &seen {
            assert_eq!(*new, 1.0, "{nsfw}: there's always a picture under it: {seen:?}");
            let badge = if nsfw { 1.0 - badge } else { *badge };
            assert!((old - badge).abs() < 0.01, "{nsfw}: the badge goes with it: {seen:?}");
        }
        assert!(seen.windows(2).all(|two| two[1][0] <= two[0][0]), "{nsfw}: one way only: {seen:?}");
        assert_eq!(seen.last().unwrap()[0], 0.0);
    }
}

#[test]
fn with_motion_reduced_its_a_short_fade_and_nothing_moves() {
    let mut rt = page(View::Gallery);
    rt.set_system_reduced_motion(true);
    rt.frame(0.0);
    let there = |path: &String| rt.state.pictures.there(&Source::File(path.clone())).is_some();
    let path = rt.state.gallery.items.iter().find(|item| !item.nsfw && there(&item.path)).unwrap().path.clone();
    let open = format!("open-{path}");
    assert!(rt.reduced_motion());
    let before = rt.find(&open);
    say(&mut rt, &path, true);
    for _ in 0..15 {
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.find(&open), before);
    }
    assert_eq!(["clear", "blurred", "nsfw"].map(|part| alpha(&rt, &open, part)), [0.0, 1.0, 1.0]);
}

#[test]
fn home_says_the_same_as_the_gallery() {
    let mut rt = page(View::Home);
    let path = rt.state.home.recent[0].path.clone();
    say(&mut rt, &path, true);
    assert!(rt.state.home.recent[0].nsfw);
    say(&mut rt, &path, false);
    assert!(!rt.state.home.recent[0].nsfw);
}

#[test]
fn hidden_files_fade_before_the_rest_close_up() {
    let mut rt = page(View::Gallery);
    let items = rt.state.gallery.items.to_vec();
    let next: Vec<_> = items.iter().skip(1).cloned().collect();
    let gone = leaving::gone(items.iter().map(|item| &*item.path), next.iter().map(|item| &*item.path));
    assert_eq!(gone.len(), 1);
    let read = Gallery { items: next, kinds: Vec::new(), tags: Vec::new(), folders: Vec::new() };
    rt.update(|s, tx| s.gallery.leaving = Some(Leaving::new(gone, read, tx)));
    rt.frame(0.0);
    assert_eq!(rt.state.gallery.items.len(), items.len(), "it's still in its place");
    let tile = format!("tile-{}", items[0].path).replace('/', "%2F");
    let shows = |rt: &Runtime<App>| {
        let mut all = Vec::new();
        rt.motion_elements(&mut all);
        let own = |path: &str| path.ends_with(&tile);
        all.iter().find(|one| rt.element_path(one.id).is_some_and(|(path, _)| own(path))).map(|one| one.opacity)
    };
    let mut seen = vec![shows(&rt).unwrap()];
    let mut turns = 0;
    while rt.state.gallery.items.len() == items.len() {
        turns += 1;
        assert!(turns < 60, "it never left");
        rt.frame(1.0 / 60.0);
        seen.extend(shows(&rt));
        rt.update(|s, tx| _ = gallery::poll(s, tx.clock(), tx));
    }
    assert!(seen.iter().filter(|alpha| (0.05..0.95).contains(*alpha)).count() >= 4, "{seen:?}");
    assert_eq!(seen.last(), Some(&0.0), "it's gone before the others move");
    assert!(turns > 6, "it had time to fade");
}

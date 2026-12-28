//! The Hunt page, run without a window.

use iro_ui::rune::{Env, Key, KeyEvent, Mods, Runtime};

use super::*;
use crate::app::View;
use crate::{fake, shell};

fn page() -> Runtime<App> {
    let mut s = App { view: View::Hunt, ..fake::app() };
    pretend(&mut s, fake::packs(), None, false);
    pretend_open(&mut s);
    let mut rt = Runtime::new(s, shell::view, (1200.0, 1400.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt
}

#[test]
fn starts_on_the_packs_own_sites_and_settings() {
    let mut rt = page();
    let now = setup(&rt.state).unwrap();
    assert_eq!((now.pack.id.as_str(), now.sites.len(), now.web), (GENERAL, 3, true), "one of four is switched off");
    assert_eq!(now.most(), (3 + 3 + 1) * 50);
    rt.click("site-commons.wikimedia.org");
    assert_eq!(setup(&rt.state).unwrap().sites.len(), 2);
    rt.frame(0.1);
    rt.click("engine-Bing Images");
    assert_eq!(setup(&rt.state).unwrap().engines.len(), 2);
    rt.update(|s, _| choose(s, "mine"));
    let now = setup(&rt.state).unwrap();
    assert_eq!((now.sites.len(), now.web), (1, false), "another pack has its own");
}

#[test]
fn needs_a_topic_a_source_and_a_kind_for_sites() {
    let mut rt = page();
    assert!(can_start(&rt.state));
    rt.state.hunt.kinds.clear();
    assert!(!can_start(&rt.state), "sites need a kind of image");
    (rt.state.hunt.sites, rt.state.hunt.web) = (Some(Vec::new()), false);
    assert!(can_start(&rt.state), "engines give whole images");
    rt.state.hunt.engines = Some(Vec::new());
    assert!(!can_start(&rt.state), "no source is left");
}

#[test]
fn a_hidden_pack_gives_way_to_the_first_that_shows() {
    let mut rt = page();
    rt.state.settings.hidden_packs = vec![GENERAL.into()];
    assert_eq!(setup(&rt.state).unwrap().pack.id, "photos");
}

#[test]
fn the_packs_dialog_edits_a_copy() {
    let mut rt = page();
    rt.click("edit-packs");
    rt.frame(0.1);
    rt.click("remove-unsplash.com");
    rt.frame(0.2);
    rt.click("cancel-pack");
    assert!(rt.state.hunt.editor.is_none());
    assert_eq!(setup(&rt.state).unwrap().pack.sites.len(), 4, "nothing was saved");
}

/// Types a site into the dialog and adds it with `add`, twice, then presses Enter once more.
fn add_two(add: impl Fn(&mut Runtime<App>)) {
    let mut rt = page();
    let press = |rt: &mut Runtime<App>, key| {
        rt.key(KeyEvent { key, mods: Mods::default() });
        rt.frame(0.1);
        rt.frame(0.2);
    };
    rt.click("edit-packs");
    rt.frame(0.1);
    rt.focus_by_role("textbox", "Add a site");
    rt.frame(0.1);
    for site in ["a.example", "b.example"] {
        site.chars().for_each(|letter| press(&mut rt, Key::Text(letter.to_string())));
        add(&mut rt);
        rt.frame(0.1);
        rt.frame(0.2);
    }
    press(&mut rt, Key::Enter);
    let shown = |site| rt.find(&format!("pack-{site}")).is_some();
    assert!(rt.state.hunt.editor.is_some(), "Enter closed the dialog with its changes");
    assert!(shown("a.example") && shown("b.example"), "both are added");
}

#[test]
fn sites_are_added_one_after_another_with_enter() {
    add_two(|rt| rt.key(KeyEvent { key: Key::Enter, mods: Mods::default() }));
}

#[test]
fn sites_are_added_one_after_another_with_the_button() {
    add_two(|rt| rt.click("add-site"));
}

//! The Grab page and its list of finds, run without a window.

use iro_ui::rune::{Env, Runtime};

use super::*;
use crate::app::View;
use crate::{fake, shell};

fn page() -> Runtime<App> {
    let mut s = App { view: View::Grab, ..fake::app() };
    pretend(&mut s, fake::page(40), false);
    let mut rt = Runtime::new(s, shell::view, (1200.0, 1400.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt
}

fn chosen(rt: &Runtime<App>) -> Vec<String> {
    rt.state.grab.list.chosen().map(|find| find.name.clone()).collect()
}

#[test]
fn select_all_keeps_to_the_filters() {
    let mut rt = page();
    let (found, small) = rt.state.grab.list.found();
    assert!(small > 0, "some are under the smallest size");
    rt.click("find-kinds-Audio");
    rt.frame(0.1);
    rt.click("find-all");
    let audio = chosen(&rt).len();
    assert!(audio > 0 && audio < found, "only what shows");
    rt.frame(0.2);
    rt.click("find-kinds-Audio");
    rt.frame(0.3);
    assert_eq!(chosen(&rt).len(), audio, "a filter doesn't change what's picked");
    rt.click("find-all");
    assert_eq!(chosen(&rt).len(), found);
}

#[test]
fn a_page_handed_over_takes_the_place_of_the_last() {
    let mut rt = page();
    rt.click("find-all");
    rt.update(|s, _| show(s, fake::page(3)));
    assert_eq!(chosen(&rt).len(), 0);
    assert_eq!(rt.state.grab.link.text, fake::page(3).url);
}

#[test]
fn takes_the_host_out_of_a_link() {
    assert_eq!(host("https://www.example.com/a?b"), "www.example.com");
    assert_eq!(host("https://example.com?b"), "example.com");
    assert_eq!(host("not a link"), "not a link");
}

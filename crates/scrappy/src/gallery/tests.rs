//! The Gallery page, run without a window.

use iro_ui::rune::{Env, Runtime};

use super::*;
use crate::{fake, shell};

fn page(count: u32) -> Runtime<App> {
    let mut s = App { view: View::Gallery, ..fake::app() };
    let (items, folders) = fake::gallery(count);
    pretend(&mut s, items, folders);
    let mut rt = Runtime::new(s, shell::view, (1200.0, 780.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt
}

#[test]
fn a_folder_opens_as_its_picked_and_only_its_arrow_closes_it() {
    let mut rt = page(40);
    assert!(rt.find("folder-Videos/example").is_none());
    rt.click("folder-Videos");
    rt.frame(0.1);
    assert_eq!(rt.state.gallery.folder.as_deref(), Some("Videos"));
    assert!(rt.find("folder-Videos/example").is_some());
    rt.click("folder-Videos");
    rt.frame(0.2);
    assert!(rt.find("folder-Videos/example").is_some(), "a second click leaves it open");
    rt.click("arrow-Videos");
    rt.frame(0.3);
    assert!(rt.find("folder-Videos/example").is_none());
    assert_eq!(rt.state.gallery.folder.as_deref(), Some("Videos"), "it stays picked");
}

#[test]
fn a_large_library_draws_only_the_rows_in_view() {
    let rt = page(20_000);
    assert!(rt.find("tiles-0").is_some());
    assert!(rt.find("tiles-40").is_none());
}

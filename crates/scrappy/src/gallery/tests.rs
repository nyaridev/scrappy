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

#[test]
fn a_library_of_many_folders_draws_only_those_in_view() {
    let mut s = App { view: View::Gallery, ..fake::app() };
    let folder = |path: String| GalleryFolder { path, files: 1 };
    let mut folders = vec![folder("Social".into())];
    folders.extend((0..1000).map(|i| folder(format!("Social/user_{i:04}"))));
    folders.push(folder("Videos".into()));
    pretend(&mut s, fake::gallery(4).0, folders);
    let mut rt = Runtime::new(s, shell::view, (1200.0, 780.0), Env::new(false, 1.0));
    rt.frame(0.0);
    assert!(rt.find("folder-Videos").is_some(), "a closed folder's own don't count");
    rt.click("arrow-Social");
    rt.frame(0.1);
    assert!(rt.find("folder-Social/user_0010").is_some() && rt.find("folder-Social/user_0100").is_none());
    rt.update(|_, tx| tx.scroll_to_instant("folders", 0.0, f32::MAX));
    for i in 2..6 {
        rt.frame(f64::from(i) / 10.0);
    }
    assert!(rt.find("folder-Videos").is_some() && rt.find("folder-Social/user_0010").is_none());
}

#[test]
fn the_wheel_scrolls_the_tiles() {
    let mut rt = page(20_000);
    let down = |rt: &Runtime<App>| rt.state.scrolled.borrow().get(&View::Gallery).copied().unwrap_or(0.0);
    let mut before = 0.0;
    for turn in 1..=10 {
        rt.wheel(700.0, 450.0, -100.0);
        for _ in 0..30 {
            rt.frame(1.0 / 60.0);
            rt.update(|s, tx| _ = crate::app::poll(s, tx.clock(), tx));
        }
        let now = down(&rt);
        assert!(now > before + 50.0, "turn {turn} went from {before} to {now}");
        before = now;
    }
}

#[test]
fn only_the_blurred_picture_of_an_nsfw_file_is_asked_for() {
    use crate::pictures::Source;
    use scrappy_core::library::NsfwShow;

    let mut rt = page(20);
    let path = rt.state.gallery.items.iter().find(|item| item.nsfw).unwrap().path.clone();
    let (clear, blurred) = (Source::File(path.clone()), Source::Blurred(path));
    assert!(rt.state.pictures.asked_for(&blurred) && !rt.state.pictures.asked_for(&clear));
    rt.update(|s, _| s.settings.preferences.nsfw.show = NsfwShow::Show);
    rt.frame(0.1);
    assert!(rt.state.pictures.asked_for(&clear), "shown as any other once they're to show");
}

#[test]
fn a_changed_setting_or_tag_reads_the_library_again() {
    let mut rt = page(20);
    let reads = |rt: &mut Runtime<App>| {
        rt.update(|s, tx| _ = poll(s, 100.0, tx));
        std::mem::take(&mut rt.state.gallery.loading)
    };
    assert!(!reads(&mut rt));
    rt.state.gallery.tag = Some("music".into());
    assert!(reads(&mut rt));
    assert!(!reads(&mut rt));
    rt.state.settings.preferences.nsfw.show = scrappy_core::library::NsfwShow::Hide;
    assert!(reads(&mut rt));
}

//! Shell: the whole window. The header, under it the page it switches to. Until there's a library, the first-run screen
//! takes the pages' place.

mod confirm;
pub mod curtain;
mod header;
mod notice;
pub mod page;
pub mod text_menu;

// ── Imports ───────────────────────────────
use std::rc::Rc;
use std::time::Duration;

use iro_ui::rune::{Cx, El, ScrollSpec, col, el};
use iro_ui::style::Look;
use iro_ui::{Backdrop, Spinner, Toaster};
use scrappy_core::library::LibraryStatus;

pub use confirm::Confirm;
pub use header::{HEIGHT, TRAFFIC_LIGHTS};
pub use notice::Notice;

use crate::app::{App, Frame, View};
use crate::parts::menu;
use crate::theme::{self, color, px, words};
use crate::{download, downloads, gallery, grab, home, hunt, motion, scrape, viewer};

// ── Private helpers ───────────────────────
/// The page that's open.
fn page(s: &App, look: &Rc<Look>, layer: &mut Vec<El>) -> El {
    match s.view {
        View::Home => home::view(s, look),
        View::Download => download::view(s, look, layer),
        View::Grab => grab::view(s, look, layer),
        View::Scrape => scrape::view(s, look, layer),
        View::Hunt => hunt::view(s, look, layer),
        View::Gallery => gallery::view(s, look, layer),
        View::Downloads => downloads::view(s, look),
        other => {
            let name = words(&**look, format!("{other:?}"), "--iro-text-lg", "--iro-fg");
            page::scrolling(s, look, other, page::COLUMN, vec![name])
        }
    }
}

/// The window with the look's own round corners and a hairline along them, over the transparent one the system gives it:
/// the system draws no edge there (`system::edge`). Without a `radius` it's what it is.
fn corners(look: &Look, window: El, radius: f32) -> El {
    let line = el().radius(radius).border(1.0, color(look, "--iro-line-strong")).inert();
    let line = line.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).key("hairline");
    let window = window.clip_rounded(radius).key("rounded");
    let edge = (radius > 0.0).then_some(line);
    el().w_full().h_full().child(window).children(edge)
}

// ── Public API ────────────────────────────
/// What fills the window when there's no page to show, in its middle.
pub fn center(look: &Look, content: El) -> El {
    let pad = px(look, "--iro-space-6");
    let column = col().w_full().px(pad).py(pad).items_center().justify_center().grow(1.0).child(content);
    col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(column)
}

/// The window's view. Reading `cx.window_size()` runs it again at every step of a resize, which takes longer than laying
/// out what's there: so it's read only while something is open over the window, which can be as wide as that.
pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    if s.follows_size.get() {
        let (width, height) = cx.window_size();
        iro_ui::set_viewport(width, height);
        s.room.resize(width, height);
    }
    let look = theme::look(s.settings.look.theme, cx);
    let mut layer = Vec::new();
    s.room.begin();
    s.clock_24.set(cx.uses_24_hour_time());

    let full = (s.view == View::Gallery).then(|| viewer::full_screen(s, &look, &mut layer)).flatten();
    let over = full.is_some();
    let mut window = col().w_full().h_full();
    if !over {
        window = window.child(header::header(s, &look, cx.is_maximized(), &mut layer));
    }
    window = match &s.library {
        _ if over => window.children(full),
        None => window.child(center(&look, Spinner::new().build(&*look)).key("loading")),
        Some(LibraryStatus::Ready { .. }) => {
            window.child(motion::page(&look, format!("view-{:?}", s.view), page(s, &look, &mut layer)))
        }
        Some(_) => window.child(center(&look, words(&*look, "Setup", "--iro-text-lg", "--iro-fg")).key("setup")),
    };

    window = window.children(menu::view(s, &look, &mut layer)).children(text_menu::view(s, &look, &mut layer));
    Toaster::new("toasts", &s.toasts).on_change(|s: &mut App| &mut s.toasts, |_, _, _| {}).build(&*look, &mut layer);
    let open = !layer.is_empty();
    if open && !s.follows_size.get() {
        cx.window_size();
    }
    s.follows_size.set(open);
    let room = s.room.clone();
    let window = window.key("window").on_layout_any(move |[_, _, width, height], tx| {
        iro_ui::set_viewport(width, height);
        if !room.resize(width, height) {
            tx.live_only();
        }
        // Windows says whether it snapped the window only once that's done.
        tx.wake_after(Duration::from_millis(100));
    });
    let rounded = cfg!(windows) && s.frame == Frame::Custom && !s.snapped && !over && !cx.is_maximized();
    let radius = if rounded { px(&*look, "--iro-radius-2xl") } else { 0.0 };
    let backdrop = s.settings.look.liquid.then(|| Backdrop::new().liquid(&[]).build(&look).key("backdrop"));
    let window = el().w_full().h_full().children(backdrop).child(window);
    let window = corners(&look, iro_ui::root(&look, window, layer), radius);
    curtain::draw(s, &look, cx, radius, window)
}

#[cfg(test)]
mod tests;

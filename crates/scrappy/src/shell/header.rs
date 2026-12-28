//! Header: the mark and name (Home) at the left, the pages in the window's middle, Downloads, Settings and the window
//! buttons at the right. It has no fill or line, and it's the title bar: its empty parts move the window, and a right
//! click there opens the window's menu in the app's own look.

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, Icon, Tx, icon, row, text};
use iro_ui::style::Look;
use iro_ui::{ContextMenu, IconButton, MenuAction, MenuEntry, Tab, Tabs, TabsVariant, headless, icons, tooltip};

use super::curtain;
use crate::app::{self, App, Frame, View};
use crate::theme::{color, face, px};

// ── Constants ─────────────────────────────
/// The header's height in points: a button and the room above and below it.
pub const HEIGHT: f32 = 48.0;
/// Where macOS puts its window buttons: in the middle of the header's height.
pub const TRAFFIC_LIGHTS: (f32, f32) = (16.0, 17.0);
/// Under this width, in points, the pages show without their icons.
pub const NARROW: f32 = 1000.0;

/// The pages to switch between, then the two behind buttons of their own.
const PAGES: [View; 6] = [View::Home, View::Download, View::Grab, View::Scrape, View::Hunt, View::Gallery];
const BUTTONS: [View; 2] = [View::Downloads, View::Settings];

/// The app's mark, drawn in the text's color.
static MARK: Icon = Icon::svg("scrappy", include_str!("../../../../assets/brand/icon.svg"));

/// The window buttons' drawings, which iro-ui's set doesn't have.
macro_rules! glyph {
    ($name:literal, $path:literal) => {
        Icon {
            name: $name,
            view: 24.0,
            body: concat!(
                "<path fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" ",
                "stroke-linejoin=\"round\" d=\"",
                $path,
                "\"/>"
            ),
        }
    };
}
static MINIMIZE: Icon = glyph!("window-minimize", "M6 12h12");
static MAXIMIZE: Icon =
    glyph!("window-maximize", "M8 6h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2Z");
static RESTORE: Icon = glyph!(
    "window-restore",
    "M7 9h6a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2ZM9 9V7a2 2 0 0 1 2-2h6a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-2"
);

// ── Private helpers ───────────────────────
fn icon_of(view: View) -> &'static Icon {
    match view {
        View::Home => &icons::HOME,
        View::Download => &icons::DOWNLOAD,
        View::Grab => &icons::TARGET,
        View::Scrape => &icons::GLOBE,
        View::Hunt => &icons::SEARCH,
        View::Gallery => &icons::IMAGES,
        View::Downloads => &icons::TRAY_IN,
        View::Settings => &icons::SETTINGS,
    }
}

/// The page with this name, which is how its `View` is written.
fn named(name: &str) -> Option<View> {
    PAGES.into_iter().chain(BUTTONS).find(|view| format!("{view:?}") == name)
}

fn brand(s: &App, look: &Look) -> El {
    let font = face(
        look,
        &[("font-family", "var(--iro-font-display)"), ("font-size", "var(--iro-text-lg)"), ("font-weight", "600")],
    );
    let name = row()
        .gap(px(look, "--iro-space-2"))
        .items_center()
        // PrepKit's and Workstation's are this size too.
        .child(icon(&MARK, px(look, "--iro-space-4")).color(color(look, "--iro-fg")))
        .child(text("Scrappy").font(font).color(color(look, "--iro-fg")));
    // There's no Home to open during setup.
    if !s.ready() {
        return name;
    }
    let ringed = name.radius(px(look, "--iro-radius-sm")).focus_ring(2.0, 2.0, color(look, "--iro-accent"));
    let home = headless::Button::new(ringed.key("home"));
    let home = home.label("Scrappy").on_press(|s: &mut App| app::show(s, View::Home));
    tooltip(home.build(), "Home")
}

/// The pages to switch between; none of them is picked in Downloads and Settings.
fn pages(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let tabs = PAGES.map(|view| {
        let tab = Tab::new(format!("{view:?}"), format!("{view:?}"));
        if s.room.under(NARROW) { tab } else { tab.icon(icon_of(view)) }
    });
    let now = format!("{:?}", s.view);
    let pick = |s: &mut App, page: &str| {
        if let Some(view) = named(page) {
            app::show(s, view);
        }
    };
    let tabs = Tabs::new("pages", &tabs, &now).variant(TabsVariant::Nav).label("Page").on_pick(pick);
    // They scroll when the window is too narrow for the sides and all of them.
    tabs.build(look, layer).min_w(0.0).shrink()
}

/// One end of the header. Both take the same width, which puts what's between them in the window's middle, unless what's
/// `inside` one needs more.
fn side(inside: El) -> El {
    row().grow(1.0).flex_basis(0.0).items_center().child(inside.items_center())
}

fn window_button(look: &Look, glyph: &'static Icon, label: &str, act: fn(&mut App, &mut Tx)) -> El {
    // Out of the Tab order, as the system's own are: Rune hands the keyboard to a neighbour when a control goes, and
    // Space on Close would then end the app.
    let button = IconButton::new(glyph, label).key(format!("window-{}", label.to_lowercase())).on_press(act);
    button.build(look).focusable(false)
}

/// `bar` with the window's menu on a right click.
fn with_menu(s: &App, look: &Look, maximized: bool, bar: El, layer: &mut Vec<El>) -> El {
    let resize = if maximized {
        MenuAction::new("Restore down").icon(&RESTORE)
    } else {
        MenuAction::new("Maximize").icon(&MAXIMIZE)
    };
    let mut entries = vec![
        MenuEntry::Action(resize),
        MenuEntry::Action(MenuAction::new("Minimize").icon(&MINIMIZE)),
        MenuEntry::Separator,
    ];
    if s.ready() {
        let others = PAGES.into_iter().chain(BUTTONS).filter(|view| *view != s.view);
        entries.extend(others.map(|view| MenuEntry::Action(MenuAction::new(format!("{view:?}")).icon(icon_of(view)))));
        entries.push(MenuEntry::Separator);
    }
    let close = MenuAction::new("Close").icon(&icons::CLOSE);
    entries.push(MenuEntry::Action(if cfg!(windows) { close.shortcut("Alt F4") } else { close }));
    // Closing only hides the window then.
    if s.settings.preferences.close_to_tray {
        entries.push(MenuEntry::Action(MenuAction::new("Quit Scrappy").icon(&icons::POWER)));
    }
    let choose = |s: &mut App, picked: &str| {
        s.window_act = Some(match picked {
            "Minimize" => curtain::minimize,
            "Close" => curtain::close,
            "Quit Scrappy" => curtain::quit,
            "Maximize" | "Restore down" => |_, tx| tx.toggle_maximized(),
            page => {
                if let Some(view) = named(page) {
                    app::show(s, view);
                }
                return;
            }
        });
    };
    ContextMenu::new("header", &entries, s.window_menu, bar)
        .on_choose(|s: &mut App, at| s.window_menu = at, choose)
        .build(look, layer)
        // Tab goes past it to its buttons.
        .focusable(false)
}

// ── Public API ────────────────────────────
/// The bar across the top of the window.
pub fn header(s: &App, look: &Look, maximized: bool, layer: &mut Vec<El>) -> El {
    // The buttons sit as far from the window's right edge as from its top.
    let mut end = row().gap(px(look, "--iro-space-1")).pr(px(look, "--iro-space-2"));
    if s.ready() {
        end = end.children(BUTTONS.map(|view| {
            let open = s.view == view;
            IconButton::new(icon_of(view), format!("{view:?}"))
                .key(format!("open-{view:?}"))
                .active(open)
                // A second click goes back Home.
                .on_press(move |s: &mut App| app::show(s, if open { View::Home } else { view }))
                .build(look)
        }));
    }
    if s.frame == Frame::Custom {
        end = end
            .child(window_button(look, &MINIMIZE, "Minimize", curtain::minimize))
            .child(if maximized {
                window_button(look, &RESTORE, "Restore down", |_, tx| tx.toggle_maximized())
            } else {
                window_button(look, &MAXIMIZE, "Maximize", |_, tx| tx.toggle_maximized())
            })
            .child(window_button(look, &icons::CLOSE, "Close", curtain::close));
    }

    let start = match s.frame {
        // macOS draws its window buttons over the header's left end.
        Frame::Overlay => px(look, "--iro-space-6") * 2.0 + px(look, "--iro-space-4"),
        _ => px(look, "--iro-space-4"),
    };
    let bar = row()
        .w_full()
        .h(HEIGHT)
        .items_center()
        .gap(px(look, "--iro-space-4"))
        .child(side(row().pl(start).child(brand(s, look))))
        .children(s.ready().then(|| pages(s, look, layer)))
        .child(side(end).justify_end());
    // The system's own title bar has the system's menu.
    if s.frame == Frame::Native { bar } else { with_menu(s, look, maximized, bar.window_drag(), layer) }
}

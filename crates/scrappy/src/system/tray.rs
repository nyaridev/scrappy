//! Tray: Scrappy's icon while it runs. A click shows the window, a right click its menu.

// ── Imports ───────────────────────────────
use iro_ui::rune::{AppHandle, OverlayHandle, Tray, TrayError, TrayEvent, TrayIcon, TrayItem, TraySpec};

use crate::app::{self, App, Pick};
use crate::config;
use crate::system::tray_menu::{self, TrayMenu};

// ── Constants ─────────────────────────────
/// At 16 and 32 px, in the app's own color, which shows on a light bar and a dark one.
const ICONS: [&[u8]; 2] =
    [include_bytes!("../../../../build/tray.png"), include_bytes!("../../../../build/tray@2x.png")];

// ── Public API ────────────────────────────
/// Adds the icon; it stays for as long as the answer is kept. Its menu is `own`, or the system's without one.
pub fn add(window: AppHandle<App>, own: Option<OverlayHandle<TrayMenu>>) -> Result<Tray, TrayError> {
    let [small, large] = ICONS;
    let icon = TrayIcon::from_png(small)?.with_representation(TrayIcon::from_png(large)?);
    let menu = match own {
        // Without entries the system opens no menu, and only says it was asked for.
        Some(_) => Vec::new(),
        None => vec![TrayItem::action("open", "Open Scrappy"), TrayItem::action("quit", "Quit Scrappy")],
    };
    let spec = TraySpec::new(config::ID, "Scrappy", icon).tooltip("Scrappy").menu(menu);
    Tray::new(spec, move |event| match event {
        TrayEvent::Activate { token: Some(token) } => window.activate(token),
        TrayEvent::Activate { token: None } => window.update(|s, tx| app::pick(s, Pick::Open, tx)),
        TrayEvent::MenuOpened => {
            if let Some(menu) = own.clone() {
                window.update(move |s, _| tray_menu::show(s, &menu));
            }
        }
        TrayEvent::Menu(id) if id == "open" => window.update(|s, tx| app::pick(s, Pick::Open, tx)),
        TrayEvent::Menu(id) if id == "quit" => window.update(|s, tx| app::pick(s, Pick::Quit, tx)),
        _ => {}
    })
}

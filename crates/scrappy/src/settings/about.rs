//! About: how the window looks, then Scrappy's version, its updates (ADR-0037), whether it starts with the system
//! (ADR-0036), and whether closing the window keeps it in the tray (ADR-0038).

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::rune::{El, col, row};
use iro_ui::style::Look;
use iro_ui::{
    Button, Computed, ListItem, ProgressBar, Segmented, SegmentedOption, SegmentedSize, Size, Variant, icons,
};
use scrappy_core::app::UpdateStep;
use scrappy_core::settings::Theme;

use super::section;
use crate::app::App;
use crate::parts::rows::{self, setting, switch};
use crate::preferences::{set_look, set_preferences};
use crate::theme::{px, words};
use crate::update;

// ── Constants ─────────────────────────────
const THEMES: [(Theme, &str); 3] = [(Theme::System, "System"), (Theme::Light, "Light"), (Theme::Dark, "Dark")];
const SYSTEM: &str = match std::env::consts::OS.as_bytes() {
    b"windows" => "Windows",
    b"macos" => "macOS",
    _ => "Linux",
};
const START: &str = if cfg!(windows) { "Start with Windows" } else { "Open at login" };
const TRAY: &str = if cfg!(target_os = "macos") { "Close to the menu bar" } else { "Close to tray" };

// ── Private helpers ───────────────────────
fn appearance(s: &App, look: &Look) -> El {
    let own = &s.settings.look;
    let options = THEMES.map(|(_, name)| SegmentedOption::new(name, name));
    let now = THEMES.iter().find(|(theme, _)| *theme == own.theme).map_or("", |(_, name)| name);
    let theme = Segmented::new("theme", &options, now).size(SegmentedSize::Sm).label("Theme");
    let theme = theme.on_pick(|s: &mut App, picked: &str| {
        if let Some((theme, _)) = THEMES.iter().find(|(_, name)| *name == picked) {
            set_look(s, |look| look.theme = *theme);
        }
    });
    let rows = vec![
        setting("Theme", None, |c| theme.build(c)),
        switch("liquid", "Liquid background", None, own.liquid, |s, on| set_look(s, |look| look.liquid = on)),
        switch(
            "native-frame",
            "Use the system title bar",
            Some("Applies after a restart."),
            own.native_frame,
            |s, on| {
                set_look(s, |look| look.native_frame = on);
            },
        ),
    ];
    section(look, "Look", &icons::PALETTE, None, vec![rows::list(look, rows)])
}

/// The version, with where updates stand under it and what to do about them beside it.
fn version(s: &App) -> ListItem<'_> {
    let status = &s.update.status;
    let mut buttons = Vec::new();
    if status.can_update {
        let check = Button::new("Check now").key("check-updates").size(Size::Sm).icon(&icons::REFRESH);
        let check = check.loading(status.step == Some(UpdateStep::Checking)).disabled(status.step.is_some());
        buttons.push(check.on_press(update::check));
        if status.latest.is_some() {
            let busy = matches!(status.step, Some(UpdateStep::Downloading | UpdateStep::Installing));
            let go = Button::new("Update and restart").key("install-update").size(Size::Sm).variant(Variant::Primary);
            let go = go.icon(&icons::ARROW_UP_CIRCLE).loading(busy).disabled(status.step.is_some());
            buttons.push(go.on_press(update::install));
        }
    }
    let actions = |c: &Rc<Computed>| {
        row().gap(px(c, "--iro-space-2")).children(buttons.into_iter().map(|button| button.build(c)))
    };
    let standing = |c: &Rc<Computed>| {
        let (said, wrong) = update::standing(s);
        let said = words(c, said, "--iro-text-xs", if wrong { "--iro-danger" } else { "--iro-fg-3" }).wrap();
        let bar = (status.step == Some(UpdateStep::Downloading)).then(|| {
            let bar = ProgressBar::new(status.progress.map(|done| done as f32)).label("Downloading the update");
            bar.build(c).w(px(c, "--iro-space-6") * 10.0)
        });
        col().gap(px(c, "--iro-space-2")).child(said.selectable(wrong)).children(bar)
    };
    setting(&format!("Scrappy {}", status.current), None, actions).description_more(standing)
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Look) -> [El; 2] {
    let all = &s.settings.preferences;
    let place = if all.close_to_tray { "Opens in the tray." } else { "Opens minimized." };
    let rows = vec![
        version(s),
        setting("System", None, |c| words(c, SYSTEM, "--iro-text-sm", "--iro-fg-2")),
        switch(
            "check-for-updates",
            "Check for updates",
            Some("At start and every 6 hours."),
            all.check_updates,
            |s, on| set_preferences(s, move |all| all.check_updates = on),
        ),
        switch("start-with-system", START, Some(place), all.start_with_system, |s, on| {
            set_preferences(s, move |all| all.start_with_system = on);
        }),
        switch("close-to-tray", TRAY, Some("Quit from the tray icon's menu."), all.close_to_tray, |s, on| {
            set_preferences(s, move |all| all.close_to_tray = on);
        }),
    ];
    [appearance(s, look), section(look, "About", &icons::INFO, None, vec![rows::list(look, rows)])]
}

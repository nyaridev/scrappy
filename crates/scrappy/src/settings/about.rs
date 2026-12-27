//! About: how the window looks, then Scrappy's version, its updates (ADR-0037), whether it starts with the system
//! (ADR-0036), and whether closing the window keeps it in the tray (ADR-0038).

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, col, row};
use iro_ui::style::Look;
use iro_ui::{Button, Field, ProgressBar, Property, PropertyList, Segmented, SegmentedOption, Size, Variant, icons};
use scrappy_core::app::UpdateStep;
use scrappy_core::settings::Theme;

use super::{section, switch, switches};
use crate::app::App;
use crate::parts::note;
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
    let theme =
        Segmented::new("theme", &options, now).label("Theme").full(true).on_pick(|s: &mut App, picked: &str| {
            if let Some((theme, _)) = THEMES.iter().find(|(_, name)| *name == picked) {
                set_look(s, |look| look.theme = *theme);
            }
        });
    let theme = theme.build(look).w_full();
    let theme = Field::new("Theme").build(look, &[], |_, _| theme);
    let liquid = switch(look, "liquid", "Liquid background", own.liquid, |s, on| set_look(s, |look| look.liquid = on));
    let native = switch(look, "native-frame", "Use the system title bar", own.native_frame, |s, on| {
        set_look(s, |look| look.native_frame = on);
    });
    let native = col().w_full().gap(px(look, "--iro-space-1")).items_start().child(native);
    let native = native.child(note(look, "Applies after a restart."));
    section(look, "Look", &icons::PALETTE, None, vec![theme, switches(look, [liquid, native])])
}

fn updates(s: &App, look: &Look) -> El {
    let status = &s.update.status;
    let gap = px(look, "--iro-space-2");
    let (said, wrong) = update::standing(s);
    let said = words(look, said, "--iro-text-sm", if wrong { "--iro-danger" } else { "--iro-fg-2" }).wrap();
    let bar = (status.step == Some(UpdateStep::Downloading)).then(|| {
        ProgressBar::new(status.progress.map(|done| done as f32)).label("Downloading the update").build(look).w_full()
    });
    let mut buttons = Vec::new();
    if status.can_update {
        let check = Button::new("Check now").key("check-updates").size(Size::Sm).icon(&icons::REFRESH);
        let check = check.loading(status.step == Some(UpdateStep::Checking)).disabled(status.step.is_some());
        buttons.push(check.on_press(update::check).build(look));
        if status.latest.is_some() {
            let busy = matches!(status.step, Some(UpdateStep::Downloading | UpdateStep::Installing));
            let go = Button::new("Update and restart").key("install-update").size(Size::Sm).variant(Variant::Primary);
            let go = go.icon(&icons::ARROW_UP_CIRCLE).loading(busy).disabled(status.step.is_some());
            buttons.push(go.on_press(update::install).build(look));
        }
    }
    let buttons = (!buttons.is_empty()).then(|| row().gap(gap).children(buttons));
    col().w_full().gap(gap).items_start().child(said.selectable(wrong)).children(bar).children(buttons)
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Look) -> [El; 2] {
    let all = &s.settings.preferences;
    let facts = [Property::new("Version", s.update.status.current.as_str()).mono(), Property::new("System", SYSTEM)];
    let options = [
        switch(look, "check-for-updates", "Check for updates", all.check_updates, |s, on| {
            set_preferences(s, move |all| all.check_updates = on);
        }),
        switch(look, "start-with-system", START, all.start_with_system, |s, on| {
            set_preferences(s, move |all| all.start_with_system = on);
        }),
        switch(look, "close-to-tray", TRAY, all.close_to_tray, |s, on| {
            set_preferences(s, move |all| all.close_to_tray = on);
        }),
    ];
    let place = if all.close_to_tray { "in the tray" } else { "minimized" };
    let quit = if all.close_to_tray { " Quit from the tray icon's menu." } else { "" };
    let hint = format!("Checks at start and every 6 hours. {START} opens Scrappy {place}.{quit}");
    let parts = vec![
        PropertyList::new("about", &facts).build(look),
        updates(s, look),
        switches(look, options),
        note(look, hint).wrap(),
    ];
    [appearance(s, look), section(look, "About", &icons::INFO, None, parts)]
}

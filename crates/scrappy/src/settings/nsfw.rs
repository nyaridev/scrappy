//! Nsfw: what the Gallery and Home do with NSFW files, and how sure the check has to be (ADR-0046).

// ── Imports ───────────────────────────────
use iro_ui::rune::El;
use iro_ui::style::Look;
use iro_ui::{ListItem, Segmented, SegmentedOption, SegmentedSize, icons};
use scrappy_core::library::{NsfwOptions, NsfwShow, NsfwStrictness};

use super::section;
use crate::app::App;
use crate::parts::note;
use crate::parts::rows::{self, setting};
use crate::preferences::set_preferences;
use crate::{format, home};

// ── Constants ─────────────────────────────
const SHOWS: [(NsfwShow, &str); 3] = [(NsfwShow::Show, "Show"), (NsfwShow::Blur, "Blur"), (NsfwShow::Hide, "Hide")];
const STRICTNESS: [(NsfwStrictness, &str); 3] =
    [(NsfwStrictness::Relaxed, "Relaxed"), (NsfwStrictness::Normal, "Normal"), (NsfwStrictness::Strict, "Strict")];

// ── Private helpers ───────────────────────
fn set(s: &mut App, change: impl FnOnce(&mut NsfwOptions) + Clone + Send + 'static) {
    set_preferences(s, move |all| change(&mut all.nsfw));
    home::changed(s);
    // After the save, which the check reads.
    s.backend.save(|services| services.nsfw.wake(), |_, (), _| {});
}

/// One of three, beside its name.
fn choice<T: Copy + PartialEq + Send + 'static>(
    key: &'static str,
    label: &'static str,
    hint: Option<&str>,
    options: &'static [(T, &'static str); 3],
    now: T,
    keep: fn(&mut NsfwOptions, T),
) -> ListItem<'static> {
    let picked = options.iter().find(|(one, _)| *one == now).map_or("", |(_, name)| name);
    setting(label, hint, move |c| {
        let names = options.map(|(_, name)| SegmentedOption::new(name, name));
        let control = Segmented::new(key, &names, picked).size(SegmentedSize::Sm).label(label);
        let control = control.on_pick(move |s: &mut App, name: &str| {
            if let Some((one, _)) = options.iter().find(|(_, own)| *own == name).copied() {
                set(s, move |all| keep(all, one));
            }
        });
        control.build(c)
    })
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Look) -> El {
    let own = s.settings.preferences.nsfw;
    let show = "In the Gallery and on Home";
    let mut rows = vec![choice("nsfw-show", show, None, &SHOWS, own.show, |all, to| all.show = to)];
    let mut left = None;
    if own.show != NsfwShow::Show {
        let hint = "Pictures and videos are checked on this computer. Strict finds more, also by mistake.";
        rows.push(choice("nsfw-strictness", "Check", Some(hint), &STRICTNESS, own.strictness, |all, to| {
            all.strictness = to;
        }));
        if s.nsfw_left > 0 {
            left = Some(note(look, format!("{} left to check", format::count(s.nsfw_left as u64, "file", false))));
        }
    }
    let parts = [rows::list(look, rows)].into_iter().chain(left).collect();
    section(look, "NSFW files", &icons::EYE_OFF, None, parts)
}

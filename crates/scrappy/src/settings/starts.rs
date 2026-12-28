//! Starts: a card per page with what it starts with when it opens (Grab, Scrape, Hunt), and how alike pictures must be when
//! Grab and Hunt remove copies on their own (ADR-0028, ADR-0034).

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, Tx, col};
use iro_ui::style::Look;
use iro_ui::{Button, Checkbox, Field, Segmented, SegmentedOption, SegmentedSize, icons};
use scrappy_core::dedupe::Strictness;
use scrappy_core::hunt;
use scrappy_core::settings::StartValues;

use super::section;
use crate::app::App;
use crate::hunt::ENGINES;
use crate::parts::fields::{NUMBER, beside, decimal, flip, labelled, number};
use crate::parts::note;
use crate::parts::rows::{self, setting, switch};
use crate::preferences::set_preferences;
use crate::theme::px;

// ── Constants ─────────────────────────────
const STRICTNESS: [(Strictness, &str); 3] =
    [(Strictness::Strict, "Strict"), (Strictness::Normal, "Normal"), (Strictness::Loose, "Loose")];
const WIDTH: f32 = NUMBER + 10.0;

// ── Private helpers ───────────────────────
fn set(s: &mut App, change: impl FnOnce(&mut StartValues) + Clone + Send + 'static) {
    set_preferences(s, move |all| change(&mut all.starts));
}

/// A whole number with its name over it, changing by `step`.
fn count(
    s: &App,
    look: &Look,
    (key, label): (&'static str, &str),
    value: u32,
    range: [u32; 2],
    step: f64,
    keep: fn(&mut StartValues, u32),
) -> El {
    let field = number(s, key, label, value, range, move |s, value| set(s, move |starts| keep(starts, value)));
    labelled(look, WIDTH, label, None, field.step(step).build(look))
}

fn open_packs(s: &mut App) {
    s.backend.run(
        |services| hunt::packs_folder(&services.folders.config),
        |s, folder, tx: &mut Tx| {
            let opened = folder.and_then(|folder| tx.open_path(folder).map_err(|error| error.to_string()));
            if let Err(why) = opened {
                s.fail("Couldn't open the folder", why, tx);
            }
        },
    );
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Look) -> Vec<El> {
    let all = &s.settings.preferences;
    let StartValues { grab, scrape, hunt } = &all.starts;
    let kb = [0, 100_000];
    let smallest = "Smallest (KB)";

    let least = number(s, "start-grab-kb", smallest, grab.min_kb, kb, |s, kb| set(s, move |all| all.grab.min_kb = kb));
    let least = setting(smallest, None, |c| least.step(5.0).build(c).w(NUMBER));
    let remove = switch("start-grab-copies", "Remove duplicates", None, grab.remove_duplicates, |s, on| {
        set(s, move |starts| starts.grab.remove_duplicates = on);
    });
    let grab = section(look, "Grab", &icons::TARGET, None, vec![rows::list(look, vec![least, remove])]);

    let delay = f64::from(scrape.delay_ms) / 1000.0;
    let delay = decimal(s, "start-scrape-delay", "Delay (s)", delay, [0.0, 60.0], |s, seconds| {
        set(s, move |starts| starts.scrape.delay_ms = (seconds * 1000.0).round() as u32);
    });
    let numbers = [
        count(s, look, ("start-scrape-depth", "Depth"), scrape.depth, [1, 10], 1.0, |all, to| all.scrape.depth = to),
        count(s, look, ("start-scrape-pages", "Pages"), scrape.pages, [1, 10_000], 10.0, |all, to| {
            all.scrape.pages = to;
        }),
        labelled(look, WIDTH, "Delay (s)", None, delay.step(0.1).build(look)),
        count(
            s,
            look,
            ("start-scrape-mb", "Max video size (MB)"),
            scrape.max_video_mb,
            [1, 100_000],
            50.0,
            |all, to| {
                all.scrape.max_video_mb = to;
            },
        ),
    ];
    let scrape = section(look, "Scrape", &icons::GLOBE, None, vec![beside(look, numbers)]);

    let numbers = [
        count(s, look, ("start-hunt-pages", "Pages per source"), hunt.pages, [1, 50], 1.0, |all, to| {
            all.hunt.pages = to;
        }),
        count(s, look, ("start-hunt-images", "Images per source"), hunt.per_source, [1, 1000], 10.0, |all, to| {
            all.hunt.per_source = to;
        }),
        count(s, look, ("start-hunt-kb", smallest), hunt.min_kb, kb, 5.0, |all, kb| all.hunt.min_kb = kb),
    ];
    let engines = ENGINES.map(|(engine, name)| {
        let on = hunt.engines.contains(&engine);
        let flip = move |s: &mut App| set(s, move |starts| flip(&mut starts.hunt.engines, engine));
        Checkbox::new(on).key(format!("start-{name}")).label(name).on_toggle(flip).build(look)
    });
    // As far under their label as a field's words are.
    let engines = |c: &std::rc::Rc<iro_ui::Computed>| {
        col().w_full().pt(px(c, "--iro-field-gap")).gap(px(c, "--iro-space-3")).items_start().children(engines)
    };
    let engines = Field::new("Image search engines").build(look, &[], |c, _| engines(c));
    let packs = Button::new("Open packs folder").key("open-packs").icon(&icons::FOLDER_OPEN).on_press(open_packs);
    let about = note(look, "A pack file in the packs folder with a built-in pack's name replaces it.").wrap();
    let hunt = section(look, "Hunt", &icons::SEARCH, Some(packs), vec![beside(look, numbers), engines, about]);

    let options = STRICTNESS.map(|(_, name)| SegmentedOption::new(name, name));
    let now = STRICTNESS.iter().find(|(one, _)| *one == all.duplicates).map_or("", |(_, name)| name);
    let alike = Segmented::new("start-alike", &options, now).size(SegmentedSize::Sm).label("Matches");
    let alike = alike.on_pick(|s: &mut App, picked: &str| {
        if let Some((one, _)) = STRICTNESS.iter().find(|(_, name)| *name == picked) {
            set_preferences(s, move |all| all.duplicates = *one);
        }
    });
    let about = "How alike pictures must be when Grab and Hunt remove copies.";
    let matches = rows::list(look, vec![setting("Matches", Some(about), |c| alike.build(c))]);
    let copies = section(look, "Removing duplicates", &icons::DUPLICATE, None, vec![matches]);
    vec![grab, scrape, hunt, copies]
}

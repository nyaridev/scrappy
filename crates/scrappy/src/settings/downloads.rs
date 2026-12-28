//! Downloads: how many run at once, their speed and the proxy (ADR-0017, ADR-0034), then what a download saves and where:
//! the preset and quality the Download page starts on, the file's name, subtitles, and what's embedded into the file.

// ── Imports ───────────────────────────────
use iro_ui::rune::El;
use iro_ui::style::Look;
use iro_ui::{SelectOption, icons};
use scrappy_core::media::{example_name, presets};
use scrappy_core::settings::MediaOptions;

use super::section;
use crate::app::App;
use crate::parts::fields::{NUMBER, decimal, number, select};
use crate::parts::rows::{self, setting, switch};
use crate::parts::typed::{self, Setting};
use crate::preferences::{set_limits, set_preferences};

// ── Constants ─────────────────────────────
pub const PROXY: &str = "proxy";
pub const NAME: &str = "name-template";
pub const LANGUAGES: &str = "subtitle-languages";
const BEST: &str = "Best";
const QUALITIES: [u32; 6] = [2160, 1440, 1080, 720, 480, 360];
const PLACES: &str = "{title} {id} {channel} {upload_date} {site} {user}";
const LIST: f32 = 200.0;

// ── Private helpers ───────────────────────
fn set(s: &mut App, change: impl FnOnce(&mut MediaOptions) + Clone + Send + 'static) {
    set_preferences(s, move |all| change(&mut all.media));
}

fn running(s: &App, look: &Look) -> El {
    let limits = &s.settings.downloads;
    let once = number(s, "at-once", "Downloads at once", limits.at_once, [1, 20], |s, at_once| {
        set_limits(s, |limits| limits.at_once = at_once);
    });
    let speed = "Speed limit per download (MB/s)";
    let limit = decimal(s, "speed-limit", speed, limits.speed_limit, [0.0, 10_000.0], |s, limit| {
        set_limits(s, |limits| limits.speed_limit = limit);
    });
    let once = setting("Downloads at once", None, |c| once.build(c).w(NUMBER));
    let limit = setting(speed, Some("0 for no limit."), |c| limit.step(0.5).build(c).w(NUMBER));
    let proxy = Setting {
        key: PROXY,
        label: "Proxy",
        hint: Some("For yt-dlp, gallery-dl and every request Scrappy makes. Empty for none.".into()),
        placeholder: "socks5://127.0.0.1:9050",
        keep: |all, text| all.proxy = text.trim().into(),
    };
    let rows = [once, limit].into_iter().chain(proxy.build(s)).collect();
    section(look, "Downloads", &icons::DOWNLOAD, None, vec![rows::list(look, rows)])
}

fn saving(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let media = &s.settings.preferences.media;
    let known = presets();
    let options: Vec<_> =
        known.iter().map(|preset| SelectOption::new(preset.id.as_str(), preset.name.as_str())).collect();
    let first = known.first().map_or("", |preset| preset.id.as_str());
    let picked = media.preset.as_deref().unwrap_or(first);
    let preset = select(s, "start-preset", &options, picked, |s, id| {
        let id = Some(id.to_string());
        set(s, |media| media.preset = id)
    });
    let preset = preset.label("Preset").width(LIST).build(look, layer);
    let preset = setting("Start with preset", None, |_| preset);

    let names = QUALITIES.map(|height| format!("{height}p"));
    let mut options = vec![SelectOption::new(BEST, BEST)];
    options.extend(names.iter().map(|name| SelectOption::new(name.as_str(), name.as_str())));
    let picked = media.max_height.map_or_else(|| BEST.to_string(), |height| format!("{height}p"));
    let quality = select(s, "start-quality", &options, &picked, |s, name| {
        let most = name.trim_end_matches('p').parse().ok();
        set(s, move |media| media.max_height = most);
    });
    let hint = Some("Or the next lower one a video has.");
    let quality = quality.label("Quality").width(LIST).build(look, layer);
    let quality = setting("Start with quality", hint, |_| quality);

    let example = example_name(typed::text(s, NAME).unwrap_or(&media.name_template));
    let name = Setting {
        key: NAME,
        label: "File name",
        hint: Some(format!("{example}\n{PLACES}. Playlists keep a folder each.")),
        placeholder: "",
        keep: |all, text| all.media.name_template = text.into(),
    };
    let options = [
        switch("subtitles", "Subtitles", None, media.subtitles, |s, on| set(s, move |media| media.subtitles = on)),
        switch("embed-metadata", "Embed metadata", None, media.embed_metadata, |s, on| {
            set(s, move |media| media.embed_metadata = on);
        }),
        switch("embed-thumbnail", "Embed thumbnail", None, media.embed_thumbnail, |s, on| {
            set(s, move |media| media.embed_thumbnail = on);
        }),
        switch("embed-chapters", "Embed chapters", None, media.embed_chapters, |s, on| {
            set(s, move |media| media.embed_chapters = on);
        }),
    ];
    let mut rows = vec![preset, quality];
    rows.extend(name.build(s));
    rows.extend(options);
    if media.subtitles {
        let languages = Setting {
            key: LANGUAGES,
            label: "Subtitle languages",
            hint: Some("Codes like en or en,pl. Embedded into the video.".into()),
            placeholder: "en",
            keep: |all, text| all.media.subtitle_languages = text.into(),
        };
        rows.extend(languages.build(s));
        rows.push(switch("auto-subtitles", "Auto-generated too", None, media.auto_subtitles, |s, on| {
            set(s, move |media| media.auto_subtitles = on);
        }));
    }
    section(look, "Saving", &icons::SAVE, None, vec![rows::list(look, rows)])
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Look, layer: &mut Vec<El>) -> [El; 2] {
    [running(s, look), saving(s, look, layer)]
}

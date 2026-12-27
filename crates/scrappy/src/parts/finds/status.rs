//! Status: how a find's saving is going, laid over its picture: a bar while it downloads, else a badge. One that was
//! picked shows its download; one saved as it was found, or a mirror's picked media, how that went (ADR-0031, ADR-0033).

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, el, row};
use iro_ui::style::Look;
use iro_ui::{Badge, BadgeTone, ProgressBar, icons, tooltip};
use scrappy_core::grab::{Find, Kept};
use scrappy_core::jobs::JobPhase;
use scrappy_core::media::DownloadState;

use super::Owner;
use crate::app::App;
use crate::theme::{color, px};

// ── Types ─────────────────────────────────
enum Now {
    /// How far, from 0 to 1, once that's known.
    Moving(Option<f32>),
    Says(&'static str, BadgeTone),
    Failed(String),
}

// ── Private helpers ───────────────────────
fn now(s: &App, owner: Owner, find: &Find) -> Option<Now> {
    let list = owner.of(s);
    let Some(pick) = list.downloads.get(&find.url) else {
        return Some(match list.kept.get(&find.url)? {
            Kept::Saving => Now::Says("Saving", BadgeTone::Neutral),
            Kept::Saved => Now::Says("Saved", BadgeTone::Success),
            Kept::Small => Now::Says("Too small", BadgeTone::Neutral),
            Kept::Known => Now::Says("Already saved", BadgeTone::Neutral),
            Kept::Big => Now::Says("Too big", BadgeTone::Neutral),
            Kept::Failed { message } => Now::Failed(message.clone()),
        });
    };
    if let Some(error) = &pick.error {
        return Some(Now::Failed(error.clone()));
    }
    let entry = pick.id.and_then(|id| s.downloads.of(id));
    match entry.map(|entry| entry.state) {
        Some(DownloadState::Failed) => {
            let why = entry.and_then(|entry| entry.error.clone());
            return Some(Now::Failed(why.unwrap_or("Failed".into())));
        }
        Some(DownloadState::Done) => return Some(Now::Says("Saved", BadgeTone::Success)),
        Some(DownloadState::Cancelled) => return Some(Now::Says("Stopped", BadgeTone::Neutral)),
        _ => {}
    }
    let report = pick.id.and_then(|id| s.reports.of(id)).filter(|report| report.phase != JobPhase::Queued);
    Some(match report {
        None => Now::Says("Queued", BadgeTone::Neutral),
        Some(report) => {
            let total = report.total.filter(|total| *total > 0);
            Now::Moving(total.map(|total| (report.done as f64 / total as f64) as f32))
        }
    })
}

// ── Public API ────────────────────────────
/// A badge on a picture: its own fill lets what's under it through.
pub fn solid(look: &Look, badge: Badge) -> El {
    row().radius(99.0).fill(color(look, "--iro-surface")).child(badge.build(look))
}

/// `find`'s status, at the bottom of its picture.
pub fn view(s: &App, look: &Look, owner: Owner, find: &Find) -> Option<El> {
    let space = Some(px(look, "--iro-space-2"));
    let badge = |badge: Badge| el().pin(None, None, space, space).child(solid(look, badge));
    Some(match now(s, owner, find)? {
        Now::Moving(share) => {
            let bar = ProgressBar::new(share).small(true).label(format!("{} progress", find.name));
            el().pin(Some(0.0), None, Some(0.0), Some(0.0)).child(bar.build(look).w_full()).inert()
        }
        Now::Says(what, tone) => {
            let it = Badge::new(what).tone(tone);
            badge(if tone == BadgeTone::Success { it.icon(&icons::CHECK_CIRCLE) } else { it })
        }
        Now::Failed(why) => {
            tooltip(badge(Badge::new("Failed").tone(BadgeTone::Danger).icon(&icons::ALERT_CIRCLE)), why)
        }
    })
}

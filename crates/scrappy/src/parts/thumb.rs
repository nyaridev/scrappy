//! Thumb: a small picture in a box of its own shape: a pulse while it loads, an icon when there's none. A library file's
//! clear and blurred pictures take each other's place in a fade.

// ── Imports ───────────────────────────────
use iro_ui::rune::{Anim, El, Icon, Transition, el};
use iro_ui::style::Look;
use iro_ui::{Glyph, Image, ImageFit, Within};

use crate::app::App;
use crate::motion;
use crate::pictures::{Picture, Source};

// ── Types ─────────────────────────────────
pub struct Thumb {
    source: Option<Source>,
    icon: &'static Icon,
    icon_size: f32,
    ratio: f32,
    fit: ImageFit,
}

// ── Public API ────────────────────────────
impl Thumb {
    /// The picture of `source`, or `icon`.
    pub fn new(source: Option<Source>, icon: &'static Icon) -> Thumb {
        Thumb { source, icon, icon_size: 24.0, ratio: 16.0 / 9.0, fit: ImageFit::Cover }
    }

    /// Width over height, 16:9 without it.
    pub fn ratio(mut self, ratio: f32) -> Thumb {
        self.ratio = ratio;
        self
    }

    /// All of the picture, with room around it, not one cut to the box.
    pub fn whole(mut self) -> Thumb {
        self.fit = ImageFit::Contain;
        self
    }

    pub fn icon_size(mut self, size: f32) -> Thumb {
        self.icon_size = size;
        self
    }

    /// The clear picture of a library file, or its blurred one. Where the other one shows, that fades off this one.
    pub fn build_in_place(self, s: &App, look: &Look) -> El {
        let key = if matches!(self.source, Some(Source::Blurred(_))) { "blurred" } else { "clear" };
        let swaps =
            self.source.as_ref().and_then(Source::other).is_some_and(|other| s.pictures.there(&other).is_some());
        let room = el().w_full().aspect_ratio(self.ratio);
        // What leaves is drawn over what stays, so nothing shines through while it fades.
        let own = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).transition(Transition::opacity());
        let own = own.transition_motion(Anim::INSTANT, motion::curve(look, "--iro-dur")).key(key);
        // Without this, what's in the new one would fade in by itself.
        let own = if swaps { own.mount_whole() } else { own };
        room.child(own.child(self.picture(s, look, swaps).w_full()))
    }

    pub fn build(self, s: &App, within: &impl Within) -> El {
        self.picture(s, within, false)
    }

    /// The picture as far as it is; `at_once` without its own way of coming in.
    fn picture(self, s: &App, within: &impl Within, at_once: bool) -> El {
        let picture = self.source.map_or(Picture::None, |source| s.pictures.get(source));
        let (icon, size) = (self.icon, self.icon_size);
        let image = Image::new("").ratio(self.ratio).fit(self.fit);
        match picture {
            Picture::Loading => image,
            Picture::None => image.failed(true).fallback(move |c| Glyph::new(icon).size(size).build(c)),
            Picture::Ready(ready) if at_once => image.preview(ready.pixels()),
            Picture::Ready(ready) => image.src(ready.pixels()),
        }
        .build(within)
        .a11y_hidden()
    }
}

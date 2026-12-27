//! Thumb: a small picture in a box of its own shape: a pulse while it loads, an icon when there's none.

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, Icon};
use iro_ui::{Glyph, Image, ImageFit, Within};

use crate::app::App;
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

    pub fn build(self, s: &App, within: &impl Within) -> El {
        let picture = self.source.map_or(Picture::None, |source| s.pictures.get(source));
        let (icon, size) = (self.icon, self.icon_size);
        let image = Image::new("").ratio(self.ratio).fit(self.fit);
        match picture {
            Picture::Loading => image,
            Picture::None => image.failed(true).fallback(move |c| Glyph::new(icon).size(size).build(c)),
            Picture::Ready(ready) => image.src(ready.pixels()),
        }
        .build(within)
        .a11y_hidden()
    }
}

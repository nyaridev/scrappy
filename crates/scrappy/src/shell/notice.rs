//! Notice: a slim rounded strip under the header, lined up with the content, everything centered and its tone on its icon.
//! Updates are accent, warnings warning, errors danger, a done notice success.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use iro_ui::paint::{Looks, decorate, font, ink};
use iro_ui::rune::{El, Icon, icon, row, text};
use iro_ui::style::Look;
use iro_ui::{BannerTone, Button, Computed, Node, icons};

use crate::theme::{px, styled};

// ── Types ─────────────────────────────────
type Body<'a> = Box<dyn FnOnce(&Rc<Computed>) -> El + 'a>;

/// iro-ui's Banner in the app's notice style, taking more than a line of text.
pub struct Notice<'a> {
    tone: BannerTone,
    icon: &'static Icon,
    body: Body<'a>,
    actions: Vec<Button>,
}

// ── Public API ────────────────────────────
impl<'a> Notice<'a> {
    /// A notice saying `line`; its text can be selected, for an error worth copying.
    pub fn new(tone: BannerTone, line: impl Into<String>) -> Notice<'a> {
        let line = line.into();
        Notice::with(tone, move |c| text(line).font(font(c)).color(ink(c, "color")).wrap().selectable(true))
    }

    /// A notice with its own content in place of a line.
    pub fn with(tone: BannerTone, body: impl FnOnce(&Rc<Computed>) -> El + 'a) -> Notice<'a> {
        let icon = match tone {
            BannerTone::Success => &icons::CHECK_CIRCLE,
            BannerTone::Warning => &icons::ALERT_TRIANGLE,
            BannerTone::Danger => &icons::ALERT_CIRCLE,
            BannerTone::Info => &icons::INFO,
            BannerTone::Accent => &icons::ARROW_UP_CIRCLE,
        };
        Notice { tone, icon, body: Box::new(body), actions: Vec::new() }
    }

    pub fn actions(mut self, buttons: impl IntoIterator<Item = Button>) -> Notice<'a> {
        self.actions.extend(buttons);
        self
    }

    // shortcut: iro-ui's Banner built again for its padding and content; an iro-ui small Banner that takes elements
    // would replace it.
    pub fn build(self, look: &Look) -> El {
        let tone = match self.tone {
            BannerTone::Accent => "accent",
            BannerTone::Info => "info",
            BannerTone::Success => "success",
            BannerTone::Warning => "warning",
            BannerTone::Danger => "danger",
        };
        let slim = [
            ("min-height", "0"),
            ("padding-block", "var(--iro-space-1)"),
            ("padding-inline", "var(--iro-space-4)"),
            ("border-radius", "var(--iro-radius-lg)"),
        ];
        let strip = Node::new(&["div", "iro-banner"]).attr("data-tone", Some(tone));
        let l = Looks::of(look.root(), styled(strip, &slim));
        let content = l.part(styled(Node::new(&["div", "iro-banner-content"]), &[("padding-block", "0")]));
        let n = 2 + usize::from(!self.actions.is_empty());
        let slot = content.part(Node::new(&["span", "iro-banner-icon"]).nth(0, n));
        let tint = ink(&slot.rest, "color");
        let words = content.part(Node::new(&["span", "iro-banner-text"]).nth(1, n).style("flex-grow", "0"));
        let mut inner = decorate(row(), &content)
            .flex_wrap()
            .grow(1.0)
            .shrink()
            .child(decorate(row(), &slot).child(icon(self.icon, 16.0).color(tint)).a11y_hidden())
            .child(decorate(row(), &words).w_fit().shrink().child((self.body)(&words.rest)));
        if !self.actions.is_empty() {
            let slot = content.part(Node::new(&["span", "iro-banner-actions"]).nth(n - 1, n));
            let count = self.actions.len();
            let buttons = self.actions.into_iter().enumerate().map(|(i, b)| b.nth(i, count).build(&slot.rest));
            inner = inner.child(decorate(row(), &slot).children(buttons));
        }
        decorate(row(), &l)
            .mx(px(look, "--iro-space-4"))
            .mb(px(look, "--iro-space-2"))
            .role(if self.tone == BannerTone::Danger { "alert" } else { "status" })
            .child(inner)
    }
}

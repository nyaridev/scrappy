//! Packs: the dialog that edits the Hunt packs: a list of every pack, hidden ones marked, and New pack; for the one
//! picked its name (a built-in pack keeps its own), whether Hunt's list shows it, whether it searches any site, and its
//! sites, each switched on or off, removed or added; Delete for the user's own. scrappy-core checks a pack and saves it
//! as the user's (ADR-0020, ADR-0028).

// ── Imports ───────────────────────────────
use iro_ui::rune::{El, TextEdit, Tx, col, row};
use iro_ui::style::Look;
use iro_ui::{
    BannerTone, Button, Dialog, Field, IconButton, IconSize, Switch, SwitchSize, TextField, Variant, Within, icons,
};
use scrappy_core::hunt::{self, Pack, Packs};

use super::view::options;
use crate::app::App;
use crate::parts::ends::icon_end;
use crate::parts::{dialog_body, fields, note};
use crate::preferences;
use crate::shell::{Confirm, Notice};
use crate::theme::px;

// ── Types ─────────────────────────────────
pub struct State {
    /// The pack as it was; none for a new one.
    pack: Option<Pack>,
    name: TextEdit,
    /// Hunt's list shows it.
    shown: bool,
    web: bool,
    sites: Vec<String>,
    /// Sites that are switched off.
    off: Vec<String>,
    /// A site being typed.
    typed: TextEdit,
    error: Option<String>,
    saving: bool,
    deleting: bool,
}

// ── Private helpers ───────────────────────
impl State {
    /// Edits `pack`, or a new one.
    fn of(pack: Option<Pack>, hidden: &[String]) -> State {
        let new = Pack {
            id: String::new(),
            name: String::new(),
            group: None,
            web: false,
            sites: Vec::new(),
            off: Vec::new(),
            built_in: false,
        };
        let shown = pack.as_ref().is_none_or(|pack| !hidden.contains(&pack.id));
        let Pack { name, web, sites, off, .. } = pack.clone().unwrap_or(new);
        let (name, typed) = (TextEdit::new(name.as_str()), TextEdit::new(""));
        State { pack, name, shown, web, sites, off, typed, error: None, saving: false, deleting: false }
    }

    fn built_in(&self) -> bool {
        self.pack.as_ref().is_some_and(|pack| pack.built_in)
    }

    /// The pack as it's edited.
    fn edited(&self) -> Pack {
        let (id, group) =
            self.pack.as_ref().map_or_else(Default::default, |pack| (pack.id.clone(), pack.group.clone()));
        let (name, sites, off) = (self.name.text.to_string(), self.sites.clone(), self.off.clone());
        Pack { id, name, group, web: self.web, sites, off, built_in: self.built_in() }
    }

    fn add_typed(&mut self) {
        let site = self.typed.text.trim().to_string();
        if site.is_empty() {
            return;
        }
        if !self.sites.contains(&site) {
            self.sites.push(site);
        }
        self.typed.replace_text("");
    }
}

fn with(s: &mut App, act: impl FnOnce(&mut State)) {
    if let Some(editor) = &mut s.hunt.editor {
        act(editor);
    }
}

fn close(s: &mut App) {
    s.hunt.editor = None;
}

/// Edits another pack, dropping what wasn't saved.
fn switch(s: &mut App, id: &str) {
    let pack = s.hunt.packs.as_ref().and_then(|packs| packs.packs.iter().find(|pack| pack.id == id)).cloned();
    s.hunt.editor = Some(State::of(pack, &s.settings.hidden_packs));
}

/// The packs changed: the dialog closes, and the picked pack's own sites are on again.
fn saved(s: &mut App, packs: Packs) {
    s.hunt.packs = Some(packs);
    (s.hunt.sites, s.hunt.web, s.hunt.editor) = (None, true, None);
}

fn save(s: &mut App) {
    let Some(editor) = s.hunt.editor.as_mut().filter(|editor| !editor.saving) else { return };
    (editor.saving, editor.error) = (true, None);
    let (pack, new, shown) = (editor.edited(), editor.pack.is_none(), editor.shown);
    s.backend.run(
        move |services| {
            let folder = hunt::packs_folder(&services.folders.config)?;
            if new {
                let id = hunt::create_pack(&folder, pack)?;
                return Ok((hunt::packs(Some(&folder)), id));
            }
            let id = pack.id.clone();
            hunt::save_pack(&folder, pack).map(|packs| (packs, id))
        },
        move |s, answer: Result<(Packs, String), String>, _| match answer {
            Ok((packs, id)) => {
                let mut hidden = s.settings.hidden_packs.clone();
                if hidden.contains(&id) == shown {
                    fields::flip(&mut hidden, id.clone());
                    preferences::set_hidden_packs(s, hidden);
                }
                saved(s, packs);
                // A new pack is picked; an edited one leaves the pick as it was.
                if new {
                    s.hunt.pack = id;
                }
            }
            Err(why) => with(s, |editor| (editor.saving, editor.error) = (false, Some(why))),
        },
    );
}

fn delete(s: &mut App) {
    let Some(id) = s.hunt.editor.as_ref().and_then(|editor| Some(editor.pack.as_ref()?.id.clone())) else { return };
    s.backend.run(
        move |services| hunt::remove_pack(&hunt::packs_folder(&services.folders.config)?, &id),
        |s, answer, _| match answer {
            Ok(packs) => saved(s, packs),
            Err(why) => with(s, |editor| (editor.deleting, editor.error) = (false, Some(why))),
        },
    );
}

/// The pack's sites, one a line.
fn sites(look: &impl Within, editor: &State) -> El {
    let gap = px(look, "--iro-space-1");
    if editor.sites.is_empty() {
        return note(look, "No sites");
    }
    let line = |site: &String| {
        let (flipped, removed) = (site.clone(), site.clone());
        let on = Switch::new(!editor.off.contains(site)).key(format!("pack-{site}")).size(SwitchSize::Sm);
        let on = on.label(site.as_str());
        let on = on.on_toggle(move |s: &mut App| with(s, |editor| fields::flip(&mut editor.off, flipped.clone())));
        let remove = IconButton::new(&icons::TRASH, format!("Remove {site}")).size(IconSize::Sm);
        let remove = remove.key(format!("remove-{site}")).on_press(move |s: &mut App| {
            with(s, |editor| {
                editor.sites.retain(|one| *one != removed);
                editor.off.retain(|one| *one != removed);
            });
        });
        let line =
            row().w_full().gap(gap * 2.0).items_center().justify_between().role("listitem").key(format!("line-{site}"));
        line.child(on.build(look)).child(icon_end(look, IconSize::Sm, remove.build(look)))
    };
    col().w_full().gap(gap).role("list").label("Sites").children(editor.sites.iter().map(line))
}

fn body(s: &App, look: &impl Within, editor: &State, layer: &mut Vec<El>) -> El {
    let (gap, close) = (px(look, "--iro-space-3"), px(look, "--iro-space-2"));
    let packs = s.hunt.packs.as_ref().map_or(&[][..], |packs| &packs.packs);
    let mut options = options(packs.iter());
    for (option, pack) in options.iter_mut().zip(packs) {
        if s.settings.hidden_packs.contains(&pack.id) {
            *option = option.clone().hint("Hidden");
        }
    }
    let now = editor.pack.as_ref().map_or("", |pack| pack.id.as_str());
    let pick =
        fields::select(s, "edited-pack", &options, now, switch).label("Pack").placeholder("New pack").width(280.0);
    let new = Button::new("New pack").key("new-pack").icon(&icons::PLUS).disabled(editor.pack.is_none());
    let new = new.on_press(|s: &mut App| switch(s, "")).build(look);
    let pick = row().w_full().gap(close).items_center().justify_between().child(pick.build(look, layer)).child(new);

    let field = |label: &str, hint: Option<&str>, control: El| {
        let hint = hint.map(|hint| note(look, hint));
        let field = Field::new(label).build(look, &[], |_, _| control).w_full();
        col().w_full().gap(px(look, "--iro-field-gap")).child(field).children(hint)
    };
    let name = TextField::new("pack-name", &editor.name).label("Name").disabled(editor.built_in());
    let name = name.on_edit(|s: &mut App| match &mut s.hunt.editor {
        Some(editor) => &mut editor.name,
        None => &mut s.hunt.topic,
    });
    let hint = editor.built_in().then_some("Built-in packs keep their name.");

    // The last pack that shows can't be hidden: Hunt's list would be empty.
    let others = packs.iter().any(|pack| pack.id != now && !s.settings.hidden_packs.contains(&pack.id));
    let shown = Switch::new(editor.shown).key("pack-shown").label("Show in the Pack list");
    let shown = if editor.shown && !others {
        shown
    } else {
        shown.on_toggle(|s: &mut App| with(s, |editor| editor.shown = !editor.shown))
    };
    let web = Switch::new(editor.web).key("pack-web").label("Any site (web search)");
    let web = web.on_toggle(|s: &mut App| with(s, |editor| editor.web = !editor.web));

    let typed = TextField::new("pack-site", &editor.typed).label("Add a site").placeholder("example.com");
    let typed = typed.on_edit(|s: &mut App| match &mut s.hunt.editor {
        Some(editor) => &mut editor.typed,
        None => &mut s.hunt.topic,
    });
    let typed = fields::on_enter(typed.build(look), |s| with(s, State::add_typed));
    let add = Button::new("Add").key("add-site").icon(&icons::PLUS).disabled(editor.typed.text.trim().is_empty());
    let add = add.on_press(|s: &mut App, tx: &mut Tx| {
        with(s, State::add_typed);
        // The button is off without a text, and would hand the focus to the next one: Cancel.
        tx.focus("pack-site", tx.by_keys());
    });

    col()
        .w_full()
        .gap(gap)
        .child(pick)
        .child(field("Name", hint, name.build(look).w_full()))
        .child(shown.build(look))
        .child(web.build(look))
        .child(field("Sites", None, sites(look, editor)))
        .child(field("Add a site", None, fields::with_button(look, typed, add, None)))
}

// ── Public API ────────────────────────────
/// Opens the dialog on the picked pack.
pub fn open(s: &mut App) {
    let id = super::setup(s).map(|setup| setup.pack.id.clone()).unwrap_or_default();
    switch(s, &id);
}

/// Draws the dialog while it's open.
pub fn view(s: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(editor) = &s.hunt.editor else { return };
    // What its lists open is over the dialog.
    let mut over = Vec::new();
    let error = editor
        .error
        .as_ref()
        .map(|why| Notice::new(BannerTone::Danger, format!("Couldn't save the pack: {why}")).build(look));
    let own = editor.pack.is_some() && !editor.built_in();
    Dialog::new("packs", true)
        .title(if editor.pack.is_some() { "Edit pack" } else { "New pack" })
        .body(|c| {
            dialog_body(
                s,
                col().w_full().gap(px(c, "--iro-space-3")).children(error).child(body(s, c, editor, &mut over)),
            )
        })
        .footer(|c| {
            let delete = Button::new("Delete").key("delete-pack").variant(Variant::Danger).icon(&icons::TRASH);
            let delete = delete.on_press(|s: &mut App| with(s, |editor| editor.deleting = true));
            let cancel = Button::new("Cancel").key("cancel-pack").on_press(close);
            let keep =
                Button::new("Save").key("save-pack").variant(Variant::Primary).loading(editor.saving).on_press(save);
            let line = row().w_full().gap(px(c, "--iro-space-2")).items_center();
            line.child(row().grow(1.0).children(own.then(|| delete.build(c))))
                .child(cancel.build(c))
                .child(keep.build(c))
        })
        .on_close(close)
        .build(look, layer);
    layer.extend(over);
    if editor.deleting {
        let name = editor.pack.as_ref().map_or("this pack", |pack| pack.name.as_str());
        let question = Confirm {
            key: "delete-pack-sure",
            title: format!("Delete {name}?"),
            description: "Its file is deleted. This can't be undone.".into(),
            confirm: "Delete",
            variant: Variant::Danger,
            busy: false,
        };
        question.build(look, layer, |s: &mut App| with(s, |editor| editor.deleting = false), delete);
    }
}

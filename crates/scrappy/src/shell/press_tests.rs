//! Presses everything the scenes show, and everything that shows after. Rune takes a handler for any state and only
//! notices one for the wrong state when it runs: it ends the app. On made-up data nothing here reaches a file, the network
//! or a program: all of that goes through the backend, which isn't there, and links and pickers only wait in the runtime.

// ── Imports ───────────────────────────────
use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

use iro_ui::rune::{ElementInfo, Env, Key, KeyEvent, Runtime};

use crate::app::{self, App, Scene};
use crate::{fake, shell};

// ── Constants ─────────────────────────────
const SIZE: (f32, f32) = (1200.0, 780.0);
/// How far from a scene it goes: a menu of a row, its entry, the question that asks, its answer.
const DEEP: usize = 4;

// ── Types ─────────────────────────────────
/// What's done to a control, by its path.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Step {
    Press(String),
    /// A right click.
    Menu(String),
    /// Text and Enter in a field, or an arrow on a slider.
    Change(String),
}

// ── Private helpers ───────────────────────
/// `step` as one of its kind: rows of a list that differ by a number have the same handlers.
fn kind(step: &Step) -> Step {
    let same = |path: &String| {
        // `#3` is a place, `clip_03` a key.
        let part = |part: &str| if part.starts_with('#') { part.into() } else { part.replace(char::is_numeric, "") };
        path.split('/').map(part).collect::<Vec<String>>().join("/")
    };
    match step {
        Step::Press(path) => Step::Press(same(path)),
        Step::Menu(path) => Step::Menu(same(path)),
        Step::Change(path) => Step::Change(same(path)),
    }
}

fn turn(rt: &mut Runtime<App>, now: &mut f64) {
    for _ in 0..2 {
        *now += 0.5;
        rt.update(|s, tx| _ = app::poll(s, *now, tx));
        rt.frame(0.5);
    }
}

/// The controls that can be used now, those of an open list or menu included.
fn controls(rt: &Runtime<App>) -> Vec<ElementInfo> {
    let seen = |e: &ElementInfo| {
        let [x, y, w, h] = e.rect;
        w > 0.0 && h > 0.0 && x + w > 0.0 && y + h > 0.0 && x < SIZE.0 && y < SIZE.1
    };
    let entry = |e: &ElementInfo| matches!(e.role, "option" | "menuitem" | "menuitemcheckbox" | "menuitemradio");
    let usable = |e: &ElementInfo| (e.focusable || entry(e)) && !e.disabled && !e.exiting && !e.inert && seen(e);
    rt.elements().into_iter().filter(usable).collect()
}

fn steps(control: &ElementInfo) -> Vec<Step> {
    let path = &control.path;
    let mut steps = vec![Step::Press(path.clone()), Step::Menu(path.clone())];
    if matches!(control.role, "textbox" | "searchbox" | "combobox" | "spinbutton" | "slider") {
        steps.push(Step::Change(path.clone()));
    }
    steps
}

fn take(rt: &mut Runtime<App>, step: &Step) {
    match step {
        Step::Press(path) => _ = rt.try_click(path),
        Step::Menu(path) => {
            let Some(control) = rt.elements().into_iter().find(|e| e.path == *path) else { return };
            let [x, y, w, h] = control.rect;
            rt.secondary_down(x + w / 2.0, y + h / 2.0);
            rt.secondary_up(x + w / 2.0, y + h / 2.0);
        }
        Step::Change(path) => {
            _ = rt.try_click(path);
            rt.frame(0.1);
            for key in [Key::Text("7".into()), Key::Right, Key::Enter] {
                rt.key(KeyEvent::from(key));
                rt.frame(0.1);
            }
        }
    }
}

/// The scene after `taken`, and what can be done next.
fn after((_, scene): &Scene, taken: &[Step]) -> Vec<Step> {
    let mut s = fake::app();
    scene(&mut s);
    let mut rt = Runtime::new(s, shell::view, SIZE, Env::new(false, 1.0));
    let mut now = 1.0;
    rt.frame(0.0);
    for step in taken {
        take(&mut rt, step);
        turn(&mut rt, &mut now);
    }
    controls(&rt).iter().flat_map(steps).collect()
}

#[test]
fn everything_takes_a_press_a_right_click_and_typing() {
    let (seen, broken) = (Mutex::new(HashSet::new()), Mutex::new(Vec::new()));
    // Half the PC: it runs beside other checks.
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().div_ceil(2));
    let mut round: Vec<(&Scene, Vec<Step>)> = fake::SCENES.iter().map(|scene| (scene, Vec::new())).collect();
    while !round.is_empty() {
        let (left, next) = (Mutex::new(round.into_iter()), Mutex::new(Vec::new()));
        let work = || {
            loop {
                let Some((scene, taken)) = left.lock().unwrap().next() else { return };
                let Ok(steps) = catch_unwind(AssertUnwindSafe(|| after(scene, &taken))) else {
                    broken.lock().unwrap().push(format!("{}: {taken:?}", scene.0));
                    continue;
                };
                // What many scenes have is done in one.
                let new =
                    steps.into_iter().filter(|step| taken.len() < DEEP && seen.lock().unwrap().insert(kind(step)));
                let new: Vec<_> = new.map(|step| (scene, taken.iter().cloned().chain([step]).collect())).collect();
                next.lock().unwrap().extend(new);
            }
        };
        std::thread::scope(|scope| (0..threads).for_each(|_| _ = scope.spawn(work)));
        round = next.into_inner().unwrap();
    }
    let (seen, broken) = (seen.into_inner().unwrap(), broken.into_inner().unwrap());
    let count = |wanted: fn(&Step) -> bool| seen.iter().filter(|step| wanted(step)).count();
    let entries = count(|step| matches!(step, Step::Press(path) if path.contains("menu") || path.contains("option")));
    let (presses, changes) = (count(|s| matches!(s, Step::Press(_))), count(|s| matches!(s, Step::Change(_))));
    println!("{presses} presses, {entries} of them in menus and lists, {changes} fields changed");
    assert!(presses > 450 && entries > 50 && changes > 30, "too few: {presses}, {entries}, {changes}");
    assert!(broken.is_empty(), "{broken:#?}");
}

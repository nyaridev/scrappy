//! Reports: how far each running job is, and who waits for its end. A part of the window that starts a job says what to do
//! when it ends; anyone may look up its progress.

// ── Imports ───────────────────────────────
use std::collections::{HashMap, HashSet, VecDeque};

use iro_ui::rune::Tx;
use scrappy_core::jobs::{JobEvent, JobId, JobProgress, JobResult};

use crate::app::App;
use crate::{downloads, home};

// ── Constants ─────────────────────────────
/// Jobs that ended lately are kept, for one that ends before its id reached the window.
const KEPT: usize = 256;

// ── Types ─────────────────────────────────
type Then = Box<dyn FnOnce(&mut App, &JobResult, &mut Tx)>;

#[derive(Default)]
pub struct State {
    progress: HashMap<JobId, JobProgress>,
    ended: VecDeque<(JobId, JobResult)>,
    waiting: HashMap<JobId, Then>,
    /// Asked to stop, and still winding down.
    stopping: HashSet<JobId>,
}

// ── Public API ────────────────────────────
impl State {
    /// How far a job is; `None` before its first report and after its end.
    pub fn of(&self, id: JobId) -> Option<&JobProgress> {
        self.progress.get(&id)
    }

    /// Whether it was asked to stop and hasn't ended.
    pub fn stopping(&self, id: JobId) -> bool {
        self.stopping.contains(&id)
    }

    /// Made-up progress, for a scene.
    #[cfg(any(test, debug_assertions))]
    pub fn pretend(&mut self, progress: JobProgress) {
        self.progress.insert(progress.id, progress);
    }
}

/// Asks job `id` to stop.
pub fn stop(s: &mut App, id: JobId) {
    if s.reports.stopping.insert(id) {
        s.backend.run(
            move |services| services.jobs.cancel(id),
            move |s, found, _| {
                // It had ended already.
                if !found {
                    s.reports.stopping.remove(&id);
                }
            },
        );
    }
}

/// Runs `then` once job `id` ends, at once if it already has.
pub fn when_done(s: &mut App, id: JobId, tx: &mut Tx, then: impl FnOnce(&mut App, &JobResult, &mut Tx) + 'static) {
    let ended = s.reports.ended.iter().find(|(ended, _)| *ended == id).map(|(_, result)| result.clone());
    match ended {
        Some(result) => then(s, &result, tx),
        None => _ = s.reports.waiting.insert(id, Box::new(then)),
    }
}

/// Takes in what the jobs reported.
pub fn take(s: &mut App, events: Vec<JobEvent>, tx: &mut Tx) {
    for event in events {
        match event {
            JobEvent::Progress(progress) => {
                downloads::progressed(s, &progress);
                s.reports.progress.insert(progress.id, progress);
            }
            JobEvent::Finished(finished) => {
                let (id, result) = (finished.id, finished.result);
                s.reports.progress.remove(&id);
                s.reports.stopping.remove(&id);
                if let Some(then) = s.reports.waiting.remove(&id) {
                    then(s, &result, tx);
                }
                downloads::ended(s, id, &result);
                home::changed(s);
                s.reports.ended.push_back((id, result));
                if s.reports.ended.len() > KEPT {
                    s.reports.ended.pop_front();
                }
            }
        }
    }
}

//! The work of the app that a reload of the page loses
//! ([`crate::extension::Host::unfinished`]).  Web only.
//!
//! Most work has a field of [`StemApp`] that is set while it runs.  A task
//! with no such field holds a [`Work`] until its end.  So nothing here
//! says "busy" after an end, a failure or a stop, which would hold back an
//! extension for ever.

use crate::StemApp;
use eframe::egui;
use std::cell::RefCell;
use std::rc::Rc;

/// A kind of work that a reload of the page loses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfinished {
    /// "Listen…" records, or starts to.  A reload ends the recording.
    Capture,
    /// A song opens: chosen files, a stored song or a recording.
    Opening,
    /// A song separates into stems.
    Separation,
    /// The stems of a separation go to browser storage, and the app makes
    /// their overviews.
    StoringStems,
    /// The Save menu makes a file.
    Save,
    ClassicDrums,
    /// The app downloads and loads a model, or loads one from a file that
    /// the person chose.
    NewModel,
    /// A kept song gets a new name.
    Rename,
}

impl Unfinished {
    const ALL: [Self; 8] = [
        Self::Capture,
        Self::Opening,
        Self::Separation,
        Self::StoringStems,
        Self::Save,
        Self::ClassicDrums,
        Self::NewModel,
        Self::Rename,
    ];
}

/// The kinds of the tasks that run now and have no field in [`StemApp`],
/// one entry for each task.
#[derive(Clone, Default)]
pub(crate) struct Tasks(Rc<Running>);

#[derive(Default)]
struct Running {
    kinds: RefCell<Vec<Unfinished>>,
    ctx: RefCell<Option<egui::Context>>,
}

/// Work of one task, which ends when the task drops it.
#[must_use]
pub(crate) struct Work {
    kind: Unfinished,
    tasks: Tasks,
}

impl Tasks {
    /// `ctx` of the page gets a repaint at each end of work.  Each frame
    /// calls it, and the first call counts.
    pub(crate) fn repaint_with(&self, ctx: &egui::Context) {
        self.0.ctx.borrow_mut().get_or_insert_with(|| ctx.clone());
    }

    /// Work of `kind`, which runs until the caller drops it.
    pub(crate) fn start(&self, kind: Unfinished) -> Work {
        self.0.kinds.borrow_mut().push(kind);
        Work {
            kind,
            tasks: self.clone(),
        }
    }

    fn run(&self, kind: Unfinished) -> bool {
        self.0.kinds.borrow().contains(&kind)
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let mut kinds = self.tasks.0.kinds.borrow_mut();
        if let Some(at) = kinds.iter().position(|kind| *kind == self.kind) {
            kinds.swap_remove(at);
        }
        if let Some(ctx) = &*self.tasks.0.ctx.borrow() {
            ctx.request_repaint();
        }
    }
}

impl StemApp {
    /// Each kind of work that runs now, one time, in the order of
    /// [`Unfinished`].  A reset stops all work and reloads the page, or
    /// waits for the person to do so.  So nothing counts after its start.
    pub(crate) fn unfinished(&self) -> Vec<Unfinished> {
        if self.reset_started() {
            return Vec::new();
        }
        Unfinished::ALL
            .into_iter()
            .filter(|kind| self.tasks.run(*kind) || self.field_says(*kind))
            .collect()
    }

    /// Whether a field says that work of `kind` runs.
    fn field_says(&self, kind: Unfinished) -> bool {
        match kind {
            Unfinished::Capture => self.listen.capture_source().is_some(),
            // The song of a capture that plays while it grows opens some
            // time after the stop, once its stems are there.
            Unfinished::Opening => {
                self.opening.is_some() || self.capture_link().is_some_and(|link| link.stopped())
            }
            Unfinished::Separation => self.separating.is_some(),
            Unfinished::Save => self.saving.is_some() || self.encodes.has_saves(),
            Unfinished::ClassicDrums => self.classic_request.is_some(),
            // A worker that stopped gives no answer.
            Unfinished::NewModel => self
                .separator
                .as_ref()
                .is_some_and(|sep| sep.new_model && sep.stopped.is_none()),
            Unfinished::StoringStems | Unfinished::Rename => false,
        }
    }
}

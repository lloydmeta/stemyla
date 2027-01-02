//! The encodes of an extension ([`crate::extension::Host::encode`]): one
//! lane of the shown song into a file of the folder `encodes/` of browser
//! storage.  Web only.
//!
//! It also owns the encode workers of the page, which the Save menu uses too
//! ([`crate::encode_worker`]).
//!
//! The page writes the 16-bit WAV of the lane as a save file, in a task loop
//! ([`crate::save_task`]).  Then an encode worker encodes it, as it does for
//! the Save menu.  The encodes start in the order of the calls, two at once
//! where the browser has a fine main pointer ([`crate::encode_turns`]).  The
//! second one runs in the helper, a worker that ends after the last encode.
//! Each encode has its own task.  It goes on from the ends of reads and
//! writes and from the replies of its worker, never from a frame.  So a
//! hidden tab encodes too.  An encode can run beside a separation.
//!
//! The first worker starts when a song shows ([`Encodes::prepare`]).  So its
//! script is in memory before the first save, which needs no network for it.
//! The write worker is another matter: it loads at the first write (TD-134).
//! The encode worker stays, but an MP3 leaves its memory in it (TD-59).
//! So after an MP3, a new worker takes its place, once nothing encodes or
//! waits.  The old one ends when the new one listens, never before.  If the
//! new one does not start, the page tries again after the next encode.  A
//! worker that ended by itself has no successor until the next encode.
//!
//! An order holds its lane until the WAV is written, and guards its session
//! until the encode ends.  So the encode goes on when another song opens, and
//! no removal takes the files that it reads.  It holds no other lane of the
//! song.  So for a song in memory, an order keeps the samples of one lane at
//! most, until its WAV is written (MEM-4).  Such an order runs alone.
//! So does an MP3, since its encoder holds about 3.5 times the file in
//! WebAssembly memory (TD-59).

use crate::encode_turns::{Place, Turns, most_at_once};
use crate::encode_worker::{EncodeWorker, Encoder, Save, SaveEvent, SaveEvents};
use crate::export::{ExportJob, Finish, StoredWav};
use crate::extension::{Answer, LaneFormat, answer};
use crate::lane_store::{LaneStore, OpfsStore, WakingStore};
use crate::lanes::LaneAudio;
use crate::{SAVE_BUDGET, SaveSource, save_task, store};
use eframe::egui;
use std::cell::RefCell;
use std::future::Future;
use std::rc::{Rc, Weak};
use stem_protocol::encode::{ENCODES, Encode, EncodeRequest};

/// One encode that waits or runs.
pub(crate) struct Order {
    /// The lane to encode.
    pub source: SaveSource,
    /// Keeps the files of the lane in browser storage.
    pub _guard: Option<store::OpenGuard>,
    pub format: LaneFormat,
    /// The file name in the folder `encodes/`.
    pub name: String,
}

/// The orders of the page, and its encode workers.
struct Queue {
    turns: Turns<(Order, Answer<String>)>,
    first: Option<EncodeWorker>,
    /// Takes the place of `first` once it listens.
    next: Option<EncodeWorker>,
    /// The worker of the second encode at once.
    helper: Option<EncodeWorker>,
    /// [`Encodes::prepare`] ran.
    prepared: bool,
    /// A reset ended the workers: no other one starts.
    ended: bool,
    events: Rc<SaveEvents>,
    /// The script of the workers.
    url: String,
    /// The most encodes at once, in a test.  Else the browser decides.
    most: Option<usize>,
}

impl Queue {
    fn most(&self) -> usize {
        if self.ended {
            return 1;
        }
        self.most.unwrap_or_else(|| most_at_once(fine_pointer()))
    }
}

/// Whether the main pointer is fine.  `None` if the browser cannot tell.
fn fine_pointer() -> Option<bool> {
    let query = web_sys::window()?.match_media("(pointer: fine)");
    Some(query.ok()??.matches())
}

/// The encodes of the page.
pub(crate) struct Encodes(Rc<RefCell<Queue>>);

impl Default for Encodes {
    fn default() -> Self {
        Self(Rc::new(RefCell::new(Queue {
            turns: Turns::default(),
            first: None,
            next: None,
            helper: None,
            prepared: false,
            ended: false,
            events: Rc::default(),
            url: crate::reset::ENCODER_LOADER.into(),
            most: None,
        })))
    }
}

impl Drop for Encodes {
    /// An order that runs holds the queue, and it ends with its worker.
    fn drop(&mut self) {
        self.end();
    }
}

impl Encodes {
    /// Starts the first worker, at the first call only.  The page calls it
    /// while a song shows.  `ctx` gets a repaint for each [`SaveEvent`].
    pub(crate) fn prepare(&self, ctx: &egui::Context) {
        let mut queue = self.0.borrow_mut();
        if queue.prepared || queue.ended {
            return;
        }
        queue.prepared = true;
        queue.events.repaint_with(ctx);
        if let Err(why) = first_worker(&mut queue, &self.0) {
            log::warn!("encoder: no worker: {why}");
        }
    }

    /// Whether the page can encode: until a reset.
    pub(crate) fn can_encode(&self) -> bool {
        !self.0.borrow().ended
    }

    /// Posts `request`, the encode of a save of the Save menu.  `Err` if no
    /// worker can take it.  Its end is a [`SaveEvent`].
    pub(crate) fn save(&self, request: &EncodeRequest, save: Save) -> Result<(), String> {
        let worker = first_worker(&mut self.0.borrow_mut(), &self.0)?;
        worker.save(request, save);
        Ok(())
    }

    /// Whether a save of the Save menu waits for its answer.
    pub(crate) fn has_saves(&self) -> bool {
        let queue = self.0.borrow();
        let has = |worker: &EncodeWorker| worker.encoder().has_saves();
        queue.first.as_ref().is_some_and(has)
    }

    /// The ends of the saves since the last call.
    pub(crate) fn take_events(&self) -> Vec<SaveEvent> {
        self.0.borrow().events.take()
    }

    /// Runs `order` once its turn comes: the path of the file.
    pub(crate) fn push(
        &self,
        order: Order,
    ) -> impl Future<Output = Result<String, String>> + 'static + use<> {
        let (given, result) = answer();
        let in_memory = |audio: &LaneAudio| audio.samples().is_some();
        let alone = order.source.audio.iter().any(in_memory)
            || matches!(order.format, LaneFormat::Mp3 { .. });
        let name = order.name.clone();
        let mut queue = self.0.borrow_mut();
        queue.turns.push((order, given), &name, alone);
        drop(queue);
        go_on(&self.0);
        result
    }

    /// Ends the workers and their encodes, for a reset: `store::close` then
    /// does not wait for them, and no other worker starts.
    pub(crate) fn end(&self) {
        let mut queue = self.0.borrow_mut();
        queue.ended = true;
        queue.turns.helper_ended();
        // Dropped after the borrow ends.
        let workers = (queue.first.take(), queue.next.take(), queue.helper.take());
        drop(queue);
        drop(workers);
    }

    /// Runs `most` encodes at once.
    #[cfg(test)]
    pub(crate) fn set_most_for_test(&self, most: usize) {
        self.0.borrow_mut().most = Some(most);
    }

    /// The workers that start from now on have their script at `url`.
    #[cfg(test)]
    pub(crate) fn set_url_for_test(&self, url: &str) {
        self.0.borrow_mut().url = url.into();
    }

    /// Whether the first worker is there, and did not stop.
    #[cfg(test)]
    pub(crate) fn first_runs_for_test(&self) -> bool {
        let queue = self.0.borrow();
        let runs = |worker: &EncodeWorker| !worker.encoder().is_stopped();
        queue.first.as_ref().is_some_and(runs)
    }

    /// Waits until the first worker listens, or 10 s.
    #[cfg(test)]
    pub(crate) async fn first_listens_for_test(&self) {
        let listens = |worker: &EncodeWorker| worker.encoder().is_alive();
        for _ in 0..500 {
            if self.0.borrow().first.as_ref().is_some_and(listens) {
                return;
            }
            crate::separation_tests::sleep(20).await;
        }
    }

    /// The first worker, the one that takes its place, and the helper, while
    /// they are there.
    #[cfg(test)]
    pub(crate) fn workers_for_test(&self) -> [Option<web_sys::Worker>; 3] {
        let queue = self.0.borrow();
        [&queue.first, &queue.next, &queue.helper]
            .map(|worker| Some(worker.as_ref()?.encoder().worker().clone()))
    }
}

/// The worker of the next encode in the first place.  It starts one if there
/// is none, or if the last one ended.
fn first_worker(q: &mut Queue, queue: &Rc<RefCell<Queue>>) -> Result<Rc<Encoder>, String> {
    let stopped = |worker: &EncodeWorker| worker.encoder().is_stopped();
    if q.first.as_ref().is_none_or(stopped) {
        q.first = q.next.take().filter(|next| !stopped(next));
    }
    if let Some(first) = &q.first {
        return Ok(Rc::clone(first.encoder()));
    }
    if q.ended {
        return Err("The encoding worker is not running.".into());
    }
    let first = start_worker(q, queue)?;
    let encoder = Rc::clone(first.encoder());
    q.first = Some(first);
    Ok(encoder)
}

/// Starts a worker of `queue`.  Its handlers go on in a task of their own,
/// since [`go_on`] can drop the worker.
fn start_worker(q: &Queue, queue: &Rc<RefCell<Queue>>) -> Result<EncodeWorker, String> {
    let queue = Rc::downgrade(queue);
    EncodeWorker::start(&q.url, Rc::clone(&q.events), move || {
        let queue = Weak::clone(&queue);
        wasm_bindgen_futures::spawn_local(async move {
            if let Some(queue) = queue.upgrade() {
                go_on(&queue);
            }
        });
    })
}

/// Starts each encode whose turn it is.  Then starts or ends the workers, as
/// the orders need them.  Call it after each change of the queue or of a
/// worker.
fn go_on(queue: &Rc<RefCell<Queue>>) {
    let mut q = queue.borrow_mut();
    if let Some(helper) = q.helper.as_ref().map(|h| Rc::clone(h.encoder())) {
        if helper.is_stopped() {
            q.turns.helper_ended();
        } else if helper.is_alive() {
            q.turns.helper_listens();
        }
    }
    let most = q.most();
    while let Some((place, (order, given))) = q.turns.start(most) {
        let worker = match (place, &q.helper) {
            (Place::Helper, Some(helper)) => Ok(Rc::clone(helper.encoder())),
            _ => first_worker(&mut q, queue),
        };
        let queue = Rc::clone(queue);
        wasm_bindgen_futures::spawn_local(async move {
            let result = match worker {
                Ok(worker) => encode(order, &worker).await,
                Err(why) => Err(why),
            };
            given.give(result);
            queue.borrow_mut().turns.ended(place);
            go_on(&queue);
        });
    }
    if q.turns.wants_helper(most) {
        match start_worker(&q, queue) {
            Ok(helper) => q.helper = Some(helper),
            Err(why) => {
                log::warn!("encoder: no second worker: {why}");
                q.turns.helper_ended();
            }
        }
    }
    if q.turns.frees_helper() {
        q.helper = None;
    }
    replace_first(&mut q, queue);
}

/// Puts a new worker in the place of the first one after an MP3.  While
/// something encodes or waits, the first one stays.  It also stays if the new
/// one does not start, so the next save works with no network.
fn replace_first(q: &mut Queue, queue: &Rc<RefCell<Queue>>) {
    if q.next.as_ref().is_some_and(|n| n.encoder().is_stopped()) {
        q.next = None;
    }
    let Some(first) = q.first.as_ref().map(|first| Rc::clone(first.encoder())) else {
        return;
    };
    if first.is_stopped() || first.has_saves() || !q.turns.is_idle() {
        return;
    }
    if let Some(next) = q.next.take_if(|next| next.encoder().is_alive()) {
        q.first = Some(next);
    } else if q.next.is_none() && first.take_wants_new() {
        match start_worker(q, queue) {
            Ok(next) => q.next = Some(next),
            Err(why) => log::warn!("encoder: no new worker after an MP3: {why}"),
        }
    }
}

/// Encodes one lane in `worker`: the path of its file.  A failure of the worker
/// removes the file.  An earlier failure leaves an older file with that name.
async fn encode(order: Order, worker: &Encoder) -> Result<String, String> {
    let Order {
        source,
        _guard,
        format,
        name,
    } = order;
    worker.check()?;
    store::make_folder(ENCODES).await?;
    let wav = format!("{}.wav", store::new_save_path());
    let (frames, rate) = (source.frames, source.rate);
    write_wav(&source, &wav).await?;
    // The worker reads the WAV, so the samples of the lane can go (MEM-4).
    drop(source);
    let out = format!("{}/{}", ENCODES, name);
    let source = Encode::Stored {
        wav: wav.clone(),
        frames,
        out: out.clone(),
        rate,
    };
    let name = Some(name);
    let request = match format {
        LaneFormat::Flac => EncodeRequest::Flac { name, source },
        LaneFormat::Aac => EncodeRequest::Aac { name, source },
        LaneFormat::Mp3 { kbps } => EncodeRequest::Mp3 { name, kbps, source },
    };
    match worker.encode(&request, &out).await {
        Ok(()) => Ok(out),
        Err(why) => {
            // A worker that stopped removed neither of them.
            store::remove_files_retrying(vec![wav, out]).await;
            Err(why)
        }
    }
}

/// Writes the 16-bit WAV of `source` to the save file at `path`, in a task
/// loop of its own.  A failed write leaves no file.
async fn write_wav(source: &SaveSource, path: &str) -> Result<(), String> {
    let signal = Rc::new(save_task::Signal::default());
    let notify = Rc::clone(&signal);
    let sink = StoredWav::new(
        path.into(),
        source.frames,
        source.rate,
        Rc::new(move || notify.notify()),
    );
    let reads: Rc<dyn LaneStore> = Rc::new(WakingStore::new(
        Rc::new(OpfsStore::new(None)),
        Rc::clone(&signal),
        Rc::new(save_task::page_now),
    ));
    let job = ExportJob::new(source.pcm(&reads), sink).stopping_at_a_failure();
    let job = Rc::new(RefCell::new(job));
    // The drop of the job ends the task, which `stop` wakes for that.
    let _stop = save_task::Stop(Rc::clone(&signal));
    let (given, written) = answer();
    let given = RefCell::new(Some(given));
    let weak = Rc::downgrade(&job);
    save_task::spawn(Rc::downgrade(&job), signal, SAVE_BUDGET, move || {
        let Some(job) = weak.upgrade() else {
            return;
        };
        let mut job = job.borrow_mut();
        let result = match job.failed() {
            Some(why) => Err(format!("a read of browser storage failed: {why}")),
            None => match job.sink_mut().finish() {
                Finish::Pending => return,
                Finish::Failed(why) => Err(why),
                Finish::Done => {
                    job.sink_mut().take();
                    Ok(())
                }
            },
        };
        if let Some(given) = given.borrow_mut().take() {
            given.give(result);
        }
    });
    let written = written.await;
    drop(job);
    written
}

//! The encodes of an extension ([`crate::extension::Host::encode`]): one
//! lane of the shown song into a file of the folder `encodes/` of browser
//! storage.  Web only.
//!
//! The page writes the 16-bit WAV of the lane as a save file, in a task loop
//! ([`crate::save_task`]).  Then the stem worker encodes it, as it does for
//! the Save menu.  The encodes start in the order of the calls, two at once
//! where the browser has a fine main pointer ([`crate::encode_turns`]).  The
//! second one runs in a worker of its own, which ends after the last encode.
//! Each encode has its own task.  It goes on from the ends of reads and
//! writes and from the replies of its worker, never from a frame.  So a
//! hidden tab encodes too.
//!
//! An encode can run beside a separation, or beside a save of the Save menu,
//! which stays in the stem worker.
//!
//! An order holds its lane until the WAV is written, and guards its session
//! until the encode ends.  So the encode goes on when another song opens, and
//! no removal takes the files that it reads.  It holds no other lane of the
//! song.  So for a song in memory, an order keeps the samples of one lane at
//! most, until its WAV is written (MEM-4).  Such an order runs alone.
//! So does an MP3, since its encoder holds about 3.5 times the file in
//! WebAssembly memory (TD-59).

use crate::encode_turns::{Place, Turns, most_at_once};
use crate::export::{ExportJob, Finish, StoredWav};
use crate::extension::{Answer, LaneFormat, answer};
use crate::lane_store::{LaneStore, OpfsStore, WakingStore};
use crate::lanes::LaneAudio;
use crate::separator::{EncodeWorker, Encoder, WORKER_URL};
use crate::{SAVE_BUDGET, SaveSource, save_task, store};
use std::cell::RefCell;
use std::future::Future;
use std::rc::{Rc, Weak};
use stem_protocol::{Encode, Request};

/// One encode that waits or runs.
pub(crate) struct Order {
    /// The lane to encode.
    pub source: SaveSource,
    /// Keeps the files of the lane in browser storage.
    pub _guard: Option<store::OpenGuard>,
    pub format: LaneFormat,
    /// The file name in the folder `encodes/`.
    pub name: String,
    /// The stem worker.
    pub worker: Rc<Encoder>,
}

/// The orders of the page, and the worker of the second encode at once.
struct Queue {
    turns: Turns<(Order, Answer<String>)>,
    helper: Option<EncodeWorker>,
    /// The script of the helper.
    url: String,
    /// The most encodes at once, in a test.  Else the browser decides.
    most: Option<usize>,
}

impl Queue {
    fn most(&self) -> usize {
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
            helper: None,
            url: WORKER_URL.into(),
            most: None,
        })))
    }
}

impl Encodes {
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

    /// Ends the helper and its encode before a reset, so `store::close`
    /// does not wait for them.
    pub(crate) fn stop_helper(&self) {
        let mut queue = self.0.borrow_mut();
        queue.turns.helper_ended();
        queue.helper = None;
    }

    /// Runs `most` encodes at once, with the helper script at `url`.
    #[cfg(test)]
    pub(crate) fn set_for_test(&self, most: usize, url: &str) {
        let mut queue = self.0.borrow_mut();
        queue.most = Some(most);
        queue.url = url.into();
    }

    /// The helper, while it is there.
    #[cfg(test)]
    pub(crate) fn helper_for_test(&self) -> Option<web_sys::Worker> {
        let queue = self.0.borrow();
        queue.helper.as_ref().map(|h| h.encoder().worker().clone())
    }
}

/// Starts each encode whose turn it is.  Then starts or ends the helper, as
/// the orders need it.  Call it after each change of the queue.
fn go_on(queue: &Rc<RefCell<Queue>>) {
    let mut q = queue.borrow_mut();
    let most = q.most();
    while let Some((place, (order, given))) = q.turns.start(most) {
        let worker = match (place, &q.helper) {
            (Place::Helper, Some(helper)) => helper.encoder(),
            _ => Rc::clone(&order.worker),
        };
        let queue = Rc::clone(queue);
        wasm_bindgen_futures::spawn_local(async move {
            given.give(encode(order, &worker).await);
            queue.borrow_mut().turns.ended(place);
            go_on(&queue);
        });
    }
    if q.turns.wants_helper(most) {
        match start_helper(&q.url, Rc::downgrade(queue)) {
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
}

/// Starts the helper of `queue`.  Its handlers go on in a task of their own,
/// since [`go_on`] can drop the helper.
fn start_helper(url: &str, queue: Weak<RefCell<Queue>>) -> Result<EncodeWorker, String> {
    let after = |change: fn(&mut Turns<(Order, Answer<String>)>)| {
        let queue = Weak::clone(&queue);
        move || {
            if let Some(queue) = queue.upgrade() {
                change(&mut queue.borrow_mut().turns);
                wasm_bindgen_futures::spawn_local(async move { go_on(&queue) });
            }
        }
    };
    EncodeWorker::start(
        url,
        after(Turns::helper_listens),
        after(Turns::helper_ended),
    )
}

/// Encodes one lane in `worker`: the path of its file.  A failure of the worker
/// removes the file.  An earlier failure leaves an older file with that name.
async fn encode(order: Order, worker: &Encoder) -> Result<String, String> {
    let Order {
        source,
        _guard,
        format,
        name,
        worker: _,
    } = order;
    worker.check()?;
    store::make_folder(stem_protocol::ENCODES).await?;
    let wav = format!("{}.wav", store::new_save_path());
    let (frames, rate) = (source.frames, source.rate);
    write_wav(&source, &wav).await?;
    // The worker reads the WAV, so the samples of the lane can go (MEM-4).
    drop(source);
    let out = format!("{}/{}", stem_protocol::ENCODES, name);
    let source = Encode::Stored {
        wav: wav.clone(),
        frames,
        out: out.clone(),
        rate,
    };
    let name = Some(name);
    let request = match format {
        LaneFormat::Flac => Request::Flac { name, source },
        LaneFormat::Aac => Request::Aac { name, source },
        LaneFormat::Mp3 { kbps } => Request::Mp3 { name, kbps, source },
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

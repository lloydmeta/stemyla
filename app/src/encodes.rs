//! The encodes of an extension ([`crate::extension::Host::encode`]): one
//! lane of the shown song into a file of the folder `encodes/` of browser
//! storage.  Web only.
//!
//! The page writes the 16-bit WAV of the lane as a save file, in a task loop
//! ([`crate::save_task`]).  Then the stem worker encodes it, as it does for
//! the Save menu.  One task runs the encodes one at a time, in the order of
//! the calls.  It goes on from the ends of reads and writes and from the
//! replies of the worker, never from a frame.  So a hidden tab encodes too.
//!
//! An order holds its lane until the WAV is written, and guards its session
//! until the encode ends.  So the encode goes on when another song opens, and
//! no removal takes the files that it reads.  It holds no other lane of the
//! song.  So for a song in memory, an order keeps the samples of one lane at
//! most, until its WAV is written (MEM-4).

use crate::export::{ExportJob, Finish, StoredWav};
use crate::extension::{Answer, LaneFormat, answer};
use crate::lane_store::{LaneStore, OpfsStore, WakingStore};
use crate::separator::Encoder;
use crate::{SAVE_BUDGET, SaveSource, save_task, store};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::rc::Rc;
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
    pub worker: Rc<Encoder>,
}

/// The orders of the page.  The first one runs.
#[derive(Default)]
struct Queue {
    waiting: VecDeque<(Order, Answer<String>)>,
    running: bool,
}

/// The encodes of the page.
#[derive(Default)]
pub(crate) struct Encodes(Rc<RefCell<Queue>>);

impl Encodes {
    /// Runs `order` after the orders before it: the path of the file.
    pub(crate) fn push(
        &self,
        order: Order,
    ) -> impl Future<Output = Result<String, String>> + 'static + use<> {
        let (given, result) = answer();
        let mut queue = self.0.borrow_mut();
        queue.waiting.push_back((order, given));
        if !queue.running {
            queue.running = true;
            wasm_bindgen_futures::spawn_local(run(Rc::clone(&self.0)));
        }
        result
    }
}

/// Runs each order of `queue`, until none waits.
async fn run(queue: Rc<RefCell<Queue>>) {
    loop {
        let next = {
            let mut queue = queue.borrow_mut();
            let next = queue.waiting.pop_front();
            queue.running = next.is_some();
            next
        };
        let Some((order, given)) = next else {
            return;
        };
        given.give(encode(order).await);
    }
}

/// Encodes one lane: the path of its file.  A failure of the stem worker
/// removes the file.  An earlier failure leaves an older file with that name.
async fn encode(order: Order) -> Result<String, String> {
    let Order {
        source,
        _guard,
        format,
        name,
        worker,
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

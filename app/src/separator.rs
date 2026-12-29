//! Six-stem separation (BS-RoFormer SW) in a Web Worker on WebGPU.  Web only.
//!
//! The worker is the `stem-worker` crate, built by Trunk next to the app.
//! It owns the model, so the 350 MB of weights never enter the UI thread's
//! memory when the model is chosen through the file picker.
//!
//! A separation takes one of two paths (M3 of
//! `plans/completed/stream-from-storage.md`).  On the storage path, the request
//! names the song's session and its mix file (M4), and the worker writes the
//! stems to the session's files.  Its `stored` replies carry no samples, and
//! `done` gives [`Event::StemsStored`].  On the memory path, the request
//! carries the mix as two transferred arrays.  The stems come back after each
//! chunk as transferred `Float32Array`s holding every stem's finished samples,
//! put together here (see [`crate::assemble`]).
//!
//! Page query parameters, for tests and slow machines: `chunk` (samples per
//! model call), `overlap` (1 halves the work), `max_elems` (largest
//! intermediate per GPU step, in f32s), `gpu=integrated` (ask for the
//! low-power GPU), `step_limit` (seconds one GPU step may take before the
//! run stops; default 5), `selftest` (once the model is loaded, compare
//! the GPU with the CPU reference files served under /selftest/ and log the
//! result; `selftest=stages` skips the full 13 s chunk, for slow software
//! GPUs), `bench` (time every matmul kernel on the model's shapes, or only
//! those listed, as in `bench=i64`; see `roformer_gpu::bench`),
//! `bench_rounds` (interleaved rounds per kernel and shape; default 3),
//! `profile=1` (GPU time per kernel from timestamp queries, logged after
//! the self-test's full chunk and after a separation) and `mm` (`auto` or
//! a kernel name from `roformer_gpu::TILES`, to compare kernels end to end)
//! and `attn` (`auto`, `split`, `fused`, `time` / `freq` for fused
//! attention on that axis only, or `vfused` for the vec4 fused kernel on
//! the time axis; by default each GPU's measured choice).  `checkreads=1`
//! makes the reader of a growing song log each lane of each block that it
//! fills, with the SHA-256 of its bytes, for `e2e capture-play`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use eframe::egui;
use stem_protocol::{
    Encode, Encoded, Malformed, Mix, ModelSource, Reply, Request, SegmentStem, Settings, kind,
};
use wasm_bindgen::prelude::*;
use web_sys::{MessageEvent, Worker, WorkerOptions, WorkerType};

use crate::assemble::Assembly;
use crate::extension::{Answer, answer};
use crate::listen::StemPreview;
use crate::listen::growing::JobSink;

/// Written by Trunk's loader shim (`data-loader-shim`, file hashing off).
/// The worker runs the network with the WGSL kernels of `roformer-gpu`.
pub(crate) const WORKER_URL: &str = crate::reset::WORKER_LOADER;

pub enum Event {
    ModelLoading,
    /// The reply to a model request.  `ok`: whether it succeeded; `loaded`
    /// and `stored`: what the worker holds afterwards.
    Model {
        ok: bool,
        loaded: bool,
        stored: bool,
        text: String,
    },
    /// `behind`: the chunk took longer than its step of audio.
    Progress {
        done: u32,
        total: u32,
        secs: f64,
        behind: bool,
    },
    Stem {
        name: String,
        left: Vec<f32>,
        right: Vec<f32>,
    },
    /// A storage-path separation ended: each stem's file holds the song's
    /// `len` frames.  `names` are the stems in the worker's order.
    StemsStored {
        names: Vec<String>,
        frames: usize,
        len: usize,
        secs: f64,
    },
    /// Browser storage failed: it could not hold the stems, or could not
    /// give the stored mix.  The separation stopped.
    Unstored(String),
    Done {
        secs: f64,
    },
    /// A request failed; `of` is its message type ("separate", "mp3", ...).
    Error {
        of: String,
        text: String,
    },
    /// Something for the status line, such as a wait for another tab.
    Status(String),
    /// The worker died or its script did not load; it never answers again.
    Stopped(String),
    Selftest {
        ok: bool,
        text: String,
    },
    Bench(String),
    Download {
        done: f64,
        total: f64,
    },
    /// The encoded file: its bytes, as the worker transferred them (the
    /// memory path), or its path in browser storage (the storage path).
    Mp3 {
        name: String,
        file: Encoded,
    },
    /// The encoded file: a `Blob`, as the worker sent it (the memory path),
    /// or its path in browser storage (the storage path).
    Flac {
        name: String,
        file: Encoded,
    },
    /// The encoded ALAC M4A: a `Blob`, as the worker sent it (the memory
    /// path), or its path in browser storage (the storage path).
    Alac {
        name: String,
        file: Encoded,
    },
    /// The encoded AAC M4A: a `Blob`, as the worker sent it (the memory
    /// path), or its path in browser storage (the storage path).
    Aac {
        name: String,
        file: Encoded,
    },
}

impl Event {
    /// The `type` of the request whose file this event carries: `mp3`,
    /// `flac`, `alac` or `aac`.  `None` for an event of no encode.
    pub fn encode_kind(&self) -> Option<&'static str> {
        match self {
            Event::Mp3 { .. } => Some(kind::MP3),
            Event::Flac { .. } => Some(kind::FLAC),
            Event::Alac { .. } => Some(kind::ALAC),
            Event::Aac { .. } => Some(kind::AAC),
            _ => None,
        }
    }
}

/// What the page needs to encode.  It has the worker, and the encodes that
/// the worker does not hear yet.  It also has the encode of an extension that
/// waits for its reply ([`crate::encodes`]).
pub(crate) struct Encoder {
    worker: Worker,
    /// The worker said `alive`: it hears what the page posts.
    alive: Cell<bool>,
    /// The worker ended.
    stopped: Cell<bool>,
    /// The encodes of the Save menu and of an extension, with their transfer
    /// lists, until the worker says `alive`.
    held: RefCell<Vec<(js_sys::Object, js_sys::Array)>>,
    waiting: RefCell<Option<Waiting>>,
}

/// An encode of an extension that the worker has not answered.
struct Waiting {
    /// The type of its request, and of its reply.
    kind: &'static str,
    out: String,
    /// The request, as posted.
    message: js_sys::Object,
    given: Answer<()>,
}

impl Encoder {
    fn new(worker: &Worker) -> Self {
        Self {
            worker: worker.clone(),
            alive: Cell::new(false),
            stopped: Cell::new(false),
            held: RefCell::default(),
            waiting: RefCell::default(),
        }
    }

    #[cfg(test)]
    pub(crate) fn worker(&self) -> &Worker {
        &self.worker
    }

    /// `Err` once the worker ended.
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.stopped.get() {
            Err("The encoding worker is not running.".into())
        } else {
            Ok(())
        }
    }

    /// Posts `request`, a stored encode into `out`, once the worker is
    /// alive, and waits for its end.  Each worker has one such encode at a
    /// time.
    pub(crate) async fn encode(&self, request: &Request, out: &str) -> Result<(), String> {
        self.check()?;
        let (given, ended) = answer();
        let (message, transfer) = request.to_js(&Settings::default());
        *self.waiting.borrow_mut() = Some(Waiting {
            kind: request.kind(),
            out: out.into(),
            message: message.clone(),
            given,
        });
        self.post(message, transfer);
        ended.await
    }

    /// The worker listens now: the encodes that it did not hear go out, in
    /// the order of the calls.
    fn set_alive(&self) {
        self.alive.set(true);
        for (message, transfer) in self.held.take() {
            self.post(message, transfer);
        }
    }

    /// Posts the encode `message`, once the worker is alive.  One of an
    /// extension that cannot be sent ends with `Err`.
    fn post(&self, message: js_sys::Object, transfer: js_sys::Array) {
        if self.stopped.get() {
            return;
        }
        if !self.alive.get() {
            self.held.borrow_mut().push((message, transfer));
            return;
        }
        let sent = self.worker.post_message_with_transfer(&message, &transfer);
        if sent.is_err() {
            let mut waiting = self.waiting.borrow_mut();
            waiting.take_if(|waiting| js_sys::Object::is(&waiting.message, &message));
        }
    }

    /// Ends the encode that waits, if a reply of its type could not be
    /// read: no other reply comes for it.
    fn take_unreadable(&self, bad: &Malformed) {
        let mut waiting = self.waiting.borrow_mut();
        if let Some(waiting) = waiting.take_if(|waiting| waiting.kind == bad.kind) {
            waiting.given.give(Err(bad.text.clone()));
        }
    }

    /// Ends the encode that waits, if `reply` names its file: whether it
    /// does.  An `error` with no file is for another request, such as a save
    /// of the memory path.
    fn take_reply(&self, reply: &Reply) -> bool {
        let (path, result) = match reply {
            Reply::Mp3 { file, .. }
            | Reply::Flac { file, .. }
            | Reply::Alac { file, .. }
            | Reply::Aac { file, .. } => match file {
                Encoded::Stored { path } => (path, Ok(())),
                Encoded::Failed { path, text, .. } => (path, Err(text.clone())),
                _ => return false,
            },
            Reply::Error {
                text,
                path: Some(path),
                ..
            } => (path, Err(text.clone())),
            _ => return false,
        };
        let mut waiting = self.waiting.borrow_mut();
        let Some(waiting) = waiting.take_if(|waiting| waiting.out == *path) else {
            return false;
        };
        waiting.given.give(result);
        true
    }

    /// The worker ended: the encode that waits ends with `Err`, and the
    /// encodes that the worker did not hear are dropped.
    fn stop(&self) {
        self.stopped.set(true);
        self.held.take();
        self.waiting.take();
    }
}

/// A second stem worker, which only encodes for an extension
/// ([`crate::encodes`]).  It gets no `init`, so it loads no model and opens
/// no GPU.  A drop ends it, and the encode that it runs.
pub(crate) struct EncodeWorker {
    encoder: Rc<Encoder>,
    _onmessage: Closure<dyn FnMut(MessageEvent)>,
    _onerror: Closure<dyn FnMut(web_sys::Event)>,
}

impl EncodeWorker {
    /// Starts the worker script at `url`.  `listens` runs once it takes
    /// encodes, and `ended` once it takes none any more.  Neither may drop
    /// the `EncodeWorker`: they run inside its handlers.
    pub(crate) fn start(
        url: &str,
        listens: impl Fn() + 'static,
        ended: impl Fn() + 'static,
    ) -> Result<Self, String> {
        let worker = module_worker(url)?;
        let encoder = Rc::new(Encoder::new(&worker));
        let encodes = Rc::clone(&encoder);
        let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            match Reply::from_js(&e.data()) {
                Ok(Reply::Alive) => {
                    encodes.set_alive();
                    listens();
                }
                Ok(Reply::Log(text)) => log::info!("encoder: {text}"),
                Ok(reply) => {
                    encodes.take_reply(&reply);
                }
                Err(bad) => {
                    log::warn!("encoder: {}", bad.text);
                    encodes.take_unreadable(&bad);
                }
            }
        });
        worker.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
        let encodes = Rc::clone(&encoder);
        let onerror = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
            log::warn!("encoder: the second worker ended");
            encodes.worker.terminate();
            encodes.stop();
            ended();
        });
        worker.set_onerror(Some(onerror.as_ref().unchecked_ref()));
        Ok(Self {
            encoder,
            _onmessage: onmessage,
            _onerror: onerror,
        })
    }

    pub(crate) fn encoder(&self) -> Rc<Encoder> {
        Rc::clone(&self.encoder)
    }
}

impl Drop for EncodeWorker {
    fn drop(&mut self) {
        let worker = &self.encoder.worker;
        worker.set_onmessage(None);
        worker.set_onerror(None);
        worker.terminate();
        self.encoder.stop();
    }
}

/// Starts the worker script at `url`, an ES module.
fn module_worker(url: &str) -> Result<Worker, String> {
    let opts = WorkerOptions::new();
    opts.set_type(WorkerType::Module);
    Worker::new_with_options(url, &opts).map_err(|e| format!("{e:?}"))
}

pub struct Separator {
    worker: Worker,
    encoder: Rc<Encoder>,
    events: Rc<RefCell<VecDeque<Event>>>,
    _onmessage: Closure<dyn FnMut(MessageEvent)>,
    _onerror: Closure<dyn FnMut(web_sys::Event)>,
    /// The separation's stems as their segments arrive (memory path).
    assembly: Rc<RefCell<Assembly>>,
    /// The separations posted and not yet ended, oldest first.  The worker
    /// runs them in that order, and ends each with one `done`, `error` or
    /// `unstored`, so each reply belongs to the oldest one.
    separations: Rc<RefCell<VecDeque<Posted>>>,
    /// Sent with every request but MP3, FLAC, ALAC and AAC encoding.
    settings: Settings,
    pub model_ready: bool,
    /// Whether browser storage holds a model file, usable or not.
    pub model_stored: bool,
    pub model_loading: bool,
    pub running: bool,
    /// Why the worker stopped, once it has.
    pub stopped: Option<String>,
    /// (chunks done, chunks total, seconds so far)
    pub progress: (u32, u32, f64),
    pub stems: Vec<(String, Vec<f32>, Vec<f32>)>,
    /// `?selftest`: run the self-test once the model is ready.
    pub selftest_pending: bool,
    /// `?bench`: time the matmul kernels once the worker has a GPU.
    pub bench_pending: bool,
    /// Bytes downloaded and expected while the model downloads.
    pub download: Option<(f64, f64)>,
    /// The number of the last capture that [`Separator::separate_capture`]
    /// posted.
    captures: u32,
}

impl Drop for Separator {
    /// No reply comes any more, so the encode that waits ends.
    fn drop(&mut self) {
        self.encoder.stop();
    }
}

/// Whether the page's query has the key `name`.
pub(crate) fn has_param(name: &str) -> bool {
    web_sys::window()
        .and_then(|w| w.location().search().ok())
        .is_some_and(|s| {
            s.trim_start_matches('?')
                .split('&')
                .any(|p| p == name || p.starts_with(&format!("{name}=")))
        })
}

/// Worker settings from the page URL (see the module docs).
fn url_settings() -> Settings {
    web_sys::window()
        .and_then(|w| w.location().href().ok())
        .map(|href| Settings::from_page(&href))
        .unwrap_or_default()
}

/// The last `stored` reply of a storage-path separation: the frames in
/// each stem's file, the song's frames and the stem names.
type StoredSoFar = Option<(usize, usize, Vec<String>)>;

/// Where the separator gives the peaks of one posted job (M5 of
/// graphs-while-live).  A growing sink takes those of each `stored`, on the
/// storage path.  A preview takes those of each `segment`, on the memory
/// path.  Unusable peaks suspend the lanes of the sink until the job ends
/// (`listen::StemOverviews::take`).
pub enum Sink {
    /// The job draws no waveform while it runs.
    None,
    /// The sink of a growing song's job (M3 of listen-along): the link of
    /// a capture, or a core with no capture.  It also takes the progress,
    /// `done` and each failure of its job.  The separator holds it to the
    /// end of the job.  Only a job of the storage path has one.
    Growing(Rc<dyn JobSink>),
    /// The preview of a separation of the open song on the memory path.
    /// The job of the app owns it.  After the app drops it, the peaks of
    /// the job go nowhere.
    Preview(Weak<RefCell<StemPreview>>),
}

impl Sink {
    /// The sink that `preview` is, with a `Weak` of it.  With no preview,
    /// the job has no sink.
    pub fn preview_of(preview: Option<&Rc<RefCell<StemPreview>>>) -> Sink {
        preview.map_or(Sink::None, |preview| Sink::Preview(Rc::downgrade(preview)))
    }

    fn growing(&self) -> Option<&Rc<dyn JobSink>> {
        match self {
            Sink::Growing(growing) => Some(growing),
            _ => None,
        }
    }

    /// The preview, if the app still owns it.
    fn preview(&self) -> Option<Rc<RefCell<StemPreview>>> {
        match self {
            Sink::Preview(preview) => preview.upgrade(),
            _ => None,
        }
    }

    /// Whether the sink fits a job with `session`: a growing sink only
    /// with a session, and a preview only with no session.
    fn fits(&self, session: Option<&str>) -> bool {
        match self {
            Sink::None => true,
            Sink::Growing(_) => session.is_some(),
            Sink::Preview(_) => session.is_none(),
        }
    }
}

/// A separation posted to the worker, with the sink of its peaks.  Each
/// reply belongs to the oldest posted job, so only that job's sink gets
/// peaks.
enum Posted {
    /// The stems come back in `segment` replies, into `Assembly`.  The
    /// peaks of each `segment` that `Assembly` takes go to the sink, a
    /// preview.  A job of the memory path never has the sink of a growing
    /// song: the stems of a growing song are in browser storage.
    Memory(Sink),
    /// The worker writes the stems, with the last `stored` reply so far.
    /// The sink is a growing sink, or nothing: a preview takes no `stored`.
    Storage(StoredSoFar, Sink),
}

impl Posted {
    fn sink(&self) -> &Sink {
        match self {
            Posted::Memory(sink) | Posted::Storage(_, sink) => sink,
        }
    }

    /// The sink of a growing song's job.
    fn growing(&self) -> Option<&Rc<dyn JobSink>> {
        self.sink().growing()
    }
}

/// What `done` means on the storage path: the stems, if the last `stored`
/// reply covers the whole song.
fn stored_at_done(last: StoredSoFar, secs: f64) -> Event {
    let error = |text: String| Event::Error {
        of: kind::SEPARATE.into(),
        text,
    };
    match last {
        Some((frames, len, names)) if frames == len => Event::StemsStored {
            names,
            frames,
            len,
            secs,
        },
        Some((frames, len, _)) => error(format!(
            "the separation ended with {frames} of {len} frames stored"
        )),
        None => error("the separation ended before any stems were stored".into()),
    }
}

/// Posts `request`, transferring what it carries; false if it could not
/// be sent.
fn post(worker: &Worker, request: &Request, settings: &Settings) -> bool {
    let (msg, transfer) = request.to_js(settings);
    worker.post_message_with_transfer(&msg, &transfer).is_ok()
}

/// Bytes of the page's WebAssembly memory, which only ever grows: on iOS
/// the whole tab is stopped at a fixed limit.
pub fn page_wasm_bytes() -> u32 {
    let mem: js_sys::WebAssembly::Memory = wasm_bindgen::memory().unchecked_into();
    mem.buffer()
        .unchecked_into::<js_sys::ArrayBuffer>()
        .byte_length()
}

/// Megabytes (10^6 bytes) of the page's WebAssembly memory
/// ([`page_wasm_bytes`]).
pub fn page_wasm_mb() -> f64 {
    f64::from(page_wasm_bytes()) / 1e6
}

/// Copies one segment (every stem's next samples, as transferred
/// `Float32Array`s) into the song-length stems (see [`Assembly::segment`]).
/// It gives the end of the segment in frames.  It reads no sample for a
/// waveform: the peaks of a preview come with the `segment`.
fn place_stems(
    asm: &mut Assembly,
    start: usize,
    len: usize,
    stems: &[SegmentStem],
) -> Result<usize, String> {
    let mut end = None;
    for (
        i,
        SegmentStem {
            name,
            left: l,
            right: r,
        },
    ) in stems.iter().enumerate()
    {
        let n = l.length() as usize;
        if r.length() as usize != n {
            return Err(format!("segment of {name}: channels differ in length"));
        }
        if *end.get_or_insert(start + n) != start + n {
            return Err(format!("segment of {name}: stems differ in length"));
        }
        asm.place(
            i,
            name,
            start,
            len,
            |ld, rd| {
                l.copy_to(ld);
                r.copy_to(rd);
            },
            n,
        )?;
    }
    let end = end.unwrap_or(start);
    asm.advance(stems.len(), end)?;
    Ok(end)
}

impl Separator {
    pub fn new(ctx: egui::Context) -> Result<Self, String> {
        Self::at(WORKER_URL, ctx)
    }

    /// [`Self::new`] with the worker script at `url`.
    pub(crate) fn at(url: &str, ctx: egui::Context) -> Result<Self, String> {
        // Ask the browser not to evict the cached model under storage
        // pressure (granted or refused silently, by its own heuristics).
        if let Some(w) = web_sys::window() {
            let _ = w.navigator().storage().persist();
        }
        let worker = module_worker(url)?;
        let events: Rc<RefCell<VecDeque<Event>>> = Default::default();
        let encoder = Rc::new(Encoder::new(&worker));
        let settings = url_settings();
        let assembly: Rc<RefCell<Assembly>> = Default::default();
        let separations: Rc<RefCell<VecDeque<Posted>>> = Default::default();
        let (asm, posted) = (assembly.clone(), separations.clone());
        let (ev, w, init_settings, repaint) = (
            events.clone(),
            worker.clone(),
            settings.clone(),
            ctx.clone(),
        );
        let encodes = Rc::clone(&encoder);
        let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            let reply = match Reply::from_js(&e.data()) {
                Ok(reply) => reply,
                // A segment that cannot be read fails its separation, as one
                // that does not fit does.  Unusable peaks do not make a
                // segment unreadable: the decoder keeps its samples.
                Err(bad) if bad.kind == kind::SEGMENT => {
                    let failed = asm.borrow_mut().segment(true, |_| Err(bad.text));
                    if let Err(text) = failed {
                        ev.borrow_mut().push_back(Event::Error {
                            of: kind::SEPARATE.into(),
                            text,
                        });
                        ctx.request_repaint();
                    }
                    return;
                }
                Err(bad) => {
                    log::warn!("separator: {}", bad.text);
                    encodes.take_unreadable(&bad);
                    return;
                }
            };
            // At once, not in a frame: a hidden tab encodes too.
            if encodes.take_reply(&reply) {
                return;
            }
            let event = match reply {
                Reply::Alive => {
                    // The worker only listens once its wasm has started.
                    post(&w, &Request::Init, &init_settings);
                    encodes.set_alive();
                    None
                }
                Reply::Model {
                    ok,
                    loaded,
                    stored,
                    text,
                } => Some(Event::Model {
                    ok,
                    loaded,
                    stored,
                    text,
                }),
                Reply::Progress {
                    done,
                    total,
                    secs,
                    behind,
                } => {
                    // At once, with its time: the queue keeps only the last
                    // `progress`, and a hidden tab runs no egui frame (M4).
                    if let Some(growing) = posted.borrow().front().and_then(Posted::growing) {
                        growing.progress(done, crate::listen::growing::now_ms());
                    }
                    Some(Event::Progress {
                        done,
                        total,
                        secs,
                        behind,
                    })
                }
                Reply::Segment {
                    start,
                    len,
                    stems,
                    peaks,
                } => {
                    let preview = match posted.borrow().front() {
                        Some(Posted::Memory(sink)) => sink.preview(),
                        _ => None,
                    };
                    // The preview takes the peaks inside the closure, so only
                    // for a segment that `Assembly` takes.  Unusable peaks
                    // suspend its lanes, and do not end the job.
                    let placed = asm.borrow_mut().segment(start == 0, |asm| {
                        let end = place_stems(asm, start, len, &stems)?;
                        if let Some(preview) = &preview {
                            let names = stems.iter().map(|stem| stem.name.as_str());
                            let line = preview.borrow_mut().stored(end, len, names, &peaks);
                            if let Some(line) = line {
                                log::info!("separator: {line}");
                            }
                        }
                        Ok(())
                    });
                    if preview.is_some() {
                        // A good `segment` gives no event, so it asks for
                        // the frame that draws the preview lanes.
                        ctx.request_repaint();
                    }
                    placed.err().map(|text| Event::Error {
                        of: kind::SEPARATE.into(),
                        text,
                    })
                }
                Reply::Stored {
                    frames,
                    len,
                    stems,
                    peaks,
                } => {
                    if let Some(Posted::Storage(last, sink)) = posted.borrow_mut().front_mut() {
                        // At once: a hidden tab runs no egui frame (M3), and
                        // keeps the peaks of each stem.  Unusable peaks
                        // suspend the lanes of the sink, and do not end the
                        // job.  A growing sink logs its own line of the stem
                        // lanes.  `e2e separate` reads the line of a core.  A
                        // `stored` gives no event, so it asks for the frame
                        // that draws the stem graphs of its sink.
                        if let Some(growing) = sink.growing() {
                            growing.stored(frames, len, &stems, &peaks);
                            ctx.request_repaint();
                        }
                        *last = Some((frames, len, stems));
                    }
                    None
                }
                Reply::Done { secs } => {
                    let ended = posted.borrow_mut().pop_front();
                    if let Some(Posted::Storage(last, sink)) = ended {
                        if let Some(growing) = sink.growing() {
                            growing.done(last.as_ref().map(|(frames, len, _)| (*frames, *len)));
                        }
                        Some(stored_at_done(last, secs))
                    } else {
                        let done = asm.borrow_mut().done();
                        match done {
                            None => None,
                            Some(Ok(stems)) => {
                                let mut q = ev.borrow_mut();
                                for (name, left, right) in stems {
                                    q.push_back(Event::Stem { name, left, right });
                                }
                                Some(Event::Done { secs })
                            }
                            Some(Err(text)) => Some(Event::Error {
                                of: kind::SEPARATE.into(),
                                text,
                            }),
                        }
                    }
                }
                Reply::Unstored { text } => {
                    let ended = posted.borrow_mut().pop_front();
                    if let Some(growing) = ended.as_ref().and_then(Posted::growing) {
                        growing.unstored(&text);
                    }
                    Some(Event::Unstored(text))
                }
                // An error of a request other than `separate` leaves a
                // running separation be.
                Reply::Error { of, text, .. } if of != kind::SEPARATE => {
                    Some(Event::Error { of, text })
                }
                Reply::Error { of, text, .. } => {
                    let ended = posted.borrow_mut().pop_front();
                    if let Some(growing) = ended.as_ref().and_then(Posted::growing) {
                        growing.fail();
                    }
                    let first =
                        matches!(ended, Some(Posted::Storage(..))) || asm.borrow_mut().abandon();
                    first.then_some(Event::Error { of, text })
                }
                Reply::Status(text) => Some(Event::Status(text)),
                // At once: a hidden tab runs no egui frame to drain the queue
                // (finding 1-14 of review round 1 of M2).
                Reply::Log(text) => {
                    log::info!("separator: {text}");
                    None
                }
                Reply::Selftest { ok, text } => Some(Event::Selftest { ok, text }),
                Reply::Bench(text) => Some(Event::Bench(text)),
                Reply::Mp3 { name, file } => Some(Event::Mp3 { name, file }),
                Reply::Flac { name, file } => Some(Event::Flac { name, file }),
                Reply::Alac { name, file } => Some(Event::Alac { name, file }),
                Reply::Aac { name, file } => Some(Event::Aac { name, file }),
                Reply::Download { done, total } => Some(Event::Download { done, total }),
            };
            if let Some(event) = event {
                let mut queue = ev.borrow_mut();
                // Only the last `progress` counts, so the queue keeps one.
                if matches!(event, Event::Progress { .. }) {
                    queue.retain(|e| !matches!(e, Event::Progress { .. }));
                }
                queue.push_back(event);
                drop(queue);
                ctx.request_repaint();
            }
        });
        worker.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
        // A panic inside the worker (for example after the GPU driver
        // aborted a command buffer) ends the worker; tell the user instead
        // of leaving the progress bar running.  A worker whose script did
        // not load gets a plain `Event` with no message, not an `ErrorEvent`.
        // An uncaught error does not end the worker by itself, and one that
        // trapped while holding the storage lock would keep every other tab
        // waiting; terminating it releases the lock.
        let (ev, dead, asm, posted) = (
            events.clone(),
            worker.clone(),
            assembly.clone(),
            separations.clone(),
        );
        let encodes = Rc::clone(&encoder);
        let onerror = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
            dead.terminate();
            encodes.stop();
            asm.borrow_mut().clear();
            for growing in posted.borrow().iter().filter_map(Posted::growing) {
                growing.fail();
            }
            posted.borrow_mut().clear();
            let reason = e
                .dyn_ref::<web_sys::ErrorEvent>()
                .map(|e| e.message())
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| "its script did not load".into());
            ev.borrow_mut().push_back(Event::Stopped(reason));
            repaint.request_repaint();
        });
        worker.set_onerror(Some(onerror.as_ref().unchecked_ref()));
        Ok(Self {
            worker,
            encoder,
            events,
            _onmessage: onmessage,
            _onerror: onerror,
            assembly,
            separations,
            settings,
            model_ready: false,
            model_stored: false,
            // The worker is asked for its stored model as soon as it starts.
            model_loading: true,
            running: false,
            stopped: None,
            progress: (0, 0, 0.0),
            stems: Vec::new(),
            selftest_pending: has_param("selftest"),
            bench_pending: has_param("bench"),
            download: None,
            captures: 0,
        })
    }

    /// What an encode outside a frame needs of the worker.
    pub(crate) fn encoder(&self) -> Rc<Encoder> {
        Rc::clone(&self.encoder)
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        self.events.borrow_mut().drain(..).collect()
    }

    /// Hands a dropped model file to the worker, which reads it; false if
    /// the worker is busy with the model or a separation.
    pub fn send_model_file(&mut self, file: &web_sys::File) -> bool {
        if self.model_loading || self.running {
            return false;
        }
        let request = Request::Model(Some(ModelSource::File(file.clone().into())));
        let sent = post(&self.worker, &request, &self.settings);
        self.model_loading |= sent;
        sent
    }

    /// Opens the browser's file picker; the chosen file goes straight to the
    /// worker as a `File`, unread on this thread.
    pub fn pick_model_file(&mut self) {
        if self.model_loading || self.running {
            return;
        }
        let (worker, settings, events) = (
            self.worker.clone(),
            self.settings.clone(),
            self.events.clone(),
        );
        crate::picker::pick_files(".safetensors", false, move |files| {
            if let Some(file) = files.into_iter().next() {
                let request = Request::Model(Some(ModelSource::File(file.into())));
                if post(&worker, &request, &settings) {
                    events.borrow_mut().push_back(Event::ModelLoading);
                }
            }
        });
    }

    /// Ends the worker at once, for example before its stored files are
    /// deleted.
    pub fn stop(&mut self) {
        self.worker.terminate();
        self.encoder.stop();
        self.assembly.borrow_mut().clear();
        self.separations.borrow_mut().clear();
        self.running = false;
        self.model_loading = false;
        self.stopped
            .get_or_insert_with(|| "stopped for a reset".into());
    }

    /// Asks the worker to download the model (from Hugging Face unless
    /// `?model_url=` names another file) and keep it in browser storage.
    pub fn download_model(&mut self) {
        if post(&self.worker, &Request::Download, &self.settings) {
            self.model_loading = true;
            self.download = Some((0.0, 0.0));
        }
    }

    /// Posts `request`, an encode of the Save menu, once the worker is
    /// alive.
    fn post_encode(&self, request: &Request) {
        let (message, transfer) = request.to_js(&Settings::default());
        self.encoder.post(message, transfer);
    }

    /// Asks the worker to encode a stem or a mix as an MP3 at
    /// [`crate::export::MP3_KBPS`]; the file comes back as
    /// [`Event::Mp3`].  Arrays are transferred (MEM-2); a stored WAV crosses
    /// as its path.
    pub fn encode_mp3(&self, name: &str, source: Encode) {
        let request = Request::Mp3 {
            name: Some(name.into()),
            kbps: crate::export::MP3_KBPS,
            source,
        };
        self.post_encode(&request);
    }

    /// Asks the worker to encode a stem or a mix as a 16-bit FLAC; the file
    /// comes back as [`Event::Flac`].  Arrays are transferred (MEM-2); a
    /// stored WAV crosses as its path.
    pub fn encode_flac(&self, name: &str, source: Encode) {
        let request = Request::Flac {
            name: Some(name.into()),
            source,
        };
        self.post_encode(&request);
    }

    /// Asks the worker to encode a stem or a mix as a 16-bit ALAC M4A; the
    /// file comes back as [`Event::Alac`].  Arrays are transferred (MEM-2); a
    /// stored WAV crosses as its path.
    pub fn encode_alac(&self, name: &str, source: Encode) {
        let request = Request::Alac {
            name: Some(name.into()),
            source,
        };
        self.post_encode(&request);
    }

    /// Asks the worker to encode a stem or a mix as an AAC-LC M4A, with the
    /// browser's `AudioEncoder`; the file comes back as [`Event::Aac`].
    /// Arrays are transferred (MEM-2); a stored WAV crosses as its path.
    pub fn encode_aac(&self, name: &str, source: Encode) {
        let request = Request::Aac {
            name: Some(name.into()),
            source,
        };
        self.post_encode(&request);
    }

    /// Asks the worker to delete the model from browser storage and drop it.
    pub fn forget_model(&mut self) {
        if post(&self.worker, &Request::ForgetModel, &self.settings) {
            self.model_ready = false;
            self.model_loading = true;
        }
    }

    /// Asks the worker to time every matmul kernel on the model's shapes.
    pub fn bench(&mut self) {
        post(&self.worker, &Request::Bench, &self.settings);
        self.bench_pending = false;
    }

    /// Asks the worker to compare its GPU results with the reference files.
    pub fn selftest(&mut self) {
        post(
            &self.worker,
            &Request::Selftest { base: None },
            &self.settings,
        );
        self.selftest_pending = false;
    }

    /// Starts separating a 44.1 kHz stereo `mix`: into the files of
    /// `session` (`"sessions/<id>"`, the storage path), or back to the page
    /// (`None`, the memory path).  False if it could not be sent.
    ///
    /// `sink` is the sink of the job (M5 of graphs-while-live): nothing, a
    /// preview or a growing sink.  On the memory path, `onmessage` gives a
    /// preview the peaks of each `segment`, while the caller owns it.  On
    /// the storage path, it gives a growing sink the ready count, the
    /// peaks, `done` and the failures.  A job of the memory path never has
    /// a growing sink, and a job of the storage path never has a preview.
    pub fn separate(&mut self, mix: Mix, session: Option<&str>, sink: Sink) -> bool {
        debug_assert!(
            sink.fits(session),
            "a growing sink only on the storage path, a preview only on the memory path"
        );
        let request = Request::Separate {
            mix,
            session: session.map(String::from),
        };
        let sent = post(&self.worker, &request, &self.settings);
        if sent {
            // Behind any separation that the worker has not ended: its
            // replies come first.  `Assembly` stays as it is for that one.
            self.separations.borrow_mut().push_back(match session {
                Some(_) => Posted::Storage(None, sink),
                None => Posted::Memory(sink),
            });
            self.running = true;
            self.progress = (0, 0, 0.0);
            self.stems.clear();
        }
        sent
    }

    /// The worker's `onerror` handler, for a test: the test page's
    /// separator has none set.
    #[cfg(test)]
    pub fn onerror_for_test(&self) -> js_sys::Function {
        self._onerror
            .as_ref()
            .unchecked_ref::<js_sys::Function>()
            .clone()
    }

    /// The demixer's step in frames, from the settings in force (M3 of
    /// listen-along).
    pub fn step_frames(&self) -> usize {
        crate::listen::step_frames(self.settings.chunk, self.settings.overlap)
    }

    /// Starts the separation of a capture that grows, by a new number, on
    /// the storage path (M2 of `plans/completed/listen-along.md`).  `session`
    /// is the cell that the capture sets to its session id at its first
    /// sound.  The [`Feed`] posts the capture's growth and its end.  `None`
    /// if the request could not be sent.
    ///
    /// With `growing`, the capture is a growing song: `onmessage` gives
    /// that sink the ready count, `done` and the failures (M3 of
    /// listen-along).
    pub fn separate_capture(
        &mut self,
        session: Rc<RefCell<Option<String>>>,
        growing: Option<Rc<dyn JobSink>>,
    ) -> Option<Feed> {
        self.captures = self.captures.wrapping_add(1);
        let capture = self.captures;
        let request = Request::Separate {
            mix: Mix::Capture { capture },
            session: None,
        };
        if !post(&self.worker, &request, &self.settings) {
            return None;
        }
        self.separations.borrow_mut().push_back(Posted::Storage(
            None,
            growing.map_or(Sink::None, Sink::Growing),
        ));
        self.running = true;
        self.progress = (0, 0, 0.0);
        self.stems.clear();
        Some(Feed {
            worker: self.worker.clone(),
            capture,
            settings: self.settings.clone(),
            session,
            ended: false,
        })
    }
}

/// The growth of one capture, for the worker's separation of it: each
/// `capture_grow` names the capture's session folder, from the shared cell.
/// It is not `Clone`: a clone that drops would cancel the live capture.
/// Dropped with no end, it posts a cancel, so the worker's turn is never
/// held for ever.
pub struct Feed {
    worker: Worker,
    capture: u32,
    settings: Settings,
    session: Rc<RefCell<Option<String>>>,
    ended: bool,
}

impl Feed {
    /// The capture's session id, at its first sound: the job of the
    /// capture reads it from the same cell.
    pub fn set_session(&self, id: &str) {
        *self.session.borrow_mut() = Some(id.to_string());
    }

    fn post(&self, frames: usize, end: bool, named: bool) {
        let session = named
            .then(|| {
                self.session
                    .borrow()
                    .as_deref()
                    .map(crate::store::session_folder)
            })
            .flatten();
        let request = Request::CaptureGrow {
            capture: self.capture,
            session,
            frames,
            end,
        };
        if !post(&self.worker, &request, &self.settings) {
            log::warn!(
                "separator: capture_grow of capture {} was not sent",
                self.capture
            );
        }
    }

    /// The capture file holds `frames` frames.
    pub fn grow(&self, frames: usize) {
        self.post(frames, false, true);
    }

    /// The capture stopped, and its file holds `frames` frames.
    pub fn end(mut self, frames: usize) {
        self.post(frames, true, true);
        self.ended = true;
    }

    /// The capture kept nothing, its session is gone, or the write worker
    /// wrote a block in part.
    pub fn cancel(mut self) {
        self.post(0, true, false);
        self.ended = true;
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        if !self.ended {
            self.post(0, true, false);
        }
    }
}

#[cfg(test)]
impl Separator {
    /// The worker, so a test can spy on what the page posts, deliver a
    /// reply, or clear its `onerror` (the test page has no worker script).
    pub(crate) fn worker(&self) -> &Worker {
        &self.worker
    }
}

/// Browser tests of the requests to the worker and its replies (`cargo run
/// -p xtask -- web-test`).  `store.rs` sets the whole binary to run in a
/// page.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::listen::growing::{CaptureLink, StemGrowth, stem_columns};
    use js_sys::{Float32Array, Object, Reflect, Uint8Array};
    use stem_protocol::Peaks;
    use wasm_bindgen_test::*;

    #[wasm_bindgen(inline_js = r#"
export function deliver(worker, data) {
  worker.dispatchEvent(new MessageEvent("message", { data }));
}
"#)]
    extern "C" {
        /// Runs `worker`'s `onmessage` on `data` itself, with no
        /// structured clone, so the test can compare the array that the
        /// page keeps with the array sent.
        fn deliver(worker: &Worker, data: &JsValue);
    }

    #[wasm_bindgen_test]
    fn an_mp3_reply_reaches_the_page_as_sent() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let sent = Uint8Array::from(&[0xff, 0xfb, 0x90, 0x00][..]);
        let (message, _) = Reply::Mp3 {
            name: "bass.mp3".into(),
            file: Encoded::Bytes(sent.clone()),
        }
        .to_js();
        deliver(&sep.worker, &message);
        // The worker's script is not in the test page, but its error comes
        // after this synchronous test.
        let mp3 = sep.take_events().into_iter().find_map(|e| match e {
            Event::Mp3 {
                name,
                file: Encoded::Bytes(bytes),
            } => Some((name, bytes)),
            _ => None,
        });
        // Before any assert: a failed assert aborts the test.
        sep.stop();
        let (name, bytes) = mp3.expect("an Event::Mp3");
        assert_eq!(name, "bass.mp3");
        assert!(
            Object::is(&bytes, &sent),
            "MEM-2: the page copied the MP3 that the worker transferred.  \
             Fix: keep the Uint8Array in Event::Mp3."
        );
    }

    #[wasm_bindgen(inline_js = r#"
export function spy_on_post(worker) {
  const posts = [];
  worker.postMessage = (data, transfer) => posts.push({ data, transfer });
  return posts;
}
"#)]
    extern "C" {
        /// Keeps each message that `worker` would post, with its transfer
        /// list, in place of posting it.
        fn spy_on_post(worker: &Worker) -> js_sys::Array;
    }

    /// The posts of `sep` from now on, once its worker said `alive`.
    fn alive_with_spy(sep: &Separator) -> js_sys::Array {
        let posts = spy_on_post(&sep.worker);
        deliver(&sep.worker, &Reply::Alive.to_js().0);
        // The `init` that the page posts then.
        posts.set_length(0);
        posts
    }

    /// Posts one encode request through `encode`, and returns the request
    /// and its transfer list.
    fn posted_encode(
        rate: u32,
        encode: impl FnOnce(&Separator, Encode),
    ) -> (Request, js_sys::Array, Float32Array, Float32Array) {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let posts = alive_with_spy(&sep);
        let left = Float32Array::from(&[0.25f32, -0.5][..]);
        let right = Float32Array::from(&[0.125f32, 0.75][..]);
        encode(
            &sep,
            Encode::Arrays {
                left: left.clone(),
                right: right.clone(),
                rate: Some(rate),
            },
        );
        sep.stop();
        assert_eq!(posts.length(), 1, "one message");
        let post = posts.get(0);
        let data = Reflect::get(&post, &"data".into()).unwrap();
        let request = stem_protocol::ToWorker::from_js(&data).expect("a request");
        let transfer = Reflect::get(&post, &"transfer".into())
            .unwrap()
            .unchecked_into();
        (request.request, transfer, left, right)
    }

    /// The request sends the page's arrays themselves, transferred.
    fn assert_sent_as_they_are(
        transfer: &js_sys::Array,
        (left, right): (&Float32Array, &Float32Array),
        (sent_left, sent_right): (&Float32Array, &Float32Array),
    ) {
        assert!(
            Object::is(sent_left, left) && Object::is(sent_right, right),
            "MEM-1: the request holds a copy of the channels"
        );
        assert_eq!(transfer.length(), 2, "MEM-2: both channels are transferred");
        assert!(Object::is(&transfer.get(0), &left.buffer()));
        assert!(Object::is(&transfer.get(1), &right.buffer()));
    }

    #[wasm_bindgen_test]
    fn encode_flac_asks_the_worker_for_a_flac_of_the_arrays() {
        let (request, transfer, left, right) = posted_encode(48_000, |sep, source| {
            sep.encode_flac("lloyd - bass.flac", source);
        });
        match request {
            Request::Flac {
                name,
                source:
                    Encode::Arrays {
                        left: l,
                        right: r,
                        rate,
                    },
            } => {
                assert_eq!(name.as_deref(), Some("lloyd - bass.flac"));
                assert_eq!(rate, Some(48_000));
                assert_sent_as_they_are(&transfer, (&left, &right), (&l, &r));
            }
            other => panic!("{other:?}"),
        }
    }

    #[wasm_bindgen_test]
    fn encode_alac_asks_the_worker_for_an_m4a_of_the_arrays() {
        let (request, transfer, left, right) = posted_encode(48_000, |sep, source| {
            sep.encode_alac("lloyd - bass.m4a", source);
        });
        assert_eq!(request.kind(), "alac", "an alac request");
        match request {
            Request::Alac {
                name,
                source:
                    Encode::Arrays {
                        left: l,
                        right: r,
                        rate,
                    },
            } => {
                assert_eq!(name.as_deref(), Some("lloyd - bass.m4a"));
                assert_eq!(rate, Some(48_000));
                assert_sent_as_they_are(&transfer, (&left, &right), (&l, &r));
            }
            other => panic!("{other:?}"),
        }
    }

    #[wasm_bindgen_test]
    fn encode_aac_asks_the_worker_for_an_m4a_of_the_arrays() {
        let (request, transfer, left, right) = posted_encode(44_100, |sep, source| {
            sep.encode_aac("lloyd - bass.m4a", source);
        });
        assert_eq!(request.kind(), "aac", "an aac request");
        match request {
            Request::Aac {
                name,
                source:
                    Encode::Arrays {
                        left: l,
                        right: r,
                        rate,
                    },
            } => {
                assert_eq!(name.as_deref(), Some("lloyd - bass.m4a"));
                assert_eq!(rate, Some(44_100));
                assert_sent_as_they_are(&transfer, (&left, &right), (&l, &r));
            }
            other => panic!("{other:?}"),
        }
    }

    #[wasm_bindgen_test]
    fn encode_mp3_asks_the_worker_for_an_mp3_of_the_arrays() {
        let (request, transfer, left, right) = posted_encode(44_100, |sep, source| {
            sep.encode_mp3("lloyd - mix without vocals.mp3", source);
        });
        match request {
            Request::Mp3 {
                name,
                kbps,
                source:
                    Encode::Arrays {
                        left: l,
                        right: r,
                        rate,
                    },
            } => {
                assert_eq!(kbps, 192);
                assert_eq!(name.as_deref(), Some("lloyd - mix without vocals.mp3"));
                assert_eq!(rate, Some(44_100));
                assert_sent_as_they_are(&transfer, (&left, &right), (&l, &r));
            }
            other => panic!("{other:?}"),
        }
    }

    /// D5 of M8: a stored encode names its files and transfers nothing.
    #[wasm_bindgen_test]
    fn a_stored_encode_asks_the_worker_with_paths_only() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let posts = alive_with_spy(&sep);
        let source = Encode::Stored {
            wav: "saves/1-1.wav".into(),
            frames: 44_100,
            out: "saves/1-1.flac".into(),
            rate: 44_100,
        };
        sep.encode_flac("lloyd - bass.flac", source);
        sep.stop();
        let mut posted = posted(&posts);
        assert_eq!(posted.len(), 1, "one message");
        let (request, transfer) = posted.remove(0);
        assert_eq!(transfer.length(), 0, "no samples cross");
        match request {
            Request::Flac {
                source: Encode::Stored {
                    wav, frames, out, ..
                },
                ..
            } => assert_eq!(
                (wav.as_str(), frames, out.as_str()),
                ("saves/1-1.wav", 44_100, "saves/1-1.flac")
            ),
            other => panic!("{other:?}"),
        }
    }

    /// D5 of M8: a stored encode's reply reaches the page with its path,
    /// or with the reason it failed.
    #[wasm_bindgen_test]
    fn a_stored_encode_reply_reaches_the_page_with_its_path() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        for reply in [
            Reply::Flac {
                name: "bass.flac".into(),
                file: Encoded::Stored {
                    path: "saves/1-1.flac".into(),
                },
            },
            Reply::Mp3 {
                name: "bass.mp3".into(),
                file: Encoded::Failed {
                    path: "saves/1-2.mp3".into(),
                    text: "QuotaExceededError: full".into(),
                    in_encoder: false,
                },
            },
        ] {
            deliver(&sep.worker, &reply.to_js().0);
        }
        let events = sep.take_events();
        sep.stop();
        let got: Vec<String> = events
            .iter()
            .filter_map(|e| match e {
                Event::Flac {
                    name,
                    file: Encoded::Stored { path },
                } => Some(format!("flac {name} {path}")),
                Event::Mp3 {
                    name,
                    file: Encoded::Failed { path, text, .. },
                } => Some(format!("mp3 {name} {path} {text}")),
                _ => None,
            })
            .collect();
        assert_eq!(
            got,
            [
                "flac bass.flac saves/1-1.flac",
                "mp3 bass.mp3 saves/1-2.mp3 QuotaExceededError: full"
            ]
        );
    }

    /// The `data` of each message posted to `posts`, as a request.
    fn posted(posts: &js_sys::Array) -> Vec<(Request, js_sys::Array)> {
        posts
            .iter()
            .map(|post| {
                let data = Reflect::get(&post, &"data".into()).unwrap();
                let request = stem_protocol::ToWorker::from_js(&data).expect("a request");
                let transfer = Reflect::get(&post, &"transfer".into())
                    .unwrap()
                    .unchecked_into();
                (request.request, transfer)
            })
            .collect()
    }

    /// A mix of two arrays, as the memory path sends it.
    fn arrays(left: &[f32], right: &[f32]) -> Mix {
        Mix::Arrays {
            left: Float32Array::from(left),
            right: Float32Array::from(right),
        }
    }

    /// D4 of M4: the storage path names the session's mix file and
    /// transfers nothing; the memory path transfers its two arrays.
    #[wasm_bindgen_test]
    fn separate_names_the_session_on_the_storage_path() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let posts = spy_on_post(&sep.worker);
        let stored = Mix::Stored {
            path: "sessions/1792640000000/mix.f32".into(),
            frames: 88_200,
        };
        assert!(sep.separate(stored, Some("sessions/1792640000000"), Sink::None));
        assert!(sep.separate(arrays(&[0.5], &[0.25]), None, Sink::None));
        sep.stop();
        let sent = posted(&posts);
        assert_eq!(sent.len(), 2, "two messages");
        match &sent[0] {
            (
                Request::Separate {
                    mix: Mix::Stored { path, frames },
                    session,
                },
                transfer,
            ) => {
                assert_eq!(path, "sessions/1792640000000/mix.f32");
                assert_eq!(*frames, 88_200);
                assert_eq!(session.as_deref(), Some("sessions/1792640000000"));
                assert_eq!(transfer.length(), 0, "no samples cross");
            }
            other => panic!("{other:?}"),
        }
        match &sent[1] {
            (
                Request::Separate {
                    mix: Mix::Arrays { .. },
                    session: None,
                },
                transfer,
            ) => assert_eq!(transfer.length(), 2, "MEM-2: both channels are transferred"),
            other => panic!("{other:?}"),
        }
    }

    /// The peaks of a reply that gets no `peaks` field.
    fn no_peaks_field() -> Peaks {
        Peaks::Unusable(Peaks::NO_FIELD.into())
    }

    /// A `stored` reply of `frames` of a song of `len`, with no `peaks`
    /// field.
    fn stored(frames: usize, len: usize) -> JsValue {
        let names = ["bass", "drums", "other", "vocals", "guitar", "piano"];
        Reply::Stored {
            frames,
            len,
            stems: names.iter().map(|n| n.to_string()).collect(),
            peaks: no_peaks_field(),
        }
        .to_js()
        .0
        .into()
    }

    fn done() -> JsValue {
        Reply::Done { secs: 12.5 }.to_js().0.into()
    }

    /// MEM-1, MEM-4: on the storage path the page keeps no stem samples
    /// while the separation runs: `Assembly` would add about 508 MB for a
    /// song of 4 minutes.
    #[wasm_bindgen_test]
    fn stored_replies_make_no_song_length_buffers() {
        let len = 10_584_000;
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        assert!(sep.separate(
            arrays(&[0.5], &[0.25]),
            Some("sessions/1792640000000"),
            Sink::None
        ));
        let before = page_wasm_mb();
        for frames in [0, len / 3, 2 * len / 3, len] {
            deliver(&sep.worker, &stored(frames, len));
        }
        deliver(&sep.worker, &done());
        let grown = page_wasm_mb() - before;
        let events = sep.take_events();
        let assembled = sep.assembly.borrow().stems.len();
        let whole = events.iter().find_map(|e| match e {
            Event::StemsStored {
                names,
                frames,
                len,
                secs,
            } => Some((names.clone(), *frames, *len, *secs)),
            _ => None,
        });
        // A second separation whose stems end short of the song.
        assert!(sep.separate(
            arrays(&[0.5], &[0.25]),
            Some("sessions/1792640000000"),
            Sink::None
        ));
        deliver(&sep.worker, &stored(len - 1, len));
        deliver(&sep.worker, &done());
        let short = sep.take_events().into_iter().find_map(|e| match e {
            Event::Error { of, text } => Some((of, text)),
            _ => None,
        });
        sep.stop();
        let (names, frames, got_len, secs) = whole.expect("an Event::StemsStored");
        assert_eq!(names.len(), 6);
        assert_eq!(names[0], "bass");
        assert_eq!((frames, got_len, secs), (len, len, 12.5));
        assert_eq!(assembled, 0, "Assembly stays empty");
        assert!(
            grown < 1.0,
            "MEM-4: the page grew by {grown} MB during a stored separation"
        );
        let (of, text) = short.expect("an error for stems short of the song");
        assert_eq!(of, kind::SEPARATE);
        assert!(text.contains(&format!("{} of {len}", len - 1)), "{text}");
    }

    /// A `stored` reply with the peaks `peaks`: one list for each stem.
    fn stored_with(frames: usize, len: usize, peaks: Vec<Vec<(f32, f32)>>) -> JsValue {
        Reply::Stored {
            frames,
            len,
            stems: stem_names(),
            peaks: Peaks::Columns(peaks),
        }
        .to_js()
        .0
        .into()
    }

    fn stem_names() -> Vec<String> {
        stem_protocol::STEMS.iter().map(|n| n.to_string()).collect()
    }

    /// For each stem of `STEMS`, columns `from..to` of its own values.
    fn stem_peaks(from: usize, to: usize) -> Vec<Vec<(f32, f32)>> {
        (0..6)
            .map(|stem| {
                (from..to)
                    .map(|column| {
                        let size = (stem * 100 + column + 1) as f32 / 1_000.0;
                        (-size, size / 2.0)
                    })
                    .collect()
            })
            .collect()
    }

    fn new_preview(frames: u64) -> Rc<RefCell<StemPreview>> {
        Rc::new(RefCell::new(StemPreview::new(frames)))
    }

    /// The columns of each stem of `STEMS` in `preview`.
    fn columns_of(preview: &Rc<RefCell<StemPreview>>) -> Vec<Vec<(f32, f32)>> {
        let preview = preview.borrow();
        stem_protocol::STEMS
            .iter()
            .map(|name| {
                let wave = preview.wave_of(name).expect("a stem");
                Vec::from(wave.columns)
            })
            .collect()
    }

    /// The stored frames of `preview`.
    fn stored_of(preview: &Rc<RefCell<StemPreview>>) -> u64 {
        preview.borrow().span().filled
    }

    /// The lines of the stem lanes that the page logged since `start_log`.
    fn stem_lines() -> Vec<String> {
        crate::decode_tests::logged("the stem lanes")
            .into_iter()
            .map(|(line, _)| line)
            .collect()
    }

    /// The line that the separator logs for a preview with the columns
    /// `peaks` at `frames` stored frames.
    fn line_of(frames: usize, peaks: &[Vec<(f32, f32)>]) -> String {
        let mut stems = crate::listen::StemOverviews::new();
        let took = stems.take(
            stem_names(),
            frames,
            frames,
            &Peaks::Columns(Vec::from(peaks)),
        );
        assert_eq!(took, crate::listen::Took::Columns, "the columns fit");
        format!("separator: {}", stems.line(frames))
    }

    /// The cause, if the lanes of `preview` are suspended.
    fn suspended_of(preview: &Rc<RefCell<StemPreview>>) -> Option<String> {
        preview.borrow().suspended().map(str::to_string)
    }

    /// The lines of the suspended state that the page logged since
    /// `start_log`.
    fn suspended_lines() -> Vec<String> {
        crate::decode_tests::logged("the stem graphs are suspended")
            .into_iter()
            .map(|(line, _)| line)
            .collect()
    }

    /// The line that the separator logs when the lanes of a preview become
    /// suspended for `cause`.
    fn suspended_line(cause: &str) -> String {
        format!("separator: the stem graphs are suspended until this job ends: {cause}")
    }

    const SESSION: &str = "sessions/1792640000000";

    /// A context that counts its requests for a repaint.
    struct Repaints {
        ctx: egui::Context,
        count: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }

    impl Repaints {
        fn new() -> Repaints {
            let ctx = egui::Context::default();
            let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let counted = std::sync::Arc::clone(&count);
            ctx.set_request_repaint_callback(move |_| {
                counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            });
            Repaints { ctx, count }
        }

        /// The requests for a repaint that `act` makes: 0 or 1.  The
        /// context calls its callback for the first request after a pass
        /// only.  So empty passes of the context run first, until no
        /// request waits.  They are no frame of the app.
        fn of(&self, act: impl FnOnce()) -> usize {
            use std::sync::atomic::Ordering::Relaxed;
            for _ in 0..10 {
                if !self.ctx.has_requested_repaint() {
                    break;
                }
                let mut output = self.ctx.run_ui(egui::RawInput::default(), |_| {});
                // A test keeps no texture.
                output.textures_delta.clear();
            }
            assert!(!self.ctx.has_requested_repaint(), "no request waits");
            self.count.store(0, Relaxed);
            act();
            self.count.load(Relaxed)
        }
    }

    /// The link of a growing song with no player.
    fn link() -> Rc<CaptureLink> {
        Rc::new(CaptureLink::new(
            crate::listen::growing::StemGrowth::new(7, crate::playback::Start::Armed),
            None,
            None,
            None,
            16_384,
            crate::listen::Source::Tab,
        ))
    }

    /// The sink of a growing song's job that `sink` is.
    fn sink_of<S: JobSink + 'static>(sink: &Rc<S>) -> Rc<dyn JobSink> {
        Rc::clone(sink) as Rc<dyn JobSink>
    }

    /// Test 17: each reply belongs to the front job.  A capture's job with
    /// a link is at the front.  A job of the memory path with a preview
    /// waits behind it.  A `stored` reaches only the link.  After the
    /// `done` of the first job, a `segment` reaches only the preview.
    #[wasm_bindgen_test]
    fn the_peaks_reach_only_the_sink_of_the_front_job() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let link = link();
        let feed = sep.separate_capture(Rc::new(RefCell::new(None)), Some(sink_of(&link)));
        let preview = new_preview(600);
        let sent = sep.separate(
            arrays(&[0.5; 8], &[0.25; 8]),
            None,
            Sink::preview_of(Some(&preview)),
        );
        deliver(&sep.worker, &stored_with(600, 600, stem_peaks(0, 2)));
        let at_front = (
            stem_columns(&link.core),
            columns_of(&preview),
            stored_of(&preview),
        );
        deliver(&sep.worker, &done());
        deliver(
            &sep.worker,
            &segment_with(0, 300, 600, peaks_of_stems(1, 2, 3)),
        );
        let behind = (
            stem_columns(&link.core),
            columns_of(&preview),
            stored_of(&preview),
        );
        drop(feed);
        sep.stop();
        let mut of_the_segment = vec![vec![]; 6];
        of_the_segment[0] = stem_peaks(2, 3).remove(0);
        assert!(sent, "the second job is posted");
        assert_eq!(link.core.params.ready(), 600, "the link has its stored");
        assert!(link.ended(), "the link has its done");
        assert_eq!(at_front.0, stem_peaks(0, 2), "the link has its peaks");
        assert_eq!(at_front.1, vec![vec![]; 6], "the preview waits");
        assert_eq!(at_front.2, 0, "the preview waits");
        assert_eq!(behind.0, stem_peaks(0, 2), "the link gets no more");
        assert_eq!(behind.1, of_the_segment, "the preview has its peaks");
        assert_eq!(behind.2, 300);
    }

    /// Test 18, and finding 2-7 of review round 2 of M5 of
    /// graphs-while-live: the app owns the preview.  On the memory path, a
    /// `segment` with peaks logs a line and requests a repaint only while
    /// the app owns the preview.  After the drop, `done` still gives the
    /// stems.
    #[wasm_bindgen_test]
    fn the_peaks_of_a_dropped_preview_go_nowhere() {
        let repaints = Repaints::new();
        let mut sep = Separator::new(repaints.ctx.clone()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let preview = new_preview(600);
        assert!(sep.separate(
            arrays(&[0.5; 8], &[0.25; 8]),
            None,
            Sink::preview_of(Some(&preview))
        ));
        crate::decode_tests::start_log();
        let first = segment_with(0, 300, 600, peaks_of_stems(1, 0, 1));
        let asked_owned = repaints.of(|| deliver(&sep.worker, &first));
        let owned = stem_lines();
        let stored = stored_of(&preview);
        let owners = Rc::strong_count(&preview);
        drop(preview);
        let second = segment_with(300, 300, 600, peaks_of_stems(1, 1, 2));
        let asked = repaints.of(|| deliver(&sep.worker, &second));
        let dropped = stem_lines();
        deliver(&sep.worker, &done());
        let stems: Vec<(String, usize)> = sep
            .take_events()
            .into_iter()
            .filter_map(|e| match e {
                Event::Stem { name, left, .. } => Some((name, left.len())),
                _ => None,
            })
            .collect();
        sep.stop();
        assert_eq!(stored, 300, "the preview took the first segment");
        assert_eq!(asked_owned, 1, "a repaint while the preview is owned");
        assert_eq!(owned.len(), 1, "a line while the preview is owned");
        assert_eq!(owners, 1, "the separator owns no preview");
        assert_eq!(dropped, owned, "no line after the drop");
        assert_eq!(asked, 0, "no repaint after the drop");
        assert_eq!(stems, [("bass".to_string(), 600)], "the stems at done");
    }

    /// A `segment` reply of `stems` (name, left, right) from `start`, of a
    /// song of `len`, with the peaks `peaks`: one list for each stem.
    fn segment_of(
        start: usize,
        len: usize,
        stems: &[(&str, &[f32], &[f32])],
        peaks: Vec<Vec<(f32, f32)>>,
    ) -> JsValue {
        Reply::Segment {
            start,
            len,
            stems: stems
                .iter()
                .map(|(name, left, right)| SegmentStem {
                    name: name.to_string(),
                    left: Float32Array::from(*left),
                    right: Float32Array::from(*right),
                })
                .collect(),
            peaks: Peaks::Columns(peaks),
        }
        .to_js()
        .0
        .into()
    }

    /// Noise in -1 to 1, from a seed.
    fn noise(seed: u32, len: usize) -> Vec<f32> {
        let mut state = seed;
        (0..len)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 8) as f32 / 8_388_608.0 - 1.0
            })
            .collect()
    }

    /// The first `stems` lists of [`stem_peaks`], for a `segment` of that
    /// many stems.
    fn peaks_of_stems(stems: usize, from: usize, to: usize) -> Vec<Vec<(f32, f32)>> {
        stem_peaks(from, to).into_iter().take(stems).collect()
    }

    /// Test 10 of `plans/completed/graphs-while-live-segment-peaks.md`: on the
    /// memory path, the preview of the job takes the peaks of each
    /// `segment`, in order.  The samples are noise, so the columns of the
    /// preview are those of the wire, and not those of the samples.  `done`
    /// gives the same samples as with no preview.  Each `segment` requests
    /// a repaint, since a good one gives no event.
    #[wasm_bindgen_test]
    fn the_peaks_of_each_segment_reach_the_preview_of_the_job() {
        // Each side has its own values.
        let len = 1_500;
        let (bl, br, dl, dr) = (noise(1, len), noise(2, len), noise(3, len), noise(4, len));
        let repaints = Repaints::new();
        let mut sep = Separator::new(repaints.ctx.clone()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let preview = new_preview(len as u64);
        assert!(sep.separate(
            arrays(&[0.5; 8], &[0.25; 8]),
            None,
            Sink::preview_of(Some(&preview))
        ));
        crate::decode_tests::start_log();
        let part = |range: std::ops::Range<usize>, columns: std::ops::Range<usize>| {
            segment_of(
                range.start,
                len,
                &[
                    ("bass", &bl[range.clone()], &br[range.clone()]),
                    ("drums", &dl[range.clone()], &dr[range.clone()]),
                ],
                peaks_of_stems(2, columns.start, columns.end),
            )
        };
        // The second segment ends the song: it has the open column.
        let asked_1 = repaints.of(|| deliver(&sep.worker, &part(0..700, 0..2)));
        let first = (columns_of(&preview), stored_of(&preview));
        let asked_2 = repaints.of(|| deliver(&sep.worker, &part(700..len, 2..6)));
        let (columns, second, lines) = (columns_of(&preview), stored_of(&preview), stem_lines());
        deliver(&sep.worker, &done());
        let stems: Vec<(String, Vec<f32>, Vec<f32>)> = sep
            .take_events()
            .into_iter()
            .filter_map(|e| match e {
                Event::Stem { name, left, right } => Some((name, left, right)),
                _ => None,
            })
            .collect();
        sep.stop();
        // The lists of bass and drums, and no column for each other stem.
        let want = |from: usize, to: usize| -> Vec<Vec<(f32, f32)>> {
            let mut want = vec![Vec::new(); 6];
            want[..2].clone_from_slice(&peaks_of_stems(2, from, to));
            want
        };
        assert_ne!(want(0, 6)[0], want(0, 6)[1], "each stem has its own values");
        assert_eq!((asked_1, asked_2), (1, 1), "a repaint for each segment");
        assert_eq!(first.0, want(0, 2), "the columns of the first segment");
        assert_eq!(first.1, 700, "the end of the first segment");
        assert_eq!(second, 1_500, "the end of the second segment");
        assert_eq!(columns, want(0, 6), "the joined columns of the wire");
        assert_eq!(
            lines,
            [line_of(700, &want(0, 2)), line_of(1_500, &want(0, 6))],
            "one line for each segment"
        );
        assert!(
            lines[1].starts_with("separator: the stem lanes at 1500 stored frames")
                && lines[1].contains("bass 6 (peak 0.006)")
                && lines[1].contains("other 0 (peak 0.000)"),
            "{}",
            lines[1]
        );
        assert_eq!(
            stems,
            [("bass".to_string(), bl, br), ("drums".to_string(), dl, dr)],
            "the stems at done"
        );
    }

    /// Test 11: the page reads no sample for a preview lane.  A `segment`
    /// whose samples are 0.25 and whose peaks are small gives the columns
    /// of the wire, not those of the samples.
    #[wasm_bindgen_test]
    fn a_segment_gives_the_columns_of_the_wire_not_of_its_samples() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let preview = new_preview(600);
        assert!(sep.separate(
            arrays(&[0.5; 8], &[0.25; 8]),
            None,
            Sink::preview_of(Some(&preview))
        ));
        let small = vec![(-0.015_625_f32, 0.031_25_f32), (-0.046_875, 0.062_5)];
        deliver(&sep.worker, &segment_with(0, 600, 600, vec![small.clone()]));
        let (columns, stored) = (columns_of(&preview), stored_of(&preview));
        sep.stop();
        let mut want = vec![Vec::new(); 6];
        want[0] = small;
        assert_eq!(columns, want, "the columns of the wire");
        assert_eq!(stored, 600);
    }

    /// Test 11: a `segment` with no peaks sets the stored frames of the
    /// preview, adds no column, and logs no line of the stem lanes.  Test
    /// 10 of `plans/completed/graphs-while-live-peaks-fallback.md`: it suspends
    /// the lanes of the preview, and the separator logs the line of that
    /// state.
    #[wasm_bindgen_test]
    fn a_segment_with_no_peaks_sets_the_stored_frames_of_the_preview() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let preview = new_preview(600);
        assert!(sep.separate(
            arrays(&[0.5; 8], &[0.25; 8]),
            None,
            Sink::preview_of(Some(&preview))
        ));
        crate::decode_tests::start_log();
        deliver(&sep.worker, &segment(0, 300, 600));
        let lines = stem_lines();
        let suspended = suspended_lines();
        sep.stop();
        assert_eq!(stored_of(&preview), 300);
        assert_eq!(columns_of(&preview), vec![vec![]; 6]);
        assert!(lines.is_empty(), "{lines:?}");
        assert_eq!(suspended_of(&preview).as_deref(), Some("no peaks field"));
        assert_eq!(suspended, [suspended_line("no peaks field")]);
    }

    /// Test 12: a `segment` with a gap before its start fails the job.  It
    /// and a later `segment` add no column, and do not move the stored
    /// frames of the preview.
    #[wasm_bindgen_test]
    fn a_segment_after_a_gap_gives_no_peaks_to_the_preview() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let preview = new_preview(2_000);
        assert!(sep.separate(
            arrays(&[0.5; 8], &[0.25; 8]),
            None,
            Sink::preview_of(Some(&preview))
        ));
        let column = |k: usize| peaks_of_stems(1, k, k + 1);
        deliver(&sep.worker, &segment_with(0, 300, 2_000, column(0)));
        let good = (columns_of(&preview), stored_of(&preview));
        deliver(&sep.worker, &segment_with(600, 300, 2_000, column(1)));
        let errors = sep
            .take_events()
            .iter()
            .filter(|e| matches!(e, Event::Error { .. }))
            .count();
        deliver(&sep.worker, &segment_with(300, 300, 2_000, column(2)));
        let after = (columns_of(&preview), stored_of(&preview));
        let later = sep.take_events().len();
        sep.stop();
        let mut want = vec![Vec::new(); 6];
        want[0] = column(0).remove(0);
        assert_eq!(good, (want.clone(), 300), "the segment before the gap");
        assert_eq!(errors, 1, "the gap fails the job");
        assert_eq!(after, (want, 300), "no column and no frame after the gap");
        assert_eq!(later, 0, "the later segment gives no event");
    }

    /// A `segment` reply of one stem, `n` frames from `start`, of a song
    /// of `len`, with no `peaks` field.
    fn segment(start: usize, n: usize, len: usize) -> JsValue {
        segment_of_peaks(start, n, len, no_peaks_field())
    }

    /// A `segment` reply of one stem, `n` frames of 0.25 from `start`, of
    /// a song of `len`, with the columns `peaks`.
    fn segment_with(start: usize, n: usize, len: usize, peaks: Vec<Vec<(f32, f32)>>) -> JsValue {
        segment_of_peaks(start, n, len, Peaks::Columns(peaks))
    }

    fn segment_of_peaks(start: usize, n: usize, len: usize, peaks: Peaks) -> JsValue {
        let samples = vec![0.25_f32; n];
        Reply::Segment {
            start,
            len,
            stems: vec![SegmentStem {
                name: "bass".into(),
                left: Float32Array::from(samples.as_slice()),
                right: Float32Array::from(samples.as_slice()),
            }],
            peaks,
        }
        .to_js()
        .0
        .into()
    }

    /// An array of peaks of an odd length for each stem, as the `peaks`
    /// field of a reply of `stems` stems.
    fn odd_peaks(stems: usize) -> JsValue {
        (0..stems)
            .map(|_| JsValue::from(Float32Array::from(&[-0.5_f32, 0.25, 0.5][..])))
            .collect::<js_sys::Array>()
            .into()
    }

    /// The cause that the decoder gives for [`odd_peaks`].
    const ODD: &str = "an array of peaks has the odd length 3";

    /// `message` with the `peaks` field `peaks`.
    fn with_peaks_field(message: JsValue, peaks: &JsValue) -> JsValue {
        Reflect::set(&message, &"peaks".into(), peaks).expect("set");
        message
    }

    /// The errors of the events `events`, as (of, text).
    fn errors_of(events: &[Event]) -> Vec<(String, String)> {
        events
            .iter()
            .filter_map(|e| match e {
                Event::Error { of, text } => Some((of.clone(), text.clone())),
                _ => None,
            })
            .collect()
    }

    /// Test 5 of `plans/completed/graphs-while-live-peaks-fallback.md`: a
    /// `segment` with good samples and malformed peaks, an array of an odd
    /// length, does not fail its separation.  No error event comes, the
    /// samples reach `Assembly`, and `done` gives the stems.  The preview
    /// has no column.
    #[wasm_bindgen_test]
    fn a_segment_with_malformed_peaks_does_not_fail_its_separation() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let preview = new_preview(600);
        assert!(sep.separate(
            arrays(&[0.5; 8], &[0.25; 8]),
            None,
            Sink::preview_of(Some(&preview))
        ));
        deliver(
            &sep.worker,
            &with_peaks_field(segment(0, 600, 600), &odd_peaks(1)),
        );
        let at_segment = errors_of(&sep.take_events());
        let columns = columns_of(&preview);
        deliver(&sep.worker, &done());
        let events = sep.take_events();
        let stems: Vec<(String, Vec<f32>)> = events
            .iter()
            .filter_map(|e| match e {
                Event::Stem { name, left, .. } => Some((name.clone(), left.clone())),
                _ => None,
            })
            .collect();
        sep.stop();
        assert_eq!(at_segment, [], "no error of the separation");
        assert_eq!(errors_of(&events), [], "no error at done");
        assert_eq!(
            stems,
            [("bass".to_string(), vec![0.25; 600])],
            "the stems at done"
        );
        assert_eq!(columns, vec![vec![]; 6], "no column");
    }

    /// Test 5, on the storage path: the last `stored` of a job has
    /// malformed peaks.  The page keeps its frames, so `done` gives
    /// `Event::StemsStored`.  The core of the job has no column.
    #[wasm_bindgen_test]
    fn a_stored_with_malformed_peaks_does_not_fail_its_separation() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let core = StemGrowth::new(7, crate::playback::Start::Cancelled);
        assert!(sep.separate(
            arrays(&[0.5], &[0.25]),
            Some(SESSION),
            Sink::Growing(sink_of(&core))
        ));
        deliver(
            &sep.worker,
            &with_peaks_field(stored(600, 600), &odd_peaks(6)),
        );
        let (ready, columns) = (core.params.ready(), stem_columns(&core));
        deliver(&sep.worker, &done());
        let events = sep.take_events();
        let stored: Vec<(usize, usize)> = events
            .iter()
            .filter_map(|e| match e {
                Event::StemsStored { frames, len, .. } => Some((*frames, *len)),
                _ => None,
            })
            .collect();
        sep.stop();
        assert_eq!(errors_of(&events), [], "no error at done");
        assert_eq!(stored, [(600, 600)], "the stems at done");
        assert_eq!(ready, 600, "the core has the frames");
        assert_eq!(columns, vec![vec![]; 6], "no column");
    }

    /// The stems of the events `events`, as (name, left).
    fn stems_of(events: &[Event]) -> Vec<(String, Vec<f32>)> {
        events
            .iter()
            .filter_map(|e| match e {
                Event::Stem { name, left, .. } => Some((name.clone(), left.clone())),
                _ => None,
            })
            .collect()
    }

    /// Tests 7 and 12 of `plans/completed/graphs-while-live-peaks-fallback.md`,
    /// the memory path: a `segment` with an odd array of peaks, then a good
    /// `segment`, then `done`.  The job gives its stems and no error.  The
    /// preview is suspended: no stem has a column, also after the good
    /// `segment`, and the stored frames are those of the second segment.
    /// The log has one line of the suspended state, with the cause, and no
    /// line of the stem lanes.  The next job has a new preview, which
    /// draws.
    #[wasm_bindgen_test]
    fn a_segment_with_malformed_peaks_suspends_the_preview_of_its_job() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let preview = new_preview(600);
        assert!(sep.separate(
            arrays(&[0.5; 8], &[0.25; 8]),
            None,
            Sink::preview_of(Some(&preview))
        ));
        crate::decode_tests::start_log();
        deliver(
            &sep.worker,
            &with_peaks_field(segment(0, 300, 600), &odd_peaks(1)),
        );
        let at_odd = (suspended_of(&preview), stored_of(&preview));
        // With no suspended state, these 2 columns fit the 600 frames.
        let good = peaks_of_stems(1, 0, 2);
        deliver(&sep.worker, &segment_with(300, 300, 600, good.clone()));
        let after = (
            suspended_of(&preview),
            columns_of(&preview),
            stored_of(&preview),
        );
        deliver(&sep.worker, &done());
        let events = sep.take_events();
        let (suspended, lanes) = (suspended_lines(), stem_lines());

        let next = new_preview(600);
        assert!(sep.separate(
            arrays(&[0.5; 8], &[0.25; 8]),
            None,
            Sink::preview_of(Some(&next))
        ));
        deliver(&sep.worker, &segment_with(0, 600, 600, good.clone()));
        let of_next = (suspended_of(&next), columns_of(&next));
        sep.stop();

        assert_eq!(errors_of(&events), [], "no error of the separation");
        assert_eq!(
            stems_of(&events),
            [("bass".to_string(), vec![0.25; 600])],
            "the stems at done"
        );
        assert_eq!(at_odd, (Some(ODD.to_string()), 300), "at the odd array");
        assert_eq!(
            after,
            (Some(ODD.to_string()), vec![vec![]; 6], 600),
            "after the good segment: no column, and its stored frames"
        );
        assert_eq!(suspended, [suspended_line(ODD)], "one line for the job");
        assert!(lanes.is_empty(), "no line of the stem lanes: {lanes:?}");
        let mut drawn = vec![Vec::new(); 6];
        drawn[0] = good[0].clone();
        assert_eq!(of_next, (None, drawn), "the next job draws");
    }

    /// Test 11: a second `segment` from frame 0 inside one job, with
    /// columns, suspends the preview: its columns do not fit.  `Assembly`
    /// starts again at such a `segment`, so the stems at `done` are those of
    /// the second song.
    #[wasm_bindgen_test]
    fn a_second_segment_from_frame_0_suspends_the_preview() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let preview = new_preview(600);
        assert!(sep.separate(
            arrays(&[0.5; 8], &[0.25; 8]),
            None,
            Sink::preview_of(Some(&preview))
        ));
        crate::decode_tests::start_log();
        deliver(
            &sep.worker,
            &segment_with(0, 600, 600, peaks_of_stems(1, 0, 2)),
        );
        let first = (suspended_of(&preview), columns_of(&preview)[0].len());
        let second = [0.5_f32; 600];
        deliver(
            &sep.worker,
            &segment_of(
                0,
                600,
                &[("bass", &second, &second)],
                peaks_of_stems(1, 2, 4),
            ),
        );
        let after = (suspended_of(&preview), columns_of(&preview));
        deliver(&sep.worker, &done());
        let events = sep.take_events();
        let suspended = suspended_lines();
        sep.stop();
        let cause = "the peaks have 4 columns at 600 of 600 frames, where 2 or 3 fit";
        assert_eq!(first, (None, 2), "the first segment draws");
        assert_eq!(
            after,
            (Some(cause.to_string()), vec![vec![]; 6]),
            "the second segment from frame 0"
        );
        assert_eq!(suspended, [suspended_line(cause)]);
        assert_eq!(errors_of(&events), [], "no error of the separation");
        assert_eq!(
            stems_of(&events),
            [("bass".to_string(), vec![0.5; 600])],
            "the stems of the second song"
        );
    }

    /// The cause of 4 columns at 868 of 2,000 frames: one column too many.
    /// With 868 as the song's frames, the 4 columns fit.
    const ONE_TOO_MANY: &str = "the peaks have 4 columns at 868 of 2000 frames, where 3 fit";

    /// Finding 3-1 of review round 3 of the peaks fallback follow-up: the
    /// `segment` arm gives the song's frames of the reply to the fit rule
    /// of the preview, and not the end of the segment.
    #[wasm_bindgen_test]
    fn a_segment_gives_the_songs_frames_to_the_fit_rule_of_the_preview() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let preview = new_preview(2_000);
        assert!(sep.separate(
            arrays(&[0.5; 8], &[0.25; 8]),
            None,
            Sink::preview_of(Some(&preview))
        ));
        deliver(
            &sep.worker,
            &segment_with(0, 868, 2_000, peaks_of_stems(1, 0, 4)),
        );
        let suspended = suspended_of(&preview);
        sep.stop();
        assert_eq!(suspended.as_deref(), Some(ONE_TOO_MANY));
    }

    /// Finding 3-1: the `stored` arm gives the song's frames of the reply
    /// to the link of a growing song, and the link gives them to its fit
    /// rule.
    #[wasm_bindgen_test]
    fn a_stored_gives_the_songs_frames_to_the_fit_rule_of_the_link() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let link = link();
        let feed = sep.separate_capture(Rc::new(RefCell::new(None)), Some(sink_of(&link)));
        deliver(&sep.worker, &stored_with(868, 2_000, stem_peaks(0, 4)));
        let suspended = link.core.stems_suspended();
        drop(feed);
        sep.stop();
        assert_eq!(
            link.core.params.ready(),
            868,
            "the control: the link has its stored"
        );
        assert_eq!(suspended.as_deref(), Some(ONE_TOO_MANY));
    }

    /// M1 of `plans/completed/play-while-stemming-files.md`: a core with no
    /// capture is the sink of a storage job.  `onmessage` gives it each
    /// `stored` and `done` with no frame of the app.  It logs the line of
    /// the stem lanes after "separator: ", as for a preview.
    #[wasm_bindgen_test]
    fn the_replies_of_a_job_reach_a_core_with_no_capture() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let core = StemGrowth::new(7, crate::playback::Start::Armed);
        let feed = sep.separate_capture(Rc::new(RefCell::new(None)), Some(sink_of(&core)));
        crate::decode_tests::start_log();
        deliver(&sep.worker, &progress(0));
        deliver(&sep.worker, &stored_with(300, 600, stem_peaks(0, 1)));
        let first = (
            core.params.ready(),
            stem_columns(&core),
            core.params.growing(),
        );
        deliver(&sep.worker, &stored_with(600, 600, stem_peaks(1, 2)));
        deliver(&sep.worker, &done());
        let lines = stem_lines();
        let stored = sep.take_events().into_iter().find_map(|e| match e {
            Event::StemsStored { frames, len, .. } => Some((frames, len)),
            _ => None,
        });
        drop(feed);
        sep.stop();
        assert_eq!(first, (300, stem_peaks(0, 1), true), "the first stored");
        assert_eq!(core.params.ready(), 600, "the final frames");
        assert_eq!(stem_columns(&core), stem_peaks(0, 2), "the joined columns");
        assert!(!core.params.growing(), "done ends the growth");
        assert!(!core.failed(), "no failure");
        assert_eq!(
            lines,
            [
                line_of(300, &stem_peaks(0, 1)),
                line_of(600, &stem_peaks(0, 2))
            ],
            "one line for each stored"
        );
        assert_eq!(stored, Some((600, 600)), "the stems at done");
    }

    /// Review finding 4-3 of M3 of play-while-stemming-files: no sink fits
    /// each path.  A growing sink fits only a job with a session.  A
    /// preview fits only a job with no session.
    #[wasm_bindgen_test]
    fn a_sink_fits_only_the_path_of_its_kind() {
        let core = StemGrowth::new(7, crate::playback::Start::Cancelled);
        let preview = new_preview(600);
        let fits = |sink: Sink| (sink.fits(Some(SESSION)), sink.fits(None));
        assert_eq!(fits(Sink::None), (true, true), "no sink");
        assert_eq!(
            fits(Sink::Growing(sink_of(&core))),
            (true, false),
            "a growing sink"
        );
        assert_eq!(
            fits(Sink::preview_of(Some(&preview))),
            (false, true),
            "a preview"
        );
    }

    /// M3 of `plans/completed/play-while-stemming-files.md` (D7): a `stored`
    /// of a job with a growing sink requests a repaint, since it gives no
    /// event.  A `stored` of a job with no sink requests none.
    #[wasm_bindgen_test]
    fn a_stored_of_a_growing_sink_requests_a_repaint() {
        let repaints = Repaints::new();
        let mut sep = Separator::new(repaints.ctx.clone()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let core = StemGrowth::new(7, crate::playback::Start::Cancelled);
        let feed = sep.separate_capture(Rc::new(RefCell::new(None)), Some(sink_of(&core)));
        let with_sink =
            repaints.of(|| deliver(&sep.worker, &stored_with(300, 2_000, stem_peaks(0, 1))));
        deliver(&sep.worker, &stored_with(2_000, 2_000, stem_peaks(1, 8)));
        deliver(&sep.worker, &done());
        drop(feed);
        let bare = sep.separate_capture(Rc::new(RefCell::new(None)), None);
        let with_none =
            repaints.of(|| deliver(&sep.worker, &stored_with(300, 2_000, stem_peaks(0, 1))));
        drop(bare);
        sep.stop();
        assert_eq!(
            core.params.ready(),
            2_000,
            "the control: the core is the sink"
        );
        assert_eq!(with_sink, 1, "a repaint for the stored of a growing sink");
        assert_eq!(with_none, 0, "no repaint with no sink");
    }

    /// M1 of `plans/completed/play-while-stemming-files.md`: each failure of
    /// a job fails its core with no capture.  The failures are an error of
    /// the job, `unstored`, a short `done` and the worker's `onerror`.
    #[wasm_bindgen_test]
    fn each_failure_of_a_job_fails_a_core_with_no_capture() {
        /// A failure of a job, by its name.
        type Cause = (&'static str, fn(&Separator));
        let failures: [Cause; 4] = [
            ("an error", |sep| {
                let (reply, _) = Reply::Error {
                    of: kind::SEPARATE.into(),
                    text: "the GPU is lost".into(),
                    path: None,
                }
                .to_js();
                deliver(&sep.worker, &reply);
            }),
            ("unstored", |sep| {
                let (reply, _) = Reply::Unstored {
                    text: "QuotaExceededError: the disk is full".into(),
                }
                .to_js();
                deliver(&sep.worker, &reply);
            }),
            ("a short done", |sep| deliver(&sep.worker, &done())),
            ("onerror", |sep| {
                let event = web_sys::Event::new("error").expect("an event");
                let _ = sep.onerror_for_test().call1(&JsValue::NULL, &event);
            }),
        ];
        for (cause, fail) in failures {
            let mut sep = Separator::new(egui::Context::default()).expect("a worker");
            let _posts = spy_on_post(&sep.worker);
            let core = StemGrowth::new(7, crate::playback::Start::Armed);
            let feed = sep.separate_capture(Rc::new(RefCell::new(None)), Some(sink_of(&core)));
            deliver(&sep.worker, &stored_with(300, 600, stem_peaks(0, 1)));
            core.params
                .playing
                .store(true, std::sync::atomic::Ordering::Relaxed);
            let before = (core.params.ready(), stem_columns(&core));
            fail(&sep);
            drop(feed);
            sep.stop();
            assert_eq!(before, (300, stem_peaks(0, 1)), "{cause}: the control");
            assert!(core.failed(), "{cause}: failed");
            assert_eq!(core.params.ready(), 0, "{cause}: the ready count");
            assert!(
                !core
                    .params
                    .playing
                    .load(std::sync::atomic::Ordering::Relaxed),
                "{cause}: the player pauses"
            );
            assert_eq!(
                stem_columns(&core),
                vec![vec![]; 6],
                "{cause}: the overviews"
            );
        }
    }

    /// Finding 1-1 of review round 1 of the segment peaks follow-up: the
    /// peaks of a `segment` go to the preview of the front job only.  Two
    /// jobs of the memory path wait, each with its own preview.  A
    /// `segment` fills only the first preview.  After the `done` of the
    /// first job, a `segment` fills only the second.
    #[wasm_bindgen_test]
    fn the_peaks_of_a_segment_reach_only_the_preview_of_the_front_job() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        let (first, second) = (new_preview(600), new_preview(600));
        let sent = sep.separate(
            arrays(&[0.5; 8], &[0.25; 8]),
            None,
            Sink::preview_of(Some(&first)),
        ) && sep.separate(
            arrays(&[0.5; 8], &[0.25; 8]),
            None,
            Sink::preview_of(Some(&second)),
        );
        // Each segment is a whole song of 600 frames: 2 whole columns.
        let column = |k: usize| peaks_of_stems(1, 2 * k, 2 * k + 2);
        deliver(&sep.worker, &segment_with(0, 600, 600, column(0)));
        let at_front = (
            columns_of(&first),
            stored_of(&first),
            columns_of(&second),
            stored_of(&second),
        );
        deliver(&sep.worker, &done());
        deliver(&sep.worker, &segment_with(0, 600, 600, column(1)));
        let behind = (
            columns_of(&first),
            stored_of(&first),
            columns_of(&second),
            stored_of(&second),
        );
        sep.stop();
        let lanes = |k: usize| -> Vec<Vec<(f32, f32)>> {
            let mut lanes = vec![Vec::new(); 6];
            lanes[0] = column(k).remove(0);
            lanes
        };
        let none = vec![Vec::new(); 6];
        assert!(sent, "the two jobs are posted");
        assert_eq!(
            at_front,
            (lanes(0), 600, none, 0),
            "the first segment fills only the first preview"
        );
        assert_eq!(
            behind,
            (lanes(0), 600, lanes(1), 600),
            "after done, a segment fills only the second preview"
        );
    }

    /// Finding 1-14 of review round 1 of M2: a hidden tab runs no egui
    /// frame, so the queue must not grow with each chunk.  A log line goes
    /// to the console at once, and the queue keeps the last `progress` only.
    #[wasm_bindgen_test]
    fn the_queue_keeps_one_progress_and_no_log_line() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        // Another event before the progress events stays, in its place
        // (finding 2-6 of review round 2).
        deliver(
            &sep.worker,
            &Reply::Status("waiting".into()).to_js().0.into(),
        );
        for done in 1..=50 {
            deliver(&sep.worker, &progress(done));
            deliver(&sep.worker, &Reply::Log("chunk".into()).to_js().0.into());
        }
        let events = sep.take_events();
        assert!(
            matches!(events.first(), Some(Event::Status(text)) if text == "waiting"),
            "the other event stays first"
        );
        let done: Vec<u32> = events
            .iter()
            .filter_map(|e| match e {
                Event::Progress { done, .. } => Some(*done),
                _ => None,
            })
            .collect();
        assert_eq!(done, vec![50], "the last progress only");
        assert_eq!(
            events.len(),
            2,
            "the other event and the last progress; no log line waits in the queue"
        );
    }

    fn progress(done: u32) -> JsValue {
        Reply::Progress {
            done,
            total: 4,
            secs: 0.0,
            behind: false,
        }
        .to_js()
        .0
        .into()
    }

    /// Finding 1-3 of review round 1: a memory-path separation fails on the
    /// page, and the user starts a storage-path one before the worker ends
    /// the first.  The first one's later replies must not end the second.
    /// `trailing`: whether a segment of the first one arrives after the
    /// second starts.
    fn an_old_separation_leaves_the_new_one(trailing: bool) {
        let len = 8;
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        assert!(sep.separate(arrays(&[0.5; 8], &[0.25; 8]), None, Sink::None));
        deliver(&sep.worker, &segment(0, 2, len));
        // A gap: it cannot be placed, so the page fails the separation.
        deliver(&sep.worker, &segment(5, 1, len));
        let first = sep.take_events();
        assert!(sep.separate(
            arrays(&[0.5; 8], &[0.25; 8]),
            Some("sessions/1792640000000"),
            Sink::None
        ));
        if trailing {
            deliver(&sep.worker, &segment(6, 2, len));
        }
        deliver(&sep.worker, &done());
        deliver(&sep.worker, &progress(0));
        deliver(&sep.worker, &stored(len, len));
        deliver(&sep.worker, &done());
        let second = sep.take_events();
        sep.stop();
        let errors = |events: &[Event]| -> Vec<String> {
            events
                .iter()
                .filter_map(|e| match e {
                    Event::Error { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(errors(&first).len(), 1, "the gap fails the first one");
        assert_eq!(errors(&second), Vec::<String>::new(), "trailing {trailing}");
        let stored: Vec<(usize, usize)> = second
            .iter()
            .filter_map(|e| match e {
                Event::StemsStored { frames, len, .. } => Some((*frames, *len)),
                _ => None,
            })
            .collect();
        assert_eq!(stored, [(len, len)], "trailing {trailing}");
    }

    #[wasm_bindgen_test]
    fn an_old_separations_done_does_not_end_the_new_one() {
        an_old_separation_leaves_the_new_one(false);
    }

    #[wasm_bindgen_test]
    fn an_old_separations_segment_does_not_end_the_new_one() {
        an_old_separation_leaves_the_new_one(true);
    }

    /// Finding 2-4 of review round 2: `unstored` ends its separation, so
    /// the replies of the memory-path separation after it are its own.
    #[wasm_bindgen_test]
    fn unstored_hands_the_replies_to_the_next_separation() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        assert!(sep.separate(
            arrays(&[0.5; 4], &[0.25; 4]),
            Some("sessions/1792640000000"),
            Sink::None
        ));
        let (reply, _) = Reply::Unstored {
            text: "QuotaExceededError: the disk is full".into(),
        }
        .to_js();
        deliver(&sep.worker, &reply);
        assert!(sep.separate(arrays(&[0.5; 4], &[0.25; 4]), None, Sink::None));
        deliver(&sep.worker, &segment(0, 4, 4));
        deliver(&sep.worker, &done());
        let events = sep.take_events();
        let assembled = sep.assembly.borrow().stems.len();
        sep.stop();
        let stems: Vec<String> = events
            .iter()
            .filter_map(|e| match e {
                Event::Stem { name, left, .. } if left.len() == 4 => Some(name.clone()),
                _ => None,
            })
            .collect();
        let done = events.iter().any(|e| matches!(e, Event::Done { .. }));
        let errors = events
            .iter()
            .filter(|e| matches!(e, Event::Error { .. }))
            .count();
        assert_eq!(stems, ["bass"], "one Event::Stem for each stem");
        assert!(done, "Event::Done");
        assert_eq!(errors, 0);
        assert_eq!(assembled, 0, "Assembly gave its stems away");
    }

    #[wasm_bindgen_test]
    fn unstored_ends_the_separation_with_its_reason() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let _posts = spy_on_post(&sep.worker);
        assert!(sep.separate(
            arrays(&[0.5], &[0.25]),
            Some("sessions/1792640000000"),
            Sink::None
        ));
        let (reply, _) = Reply::Unstored {
            text: "QuotaExceededError: the disk is full".into(),
        }
        .to_js();
        deliver(&sep.worker, &reply);
        let unstored = sep.take_events().into_iter().find_map(|e| match e {
            Event::Unstored(text) => Some(text),
            _ => None,
        });
        sep.stop();
        assert_eq!(
            unstored.as_deref(),
            Some("QuotaExceededError: the disk is full")
        );
    }

    #[wasm_bindgen_test]
    fn a_flac_reply_reaches_the_page_as_sent() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let parts = js_sys::Array::of1(&Uint8Array::from(&b"fLaC"[..]));
        let sent = web_sys::Blob::new_with_u8_array_sequence(&parts).expect("a blob");
        let (message, _) = Reply::Flac {
            name: "bass.flac".into(),
            file: Encoded::Blob(sent.clone()),
        }
        .to_js();
        deliver(&sep.worker, &message);
        let flac = sep.take_events().into_iter().find_map(|e| match e {
            Event::Flac {
                name,
                file: Encoded::Blob(file),
            } => Some((name, file)),
            _ => None,
        });
        // Before any assert: a failed assert aborts the test.
        sep.stop();
        let (name, file) = flac.expect("an Event::Flac");
        assert_eq!(name, "bass.flac");
        assert!(
            Object::is(&file, &sent),
            "MEM-1: the page made a new file from the FLAC that the worker sent.  \
             Fix: keep the Blob in Event::Flac."
        );
    }

    #[wasm_bindgen_test]
    fn an_alac_reply_reaches_the_page_as_sent() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let parts = js_sys::Array::of1(&Uint8Array::from(&b"ftyp"[..]));
        let sent = web_sys::Blob::new_with_u8_array_sequence(&parts).expect("a blob");
        let (message, _) = Reply::Alac {
            name: "bass.m4a".into(),
            file: Encoded::Blob(sent.clone()),
        }
        .to_js();
        deliver(&sep.worker, &message);
        let alac = sep.take_events().into_iter().find_map(|e| match e {
            Event::Alac {
                name,
                file: Encoded::Blob(file),
            } => Some((name, file)),
            _ => None,
        });
        // Before any assert: a failed assert aborts the test.
        sep.stop();
        assert!(alac.is_some(), "an Event::Alac of the reply");
        let (name, file) = alac.expect("an Event::Alac");
        assert_eq!(name, "bass.m4a");
        assert!(
            Object::is(&file, &sent),
            "MEM-1: the page made a new file from the M4A that the worker sent.  \
             Fix: keep the Blob in Event::Alac."
        );
    }

    /// M4 of `plans/completed/m4a.md`: an AAC reply reaches the page as an
    /// `Event::Aac` with the worker's `Blob`.
    #[wasm_bindgen_test]
    fn an_aac_reply_reaches_the_page_as_sent() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let parts = js_sys::Array::of1(&Uint8Array::from(&b"ftyp"[..]));
        let sent = web_sys::Blob::new_with_u8_array_sequence(&parts).expect("a blob");
        let (message, _) = Reply::Aac {
            name: "bass.m4a".into(),
            file: Encoded::Blob(sent.clone()),
        }
        .to_js();
        deliver(&sep.worker, &message);
        let aac = sep.take_events().into_iter().find_map(|e| match e {
            Event::Aac {
                name,
                file: Encoded::Blob(file),
            } => Some((name, file)),
            _ => None,
        });
        // Before any assert: a failed assert aborts the test.
        sep.stop();
        assert!(aac.is_some(), "an Event::Aac of the reply");
        let (name, file) = aac.expect("an Event::Aac");
        assert_eq!(name, "bass.m4a");
        assert!(
            Object::is(&file, &sent),
            "MEM-1: the page made a new file from the M4A that the worker sent.  \
             Fix: keep the Blob in Event::Aac."
        );
    }

    /// How an encode ended, once it did.
    type End = Rc<RefCell<Option<Result<(), String>>>>;

    /// Starts a stored FLAC encode as the extension does.
    fn start_encode(sep: &Separator) -> End {
        let encoder = sep.encoder();
        let end = End::default();
        let ended = Rc::clone(&end);
        wasm_bindgen_futures::spawn_local(async move {
            let out = "encodes/acme.flac";
            let source = Encode::Stored {
                wav: "saves/1-1.wav".into(),
                frames: 8,
                out: out.into(),
                rate: 44_100,
            };
            let request = Request::Flac { name: None, source };
            let result = encoder.encode(&request, out).await;
            *ended.borrow_mut() = Some(result);
        });
        end
    }

    /// The kinds of the requests in `posts`.
    fn kinds(posts: &js_sys::Array) -> Vec<&'static str> {
        let requests = posted(posts);
        requests.iter().map(|(request, _)| request.kind()).collect()
    }

    /// A page posts to its worker before the worker listens.  So an encode
    /// waits for `alive`, and goes out one time after it.
    #[wasm_bindgen_test]
    async fn an_encode_before_alive_goes_out_after_it() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        sep.worker.set_onerror(None);
        let posts = spy_on_post(&sep.worker);
        let end = start_encode(&sep);
        crate::separation_tests::sleep(20).await;
        let before = kinds(&posts);
        deliver(&sep.worker, &Reply::Alive.to_js().0);
        let after = kinds(&posts);
        let file = Encoded::Stored {
            path: "encodes/acme.flac".into(),
        };
        let name = "acme.flac".into();
        deliver(&sep.worker, &Reply::Flac { name, file }.to_js().0);
        crate::separation_tests::sleep(20).await;
        let end = end.take();
        let second = start_encode(&sep);
        crate::separation_tests::sleep(20).await;
        let later = kinds(&posts);
        sep.stop();
        crate::separation_tests::sleep(20).await;
        assert_eq!(before, [""; 0], "no post before alive");
        assert_eq!(after, ["init", "flac"], "one post after alive");
        assert_eq!(end, Some(Ok(())));
        assert_eq!(later, ["init", "flac", "flac"], "at once when alive");
        assert!(matches!(second.take(), Some(Err(_))));
    }

    /// The encodes of the Save menu wait for `alive` too.  They go out after
    /// it in the order of the calls, together with that of the extension.
    #[wasm_bindgen_test]
    async fn the_encodes_of_the_save_menu_before_alive_go_out_after_it_in_order() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        sep.worker.set_onerror(None);
        let posts = spy_on_post(&sep.worker);
        let source = || Encode::Arrays {
            left: Float32Array::from(&[0.25f32][..]),
            right: Float32Array::from(&[0.5f32][..]),
            rate: Some(44_100),
        };
        sep.encode_mp3("lloyd.mp3", source());
        sep.encode_alac("lloyd.m4a", source());
        let _end = start_encode(&sep);
        crate::separation_tests::sleep(20).await;
        sep.encode_aac("lloyd.m4a", source());
        sep.encode_flac("lloyd.flac", source());
        let before = kinds(&posts);
        deliver(&sep.worker, &Reply::Alive.to_js().0);
        let after = kinds(&posts);
        sep.encode_mp3("lloyd.mp3", source());
        let later = kinds(&posts).split_off(after.len());
        sep.stop();
        assert_eq!(before, [""; 0], "no post before alive");
        assert_eq!(after, ["init", "mp3", "alac", "flac", "aac", "flac"]);
        assert_eq!(later, ["mp3"], "at once when alive");
    }

    /// A stop drops the encodes of the Save menu that wait for `alive`.
    #[wasm_bindgen_test]
    fn a_stop_drops_the_encodes_that_wait_for_alive() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        let posts = spy_on_post(&sep.worker);
        let source = || Encode::Stored {
            wav: "saves/1-1.wav".into(),
            frames: 8,
            out: "saves/1-1.flac".into(),
            rate: 44_100,
        };
        sep.encode_flac("lloyd.flac", source());
        let held = sep.encoder.held.borrow().len();
        sep.stop();
        assert_eq!(held, 1, "the control: the encode waits");
        assert!(sep.encoder.held.borrow().is_empty(), "dropped at the stop");
        sep.encode_flac("lloyd.flac", source());
        deliver(&sep.worker, &Reply::Alive.to_js().0);
        let kinds = kinds(&posts);
        assert!(!kinds.contains(&"flac"), "{kinds:?}");
    }

    /// A worker that ends before `alive` ends the encode that waits for it.
    #[wasm_bindgen_test]
    async fn a_worker_that_ends_before_alive_ends_the_encode() {
        type Ends = (&'static str, fn(Separator));
        let ends: [Ends; 3] = [
            ("stop", |mut sep| sep.stop()),
            ("onerror", |sep| {
                let event = web_sys::Event::new("error").expect("an event");
                let _ = sep.onerror_for_test().call1(&JsValue::NULL, &event);
            }),
            ("drop", drop),
        ];
        for (case, stop) in ends {
            let sep = Separator::new(egui::Context::default()).expect("a worker");
            sep.worker.set_onerror(None);
            let posts = spy_on_post(&sep.worker);
            let end = start_encode(&sep);
            crate::separation_tests::sleep(20).await;
            let waits = end.borrow().is_none();
            stop(sep);
            crate::separation_tests::sleep(20).await;
            assert!(waits, "{case}: the control");
            assert_eq!(
                end.take(),
                Some(Err("The work stopped.".into())),
                "{case}: the end"
            );
            assert_eq!(kinds(&posts), [""; 0], "{case}: no post");
        }
    }

    /// PROTO-1: a reply to the encode that cannot be read ends it, since no
    /// other reply comes.  One of another kind is for the Save menu.
    #[wasm_bindgen_test]
    async fn a_reply_that_cannot_be_read_ends_the_encode() {
        let mut sep = Separator::new(egui::Context::default()).expect("a worker");
        sep.worker.set_onerror(None);
        let _posts = spy_on_post(&sep.worker);
        deliver(&sep.worker, &Reply::Alive.to_js().0);
        let end = start_encode(&sep);
        crate::separation_tests::sleep(20).await;
        let bad = |kind: &str| {
            let message = Object::new();
            Reflect::set(&message, &"type".into(), &kind.into()).expect("set");
            assert!(Reply::from_js(&message).is_err(), "{kind}: the control");
            deliver(&sep.worker, &message);
        };
        bad(kind::MP3);
        crate::separation_tests::sleep(20).await;
        let other = end.borrow().clone();
        bad(kind::FLAC);
        crate::separation_tests::sleep(20).await;
        let end = end.take();
        sep.stop();
        assert_eq!(other, None, "a bad reply for the Save menu");
        assert!(matches!(end, Some(Err(_))), "the encode ended: {end:?}");
    }
}

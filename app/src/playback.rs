//! The reader of the stored lanes (D7 and D9 of
//! `plans/completed/stream-from-storage-m6.md`).  Web only.
//!
//! [`Playback::start`] makes the read-ahead buffer of a song's stored lanes
//! before its player, and starts the reader, an async task on the main
//! thread.  Each turn, the reader asks the buffer for the most wanted block
//! (`ReadAhead::next_read`).  It reads that block's bytes of every stored
//! lane, each lane on its own promise, with `Blob.slice(...).arrayBuffer()`,
//! as M1's spike reads.  It never reads more than one block of a lane at a
//! time.  Then it copies the bytes into the slot (`ReadAhead::fill`).  With
//! no block to read, it waits 10 ms.
//!
//! A read that fails gets the file again (`getFile`) and reads once more.
//! If that fails too, the lane fails: it plays silence from then on, and the
//! page says so.  The reader holds the buffer only through a `Weak`, never
//! across an `await`.  It stops when the buffer is gone or its
//! [`Playback`] is dropped (`StemApp::load_song` drops it first).
//!
//! A growing song (M3 of listen-along) has a [`Growth`].  Its reader gets
//! each lane's `File` again before each block, from the path list, since a
//! `File` keeps the size that it had at `getFile()`.  It clamps each range
//! at the playable edge.  It waits 50 ms before a second try.  Its idle
//! wait ends early at a wake.  It pauses for the move of the stem files.
//! It starts playback once, when it holds the run from frame 0 and the
//! start delay of the link has passed (M4).  It checks the start after
//! each fill and in each idle wait.

use crate::Inbox;
use crate::store_meta::LaneFile;
use eframe::egui;
use engine::SharedParams;
use engine::readahead::ReadAhead;
use engine::source::{BLOCK_FRAMES, StemSource};
use js_sys::{Array, Uint8Array};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Weak};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
// Reads `ranges[2i]..ranges[2i + 1]` of each `File` of `files` (null: no
// read), each on its own promise, so one bad lane does not lose the
// others'.  Gives a Uint8Array, null, or the error's text for each.
export async function pb_read(files, ranges) {
  const got = await Promise.allSettled(files.map((f, i) =>
    f ? f.slice(ranges[2 * i], ranges[2 * i + 1]).arrayBuffer() : Promise.resolve(null)));
  return got.map((r) => r.status === "fulfilled"
    ? (r.value ? new Uint8Array(r.value) : null)
    : String((r.reason && r.reason.name) || r.reason));
}
export function pb_sleep(ms) { return new Promise((r) => setTimeout(r, ms)); }
export function pb_now() { return performance.now(); }
// Logs `prefix` and the SHA-256 of `bytes` in hex, for `?checkreads=1`.
// WebCrypto copies the bytes at the call, so the caller may reuse them.
export function pb_log_digest(bytes, prefix) {
  crypto.subtle.digest("SHA-256", bytes).then((d) =>
    console.info(prefix + Array.from(new Uint8Array(d), (b) => b.toString(16).padStart(2, "0")).join("")));
}
// A waker of the reader of a growing song: `pb_wait` ends at the earlier
// of its timer and `pb_wake`.  A wake with no wait in flight ends the next
// wait at once.  A hidden tab can slow the timer, not the wake.
export function pb_waker() { return { wake: null, woken: false }; }
export function pb_wake(w) { if (w.wake) w.wake(); else w.woken = true; }
export function pb_wait(w, ms) {
  if (w.woken) { w.woken = false; return Promise.resolve(); }
  return new Promise((r) => {
    const done = () => { clearTimeout(t); w.wake = null; w.woken = false; r(); };
    const t = setTimeout(done, ms);
    w.wake = done;
  });
}
"#)]
extern "C" {
    async fn pb_read(files: &Array, ranges: &[f64]) -> JsValue;
    async fn pb_sleep(ms: u32);
    fn pb_now() -> f64;
    fn pb_log_digest(bytes: &Uint8Array, prefix: &str);
    fn pb_waker() -> JsValue;
    fn pb_wake(waker: &JsValue);
    async fn pb_wait(waker: &JsValue, ms: u32);
}

/// The idle wait of a reader, in ms, when no block is due.
pub const IDLE_MS: u32 = 10;
/// The wait before the second try of a lane of a growing song, in ms.
/// Chrome refuses a read of a `File` after a later write, and the write
/// worker writes `src/0.wav` about once a second.
pub const RETRY_MS: u32 = 50;
/// The most time that [`Growth::pause_reads`] waits for a read in flight.
const PAUSE_MOST_MS: f64 = 5_000.0;

/// The automatic start of a growing song.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// The reader sets `playing` when it holds the run from frame 0.
    Armed,
    /// No automatic start comes.  A press of Play or Pause came first, or
    /// the song has none.
    Cancelled,
    Started,
}

/// What the reader of a growing song shares with the page (M3 of
/// listen-along): the path of each stored lane, the waker, the pause for
/// the move of the stem files, the idle wait and the automatic start.
pub struct Growth {
    /// The path of each stored lane, in order.  Empty until the first
    /// sound: the reader then reads nothing.
    paths: RefCell<Vec<String>>,
    waker: JsValue,
    paused: Cell<bool>,
    /// Whether a read is in flight.
    reading: Cell<bool>,
    idle_ms: Cell<u32>,
    start: Cell<Start>,
    /// The first reads of a lane that failed, for tests.
    first_failed: Cell<u64>,
    /// `performance.now()` of the first sound, for the start's log line.
    first_sound: Cell<Option<f64>>,
    /// `performance.now()` before which the automatic start waits (M4).
    /// The link sets it at the first `stored`.
    start_at: Cell<Option<f64>>,
    /// `?checkreads=1`: log each lane of each block that the reader fills.
    check_reads: Cell<bool>,
}

impl Growth {
    /// The shared state of a reader, with the automatic start `start`.
    pub fn new(start: Start) -> Rc<Self> {
        Rc::new(Self {
            paths: RefCell::new(Vec::new()),
            waker: pb_waker(),
            paused: Cell::new(false),
            reading: Cell::new(false),
            idle_ms: Cell::new(IDLE_MS),
            start: Cell::new(start),
            first_failed: Cell::new(0),
            first_sound: Cell::new(None),
            start_at: Cell::new(None),
            check_reads: Cell::new(false),
        })
    }

    /// Sets the path of each stored lane, and wakes the reader.
    pub fn set_paths(&self, paths: Vec<String>) {
        self.paths.replace(paths);
        self.wake();
    }

    pub fn paths(&self) -> Vec<String> {
        self.paths.borrow().clone()
    }

    /// Ends the reader's idle wait now.
    pub fn wake(&self) {
        pb_wake(&self.waker);
    }

    pub fn set_idle_ms(&self, ms: u32) {
        self.idle_ms.set(ms);
    }

    pub fn start(&self) -> Start {
        self.start.get()
    }

    /// A press of Play or Pause: the automatic start does not come.
    pub fn cancel_start(&self) {
        if self.start.get() == Start::Armed {
            self.start.set(Start::Cancelled);
        }
    }

    pub fn first_failed(&self) -> u64 {
        self.first_failed.get()
    }

    pub fn set_first_sound(&self, at_ms: f64) {
        self.first_sound.set(Some(at_ms));
    }

    /// The automatic start waits until `performance.now()` reaches
    /// `at_ms` (M4).  It wakes the reader, which checks the start in its
    /// idle wait too.
    pub fn set_start_at(&self, at_ms: f64) {
        self.start_at.set(Some(at_ms));
        self.wake();
    }

    pub fn start_at(&self) -> Option<f64> {
        self.start_at.get()
    }

    /// With `on`, the reader logs each lane of each block that it fills,
    /// with the SHA-256 of its bytes ([`crate::listen::check_read_line`]).
    pub fn set_check_reads(&self, on: bool) {
        self.check_reads.set(on);
    }

    /// Stops new reads, and waits until no read is in flight (at most
    /// 5 s).  [`Self::resume_reads`] ends the pause.
    pub async fn pause_reads(&self) {
        self.paused.set(true);
        let since = pb_now();
        while self.reading.get() && pb_now() - since < PAUSE_MOST_MS {
            pb_sleep(5).await;
        }
    }

    pub fn resume_reads(&self) {
        self.paused.set(false);
        self.wake();
    }

    /// The reads pause, and no read is in flight, for a test.
    #[cfg(test)]
    pub fn reads_held(&self) -> bool {
        self.paused.get() && !self.reading.get()
    }

    async fn idle(&self) {
        pb_wait(&self.waker, self.idle_ms.get()).await;
    }
}

#[cfg(test)]
thread_local! {
    /// [`Playback::start`] gives `None`, as for lanes over the read-ahead
    /// cap, while a test sets this.
    static REFUSED: Cell<bool> = const { Cell::new(false) };
}

/// Makes [`Playback::start`] give `None` while `refused`, for a test.
#[cfg(test)]
pub fn refuse_for_test(refused: bool) {
    REFUSED.set(refused);
}

/// Whether a test refuses the lanes ([`refuse_for_test`]).
#[cfg(test)]
pub fn refused_for_test() -> bool {
    REFUSED.get()
}

/// One source for each lane of a song, `None` for a lane in memory.
pub type LaneSources = Vec<Option<Arc<dyn StemSource>>>;

/// The reader's read times, for the `playback:` line.
#[derive(Default)]
pub struct Stats {
    pub reads: u64,
    /// The last [`Stats::KEPT`] read times, in ms.
    times: Vec<f64>,
}

impl Stats {
    const KEPT: usize = 8_192;

    fn record(&mut self, ms: f64) {
        if self.times.len() == Self::KEPT {
            self.times.remove(0);
        }
        self.times.push(ms);
        self.reads += 1;
    }

    /// The read time at `fraction` (0.5 for the median) of the times kept.
    pub fn percentile(&self, fraction: f64) -> f64 {
        let mut sorted = self.times.clone();
        sorted.sort_by(f64::total_cmp);
        let Some(last) = sorted.len().checked_sub(1) else {
            return 0.0;
        };
        sorted[((last as f64) * fraction).round() as usize]
    }
}

/// The stored lanes of the shown song: the read-ahead buffer and its
/// reader.  Dropping it stops the reader.
pub struct Playback {
    pub ahead: Arc<ReadAhead>,
    /// The lanes that play from storage, and all the lanes.
    pub stored: usize,
    pub lanes: usize,
    pub stats: Rc<RefCell<Stats>>,
    /// The shared state of a growing song's reader, or `None`.
    pub growth: Option<Rc<Growth>>,
    stop: Rc<Cell<bool>>,
    /// Whether the reader's task runs.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "a test reads it through `Watch`")
    )]
    running: Rc<Cell<bool>>,
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.stop.set(true);
    }
}

/// A weak handle on a [`Playback`]'s buffer and reader, for a test.
#[cfg(test)]
pub struct Watch {
    pub ahead: Weak<ReadAhead>,
    running: Rc<Cell<bool>>,
}

#[cfg(test)]
impl Watch {
    /// Whether the reader's task still runs.
    pub fn reading(&self) -> bool {
        self.running.get()
    }
}

impl Playback {
    /// Makes the read-ahead buffer of the lanes of `files` that are `Some`,
    /// and starts its reader.  Gives the buffer and one source for each
    /// lane, `None` for a memory lane.  `None` when there is no stored lane,
    /// or the stored lanes need more than `MAX_READ_AHEAD_BYTES`: a memory
    /// lane then plays from memory, and a stored lane plays silence (D2 of
    /// the M7 plan).
    ///
    /// With `growth`, the song grows (M3 of listen-along).  The reader then
    /// reads each lane from the path in `growth`, with a new `File` for
    /// each block, and clamps each range at the playable edge.
    pub fn start(
        files: &[Option<LaneFile>],
        names: &[String],
        frames: usize,
        params: Arc<SharedParams>,
        pending: Rc<RefCell<Inbox>>,
        ctx: Option<egui::Context>,
        growth: Option<Rc<Growth>>,
    ) -> Option<(Self, LaneSources)> {
        #[cfg(test)]
        if refused_for_test() {
            return None;
        }
        let stored: Vec<(LaneFile, String)> = files
            .iter()
            .zip(names)
            .filter_map(|(f, n)| f.clone().map(|f| (f, n.clone())))
            .collect();
        if stored.is_empty() {
            return None;
        }
        let formats: Vec<_> = stored.iter().map(|(f, _)| f.format).collect();
        let Some(ahead) = ReadAhead::new(&formats, frames as u64, Arc::clone(&params)) else {
            log::warn!(
                "playback: {} stored lanes need more than the read-ahead buffer holds; they play silence",
                stored.len()
            );
            return None;
        };
        let ahead = Arc::new(ahead);
        let mut from_storage = ahead.sources().into_iter();
        let sources = files
            .iter()
            .map(|f| f.as_ref().and_then(|_| from_storage.next()))
            .collect();
        let stop = Rc::new(Cell::new(false));
        let stats = Rc::new(RefCell::new(Stats::default()));
        let (lane_files, lane_names) = stored.into_iter().unzip();
        let reader = Reader {
            ahead: Arc::downgrade(&ahead),
            files: lane_files,
            names: lane_names,
            stop: Rc::clone(&stop),
            stats: Rc::clone(&stats),
            pending,
            ctx,
            params,
            growth: growth.clone(),
        };
        let running = Rc::new(Cell::new(true));
        let ended = Rc::clone(&running);
        wasm_bindgen_futures::spawn_local(async move {
            reader.run().await;
            ended.set(false);
        });
        let playback = Self {
            stored: formats.len(),
            lanes: files.len(),
            ahead,
            stats,
            growth,
            stop,
            running,
        };
        Some((playback, sources))
    }

    /// A weak handle on the buffer and the reader, for a test.
    #[cfg(test)]
    pub fn watch(&self) -> Watch {
        Watch {
            ahead: Arc::downgrade(&self.ahead),
            running: Rc::clone(&self.running),
        }
    }
}

/// The `playback:` line that the page logs every 2 s while it plays (D9),
/// for a song with `lanes` lanes.  "lanes read" counts the stored lanes
/// that the player read since the last line: those that play.
pub fn line(playback: Option<&Playback>, lanes: usize, held_frames: u64) -> String {
    let (stored, mib, underruns, missed, failed, read_lanes, reads, p50, p99) = match playback {
        Some(p) => {
            let stats = p.stats.borrow();
            (
                p.stored,
                p.ahead.bytes() as f64 / (1 << 20) as f64,
                p.ahead.underruns(),
                p.ahead.missed_lane_frames(),
                p.ahead.failed_lanes(),
                p.ahead.take_lanes_read(),
                stats.reads,
                stats.percentile(0.5),
                stats.percentile(0.99),
            )
        }
        None => (0, 0.0, 0, 0, 0, 0, 0, 0.0, 0.0),
    };
    format!(
        "playback: lanes from storage {stored} of {lanes}, read-ahead {mib:.1} MiB, underruns {underruns} (callbacks), missed lane frames {missed}, held {held_frames} frames, failed lanes {failed}, lanes read {read_lanes}, reads {reads}, read p50 {p50:.1} ms, p99 {p99:.1} ms"
    )
}

struct Reader {
    ahead: Weak<ReadAhead>,
    files: Vec<LaneFile>,
    names: Vec<String>,
    stop: Rc<Cell<bool>>,
    stats: Rc<RefCell<Stats>>,
    pending: Rc<RefCell<Inbox>>,
    ctx: Option<egui::Context>,
    params: Arc<SharedParams>,
    growth: Option<Rc<Growth>>,
}

/// What one read of a lane's block gave.
enum Got {
    Bytes(Uint8Array),
    /// No bytes: the block is past the file's end, or the lane failed.
    Nothing,
    Failed(String),
}

impl Reader {
    async fn run(self) {
        let mut handles = Vec::with_capacity(self.files.len());
        if self.growth.is_none() {
            for file in &self.files {
                handles.push(crate::store::file_handle(&file.path).await);
            }
        }
        loop {
            if self.stop.get() {
                return;
            }
            if let Some(growth) = &self.growth
                && (growth.paused.get() || growth.paths.borrow().len() != self.files.len())
            {
                growth.idle().await;
                continue;
            }
            let (next, failed, edge) = {
                let Some(ahead) = self.ahead.upgrade() else {
                    return;
                };
                let failed: Vec<bool> = (0..self.files.len()).map(|l| ahead.is_failed(l)).collect();
                (ahead.next_read(), failed, ahead.edge())
            };
            let growing = self.params.growing();
            let Some(read) = next else {
                match &self.growth {
                    // M4: the start can wait after the last fill, so the
                    // reader checks it while it idles too.
                    Some(growth) => {
                        if let Some(ahead) = self.ahead.upgrade() {
                            self.start_if_due(growth, &ahead);
                        }
                        growth.idle().await;
                    }
                    None => pb_sleep(IDLE_MS).await,
                }
                continue;
            };
            let growth = self.growth.clone();
            if let Some(growth) = &growth {
                growth.reading.set(true);
                handles = self.growing_files(growth).await;
            }
            let block_first = read.first_frame();
            // A block is never read past the playable edge.
            let frames = BLOCK_FRAMES.min(edge.saturating_sub(read.first_frame()));
            let ranges: Vec<(u64, u64)> = self
                .files
                .iter()
                .map(|f| f.byte_range(read.first_frame(), frames))
                .collect();
            let started = pb_now();
            let mut got = self.read(&handles, &ranges, &failed).await;
            // A read that failed gets the file again, and reads once more.
            for lane in 0..got.len() {
                if let Got::Failed(_) = got[lane] {
                    let path = match &growth {
                        Some(growth) => {
                            growth.first_failed.set(growth.first_failed.get() + 1);
                            pb_sleep(RETRY_MS).await;
                            growth.paths.borrow().get(lane).cloned().unwrap_or_default()
                        }
                        None => self.files[lane].path.clone(),
                    };
                    handles[lane] = crate::store::file_handle(&path).await;
                    let only: Vec<bool> = (0..got.len()).map(|l| l != lane).collect();
                    let again = self.read(&handles, &ranges, &only).await;
                    if let Some(lane_got) = again.into_iter().nth(lane) {
                        got[lane] = lane_got;
                    }
                }
            }
            self.stats.borrow_mut().record(pb_now() - started);
            let ahead = self.ahead.upgrade();
            let (Some(ahead), false) = (ahead, self.stop.get()) else {
                if let Some(growth) = &growth {
                    growth.reading.set(false);
                }
                return;
            };
            for (lane, lane_got) in got.iter().enumerate() {
                if let Got::Failed(why) = lane_got
                    && !ahead.is_failed(lane)
                {
                    self.fail(&ahead, lane, why);
                }
            }
            ahead.fill(read, |slot| {
                for (lane, bytes) in slot.iter_mut().enumerate() {
                    let n = match &got[lane] {
                        Got::Bytes(read) if !ahead.is_failed(lane) => {
                            let n = (read.length() as usize).min(bytes.len());
                            read.subarray(0, n as u32).copy_to(&mut bytes[..n]);
                            n
                        }
                        _ => 0,
                    };
                    bytes[n..].fill(0);
                }
            });
            if let Some(growth) = &growth {
                if growth.check_reads.get() {
                    self.log_reads(growth, block_first, &ranges, &got, (edge, growing));
                }
                growth.reading.set(false);
                self.start_if_due(growth, &ahead);
            }
        }
    }

    /// `?checkreads=1`: logs each lane of the block at `first_frame` that
    /// the reader filled with bytes, with the playable edge of the read and
    /// whether the song grew then.
    fn log_reads(
        &self,
        growth: &Growth,
        first_frame: u64,
        ranges: &[(u64, u64)],
        got: &[Got],
        (edge, growing): (u64, bool),
    ) {
        let block = first_frame / BLOCK_FRAMES;
        for (lane, lane_got) in got.iter().enumerate() {
            if let (Got::Bytes(bytes), Some(&(start, end))) = (lane_got, ranges.get(lane)) {
                let line = crate::listen::check_read_line(
                    block,
                    &self.names[lane],
                    start..end,
                    edge,
                    growing,
                    growth.first_failed(),
                );
                pb_log_digest(bytes, &line);
            }
        }
    }

    /// A new `File` of each lane of a growing song, from its path: a
    /// `File` keeps the size that it had at `getFile()`.
    async fn growing_files(&self, growth: &Growth) -> Vec<Option<web_sys::File>> {
        let paths = growth.paths();
        let mut files = Vec::with_capacity(paths.len());
        for path in &paths {
            files.push(crate::store::file_handle(path).await);
        }
        files
    }

    /// The automatic start: once, when the buffer holds the run from frame
    /// 0 after the first `stored`, and the start delay has passed (M4),
    /// unless Play or Pause came first.  While the song grows, its edge is
    /// a whole number of blocks.  After its end, a capture shorter than one
    /// block has an edge under one block, and starts too (outside review
    /// of the PR, O2).
    fn start_if_due(&self, growth: &Growth, ahead: &ReadAhead) {
        let due = growth.start() == Start::Armed
            && growth.start_at.get().is_none_or(|at| pb_now() >= at)
            && ahead.edge() > 0
            && ahead.holds(0)
            && !self
                .params
                .playing
                .load(std::sync::atomic::Ordering::Relaxed);
        if !due {
            return;
        }
        growth.start.set(Start::Started);
        self.params
            .playing
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let after = growth.first_sound.get().map_or(String::new(), |at| {
            format!(" {:.1} s", (pb_now() - at) / 1_000.0)
        });
        log::info!("listen: the stems start{after} after the first sound");
        if let Some(ctx) = &self.ctx {
            ctx.request_repaint();
        }
    }

    /// Reads the block's range of each lane that is not `skip`ped.
    async fn read(
        &self,
        handles: &[Option<web_sys::File>],
        ranges: &[(u64, u64)],
        skip: &[bool],
    ) -> Vec<Got> {
        let files = Array::new();
        let mut flat = Vec::with_capacity(2 * ranges.len());
        for (lane, (start, end)) in ranges.iter().enumerate() {
            let wanted = !skip[lane] && start < end;
            match (&handles[lane], wanted) {
                (Some(file), true) => files.push(file),
                _ => files.push(&JsValue::NULL),
            };
            flat.push(*start as f64);
            flat.push(*end as f64);
        }
        let results: Array = pb_read(&files, &flat).await.unchecked_into();
        ranges
            .iter()
            .enumerate()
            .map(|(lane, (start, end))| {
                if skip[lane] || start >= end {
                    return Got::Nothing;
                }
                if handles[lane].is_none() {
                    return Got::Failed("the file is missing from browser storage".into());
                }
                let result = results.get(lane as u32);
                if let Some(why) = result.as_string() {
                    return Got::Failed(why);
                }
                let bytes: Uint8Array = result.unchecked_into();
                let expected = end - start;
                if u64::from(bytes.length()) == expected {
                    Got::Bytes(bytes)
                } else {
                    Got::Failed(format!("read {} of {expected} bytes", bytes.length()))
                }
            })
            .collect()
    }

    /// Fails a lane for good: it plays silence, and the page says so once.
    fn fail(&self, ahead: &ReadAhead, lane: usize, why: &str) {
        ahead.fail_lane(lane);
        let name = &self.names[lane];
        log::warn!("playback: lane {name} failed: {why}");
        self.pending.borrow_mut().status = Some(format!(
            "Could not read the {name} lane from browser storage; it plays silent."
        ));
        if let Some(ctx) = &self.ctx {
            ctx.request_repaint();
        }
    }
}

//! The core and the link of a growing song.  Web only.
//!
//! A growing song is a song whose stems play while the worker makes them.
//! The core ([`StemGrowth`]) is the state of the growth of its stems (M1 of
//! `docs/plans/completed/play-while-stemming-files.md`).  It holds the song's
//! controls, the state of the reader, the waveform of each stem, the
//! failed flag and the ready limit.  It names no capture, so it serves
//! each growing song.  The separator's `onmessage` gives it the ready
//! count and the peaks of each `stored`, `done` and each failure.
//!
//! Two callers make a core.  The click of a capture makes one, with its
//! link.  The post of a separation of the open song on the storage path
//! makes one, with no automatic start, as the sink of the job (M3 of
//! `docs/plans/completed/play-while-stemming-files.md`).  The preview lanes
//! of the page draw from it until its stems can play.  Then the live song
//! of the file opens with it (M4 of that plan, `StemApp::open_live_song`).
//!
//! Each growing song ends for its kept song through one function
//! (`StemApp::take_growing_end`).  The lanes of the kept song go on the
//! same player when they can (`StemApp::keep_on_player`, M5 of that plan).
//!
//! A capture whose separation starts at the click of "A browser tab" is
//! the open song from the click: a growing song (M3 of
//! `docs/plans/completed/listen-along.md`).  The link ([`CaptureLink`]) is the
//! state that the capture glue, the separator's `onmessage` and `StemApp`
//! share.  It holds one core, and keeps only the parts of a capture: the
//! first sound, the live edge, the monitor, the start delay, the trim and
//! the end.  None of the capture glue, the separator's `onmessage` and
//! `StemApp` needs an egui frame, so a hidden tab keeps the ready count and
//! the reader going.
//!
//! The link also holds the waveform of the original lane (M2 of
//! graphs-while-live).  The capture glue gives it
//! the kept samples of each block that the backlog accepts.
//!
//! `StemApp` holds the growing state of the shown song as one value
//! ([`LiveSong`]): the link of a capture, or the core of a file that
//! separates, with the song of before (M2 and M4 of
//! `docs/plans/completed/play-while-stemming-files.md`).  A failure of the
//! job shows the song of before again.

use crate::lane_store::LaneStore;
use crate::lanes::Shown;
use crate::playback::{Growth, Start};
use engine::SharedParams;
use engine::readahead::LaneFormat;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
// The monitor's gain node in the capture context, to its output.
export function lg_gain(ctx, value) {
  const gain = new GainNode(ctx, { gain: value });
  gain.connect(ctx.destination);
  return gain;
}
export function lg_set_gain(node, value) {
  if (node) node.gain.value = value;
}
export function lg_now() { return performance.now(); }
export function lg_gain_value(node) { return node ? node.gain.value : NaN; }
"#)]
extern "C" {
    fn lg_gain(ctx: &JsValue, value: f32) -> JsValue;
    fn lg_set_gain(node: &JsValue, value: f32);
    fn lg_now() -> f64;
    #[cfg(test)]
    fn lg_gain_value(node: &JsValue) -> f64;
}

/// The name of the original lane, as `with_original_files` gives it.
const ORIGINAL: &str = "original";

/// The path of each lane file of the capture of session `id`, in the order
/// of the lanes of [`capture_shown`]: each stem's `.part` file, then the
/// capture file.
pub fn capture_lane_paths(id: &str) -> Vec<String> {
    let folder = crate::store::session_folder(id);
    crate::store_meta::growing_lane_paths(&folder, [stem_protocol::capture_path(&folder)])
}

/// The shown song of a growing capture, at the click: the stem lanes of a
/// growing song ([`super::growing_stem_lanes`]), then the lane of the
/// capture file, each of [`super::LIMIT_FRAMES`] frames.  The link and its
/// core hold the waveform of each lane while the song grows.
pub fn capture_shown(store: &Rc<dyn LaneStore>) -> Shown {
    let frames = super::LIMIT_FRAMES;
    let capture = super::growing_lane(
        ORIGINAL,
        LaneFormat::F32,
        stem_protocol::CAPTURE_HEAD_BYTES,
        frames,
        store,
    );
    Shown {
        sample_rate: super::CAPTURE_RATE,
        frames,
        lanes: super::growing_stem_lanes(frames, store)
            .into_iter()
            .chain(std::iter::once(capture))
            .collect(),
        mix_overview: None,
    }
}

/// A gain node at 0 in the capture context `ctx`, to its output: a
/// monitor that plays nothing.
pub fn silent_gain(ctx: &JsValue) -> JsValue {
    lg_gain(ctx, 0.0)
}

/// The time now, `performance.now()` in ms.
pub fn now_ms() -> f64 {
    lg_now()
}

/// The core of one growing song: the state of the growth of its stems.
/// See the module doc.
pub struct StemGrowth {
    /// The growing song's controls, with `growing` true.
    pub params: Arc<SharedParams>,
    /// The reader's path list, waker and automatic start.
    pub growth: Rc<Growth>,
    /// The waveform of each stem: the peaks of each `stored` of the job
    /// (M4 of graphs-while-live).  A failure of the stems removes them.
    /// Unusable peaks suspend them until the job ends.
    stems: RefCell<super::StemOverviews>,
    failed: Cell<bool>,
    /// The most frames that can become ready, or none.  The ready count
    /// never passes it.
    ready_limit: Cell<Option<u64>>,
}

impl StemGrowth {
    /// The core of a song of `lanes` lanes, with its own controls and its
    /// own reader state.  `start` is the automatic start of the song:
    /// `Start::Armed`, or `Start::Cancelled` for a song with none.  It sets
    /// the ready count to 0 and `growing`.  It needs no player and no
    /// shown song.  With `?checkreads=1`, the reader logs each block that
    /// it fills, for `e2e capture-play` and `e2e separate-play`.
    pub fn new(lanes: usize, start: Start) -> Rc<StemGrowth> {
        let params = Arc::new(SharedParams::new(lanes));
        params.set_ready(0);
        params.set_growing(true);
        let growth = Growth::new(start);
        growth.set_check_reads(crate::separator::has_param("checkreads"));
        Rc::new(StemGrowth {
            params,
            growth,
            stems: RefCell::new(super::StemOverviews::new()),
            failed: Cell::new(false),
            ready_limit: Cell::new(None),
        })
    }

    /// The ready count of `frames` of the worker: at most the ready limit.
    fn ready_of(&self, frames: usize) -> u64 {
        let frames = frames as u64;
        self.ready_limit
            .get()
            .map_or(frames, |limit| frames.min(limit))
    }

    /// A `stored` of the job: the stems hold `frames` frames of the `len`
    /// known frames of the song.  `peaks` holds the new peak columns of
    /// each stem of `stems`, or is unusable.  The waveform of each stem
    /// takes its list, by its name.  The ready count becomes `frames`, and
    /// at most the ready limit.  Then the reader wakes.  After a failure,
    /// a `stored` changes nothing.
    ///
    /// Peaks never end the job.  Unusable peaks, and columns that do not
    /// fit `frames`, suspend the stem lanes until the job ends
    /// ([`super::StemOverviews::take`]).  The ready count rises as with
    /// good peaks.
    ///
    /// It gives the line to log, with no prefix
    /// ([`super::StemOverviews::line_after`]): the line of the stem lanes
    /// after new columns, and [`super::suspended_line`] one time for a job.
    pub fn stored(
        &self,
        frames: usize,
        len: usize,
        stems: &[String],
        peaks: &stem_protocol::Peaks,
    ) -> Option<String> {
        if self.failed.get() {
            return None;
        }
        let line = {
            let mut overviews = self.stems.borrow_mut();
            let took = overviews.take(stems, frames, len, peaks);
            overviews.line_after(&took, frames)
        };
        self.params.set_ready(self.ready_of(frames));
        self.growth.wake();
        line
    }

    /// `done` of the job, with its last `stored` as `(frames, len)`.  The
    /// song stops growing at the final frames, and at most at the ready
    /// limit.  A short last `stored` is a failure.  Gives whether the
    /// stems are whole.
    pub fn done(&self, last: Option<(usize, usize)>) -> bool {
        match last {
            Some((frames, len)) if frames == len && !self.failed.get() => {
                self.params.set_ready(self.ready_of(frames));
                self.params.set_growing(false);
                self.growth.wake();
                true
            }
            _ => {
                self.fail();
                false
            }
        }
    }

    /// A failure of the stems: the player pauses and reads no more, and the
    /// stems lose their waveforms.
    pub fn fail(&self) {
        self.failed.set(true);
        self.params.playing.store(false, Relaxed);
        self.params.set_ready(0);
        self.stems.borrow_mut().clear();
    }

    pub fn failed(&self) -> bool {
        self.failed.get()
    }

    /// Sets the ready limit to `frames`, and lowers the ready count to
    /// them.  Each later `stored` and `done` keeps the ready count at or
    /// below them.  After a failure, the ready count is 0, and stays 0.
    pub fn limit_ready(&self, frames: u64) {
        self.ready_limit.set(Some(frames));
        self.params.set_ready(self.params.ready().min(frames));
    }

    /// The ready limit, if one is set.
    pub fn ready_limit(&self) -> Option<u64> {
        self.ready_limit.get()
    }

    /// Gives `f` the waveform of the stem with the name `name`: its whole
    /// columns, its scale, and the frames to draw to.  They are the frames
    /// of the columns, and at most `edge`.  The lanes view gives the
    /// playable edge, so one value ends the fill of the lane, starts its
    /// band and ends its waveform.  While the song grows, the playable edge is a block
    /// boundary at or before the ready count.  After `done`, it is the
    /// ready count.  The ready count is at most the ready limit, and is 0
    /// after a failure.  `f` gets `None` for a name that `STEMS` lacks.
    pub fn stem_wave<R>(
        &self,
        name: &str,
        edge: u64,
        f: impl FnOnce(Option<&super::LaneWave>) -> R,
    ) -> R {
        f(self.stems.borrow().wave_of(name, edge).as_ref())
    }

    /// The cause, while the stem lanes are suspended
    /// ([`super::StemOverviews::suspended`]).
    pub fn stems_suspended(&self) -> Option<String> {
        self.stems.borrow().suspended().map(str::to_string)
    }
}

/// The sink of the job of a growing song: what the separator's `onmessage`
/// and `onerror` call for each reply of the job.  They call it at once,
/// also in a hidden tab, which runs no egui frame.
pub trait JobSink {
    /// A `stored` of the job: the stems hold `frames` frames of the `len`
    /// known frames of the song, with the peaks of each stem of `stems`.
    fn stored(&self, frames: usize, len: usize, stems: &[String], peaks: &stem_protocol::Peaks);

    /// `done` of the job, with its last `stored` as `(frames, len)`.
    /// Gives whether the stems are whole.
    fn done(&self, last: Option<(usize, usize)>) -> bool;

    /// A failure of the stems: an error of the job, or the end of the
    /// worker.
    fn fail(&self);

    /// A `progress` of the job, with `done` chunks, at `at`
    /// (`performance.now()` in ms).
    fn progress(&self, _done: u32, _at: f64) {}

    /// `unstored` of the job, with its reason: a failure.
    fn unstored(&self, _reason: &str) {
        self.fail();
    }
}

/// The columns of each stem of `STEMS` in `core`, for a test.
#[cfg(test)]
pub fn stem_columns(core: &StemGrowth) -> Vec<Vec<(f32, f32)>> {
    stem_protocol::STEMS
        .iter()
        .map(|name| {
            core.stem_wave(name, u64::MAX, |wave| {
                Vec::from(wave.expect("a stem").columns)
            })
        })
        .collect()
}

/// The core is the sink of the job of a growing song with no capture.  It
/// logs its line after "separator: ", as the separator does for a preview.
impl JobSink for StemGrowth {
    fn stored(&self, frames: usize, len: usize, stems: &[String], peaks: &stem_protocol::Peaks) {
        if let Some(line) = StemGrowth::stored(self, frames, len, stems, peaks) {
            log::info!("separator: {line}");
        }
    }

    fn done(&self, last: Option<(usize, usize)>) -> bool {
        StemGrowth::done(self, last)
    }

    fn fail(&self) {
        StemGrowth::fail(self);
    }
}

/// The link of one growing capture: its core, and the state of the
/// capture.  See the module doc.
pub struct CaptureLink {
    /// The core of the growing song: its controls, the state of its
    /// reader, the waveform of each stem, the failed flag and the ready
    /// limit.
    pub core: Rc<StemGrowth>,
    /// The song shown before the click, to show again if the capture keeps
    /// nothing.
    pub earlier: Option<Rc<Shown>>,
    /// The session of the song shown before the click, which the page
    /// names again with it, so Forget stays off for it.
    pub earlier_session: Option<String>,
    /// The name of the song shown before the click, which the page gives
    /// again to "Save" with it (M5).
    pub earlier_name: Option<String>,
    session: RefCell<Option<String>>,
    /// The route of the capture (M4).
    source: super::Source,
    /// The stems play while the song grows ([`super::live_stems`]).
    live_stems: bool,
    gain: RefCell<JsValue>,
    first_sound_ms: Cell<Option<f64>>,
    /// The live edge: the frames that the capture accepted.
    live: Cell<u64>,
    /// The frames of the music at the stop, from the stop on.
    music_at_stop: Cell<Option<u64>>,
    last_stored_ms: Cell<Option<f64>>,
    /// The demixer's step, in frames.
    step: u64,
    /// The times of the `progress` of `done` 0 and of `done` 1 of the job,
    /// `performance.now()` in ms (M4).  Their difference is chunk 0's time.
    chunk_0: Cell<(Option<f64>, Option<f64>)>,
    /// The reason of an `unstored` of the job, for the status of the end.
    unstored: RefCell<Option<String>>,
    ended: Cell<bool>,
    /// The end (Step 5 of the M3 plan): the stop, the end of the stop's
    /// decode, the move of the stems, and the open of the kept song.
    stopped: Cell<bool>,
    decoded: Cell<bool>,
    kept: Cell<bool>,
    ending: Cell<bool>,
    /// The token of the end's open, so a failed open ends the growth.
    end_token: Cell<Option<u64>>,
    /// The waveform of the original lane: the columns of the samples that
    /// the capture accepted, in the order of the file (M2 of
    /// graphs-while-live).  It holds at most 4,096 columns, 32 kB.
    original: RefCell<super::LaneOverview>,
}

impl CaptureLink {
    /// The link of the capture whose growing song has the core `core`.
    /// `earlier` is the song shown before the click, with its session and
    /// its name.  `step` is the demixer's step in frames.  `source` is
    /// the route of the capture.  The stems play while the song grows
    /// unless `core` was made with `Start::Cancelled`.  Then the automatic
    /// start never comes, and Play stays off until the end.
    pub fn new(
        core: Rc<StemGrowth>,
        earlier: Option<Rc<Shown>>,
        earlier_session: Option<String>,
        earlier_name: Option<String>,
        step: u64,
        source: super::Source,
    ) -> Self {
        let live_stems = core.growth.start() != Start::Cancelled;
        Self {
            core,
            earlier,
            earlier_session,
            earlier_name,
            session: RefCell::new(None),
            source,
            live_stems,
            gain: RefCell::new(JsValue::NULL),
            first_sound_ms: Cell::new(None),
            live: Cell::new(0),
            music_at_stop: Cell::new(None),
            last_stored_ms: Cell::new(None),
            step,
            chunk_0: Cell::new((None, None)),
            unstored: RefCell::new(None),
            ended: Cell::new(false),
            stopped: Cell::new(false),
            decoded: Cell::new(false),
            kept: Cell::new(false),
            ending: Cell::new(false),
            end_token: Cell::new(None),
            original: RefCell::new(super::LaneOverview::new()),
        }
    }

    /// Makes the monitor's gain node in the capture context `ctx`, with
    /// gain 0, and gives it, for `Options::monitor`.
    pub fn monitor(&self, ctx: &JsValue) -> JsValue {
        let gain = silent_gain(ctx);
        self.gain.replace(gain.clone());
        gain
    }

    /// The first sound: the capture file of session `id` is open.  The
    /// reader gets the path of each lane.  `at` is the time of the first
    /// sound ([`super::first_sound_ms`]), or now when it is not known.
    pub fn first_sound(&self, id: &str, at: Option<f64>) {
        self.session.replace(Some(id.to_string()));
        let at = at.unwrap_or_else(lg_now);
        self.first_sound_ms.set(Some(at));
        self.core.growth.set_first_sound(at);
        self.core.growth.set_paths(capture_lane_paths(id));
    }

    /// The capture accepted `frames` frames from the worklet, which it
    /// writes to the capture file in order.
    pub fn grow(&self, frames: usize) {
        self.live.set(frames as u64);
    }

    /// The capture accepted the samples `kept` of a block, interleaved
    /// stereo: the waveform of the original lane takes them.  It borrows
    /// the block (MEM-1).
    pub fn put_original(&self, kept: &[f32]) {
        self.original.borrow_mut().put(kept);
    }

    /// Gives `f` the waveform of the original lane: its whole columns, its
    /// scale and the frames to draw to.  Those frames are the frames of the
    /// columns, and at most the ready limit.  The trim sets the ready
    /// limit.  After the trim,
    /// the waveform ends at the last kept frame, or at the last whole
    /// column before it.  Its last line reads the whole column that holds
    /// the last frame of the waveform.  So that line can hold samples of
    /// less than one column after the kept song.
    pub fn original_wave<R>(&self, f: impl FnOnce(&super::LaneWave) -> R) -> R {
        let limit = self.core.ready_limit().unwrap_or(u64::MAX);
        f(&self.original.borrow().wave(limit))
    }

    /// The log line of the waveform of the original lane
    /// ([`super::original_wave_line`]), with the frames that the lane draws
    /// to.  After the trim, they are the frames of [`CaptureLink::original_wave`]:
    /// the last line of the lane can read samples after them.
    pub fn original_wave_line(&self) -> String {
        self.original_wave(|wave| {
            super::original_wave_line(wave.columns.len(), wave.column_frames, wave.frames)
        })
    }

    /// The live edge: the frames that the capture accepted.
    pub fn live(&self) -> u64 {
        self.live.get()
    }

    /// The session of the capture, from its first sound.
    pub fn session(&self) -> Option<String> {
        self.session.borrow().clone()
    }

    /// The stop trimmed the zeros at the end of the capture: the kept song
    /// has `frames` frames (M4).  They become the ready limit of the core
    /// ([`StemGrowth::limit_ready`]): the ready count goes down to them,
    /// and each later `stored` and `done` keeps it there.  The capture glue
    /// calls it before the end of the job, outside egui frames.  From now,
    /// the waveform of the original lane ends at the limit, or at the last
    /// whole column before it.  Its last line reads its whole column.  The
    /// link logs its line once, which `e2e capture-separate` reads.
    pub fn trim(&self, frames: usize) {
        self.core.limit_ready(frames as u64);
        log::info!("{}", self.original_wave_line());
    }

    /// The frames of the kept song after the trim, from the stop on.
    pub fn limit(&self) -> Option<usize> {
        self.core.ready_limit().map(|frames| frames as usize)
    }

    /// A `progress` of the capture's job, with `done` chunks, at `at`
    /// (`performance.now()` in ms).  The separator's `onmessage` calls it
    /// at once, also in a hidden tab.  The link keeps the first times of
    /// `done` 0 and `done` 1 (M4).
    pub fn progress(&self, done: u32, at: f64) {
        let (t0, t1) = self.chunk_0.get();
        match done {
            0 if t0.is_none() => self.chunk_0.set((Some(at), t1)),
            1 if t1.is_none() => self.chunk_0.set((t0, Some(at))),
            _ => {}
        }
    }

    /// The time of chunk 0, in seconds ([`super::chunk_secs`]).
    pub fn chunk_secs(&self) -> Option<f64> {
        let (t0, t1) = self.chunk_0.get();
        super::chunk_secs(t0, t1)
    }

    /// The seconds until the stems start, from chunk 0's time (M4).  After
    /// the first `stored`, the time that the start waits for.  `None`
    /// before `done` 1: the status row then keeps M3's estimate.
    pub fn first_part_secs(&self) -> Option<f64> {
        let now = lg_now();
        if let Some(at) = self.core.growth.start_at() {
            return Some((at - now) / 1_000.0);
        }
        let c = self.chunk_secs()?;
        let since_t1 = self.chunk_0.get().1.map_or(0.0, |t1| (now - t1) / 1_000.0);
        let delay = super::start_delay(Some(c), self.step, super::first_edge(self.step));
        Some(super::first_part_estimate(c, since_t1, delay))
    }

    /// A `stored` of the capture's job.  The core takes it
    /// ([`StemGrowth::stored`]): the peaks, the ready count and the wake of
    /// the reader.  The link logs the line of the core after "listen: ":
    /// the line of the stem lanes after new columns, and
    /// [`super::suspended_line`] one time for a job.
    /// The first `stored` sets the time of the automatic start: now, plus
    /// the start delay of chunk 0's time (M4).  After a failure, a
    /// `stored` changes nothing.
    pub fn stored(
        &self,
        frames: usize,
        len: usize,
        stems: &[String],
        peaks: &stem_protocol::Peaks,
    ) {
        if self.core.failed() {
            return;
        }
        if let Some(line) = self.core.stored(frames, len, stems, peaks) {
            // `e2e capture-separate` reads the line of the stem lanes.
            log::info!("listen: {line}");
        }
        let now = lg_now();
        if self.core.growth.start_at().is_none() {
            let edge = engine::source::playable_edge(u64::MAX, frames as u64, true);
            let c = self.chunk_secs();
            let delay = super::start_delay(c, self.step, edge);
            log::info!("{}", super::start_delay_line(c, delay));
            self.core.growth.set_start_at(now + 1_000.0 * delay);
        }
        self.last_stored_ms.set(Some(now));
        // `e2e capture-play` reads it.
        let after = self.first_sound_ms.get().map(|at| now - at);
        log::info!("{}", super::stored_line(frames, after));
    }

    /// `done` of the capture's job, with its last `stored` as
    /// `(frames, len)`.  The core takes it ([`StemGrowth::done`]): the song
    /// stops growing at the final frames, and a short last `stored` is a
    /// failure.  Gives whether the stems are kept.
    pub fn done(&self, last: Option<(usize, usize)>) -> bool {
        let kept = self.core.done(last);
        if kept {
            self.ended.set(true);
        } else {
            self.unmute_monitor();
        }
        kept
    }

    /// A failure of the stems.  The core takes it ([`StemGrowth::fail`]):
    /// the player pauses and reads no more, and the stems lose their
    /// waveforms.  The original lane keeps its waveform.  The user hears a
    /// tab capture again.
    pub fn fail(&self) {
        self.core.fail();
        self.unmute_monitor();
    }

    /// The capture part of a failure of the stems: the monitor of a tab
    /// capture plays.  The monitor of an input capture stays at 0, since
    /// the output can be the loopback device (M4).
    fn unmute_monitor(&self) {
        if self.source == super::Source::Tab {
            lg_set_gain(&self.gain.borrow(), 1.0);
        }
    }

    /// The route of the capture.
    pub fn source(&self) -> super::Source {
        self.source
    }

    /// Whether the stems play while the song grows.
    pub fn live_stems(&self) -> bool {
        self.live_stems
    }

    /// `unstored` of the job, with its reason: a failure.
    pub fn unstored(&self, reason: &str) {
        self.unstored.replace(Some(reason.to_string()));
        self.fail();
    }

    /// The status of the end after `unstored`, as M2's open says it.
    pub fn unstored_note(&self) -> Option<String> {
        self.unstored
            .borrow()
            .as_deref()
            .map(|why| super::unstored_text(why, false))
    }

    /// Whether `done` came, with the stems kept.
    pub fn ended(&self) -> bool {
        self.ended.get()
    }

    /// The monitor's gain, or `None` with no gain node, for a test.
    #[cfg(test)]
    pub fn gain_value(&self) -> Option<f64> {
        Some(lg_gain_value(&self.gain.borrow())).filter(|v| !v.is_nan())
    }

    /// The capture stopped, with a session.  The music stops at its frames
    /// now, and at most at the live edge, since a hidden tab can give the
    /// frame of the stop late.
    pub fn stop(&self) {
        self.stopped.set(true);
        let music = self.music_frames().min(self.live());
        self.music_at_stop.set(Some(music));
    }

    pub fn stopped(&self) -> bool {
        self.stopped.get()
    }

    /// The stop's decode ended: `meta` has its `decoded` line, or the
    /// decode failed and the open decodes again.
    pub fn set_decoded(&self) {
        self.decoded.set(true);
    }

    /// The stems moved into place, and their overviews are made.
    pub fn set_kept(&self) {
        self.kept.set(true);
    }

    /// Whether the kept song opens now: the stop's decode ended, and the
    /// stems moved or failed.  It gives true once.
    pub fn end_due(&self) -> bool {
        let due = self.stopped.get()
            && self.decoded.get()
            && (self.kept.get() || self.core.failed())
            && !self.ending.get();
        if due {
            self.ending.set(true);
        }
        due
    }

    /// The end's open has the token `token`.
    pub fn set_end_token(&self, token: u64) {
        self.end_token.set(Some(token));
    }

    /// Whether the open of `token` is the end's open.
    pub fn ends_with(&self, token: u64) -> bool {
        self.end_token.get() == Some(token)
    }

    /// The time of the first sound, `performance.now()` in ms.
    pub fn first_sound_ms(&self) -> Option<f64> {
        self.first_sound_ms.get()
    }

    /// The frames of the music since the first sound
    /// ([`super::music_frames`]), or the live edge before it.  After the
    /// stop, the frames at the stop.
    pub fn music_frames(&self) -> u64 {
        if let Some(music) = self.music_at_stop.get() {
            return music;
        }
        self.first_sound_ms
            .get()
            .map_or(self.live(), |at| super::music_frames(lg_now() - at))
    }

    /// The seconds since the last `stored`, or `None` before the first.
    pub fn secs_since_stored(&self) -> Option<f64> {
        self.last_stored_ms.get().map(|at| (lg_now() - at) / 1000.0)
    }

    /// The time of the last `stored`, `performance.now()` in ms.
    pub fn last_stored_ms(&self) -> Option<f64> {
        self.last_stored_ms.get()
    }
}

/// The growing state of the shown song: one value for each kind of growing
/// song.
pub enum LiveSong {
    /// The song of a capture, with its link.
    Capture(Rc<CaptureLink>),
    /// The song of a file, while its separation runs.
    File {
        /// The core of the growing song.
        core: Rc<StemGrowth>,
        /// The song shown before the live song opened, to show again if
        /// the separation gives no stems.  It adds no copy (MEM-1).  The
        /// live song shares the lane of the source that holds the
        /// original.  For several lanes in memory, it holds one new mix.
        /// For several lanes that are not all in memory, its "original"
        /// is the session's mix file, or it has none.
        before: Rc<Shown>,
    },
}

impl LiveSong {
    /// The core of the growing song.
    pub fn core(&self) -> &Rc<StemGrowth> {
        match self {
            LiveSong::Capture(link) => &link.core,
            LiveSong::File { core, .. } => core,
        }
    }

    /// The link of the capture, if the song is a capture's.
    pub fn capture(&self) -> Option<&Rc<CaptureLink>> {
        match self {
            LiveSong::Capture(link) => Some(link),
            LiveSong::File { .. } => None,
        }
    }

    /// The kind of the growing song.
    pub fn grows(&self) -> super::Grows {
        match self {
            LiveSong::Capture(_) => super::Grows::Capture,
            LiveSong::File { .. } => super::Grows::File,
        }
    }
}

/// The link is the sink of a capture's job, with the parts of a capture.
impl JobSink for CaptureLink {
    fn stored(&self, frames: usize, len: usize, stems: &[String], peaks: &stem_protocol::Peaks) {
        CaptureLink::stored(self, frames, len, stems, peaks);
    }

    fn done(&self, last: Option<(usize, usize)>) -> bool {
        CaptureLink::done(self, last)
    }

    fn fail(&self) {
        CaptureLink::fail(self);
    }

    fn progress(&self, done: u32, at: f64) {
        CaptureLink::progress(self, done, at);
    }

    fn unstored(&self, reason: &str) {
        CaptureLink::unstored(self, reason);
    }
}

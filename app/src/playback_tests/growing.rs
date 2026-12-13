//! The reader of a growing song in a browser (Step 3 of
//! `plans/completed/listen-along-m3.md`): stored files that the test grows,
//! moves and fails.

use super::*;
use playback::{Growth, Playback, Start};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const B: u64 = BLOCK_FRAMES;
/// The song's frames while it grows: a stand-in for the capture's limit.
const LIMIT: u64 = 1_000 * B;
const ID: &str = "1792640000123";

#[wasm_bindgen(inline_js = r#"
// Records the range of each slice of a lane file (*.part or *.wav), until
// `gr_ranges`.
let real_slice = null;
let ranges = null;
export function gr_spy_ranges() {
  real_slice = Blob.prototype.slice;
  ranges = [];
  Blob.prototype.slice = function (start, end) {
    if (/\.(part|wav)$/.test(this.name || "")) ranges.push([this.name, start ?? 0, end ?? this.size]);
    return real_slice.apply(this, arguments);
  };
}
export function gr_ranges() { Blob.prototype.slice = real_slice; return ranges; }
// Fails the first read of a slice of the file `name` with
// NotReadableError.  Records the time of that failure, the time of the
// next read of the file, and whether that read is of the same `File`.
let fail = null;
export function gr_fail_once(name) {
  const slice = Blob.prototype.slice;
  const read = Blob.prototype.arrayBuffer;
  fail = { failed_at: -1, next_at: -1, file: null, same: true };
  Blob.prototype.slice = function () {
    const b = slice.apply(this, arguments);
    if (this.name === name) b.__file = this;
    return b;
  };
  Blob.prototype.arrayBuffer = function () {
    if (this.__file) {
      if (fail.failed_at < 0) {
        fail.failed_at = performance.now();
        fail.file = this.__file;
        return Promise.reject(new DOMException("held by a write", "NotReadableError"));
      }
      if (fail.next_at < 0) {
        fail.next_at = performance.now();
        fail.same = this.__file === fail.file;
      }
    }
    return read.call(this);
  };
  fail.restore = () => { Blob.prototype.slice = slice; Blob.prototype.arrayBuffer = read; };
}
export function gr_fail_result() { fail.restore(); return [fail.failed_at, fail.next_at, fail.same]; }
// Keeps the `checkreads:` lines of `console.info` until `gr_check_lines`.
let real_info = null;
let checks = null;
export function gr_spy_checks() {
  real_info = console.info;
  checks = [];
  console.info = (...a) => {
    const line = a.join(" ");
    if (line.startsWith("checkreads:")) checks.push(line);
    real_info(...a);
  };
}
export function gr_check_count() { return checks.length; }
export function gr_check_lines() { console.info = real_info; return checks; }
// Holds the next read of a slice of the file `name` until `gr_release`,
// and counts each read of a slice of a lane file (*.part or *.wav).
let hold = null;
export function gr_hold_next(name) {
  const slice = Blob.prototype.slice;
  const read = Blob.prototype.arrayBuffer;
  hold = { holding: false, release: null, reads: 0 };
  Blob.prototype.slice = function () {
    const b = slice.apply(this, arguments);
    if (/\.(part|wav)$/.test(this.name || "")) b.__lane = this.name;
    return b;
  };
  Blob.prototype.arrayBuffer = function () {
    if (!this.__lane) return read.call(this);
    hold.reads += 1;
    if (this.__lane !== name || hold.release) return read.call(this);
    hold.holding = true;
    return new Promise((r) => {
      hold.release = () => { hold.holding = false; r(read.call(this)); };
    });
  };
  hold.restore = () => { Blob.prototype.slice = slice; Blob.prototype.arrayBuffer = read; };
}
export function gr_holding() { return hold.holding; }
export function gr_lane_reads() { return hold.reads; }
export function gr_release() { if (hold.release) hold.release(); }
export function gr_unhold() { gr_release(); hold.restore(); }
// The SHA-256, in hex, of bytes `start..end` of the file at `path`.
export async function gr_digest(path, start, end) {
  let d = await navigator.storage.getDirectory();
  const parts = path.split("/");
  for (const p of parts.slice(0, -1)) d = await d.getDirectoryHandle(p);
  const f = await (await d.getFileHandle(parts[parts.length - 1])).getFile();
  const h = new Uint8Array(await crypto.subtle.digest("SHA-256", await f.slice(start, end).arrayBuffer()));
  return Array.from(h, (b) => b.toString(16).padStart(2, "0")).join("");
}
"#)]
extern "C" {
    fn gr_spy_ranges();
    fn gr_ranges() -> js_sys::Array;
    fn gr_fail_once(name: &str);
    fn gr_fail_result() -> js_sys::Array;
    fn gr_spy_checks();
    fn gr_check_count() -> u32;
    fn gr_check_lines() -> js_sys::Array;
    fn gr_hold_next(name: &str);
    fn gr_holding() -> bool;
    fn gr_lane_reads() -> u32;
    fn gr_release();
    fn gr_unhold();
    async fn gr_digest(path: &str, start: f64, end: f64) -> JsValue;
}

fn part_path() -> String {
    format!("sessions/{ID}/stems/bass.wav.part")
}

fn wav_path() -> String {
    format!("sessions/{ID}/stems/bass.wav")
}

fn original_path() -> String {
    format!("sessions/{ID}/src/0.wav")
}

/// The original's sample at frame `i`.
fn original(i: usize) -> f32 {
    0.3 * (0.0007 * i as f32).sin()
}

/// A `.part` file of `frames` frames of tone `k`: a header of 44 zero
/// bytes, as the worker writes it, then 16-bit stereo, right = -left.
fn part_file(frames: usize, k: usize) -> Vec<u8> {
    let left = stem_wave(frames, k);
    let mut out = vec![0u8; 44];
    for v in left {
        for side in [v, -v] {
            out.extend(((side * 32_768.0).round() as i16).to_le_bytes());
        }
    }
    out
}

/// The capture file of `frames` frames: 44 header bytes, then f32 stereo.
fn original_file(frames: usize) -> Vec<u8> {
    let samples: Vec<f32> = (0..frames).map(original).collect();
    let mut out = vec![0u8; 44];
    out.extend(interleaved(&samples, &samples));
    out
}

/// Writes the two lane files with `frames` frames, the stem of tone `k`.
async fn plant(frames: usize, k: usize) {
    store::test_write(&part_path(), &part_file(frames, k))
        .await
        .expect("planted");
    store::test_write(&original_path(), &original_file(frames))
        .await
        .expect("planted");
}

/// A growing song of a stem lane and the original, and its reader.
struct Grown {
    playback: Playback,
    sources: playback::LaneSources,
    params: Arc<SharedParams>,
    growth: Rc<Growth>,
}

impl Grown {
    /// Starts the reader with the ready count `ready`.  With `paths`, the
    /// path list names the two files.
    fn start(ready: u64, paths: bool, idle_ms: u32) -> Self {
        let params = Arc::new(SharedParams::new(2));
        params.set_growing(true);
        params.set_ready(ready);
        Self::start_with(params, Growth::new(Start::Armed), paths, idle_ms)
    }

    /// Starts the reader of a song with the controls `params` and the
    /// growth `growth`.
    fn start_with(
        params: Arc<SharedParams>,
        growth: Rc<Growth>,
        paths: bool,
        idle_ms: u32,
    ) -> Self {
        growth.set_idle_ms(idle_ms);
        if paths {
            growth.set_paths(vec![part_path(), original_path()]);
        }
        let lane = |format| {
            Some(LaneFile {
                path: String::new(),
                format,
                data_offset: 44,
                data_frames: LIMIT,
            })
        };
        let files = [
            lane(engine::readahead::LaneFormat::Pcm16),
            lane(engine::readahead::LaneFormat::F32),
        ];
        let names = ["bass".to_string(), "original".to_string()];
        let (playback, sources) = Playback::start(
            &files,
            &names,
            LIMIT as usize,
            Arc::clone(&params),
            Rc::new(RefCell::new(Inbox::default())),
            None,
            Some(Rc::clone(&growth)),
        )
        .expect("a reader");
        Self {
            playback,
            sources,
            params,
            growth,
        }
    }

    fn holds(&self, block: u64) -> bool {
        self.playback.ahead.holds(block)
    }

    fn playing(&self) -> bool {
        self.params.playing.load(Relaxed)
    }

    /// Waits up to `ms` for `done`.  Gives whether it held.
    async fn until(&self, ms: f64, done: impl Fn(&Self) -> bool) -> bool {
        let since = pb_test_now();
        while pb_test_now() - since < ms {
            if done(self) {
                return true;
            }
            pb_test_sleep(10).await;
        }
        done(self)
    }

    /// The samples of lane `lane` at frames `from..from + n`, through its
    /// source.
    fn samples(&self, lane: usize, from: u64, n: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut l, mut r) = (vec![0.0; n], vec![0.0; n]);
        let source = self.sources[lane].as_ref().expect("a stored lane");
        source.read(from, &mut l, &mut r);
        (l, r)
    }

    /// Asserts that blocks `blocks` of the stem hold tone `k`, and of the
    /// original its samples.
    fn assert_blocks(&self, blocks: std::ops::Range<u64>, k: usize) {
        let n = B as usize;
        for block in blocks {
            let from = block * B;
            let tone = stem_wave((from as usize) + n, k).split_off(from as usize);
            let minus: Vec<f32> = tone.iter().map(|v| -v).collect();
            assert_eq!(
                self.samples(0, from, n),
                (tone, minus),
                "stem block {block}"
            );
            let samples: Vec<f32> = (from as usize..from as usize + n).map(original).collect();
            assert_eq!(
                self.samples(1, from, n),
                (samples.clone(), samples),
                "original block {block}"
            );
        }
    }

    fn assert_no_failure(&self) {
        let ahead = &self.playback.ahead;
        assert_eq!(ahead.failed_lanes(), 0, "failed lanes");
        assert_eq!(ahead.underruns(), 0, "underruns");
    }
}

async fn fresh() {
    store::test_remove(&format!("sessions/{ID}")).await;
}

#[wasm_bindgen_test]
async fn a_growing_reader_never_reads_past_the_edge() {
    fresh().await;
    plant(4 * B as usize, 0).await;
    gr_spy_ranges();
    let last = 2 * B + 500;
    let song = Grown::start(last, true, 10);
    let held = song.until(3_000.0, |s| s.holds(0) && s.holds(1)).await;
    pb_test_sleep(100).await;
    let early_block = song.holds(2);
    // After `done`: the edge is the final frames, inside block 2.
    song.params.set_growing(false);
    song.growth.wake();
    let last_held = song.until(3_000.0, |s| s.holds(2)).await;
    let ranges = gr_ranges();
    assert!(held && last_held, "the reader read the blocks");
    assert!(
        !early_block,
        "block 2 was read while the edge was {}",
        2 * B
    );
    let mut reached = 0;
    for range in ranges.iter() {
        let range: js_sys::Array = range.unchecked_into();
        let name = range.get(0).as_string().unwrap_or_default();
        let end = range.get(2).as_f64().unwrap_or(f64::MAX) as u64;
        let per_frame = if name.ends_with(".part") { 4 } else { 8 };
        let edge_byte = 44 + per_frame * last;
        assert!(
            end <= edge_byte,
            "{name}: a read to byte {end}, past {edge_byte}"
        );
        if end == edge_byte {
            reached += 1;
        }
    }
    assert_eq!(reached, 2, "each lane read to the final frames");
    song.assert_no_failure();
    fresh().await;
}

#[wasm_bindgen_test]
async fn a_lane_file_that_grows_after_the_first_file_reads_each_block() {
    fresh().await;
    plant(B as usize, 0).await;
    let song = Grown::start(B, true, 10);
    assert!(song.until(3_000.0, |s| s.holds(0)).await, "block 0");
    plant(3 * B as usize, 0).await;
    song.params.set_ready(3 * B);
    song.growth.wake();
    let held = song.until(3_000.0, |s| s.holds(1) && s.holds(2)).await;
    assert!(held, "blocks 1 and 2");
    song.assert_blocks(0..3, 0);
    assert_eq!(song.growth.first_failed(), 0, "first reads that failed");
    song.assert_no_failure();
    fresh().await;
}

#[wasm_bindgen_test]
async fn a_failed_first_read_tries_again_after_the_wait_with_a_new_file() {
    fresh().await;
    plant(2 * B as usize, 0).await;
    gr_fail_once("bass.wav.part");
    let song = Grown::start(2 * B, true, 10);
    let held = song.until(3_000.0, |s| s.holds(0) && s.holds(1)).await;
    let result = gr_fail_result();
    let (failed_at, next_at) = (
        result.get(0).as_f64().unwrap_or(-1.0),
        result.get(1).as_f64().unwrap_or(-1.0),
    );
    assert!(held, "blocks 0 and 1");
    assert!(
        failed_at >= 0.0 && next_at >= 0.0,
        "{failed_at} then {next_at}"
    );
    assert!(
        next_at - failed_at >= f64::from(playback::RETRY_MS) - 5.0,
        "the second try came {} ms after the failure",
        next_at - failed_at
    );
    assert_eq!(result.get(2).as_bool(), Some(false), "a new File");
    assert_eq!(song.growth.first_failed(), 1);
    song.assert_blocks(0..2, 0);
    song.assert_no_failure();
    fresh().await;
}

#[wasm_bindgen_test]
async fn the_waker_starts_a_read_at_once() {
    fresh().await;
    plant(2 * B as usize, 0).await;
    let song = Grown::start(0, true, 10_000);
    pb_test_sleep(100).await;
    assert!(!song.holds(0), "nothing is ready");
    song.params.set_ready(B);
    song.growth.wake();
    assert!(
        song.until(2_000.0, |s| s.holds(0)).await,
        "the block was not read within 2 s of the wake"
    );
    fresh().await;
}

/// M1 of `plans/completed/play-while-stemming-files.md`: a `stored` of the
/// core of a growing song, with no capture, wakes the reader.  The idle
/// wait of the reader is 10 s, so only a wake reads the block in time.
#[wasm_bindgen_test]
async fn a_stored_of_the_core_starts_a_read_at_once() {
    use crate::listen::growing::StemGrowth;
    fresh().await;
    plant(2 * B as usize, 0).await;
    let core = StemGrowth::new(2, Start::Armed);
    let (params, growth) = (Arc::clone(&core.params), Rc::clone(&core.growth));
    let song = Grown::start_with(params, growth, true, 10_000);
    pb_test_sleep(100).await;
    assert!(!song.holds(0), "nothing is ready");
    let no_peaks = stem_protocol::Peaks::Columns(Vec::new());
    core.stored(B as usize, usize::MAX, &[], &no_peaks);
    assert!(
        song.until(2_000.0, |s| s.holds(0)).await,
        "the block was not read within 2 s of the stored"
    );
    fresh().await;
}

/// M3 of `plans/completed/play-while-stemming-files.md` (D2): a core made with
/// `Start::Cancelled` has no automatic start.  Its reader holds the first
/// block after a `stored`, and the song stays paused.
#[wasm_bindgen_test]
async fn a_core_made_cancelled_does_not_start_by_itself() {
    use crate::listen::growing::StemGrowth;
    fresh().await;
    plant(2 * B as usize, 0).await;
    let core = StemGrowth::new(2, Start::Cancelled);
    assert_eq!(core.growth.start(), Start::Cancelled, "when it is made");
    let (params, growth) = (Arc::clone(&core.params), Rc::clone(&core.growth));
    let song = Grown::start_with(params, growth, true, 10);
    let no_peaks = stem_protocol::Peaks::Columns(Vec::new());
    core.stored(B as usize, usize::MAX, &[], &no_peaks);
    assert!(song.until(3_000.0, |s| s.holds(0)).await, "block 0");
    pb_test_sleep(50).await;
    assert!(!song.playing(), "a start with no press");
    assert_eq!(core.growth.start(), Start::Cancelled, "after the stored");
    fresh().await;
}

#[wasm_bindgen_test]
async fn the_automatic_start_comes_once_after_the_run_from_zero_is_held() {
    fresh().await;
    plant(3 * B as usize, 0).await;
    let song = Grown::start(0, true, 10);
    pb_test_sleep(100).await;
    assert!(!song.playing(), "playing before the first stored");
    song.params.set_ready(B);
    song.growth.wake();
    assert!(song.until(3_000.0, Grown::playing).await, "no start");
    assert!(
        song.holds(0),
        "the start came before the run from 0 was held"
    );
    assert_eq!(song.growth.start(), Start::Started);
    song.params.playing.store(false, Relaxed);
    song.params.set_ready(2 * B);
    song.growth.wake();
    assert!(song.until(3_000.0, |s| s.holds(1)).await, "block 1");
    pb_test_sleep(50).await;
    assert!(!song.playing(), "a second start");
    fresh().await;
}

/// Outside review of the PR, O2: a capture shorter than one block starts
/// by itself after its end.  Its edge stays under one block, since the
/// song no longer grows.
#[wasm_bindgen_test]
async fn a_capture_shorter_than_one_block_starts_after_its_end() {
    fresh().await;
    plant(B as usize / 2, 0).await;
    let song = Grown::start(0, true, 10);
    song.params.set_ready(B / 2);
    song.params.set_growing(false);
    song.growth.wake();
    assert!(
        song.until(3_000.0, Grown::playing).await,
        "no start within 3 s"
    );
    assert_eq!(song.growth.start(), Start::Started);
    song.assert_no_failure();
    fresh().await;
}

/// M4: the automatic start waits for the time that the link sets at the
/// first `stored`.  The reader holds each ready block before that time,
/// then idles, as no later `stored` comes.  So it checks the start while
/// it idles too.
#[wasm_bindgen_test]
async fn the_automatic_start_waits_for_its_time_while_the_reader_idles() {
    fresh().await;
    plant(3 * B as usize, 0).await;
    let song = Grown::start(0, true, 10);
    pb_test_sleep(100).await;
    let at = pb_test_now() + 1_000.0;
    song.growth.set_start_at(at);
    song.params.set_ready(2 * B);
    song.growth.wake();
    let held = song.until(800.0, |s| s.holds(0) && s.holds(1)).await;
    assert!(held, "the ready blocks before the start's time");
    while pb_test_now() < at - 50.0 {
        assert!(!song.playing(), "a start before its time");
        pb_test_sleep(10).await;
    }
    let started = song
        .until(at + 1_000.0 - pb_test_now(), Grown::playing)
        .await;
    assert!(started, "no start within 1 s after its time");
    assert_eq!(song.growth.start(), Start::Started);
    song.assert_no_failure();
    fresh().await;
}

/// Review round 10, finding 10-4: a failure of the stems before the start's
/// time sets the ready count to 0, as `CaptureLink::fail` does.  Block 0 stays
/// held, but the edge is then 0, so no start comes after that time.
#[wasm_bindgen_test]
async fn a_failure_before_the_start_time_gives_no_start() {
    fresh().await;
    plant(3 * B as usize, 0).await;
    let song = Grown::start(0, true, 10);
    pb_test_sleep(100).await;
    let at = pb_test_now() + 1_000.0;
    song.growth.set_start_at(at);
    song.params.set_ready(2 * B);
    song.growth.wake();
    let held = song.until(800.0, |s| s.holds(0)).await;
    assert!(held, "block 0 before the start's time");
    song.params.set_ready(0);
    song.growth.wake();
    while pb_test_now() < at + 500.0 {
        assert!(!song.playing(), "a start after the failure");
        pb_test_sleep(10).await;
    }
    assert!(song.holds(0), "block 0 stays held");
    assert_eq!(song.growth.start(), Start::Armed);
    fresh().await;
}

#[wasm_bindgen_test]
async fn a_press_before_the_automatic_start_cancels_it() {
    fresh().await;
    plant(2 * B as usize, 0).await;
    let song = Grown::start(0, true, 10);
    song.growth.cancel_start();
    song.params.set_ready(B);
    song.growth.wake();
    assert!(song.until(3_000.0, |s| s.holds(0)).await, "block 0");
    pb_test_sleep(50).await;
    assert!(!song.playing(), "a start after a press");
    assert_eq!(song.growth.start(), Start::Cancelled);
    fresh().await;
}

#[wasm_bindgen_test]
async fn the_reader_pauses_for_the_move_of_the_stem_files() {
    fresh().await;
    plant(3 * B as usize, 0).await;
    let song = Grown::start(B, true, 10);
    assert!(song.until(3_000.0, |s| s.holds(0)).await, "block 0");
    song.growth.pause_reads().await;
    let folder = format!("sessions/{ID}/stems");
    assert!(
        store::test_move(&folder, "bass.wav.part", "bass.wav").await,
        "moved"
    );
    // Other bytes in the moved file: a read of the `.wav` gives tone 1.
    store::test_write(&wav_path(), &part_file(3 * B as usize, 1))
        .await
        .expect("written");
    song.growth.set_paths(vec![wav_path(), original_path()]);
    song.growth.resume_reads();
    song.params.set_ready(3 * B);
    song.growth.wake();
    let held = song.until(3_000.0, |s| s.holds(1) && s.holds(2)).await;
    assert!(held, "blocks 1 and 2 after the move");
    song.assert_blocks(1..3, 1);
    song.assert_no_failure();
    fresh().await;
}

/// The pause for the move waits for a read in flight, and no read starts
/// while it holds, even when the ready count grows (review round 2 of M3,
/// finding 2-1).
#[wasm_bindgen_test]
async fn the_pause_waits_for_a_read_in_flight_and_starts_no_read() {
    fresh().await;
    plant(3 * B as usize, 0).await;
    gr_hold_next("bass.wav.part");
    let song = Grown::start(0, true, 10);
    song.params.set_ready(B);
    song.growth.wake();
    let in_flight = song.until(3_000.0, |_| gr_holding()).await;
    let paused = Rc::new(Cell::new(false));
    let (growth, done) = (Rc::clone(&song.growth), Rc::clone(&paused));
    wasm_bindgen_futures::spawn_local(async move {
        growth.pause_reads().await;
        done.set(true);
    });
    pb_test_sleep(200).await;
    let paused_in_flight = paused.get();
    gr_release();
    let paused_after = song.until(2_000.0, |_| paused.get()).await;
    let reads = gr_lane_reads();
    song.params.set_ready(3 * B);
    song.growth.wake();
    pb_test_sleep(200).await;
    let reads_in_pause = gr_lane_reads() - reads;
    let block_1_in_pause = song.holds(1);
    song.growth.resume_reads();
    let held = song.until(3_000.0, |s| s.holds(1) && s.holds(2)).await;
    gr_unhold();
    assert!(in_flight, "no read of the stem was held");
    assert!(!paused_in_flight, "the pause ended with a read in flight");
    assert!(paused_after, "the pause did not end after the read");
    assert_eq!(reads_in_pause, 0, "reads in the pause");
    assert!(!block_1_in_pause, "block 1 was read in the pause");
    assert!(held, "blocks 1 and 2 after the pause");
    song.assert_blocks(0..3, 0);
    song.assert_no_failure();
    fresh().await;
}

#[wasm_bindgen_test]
async fn an_empty_path_list_reads_nothing_and_fails_no_lane() {
    fresh().await;
    plant(2 * B as usize, 0).await;
    gr_spy_ranges();
    let song = Grown::start(2 * B, false, 10);
    pb_test_sleep(300).await;
    let ranges = gr_ranges();
    assert!(!song.holds(0), "a block was read with no path");
    assert_eq!(ranges.length(), 0, "reads with no path");
    assert_eq!(song.playback.ahead.failed_lanes(), 0, "failed lanes");
    assert_eq!(song.growth.paths(), Vec::<String>::new());
    fresh().await;
}

/// `?checkreads=1` of `e2e capture-play` (Step 7 of the M3 plan): each
/// lane of each block that the reader fills logs its range, the edge and
/// the SHA-256 of the bytes that it read.
#[wasm_bindgen_test]
async fn the_check_of_reads_logs_the_hash_of_each_lane_of_each_block() {
    fresh().await;
    plant(3 * B as usize, 0).await;
    gr_spy_checks();
    let song = Grown::start(2 * B + 500, true, 10);
    song.growth.set_check_reads(true);
    let held = song.until(3_000.0, |s| s.holds(0) && s.holds(1)).await;
    let since = pb_test_now();
    while gr_check_count() < 4 && pb_test_now() - since < 3_000.0 {
        pb_test_sleep(10).await;
    }
    let lines: Vec<String> = gr_check_lines()
        .iter()
        .filter_map(|l| l.as_string())
        .collect();
    assert!(held, "the reader read blocks 0 and 1");
    assert_eq!(lines.len(), 4, "2 blocks of 2 lanes: {lines:?}");
    for block in 0..2 {
        for (lane, path, per_frame) in [("bass", part_path(), 4), ("original", original_path(), 8)]
        {
            let bytes = 44 + per_frame * block * B..44 + per_frame * (block + 1) * B;
            let prefix = crate::listen::check_read_line(block, lane, bytes.clone(), 2 * B, true, 0);
            let line = lines.iter().find(|l| l.starts_with(&prefix));
            let want = gr_digest(&path, bytes.start as f64, bytes.end as f64)
                .await
                .as_string()
                .unwrap_or_default();
            assert_eq!(
                line.map(|l| &l[prefix.len()..]),
                Some(want.as_str()),
                "{prefix}: {lines:?}"
            );
        }
    }
    song.assert_no_failure();
}

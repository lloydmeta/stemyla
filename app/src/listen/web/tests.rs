//! Browser tests of the capture (`cargo run -p xtask -- web-test --browser
//! chrome <filter>`).  A `MediaStreamAudioDestinationNode` of a second
//! audio context plays a known source into [`start`].  The write worker is
//! the page-side fake, which keeps a file's blocks in one write stream
//! until `write-end`.  So each test reads the capture file after the
//! capture ends, and decodes it with `engine::decode_bytes`.

use super::*;
use crate::listen::NOTHING_CAPTURED_TEXT;
use crate::store::tests::{spy, stop_spy};
use std::cell::{Cell, RefCell};
use stem_protocol::write::{Outcome, WriteReply, WriteRequest};
use wasm_bindgen_test::*;

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen(inline_js = r#"
// A source of `left` and `right` at `rate` Hz in its own audio context,
// into a MediaStream of two channels.  `lt_play` starts it.
export async function lt_source(left, right, rate) {
  // The samples are views into wasm memory: copy them before any await.
  const ctx = new AudioContext({ sampleRate: rate });
  const buffer = ctx.createBuffer(2, left.length, rate);
  buffer.copyToChannel(left, 0);
  buffer.copyToChannel(right, 1);
  // A bounded wait: Safari can hold the context back for ever (TD-96).
  if (ctx.state !== "running") await Promise.race([ctx.resume(), new Promise((r) => setTimeout(r, 1000))]);
  // No wait for the clock here: a source context that runs long before the
  // capture starts makes the stream drop the start of the sound.  The
  // guard checks a clock, and the wait for `ended` checks this one.
  const runs = ctx.state === "running";
  const src = ctx.createBufferSource();
  src.buffer = buffer;
  const dest = ctx.createMediaStreamDestination();
  dest.channelCount = 2;
  src.connect(dest);
  const source = { ctx, src, stream: dest.stream, ended: false, runs };
  src.onended = () => { source.ended = true; };
  return source;
}
// Whether the source ended.
export function lt_has_ended(source) { return source.ended; }
// A stub of a source whose clock moves `rate` s for each second of wall
// time, for a test of the wait for audio.
export function lt_stub_source(rate) {
  const start = performance.now();
  const ctx = { state: "running", get currentTime() { return ((performance.now() - start) / 1000) * rate; } };
  return { ctx };
}
export function lt_runs(source) { return source.runs; }
// Whether the clock of the source's context stays still for `ms`.
export async function lt_clock_stopped(source, ms) {
  const before = source.ctx.currentTime;
  await new Promise((r) => setTimeout(r, ms));
  return source.ctx.currentTime === before;
}
// Whether `promise` settles within `ms`, as a fulfilment or a rejection.
async function lt_settles(promise, ms) {
  return Promise.race([promise.then(() => true, () => true), new Promise((r) => setTimeout(() => r(false), ms))]);
}
export async function lt_settles_within(promise, ms) { return lt_settles(promise, ms); }
// A promise that never settles, for a test of the bound.
export function lt_never() { return new Promise(() => {}); }
// Suspends the source's context, and gives whether the suspend settled
// within `ms`.  Safari can leave it open for ever (TD-96).
export async function lt_suspend_within(source, ms) { return lt_settles(source.ctx.suspend(), ms); }
// Closes the source's context, and gives whether the close settled within
// `ms`.
export async function lt_close_within(source, ms) { return lt_settles(source.ctx.close(), ms); }
// The state and the clock of the source's context, for a failure message.
export function lt_clock_s(source) { return source.ctx.currentTime; }
export function lt_clock(source) { return `${source.ctx.state}, clock at ${source.ctx.currentTime} s`; }
export function lt_stream(source) { return source.stream; }
export function lt_play(source) { source.src.start(); }
// Closes the source's context, and waits until it is gone.
export async function lt_close(source) { await source.ctx.close().catch(() => {}); }
// Stops the messages of a capture's worklet to the page: no block arrives
// after it.
export function lt_mute_port(graph) { graph.node.port.onmessage = null; }
// Records when the close of `ctx` has ended.  The state is "closed" at
// once, before the context has stopped.
export function lt_spy_close(ctx) {
  const real = ctx.close.bind(ctx);
  ctx.close = () => real().finally(() => { ctx.__lt_closed = true; });
}
// Whether the close of `ctx`, spied by `lt_spy_close`, has ended.
export function lt_closed(ctx) { return ctx.__lt_closed === true; }
// Records each connection of an audio node of the page, until
// `lt_unspy_connects`.
export function lt_spy_connects() {
  if (window.__lt_connects) return;
  window.__lt_connects = [];
  const real = AudioNode.prototype.connect;
  window.__lt_real_connect = real;
  AudioNode.prototype.connect = function (target, ...rest) {
    window.__lt_connects.push([this, target]);
    return real.call(this, target, ...rest);
  };
}
// Puts back the real `connect`, and forgets the recorded nodes, so the
// next tests of the shared page meet no spy and keep no node.
export function lt_unspy_connects() {
  if (window.__lt_real_connect) AudioNode.prototype.connect = window.__lt_real_connect;
  delete window.__lt_real_connect;
  delete window.__lt_connects;
}
// Whether a spy of `lt_spy_connects` is in place, or keeps nodes.
export function lt_connects_spied() {
  const native = Function.prototype.toString.call(AudioNode.prototype.connect).includes("[native code]");
  return !native || window.__lt_connects !== undefined || window.__lt_real_connect !== undefined;
}
// Whether the worklet node of a capture's graph was connected to its
// context's output: the monitor of a capture with no monitor node.
export function lt_plays_to_the_output(graph) {
  const node = graph.node;
  return (window.__lt_connects || []).some(([from, to]) => from === node && to === node.context.destination);
}
// An analyser in `ctx` that plays to its output, for the monitor to play
// to; `lt_peak` gives its peak.
export function lt_analyser_in(ctx) {
  const a = ctx.createAnalyser();
  a.fftSize = 2048;
  a.connect(ctx.destination);
  return a;
}
export function lt_peak(a) {
  const d = new Float32Array(a.fftSize);
  a.getFloatTimeDomainData(d);
  let peak = 0;
  for (const x of d) peak = Math.max(peak, Math.abs(x));
  return peak;
}
// A stream of video only.
export function lt_video_stream() {
  const c = document.createElement("canvas");
  c.width = 16; c.height = 16;
  c.getContext("2d").fillRect(0, 0, 16, 16);
  return c.captureStream();
}
// The audio track of the stream ends, as when the tab's sharing stops.
export function lt_end_track(stream) {
  stream.getAudioTracks()[0].dispatchEvent(new Event("ended"));
}
export function lt_sleep(ms) { return new Promise((r) => setTimeout(r, ms)); }
// The state of a new audio context of the page after at most `ms` of
// waiting for its clock to move, as TD-96's older guards check: "running"
// only when its clock moved.  It waits until the context is gone.
export async function lt_context_state(ms) {
  const ctx = new AudioContext({ sampleRate: 44100 });
  ctx.resume().catch(() => {});
  const end = performance.now() + ms;
  while (ctx.currentTime < 0.05 && performance.now() < end) await new Promise((r) => setTimeout(r, 20));
  const state = ctx.currentTime >= 0.05 ? ctx.state : `${ctx.state}, clock at ${ctx.currentTime}`;
  await ctx.close().catch(() => {});
  return state;
}
export function lt_in_chrome() { return navigator.userAgent.includes("Chrome/"); }
"#)]
extern "C" {
    async fn lt_source(left: &[f32], right: &[f32], rate: u32) -> JsValue;
    fn lt_stream(source: &JsValue) -> JsValue;
    fn lt_play(source: &JsValue);
    fn lt_has_ended(source: &JsValue) -> bool;
    fn lt_stub_source(rate: f64) -> JsValue;
    async fn lt_close(source: &JsValue);
    fn lt_runs(source: &JsValue) -> bool;
    fn lt_clock(source: &JsValue) -> String;
    fn lt_clock_s(source: &JsValue) -> f64;
    async fn lt_clock_stopped(source: &JsValue, ms: u32) -> bool;
    async fn lt_settles_within(promise: &JsValue, ms: u32) -> bool;
    fn lt_never() -> JsValue;
    async fn lt_suspend_within(source: &JsValue, ms: u32) -> bool;
    async fn lt_close_within(source: &JsValue, ms: u32) -> bool;
    fn lt_spy_connects();
    fn lt_unspy_connects();
    fn lt_connects_spied() -> bool;
    fn lt_mute_port(graph: &JsValue);
    fn lt_spy_close(ctx: &JsValue);
    fn lt_closed(ctx: &JsValue) -> bool;
    fn lt_plays_to_the_output(graph: &JsValue) -> bool;
    fn lt_analyser_in(ctx: &JsValue) -> JsValue;
    fn lt_peak(analyser: &JsValue) -> f64;
    fn lt_video_stream() -> JsValue;
    fn lt_end_track(stream: &JsValue);
    async fn lt_sleep(ms: u32);
    async fn lt_context_state(ms: u32) -> JsValue;
    fn lt_in_chrome() -> bool;
}

const RATE: u32 = CAPTURE_RATE;

use crate::listen::holding::{MOST_GLITCH_FRAMES, SETTLE_FRAMES, holding};

/// Options for a test: small blocks, so a block ends soon after a stop.
fn options(limit_frames: usize, silence_frames: usize) -> Options {
    Options {
        limit_frames,
        silence_frames,
        block_frames: 4_096,
        max_waiting: MAX_WAITING_BLOCKS,
        name: "Tab capture 2026-11-28 14-05".into(),
        source: Source::Tab,
        repaint: Rc::new(|| {}),
        monitor: None,
        feed: None,
        link: None,
    }
}

thread_local! {
    /// Each capture that a test started, so the next test can end one that
    /// a failed test left running: a panic runs no destructor in wasm, and
    /// all the tests share one page (finding 3-18 of review round 3).
    static STARTED: RefCell<Vec<Running>> = const { RefCell::new(Vec::new()) };
}

/// Notes a capture that a test started.
fn started(running: &Running) {
    STARTED.with_borrow_mut(|all| all.push(running.clone()));
}

/// Ends what a failed test left: its write client, its spy of `connect`,
/// and each capture that did not finish, which `store::close` would wait for.
pub(crate) async fn end_leftovers() {
    crate::writer::end_test_client();
    lt_unspy_connects();
    let left = STARTED.with_borrow_mut(std::mem::take);
    for running in left {
        // A failed assert can leave the state borrowed, since a panic runs
        // no destructor: then its context stops, and its file ends when a
        // read of the state still works.
        if running.state.try_borrow_mut().is_err() {
            let closing = lc_stop(
                &running.handles.ctx,
                &running.handles.stream,
                &running.handles.graph,
            );
            let _ = wasm_bindgen_futures::JsFuture::from(closing).await;
            let file = running.state.try_borrow().ok().and_then(|s| s.file.clone());
            if let Some(file) = file {
                store::capture_abort(&file).await;
            }
            continue;
        }
        if running.finished().is_none() {
            running.abort().await;
        }
    }
}

/// What a test does when the audio that it waits for did not come in
/// time: it skips only outside Chrome, as Safari holds the audio back
/// (TD-96).  The source's clock moved less than [`HELD_BACK_RATE`] of the
/// time waited, or it stood still for the last 500 ms.
#[derive(Debug, PartialEq, Eq)]
enum LateAudio {
    Skip,
    Fail,
}

/// The most seconds that a held-back source clock moves for each second
/// waited.  A context that runs renders in real time, so its clock moves
/// about 1 s for each second.  In CI run 46213280677 (Safari, attempt 2),
/// a source held back moved 0.055 s in at least 10 s: 0.0055 s a second.
/// The bound lies far from both.  A stopped clock moves 0 s.
const HELD_BACK_RATE: f64 = 0.5;

fn late_audio(
    clock_moved_s: f64,
    waited_s: f64,
    stopped_at_end: bool,
    in_chrome: bool,
) -> LateAudio {
    let held_back = clock_moved_s < HELD_BACK_RATE * waited_s || stopped_at_end;
    if held_back && !in_chrome {
        LateAudio::Skip
    } else {
        LateAudio::Fail
    }
}

/// The wall time added to each wait for audio, for the tasks of the page.
const WALL_SLACK_MS: u32 = 1_000;

/// The wall cap of a wait for `audio_ms` of the source's clock.  A clock
/// at [`HELD_BACK_RATE`] moves `audio_ms` within it, so a clock that is not
/// held back always gives the audio before the cap.
fn wall_cap_ms(audio_ms: u32) -> u32 {
    (f64::from(audio_ms) / HELD_BACK_RATE).ceil() as u32 + WALL_SLACK_MS
}

/// How the source's clock moved in a wait for audio that did not come:
/// the seconds that it moved, the seconds waited, and whether it then
/// stood still for 500 ms.
#[derive(Debug, Clone, Copy)]
struct Clock {
    moved_s: f64,
    waited_s: f64,
    stopped: bool,
}

impl Clock {
    fn late_audio(self, in_chrome: bool) -> LateAudio {
        late_audio(self.moved_s, self.waited_s, self.stopped, in_chrome)
    }
}

impl std::fmt::Display for Clock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the clock moved {:.3} s in {:.1} s, then stood still: {}",
            self.moved_s, self.waited_s, self.stopped
        )
    }
}

/// The end of a wait for audio: the audio came, or it was late, with what
/// the test waited for and how the source's clock moved.
#[must_use]
#[derive(Debug)]
enum Heard {
    Came,
    Late { why: String, clock: Clock },
}

impl Heard {
    /// True when the audio came.  Else it skips the test outside Chrome
    /// when the browser held the audio back: false.  It fails the test in
    /// each other case, with the numbers (TD-96).
    fn came(self) -> bool {
        let Heard::Late { why, clock } = self else {
            return true;
        };
        let why = format!("{why}; {clock}");
        assert_eq!(clock.late_audio(lt_in_chrome()), LateAudio::Skip, "{why}");
        skip_as_the_browser_holds_audio_back(&why);
        false
    }
}

/// Waits until `heard` holds, for audio that the source's clock gives:
/// at most `cap_ms` of wall time.  Give a cap of [`wall_cap_ms`] of the
/// audio that `heard` needs.  At the cap, it reads `what` and measures the
/// source's clock.  It skips and fails nothing: [`Heard::came`] does.
async fn audio_within(
    source: &JsValue,
    cap_ms: u32,
    heard: impl FnMut() -> bool,
    what: impl FnOnce() -> String,
) -> Heard {
    let (clock_at_start, started) = (lt_clock_s(source), js_sys::Date::now());
    if wait_until(heard, cap_ms).await {
        return Heard::Came;
    }
    let why = what();
    let moved_s = lt_clock_s(source) - clock_at_start;
    let waited_s = (js_sys::Date::now() - started) / 1000.0;
    let stopped = lt_clock_stopped(source, 500).await;
    Heard::Late {
        why,
        clock: Clock {
            moved_s,
            waited_s,
            stopped,
        },
    }
}

/// The wait for the end of the source of `frames` frames, in the time of
/// its clock.  Call [`Heard::came`] after the cleanup of the test.
async fn source_ended(source: &JsValue, frames: usize) -> Heard {
    let audio_ms = (frames as u64 * 1_000 / u64::from(RATE)) as u32 + 500;
    audio_within(
        source,
        wall_cap_ms(audio_ms),
        || lt_has_ended(source),
        || {
            format!(
                "the source of {frames} frames did not end: source {}",
                lt_clock(source)
            )
        },
    )
    .await
}

/// The session of `running` within `ms`, or `None` after a skip.  It fails
/// a test where none comes, with the state of the capture and the clock of
/// its source.
async fn session_within(running: &Running, source: &JsValue, ms: u32) -> Option<String> {
    let heard = audio_within(
        source,
        ms,
        || running.session().is_some(),
        || {
            let listening = running.listening();
            let stop = running.state.borrow().stop;
            format!(
                "no session within {ms} ms: {listening:?}, stop {stop:?}, capture context {:?}, source {}",
                running.context_state(),
                lt_clock(source)
            )
        },
    )
    .await;
    if heard.came() {
        running.session()
    } else {
        None
    }
}

/// Polls `condition` every 20 ms until it holds: true.  It gives false
/// after `bound_ms`, so a slow browser cannot hang a test.
async fn wait_until(mut condition: impl FnMut() -> bool, bound_ms: u32) -> bool {
    let end = js_sys::Date::now() + f64::from(bound_ms);
    loop {
        if condition() {
            return true;
        }
        if js_sys::Date::now() >= end {
            return false;
        }
        lt_sleep(20).await;
    }
}

/// A condition that holds after 100 ms gives true before the bound.  A
/// condition that never holds gives false within the bound plus 200 ms.
#[wasm_bindgen_test]
async fn a_bounded_wait_ends_when_its_condition_holds_or_at_its_bound() {
    let start = js_sys::Date::now();
    let held = wait_until(|| js_sys::Date::now() - start >= 100.0, 2_000).await;
    let took = js_sys::Date::now() - start;
    assert!(held, "the condition held after 100 ms");
    assert!(
        (100.0..2_000.0).contains(&took),
        "it ended when the condition held: {took} ms"
    );
    let start = js_sys::Date::now();
    let held = wait_until(|| false, 300).await;
    let took = js_sys::Date::now() - start;
    assert!(!held, "a condition that never holds gives false");
    assert!(
        (300.0..500.0).contains(&took),
        "it ended at the bound: {took} ms"
    );
}

/// A source of `left` and `right` whose audio context runs, or `None`
/// after a skip.  Safari can let the guard's context run, then hold back
/// the source's context (TD-96).  So where the source's context does not
/// run, the test skips only if a new audio context stays suspended too.
async fn running_source(left: &[f32], right: &[f32]) -> Option<JsValue> {
    let source = lt_source(left, right, RATE).await;
    if lt_runs(&source) {
        return Some(source);
    }
    let why = format!("the source's audio context stays {}", lt_clock(&source));
    lt_close(&source).await;
    assert!(
        held_back_now(&why).await,
        "the source's audio context runs, as a new one does: {why}"
    );
    None
}

/// Starts a capture of `source` with `options`.
async fn capture(source: &JsValue, options: Options) -> Running {
    let started_capture = start(context(), lt_stream(source), options).await;
    assert!(started_capture.is_ok(), "{:?}", started_capture.err());
    let running = started_capture.unwrap();
    started(&running);
    running
}

/// Waits up to 10 s for the capture to end its writes.  Else it ends the
/// capture, then fails the test.
async fn finished(running: &Running) -> Finished {
    for _ in 0..500 {
        if let Some(finished) = running.finished() {
            return finished;
        }
        lt_sleep(20).await;
    }
    running.abort().await;
    panic!("the capture did not finish");
}

/// The capture file of `session`, decoded: its left and right channels.
async fn decoded(session: &str) -> (Vec<f32>, Vec<f32>) {
    let path = format!("{}/{}", store::session_folder(session), store::CAPTURE_FILE);
    let bytes = store::test_read(&path).await;
    assert!(bytes.is_some(), "no capture file at {path}");
    let audio = engine::decode_bytes(bytes.unwrap(), Some("wav"));
    assert!(audio.is_ok(), "{:?}", audio.err());
    let audio = audio.unwrap();
    assert_eq!(audio.sample_rate, RATE);
    let mut channels = audio.channels.into_iter();
    let left = channels.next().unwrap_or_default();
    let right = channels.next().unwrap_or_default();
    (left, right)
}

/// Whether the browser holds back each audio context of the page, so no
/// capture can run.  Safari does this in `web-test`: the runner gives
/// `safaridriver` no capabilities, so the page gets Safari's autoplay rule
/// (TD-96).  A context held back in Chrome is a fault, and fails the test.
async fn held_back_by_the_browser() -> bool {
    end_leftovers().await;
    held_back_now("").await
}

/// Whether a new audio context of the page stays suspended now.  Then it
/// skips the test, with `why` before the state of the new context.
async fn held_back_now(why: &str) -> bool {
    let state = lt_context_state(1_000).await.as_string();
    if state.as_deref() == Some("running") {
        return false;
    }
    let why = if why.is_empty() {
        String::new()
    } else {
        format!("{why}; ")
    };
    skip_as_the_browser_holds_audio_back(&format!("{why}a new audio context is {state:?}"));
    true
}

/// Skips a test where the browser holds the page's audio back: Safari in
/// `web-test` (TD-96).  It fails the test in Chrome, which `web-test` runs
/// with audio allowed.
fn skip_as_the_browser_holds_audio_back(why: &str) {
    assert!(
        !lt_in_chrome(),
        "web-test runs Chrome with audio allowed: {why}"
    );
    console_log!("skipped: the browser holds the audio back: {why}");
}

/// The session of a capture that kept one.
fn kept(done: &Finished) -> String {
    assert!(done.session.is_some(), "no session: {done:?}");
    done.session.clone().unwrap_or_default()
}

/// The ids of the stored sessions.
async fn listed() -> Vec<String> {
    store::list().await.into_iter().map(|(id, _)| id).collect()
}

/// The first frame of `left` and `right` with a sample that is not zero.
fn first_sound(left: &[f32], right: &[f32]) -> usize {
    (0..left.len())
        .find(|&i| left[i] != 0.0 || right[i] != 0.0)
        .unwrap_or(left.len())
}

/// A tone of `frames` frames at `level`, with no zero sample.
fn tone(frames: usize, level: f32) -> (Vec<f32>, Vec<f32>) {
    let left = (0..frames)
        .map(|i| level * (0.6 + 0.4 * (i as f32 * 0.05).sin()))
        .collect();
    let right = (0..frames)
        .map(|i| -level * (0.6 + 0.4 * (i as f32 * 0.03).cos()))
        .collect();
    (left, right)
}

/// Plays `left` and `right` through a capture with `options`, then stops
/// it after the source ends: the finished capture.  `None` after a skip,
/// where the browser holds the audio back (TD-96).
async fn play_through(
    left: &[f32],
    right: &[f32],
    options: Options,
) -> Option<(Running, Finished)> {
    let source = running_source(left, right).await?;
    let running = capture(&source, options).await;
    lt_play(&source);
    let ended = source_ended(&source, left.len()).await;
    lt_sleep(200).await;
    running.stop();
    let finished = finished(&running).await;
    lt_close(&source).await;
    // After the capture ended, so a failure leaves nothing running.
    ended.came().then_some((running, finished))
}

/// The capture file holds the source bit for bit from `SETTLE_FRAMES` to
/// the last `END_FRAMES` of the source, and lacks at most `MOST_LOST_TAIL`
/// frames of it (`holding`).  The monitor plays it, and each block that the
/// worklet posts moves its buffer (MEM-2).
#[wasm_bindgen_test]
async fn a_capture_keeps_the_demo_song_bit_for_bit() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let mix = synth::generate().mix;
    let frames = 3 * RATE as usize;
    let (left, right) = (&mix.left[..frames], &mix.right[..frames]);
    let Some(source) = running_source(left, right).await else {
        return;
    };
    // The monitor plays to an analyser that the test reads (finding 2-2).
    let ctx = context();
    let analyser = lt_analyser_in(&ctx);
    let mut monitored = options(usize::MAX, usize::MAX);
    monitored.monitor = Some(analyser.clone());
    let begun = start(ctx, lt_stream(&source), monitored).await;
    assert!(begun.is_ok(), "{:?}", begun.err());
    let running = begun.unwrap();
    started(&running);
    lt_play(&source);
    // The monitor's sound comes in audio time: a fixed 1 s of wall time was
    // not always enough in Safari (CI run 47741702087).
    let monitor_sounded = audio_within(
        &source,
        wall_cap_ms(1_000),
        || lt_peak(&analyser) > 0.0,
        || format!("the monitor plays no sound: peak {}", lt_peak(&analyser)),
    )
    .await;
    let ended = source_ended(&source, frames).await;
    lt_sleep(200).await;
    running.stop();
    let done = finished(&running).await;
    lt_close(&source).await;
    if !(monitor_sounded.came() && ended.came()) {
        return;
    }
    assert_eq!(done.stop, Stop::User);
    assert_eq!(done.text, None);
    let (posts, detached) = running.posts();
    assert!(posts > 1, "{posts} blocks");
    assert!(detached, "MEM-2: each posted block's buffer moved");
    let session = kept(&done);
    let (got_left, got_right) = decoded(&session).await;
    assert_eq!(got_left.len(), done.frames);
    // The audio track between two audio contexts repeats or drops part of a
    // chunk of 10 ms while it starts, can glitch for a chunk once more, also
    // with no other load, and changes the end of the source in each
    // browser's own way (Surprises of `plans/completed/listen-along-m1.md`, and
    // `references/browser-quirks.md`).
    // `holding` (`listen/holding.rs`) gives the bounds that the capture
    // keeps.
    let start = first_sound(left, right) as i64;
    assert!(
        got_left.len() > SETTLE_FRAMES + 64,
        "{} frames",
        got_left.len()
    );
    let held = holding(&got_left, &got_right, left, right, start);
    web_sys::console::log_1(&format!("listen test: the capture holds the source: {held:?}").into());
    // `holding` checks each bound (`listen/holding.rs`).
    assert!(held.is_ok(), "{held:?}");
    store::test_wipe().await;
}

/// Samples above full scale stay in the capture file.  After Chrome's track
/// settles, each frame is the peak, but for one glitch of the track at
/// most: one span of silence of at most `MOST_GLITCH_FRAMES` frames, as
/// `holding` allows.  Chrome 158 gave a chunk of 441 silent frames there
/// in 4 of 5 runs (`references/browser-quirks.md`).  A clipped sample is
/// not silence, so it fails.
#[wasm_bindgen_test]
async fn peaks_above_full_scale_stay() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let frames = 4 * SETTLE_FRAMES;
    let (left, right) = (vec![1.5f32; frames], vec![-1.5f32; frames]);
    let Some((_, done)) = play_through(&left, &right, options(usize::MAX, usize::MAX)).await else {
        return;
    };
    let (got_left, got_right) = decoded(&kept(&done)).await;
    assert!(
        got_left.len() >= 2 * SETTLE_FRAMES,
        "{} frames",
        got_left.len()
    );
    let settled = SETTLE_FRAMES..2 * SETTLE_FRAMES;
    let off: Vec<usize> = settled
        .filter(|&i| got_left[i] != 1.5 || got_right[i] != -1.5)
        .collect();
    let silent = off
        .iter()
        .all(|&i| got_left[i] == 0.0 && got_right[i] == 0.0);
    let one_span = off.windows(2).all(|pair| pair[1] == pair[0] + 1);
    let first = off.first().map(|&i| (i, got_left[i], got_right[i]));
    assert!(
        silent && one_span && off.len() <= MOST_GLITCH_FRAMES,
        "{} frames are not the peak, from {first:?}, of {} frames",
        off.len(),
        got_left.len()
    );
    store::test_wipe().await;
}

/// 1 s of zeros, then a tone: the capture starts at the tone, and the
/// silence flag is up before the tone and down after.
#[wasm_bindgen_test]
async fn the_capture_starts_at_the_first_sound() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let silence = RATE as usize;
    let (tone_left, tone_right) = tone(RATE as usize, 0.5);
    let left: Vec<f32> = vec![0.0; silence].into_iter().chain(tone_left).collect();
    let right: Vec<f32> = vec![0.0; silence].into_iter().chain(tone_right).collect();
    let Some(source) = running_source(&left, &right).await else {
        return;
    };
    let running = capture(&source, options(usize::MAX, RATE as usize / 2)).await;
    lt_play(&source);
    // 0.5 s of zeros reach the capture, or sound: a fixed 800 ms was not
    // always enough in Safari (CI run 46180452504).
    let flagged = audio_within(
        &source,
        wall_cap_ms(2_000),
        || {
            let now = running.listening();
            now.silent || !now.waiting
        },
        || format!("no silence flag: {:?}", running.listening()),
    )
    .await;
    let before = running.listening();
    let ended = source_ended(&source, left.len()).await;
    let after = running.listening();
    running.stop();
    let done = finished(&running).await;
    lt_close(&source).await;
    if !(flagged.came() && ended.came()) {
        return;
    }
    assert!(before.waiting && before.silent, "{before:?}");
    assert!(!after.waiting && !after.silent, "{after:?}");
    let (got_left, got_right) = decoded(&kept(&done)).await;
    assert_eq!(first_sound(&got_left, &got_right), 0);
    assert_eq!(got_left[..100], left[silence..silence + 100]);
    assert_eq!(got_right[..100], right[silence..silence + 100]);
    store::test_wipe().await;
}

/// Zeros only, then the stop: no session.
#[wasm_bindgen_test]
async fn a_capture_of_silence_stores_nothing() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let before = listed().await;
    let zeros = vec![0.0f32; RATE as usize / 2];
    let Some((_, done)) =
        play_through(&zeros, &zeros, options(usize::MAX, RATE as usize / 4)).await
    else {
        return;
    };
    assert_eq!(done.session, None);
    assert_eq!(done.text, Some(NOTHING_CAPTURED_TEXT));
    assert_eq!(listed().await, before, "no session is made");
    assert_eq!(store::test_writes(), 0, "no write is left open");
    store::test_wipe().await;
}

/// The limit: the capture stops at the limit, writes the final header,
/// opens, and says why.
#[wasm_bindgen_test]
async fn the_limit_stops_the_capture() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (left, right) = tone(2 * RATE as usize, 0.25);
    let Some(source) = running_source(&left, &right).await else {
        return;
    };
    let running = capture(&source, options(RATE as usize, usize::MAX)).await;
    lt_play(&source);
    let done = finished(&running).await;
    lt_close(&source).await;
    assert_eq!(done.stop, Stop::Limit);
    assert_eq!(done.text, Some(LIMIT_TEXT));
    assert_eq!(done.frames, RATE as usize);
    let session = kept(&done);
    let path = format!(
        "{}/{}",
        store::session_folder(&session),
        store::CAPTURE_FILE
    );
    let head = store::test_read(&path).await.expect("the file");
    let length = engine::decode::head_length(&head[..44], head.len() as u64);
    assert_eq!(length, engine::decode::HeadLength::Frames(RATE as u64));
    let (got_left, _) = decoded(&session).await;
    assert_eq!(got_left.len(), RATE as usize);
    let decoder = crate::decoder::DecodeClient::new("./no-such-decode-worker.js");
    let opened = crate::open_capture(&session, &decoder, crate::MEMORY_PATH_MAX_FRAMES).await;
    assert!(opened.is_ok(), "{:?}", opened.err());
    store::test_wipe().await;
}

/// M4: a capture of sound, then 5 s of exact zeros, keeps the song to its
/// last sound.  The capture file keeps each byte written, and its final
/// header states the kept frames.  The kept frames hold the source.
#[wasm_bindgen_test]
async fn the_kept_song_ends_at_its_last_sound() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (tone_left, tone_right) = tone(RATE as usize, 0.25);
    let tail = 5 * RATE as usize;
    let left: Vec<f32> = tone_left.iter().copied().chain(vec![0.0; tail]).collect();
    let right: Vec<f32> = tone_right.iter().copied().chain(vec![0.0; tail]).collect();
    let Some((_, done)) = play_through(&left, &right, options(usize::MAX, usize::MAX)).await else {
        return;
    };
    assert_eq!(done.stop, Stop::User);
    assert_eq!(done.text, None);
    let session = kept(&done);
    let path = format!(
        "{}/{}",
        store::session_folder(&session),
        store::CAPTURE_FILE
    );
    let bytes = store::test_read(&path).await.unwrap_or_default();
    let head = engine::wav::HEADER_BYTES;
    assert_eq!(bytes.len(), head + 8 * done.written, "each byte written");
    assert!(
        done.written >= done.frames + tail,
        "{} frames written, {} kept",
        done.written,
        done.frames
    );
    let length = engine::decode::head_length(&bytes[..head], bytes.len() as u64);
    assert_eq!(
        length,
        engine::decode::HeadLength::Frames(done.frames as u64),
        "the final header"
    );
    let sample =
        |i: usize| f32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let frame_is_zero = |f: usize| sample(head + 8 * f) == 0.0 && sample(head + 8 * f + 4) == 0.0;
    assert!(
        !frame_is_zero(done.frames - 1),
        "the last kept frame is sound"
    );
    let sound_after = (done.frames..done.written).find(|&f| !frame_is_zero(f));
    assert_eq!(sound_after, None, "each frame after the kept song is zero");
    let (got_left, got_right) = decoded(&session).await;
    assert_eq!(
        got_left.len(),
        done.frames,
        "the decode stops at the header"
    );
    let held = holding(&got_left, &got_right, &tone_left, &tone_right, 0);
    assert!(held.is_ok(), "{held:?}");
    store::test_wipe().await;
}

/// The end of the track stops the capture, and the song opens.
#[wasm_bindgen_test]
async fn the_end_of_the_track_stops_the_capture() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (left, right) = tone(2 * RATE as usize, 0.25);
    let Some(source) = running_source(&left, &right).await else {
        return;
    };
    let stream = lt_stream(&source);
    lt_spy_connects();
    let running = capture(&source, options(usize::MAX, usize::MAX)).await;
    let plays_to_the_output = lt_plays_to_the_output(&running.graph());
    lt_unspy_connects();
    lt_play(&source);
    lt_sleep(500).await;
    lt_end_track(&stream);
    let done = finished(&running).await;
    lt_close(&source).await;
    // The capture ends only once its context is closed (finding 4-6).
    assert_eq!(
        running.context_state().as_deref(),
        Some("closed"),
        "the capture context, once the capture ended"
    );
    assert_eq!(done.stop, Stop::Ended);
    // The page's capture has no monitor node: it plays to the context's
    // output, so the user hears the tab (finding 3-3 of review round 3).
    assert!(
        plays_to_the_output,
        "the monitor plays to the page's output by default"
    );
    assert!(!lt_connects_spied(), "the spy ends with the test");
    assert_eq!(done.text, None);
    assert!(done.frames > 0);
    let session = kept(&done);
    let decoder = crate::decoder::DecodeClient::new("./no-such-decode-worker.js");
    let opened = crate::open_capture(&session, &decoder, crate::MEMORY_PATH_MAX_FRAMES).await;
    assert!(opened.is_ok(), "{:?}", opened.err());
    store::test_wipe().await;
}

/// A capture whose open fails (a decode worker that fails, and a page
/// decode that refuses the length) stays listed.
#[wasm_bindgen_test]
async fn a_failed_open_of_a_capture_keeps_its_session() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (left, right) = tone(RATE as usize / 2, 0.25);
    let Some((_, done)) = play_through(&left, &right, options(usize::MAX, usize::MAX)).await else {
        return;
    };
    let session = kept(&done);
    let decoder = crate::decoder::DecodeClient::new("./no-such-decode-worker.js");
    let opened = crate::open_capture(&session, &decoder, 10).await;
    assert!(opened.is_err(), "the page decode refuses 10 frames");
    assert!(
        listed().await.contains(&session),
        "the session stays listed"
    );
    store::test_wipe().await;
}

/// MEM-5: each write of the capture gets a whole array: `meta`, the
/// streaming header, the blocks and the final header.
#[wasm_bindgen_test]
async fn capture_writes_pass_whole_arrays() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (left, right) = tone(RATE as usize / 2, 0.25);
    spy();
    let played = play_through(&left, &right, options(usize::MAX, usize::MAX)).await;
    let record = stop_spy();
    let Some((_, done)) = played else {
        return;
    };
    assert!(done.session.is_some());
    let writes: Vec<&str> = record.split(' ').collect();
    assert!(writes.len() >= 4, "{record}");
    assert!(writes.iter().all(|w| *w == "whole"), "{record}");
    store::test_wipe().await;
}

/// No audio track: the key says so for this browser; an audio track
/// removes it.
#[wasm_bindgen_test]
async fn a_pick_with_no_audio_is_kept_for_the_browser() {
    lc_keep(TAB_AUDIO_KEY, None);
    assert_eq!(lc_kept(TAB_AUDIO_KEY), None, "None removes the key");
    let checked = check(&lt_video_stream());
    assert_eq!(checked.tab, TabCheck::NoAudio);
    assert!(no_tab_audio_before());
    let (left, right) = tone(128, 0.25);
    let source = lt_source(&left, &right, RATE).await;
    let checked = check(&lt_stream(&source));
    // Nothing stays open for a later test of the same page.
    lc_stop_tracks(&lt_stream(&source));
    lt_close(&source).await;
    assert_ne!(checked.tab, TabCheck::NoAudio);
    assert!(!no_tab_audio_before());
    assert_eq!(
        lc_kept(TAB_AUDIO_KEY),
        None,
        "an audio track removes the key"
    );
}

/// A request that the scripted port saw.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Seen {
    Block { at: u64, len: u32 },
    End { size: Option<u64> },
    File,
}

/// What the scripted port does with a data block, by its number from 0.
#[derive(Clone, Copy)]
enum Script {
    /// Fails block `n` with a full disk.
    FailAt(usize),
    /// Gives `Gone` at block `n`.
    GoneAt(usize),
    /// Holds the reply of block 0 until `release`.
    Hold,
    /// Says that block `n` and each later block are written, and writes
    /// none of them: the last blocks are lost.
    LoseFrom(usize),
    /// Writes the first half of block `n`, in whole frames, then fails it
    /// with a full disk: a part-written block (outside review of the PR,
    /// O1).
    PartAt(usize),
}

/// A write client whose port records each request, then serves it with
/// the fake writer, except as `script` says.
fn scripted(
    script: Script,
    release: Rc<Cell<bool>>,
) -> (crate::writer::ClientGuard, Rc<RefCell<Vec<Seen>>>) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let data_blocks = Rc::new(Cell::new(0usize));
    let record = seen.clone();
    let serve = Closure::<dyn FnMut(JsValue) -> js_sys::Promise>::new(move |data: JsValue| {
        let (record, data_blocks, release) = (record.clone(), data_blocks.clone(), release.clone());
        wasm_bindgen_futures::future_to_promise(async move {
            let request = WriteRequest::from_js(&data).expect("a write request");
            let mut answer = None;
            match &request {
                WriteRequest::Block {
                    within,
                    rel,
                    at,
                    bytes,
                } => {
                    record.borrow_mut().push(Seen::Block {
                        at: *at,
                        len: bytes.length(),
                    });
                    if *at > 4 {
                        let n = data_blocks.get();
                        data_blocks.set(n + 1);
                        answer = match script {
                            Script::FailAt(at) if n == at => {
                                Some(Outcome::Failed("QuotaExceededError".into()))
                            }
                            Script::GoneAt(at) if n == at => Some(Outcome::Gone),
                            Script::LoseFrom(at) if n >= at => Some(Outcome::Written),
                            Script::PartAt(part) if n == part => {
                                // Half the block, in whole frames of 8 bytes.
                                let half = bytes.length() / 16 * 8;
                                let head = js_sys::Uint8Array::new_with_length(half);
                                head.set(&bytes.subarray(0, half), 0);
                                let part = WriteRequest::Block {
                                    within: within.clone(),
                                    rel: rel.clone(),
                                    at: *at,
                                    bytes: head,
                                };
                                crate::writer::fake::serve(part.to_js().0.into()).await;
                                Some(Outcome::Failed("QuotaExceededError".into()))
                            }
                            Script::Hold if n == 0 => {
                                while !release.get() {
                                    lt_sleep(20).await;
                                }
                                None
                            }
                            _ => None,
                        };
                    }
                }
                WriteRequest::End { size, .. } => {
                    record.borrow_mut().push(Seen::End { size: *size })
                }
                WriteRequest::File { .. } => record.borrow_mut().push(Seen::File),
            }
            Ok(match answer {
                None => crate::writer::fake::serve(data).await,
                Some(outcome) => {
                    let bytes = match request {
                        WriteRequest::Block { bytes, .. } => Some(bytes),
                        _ => None,
                    };
                    let (msg, transfer) = WriteReply::Done { outcome, bytes }.to_js();
                    js_sys::Array::of2(&msg, &transfer).into()
                }
            })
        })
    });
    // The client makes the port at its first write, and listens at once, so
    // the port's `write-ready` is not lost.
    let serve: js_sys::Function = serve.into_js_value().unchecked_into();
    let start = move || Ok(crate::writer::fake::port_with(&serve));
    let guard = crate::writer::use_client(crate::writer::WriteClient::new(start));
    (guard, seen)
}

/// A failed block: the page sends no request after it but the end, with
/// the size so far, removes nothing, and keeps `meta`.  The session is the
/// capture's, to open.
#[wasm_bindgen_test]
async fn a_failed_block_ends_the_capture_and_keeps_its_session() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (_guard, seen) = scripted(Script::FailAt(2), Rc::new(Cell::new(true)));
    let (left, right) = tone(RATE as usize, 0.25);
    let Some((_, done)) = play_through(&left, &right, options(usize::MAX, usize::MAX)).await else {
        return;
    };
    assert_eq!(done.stop, Stop::WriteFailed);
    assert_eq!(done.text, Some(WRITE_FAILED_TEXT));
    let session = kept(&done);
    let seen = seen.borrow().clone();
    // The streaming header, two blocks, the failed one, then the end.
    assert_eq!(seen.len(), 5, "{seen:?}");
    assert_eq!(seen[0], Seen::Block { at: 0, len: 44 });
    let [
        Seen::Block { at: a1, len: l1 },
        Seen::Block { at: a2, len: l2 },
    ] = [&seen[1], &seen[2]].map(Clone::clone)
    else {
        panic!("{seen:?}");
    };
    assert_eq!((a1, a2), (44, 44 + u64::from(l1)));
    assert!(matches!(seen[3], Seen::Block { at, .. } if at == a2 + u64::from(l2)));
    assert_eq!(
        seen[4],
        Seen::End {
            size: Some(a2 + u64::from(l2))
        }
    );
    let meta = format!("{}/meta", store::session_folder(&session));
    assert!(store::test_read(&meta).await.is_some(), "meta stays");
    assert!(
        listed().await.contains(&session),
        "the session stays listed"
    );
    assert_eq!(store::test_writes(), 0);
    store::test_wipe().await;
}

/// `Gone` at a block: the page sends no request after it, and the capture
/// stops.
#[wasm_bindgen_test]
async fn a_gone_session_ends_the_writes() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (_guard, seen) = scripted(Script::GoneAt(1), Rc::new(Cell::new(true)));
    let (left, right) = tone(RATE as usize, 0.25);
    let Some((_running, done)) = play_through(&left, &right, options(usize::MAX, usize::MAX)).await
    else {
        return;
    };
    assert_eq!(done.stop, Stop::Gone);
    assert_eq!(done.session, None);
    assert_eq!(done.text, Some(WRITE_FAILED_TEXT));
    let seen = seen.borrow().clone();
    assert_eq!(
        seen.len(),
        3,
        "the header, a block, then the lost one: {seen:?}"
    );
    assert!(seen.iter().all(|s| matches!(s, Seen::Block { .. })));
    assert_eq!(store::test_writes(), 0);
    // The fake writer keeps the stream of the lost file open.  The clear
    // ends it, here and in the next test when this test ends early
    // (TD-127).
    store::test_wipe().await;
}

/// The backlog: with the first block's reply held, one block more than
/// the most that wait stops the capture.  Each request has its own offset,
/// with no hole, and the file ends with the final header.
#[wasm_bindgen_test]
async fn a_full_backlog_stops_the_capture_with_no_hole() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let release = Rc::new(Cell::new(false));
    let (_guard, seen) = scripted(Script::Hold, release.clone());
    let (left, right) = tone(RATE as usize, 0.25);
    let Some(source) = running_source(&left, &right).await else {
        return;
    };
    let mut small = options(usize::MAX, usize::MAX);
    small.max_waiting = 3;
    let running = capture(&source, small).await;
    lt_play(&source);
    let stopped = audio_within(
        &source,
        wall_cap_ms(2_000),
        || running.state.borrow().stop.is_some(),
        || format!("no stop: {:?}", running.listening()),
    )
    .await;
    // A local, so a failed assert leaves no borrow (finding 4-7).
    let stop = running.state.borrow().stop;
    release.set(true);
    let done = finished(&running).await;
    lt_close(&source).await;
    if !stopped.came() {
        return;
    }
    assert_eq!(stop, Some(Stop::Backlog));
    assert_eq!(done.text, Some(BACKLOG_TEXT));
    let seen = seen.borrow().clone();
    let mut at = 0;
    let mut blocks = 0;
    for s in &seen[..seen.len() - 2] {
        let Seen::Block { at: got, len } = s else {
            panic!("{seen:?}");
        };
        assert_eq!(*got, at, "{seen:?}");
        at += u64::from(*len);
        blocks += 1;
    }
    // The header, the held block and the 3 that waited.
    assert_eq!(blocks, 5, "{seen:?}");
    assert_eq!(seen[seen.len() - 2], Seen::Block { at: 4, len: 40 });
    assert_eq!(seen[seen.len() - 1], Seen::End { size: Some(at) });
    let (got_left, _) = decoded(&kept(&done)).await;
    assert_eq!(got_left.len() as u64, (at - 44) / 8);
    store::test_wipe().await;
}

/// M4: the trim keeps the check of the size at the end.  When the last
/// blocks are lost, the end gives the size of each byte written, and it
/// fails.  This passed before the trim too: it is a kept regression test.
#[wasm_bindgen_test]
async fn lost_last_blocks_still_fail_the_end() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (_guard, seen) = scripted(Script::LoseFrom(8), Rc::new(Cell::new(true)));
    // Sound for 0.5 s (6 blocks), then zeros: the lost blocks hold zeros.
    let (tone_left, tone_right) = tone(RATE as usize / 2, 0.25);
    let tail = RATE as usize;
    let left: Vec<f32> = tone_left.into_iter().chain(vec![0.0; tail]).collect();
    let right: Vec<f32> = tone_right.into_iter().chain(vec![0.0; tail]).collect();
    let Some((_, done)) = play_through(&left, &right, options(usize::MAX, usize::MAX)).await else {
        return;
    };
    assert_eq!(done.stop, Stop::User);
    assert_eq!(done.text, Some(WRITE_FAILED_TEXT), "the end failed");
    let seen = seen.borrow().clone();
    let sent: u64 = seen
        .iter()
        .filter_map(|s| match s {
            Seen::Block { at, len } if *at != 4 => Some(u64::from(*len)),
            _ => None,
        })
        .sum();
    assert!(sent > 44 + 8 * 4_096 * 8, "more than 8 blocks: {seen:?}");
    assert_eq!(
        seen.last(),
        Some(&Seen::End { size: Some(sent) }),
        "the end checks each byte written"
    );
    assert_eq!(sent, 44 + 8 * done.written as u64);
    kept(&done);
    store::test_wipe().await;
}

/// A reset during a capture ends it, and leaves no session and no write
/// that `store::close` would wait for.
#[wasm_bindgen_test]
async fn a_reset_during_a_capture_leaves_late_audio() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let before = listed().await;
    let (left, right) = tone(2 * RATE as usize, 0.25);
    let Some(source) = running_source(&left, &right).await else {
        return;
    };
    let running = capture(&source, options(usize::MAX, usize::MAX)).await;
    lt_play(&source);
    let named = audio_within(
        &source,
        wall_cap_ms(2_000),
        || running.session().is_some(),
        || format!("no session: {:?}", running.listening()),
    )
    .await;
    let session = running.session();
    crate::end_capture_for_reset(Some(running.clone()), crate::reset::Reset::DeleteStored).await;
    lt_close(&source).await;
    if !named.came() {
        return;
    }
    assert_eq!(
        running.context_state().as_deref(),
        Some("closed"),
        "the capture context, after the abort"
    );
    assert!(session.is_some(), "the capture keeps a session");
    assert_eq!(listed().await, before, "no session is left");
    assert_eq!(store::test_writes(), 0, "no write is left open");
    store::test_wipe().await;
}

/// An open that starts after a capture's stop wins over the capture's
/// open: the capture's token is taken at its stop.
#[wasm_bindgen_test]
async fn a_newer_open_wins_over_the_open_of_a_capture() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (left, right) = tone(RATE as usize / 2, 0.25);
    let Some((_, done)) = play_through(&left, &right, options(usize::MAX, usize::MAX)).await else {
        return;
    };
    kept(&done);
    let pending = Rc::new(RefCell::new(crate::Inbox::default()));
    let opens = Rc::new(Cell::new(0));
    let decoder = crate::decoder::DecodeClient::new("./no-such-decode-worker.js");
    let ctx = eframe::egui::Context::default();
    crate::open_finished_capture(
        done,
        None,
        &decoder,
        &pending,
        &ctx,
        &opens,
        crate::MEMORY_PATH_MAX_FRAMES,
    );
    let newer = crate::next_token(&opens);
    pending
        .borrow_mut()
        .put_song(newer, Err(anyhow::anyhow!("a newer open")));
    // The capture's open ends with the list of the sessions.
    for _ in 0..500 {
        if pending.borrow().sessions.is_some() {
            break;
        }
        lt_sleep(20).await;
    }
    assert!(
        pending.borrow().sessions.is_some(),
        "the capture's open ended"
    );
    let shown = pending
        .borrow()
        .song
        .as_ref()
        .map(|(token, song)| (*token, song.is_err()));
    assert_eq!(shown, Some((newer, true)), "the newer open stays");
    store::test_wipe().await;
}

/// A full backlog drops its block and each later one: when the held write
/// ends and the waiting blocks drain, a new block is not written after the
/// gap.  The live count of frames is the count written (finding 1-1 of
/// review round 1).  The blocks go straight to the handler of the
/// worklet's port, whose own blocks are 10 s long, so none comes between.
#[wasm_bindgen_test]
async fn a_block_after_a_full_backlog_is_never_written() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let release = Rc::new(Cell::new(false));
    let (_guard, seen) = scripted(Script::Hold, release.clone());
    let zeros = vec![0.0f32; 128];
    let source = lt_source(&zeros, &zeros, RATE).await;
    let mut small = options(usize::MAX, usize::MAX);
    small.max_waiting = 2;
    small.block_frames = 10 * RATE as usize;
    let running = capture(&source, small).await;
    // The source plays, as in each other capture test: in Safari, each test
    // after a capture of a source that never played failed (Surprises of
    // the M1 plan).
    lt_play(&source);
    let sound = vec![0.25f32; 2 * 4_096];
    // A new array for each block: a write transfers its buffer.
    let feed = || {
        let block = js_sys::Float32Array::from(&sound[..]);
        on_block(&running.state, &running.handles, &block);
    };
    // One in flight (held), two that wait, then one refused.
    for _ in 0..4 {
        feed();
        lt_sleep(20).await;
    }
    // A local, so a failed assert leaves no borrow (finding 4-7).
    let stop = running.state.borrow().stop;
    assert_eq!(stop, Some(Stop::Backlog));
    release.set(true);
    for _ in 0..250 {
        if running.state.borrow().backlog.idle() {
            break;
        }
        lt_sleep(20).await;
    }
    feed();
    let listening = running.listening();
    let done = finished(&running).await;
    lt_close(&source).await;
    let data: Vec<u64> = seen
        .borrow()
        .iter()
        .filter_map(|s| match s {
            Seen::Block { at, len } if *at > 4 => Some(u64::from(*len)),
            _ => None,
        })
        .collect();
    assert_eq!(
        data.len(),
        3,
        "the held block and the two that waited: {:?}",
        seen.borrow()
    );
    assert_eq!(done.frames, 3 * 4_096);
    assert_eq!(
        listening.frames, done.frames,
        "the live count is the count written"
    );
    store::test_wipe().await;
}

/// "Refresh app files and reload" keeps the kept songs, so it keeps a
/// running capture: the session stays, and its file opens with its final
/// header (finding 2-1 of review round 2).
#[wasm_bindgen_test]
async fn a_refresh_during_a_capture_keeps_its_session() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (left, right) = tone(2 * RATE as usize, 0.25);
    let Some(source) = running_source(&left, &right).await else {
        return;
    };
    let running = capture(&source, options(usize::MAX, usize::MAX)).await;
    lt_play(&source);
    let named = audio_within(
        &source,
        wall_cap_ms(2_000),
        || running.session().is_some(),
        || format!("no session: {:?}", running.listening()),
    )
    .await;
    let session = running.session();
    crate::end_capture_for_reset(Some(running.clone()), crate::reset::Reset::RefreshFiles).await;
    lt_close(&source).await;
    if !named.came() {
        return;
    }
    // After the capture ended, so a failure leaves nothing running.
    assert!(session.is_some(), "the capture keeps a session");
    let session = session.unwrap_or_default();
    assert!(listed().await.contains(&session), "the session stays");
    assert_eq!(store::test_writes(), 0, "no write is left open");
    let path = format!(
        "{}/{}",
        store::session_folder(&session),
        store::CAPTURE_FILE
    );
    let file = store::test_read(&path).await;
    assert!(file.is_some(), "the capture file stays");
    let file = file.unwrap_or_default();
    let (got_left, _) = decoded(&session).await;
    assert!(!got_left.is_empty());
    let length = engine::decode::head_length(&file[..44], file.len() as u64);
    assert_eq!(
        length,
        engine::decode::HeadLength::Frames(got_left.len() as u64),
        "the final header"
    );
    store::test_wipe().await;
}

/// A capture is work that a reload loses while it runs and while its writes
/// end.  Then the open of its song is, with no gap.
#[wasm_bindgen_test]
async fn a_capture_is_work_until_its_song_opens() {
    use crate::extension::Unfinished;
    use crate::unfinished_tests::{until_none, work};
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (left, right) = tone(2 * RATE as usize, 0.25);
    let Some(source) = running_source(&left, &right).await else {
        return;
    };
    let running = capture(&source, options(usize::MAX, usize::MAX)).await;
    let mut app = crate::StemApp {
        want_device: false,
        ..crate::StemApp::default()
    };
    app.decoder = crate::decoder::DecodeClient::new("./no-such-decode-worker.js");
    app.pending.borrow_mut().listen_started = Some(Ok(running.clone()));
    let quiet = work(&mut app);
    lt_play(&source);
    let named = audio_within(
        &source,
        wall_cap_ms(2_000),
        || running.session().is_some(),
        || format!("no session: {:?}", running.listening()),
    )
    .await;
    running.stop();
    let to_the_end = until_none(&mut app).await;
    lt_close(&source).await;
    let (shown, session) = (app.session.clone(), running.session());
    app.load_demo();
    store::test_wipe().await;
    assert_eq!(quiet, [Unfinished::Capture]);
    if !named.came() {
        return;
    }
    let kinds = [vec![Unfinished::Capture], vec![Unfinished::Opening], vec![]];
    assert_eq!(to_the_end, kinds);
    assert!(shown.is_some() && shown == session, "{shown:?}");
}

/// A capture whose state a failed assert left borrowed does not make the
/// next test's cleanup panic: the cleanup closes its context and ends its
/// file (findings 4-7, 5-2 and 5-4).
#[wasm_bindgen_test]
#[expect(
    clippy::await_holding_refcell_ref,
    reason = "the test holds a borrow across the cleanup, as a failed assert leaves one"
)]
async fn the_cleanup_skips_a_capture_whose_state_is_borrowed() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (left, right) = tone(2 * RATE as usize, 0.25);
    let Some(source) = running_source(&left, &right).await else {
        return;
    };
    let running = capture(&source, options(usize::MAX, usize::MAX)).await;
    lt_play(&source);
    let Some(session) = session_within(&running, &source, 10_000).await else {
        running.abort().await;
        lt_close(&source).await;
        return;
    };
    // No block arrives after this, and no write is in flight, so the held
    // borrow meets no handler of the capture.
    lt_mute_port(&running.graph());
    for _ in 0..250 {
        if running.state.borrow().backlog.idle() {
            break;
        }
        lt_sleep(20).await;
    }
    lt_spy_close(&running.handles.ctx);
    let held = running.state.borrow();
    end_leftovers().await;
    // Read before the abort below, which ends the capture anyway.
    let state = running.context_state();
    let closed = lt_closed(&running.handles.ctx);
    let writes = store::test_writes();
    let file_gone = store::capture_source(&session).await.is_none();
    drop(held);
    running.abort().await;
    lt_close(&source).await;
    assert_eq!(
        state.as_deref(),
        Some("closed"),
        "the cleanup closes the context"
    );
    assert!(closed, "the cleanup waits for the close (finding 5-2)");
    assert_eq!(writes, 0, "the cleanup ends the capture file (finding 5-4)");
    assert!(file_gone, "the cleanup removes the capture file");
    store::test_wipe().await;
}

/// When a failed assert left the state borrowed for a change, the cleanup
/// still waits for the close of the capture's context (finding 5-2).
#[wasm_bindgen_test]
#[expect(
    clippy::await_holding_refcell_ref,
    reason = "the test holds a borrow across the cleanup, as a failed assert leaves one"
)]
async fn the_cleanup_waits_for_the_close_of_a_capture_borrowed_for_a_change() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let zeros = vec![0.0f32; 128];
    let Some(source) = running_source(&zeros, &zeros).await else {
        return;
    };
    let running = capture(&source, options(usize::MAX, usize::MAX)).await;
    lt_mute_port(&running.graph());
    // The source plays, as in each other capture test: in Safari, each test
    // after a capture of a source that never played failed (Surprises of
    // the M1 plan).
    lt_play(&source);
    lt_spy_close(&running.handles.ctx);
    let held = running.state.borrow_mut();
    end_leftovers().await;
    let closed = lt_closed(&running.handles.ctx);
    drop(held);
    running.abort().await;
    lt_close(&source).await;
    assert!(closed, "the cleanup waits for the close");
    store::test_wipe().await;
}

/// A wait for audio skips only outside Chrome, where the source's clock
/// stopped (finding 7-8) or moved far less than the time waited, as in CI
/// run 46213280677 (the intent review of M2).  A clock that ran and then
/// stopped skips too (finding 6-2).
#[wasm_bindgen_test]
fn late_audio_skips_only_for_a_held_back_clock_outside_chrome() {
    assert_eq!(
        late_audio(0.0, 10.0, false, false),
        LateAudio::Skip,
        "stopped"
    );
    assert_eq!(
        late_audio(0.055, 10.0, false, false),
        LateAudio::Skip,
        "CI run 46213280677: the clock crept"
    );
    assert_eq!(
        late_audio(4.9, 10.0, false, false),
        LateAudio::Skip,
        "under the bound"
    );
    assert_eq!(
        late_audio(5.0, 10.0, false, false),
        LateAudio::Fail,
        "at the bound"
    );
    assert_eq!(
        late_audio(9.9, 10.0, false, false),
        LateAudio::Fail,
        "it runs"
    );
    assert_eq!(
        late_audio(0.0, 10.0, false, true),
        LateAudio::Fail,
        "Chrome"
    );
    assert_eq!(
        late_audio(0.055, 10.0, false, true),
        LateAudio::Fail,
        "Chrome"
    );
    // A clock that runs for most of the wait and then stops (finding 6-2 of
    // review round 6).  No CI run has shown this shape yet.
    assert_eq!(
        late_audio(7.0, 10.0, true, false),
        LateAudio::Skip,
        "it ran, then stopped"
    );
    assert_eq!(
        late_audio(7.0, 10.0, true, true),
        LateAudio::Fail,
        "it ran, then stopped, in Chrome"
    );
}

/// The wait for audio with a stub clock.  Audio that comes gives `Came`.
/// A clock at a tenth of real time, as in CI run 47654817583, gives a
/// skip outside Chrome.  A capture that stalls while the clock runs in real
/// time gives a failure in each browser.  A stopped clock skips outside
/// Chrome.
#[wasm_bindgen_test]
async fn a_wait_for_audio_skips_a_slow_clock_and_fails_a_stall() {
    let normal = lt_stub_source(1.0);
    let came = audio_within(&normal, 300, || true, String::new).await;
    assert!(matches!(came, Heard::Came), "{came:?}");
    let late = |heard: Heard| match heard {
        Heard::Came => panic!("the audio came"),
        Heard::Late { why, clock } => (why, clock),
    };
    let (why, stalled) = late(audio_within(&normal, 600, || false, || "stalled".into()).await);
    assert_eq!(why, "stalled");
    assert!(stalled.moved_s >= 0.5, "{stalled}");
    assert!(
        (0.6..1.0).contains(&stalled.waited_s),
        "the wait ends at its cap: {stalled}"
    );
    assert!(!stalled.stopped, "{stalled}");
    assert_eq!(stalled.late_audio(false), LateAudio::Fail, "{stalled}");
    assert_eq!(stalled.late_audio(true), LateAudio::Fail, "{stalled}");

    let slow = lt_stub_source(0.1);
    let (_, slow) = late(audio_within(&slow, 600, || false, String::new).await);
    assert!(slow.moved_s < 0.1, "{slow}");
    assert!(!slow.stopped, "{slow}");
    assert_eq!(slow.late_audio(false), LateAudio::Skip, "{slow}");
    assert_eq!(slow.late_audio(true), LateAudio::Fail, "{slow}");

    let stopped = lt_stub_source(0.0);
    let (_, stopped) = late(audio_within(&stopped, 300, || false, String::new).await);
    assert!(stopped.stopped, "{stopped}");
    assert_eq!(stopped.late_audio(false), LateAudio::Skip, "{stopped}");
    assert_eq!(stopped.late_audio(true), LateAudio::Fail, "{stopped}");
}

/// A clock at [`HELD_BACK_RATE`] moves the audio of each wait, and 0.5 s
/// more, within the wall cap: so only a held-back clock can miss it.
#[wasm_bindgen_test]
fn a_clock_at_the_bound_gives_the_audio_within_the_wall_cap() {
    for audio_ms in [500, 1_000, 2_000, 2_500, 3_500, 6_000] {
        let moved_ms = HELD_BACK_RATE * f64::from(wall_cap_ms(audio_ms));
        assert!(
            moved_ms >= f64::from(audio_ms) + 500.0,
            "{audio_ms} ms of audio: {moved_ms} ms at the bound"
        );
    }
    assert_eq!(wall_cap_ms(2_000), 5_000);
    assert_eq!(wall_cap_ms(6_000), 13_000);
}

/// The clock of a suspended source stays still, and the clock of a running
/// one moves.
#[wasm_bindgen_test]
async fn a_suspended_source_has_a_stopped_clock() {
    let zeros = vec![0.0f32; 128];
    let source = lt_source(&zeros, &zeros, RATE).await;
    // Safari with the audio held back leaves the suspend of a context that
    // never ran open for ever (finding 11-1).
    let suspended = lt_suspend_within(&source, 1_000).await;
    let stopped = suspended && lt_clock_stopped(&source, 200).await;
    let clock = lt_clock(&source);
    let _ = lt_close_within(&source, 1_000).await;
    // A skip needs evidence: a new audio context of the page stays
    // suspended too (finding 12-1).  The guard fails in Chrome.
    let held_back = !suspended && held_back_by_the_browser().await;
    match after_suspend(suspended, held_back) {
        AfterSuspend::Check => {}
        AfterSuspend::Skip => return,
        AfterSuspend::Fail => panic!(
            "the suspend of a new source context did not settle in 1 s, but the page's audio runs: {clock}"
        ),
    }
    assert!(stopped, "a suspended clock stays still");
    if held_back_by_the_browser().await {
        return;
    }
    let Some(source) = running_source(&zeros, &zeros).await else {
        return;
    };
    let moved = !lt_clock_stopped(&source, 200).await;
    lt_close(&source).await;
    assert!(moved, "a running clock moves");
}

/// What `a_suspended_source_has_a_stopped_clock` does after the suspend.
#[derive(Debug, PartialEq, Eq)]
enum AfterSuspend {
    Check,
    Skip,
    Fail,
}

/// The test checks the clock once the suspend settled.  Else it skips only
/// where the browser holds the audio back, and fails otherwise.
fn after_suspend(settled: bool, held_back: bool) -> AfterSuspend {
    match (settled, held_back) {
        (true, _) => AfterSuspend::Check,
        (false, true) => AfterSuspend::Skip,
        (false, false) => AfterSuspend::Fail,
    }
}

/// An unsettled suspend skips only where the browser holds the audio back
/// (finding 12-1).
#[wasm_bindgen_test]
fn an_unsettled_suspend_skips_only_where_the_audio_is_held_back() {
    assert_eq!(after_suspend(true, false), AfterSuspend::Check);
    assert_eq!(after_suspend(true, true), AfterSuspend::Check);
    assert_eq!(after_suspend(false, true), AfterSuspend::Skip);
    assert_eq!(after_suspend(false, false), AfterSuspend::Fail);
}

/// A bounded wait ends on a promise that never settles, and sees one that
/// settles (finding 11-1).
#[wasm_bindgen_test]
async fn a_bounded_wait_ends_on_a_promise_that_never_settles() {
    assert!(!lt_settles_within(&lt_never(), 200).await, "not settled");
    let settled: JsValue = js_sys::Promise::resolve(&JsValue::NULL).into();
    assert!(lt_settles_within(&settled, 200).await, "settled");
}

/// The cleanup ends a spy of `connect` that a failed test left, so the next
/// tests of the shared page meet the real `connect` (finding 5-11).
#[wasm_bindgen_test]
async fn the_cleanup_ends_a_connect_spy_that_a_failed_test_left() {
    lt_spy_connects();
    assert!(lt_connects_spied(), "the spy is in place");
    end_leftovers().await;
    assert!(!lt_connects_spied(), "the cleanup ends the spy");
}

/// Finding 1-5 of review round 1 of M2: one layout of the capture file for
/// both sides.  The page writes the header of `engine::wav` to
/// `stem_protocol::CAPTURE_FILE`, and the worker skips
/// `stem_protocol::CAPTURE_HEAD_BYTES`.
#[wasm_bindgen_test]
fn the_page_writes_the_capture_layout_that_the_worker_reads() {
    assert_eq!(engine::wav::HEADER_BYTES, stem_protocol::CAPTURE_HEAD_BYTES);
    assert_eq!(store::CAPTURE_FILE, stem_protocol::CAPTURE_FILE);
}

mod devices;
mod growing;
mod input;
mod rename;
mod separate;
mod separating_file;
mod stem_growth;

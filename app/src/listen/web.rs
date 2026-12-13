//! The browser glue of "Listen…": the capture context, the worklet, the
//! monitor and the writes of the capture file (M1 of
//! `docs/plans/completed/listen-along.md`).  Web only.
//!
//! The capture context is an `AudioContext` at 44,100 Hz.  The stream
//! feeds an `AudioWorkletNode` of two channels, so Web Audio mixes a mono
//! track up to two equal channels.  The worklet copies its input to its
//! output, which goes to the context's output: the monitor, since the
//! browser mutes the captured tab.  It posts blocks of [`BLOCK_FRAMES`]
//! interleaved frames through its port, transferred (MEM-2).  The port's
//! handler runs the block loop, not egui's frames, since a hidden tab gets
//! no animation frames.  At most one capture write is in flight; the other
//! blocks wait in a [`Backlog`].

use super::growing::CaptureLink;
use super::{
    BACKLOG_TEXT, BLOCK_FRAMES, Backlog, CAPTURE_RATE, Capture, Full, LIMIT_TEXT, Listening,
    MAX_WAITING_BLOCKS, Source, TAB_AUDIO_KEY, TAB_AUDIO_NONE, TabCheck, WRITE_FAILED_TEXT,
};
use crate::separator::Feed;
use crate::store::{self, CaptureError, CaptureFile};
use js_sys::{Float32Array, Uint8Array};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
// The worklet: it copies its input to its output (the monitor), and
// copies each render quantum into an interleaved block of `blockFrames`
// frames.  It posts each full block, transferred.  On "flush", it posts
// the part block, then says that it is empty, with the count of blocks
// posted and whether each block's buffer was detached by its post.
const WORKLET = `
class StemylaCapture extends AudioWorkletProcessor {
  constructor(options) {
    super();
    this.frames = options.processorOptions.blockFrames;
    this.block = new Float32Array(2 * this.frames);
    this.at = 0;
    this.posts = 0;
    this.detached = true;
    this.port.onmessage = (e) => {
      if (e.data !== "flush") return;
      if (this.at > 0) this.post(this.block.slice(0, 2 * this.at));
      this.port.postMessage({ flushed: true, posts: this.posts, detached: this.detached });
    };
  }
  post(block) {
    this.port.postMessage({ block }, [block.buffer]);
    this.posts++;
    this.detached = this.detached && block.byteLength === 0;
    this.block = new Float32Array(2 * this.frames);
    this.at = 0;
  }
  process(inputs, outputs) {
    const input = inputs[0];
    const output = outputs[0];
    const n = output[0].length;
    const left = input.length > 0 ? input[0] : null;
    const right = input.length > 1 ? input[1] : left;
    for (let i = 0; i < n; i++) {
      const l = left ? left[i] : 0;
      const r = right ? right[i] : 0;
      output[0][i] = l;
      if (output.length > 1) output[1][i] = r;
      this.block[2 * this.at] = l;
      this.block[2 * this.at + 1] = r;
      this.at++;
      if (this.at === this.frames) this.post(this.block);
    }
    return true;
  }
}
registerProcessor("stemyla-capture", StemylaCapture);
`;
let worklet_url = null;
export function lc_context(rate) { return new AudioContext({ sampleRate: rate }); }
// The worklet plays to `monitor`, or to the context's output when it is null.
export async function lc_start(ctx, stream, block_frames, on_block, on_flushed, monitor) {
  // A bounded wait: a browser can hold the context back for ever.
  if (ctx.state !== "running") await Promise.race([ctx.resume(), new Promise((r) => setTimeout(r, 2000))]);
  if (ctx.state !== "running") throw new Error(`the page's audio is ${ctx.state}`);
  if (!worklet_url) worklet_url = URL.createObjectURL(new Blob([WORKLET], { type: "text/javascript" }));
  await ctx.audioWorklet.addModule(worklet_url);
  const node = new AudioWorkletNode(ctx, "stemyla-capture", {
    numberOfInputs: 1,
    numberOfOutputs: 1,
    outputChannelCount: [2],
    channelCount: 2,
    channelCountMode: "explicit",
    channelInterpretation: "speakers",
    processorOptions: { blockFrames: block_frames },
  });
  node.port.onmessage = (e) => {
    const d = e.data;
    if (d.block) on_block(d.block);
    else if (d.flushed) on_flushed(d.posts, d.detached);
  };
  const source = ctx.createMediaStreamSource(stream);
  source.connect(node);
  // The monitor: the user hears the tab that the browser mutes.
  const target = monitor || ctx.destination;
  node.connect(target);
  return { node, source, target };
}
export function lc_flush(graph) { graph.node.port.postMessage("flush"); }
// Stops each track of the stream, ends the graph and closes the context.
// Gives the close, so a caller can wait until the context is gone.
export function lc_stop(ctx, stream, graph) {
  for (const t of stream.getTracks()) t.stop();
  if (graph) {
    graph.node.port.onmessage = null;
    try { graph.source.disconnect(); } catch (_) {}
    try { graph.node.disconnect(); } catch (_) {}
  }
  return ctx.close().catch(() => {});
}
// Calls `on_ended` when an audio track of the stream ends: the tab's
// sharing stopped.
export function lc_on_ended(stream, on_ended) {
  for (const t of stream.getAudioTracks()) t.addEventListener("ended", () => on_ended());
}
export function lc_close(ctx) { ctx.close().catch(() => {}); }
// The tab route: `getDisplayMedia`, and the constraint
// `suppressLocalAudioPlayback`.  The constraint is a proxy for the sound of
// a tab: a browser whose picker shares only a screen or a window has
// `getDisplayMedia` too (finding 3-10 of review round 3 of M4).
export function lc_has_tab_route() {
  const media = navigator.mediaDevices;
  if (!media || !media.getDisplayMedia || !media.getSupportedConstraints) return false;
  return media.getSupportedConstraints().suppressLocalAudioPlayback === true;
}
// The tab route, with the settings of the M0 probe.  The page's own tab
// stays out of the picker, since the monitor would feed back into the
// capture.
export async function lc_pick_tab() {
  return navigator.mediaDevices.getDisplayMedia({
    video: true,
    audio: {
      suppressLocalAudioPlayback: true,
      echoCancellation: false,
      autoGainControl: false,
      noiseSuppression: false,
    },
    systemAudio: "exclude",
    selfBrowserSurface: "exclude",
  });
}
// What the stream gives: [has an audio track, suppressLocalAudioPlayback
// (or null)].
export function lc_check(stream) {
  const track = stream.getAudioTracks()[0];
  if (!track) return [false, null];
  const s = track.getSettings ? track.getSettings() : {};
  const suppressed = typeof s.suppressLocalAudioPlayback === "boolean" ? s.suppressLocalAudioPlayback : null;
  return [true, suppressed];
}
export function lc_stop_video(stream) { for (const t of stream.getVideoTracks()) t.stop(); }
export function lc_stop_tracks(stream) { for (const t of stream.getTracks()) t.stop(); }
export function lc_kept(key) { try { return localStorage.getItem(key); } catch (_) { return null; } }
export function lc_keep(key, value) {
  // `None` reaches here as `undefined`: `== null` takes both.
  try { if (value == null) localStorage.removeItem(key); else localStorage.setItem(key, value); } catch (_) {}
}
// The local date and time: [year, month, day, hour, minute].
export function lc_now() {
  const d = new Date();
  return [d.getFullYear(), d.getMonth() + 1, d.getDate(), d.getHours(), d.getMinutes()];
}
"#)]
extern "C" {
    fn lc_context(rate: f64) -> JsValue;
    #[wasm_bindgen(catch)]
    async fn lc_start(
        ctx: &JsValue,
        stream: &JsValue,
        block_frames: u32,
        on_block: &js_sys::Function,
        on_flushed: &js_sys::Function,
        monitor: &JsValue,
    ) -> Result<JsValue, JsValue>;
    fn lc_flush(graph: &JsValue);
    fn lc_stop(ctx: &JsValue, stream: &JsValue, graph: &JsValue) -> js_sys::Promise;
    fn lc_on_ended(stream: &JsValue, on_ended: &js_sys::Function);
    fn lc_close(ctx: &JsValue);
    fn lc_has_tab_route() -> bool;
    #[wasm_bindgen(catch)]
    async fn lc_pick_tab() -> Result<JsValue, JsValue>;
    fn lc_check(stream: &JsValue) -> js_sys::Array;
    fn lc_stop_video(stream: &JsValue);
    fn lc_stop_tracks(stream: &JsValue);
    fn lc_kept(key: &str) -> Option<String>;
    fn lc_keep(key: &str, value: Option<String>);
    fn lc_now() -> Vec<u32>;
}

/// Whether this browser has a route to capture the sound of a tab:
/// `getDisplayMedia` and the constraint `suppressLocalAudioPlayback`.  The
/// page finds it by a probe, never by the browser's name.
pub fn has_tab_route() -> bool {
    lc_has_tab_route()
}

/// Whether the last pick in this browser gave no audio track.
pub fn no_tab_audio_before() -> bool {
    lc_kept(TAB_AUDIO_KEY).as_deref() == Some(TAB_AUDIO_NONE)
}

/// The value of `key` in `localStorage`, or `None` (also when the browser
/// refuses storage).
pub fn kept(key: &str) -> Option<String> {
    lc_kept(key)
}

/// Keeps `value` at `key` in `localStorage`; `None` removes the key.
pub fn keep(key: &str, value: Option<String>) {
    lc_keep(key, value);
}

/// A new capture context at [`CAPTURE_RATE`].  Make it in the click
/// handler, before an await: after the await, a click no longer counts as
/// a user gesture, and the context could stay suspended.
pub fn context() -> JsValue {
    lc_context(f64::from(CAPTURE_RATE))
}

/// Closes a capture context that no capture uses, as after a cancelled
/// pick.
pub fn close_context(ctx: &JsValue) {
    lc_close(ctx);
}

/// The song's name of a capture from `source`, from the local date and
/// time now.
pub fn name_now(source: Source) -> String {
    let now: [u32; 5] = lc_now().try_into().unwrap_or_default();
    super::capture_name(source, now)
}

/// The node that the monitor of a capture from `source` plays to (M4).
/// A growing song's monitor is the link's gain node at 0.  An input
/// capture with no separation gets a gain node at 0 too.  A tab capture
/// with no separation plays to the context's output (`None`).
pub fn monitor(ctx: &JsValue, source: Source, link: Option<&CaptureLink>) -> Option<JsValue> {
    match (link, source) {
        (Some(link), _) => Some(link.monitor(ctx)),
        (None, Source::Input) => Some(super::growing::silent_gain(ctx)),
        (None, Source::Tab) => None,
    }
}

/// What a stream gives, after the pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checked {
    pub tab: TabCheck,
    /// The browser changes the sound.
    pub voice_processing: bool,
}

/// Checks the stream of a pick, and keeps the result for this browser:
/// [`TAB_AUDIO_NONE`] after a pick with no audio track, which also stops
/// each track.  An audio track removes the key.
pub fn check(stream: &JsValue) -> Checked {
    let found = lc_check(stream);
    let has_audio = found.get(0).as_bool() == Some(true);
    let suppressed = found.get(1).as_bool();
    let voice_processing = super::devices::settings(stream).voice_processing;
    let tab = TabCheck::of(has_audio, suppressed);
    if tab == TabCheck::NoAudio {
        lc_stop_tracks(stream);
        lc_keep(TAB_AUDIO_KEY, Some(TAB_AUDIO_NONE.into()));
    } else {
        lc_keep(TAB_AUDIO_KEY, None);
    }
    Checked {
        tab,
        voice_processing,
    }
}

/// The tab route: the browser's picker, then the check of the stream.  The
/// page stops each video track: only the sound is captured.  An error when
/// the user cancels the pick, or the browser refuses it.
pub async fn pick_tab() -> Result<(JsValue, Checked), String> {
    let stream = lc_pick_tab().await.map_err(|e| {
        let text = js_text(&e);
        log::warn!("listen: the pick failed: {text}");
        text
    })?;
    let checked = check(&stream);
    log::info!("listen: the stream of the pick: {checked:?}");
    if checked.tab != TabCheck::NoAudio {
        lc_stop_video(&stream);
    }
    Ok((stream, checked))
}

/// The text of a JS error.
pub(crate) fn js_text(e: &JsValue) -> String {
    e.dyn_ref::<js_sys::Error>()
        .map(|e| format!("{}: {}", e.name(), e.message()))
        .unwrap_or_else(|| format!("{e:?}"))
}

/// The settings of a capture.  Not `Clone`: its [`Feed`] cancels the
/// capture's separation when it drops.
pub struct Options {
    /// The most frames, at [`CAPTURE_RATE`].
    pub limit_frames: usize,
    /// The frames of exact zeros that are silence.
    pub silence_frames: usize,
    /// The frames of a block of the worklet.
    pub block_frames: usize,
    /// The most blocks that wait for the write worker.
    pub max_waiting: usize,
    /// The song's name.
    pub name: String,
    /// The route of the capture (M4).
    pub source: Source,
    /// Called at each change that the page shows.
    pub repaint: Rc<dyn Fn()>,
    /// The node that the monitor plays to: the capture context's output
    /// when `None`.  A test gives a node that it reads.
    pub monitor: Option<JsValue>,
    /// The growth of the capture's separation, when the model was ready at
    /// the start (M2 of `plans/completed/listen-along.md`).
    pub feed: Option<Feed>,
    /// The link of a growing song (M3 of `plans/completed/listen-along.md`):
    /// the first sound gives it the session.
    pub link: Option<Rc<CaptureLink>>,
}

impl Options {
    /// The page's settings: the decode limit, 10 s of silence, blocks of
    /// about 1 s and a backlog of [`MAX_WAITING_BLOCKS`].
    pub fn page(name: String, repaint: Rc<dyn Fn()>) -> Self {
        Self {
            limit_frames: super::LIMIT_FRAMES,
            silence_frames: super::SILENCE_FRAMES,
            block_frames: BLOCK_FRAMES,
            max_waiting: MAX_WAITING_BLOCKS,
            name,
            source: Source::Tab,
            repaint,
            monitor: None,
            feed: None,
            link: None,
        }
    }
}

/// Why a capture stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// "Stop listening".
    User,
    /// The audio track ended: the tab's sharing stopped.
    Ended,
    /// The capture kept its limit of frames.
    Limit,
    /// More than [`MAX_WAITING_BLOCKS`] blocks waited.
    Backlog,
    /// A write failed.
    WriteFailed,
    /// The session folder is gone.
    Gone,
}

/// A capture that has stopped, with its writes ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    /// The session of the capture file, if it is kept.
    pub session: Option<String>,
    /// The song's name.
    pub name: String,
    /// What the status line says, if more than the open.
    pub text: Option<&'static str>,
    /// Why it stopped.
    pub stop: Stop,
    /// The frames of the kept song: the frames written, less the zeros at
    /// the end after a final header (M4).
    pub frames: usize,
    /// The frames that the capture file holds.  The end of the capture's
    /// separation takes them.
    pub written: usize,
}

/// The state of a running capture, shared by the handlers.
struct State {
    capture: Capture,
    backlog: Backlog<Uint8Array>,
    /// The frames accepted for writing: the live count of the status row.
    kept: usize,
    name: String,
    source: Source,
    /// The capture file, from the first sound.
    file: Option<Rc<CaptureFile>>,
    /// Why it stops, once it does.
    stop: Option<Stop>,
    /// The worklet has posted its last block.
    flushed: bool,
    /// The blocks that the worklet posted, and whether each post detached
    /// its buffer (MEM-2), from its last message.
    posts: u32,
    detached: bool,
    not_muted: bool,
    voice_processing: bool,
    mono: bool,
    finished: Option<Finished>,
    /// The samples of the block in hand, copied once from the worklet's
    /// array to scan it.
    scan: Vec<f32>,
    repaint: Rc<dyn Fn()>,
    /// The growth of the capture's separation: a grow after each block
    /// written, and one end.
    feed: Option<Feed>,
    link: Option<Rc<CaptureLink>>,
    /// The time of the first sound, from the arrival of its block
    /// ([`super::first_sound_ms`]).
    first_sound_ms: Option<f64>,
}

/// A running capture.  Dropping it does not stop it: call [`Running::stop`]
/// or [`Running::abort`].
#[derive(Clone)]
pub struct Running {
    state: Rc<RefCell<State>>,
    handles: Rc<Handles>,
}

/// The browser objects of a capture, and the closures that they call.
struct Handles {
    ctx: JsValue,
    stream: JsValue,
    graph: JsValue,
    _closures: Vec<Box<dyn std::any::Any>>,
}

/// Starts a capture of `stream`, which has an audio track, in the capture
/// context `ctx` (from [`context`]).  It takes any `MediaStream`, so the
/// browser tests and the input route use it too.
pub async fn start(ctx: JsValue, stream: JsValue, options: Options) -> Result<Running, String> {
    let state = Rc::new(RefCell::new(State {
        capture: Capture::new(options.limit_frames, options.silence_frames),
        backlog: Backlog::new(options.max_waiting),
        kept: 0,
        name: options.name,
        source: options.source,
        file: None,
        stop: None,
        flushed: false,
        posts: 0,
        detached: true,
        not_muted: false,
        voice_processing: false,
        mono: false,
        finished: None,
        scan: Vec::with_capacity(2 * options.block_frames),
        repaint: options.repaint,
        feed: options.feed,
        link: options.link,
        first_sound_ms: None,
    }));
    // The handlers reach the handles through a weak link, so the handles and
    // their closures form no cycle.
    let graph_slot: Rc<RefCell<Weak<Handles>>> = Rc::new(RefCell::new(Weak::new()));
    let on_block = {
        let (state, slot) = (state.clone(), graph_slot.clone());
        Closure::<dyn FnMut(Float32Array)>::new(move |block: Float32Array| {
            if let Some(handles) = slot.borrow().upgrade() {
                on_block(&state, &handles, &block);
            }
        })
    };
    let on_flushed = {
        let (state, slot) = (state.clone(), graph_slot.clone());
        Closure::<dyn FnMut(u32, bool)>::new(move |posts: u32, detached: bool| {
            if let Some(handles) = slot.borrow().upgrade() {
                on_flushed(&state, &handles, posts, detached);
            }
        })
    };
    let graph = match lc_start(
        &ctx,
        &stream,
        options.block_frames as u32,
        on_block.as_ref().unchecked_ref(),
        on_flushed.as_ref().unchecked_ref(),
        options.monitor.as_ref().unwrap_or(&JsValue::NULL),
    )
    .await
    {
        Ok(graph) => graph,
        Err(e) => {
            let _ = lc_stop(&ctx, &stream, &JsValue::NULL);
            super::devices::release(&stream);
            return Err(js_text(&e));
        }
    };
    let on_ended = {
        let (state, slot) = (state.clone(), graph_slot.clone());
        Closure::<dyn FnMut()>::new(move || {
            if let Some(handles) = slot.borrow().upgrade() {
                request_stop(&state, &handles, Stop::Ended);
            }
        })
    };
    lc_on_ended(&stream, on_ended.as_ref().unchecked_ref());
    let handles = Rc::new(Handles {
        ctx,
        stream,
        graph,
        _closures: vec![Box::new(on_block), Box::new(on_flushed), Box::new(on_ended)],
    });
    *graph_slot.borrow_mut() = Rc::downgrade(&handles);
    log::info!("listen: capture started");
    Ok(Running { state, handles })
}

impl Running {
    /// "Stop listening".
    pub fn stop(&self) {
        request_stop(&self.state, &self.handles, Stop::User);
    }

    /// Notes what the check after the pick found, for the status row.
    pub fn set_checked(&self, checked: Checked) {
        let mut s = self.state.borrow_mut();
        s.not_muted = checked.tab == TabCheck::NotMuted;
        s.voice_processing = checked.voice_processing;
    }

    /// Notes the settings of an input's track, for the status row (M4).
    /// The input route sets no `not_muted`.
    pub fn set_input(&self, settings: super::devices::Settings) {
        let mut s = self.state.borrow_mut();
        s.voice_processing = settings.voice_processing;
        s.mono = super::is_mono(settings.channels);
    }

    /// What the status row shows.
    pub fn listening(&self) -> Listening {
        let s = self.state.borrow();
        Listening {
            source: s.source,
            frames: s.kept,
            waiting: s.capture.waiting(),
            silent: s.capture.silent(),
            not_muted: s.not_muted,
            voice_processing: s.voice_processing,
            mono: s.mono,
            behind: false,
            unstored: None,
            no_sink: false,
        }
    }

    /// The route of the capture.
    pub fn source(&self) -> Source {
        self.state.borrow().source
    }

    /// The session that the capture writes, from its first sound.
    pub fn session(&self) -> Option<String> {
        self.state
            .borrow()
            .file
            .as_ref()
            .map(|f| f.id().to_string())
    }

    /// The capture once it has stopped and its writes have ended.
    pub fn finished(&self) -> Option<Finished> {
        self.state.borrow().finished.clone()
    }

    /// Stops the capture as "Stop listening" does, and waits up to 10 s
    /// for its writes to end with the final header, for a reset that keeps
    /// the kept songs.
    pub async fn stop_and_wait(&self) {
        self.stop();
        for _ in 0..500 {
            if self.finished().is_some() {
                return;
            }
            sleep(20).await;
        }
        log::warn!("listen: the capture did not end before the reset");
    }

    /// Stops the capture at once, and forgets its session, for a reset.
    /// The writes in flight end first.
    pub async fn abort(&self) {
        {
            let mut s = self.state.borrow_mut();
            s.stop.get_or_insert(Stop::User);
            s.backlog.clear();
        }
        let closing = lc_stop(&self.handles.ctx, &self.handles.stream, &self.handles.graph);
        super::devices::release(&self.handles.stream);
        let _ = wasm_bindgen_futures::JsFuture::from(closing).await;
        while !self.state.borrow().backlog.idle() {
            sleep(20).await;
        }
        let file = self.state.borrow_mut().file.take();
        if let Some(file) = file {
            store::capture_abort(&file).await;
        }
        let feed = self.state.borrow_mut().feed.take();
        if let Some(feed) = feed {
            feed.cancel();
        }
        let name = self.state.borrow().name.clone();
        self.state.borrow_mut().finished = Some(Finished {
            session: None,
            name,
            text: None,
            stop: Stop::User,
            frames: 0,
            written: 0,
        });
    }

    /// The state of the capture context, for a test: "closed" once the
    /// capture has ended.
    #[cfg(test)]
    pub(crate) fn context_state(&self) -> Option<String> {
        js_sys::Reflect::get(&self.handles.ctx, &"state".into())
            .ok()
            .and_then(|state| state.as_string())
    }

    /// The worklet's graph: its node, its source and the target of the
    /// monitor, for a test.
    #[cfg(test)]
    pub(crate) fn graph(&self) -> JsValue {
        self.handles.graph.clone()
    }

    /// The blocks that the worklet posted, and whether each post detached
    /// its buffer, once it has flushed.
    #[cfg(test)]
    pub(crate) fn posts(&self) -> (u32, bool) {
        let s = self.state.borrow();
        (s.posts, s.detached)
    }
}

/// Asks the worklet for its last block, once, for the first reason.  A
/// failure or a lost session wins over a stop already asked.
fn request_stop(state: &Rc<RefCell<State>>, handles: &Handles, stop: Stop) {
    let first = {
        let mut s = state.borrow_mut();
        let failure = matches!(stop, Stop::WriteFailed | Stop::Gone);
        let first = s.stop.is_none();
        if first || failure {
            s.stop = Some(stop);
        }
        first
    };
    if first {
        log::info!("listen: stopping ({stop:?})");
        lc_flush(&handles.graph);
    }
}

/// Takes one block from the worklet.  The link of a growing song gets the
/// kept samples of each block that the backlog accepts, for the waveform
/// of the original lane, then the live edge.
fn on_block(state: &Rc<RefCell<State>>, handles: &Rc<Handles>, block: &Float32Array) {
    let (bytes, write, at_limit) = {
        let mut s = state.borrow_mut();
        // After a failure, or a block that the backlog refused, no block is
        // written: the file holds no block after a gap.
        if matches!(s.stop, Some(Stop::WriteFailed | Stop::Gone)) || s.backlog.refused() {
            return;
        }
        let len = block.length() as usize;
        let mut scan = std::mem::take(&mut s.scan);
        scan.resize(len, 0.0);
        block.copy_to(&mut scan);
        let pushed = s.capture.push(&scan);
        s.scan = scan;
        let frames = pushed.write.len() / 2;
        (
            bytes_of(block, &pushed.write).map(|b| (b, frames)),
            pushed.write,
            pushed.at_limit,
        )
    };
    if let Some((bytes, frames)) = bytes {
        let queued = {
            let mut s = state.borrow_mut();
            let queued = s.backlog.push(bytes);
            if queued.is_ok() {
                if s.kept == 0 && s.link.is_some() {
                    let now = super::growing::now_ms();
                    s.first_sound_ms = Some(super::first_sound_ms(now, frames));
                }
                s.kept += frames;
                // The live edge counts each frame that the capture accepted.
                // `scan` holds the block until the next one, so the wave
                // borrows its kept samples (MEM-1).
                if let Some(link) = &s.link {
                    link.put_original(&s.scan[write]);
                    link.grow(s.kept);
                }
            }
            queued
        };
        match queued {
            Ok(Some(now)) => {
                let (state, handles) = (state.clone(), handles.clone());
                wasm_bindgen_futures::spawn_local(write_chain(state, handles, now));
            }
            Ok(None) => {}
            Err(Full) => request_stop(state, handles, Stop::Backlog),
        }
    }
    if at_limit {
        request_stop(state, handles, Stop::Limit);
    }
    (state.borrow().repaint)();
}

/// The bytes of `range` of the samples of `block`, as a whole array
/// (MEM-5): the block's own buffer when the range is the whole block, else
/// a copy in JS.  `None` for an empty range.
fn bytes_of(block: &Float32Array, range: &std::ops::Range<usize>) -> Option<Uint8Array> {
    if range.is_empty() {
        return None;
    }
    let all = Uint8Array::new(&block.buffer());
    let whole = range.start == 0
        && range.end == block.length() as usize
        && block.byte_offset() == 0
        && block.byte_length() == all.length();
    Some(if whole {
        all
    } else {
        all.slice(
            block.byte_offset() + 4 * range.start as u32,
            block.byte_offset() + 4 * range.end as u32,
        )
    })
}

/// Writes `first`, then each block that waits, one at a time.  The first
/// write opens the capture file.  A failure drops the waiting blocks and
/// stops the capture.
async fn write_chain(state: Rc<RefCell<State>>, handles: Rc<Handles>, first: Uint8Array) {
    let mut next = Some(first);
    while let Some(bytes) = next {
        let file = state.borrow().file.clone();
        let file = match file {
            Some(file) => file,
            None => {
                let name = state.borrow().name.clone();
                match store::capture_open(&name, CAPTURE_RATE).await {
                    Ok(file) => {
                        let file = Rc::new(file);
                        log::info!("listen: capture file of session {} opened", file.id());
                        let mut s = state.borrow_mut();
                        s.file = Some(file.clone());
                        // Before the first grow, which names the session.
                        if let Some(feed) = &s.feed {
                            feed.set_session(file.id());
                        }
                        // Outside egui frames: the reader reads from now.
                        if let Some(link) = &s.link {
                            link.first_sound(file.id(), s.first_sound_ms);
                        }
                        drop(s);
                        file
                    }
                    Err(e) => {
                        log::warn!("listen: the capture file could not start: {e}");
                        fail(&state, &handles, Stop::WriteFailed);
                        return;
                    }
                }
            }
        };
        match store::capture_put(&file, &bytes).await {
            // A post, with no reply: the block loop does not wait for the
            // worker.
            Ok(()) => {
                let s = state.borrow();
                if let Some(feed) = &s.feed {
                    feed.grow(file.frames());
                }
            }
            Err(CaptureError::Gone) => {
                log::warn!("listen: the session of the capture is gone");
                fail(&state, &handles, Stop::Gone);
                return;
            }
            Err(CaptureError::Failed(e)) => {
                log::warn!("listen: {e}");
                fail(&state, &handles, Stop::WriteFailed);
                return;
            }
        }
        next = state.borrow_mut().backlog.done();
    }
}

/// A write failed: drop the waiting blocks, end the write chain and stop.
fn fail(state: &Rc<RefCell<State>>, handles: &Handles, stop: Stop) {
    {
        let mut s = state.borrow_mut();
        s.backlog.clear();
        let _ = s.backlog.done();
    }
    request_stop(state, handles, stop);
}

/// The worklet posted its last block: stop the tracks and the context,
/// then end the writes.
fn on_flushed(state: &Rc<RefCell<State>>, handles: &Rc<Handles>, posts: u32, detached: bool) {
    {
        let mut s = state.borrow_mut();
        if s.flushed {
            return;
        }
        s.flushed = true;
        s.posts = posts;
        s.detached = detached;
    }
    let closing = lc_stop(&handles.ctx, &handles.stream, &handles.graph);
    super::devices::release(&handles.stream);
    let state = state.clone();
    wasm_bindgen_futures::spawn_local(async move {
        // The capture ends once its context is gone, so it holds no audio
        // resources of the browser after it ends.
        let _ = wasm_bindgen_futures::JsFuture::from(closing).await;
        let finished = finish(&state).await;
        log::info!(
            "listen: capture stopped ({:?}): {} frames in session {}",
            finished.stop,
            finished.frames,
            finished.session.as_deref().unwrap_or("none")
        );
        let repaint = {
            let mut s = state.borrow_mut();
            s.finished = Some(finished);
            s.repaint.clone()
        };
        repaint();
    });
}

/// Waits for the writes in flight, then ends the capture file: with the
/// final header, or, after a failed write, with the streaming header.  The
/// final header states the frames without the zeros at the end (M4), and
/// the link of a growing song takes them before the end of its job.
async fn finish(state: &Rc<RefCell<State>>) -> Finished {
    while !state.borrow().backlog.idle() {
        sleep(20).await;
    }
    let (stop, file, name, feed, link, source) = {
        let mut s = state.borrow_mut();
        (
            s.stop.unwrap_or(Stop::User),
            s.file.clone(),
            s.name.clone(),
            s.feed.take(),
            s.link.clone(),
            s.source,
        )
    };
    let Some(file) = file else {
        if let Some(feed) = feed {
            feed.cancel();
        }
        let text = match stop {
            Stop::WriteFailed | Stop::Gone => WRITE_FAILED_TEXT,
            _ => source.nothing_captured_text(),
        };
        return Finished {
            session: None,
            name,
            text: Some(text),
            stop,
            frames: 0,
            written: 0,
        };
    };
    let written = file.frames();
    let session = Some(file.id().to_string());
    // A block that the write worker wrote in part leaves the file longer
    // than its whole blocks, which the open decodes.  The stems would then
    // be shorter than the kept song (outside review of the PR, O1).
    let mut part_written = false;
    let (text, frames) = match stop {
        Stop::Gone => {
            store::capture_gone(&file);
            if let Some(feed) = feed {
                feed.cancel();
            }
            return Finished {
                session: None,
                name,
                text: Some(WRITE_FAILED_TEXT),
                stop,
                frames: written,
                written,
            };
        }
        Stop::WriteFailed => {
            // `write-end` fails when the file's size is not that of the
            // whole blocks: the failed block was written in part.
            if let Err(e) = store::capture_close(&file, None).await {
                log::warn!("listen: {e}; the capture's separation is cancelled");
                part_written = true;
            }
            (Some(WRITE_FAILED_TEXT), written)
        }
        Stop::User | Stop::Ended | Stop::Limit | Stop::Backlog => {
            let trimmed = super::trimmed_frames(&state.borrow().capture, written);
            match store::capture_close(&file, Some(trimmed)).await {
                Ok(()) => {
                    let text = match stop {
                        Stop::Limit => Some(LIMIT_TEXT),
                        Stop::Backlog => Some(BACKLOG_TEXT),
                        _ => None,
                    };
                    (text, trimmed)
                }
                Err(e) => {
                    log::warn!("listen: {e}");
                    (Some(WRITE_FAILED_TEXT), written)
                }
            }
        }
    };
    if frames < written {
        log::info!(
            "listen: the kept song ends at its last sound: {} frames of zeros trimmed",
            written - frames
        );
    }
    // Before the end of the job, so its `stored` and `done` keep the limit.
    if let Some(link) = &link {
        link.trim(frames);
    }
    // After the header, so the worker's last reads meet no write.  A
    // capture that wrote no frame kept nothing, so it cancels, as does a
    // capture with a block written in part.  The end takes each frame
    // written: an end with fewer frames than the last grow cancels the
    // separation.
    if let Some(feed) = feed {
        if written == 0 || part_written {
            feed.cancel();
        } else {
            feed.end(written);
        }
    }
    Finished {
        session,
        name,
        text,
        stop,
        frames,
        written,
    }
}

async fn sleep(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// The browser tests of the capture.  The save tests also end what a
/// failed capture test left (`tests::end_leftovers`).
#[cfg(test)]
pub(crate) mod tests;

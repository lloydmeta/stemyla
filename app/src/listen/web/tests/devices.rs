//! Browser tests of the device glue of the input route (Step 3 of
//! `plans/completed/listen-along-m4.md`).  A spy replaces `enumerateDevices`
//! and `getUserMedia` of `navigator.mediaDevices`.  Its `getUserMedia`
//! records the constraints, and gives the stream of a
//! `MediaStreamAudioDestinationNode`.

use super::input::{forget_devices, listed_setup, setup_of};
use super::separate::{frame, frames_until, grows, ready_app};
use super::*;
use crate::listen::devices::{self, Devices};
use crate::listen::{Device, INPUT_HELP_TEXT, NO_SINK_TEXT, sink_id};
use crate::{ListenStage, Output, StemApp};
use eframe::egui;

#[wasm_bindgen(inline_js = r#"
// Replaces the two methods of `navigator.mediaDevices`.  `devices` is a
// JSON list of [kind, deviceId, label, groupId].  With `refuse`, each
// `getUserMedia` rejects as a refused permission.
//
// The spy holds each object whose methods it replaces (`md`, `tracks`).
// WebKit collects the wrapper of `navigator.mediaDevices` or of a track
// when no script holds it.  The next read then gives a new wrapper,
// without the spy's methods.
export function dv_spy(devices, refuse) {
  const md = navigator.mediaDevices;
  const spy = { md, tracks: [], asked: [], types: [], streams: [], contexts: [] };
  window.__dv = spy;
  md.enumerateDevices = async () =>
    JSON.parse(devices).map(([kind, deviceId, label, groupId]) => ({ kind, deviceId, label, groupId }));
  md.getUserMedia = async (constraints) => {
    spy.asked.push(JSON.parse(JSON.stringify(constraints)));
    spy.types.push(navigator.audioSession ? navigator.audioSession.type : null);
    if (refuse) throw new DOMException("the test refuses", "NotAllowedError");
    const ctx = new AudioContext();
    spy.contexts.push(ctx);
    const stream = ctx.createMediaStreamDestination().stream;
    spy.streams.push(stream);
    return stream;
  };
}
// The spy of `dv_spy`, whose open of a device gives `stream`, or a new
// silent stream when `stream` is null.  The audio track of an opened stream
// adds the JSON `settings` to its `getSettings()`.  The permission's
// stream of the list is a new silent stream.
export function dv_spy_open(devices, stream, settings) {
  dv_spy(devices, false);
  const md = navigator.mediaDevices;
  const spy = window.__dv;
  const silent = md.getUserMedia;
  md.getUserMedia = async (constraints) => {
    if (!(constraints.audio && constraints.audio.deviceId)) return silent(constraints);
    const opened = stream || (await silent(constraints));
    if (stream) {
      spy.asked.push(JSON.parse(JSON.stringify(constraints)));
      spy.types.push(navigator.audioSession ? navigator.audioSession.type : null);
    }
    const track = opened.getAudioTracks()[0];
    spy.tracks.push(track);
    const real = track.getSettings.bind(track);
    track.getSettings = () => ({ ...real(), ...JSON.parse(settings) });
    return opened;
  };
}
// Puts the real methods back, and closes the spy's contexts.
export async function dv_unspy() {
  const md = navigator.mediaDevices;
  delete md.enumerateDevices;
  delete md.getUserMedia;
  const spy = window.__dv;
  delete window.__dv;
  if (!spy) return;
  for (const s of spy.streams) for (const t of s.getTracks()) t.stop();
  for (const ctx of spy.contexts) await ctx.close().catch(() => {});
}
// The constraints of each `getUserMedia`, as JSON.
export function dv_asked() { return JSON.stringify(window.__dv ? window.__dv.asked : null); }
// The type of the audio session at each `getUserMedia`, as JSON.
export function dv_types() { return JSON.stringify(window.__dv ? window.__dv.types : null); }
// Puts a stub `navigator.audioSession` of the type "playback" in place of
// the browser's, with no holds.  With `none`, the page has no
// `navigator.audioSession`.
export function dv_session(none) {
  delete globalThis.__stemyla_input_holds;
  const value = none ? undefined : { type: "playback" };
  Object.defineProperty(navigator, "audioSession", { value, configurable: true, writable: true });
}
// Puts the browser's `navigator.audioSession` back, and clears the holds.
export function dv_unsession() {
  delete navigator.audioSession;
  delete globalThis.__stemyla_input_holds;
}
// The type of `navigator.audioSession`, or null with none.
export function dv_session_type() { return navigator.audioSession ? navigator.audioSession.type : null; }
// Sets the type of the stub `navigator.audioSession`.
export function dv_set_session_type(type) { navigator.audioSession.type = type; }
// The count of holds of the audio session, 0 with none.
export function dv_holds() { return globalThis.__stemyla_input_holds || 0; }
// Runs `script`, the script of index.html, then fires `pageshow`.
export function dv_run(script) { new Function(script)(); }
export function dv_pageshow() { dispatchEvent(new Event("pageshow")); }
// Whether each track of the `i`th stream has ended.
export function dv_tracks_ended(i) {
  const s = window.__dv && window.__dv.streams[i];
  return !!s && s.getTracks().every((t) => t.readyState === "ended");
}
// Whether the methods of `navigator.mediaDevices` are the browser's.
export function dv_spied() {
  const md = navigator.mediaDevices;
  return Object.prototype.hasOwnProperty.call(md, "getUserMedia")
    || Object.prototype.hasOwnProperty.call(md, "enumerateDevices");
}
// Makes garbage until the browser has collected `n` objects that nothing
// holds, for at most `ms`.  Gives the count of collected objects, at most
// the count of collections, since a check can miss one.
//
// `deref()` keeps the target of a WeakRef to the end of the task.  So the
// garbage and `gc()` come in one task, and the check of the probe in the
// next.  With the garbage after the check in one task, CI gave 1
// collection in 20 s (PR 52).  With `gc()`, each turn makes a full
// collection; `xtask web-test` gives Chrome `gc()`.  Safari has no `gc()`.
// V8 clears a WeakRef only in a full collection.  So the last 16 arrays of
// garbage stay, move to the old space and cause full collections.
export async function dv_collect(n, ms) {
  const end = performance.now() + ms;
  const turn = () => new Promise((r) => setTimeout(r, 0));
  const kept = [];
  let seen = 0;
  let probe = new WeakRef({});
  await turn();
  while (seen < n && performance.now() < end) {
    const junk = [];
    for (let i = 0; i < 200000; i++) junk.push({ i });
    kept.push(junk);
    if (kept.length > 16) kept.shift();
    if (typeof globalThis.gc === "function") globalThis.gc();
    await turn();
    if (probe.deref() === undefined) {
      seen += 1;
      probe = new WeakRef({});
    }
    await turn();
  }
  return seen;
}
"#)]
extern "C" {
    pub(super) fn dv_spy(devices: &str, refuse: bool);
    pub(super) fn dv_spy_open(devices: &str, stream: &JsValue, settings: &str);
    pub(super) async fn dv_unspy();
    fn dv_asked() -> String;
    pub(super) fn dv_types() -> String;
    pub(super) fn dv_session(none: bool);
    pub(super) fn dv_unsession();
    pub(super) fn dv_session_type() -> Option<String>;
    fn dv_set_session_type(kind: &str);
    fn dv_holds() -> u32;
    fn dv_run(script: &str);
    fn dv_pageshow();
    fn dv_tracks_ended(i: u32) -> bool;
    fn dv_spied() -> bool;
    async fn dv_collect(n: u32, ms: u32) -> JsValue;
}

#[wasm_bindgen(inline_js = r#"
// Replaces `getSupportedConstraints` of `navigator.mediaDevices`.  It
// gives the browser's constraints, with `suppressLocalAudioPlayback` left
// out for "absent", else set to the boolean of `supported`.  The spy holds
// `media`, as `dv_spy` does.
export function sc_spy(supported) {
  const media = navigator.mediaDevices;
  window.__sc = media;
  const real = media.getSupportedConstraints();
  media.getSupportedConstraints = () => {
    const constraints = { ...real };
    if (supported === "absent") delete constraints.suppressLocalAudioPlayback;
    else constraints.suppressLocalAudioPlayback = supported === "true";
    return constraints;
  };
}
export function sc_unspy() {
  delete navigator.mediaDevices.getSupportedConstraints;
  delete window.__sc;
}
// Whether the spy of `getSupportedConstraints` is in place.
export function sc_spied() {
  return Object.prototype.hasOwnProperty.call(navigator.mediaDevices, "getSupportedConstraints");
}
// Whether this browser has `getDisplayMedia` and supports the constraint.
export function sc_real() {
  const media = navigator.mediaDevices;
  return !!media.getDisplayMedia && media.getSupportedConstraints().suppressLocalAudioPlayback === true;
}
// The two parts of the probe, as the browser gives them.
export function sc_parts() {
  const media = navigator.mediaDevices;
  const constraint = media.getSupportedConstraints().suppressLocalAudioPlayback;
  return `getDisplayMedia ${!!media.getDisplayMedia}, suppressLocalAudioPlayback ${constraint}`;
}
"#)]
extern "C" {
    fn sc_spy(supported: &str);
    fn sc_unspy();
    fn sc_spied() -> bool;
    fn sc_real() -> bool;
    fn sc_parts() -> String;
}

/// The tab route shows only where the browser supports the constraint
/// `suppressLocalAudioPlayback`, a proxy for the sound of a tab.  The
/// input route stays (finding 3-10 of review round 3 of M4).  In Chrome
/// 158, the browser's own probe gives the tab route.  The test logs the
/// browser's own probe, so a run with `--nocapture` shows it (finding 4-3
/// of review round 4).
#[wasm_bindgen_test]
async fn the_tab_route_needs_the_constraint_of_tab_sound() {
    dv_unspy().await;
    let real = StemApp::listen_offer();
    console_log!(
        "the browser's own probe: tab route {} ({}), input route {}",
        sc_real(),
        sc_parts(),
        real.input
    );
    let offers = ["absent", "false", "true"].map(|supported| {
        sc_spy(supported);
        let offer = StemApp::listen_offer();
        sc_unspy();
        (supported, offer)
    });
    assert_eq!(real.tab, sc_real(), "the browser's own probe");
    assert!(real.input, "the input route");
    for (supported, offer) in offers {
        assert_eq!(offer.tab, supported == "true", "{supported}: the tab route");
        assert!(offer.input, "{supported}: the input route stays");
        assert!(
            crate::listen::listen_offered(offer.tab, offer.input),
            "{supported}: \"Listen…\" shows"
        );
    }
}

/// A list as Chrome gives it on a Mac with BlackHole: each device has a
/// "default" entry, and the camera is not audio.
const LIST: &str = r#"[
  ["audioinput", "default", "Default - BlackHole 2ch (Virtual)", "g-bh"],
  ["audioinput", "bh", "BlackHole 2ch (Virtual)", "g-bh"],
  ["audioinput", "mic", "MacBook Pro Microphone", "g-mac"],
  ["videoinput", "cam", "FaceTime HD Camera", "g-cam"],
  ["audiooutput", "default", "Default - MacBook Pro Speakers", "g-mac"],
  ["audiooutput", "spk", "MacBook Pro Speakers", "g-mac"],
  ["audiooutput", "bh-out", "BlackHole 2ch (Virtual)", "g-bh"]
]"#;

/// The constraints of each stream of the input route, as JSON.
const AUDIO: &str =
    r#""echoCancellation":false,"autoGainControl":false,"noiseSuppression":false,"channelCount":2"#;

fn device(id: &str, label: &str, group: &str) -> Device {
    Device {
        id: id.into(),
        label: label.into(),
        group: group.into(),
    }
}

/// Spies on `navigator.mediaDevices` with `LIST`, and lists the devices.
async fn listed(refuse: bool) -> (Result<Devices, String>, String, bool) {
    dv_unspy().await;
    dv_spy(LIST, refuse);
    let listed = devices::list().await;
    let (asked, ended) = (dv_asked(), dv_tracks_ended(0));
    dv_unspy().await;
    (listed, asked, ended)
}

/// The count of collected objects of `dv_collect`, up to 5, in at most
/// 20 s.  Each one shows at least one garbage collection.
async fn collections() -> f64 {
    dv_collect(5, 20_000).await.as_f64().unwrap_or(0.0)
}

/// The spies of `getUserMedia` and of the track's `getSettings` stay
/// through garbage collections.  WebKit collects the wrapper of
/// `navigator.mediaDevices` or of a track when no script holds it.  The
/// spy's methods go with it.  The real `getUserMedia` then refused the
/// spy's device: "OverconstrainedError: Invalid constraint".  No other spy
/// runs, so only the holds of `dv_spy` and `dv_spy_open` keep the wrappers.
#[wasm_bindgen_test]
async fn the_device_spy_stays_through_garbage_collections() {
    dv_unspy().await;
    sc_unspy();
    dv_spy_open(LIST, &JsValue::NULL, r#"{"channelCount":1}"#);
    let opened = devices::open("mic").await;
    let collections = collections().await;
    let spied = dv_spied();
    let settings = opened.as_ref().map(devices::settings);
    if let Ok(stream) = &opened {
        devices::release(stream);
    }
    dv_unspy().await;
    assert!(opened.is_ok(), "the spy opens the input: {opened:?}");
    assert!(collections >= 5.0, "collections in 20 s: {collections}");
    assert!(spied, "the spy of getUserMedia stays");
    assert_eq!(
        settings.map(|s| s.channels),
        Ok(Some(1)),
        "the spy of the track's getSettings stays"
    );
}

/// The spy of `getSupportedConstraints` stays through garbage collections,
/// as the device spy does.  No other spy runs, so only the hold of
/// `sc_spy` keeps the wrapper.
#[wasm_bindgen_test]
async fn the_constraints_spy_stays_through_garbage_collections() {
    dv_unspy().await;
    sc_unspy();
    sc_spy("absent");
    let collections = collections().await;
    let spied = sc_spied();
    sc_unspy();
    assert!(collections >= 5.0, "collections in 20 s: {collections}");
    assert!(spied, "the spy of getSupportedConstraints stays");
}

/// The list reaches Rust with each label and `groupId`, after the
/// permission's stream, whose tracks then stop.
#[wasm_bindgen_test]
async fn the_device_list_reaches_rust_with_labels_and_groups() {
    let (listed, asked, ended) = listed(false).await;
    assert!(!dv_spied(), "the spy ends with the test");
    assert_eq!(asked, format!(r#"[{{"audio":{{{AUDIO}}}}}]"#));
    assert!(ended, "the tracks of the permission's stream stop");
    let listed = listed.unwrap_or_default();
    assert_eq!(
        listed.inputs,
        [
            device("default", "Default - BlackHole 2ch (Virtual)", "g-bh"),
            device("bh", "BlackHole 2ch (Virtual)", "g-bh"),
            device("mic", "MacBook Pro Microphone", "g-mac"),
        ]
    );
    assert_eq!(
        listed.outputs,
        [
            device("default", "Default - MacBook Pro Speakers", "g-mac"),
            device("spk", "MacBook Pro Speakers", "g-mac"),
            device("bh-out", "BlackHole 2ch (Virtual)", "g-bh"),
        ]
    );
}

/// A refused permission gives the browser's error, and no list.
#[wasm_bindgen_test]
async fn a_refused_permission_gives_its_error() {
    let (listed, _, _) = listed(true).await;
    let error = listed.err().unwrap_or_default();
    assert!(error.contains("NotAllowedError"), "the error: {error:?}");
}

/// The open asks for the chosen device and no other, with the
/// constraints of the input route.
#[wasm_bindgen_test]
async fn the_open_asks_for_the_exact_device_and_the_constraints() {
    dv_unspy().await;
    dv_spy(LIST, false);
    let opened = devices::open("bh").await;
    let asked = dv_asked();
    dv_unspy().await;
    assert!(opened.is_ok(), "{:?}", opened.err());
    assert_eq!(
        asked,
        format!(r#"[{{"audio":{{{AUDIO},"deviceId":{{"exact":"bh"}}}}}}]"#)
    );
}

/// The choice "Default" gives the concrete `deviceId` of the default
/// entry's `groupId`, never "default".
#[wasm_bindgen_test]
async fn the_default_output_resolves_to_its_device() {
    let (listed, _, _) = listed(false).await;
    let outputs = listed.unwrap_or_default().outputs;
    assert_eq!(sink_id(None, &outputs), "spk");
    assert_eq!(sink_id(Some("bh-out"), &outputs), "bh-out");
}

#[wasm_bindgen(inline_js = r#"
// Replaces `setSinkId` and `sinkId` of `AudioContext.prototype`, and the
// constructor `AudioContext`, which records each context.  Each call of
// `setSinkId` records its context and its id, and waits for `sk_settle`.
// With `remove`, the prototype has no `setSinkId`.
export function sk_spy(remove) {
  if (window.__sk) return;
  const Real = window.AudioContext;
  const proto = Real.prototype;
  const spy = {
    Real, calls: [], settles: [], made: [],
    set: Object.getOwnPropertyDescriptor(proto, "setSinkId"),
    id: Object.getOwnPropertyDescriptor(proto, "sinkId"),
  };
  window.__sk = spy;
  window.AudioContext = class extends Real {
    constructor(...args) { super(...args); spy.made.push(this); }
  };
  if (remove) {
    delete proto.setSinkId;
    return;
  }
  proto.setSinkId = function (id) {
    spy.calls.push([this, id]);
    return new Promise((resolve, reject) => {
      spy.settles.push((error) => {
        if (error) reject(new DOMException(error, "NotFoundError"));
        else { this.__sk_sink = id; resolve(); }
      });
    });
  };
  Object.defineProperty(proto, "sinkId", { configurable: true, get() { return this.__sk_sink ?? ""; } });
}
// Settles each waiting call: a rejection with `error`, else a resolve.
export function sk_settle(error) {
  const spy = window.__sk;
  if (spy) for (const settle of spy.settles.splice(0)) settle(error);
}
// Puts back the browser's `AudioContext`, `setSinkId` and `sinkId`.
export function sk_unspy() {
  const spy = window.__sk;
  if (!spy) return;
  delete window.__sk;
  window.AudioContext = spy.Real;
  const proto = spy.Real.prototype;
  if (spy.set) Object.defineProperty(proto, "setSinkId", spy.set); else delete proto.setSinkId;
  if (spy.id) Object.defineProperty(proto, "sinkId", spy.id); else delete proto.sinkId;
}
// The ids of the calls of `setSinkId`, as JSON.
export function sk_ids() { return JSON.stringify(window.__sk ? window.__sk.calls.map(([, id]) => id) : null); }
// Whether each call of `setSinkId` was on `ctx`.
export function sk_each_on(ctx) { return !!window.__sk && window.__sk.calls.every(([c]) => c === ctx); }
// Sets the sink of `ctx`, as an earlier capture left it.
export function sk_set_earlier(ctx, id) { ctx.__sk_sink = id; }
// The contexts made since the spy that are not closed, but `keep` and
// the contexts of the spy of `navigator.mediaDevices`.
export function sk_unclosed(keep) {
  const spy = window.__sk;
  const devices = window.__dv ? window.__dv.contexts : [];
  if (!spy) return -1;
  return spy.made.filter((c) => c !== keep && !devices.includes(c) && c.state !== "closed").length;
}
"#)]
extern "C" {
    pub(super) fn sk_spy(remove: bool);
    fn sk_settle(error: Option<String>);
    pub(super) fn sk_unspy();
    fn sk_ids() -> String;
    fn sk_each_on(ctx: &JsValue) -> bool;
    fn sk_set_earlier(ctx: &JsValue, id: &str);
    fn sk_unclosed(keep: &JsValue) -> i32;
}

/// The label of the speakers in [`LIST`].
const SPEAKERS: &str = "MacBook Pro Speakers";

/// A ready app with an earlier song on a live output, and the setup
/// steps listed from [`LIST`], with the output `choice`.  The spy of
/// `setSinkId` runs; with `remove`, the browser has no `setSinkId`.  `None`
/// when the browser holds the audio back.
async fn sink_app(choice: Option<&str>, remove: bool) -> Option<(StemApp, js_sys::Array)> {
    if held_back_by_the_browser().await {
        return None;
    }
    store::test_wipe().await;
    dv_unspy().await;
    sk_unspy();
    forget_devices();
    sk_spy(remove);
    let (mut app, posts) = ready_app();
    app.want_device = true;
    app.open_memory_song(engine::Song {
        sample_rate: RATE,
        frames: 1_000,
        stems: vec![engine::Stem {
            name: "lloyd".into(),
            left: vec![0.1; 1_000].into(),
            right: vec![0.1; 1_000].into(),
        }],
    });
    dv_spy_open(LIST, &JsValue::NULL, "{}");
    app.listen = ListenStage::Asking;
    listed_setup(&mut app).await;
    if let ListenStage::Setup(setup) = &mut app.listen {
        setup.output = choice.map(str::to_string);
    }
    Some((app, posts))
}

/// The audio context of the app's live output.
fn live_context(app: &StemApp) -> Option<JsValue> {
    match &app.output {
        Some(Output::Live(live)) => Some(live.audio_context().into()),
        _ => None,
    }
}

/// Frames until the start ends.  Whether a capture runs.
async fn started_capture(app: &mut StemApp) -> bool {
    let over = frames_until(app, |a| !matches!(a.listen, ListenStage::Starting(_))).await;
    assert!(over, "the start ends");
    matches!(app.listen, ListenStage::Running(_))
}

/// Stops the capture of `app`, if one runs, waits for its end, and ends
/// the spies.
async fn end_sink_test(app: &mut StemApp) {
    if let ListenStage::Running(running) = &app.listen {
        let running = running.clone();
        running.stop();
        finished(&running).await;
        frame(app);
    }
    sk_settle(Some("the test ended".into()));
    dv_unspy().await;
    sk_unspy();
    forget_devices();
}

/// Whether the spy of `getUserMedia` saw the open of a device.
fn input_opened() -> bool {
    dv_asked().contains("exact")
}

/// With an output chosen, the click sets the sink of the live output to
/// it, once, in its frame.  The input opens only after the promise
/// resolves.  Then the status names the output, and the next song reuses
/// the same output.
#[wasm_bindgen_test]
async fn the_click_sets_the_sink_of_the_live_output_before_the_input_opens() {
    let Some((mut app, _posts)) = sink_app(Some("spk"), false).await else {
        return;
    };
    let opened = engine::live::opened();
    app.start_input(&egui::Context::default());
    let live = live_context(&app);
    let (ids, on_live) = (sk_ids(), live.as_ref().is_some_and(sk_each_on));
    for _ in 0..15 {
        frame(&mut app);
        lt_sleep(20).await;
    }
    let waits = matches!(app.listen, ListenStage::Starting(_));
    let opened_before = input_opened();
    sk_settle(None);
    let runs = started_capture(&mut app).await;
    let (opened_after, status) = (input_opened(), app.status.clone());
    end_sink_test(&mut app).await;
    let reused_before = engine::live::opened();
    app.open_memory_song(engine::Song {
        sample_rate: RATE,
        frames: 1_000,
        stems: vec![engine::Stem {
            name: "acme".into(),
            left: vec![0.1; 1_000].into(),
            right: vec![0.1; 1_000].into(),
        }],
    });
    assert!(live.is_some(), "a live output");
    assert_eq!(ids, r#"["spk"]"#, "one call, in the click's frame");
    assert!(on_live, "the call is on the live output's context");
    assert_eq!(
        engine::live::opened(),
        opened,
        "the click reuses the output"
    );
    assert!(waits, "the start waits for the sink");
    assert!(!opened_before, "no open before the sink is set");
    assert!(runs, "the capture runs: {status}");
    assert!(opened_after, "the input opens after the sink is set");
    assert!(
        status.ends_with(&format!(", playing on {SPEAKERS}")),
        "the status: {status}"
    );
    assert_eq!(
        engine::live::opened(),
        reused_before,
        "the next song reuses it"
    );
    assert!(
        app.status.ends_with(&format!(", playing on {SPEAKERS}")),
        "the next song's status: {}",
        app.status
    );
}

/// A song with one stem named `name`, of 1,000 frames at [`RATE`].
fn song_named(name: &str) -> engine::Song {
    engine::Song {
        sample_rate: RATE,
        frames: 1_000,
        stems: vec![engine::Stem {
            name: name.into(),
            left: vec![0.1; 1_000].into(),
            right: vec![0.1; 1_000].into(),
        }],
    }
}

/// A new live output plays on the default device, so the status no longer
/// names the sink of the output before it.  The second song reuses the new
/// output (review round 2 of M4, finding 2-3).  With no sink, each status
/// says "the system output", never the Debug form of cpal's device id
/// (finding 3-9 of review round 3).
#[wasm_bindgen_test]
async fn a_new_output_forgets_the_sink_of_the_output_before_it() {
    let Some((mut app, _posts)) = sink_app(Some("spk"), false).await else {
        return;
    };
    app.start_input(&egui::Context::default());
    sk_settle(None);
    let runs = started_capture(&mut app).await;
    let with_sink = app.status.clone();
    end_sink_test(&mut app).await;
    app.output = None;
    let opened = engine::live::opened();
    app.open_memory_song(song_named("lloyd"));
    let opened_new = engine::live::opened() == opened + 1;
    let device = match &app.output {
        Some(Output::Live(live)) => live.device_name.clone(),
        _ => panic!("a new live output: {}", app.status),
    };
    let after_the_open = app.status.clone();
    app.open_memory_song(song_named("acme"));
    assert!(runs, "the capture runs: {with_sink}");
    assert!(
        with_sink.ends_with(&format!(", playing on {SPEAKERS}")),
        "the status with the sink: {with_sink}"
    );
    assert!(opened_new, "the first song opens a new output");
    assert_ne!(device, SPEAKERS, "the new output's device");
    assert_eq!(
        engine::live::opened(),
        opened + 1,
        "the second song reuses it"
    );
    let system_output = format!(", playing on {}", crate::SYSTEM_OUTPUT);
    for (when, status) in [("the open", &after_the_open), ("the reuse", &app.status)] {
        assert!(
            status.ends_with(&system_output),
            "the status after {when}: {status}"
        );
        assert!(
            !status.contains("DeviceId("),
            "the status after {when}: {status}"
        );
    }
}

/// With the choice "Default", the call names the device of the default
/// entry's group, never "default".
#[wasm_bindgen_test]
async fn the_choice_default_sets_the_device_of_its_group() {
    let Some((mut app, _posts)) = sink_app(None, false).await else {
        return;
    };
    app.start_input(&egui::Context::default());
    let ids = sk_ids();
    end_sink_test(&mut app).await;
    started_capture(&mut app).await;
    assert_eq!(ids, r#"["spk"]"#);
}

/// An output whose sink an earlier capture set gets the new choice.  An
/// output whose sink is already the choice gets no call, and the input
/// opens at once.
#[wasm_bindgen_test]
async fn a_reused_output_gets_the_new_sink_only_when_it_differs() {
    let Some((mut app, _posts)) = sink_app(Some("spk"), false).await else {
        return;
    };
    sk_set_earlier(&live_context(&app).expect("a live output"), "bh-out");
    app.start_input(&egui::Context::default());
    let ids = sk_ids();
    end_sink_test(&mut app).await;
    started_capture(&mut app).await;
    assert_eq!(ids, r#"["spk"]"#, "an earlier sink changes");

    let Some((mut app, _posts)) = sink_app(Some("spk"), false).await else {
        return;
    };
    sk_set_earlier(&live_context(&app).expect("a live output"), "spk");
    app.start_input(&egui::Context::default());
    let ids = sk_ids();
    let runs = started_capture(&mut app).await;
    end_sink_test(&mut app).await;
    assert_eq!(ids, "[]", "the same sink: no call");
    assert!(runs, "the capture runs: {}", app.status);
}

/// Without `setSinkId`, the click makes no call, the setup says so, and
/// the capture runs.
#[wasm_bindgen_test]
async fn without_set_sink_id_no_call_and_the_setup_says_so() {
    let Some((mut app, _posts)) = sink_app(Some("spk"), true).await else {
        return;
    };
    let setup = setup_of(&app).cloned().expect("the setup steps");
    app.start_input(&egui::Context::default());
    let ids = sk_ids();
    let runs = started_capture(&mut app).await;
    end_sink_test(&mut app).await;
    assert!(!setup.has_sink_id);
    assert_eq!(
        crate::listen::setup_text(setup.platform, setup.has_sink_id).play_body,
        NO_SINK_TEXT
    );
    assert_eq!(setup.sink(), None);
    assert_eq!(ids, "[]", "no call");
    assert!(runs, "the capture runs: {}", app.status);
}

/// A `setSinkId` that rejects undoes the start: the input does not open,
/// the job is cancelled, the capture context closes, the earlier song shows
/// again, and the status says the error.
#[wasm_bindgen_test]
async fn a_rejected_sink_undoes_the_start() {
    let Some((mut app, posts)) = sink_app(Some("spk"), false).await else {
        return;
    };
    let live = live_context(&app).expect("a live output");
    app.start_input(&egui::Context::default());
    let growing = app.growing.is_some();
    sk_settle(Some("the test refuses".into()));
    let runs = started_capture(&mut app).await;
    let opened = input_opened();
    let closed = wait_until(|| sk_unclosed(&live) == 0, 2_000).await;
    let unclosed = sk_unclosed(&live);
    end_sink_test(&mut app).await;
    assert!(growing, "the click opened the growing song");
    assert!(!runs, "no capture runs");
    assert!(!opened, "the input did not open");
    assert!(closed, "the capture context closes: {unclosed} open");
    assert_eq!(grows(&posts), vec![(None, 0, true)], "the job is cancelled");
    assert!(app.growing.is_none());
    let names: Vec<String> = app
        .song
        .as_ref()
        .map(|s| s.lanes.iter().map(|l| l.name.clone()).collect())
        .unwrap_or_default();
    assert_eq!(names, vec!["lloyd"], "the earlier song");
    assert!(app.status.contains("the test refuses"), "{}", app.status);
}

/// The script of index.html, which sets the audio session.
fn index_script() -> &'static str {
    const INDEX: &str = include_str!("../../../../index.html");
    let start = INDEX.find("<script>").expect("a script") + "<script>".len();
    let end = INDEX.find("</script>").expect("its end");
    &INDEX[start..end]
}

/// M4, finding 1-44 of review round 1: each `getUserMedia` of the input
/// route sees "play-and-record", since WebKit refuses it in "playback".
/// The type is "playback" again after the list, and after the release of
/// an open input.
#[wasm_bindgen_test]
async fn the_input_route_asks_for_play_and_record_then_gives_playback_back() {
    dv_unspy().await;
    dv_session(false);
    dv_spy(LIST, false);
    let listed = devices::list().await;
    let after_list = dv_session_type();
    let opened = devices::open("bh").await;
    let while_open = dv_session_type();
    if let Ok(stream) = &opened {
        devices::release(stream);
        devices::release(stream);
    }
    let (types, after, holds) = (dv_types(), dv_session_type(), dv_holds());
    dv_unspy().await;
    dv_unsession();
    assert!(listed.is_ok(), "{:?}", listed.err());
    assert!(opened.is_ok(), "{:?}", opened.err());
    assert_eq!(types, r#"["play-and-record","play-and-record"]"#);
    assert_eq!(after_list.as_deref(), Some("playback"), "after the list");
    assert_eq!(
        while_open.as_deref(),
        Some("play-and-record"),
        "while the input is open"
    );
    assert_eq!(after.as_deref(), Some("playback"), "after the release");
    assert_eq!(holds, 0, "a second release of one stream does nothing");
}

/// M4, finding 1-44 of review round 1: a refused list or open gives
/// "playback" back, and its error says what to do.
#[wasm_bindgen_test]
async fn a_refused_input_gives_playback_back_and_says_what_to_do() {
    dv_unspy().await;
    dv_session(false);
    dv_spy(LIST, true);
    let listed = devices::list().await;
    let after_list = dv_session_type();
    let opened = devices::open("bh").await;
    let (types, after, holds) = (dv_types(), dv_session_type(), dv_holds());
    dv_unspy().await;
    dv_unsession();
    assert_eq!(types, r#"["play-and-record","play-and-record"]"#);
    for error in [listed.err(), opened.err()] {
        let error = error.unwrap_or_default();
        assert!(error.starts_with(INPUT_HELP_TEXT), "{error}");
        assert!(error.contains("NotAllowedError"), "{error}");
    }
    assert_eq!(after_list.as_deref(), Some("playback"), "after the list");
    assert_eq!(after.as_deref(), Some("playback"), "after the open");
    assert_eq!(holds, 0);
}

/// M4, finding 1-44 of review round 1: with no `navigator.audioSession`,
/// as in Chrome, the input route lists and opens with no error.
#[wasm_bindgen_test]
async fn with_no_audio_session_the_input_route_changes_nothing() {
    dv_unspy().await;
    dv_session(true);
    dv_spy(LIST, false);
    let listed = devices::list().await;
    let opened = devices::open("bh").await;
    if let Ok(stream) = &opened {
        devices::release(stream);
    }
    let (types, after, holds) = (dv_types(), dv_session_type(), dv_holds());
    dv_unspy().await;
    dv_unsession();
    assert!(listed.is_ok(), "{:?}", listed.err());
    assert!(opened.is_ok(), "{:?}", opened.err());
    assert_eq!(types, "[null,null]");
    assert_eq!(after, None, "no audio session comes");
    assert_eq!(holds, 0);
}

/// M4, finding 1-44 of review round 1: the `pageshow` handler of
/// index.html keeps "play-and-record" while an input is open, also after
/// a fall back to "ambient" (finding 2-7 of review round 2).  After the
/// release, it sets "playback" again.
#[wasm_bindgen_test]
async fn a_pageshow_while_an_input_is_open_keeps_play_and_record() {
    dv_unspy().await;
    dv_session(false);
    dv_spy(LIST, false);
    dv_run(index_script());
    let opened = devices::open("bh").await;
    dv_pageshow();
    let while_open = dv_session_type();
    dv_set_session_type("ambient");
    dv_pageshow();
    let from_ambient = dv_session_type();
    if let Ok(stream) = &opened {
        devices::release(stream);
    }
    dv_set_session_type("ambient");
    dv_pageshow();
    let after = dv_session_type();
    dv_unspy().await;
    dv_unsession();
    assert!(opened.is_ok(), "{:?}", opened.err());
    assert_eq!(while_open.as_deref(), Some("play-and-record"));
    assert_eq!(
        from_ambient.as_deref(),
        Some("play-and-record"),
        "the handler sets play-and-record again after a fall back to ambient"
    );
    assert_eq!(
        after.as_deref(),
        Some("playback"),
        "the handler runs after the release"
    );
}

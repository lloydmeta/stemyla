//! Browser tests of the input route (Step 4 of
//! `plans/completed/listen-along-m4.md`): the click of "Start listening", the
//! growing song of an input capture, its monitor, its warnings and the
//! refusal of the output.  The spy of `devices.rs` replaces
//! `navigator.mediaDevices`, and the test delivers the worker's replies.

use super::devices::{
    dv_session, dv_session_type, dv_spy, dv_spy_open, dv_unsession, dv_unspy, sk_spy, sk_unspy,
};
use super::growing::{Cause, decode_responder, failures, link, names, stored};
use super::separate::{
    NAME, capture_separations, deliver, deliver_stored_and_done, frame, frames_until, plant_parts,
    ready_app,
};
use super::*;
use crate::listen::growing::CAPTURE_LANES;
use crate::listen::{
    INPUT_GROWING_STATUS, INPUT_KEY, INPUT_VOICE_PROCESSING_TEXT, MONO_TEXT, OUTPUT_KEY,
    OutputCheck, Setup,
};
use crate::{ListenStage, Output, StemApp};
use eframe::egui;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

#[wasm_bindgen(inline_js = r#"
// The gain of each node that the worklet node of `graph` plays to, as
// JSON, with null for a node that has no gain.  It reads the connections
// that `lt_spy_connects` records.
export function in_monitor_gains(graph) {
  const to = (window.__lt_connects || []).filter(([from]) => from === graph.node).map(([, t]) => t);
  return JSON.stringify(to.map((t) => (t.gain ? t.gain.value : null)));
}
"#)]
extern "C" {
    fn in_monitor_gains(graph: &JsValue) -> String;
}

/// A Mac with BlackHole, whose default output is the loopback device.
const REFUSED: &str = r#"[
  ["audioinput", "bh", "BlackHole 2ch (Virtual)", "g-bh"],
  ["audioinput", "mic", "MacBook Pro Microphone", "g-mac"],
  ["audiooutput", "default", "Default - BlackHole 2ch (Virtual)", "g-bh"],
  ["audiooutput", "bh-out", "BlackHole 2ch (Virtual)", "g-bh"]
]"#;

/// The same Mac, whose default output is its speakers.
const FINE: &str = r#"[
  ["audioinput", "bh", "BlackHole 2ch (Virtual)", "g-bh"],
  ["audioinput", "mic", "MacBook Pro Microphone", "g-mac"],
  ["audiooutput", "default", "MacBook Pro Speakers", "g-mac"],
  ["audiooutput", "bh-out", "BlackHole 2ch (Virtual)", "g-bh"]
]"#;

/// Removes the remembered devices, so each test picks from its own list.
pub(super) fn forget_devices() {
    keep(INPUT_KEY, None);
    keep(OUTPUT_KEY, None);
}

/// The setup steps of `app`, if they are open.
pub(super) fn setup_of(app: &StemApp) -> Option<&Setup> {
    match &app.listen {
        ListenStage::Setup(setup) => Some(setup),
        _ => None,
    }
}

/// One egui frame of the app inside a pass of egui, which the setup steps
/// need to draw their modal.
pub(super) fn drawn_frame(app: &mut StemApp) {
    let ctx = egui::Context::default();
    ctx.begin_pass(egui::RawInput::default());
    app.poll_separator(&ctx);
    app.apply_inbox(&ctx);
    app.listen_dialog(&ctx);
    // No painter applies the textures of a test's pass.
    ctx.end_pass().textures_delta.clear();
}

/// "An input device": the setup steps open, and drawn frames run every
/// 20 ms until the spy's device list reaches them, at most 10 s.
pub(super) async fn listed_setup(app: &mut StemApp) {
    app.open_setup(&egui::Context::default());
    let mut listed = false;
    for _ in 0..500 {
        drawn_frame(app);
        listed = setup_of(app).is_some_and(|s| s.listed);
        if listed {
            break;
        }
        lt_sleep(20).await;
    }
    assert!(listed, "the device list reaches the setup steps");
}

/// "Start listening", then the frames until the capture runs.  The error
/// of the status when it does not.
async fn start_listening(app: &mut StemApp) -> Result<Running, String> {
    app.start_input(&egui::Context::default());
    let over = frames_until(app, |a| !matches!(a.listen, ListenStage::Starting(_))).await;
    assert!(over, "the start ends");
    match &app.listen {
        ListenStage::Running(running) => {
            started(running);
            Ok(running.clone())
        }
        _ => Err(app.status.clone()),
    }
}

/// An input capture with no separation, of a silent input whose track adds
/// `settings` (JSON) to its `getSettings()`.  It gives the capture, and the
/// gains that its worklet plays to.  `None` when the browser holds the
/// audio back.
async fn silent_input(settings: &str) -> Option<(StemApp, Running, String)> {
    if held_back_by_the_browser().await {
        return None;
    }
    store::test_wipe().await;
    dv_unspy().await;
    forget_devices();
    dv_spy_open(FINE, &JsValue::NULL, settings);
    let mut app = StemApp {
        want_device: false,
        ..StemApp::default()
    };
    listed_setup(&mut app).await;
    lt_spy_connects();
    let running = start_listening(&mut app).await;
    let gains = running
        .as_ref()
        .map(|r| in_monitor_gains(&r.graph()))
        .unwrap_or_default();
    let plays_to_the_output = running
        .as_ref()
        .is_ok_and(|r| lt_plays_to_the_output(&r.graph()));
    lt_unspy_connects();
    dv_unspy().await;
    assert!(running.is_ok(), "{:?}", running.as_ref().err());
    assert!(
        !plays_to_the_output,
        "the monitor never plays to the output"
    );
    Some((app, running.unwrap(), gains))
}

/// Stops a capture, and waits for its end.
async fn stop(running: &Running) {
    running.stop();
    finished(running).await;
    forget_devices();
}

/// With the model ready, the click of "Start listening" opens the growing
/// song of 7 lanes on the output, as the tab route does.  Its stems play
/// while it grows, its status names no tab, and after the stop the same
/// player plays on.
#[wasm_bindgen_test]
async fn an_input_capture_is_the_open_song_of_the_click_and_plays_on() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    dv_unspy().await;
    forget_devices();
    let (mut app, posts) = ready_app();
    let frames_cell = Rc::new(Cell::new(0));
    app.decoder = decode_responder(Rc::clone(&frames_cell), false, false);
    let (left, right) = tone(2 * RATE as usize, 0.25);
    let Some(source) = running_source(&left, &right).await else {
        return;
    };
    dv_spy_open(FINE, &lt_stream(&source), "{}");
    listed_setup(&mut app).await;
    assert_eq!(setup_of(&app).map(Setup::check), Some(OutputCheck::Fine));

    // The click's frame: the song is open before the input opens.
    app.start_input(&egui::Context::default());
    assert_eq!(capture_separations(&posts), 1, "the click posts the job");
    assert_eq!(names(&app), Vec::from(CAPTURE_LANES.map(String::from)));
    let params = app.params.clone().expect("params");
    assert!(params.growing(), "growing");
    match &app.output {
        Some(Output::Silent(player)) => {
            assert!(Arc::ptr_eq(player.params(), &params), "the output plays it")
        }
        _ => panic!("an output"),
    }
    assert_eq!(link(&app).source(), crate::listen::Source::Input);
    assert_eq!(app.status, INPUT_GROWING_STATUS, "the status names no tab");
    let serial = app.song_serial;

    let over = frames_until(&mut app, |a| !matches!(a.listen, ListenStage::Starting(_))).await;
    dv_unspy().await;
    assert!(over, "the start ends");
    let ListenStage::Running(running) = &app.listen else {
        panic!("a capture runs: {}", app.status);
    };
    let running = running.clone();
    started(&running);
    lt_play(&source);
    let Some(id) = session_within(&running, &source, 5_000).await else {
        return;
    };
    assert!(
        running
            .listening()
            .line()
            .starts_with("Listening to the input"),
        "{}",
        running.listening().line()
    );

    // The stems play while the song grows.
    deliver(&app, stored(294_400, usize::MAX));
    frame(&mut app);
    assert_eq!(params.ready(), 294_400);
    assert!(params.growing());
    assert_eq!(app.status, INPUT_GROWING_STATUS);

    // The stop, then `done`: the same player plays on.
    let ended = source_ended(&source, left.len()).await;
    lt_sleep(200).await;
    running.stop();
    let done = finished(&running).await;
    lt_close(&source).await;
    if !ended.came() {
        forget_devices();
        return;
    }
    let frames = done.frames;
    frames_cell.set(frames);
    plant_parts(&id, frames).await;
    frame(&mut app);
    deliver_stored_and_done(&app, frames);
    let end = frames_until(&mut app, |a| a.growing.is_none() && a.opening.is_none()).await;
    assert!(end, "the end came: {}", app.status);
    forget_devices();
    assert_eq!(app.song_serial, serial, "no open after the click");
    let now = app.params.clone().expect("params");
    assert!(Arc::ptr_eq(&now, &params), "the same SharedParams");
    assert_eq!(names(&app), Vec::from(CAPTURE_LANES.map(String::from)));
    assert!(!params.growing(), "the growth ended");
    assert_eq!(params.ready(), frames as u64);
}

/// Test 13b of M4 of graphs-while-live: a capture with no live stems has
/// the same link and the same `stored`, so each of its lanes has its wave
/// too.  The spy removes `setSinkId`, so an input capture has no live
/// stems.
#[wasm_bindgen_test]
fn each_lane_of_a_capture_with_no_live_stems_has_its_wave() {
    sk_unspy();
    sk_spy(true);
    let gone = !crate::listen::devices::has_sink_id();
    if gone {
        super::growing::assert_each_lane_of_a_growing_song_has_its_wave(
            crate::listen::Source::Input,
            false,
        );
    }
    sk_unspy();
    assert!(gone, "the spy removes setSinkId");
}

/// M3 of `plans/active/play-while-stemming-files.md` (D2): the core of a
/// capture has its start state when it is made.  With no live stems, no
/// automatic start comes.  The link and its core agree.
#[wasm_bindgen_test]
fn the_core_of_a_capture_is_armed_only_with_live_stems() {
    use crate::playback::Start;
    sk_unspy();
    sk_spy(true);
    let gone = !crate::listen::devices::has_sink_id();
    let start_of = |source| {
        let (mut app, _posts) = ready_app();
        let _feed = app.begin_capture_separation(NAME, source);
        let link = link(&app);
        (link.core.growth.start(), link.live_stems())
    };
    let input = start_of(crate::listen::Source::Input);
    let tab = start_of(crate::listen::Source::Tab);
    sk_unspy();
    assert!(gone, "the spy removes setSinkId");
    assert_eq!(input, (Start::Cancelled, false), "an input, no setSinkId");
    assert_eq!(tab, (Start::Armed, true), "a tab");
}

/// The status of a growing song from an input names no tab.
#[wasm_bindgen_test]
fn the_status_of_a_growing_input_capture_names_no_tab() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Input);
    deliver(&app, stored(300_000, usize::MAX));
    frame(&mut app);
    assert_eq!(app.status, INPUT_GROWING_STATUS);
    assert!(!app.status.to_lowercase().contains("tab"), "{}", app.status);
}

/// After each failure of the stems of an input capture, the monitor's gain
/// stays 0: the output can be the loopback device.
#[wasm_bindgen_test]
fn a_failure_of_an_input_capture_keeps_the_monitor_at_0() {
    let causes: [Cause; 4] = failures();
    for (cause, fail) in causes {
        let (mut app, _posts) = ready_app();
        let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Input);
        let link = link(&app);
        link.monitor(&context());
        let params = app.params.clone().expect("params");
        deliver(&app, stored(300_000, usize::MAX));
        params.playing.store(true, Relaxed);
        fail(&app);
        assert!(link.core.failed(), "{cause}: failed");
        assert!(!params.playing.load(Relaxed), "{cause}: playing");
        assert_eq!(link.gain_value(), Some(0.0), "{cause}: the monitor's gain");
    }
}

/// An input capture with no separation plays its monitor to a gain node
/// at 0, never to the output of its context.
#[wasm_bindgen_test]
async fn an_input_capture_with_no_separation_plays_its_monitor_to_a_gain_at_0() {
    let Some((_app, running, gains)) = silent_input("{}").await else {
        return;
    };
    stop(&running).await;
    assert_eq!(gains, "[0]", "the worklet plays only to a gain at 0");
}

/// An input stream has no `suppressLocalAudioPlayback`.  The input route
/// shows no warning of an unmuted tab, and keeps the tab route's key.
#[wasm_bindgen_test]
async fn an_input_capture_sets_no_not_muted_and_keeps_the_tab_audio_key() {
    keep(TAB_AUDIO_KEY, Some(TAB_AUDIO_NONE.into()));
    let Some((_app, running, _)) = silent_input("{}").await else {
        keep(TAB_AUDIO_KEY, None);
        return;
    };
    let listening = running.listening();
    let key = crate::listen::web::kept(TAB_AUDIO_KEY);
    stop(&running).await;
    keep(TAB_AUDIO_KEY, None);
    assert!(!listening.not_muted, "{listening:?}");
    assert_eq!(key.as_deref(), Some(TAB_AUDIO_NONE), "the key stays");
}

/// An input of one channel puts `MONO_TEXT` in the warnings.
#[wasm_bindgen_test]
async fn an_input_of_one_channel_warns_of_mono() {
    let Some((_app, running, _)) = silent_input(r#"{"channelCount":1}"#).await else {
        return;
    };
    let warnings = running.listening().warnings();
    stop(&running).await;
    assert!(
        warnings.iter().any(|w| w == MONO_TEXT),
        "the warnings: {warnings:?}"
    );
}

/// An input whose browser changes its sound says so.
#[wasm_bindgen_test]
async fn an_input_with_voice_processing_says_so() {
    let Some((_app, running, _)) = silent_input(r#"{"echoCancellation":true}"#).await else {
        return;
    };
    let warnings = running.listening().warnings();
    stop(&running).await;
    assert!(
        warnings.iter().any(|w| w == INPUT_VOICE_PROCESSING_TEXT),
        "the warnings: {warnings:?}"
    );
}

/// The page refuses to start when the stems would play into the loopback
/// input: the check is `Refuse`, "Start listening" is off, and no capture
/// starts.  The same list with the speakers as the default output is fine.
/// The spy of `setSinkId` gives each browser a `setSinkId`: with none, the
/// page never refuses.  No capture starts, so no call waits for the spy.
#[wasm_bindgen_test]
async fn the_page_refuses_an_output_that_is_the_loopback_input() {
    dv_unspy().await;
    sk_unspy();
    forget_devices();
    sk_spy(false);
    let (mut app, posts) = ready_app();
    dv_spy(REFUSED, false);
    listed_setup(&mut app).await;
    let refused = setup_of(&app).cloned().expect("the setup steps");
    app.start_input(&egui::Context::default());
    drawn_frame(&mut app);
    let stays_open = setup_of(&app).is_some();
    let separations = capture_separations(&posts);
    let grows = app.growing.is_some();
    dv_unspy().await;

    dv_spy(FINE, false);
    app.listen = ListenStage::Asking;
    listed_setup(&mut app).await;
    dv_unspy().await;
    sk_unspy();
    let fine = setup_of(&app).cloned().expect("the setup steps");
    app.listen = ListenStage::Closed;
    assert!(refused.has_sink_id, "the spy gives setSinkId");
    assert_eq!(refused.input.as_deref(), Some("bh"));
    assert_eq!(refused.check(), OutputCheck::Refuse);
    assert!(!refused.can_start(), "\"Start listening\" is off");
    assert!(stays_open, "the setup steps stay open");
    assert_eq!(separations, 0, "no capture starts");
    assert!(!grows, "no growing song");
    assert_eq!(fine.check(), OutputCheck::Fine);
    assert!(fine.can_start(), "\"Start listening\" is on");
}

/// The maintainer's decision in review round 3 of M4: with no `setSinkId`,
/// a default output on the loopback input does not refuse the start.  The
/// capture separates while it grows, but no stem plays before the stop,
/// also after the time of the automatic start.  "Go live" is off, and the
/// row says why.  At the end, the song opens with its stems, paused.
#[wasm_bindgen_test]
async fn with_no_set_sink_id_the_stems_wait_for_the_stop() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    dv_unspy().await;
    sk_unspy();
    forget_devices();
    sk_spy(true);
    let (mut app, posts) = ready_app();
    let frames_cell = Rc::new(Cell::new(0));
    app.decoder = decode_responder(Rc::clone(&frames_cell), false, false);
    let (left, right) = tone(2 * RATE as usize, 0.25);
    let Some(source) = running_source(&left, &right).await else {
        sk_unspy();
        return;
    };
    dv_spy_open(REFUSED, &lt_stream(&source), "{}");
    listed_setup(&mut app).await;
    let setup = setup_of(&app).cloned().expect("the setup steps");
    assert!(!setup.has_sink_id, "the spy removes setSinkId");
    assert_eq!(setup.check(), OutputCheck::Refuse, "the same device");
    assert!(setup.can_start(), "\"Start listening\" is on");

    app.start_input(&egui::Context::default());
    assert_eq!(capture_separations(&posts), 1, "the click posts the job");
    let params = app.params.clone().expect("params");
    let over = frames_until(&mut app, |a| !matches!(a.listen, ListenStage::Starting(_))).await;
    dv_unspy().await;
    assert!(over, "the start ends");
    let ListenStage::Running(running) = &app.listen else {
        sk_unspy();
        panic!("a capture runs: {}", app.status);
    };
    let running = running.clone();
    started(&running);
    lt_play(&source);
    let Some(id) = session_within(&running, &source, 5_000).await else {
        sk_unspy();
        return;
    };
    plant_parts(&id, 2 * RATE as usize).await;
    deliver(&app, stored(294_400, usize::MAX));
    // Past the time of the automatic start: the start delay is 0 here.
    for _ in 0..75 {
        frame(&mut app);
        lt_sleep(20).await;
    }
    let start = link(&app).core.growth.start();
    let play_before_the_stop = app.play_enabled();
    let off_text_before_the_stop = app.play_off_text();
    let playing_before_the_stop = params.playing.load(Relaxed);
    let row = app.capture_row().expect("the row of the growing song");
    let capture_warnings = app
        .listening_row()
        .map(|row| row.warnings())
        .expect("the row of the capture");
    let ready_before_the_stop = params.ready();

    let ended = source_ended(&source, left.len()).await;
    lt_sleep(200).await;
    running.stop();
    let done = finished(&running).await;
    lt_close(&source).await;
    if !ended.came() {
        sk_unspy();
        forget_devices();
        return;
    }
    let frames = done.frames;
    frames_cell.set(frames);
    plant_parts(&id, frames).await;
    frame(&mut app);
    deliver_stored_and_done(&app, frames);
    let end = frames_until(&mut app, |a| a.growing.is_none() && a.opening.is_none()).await;
    sk_unspy();
    forget_devices();
    assert_eq!(ready_before_the_stop, 294_400, "the stems separate");
    assert_eq!(
        start,
        crate::playback::Start::Cancelled,
        "no automatic start"
    );
    assert!(!playing_before_the_stop, "no stem plays before the stop");
    assert!(!play_before_the_stop, "Play is off before the stop");
    assert_eq!(
        off_text_before_the_stop,
        crate::listen::NO_SINK_TEXT,
        "finding 8-1 of review round 8: the hover of Play says that the stems play after the stop"
    );
    assert!(!row.go_live_on(), "\"Go live\" is off");
    assert!(
        row.line().ends_with(crate::listen::NO_SINK_TEXT),
        "the row: {}",
        row.line()
    );
    assert!(
        !says_no_sink(&capture_warnings),
        "finding 7-2 of review round 7: only the row of the growing song says why: {capture_warnings:?}"
    );
    assert!(end, "the end came: {}", app.status);
    assert_eq!(names(&app), Vec::from(CAPTURE_LANES.map(String::from)));
    assert!(!params.growing(), "the growth ended");
    assert!(!params.playing.load(Relaxed), "the song opens paused");
    assert!(app.play_enabled(), "Play is on after the end");
}

/// What Play does while a capture runs with the model not ready, and after
/// its end (intent review of M4, round 1).
#[derive(Debug)]
struct PlayGate {
    /// Play is on while the capture runs.
    on_while_running: bool,
    /// The earlier song plays while the capture runs.
    plays_while_running: bool,
    /// The warnings of the status row while the capture runs.
    warnings: Vec<String>,
    /// The hover text of Play while the capture runs.
    off_text_while_running: &'static str,
    /// Play is on after the end.
    on_after_the_end: bool,
}

/// An earlier song plays, and a capture from `source` starts with the
/// model not ready.  The spy of `setSinkId` runs, so each browser has a
/// `setSinkId`.  With `remove`, the browser has none.  The app opens no
/// live output, so no call of `setSinkId` waits for the spy.  `None` when
/// the browser holds the audio back.
async fn play_while_listening(source: crate::listen::Source, remove: bool) -> Option<PlayGate> {
    if held_back_by_the_browser().await {
        return None;
    }
    store::test_wipe().await;
    dv_unspy().await;
    sk_unspy();
    forget_devices();
    sk_spy(remove);
    let mut app = StemApp {
        want_device: false,
        ..StemApp::default()
    };
    app.open_memory_song(engine::Song {
        sample_rate: RATE,
        frames: 1_000,
        stems: vec![engine::Stem {
            name: "lloyd".into(),
            left: vec![0.1; 1_000].into(),
            right: vec![0.1; 1_000].into(),
        }],
    });
    let params = app.params.clone().expect("params");
    params.playing.store(true, Relaxed);
    let (running, tab) = match source {
        crate::listen::Source::Input => {
            dv_spy_open(FINE, &JsValue::NULL, "{}");
            listed_setup(&mut app).await;
            let running = start_listening(&mut app).await;
            dv_unspy().await;
            (running, None)
        }
        crate::listen::Source::Tab => {
            let silence = vec![0.0; RATE as usize];
            let Some(tab) = running_source(&silence, &silence).await else {
                sk_unspy();
                return None;
            };
            let limits = options(crate::listen::LIMIT_FRAMES, crate::listen::SILENCE_FRAMES);
            let running = capture(&tab, limits).await;
            app.listen = ListenStage::Running(running.clone());
            (Ok(running), Some(tab))
        }
    };
    let Ok(running) = running else {
        sk_unspy();
        // Safari can let the guard's context run, then hold back the
        // capture's context (TD-96).
        let why = format!("the capture did not start: {}", app.status);
        assert!(held_back_now(&why).await, "a capture runs: {}", app.status);
        return None;
    };
    frame(&mut app);
    let on_while_running = app.play_enabled();
    let plays_while_running = params.playing.load(Relaxed);
    let off_text_while_running = app.play_off_text();
    let warnings = app
        .listening_row()
        .map(|row| row.warnings())
        .unwrap_or_default();
    running.stop();
    finished(&running).await;
    let end = frames_until(&mut app, |a| matches!(a.listen, ListenStage::Closed)).await;
    let on_after_the_end = app.play_enabled();
    sk_unspy();
    forget_devices();
    if let Some(tab) = tab {
        lt_close(&tab).await;
    }
    assert!(end, "the capture ends: {}", app.status);
    Some(PlayGate {
        on_while_running,
        plays_while_running,
        off_text_while_running,
        warnings,
        on_after_the_end,
    })
}

/// Whether the warnings of a capture's status row say that the browser
/// cannot choose an output, in either form.
fn says_no_sink(warnings: &[String]) -> bool {
    warnings
        .iter()
        .any(|w| w == crate::listen::NO_SINK_TEXT || w == crate::listen::NO_SINK_CAPTURE_TEXT)
}

/// Intent review of M4, round 1: with no `setSinkId`, an input capture
/// with no separation turns Play off until its end, and pauses the earlier
/// song.  The status row says why (finding 7-1 of review round 7).
#[wasm_bindgen_test]
async fn with_no_set_sink_id_an_input_capture_with_no_separation_plays_nothing() {
    let Some(gate) = play_while_listening(crate::listen::Source::Input, true).await else {
        return;
    };
    assert!(!gate.on_while_running, "Play is off while the capture runs");
    assert!(
        !gate.plays_while_running,
        "the earlier song pauses: {gate:?}"
    );
    assert_eq!(
        gate.warnings.first().map(String::as_str),
        Some(crate::listen::NO_SINK_CAPTURE_TEXT),
        "the row says why, and that the end opens no stems: {:?}",
        gate.warnings
    );
    assert_eq!(
        gate.off_text_while_running,
        crate::listen::NO_SINK_CAPTURE_TEXT,
        "finding 8-1 of review round 8: the hover of Play says that the end opens no stems"
    );
    assert!(gate.on_after_the_end, "Play is on after the end");
}

/// Intent review of M4, round 1: with `setSinkId`, an input capture with no
/// separation keeps Play on, and the earlier song plays on.
#[wasm_bindgen_test]
async fn with_set_sink_id_an_input_capture_keeps_play_on() {
    let Some(gate) = play_while_listening(crate::listen::Source::Input, false).await else {
        return;
    };
    assert!(gate.on_while_running, "Play is on while the capture runs");
    assert!(gate.plays_while_running, "the earlier song plays on");
    assert!(!says_no_sink(&gate.warnings), "{:?}", gate.warnings);
    assert!(gate.on_after_the_end, "Play is on after the end");
}

/// Intent review of M4, round 1: a tab capture keeps Play on, also with no
/// `setSinkId`.
#[wasm_bindgen_test]
async fn a_tab_capture_keeps_play_on() {
    let Some(gate) = play_while_listening(crate::listen::Source::Tab, true).await else {
        return;
    };
    assert!(gate.on_while_running, "Play is on while the capture runs");
    assert!(gate.plays_while_running, "the earlier song plays on");
    assert!(!says_no_sink(&gate.warnings), "{:?}", gate.warnings);
    assert!(gate.on_after_the_end, "Play is on after the end");
}

/// M4, finding 1-44 of review round 1: an input capture holds the audio
/// session at "play-and-record" while it runs.  Its stop gives "playback"
/// back.
#[wasm_bindgen_test]
async fn the_stop_of_an_input_capture_gives_playback_back() {
    dv_session(false);
    let Some((_app, running, _)) = silent_input("{}").await else {
        dv_unsession();
        return;
    };
    let while_running = dv_session_type();
    stop(&running).await;
    let after = dv_session_type();
    dv_unsession();
    assert_eq!(while_running.as_deref(), Some("play-and-record"));
    assert_eq!(after.as_deref(), Some("playback"), "after the stop");
}

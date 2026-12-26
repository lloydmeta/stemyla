//! Browser tests of the open at the click of a growing song (Step 4 of
//! `plans/completed/listen-along-m3.md`): the link, the monitor, the ready
//! count from the separator's `onmessage`, the failures and the controls.
//! A real capture runs with the fake writer, and the test delivers the
//! worker's replies.

use super::separate::{
    NAME, STEMS, deliver, deliver_stored_and_done, frame, frames_until, meta_of, plant_parts,
    ready_app,
};
use super::*;
use crate::listen::growing::{CaptureLink, StemGrowth};
use crate::listen::tests::{noise, reference};
use crate::{ListenStage, Output, StemApp, listen};
use engine::overview::GrowingOverview;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use stem_protocol::{Peaks, Reply, kind};

#[wasm_bindgen(inline_js = r#"
export function gt_connect(from, to) { from.connect(to); }
export function gt_error_event() { return new ErrorEvent("error", { message: "the worker trapped" }); }
export function gt_now() { return performance.now(); }
"#)]
extern "C" {
    fn gt_connect(from: &JsValue, to: &JsValue);
    fn gt_error_event() -> JsValue;
    fn gt_now() -> f64;
}

/// The lane names of the growing song of a capture, in the order of
/// `with_original_files`: the stems in the worker's order, then the
/// original.
pub(super) const CAPTURE_LANES: [&str; 7] = [
    "bass", "drums", "other", "vocals", "guitar", "piano", "original",
];

pub(super) fn link(app: &StemApp) -> Rc<CaptureLink> {
    app.capture_link().cloned().expect("a growing song")
}

pub(super) fn names(app: &StemApp) -> Vec<String> {
    app.song
        .as_ref()
        .map(|song| song.lanes.iter().map(|l| l.name.clone()).collect())
        .unwrap_or_default()
}

pub(super) fn stored(frames: usize, len: usize) -> Reply {
    Reply::Stored {
        frames,
        len,
        stems: stem_names(),
        peaks: Peaks::Unusable(Peaks::NO_FIELD.into()),
    }
}

/// A `stored` with the peaks `peaks`: one list for each stem of `STEMS`.
pub(super) fn stored_with(frames: usize, len: usize, peaks: Vec<Vec<(f32, f32)>>) -> Reply {
    Reply::Stored {
        frames,
        len,
        stems: stem_names(),
        peaks: Peaks::Columns(peaks),
    }
}

pub(super) fn stem_names() -> Vec<String> {
    STEMS.iter().map(|n| n.to_string()).collect()
}

/// A growing capture of a tone of `frames`, with the feed, the link and a
/// monitor through the link's gain node into an analyser.
struct Grown {
    running: Running,
    source: JsValue,
    analyser: JsValue,
}

async fn grow(app: &mut StemApp, frames: usize) -> Option<Grown> {
    grow_with(app, frames, options(usize::MAX, usize::MAX), false).await
}

/// [`grow`] with the options `opts`.  With `play_first`, the source plays
/// before the capture starts, so its first block holds sound throughout.
/// `None` after a skip, where the browser holds the source back (TD-96).
async fn grow_with(
    app: &mut StemApp,
    frames: usize,
    mut opts: Options,
    play_first: bool,
) -> Option<Grown> {
    let feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    assert!(feed.is_some(), "the click posts the capture's separation");
    let link = link(app);
    let ctx = context();
    let gain = link.monitor(&ctx);
    let analyser = lt_analyser_in(&ctx);
    gt_connect(&gain, &analyser);
    opts.feed = feed;
    opts.link = Some(link);
    opts.monitor = Some(gain);
    let (left, right) = tone(frames, 0.25);
    let Some(source) = running_source(&left, &right).await else {
        close_context(&ctx);
        return None;
    };
    if play_first {
        lt_play(&source);
    }
    let begun = start(ctx, lt_stream(&source), opts).await;
    assert!(begun.is_ok(), "{:?}", begun.err());
    let running = begun.unwrap();
    started(&running);
    if !play_first {
        lt_play(&source);
    }
    Some(Grown {
        running,
        source,
        analyser,
    })
}

impl Grown {
    async fn end(self) {
        self.running.stop();
        finished(&self.running).await;
        lt_close(&self.source).await;
    }
}

#[wasm_bindgen_test]
fn the_click_opens_a_growing_song_of_seven_lanes_on_the_output() {
    let (mut app, _posts) = ready_app();
    app.session = Some("1792640000999".into());
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    assert_eq!(names(&app), Vec::from(CAPTURE_LANES.map(String::from)));
    assert_eq!(
        CAPTURE_LANES,
        [
            "bass", "drums", "other", "vocals", "guitar", "piano", "original"
        ]
    );
    let params = app.params.clone().expect("params");
    assert!(params.growing(), "growing");
    assert_eq!(params.ready(), 0);
    assert!(!params.playing.load(Relaxed), "paused");
    assert!(
        Arc::ptr_eq(&params, &link(&app).core.params),
        "the link's params"
    );
    match &app.output {
        Some(Output::Silent(player)) => {
            assert!(Arc::ptr_eq(player.params(), &params), "the output plays it");
            assert_eq!(player.frames(), crate::listen::LIMIT_FRAMES);
        }
        _ => panic!("an output"),
    }
    assert_eq!(app.session, None, "no session until the first sound");
    let song = app.song.as_ref().expect("a song");
    assert_eq!(song.frames, crate::listen::LIMIT_FRAMES);
    assert!(app.playback.as_ref().is_some_and(|p| p.growth.is_some()));
}

/// M3 of `plans/completed/play-while-stemming-files.md` (D3): the status of a
/// capture whose lanes get no reader is the text of the capture, then the
/// note that its stored lanes play silent.
#[wasm_bindgen_test]
fn the_status_of_a_capture_with_no_reader_keeps_its_text_and_its_note() {
    let (mut app, _posts) = ready_app();
    crate::playback::refuse_for_test(true);
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    crate::playback::refuse_for_test(false);
    assert_eq!(
        app.status,
        format!("Stems of the captured tab.  {}", crate::PLAYS_SILENT)
    );
}

/// M1 of `plans/completed/play-while-stemming-files.md`: the open of a growing
/// song takes the controls and the reader state of its core.  A core that
/// has a `stored` before the open keeps its ready count through the open.
#[wasm_bindgen_test]
fn the_open_of_a_growing_song_takes_the_controls_of_its_core() {
    let (mut app, _posts) = ready_app();
    let store = app.lane_store.clone().expect("a lane store");
    let shown = listen::growing::capture_shown(&store);
    let core = StemGrowth::new(shown.lanes.len(), crate::playback::Start::Armed);
    core.stored(
        294_400,
        usize::MAX,
        &stem_names(),
        &Peaks::Columns(Vec::new()),
    );
    let growing = crate::Growing {
        core: Rc::clone(&core),
        status: "The stems grow".into(),
    };
    app.load_song_with(shown, Some(growing), |_, _| {});
    let params = app.params.clone().expect("params");
    assert!(Arc::ptr_eq(&params, &core.params), "the core's params");
    assert_eq!(
        params.ready(),
        294_400,
        "the ready count of before the open"
    );
    assert!(params.growing(), "growing");
    assert!(params.is_muted(6), "the open mutes the original lane");
    let growth = app.playback.as_ref().and_then(|p| p.growth.clone());
    assert!(
        growth.is_some_and(|growth| Rc::ptr_eq(&growth, &core.growth)),
        "the reader has the core's growth"
    );
    match &app.output {
        Some(Output::Silent(player)) => {
            assert!(
                Arc::ptr_eq(player.params(), &core.params),
                "the output plays it"
            )
        }
        _ => panic!("an output"),
    }
}

#[wasm_bindgen_test]
async fn the_first_sound_names_the_session_before_any_frame() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, _posts) = ready_app();
    let Some(grown) = grow(&mut app, 3 * RATE as usize).await else {
        return;
    };
    let Some(id) = session_within(&grown.running, &grown.source, 5_000).await else {
        return;
    };
    let link = link(&app);
    assert_eq!(
        link.session().as_deref(),
        Some(id.as_str()),
        "before a frame"
    );
    assert_eq!(
        link.core.growth.paths(),
        crate::listen::growing::capture_lane_paths(&id)
    );
    assert_eq!(app.session, None, "no frame ran");
    frame(&mut app);
    assert_eq!(app.session.as_deref(), Some(id.as_str()));
    assert!(store::protected(&id), "Forget is off for the capture");
    // A kept regression test: the Storage menu does not list the capture.
    app.listen = ListenStage::Running(grown.running.clone());
    let sessions = vec![(id.clone(), ()), ("1".to_string(), ())];
    let capturing = app.listen.session();
    let shown: Vec<&String> = listen::listed(&sessions, capturing.as_deref())
        .map(|(id, _)| id)
        .collect();
    assert_eq!(shown, vec!["1"]);
    app.listen = ListenStage::Closed;
    grown.end().await;
}

#[wasm_bindgen_test]
fn a_stored_and_done_with_no_frame_set_the_ready_count_and_the_end() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let params = app.params.clone().expect("params");
    deliver(&app, stored(294_400, usize::MAX));
    assert_eq!(params.ready(), 294_400, "no frame ran");
    assert!(params.growing());
    deliver(&app, stored(500_000, 500_000));
    deliver(&app, Reply::Done { secs: 2.0 });
    assert_eq!(params.ready(), 500_000);
    assert!(!params.growing(), "done ends the growth");
    assert!(link(&app).ended());
    assert!(!link(&app).core.failed());
}

/// M4: two `progress` replies with no egui frame between them, as in a
/// hidden tab, reach the link at once, with their times.  A later
/// `progress` does not move them.
#[wasm_bindgen_test]
async fn two_progress_replies_with_no_frame_reach_the_link_with_their_times() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let progress = |done| Reply::Progress {
        done,
        total: 9,
        secs: 0.0,
        behind: false,
    };
    assert_eq!(link(&app).first_part_secs(), None, "before done 1");
    deliver(&app, progress(0));
    lt_sleep(300).await;
    deliver(&app, progress(1));
    let c = link(&app).chunk_secs();
    assert!(c.is_some_and(|c| (0.29..1.0).contains(&c)), "{c:?}");
    deliver(&app, progress(2));
    deliver(&app, progress(0));
    assert_eq!(link(&app).chunk_secs(), c, "the first times stay");
    assert!(link(&app).first_part_secs().is_some(), "the estimate");
}

/// M4, finding 1-2 of review round 1: the link times chunk 0 from the two
/// `progress` replies.  Before the first `stored`, the estimate is
/// `first_part_estimate` of that time.  The first `stored` sets the start
/// to now plus `start_delay`, and the estimate then counts down to it.
#[wasm_bindgen_test]
async fn the_link_sets_the_start_from_the_time_of_chunk_0() {
    const MS: f64 = 1_000.0;
    // The times of `onmessage` and of each read differ by a few ms.
    const TOLERANCE_MS: f64 = 15.0;
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let step = app.capture_row().expect("a row").step;
    let progress = |done| Reply::Progress {
        done,
        total: 9,
        secs: 0.0,
        behind: false,
    };
    deliver(&app, progress(0));
    lt_sleep(300).await;
    let before_t1 = gt_now();
    deliver(&app, progress(1));
    let after_t1 = gt_now();
    let c = link(&app).chunk_secs().expect("the time of chunk 0");
    lt_sleep(200).await;
    let first_delay = listen::start_delay(Some(c), step, listen::first_edge(step));
    let before_read = gt_now();
    let estimate = link(&app).first_part_secs().expect("the estimate");
    let after_read = gt_now();
    let earliest = listen::first_part_estimate(c, (after_read - before_t1) / MS, first_delay);
    let latest = listen::first_part_estimate(c, (before_read - after_t1) / MS, first_delay);
    assert!(
        (earliest - TOLERANCE_MS / MS..=latest + TOLERANCE_MS / MS).contains(&estimate),
        "the estimate before the first stored: {estimate} s, not in {earliest}..={latest} s"
    );

    let before_stored = gt_now();
    deliver(&app, stored(step as usize, usize::MAX));
    let after_stored = gt_now();
    let edge = engine::source::playable_edge(u64::MAX, step, true);
    let delay_ms = MS * listen::start_delay(Some(c), step, edge);
    assert!(
        delay_ms > 200.0,
        "a step of {step} frames gives a delay: {delay_ms} ms"
    );
    let start_at = link(&app).core.growth.start_at().expect("the start time");
    assert!(
        (before_stored + delay_ms - TOLERANCE_MS..=after_stored + delay_ms + TOLERANCE_MS)
            .contains(&start_at),
        "the start at {start_at} ms, not the first stored at {before_stored}..={after_stored} ms plus {delay_ms} ms"
    );
    lt_sleep(100).await;
    let before_read = gt_now();
    let left = link(&app).first_part_secs().expect("the time to the start");
    let after_read = gt_now();
    let (least, most) = ((start_at - after_read) / MS, (start_at - before_read) / MS);
    assert!(
        (least - TOLERANCE_MS / MS..=most + TOLERANCE_MS / MS).contains(&left),
        "after the first stored: {left} s to the start, not {least}..={most} s"
    );
}

/// M4: the trim lowers the ready count to the frames of the kept song.  A
/// later `stored` or `done` with more frames does not raise it.
#[wasm_bindgen_test]
fn a_stored_after_the_trim_stays_at_the_limit() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let params = app.params.clone().expect("params");
    deliver(&app, stored(300_000, usize::MAX));
    assert_eq!(params.ready(), 300_000);
    link(&app).trim(500_000);
    assert_eq!(params.ready(), 300_000, "a limit past the ready count");
    link(&app).trim(250_000);
    assert_eq!(params.ready(), 250_000, "the trim lowers the ready count");
    deliver(&app, stored(350_000, usize::MAX));
    assert_eq!(params.ready(), 250_000, "a later stored");
    deliver(&app, stored(400_000, 400_000));
    deliver(&app, Reply::Done { secs: 2.0 });
    assert_eq!(params.ready(), 250_000, "done");
    assert!(!params.growing(), "done ends the growth");
    assert!(link(&app).ended(), "the stems are kept");
    assert_eq!(link(&app).limit(), Some(250_000));
}

/// Step 6 of the M3 plan: the status row reads the link and the song's
/// controls.
#[wasm_bindgen_test]
fn the_status_row_of_a_growing_song_follows_its_edges() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    link(&app).grow(441_000);
    let row = app.capture_row().expect("a row");
    assert_eq!(row.live, 441_000);
    assert_eq!(row.edge, 0);
    assert!(row.armed && row.growing && !row.playing && !row.failed);
    assert_eq!(row.step, 294_400, "the default chunk and overlap");
    assert_eq!(app.capture_live(), Some(441_000), "the lanes view spans it");
    deliver(&app, stored(300_000, usize::MAX));
    let row = app.capture_row().expect("a row");
    assert_eq!(row.edge, 294_912, "the ready count in whole blocks");
    assert_eq!(
        app.status,
        listen::TAB_GROWING_STATUS,
        "the status row says the state, not the limit"
    );
    link(&app).fail();
    assert!(app.capture_row().expect("a row").failed);
}

/// The session of the first sound in the tests of the music.
const MUSIC_SESSION: &str = "1792640000999";

/// The status row counts the music from the first sound, at 44,100 frames
/// a second.  Before the first sound, it counts the live edge (review
/// round 3 of M3, finding 3-2).
#[wasm_bindgen_test]
fn the_status_row_counts_the_music_from_the_first_sound() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let link = link(&app);
    link.grow(441_000);
    let row = app.capture_row().expect("a row");
    assert_eq!(row.music, 441_000, "the live edge before the first sound");
    let at = crate::listen::growing::now_ms() - 20_000.0;
    link.first_sound(MUSIC_SESSION, Some(at));
    let least = listen::music_frames(crate::listen::growing::now_ms() - at);
    let row = app.capture_row().expect("a row");
    let most = listen::music_frames(crate::listen::growing::now_ms() - at);
    assert!(
        (least..=most).contains(&row.music),
        "the music: {} frames for {least} to {most}",
        row.music
    );
    assert!(
        row.music > row.live,
        "the music ({}) is ahead of the live edge ({})",
        row.music,
        row.live
    );
}

/// After the stop, the music stops at its value at the stop, and never
/// passes the captured part (review round 3 of M3, finding 3-3).
#[wasm_bindgen_test]
async fn the_music_stops_at_the_stop_of_the_capture() {
    // The frame of the stop comes 10 s late, as in a hidden tab.
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let late = link(&app);
    late.grow(441_000);
    late.first_sound(
        MUSIC_SESSION,
        Some(crate::listen::growing::now_ms() - 20_000.0),
    );
    late.stop();
    assert_eq!(
        app.capture_row().expect("a row").music,
        441_000,
        "the music after a late stop: the captured part"
    );

    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let link = link(&app);
    link.grow(441_000);
    link.first_sound(
        MUSIC_SESSION,
        Some(crate::listen::growing::now_ms() - 5_000.0),
    );
    link.stop();
    let at_stop = app.capture_row().expect("a row").music;
    assert!(
        (220_000..441_000).contains(&at_stop),
        "the music at the stop: {at_stop}"
    );
    let stopped = crate::listen::growing::now_ms();
    let passed = wait_until(|| crate::listen::growing::now_ms() - stopped >= 50.0, 1_000).await;
    assert!(passed, "50 ms passed");
    assert_eq!(
        app.capture_row().expect("a row").music,
        at_stop,
        "the music 50 ms after the stop"
    );
}

/// "Go live" seeks one step and the guard behind the playable edge, less
/// the time since the last `stored`.
#[wasm_bindgen_test]
fn go_live_seeks_one_step_and_the_guard_behind_the_edge() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let params = app.params.clone().expect("params");
    link(&app).grow(2_500_000);
    deliver(&app, stored(2_000_000, usize::MAX));
    params.playing.store(true, Relaxed);
    app.go_live();
    let edge = 2_000_000 / 32_768 * 32_768;
    let at_once = edge - 294_400 - 44_100;
    let head = params.playhead();
    assert!(
        (at_once..at_once + 44_100).contains(&head),
        "the head at {head} for {at_once}"
    );
    // A second press at the target does nothing.
    params.request_seek(edge - 10_000);
    app.go_live();
    assert_eq!(params.playhead(), edge - 10_000, "a target behind the head");
}

/// The live edge counts each frame that the capture accepted, also while
/// blocks wait in the backlog for the write worker (review round 2 of M3,
/// finding 2-5).
#[wasm_bindgen_test]
async fn the_link_follows_the_frames_that_the_capture_accepts() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let release = Rc::new(Cell::new(false));
    let (_guard, _seen) = scripted(Script::Hold, release.clone());
    let (mut app, _posts) = ready_app();
    let Some(grown) = grow(&mut app, 3 * RATE as usize).await else {
        return;
    };
    if session_within(&grown.running, &grown.source, 5_000)
        .await
        .is_none()
    {
        release.set(true);
        return;
    }
    let link = link(&app);
    let running = grown.running.clone();
    // The write of the first block is held, so the blocks after it wait.
    let waited = audio_within(
        &grown.source,
        wall_cap_ms(1_000),
        || running.listening().frames >= 3 * 4_096,
        || format!("3 blocks: {} frames", running.listening().frames),
    )
    .await;
    let accepted = running.listening().frames as u64;
    let live = link.live();
    let written = running
        .state
        .borrow()
        .file
        .as_ref()
        .map_or(0, |file| file.frames() as u64);
    release.set(true);
    grown.end().await;
    if !waited.came() {
        return;
    }
    assert_eq!(live, accepted, "the live edge while blocks wait");
    assert!(
        written < accepted,
        "the file holds {written} of {accepted} frames"
    );
    let frames = running.listening().frames as u64;
    assert_eq!(link.live(), frames, "the live edge after the end");
}

/// The link's first sound is the arrival of the first block less its kept
/// frames, not the open of the capture file (review round 2 of M3,
/// finding 2-6).  The source plays before the capture starts, so the
/// first block of 1 s holds sound throughout.
#[wasm_bindgen_test]
async fn the_link_takes_the_first_sound_before_the_arrival_of_its_block() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, _posts) = ready_app();
    let mut opts = options(usize::MAX, usize::MAX);
    opts.block_frames = RATE as usize;
    let Some(grown) = grow_with(&mut app, 4 * RATE as usize, opts, true).await else {
        return;
    };
    if session_within(&grown.running, &grown.source, 5_000)
        .await
        .is_none()
    {
        return;
    }
    // The session comes after the first block arrived and the file opened.
    let named = crate::listen::growing::now_ms();
    let first = link(&app).first_sound_ms();
    grown.end().await;
    let first = first.expect("a first sound");
    assert!(
        named - first >= 500.0,
        "the first sound {:.0} ms before the session: its block holds 1 s",
        named - first
    );
}

#[wasm_bindgen_test]
async fn a_pause_leaves_the_capture_and_the_ready_count_growing() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, posts) = ready_app();
    let Some(grown) = grow(&mut app, 4 * RATE as usize).await else {
        return;
    };
    if session_within(&grown.running, &grown.source, 5_000)
        .await
        .is_none()
    {
        return;
    }
    let params = app.params.clone().expect("params");
    params.playing.store(false, Relaxed);
    let grows_before = super::separate::grows(&posts).len();
    deliver(&app, stored(10_000, usize::MAX));
    // A slow browser can give no block in a fixed time, so the wait is for
    // the block, up to a bound.
    wait_until(
        || super::separate::grows(&posts).len() > grows_before,
        10_000,
    )
    .await;
    deliver(&app, stored(20_000, usize::MAX));
    let grows_after = super::separate::grows(&posts).len();
    assert!(
        grows_after > grows_before,
        "capture blocks come while paused"
    );
    assert_eq!(params.ready(), 20_000);
    assert!(!params.playing.load(Relaxed));
    grown.end().await;
}

/// The monitor of a growing song plays silence, and the capture's blocks
/// still come.  After `unstored`, it plays the capture again.  A capture
/// with no separation plays its sound: `a_capture_keeps_the_demo_song_bit_for_bit`.
#[wasm_bindgen_test]
async fn the_monitor_of_a_growing_song_is_silent_until_a_failure() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, posts) = ready_app();
    let Some(grown) = grow(&mut app, 4 * RATE as usize).await else {
        return;
    };
    if session_within(&grown.running, &grown.source, 5_000)
        .await
        .is_none()
    {
        return;
    }
    let mut silent_peak: f64 = 0.0;
    for _ in 0..20 {
        silent_peak = silent_peak.max(lt_peak(&grown.analyser));
        lt_sleep(25).await;
    }
    let blocks = || super::separate::grows(&posts).len();
    let came = audio_within(
        &grown.source,
        wall_cap_ms(1_000),
        || blocks() > 1,
        || format!("capture blocks come: {}", blocks()),
    )
    .await;
    if !came.came() {
        grown.end().await;
        return;
    }
    assert_eq!(silent_peak, 0.0, "the monitor of a growing song is silent");
    let params = app.params.clone().expect("params");
    params.playing.store(true, Relaxed);
    deliver(
        &app,
        Reply::Unstored {
            text: "QuotaExceededError: full".into(),
        },
    );
    let heard = wait_until(|| lt_peak(&grown.analyser) > 0.0, 2_000).await;
    assert!(heard, "the monitor plays after unstored");
    assert!(!params.playing.load(Relaxed), "the stems pause");
    grown.end().await;
}

/// A failure of the stems, by its name.
pub(super) type Cause = (&'static str, fn(&StemApp));

/// Each failure of the stems before the stop.
pub(super) fn failures() -> [Cause; 4] {
    [
        ("unstored", |app| {
            deliver(
                app,
                Reply::Unstored {
                    text: "full".into(),
                },
            )
        }),
        ("an error", |app| {
            deliver(
                app,
                Reply::Error {
                    of: kind::SEPARATE.into(),
                    text: "the GPU is lost".into(),
                    path: None,
                },
            )
        }),
        ("a short done", |app| {
            deliver(app, stored(100, 200));
            deliver(app, Reply::Done { secs: 1.0 });
        }),
        ("onerror", |app| {
            let sep = app.separator.as_ref().expect("a separator");
            let _ = sep
                .onerror_for_test()
                .call1(&JsValue::NULL, &gt_error_event());
        }),
    ]
}

/// Each failure of the stems before the stop: the player pauses, the ready
/// count is 0, and the monitor's gain is 1.
#[wasm_bindgen_test]
fn each_failure_of_the_stems_pauses_and_unmutes_the_monitor() {
    for (cause, fail) in failures() {
        let (mut app, _posts) = ready_app();
        let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
        let link = link(&app);
        link.monitor(&context());
        assert_eq!(link.gain_value(), Some(0.0), "{cause}: muted first");
        let params = app.params.clone().expect("params");
        deliver(&app, stored(300_000, usize::MAX));
        params.playing.store(true, Relaxed);
        fail(&app);
        assert!(!params.playing.load(Relaxed), "{cause}: playing");
        assert_eq!(params.ready(), 0, "{cause}: ready");
        assert_eq!(link.gain_value(), Some(1.0), "{cause}: the monitor's gain");
        assert!(link.core.failed(), "{cause}: failed");
    }
}

/// A pin of a capture for M1 of
/// `plans/completed/play-while-stemming-files.md`: after a failure, a `stored`
/// changes no part of a capture.  The time of the last `stored` and the
/// time of the automatic start stay unset.
#[wasm_bindgen_test]
fn a_stored_after_a_failure_leaves_the_times_of_the_capture() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let link = link(&app);
    link.fail();
    link.stored(
        300_000,
        usize::MAX,
        &stem_names(),
        &Peaks::Columns(Vec::new()),
    );
    assert!(link.core.failed(), "the control: failed");
    assert_eq!(link.last_stored_ms(), None, "the time of the last stored");
    assert_eq!(link.core.growth.start_at(), None, "the time of the start");
    assert_eq!(link.core.params.ready(), 0, "the ready count");
}

#[wasm_bindgen_test]
fn a_cancelled_pick_shows_the_earlier_song_again_or_none() {
    let (mut app, _posts) = ready_app();
    app.open_memory_song(engine::Song {
        sample_rate: RATE,
        frames: 1_000,
        stems: ["lloyd", "acme"]
            .iter()
            .map(|name| engine::Stem {
                name: name.to_string(),
                left: vec![0.1; 1_000].into(),
                right: vec![0.1; 1_000].into(),
            })
            .collect(),
    });
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    assert_eq!(names(&app).len(), 7);
    app.pending.borrow_mut().listen_started = Some(Err("Listening did not start: x".into()));
    frame(&mut app);
    assert_eq!(names(&app), vec!["lloyd", "acme"], "the earlier song");
    assert_eq!(app.lanes.len(), 3, "its lanes, with the mix lane");
    assert!(app.growing.is_none());
    let params = app.params.clone().expect("params");
    assert!(!params.growing() && !params.playing.load(Relaxed));
    assert_eq!(app.status, "Listening did not start: x");

    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    app.pending.borrow_mut().listen_started = Some(Err("Listening did not start: y".into()));
    frame(&mut app);
    assert!(app.song.is_none(), "no earlier song, no song");
    assert!(app.params.is_none() && app.lanes.is_empty());
}

/// A capture of silence keeps nothing: the earlier song shows again.
#[wasm_bindgen_test]
async fn a_capture_that_keeps_nothing_shows_the_earlier_song_again() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, _posts) = ready_app();
    app.open_memory_song(engine::Song {
        sample_rate: RATE,
        frames: 1_000,
        stems: vec![engine::Stem {
            name: "lloyd".into(),
            left: vec![0.1; 1_000].into(),
            right: vec![0.1; 1_000].into(),
        }],
    });
    let mut opts = options(usize::MAX, usize::MAX);
    opts.feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    opts.link = app.capture_link().cloned();
    let zeros = vec![0.0f32; RATE as usize / 2];
    let Some((running, done)) = play_through(&zeros, &zeros, opts).await else {
        return;
    };
    assert_eq!(done.session, None, "a capture of silence keeps nothing");
    app.listen = ListenStage::Running(running);
    frame(&mut app);
    assert_eq!(names(&app), vec!["lloyd"], "the earlier song");
    assert!(app.growing.is_none());
}

#[wasm_bindgen_test]
fn each_open_and_each_reader_of_the_files_is_off_while_the_song_grows() {
    let (mut app, _posts) = ready_app();
    assert_eq!(app.allowed(), listen::allowed(listen::Grows::No));
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    assert!(app.growing_now());
    assert_eq!(app.allowed(), listen::allowed(listen::Grows::Capture));
    assert!(app.mix_follower.is_none(), "no MixFollower");
    assert!(!crate::separate_enabled(
        app.separating.is_some(),
        app.reading_stems,
        app.listening()
    ));
    app.pending.borrow_mut().listen_started = Some(Err("Listening did not start: z".into()));
    frame(&mut app);
    assert!(!app.growing_now());
    assert_eq!(app.allowed(), listen::allowed(listen::Grows::No));
}

/// The order of the stop and `done` (Step 5 of the M3 plan).
#[derive(Clone, Copy, Debug)]
pub(super) enum Order {
    StopThenDone,
    DoneThenStop,
    BothBeforeAFrame,
}

/// The end of the capture of a test of the end (M4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Tail {
    /// The capture ends with sound.
    Sound,
    /// The capture ends with 5 s of exact zeros, so the stems are cut.
    Zeros,
    /// As `Zeros`, and the bass stem holds one frame less than `done`
    /// states, so the write worker refuses its cut.
    ZerosAndAShortStem,
}

/// The frames of zeros that a capture with a tail of zeros counts before
/// its stop: 5 s.
const TAIL_ZEROS: usize = 5 * RATE as usize;

/// The audio that a test of the end waits for after the source ends:
/// [`TAIL_ZEROS`], and 1 s for the lag of the capture.
const TAIL_ZEROS_AUDIO_MS: u32 = 6_000;

/// What a test of the end reads: the app after the end, the session, the
/// click's `SharedParams`, the song serial and the decodes at the click.
pub(super) struct Ended {
    pub(super) app: StemApp,
    pub(super) id: String,
    params: Arc<engine::SharedParams>,
    serial: u64,
    decodes: u32,
    frames: usize,
    /// The frames of the capture file: more than `frames` after a trim.
    written: usize,
}

/// A growing capture of 2 s, its stop and its job's `done` in `order`,
/// with the `.part` files of `stems` planted.  A failure before the stop
/// comes with `unstored_before`, and one after it with `unstored_after`.
/// `None` when the browser holds the audio back.
async fn end_in(
    order: Order,
    stems: usize,
    unstored_before: bool,
    unstored_after: bool,
) -> Option<Ended> {
    let failures = (unstored_before, unstored_after);
    end_with(order, stems, failures, false, None, Tail::Sound).await
}

/// [`end_in`], with a decode worker that fails each decode when
/// `decodes_fail`.  When `before_end` is given, the test waits with no
/// frame until the end's open is in the inbox, and calls it.  With a
/// `tail` of zeros, the capture ends with 5 s of exact zeros, the job's
/// stems hold each frame written, and the decode worker makes the stem
/// overviews (M4).
async fn end_with(
    order: Order,
    stems: usize,
    failures: (bool, bool),
    decodes_fail: bool,
    before_end: Option<&dyn Fn(&StemApp)>,
    tail: Tail,
) -> Option<Ended> {
    end_around(order, stems, failures, decodes_fail, before_end, tail, None).await
}

/// What a test does to the app and the capture's session between the
/// capture's stop and the app's view of it (M5).
pub(super) type Between = dyn Fn(&mut StemApp, &str);

/// [`end_with`], with `between`, which runs after the capture's stop and
/// before the app takes the stop or `done` (M5).  The test then waits for
/// the saves into the session to end, and runs a frame.
pub(super) async fn end_around(
    order: Order,
    stems: usize,
    (unstored_before, unstored_after): (bool, bool),
    decodes_fail: bool,
    before_end: Option<&dyn Fn(&StemApp)>,
    tail: Tail,
    between: Option<&Between>,
) -> Option<Ended> {
    let trim = tail != Tail::Sound;
    if held_back_by_the_browser().await {
        return None;
    }
    store::test_wipe().await;
    let (mut app, _posts) = ready_app();
    let frames_cell = Rc::new(std::cell::Cell::new(0));
    app.decoder = decode_responder(Rc::clone(&frames_cell), decodes_fail, trim);
    let grown = grow(&mut app, 2 * RATE as usize).await?;
    let id = session_within(&grown.running, &grown.source, 5_000).await?;
    let params = app.params.clone().expect("params");
    let serial = app.song_serial;
    let decodes = crate::decoder::test_decodes();
    let ended = source_ended(&grown.source, 2 * RATE as usize).await;
    if !ended.came() {
        grown.end().await;
        return None;
    }
    if trim {
        // The capture can lag the source by more than 0.5 s: 4.88 s of zeros
        // came in 5.5 s in Safari (CI run 47650324004).  So the test waits
        // for the zeros that the capture counts, in the time of the clock.
        let zeros = || grown.running.state.borrow().capture.trailing_zeros();
        let enough = audio_within(
            &grown.source,
            wall_cap_ms(TAIL_ZEROS_AUDIO_MS),
            || zeros() >= TAIL_ZEROS,
            || {
                format!(
                    "{TAIL_ZEROS} frames of zeros: {} came, capture context {:?}, source {}",
                    zeros(),
                    grown.running.context_state(),
                    lt_clock(&grown.source)
                )
            },
        )
        .await;
        if !enough.came() {
            grown.end().await;
            return None;
        }
    } else {
        lt_sleep(200).await;
    }
    grown.running.stop();
    let done = finished(&grown.running).await;
    lt_close(&grown.source).await;
    // The decode reads the frames of the final header: the kept song.
    let frames = done.frames;
    frames_cell.set(frames);
    // The worker separates each frame written.
    let written = if trim { done.written } else { frames };
    plant_parts(&id, written).await;
    if tail == Tail::ZerosAndAShortStem {
        let short =
            engine::wav::encode_pcm16(&vec![0.0; written - 1], &vec![0.0; written - 1], RATE);
        let path = format!("sessions/{id}/stems/{}.wav.part", STEMS[0]);
        store::test_write(&path, &short).await.expect("planted");
    }
    for name in &STEMS[stems..] {
        store::test_remove(&format!("sessions/{id}/stems/{name}.wav.part")).await;
    }
    frame(&mut app);
    if unstored_before {
        deliver(
            &app,
            Reply::Unstored {
                text: "full".into(),
            },
        );
    }
    if let Some(between) = between {
        between(&mut app, &id);
        store::test_settled(&id).await;
        frame(&mut app);
    }
    let stop = |app: &mut StemApp| app.listen = ListenStage::Running(grown.running.clone());
    match order {
        Order::StopThenDone => {
            stop(&mut app);
            frame(&mut app);
            if unstored_after {
                deliver(
                    &app,
                    Reply::Unstored {
                        text: "full".into(),
                    },
                );
            } else {
                deliver_stored_and_done(&app, written);
            }
        }
        Order::DoneThenStop => {
            deliver_stored_and_done(&app, written);
            frame(&mut app);
            stop(&mut app);
        }
        Order::BothBeforeAFrame => {
            deliver_stored_and_done(&app, written);
            stop(&mut app);
        }
    }
    if let Some(check) = before_end {
        frame(&mut app);
        let mut waits = 0;
        while app.pending.borrow().song.is_none() && waits < 500 {
            lt_sleep(20).await;
            waits += 1;
        }
        assert!(app.pending.borrow().song.is_some(), "the end's open came");
        check(&app);
    }
    let over = frames_until(&mut app, |a| a.growing.is_none() && a.opening.is_none()).await;
    assert!(over, "the end came: {}", app.status);
    // The open of the end applies in a frame after its task.
    for _ in 0..50 {
        frame(&mut app);
        if app.song.as_ref().is_some_and(|s| s.frames == frames) {
            break;
        }
        lt_sleep(20).await;
    }
    Some(Ended {
        app,
        id,
        params,
        serial,
        decodes,
        frames,
        written,
    })
}

/// A decode worker that answers each decode as the decode worker does:
/// it writes the parts of a decode of `frames` frames, then replies
/// `decoded`.  When `fails`, it replies `undecodable` to each decode.  With
/// `overviews`, it answers an overviews request as the worker does: it
/// writes each part file, of the size for the request's frames, then
/// replies `overviews-made`.  It answers each other request with
/// `unstored`, so the page makes the overviews itself.
pub(super) fn decode_responder(
    frames: Rc<std::cell::Cell<usize>>,
    fails: bool,
    overviews: bool,
) -> crate::decoder::DecodeClient {
    decode_responder_holding(frames, fails, overviews, Rc::default())
}

/// What a test holds of the fake decode worker.  While `held`, the worker
/// waits before it answers an overviews request.  `asked` counts those
/// requests.
#[derive(Default)]
struct OverviewsHold {
    held: std::cell::Cell<bool>,
    asked: std::cell::Cell<u32>,
}

/// [`decode_responder`], with the hold `hold` of its overviews requests.
fn decode_responder_holding(
    frames: Rc<std::cell::Cell<usize>>,
    fails: bool,
    overviews: bool,
    hold: Rc<OverviewsHold>,
) -> crate::decoder::DecodeClient {
    use stem_protocol::decode::{DecodeReply, DecodeRequest, WorkerRequest};
    let fake = Rc::new(crate::decode_tests::Fake::new());
    let client = fake.client.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let mut seen = 0;
        // Ends when the test's page has no work for it: 60 s at most.
        for _ in 0..3_000 {
            while fake.posts.length() > seen {
                let post = fake.posts.get(seen);
                seen += 1;
                match DecodeRequest::from_js(&post) {
                    Ok(_) if fails => fake.reply(DecodeReply::Undecodable {
                        text: "the test fails each decode".into(),
                    }),
                    Ok(req) => {
                        let n = frames.get();
                        let samples = crate::decode_tests::planted(&req, n, &[false]);
                        crate::decode_tests::plant_parts(&req, n, &samples, true).await;
                        fake.reply(DecodeReply::Decoded {
                            frames: n as u64,
                            new_mix: true,
                            channels: vec![2],
                        });
                    }
                    Err(_) => match WorkerRequest::from_js(&post) {
                        Ok(WorkerRequest::Overviews(req)) if overviews => {
                            hold.asked.set(hold.asked.get() + 1);
                            while hold.held.get() {
                                lt_sleep(20).await;
                            }
                            let bytes = crate::store_meta::overview_bytes(req.frames as usize);
                            let zeros = vec![0u8; bytes as usize];
                            let parts = req.lanes.iter().map(|l| &l.overview).chain(&req.mix);
                            for part in parts {
                                let path = format!("{}/{part}", req.session);
                                store::test_write(&path, &zeros).await.expect("planted");
                            }
                            fake.reply(DecodeReply::OverviewsMade);
                        }
                        _ => fake.reply(DecodeReply::Unstored {
                            text: "the test makes no overviews".into(),
                        }),
                    },
                }
            }
            lt_sleep(20).await;
        }
    });
    client
}

#[wasm_bindgen_test]
async fn the_end_keeps_the_same_player_in_each_order() {
    for order in [
        Order::StopThenDone,
        Order::DoneThenStop,
        Order::BothBeforeAFrame,
    ] {
        let Some(end) = end_in(order, 6, false, false).await else {
            return;
        };
        let Ended {
            app,
            id,
            params,
            serial,
            decodes,
            frames,
            ..
        } = end;
        assert_eq!(
            app.song_serial, serial,
            "{order:?}: no open after the click"
        );
        let now = app.params.clone().expect("params");
        assert!(
            Arc::ptr_eq(&now, &params),
            "{order:?}: the same SharedParams"
        );
        assert_eq!(
            names(&app),
            Vec::from(CAPTURE_LANES.map(String::from)),
            "{order:?}"
        );
        assert_eq!(
            crate::decoder::test_decodes() - decodes,
            1,
            "{order:?}: one decode"
        );
        let meta = meta_of(&id).await;
        assert_eq!(meta.stems.len(), 6, "{order:?}: {:?}", meta.stems);
        assert!(meta.decoded.is_some(), "{order:?}: the decoded line");
        assert!(meta.mix.is_some(), "{order:?}: the mix line");
        let complete = matches!(
            store::open_stored(&id).await,
            Some(Ok(store::StoredSong::Complete { .. }))
        );
        assert!(complete, "{order:?}: the session is complete");
        for lane in &app.lanes[1..] {
            assert!(
                !lane.columns.is_empty(),
                "{order:?}: {} has no waveform",
                lane.name
            );
        }
        assert_eq!(store::test_made_current().as_deref(), Some(id.as_str()));
        assert_eq!(
            app.allowed(),
            listen::allowed(listen::Grows::No),
            "{order:?}: the controls"
        );
        assert_eq!(app.song.as_ref().map(|s| s.frames), Some(frames));
        assert!(!params.growing(), "{order:?}: growing");
        assert_eq!(params.ready(), frames as u64);
        let playback = app.playback.as_ref().expect("the same reader");
        assert_eq!(playback.ahead.failed_lanes(), 0, "{order:?}: failed lanes");
        let paths = playback.growth.as_ref().expect("a growth").paths();
        assert!(
            paths[0].ends_with("/stems/bass.wav"),
            "{order:?}: {paths:?}"
        );
    }
}

#[wasm_bindgen_test]
async fn a_move_that_failed_opens_the_kept_song_with_load_song() {
    let Some(end) = end_in(Order::StopThenDone, 5, false, false).await else {
        return;
    };
    assert_ne!(end.app.song_serial, end.serial, "a new open");
    assert!(
        !names(&end.app).contains(&"bass".to_string()),
        "no stem lanes"
    );
    assert!(end.app.growing.is_none());
}

#[wasm_bindgen_test]
async fn a_failure_before_the_stop_opens_the_capture_by_m2s_path() {
    let Some(end) = end_in(Order::StopThenDone, 6, true, false).await else {
        return;
    };
    assert_ne!(end.app.song_serial, end.serial, "M2's open");
    assert!(
        !names(&end.app).contains(&"bass".to_string()),
        "no stem lanes"
    );
}

#[wasm_bindgen_test]
async fn a_failure_after_the_stop_waits_for_the_decode() {
    let Some(end) = end_in(Order::StopThenDone, 6, false, true).await else {
        return;
    };
    assert_ne!(
        end.app.song_serial, end.serial,
        "the open replaces the song"
    );
    assert!(
        !names(&end.app).contains(&"bass".to_string()),
        "no stem lanes"
    );
    assert_eq!(
        crate::decoder::test_decodes() - end.decodes,
        1,
        "one decode"
    );
    let complete = matches!(
        store::open_stored(&end.id).await,
        Some(Ok(store::StoredSong::Complete { .. }))
    );
    assert!(complete, "the session opens complete");
}

/// A capture that keeps nothing shows a stored earlier song again with its
/// session, so Forget stays off for it.  This holds also after the first
/// sound named the capture's session (review round 1 of M3, finding 1-1).
#[wasm_bindgen_test]
fn a_cancelled_pick_names_the_session_of_a_stored_earlier_song_again() {
    let (earlier, capture) = ("1792640000123", "1792640000999");
    for named in [false, true] {
        let (mut app, _posts) = ready_app();
        let store = app.lane_store.clone().expect("a lane store");
        let song = engine::Song {
            sample_rate: RATE,
            frames: 1_000,
            stems: vec![engine::Stem {
                name: "lloyd".into(),
                left: vec![0.1; 1_000].into(),
                right: vec![0.1; 1_000].into(),
            }],
        };
        let files = vec![Some(crate::store_meta::LaneFile::f32(
            format!("sessions/{earlier}/decoded/0.f32"),
            1_000,
        ))];
        app.session = Some(earlier.into());
        app.open_song(crate::lanes::Shown::with_files(song, files, &store));
        assert!(store::protected(earlier), "named {named}: protected first");
        let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
        if named {
            link(&app).first_sound(capture, None);
            frame(&mut app);
            assert_eq!(app.session.as_deref(), Some(capture), "the capture's");
        }
        app.pending.borrow_mut().listen_started = Some(Err("Listening did not start: x".into()));
        frame(&mut app);
        assert_eq!(
            names(&app),
            vec!["lloyd"],
            "named {named}: the earlier song"
        );
        assert_eq!(
            app.session.as_deref(),
            Some(earlier),
            "named {named}: its session"
        );
        assert!(
            store::protected(earlier),
            "named {named}: Forget is off for it"
        );
        assert!(
            !store::protected(capture),
            "named {named}: the capture is not protected"
        );
    }
}

/// When the end's open fails, the growth ends, and the page shows the
/// error (review round 1 of M3, finding 1-2).
#[wasm_bindgen_test]
async fn a_failed_open_at_the_end_ends_the_growth_and_says_why() {
    let Some(end) = end_with(
        Order::StopThenDone,
        6,
        (false, false),
        true,
        None,
        Tail::Sound,
    )
    .await
    else {
        return;
    };
    assert!(end.app.growing.is_none(), "the growth ended");
    assert!(end.app.allowed().open, "the opens are on");
    assert!(
        end.app.status.contains("the test fails each decode"),
        "the status: {}",
        end.app.status
    );
}

/// The end's open can reach the inbox before the frame that applies the
/// kept stems, as in a hidden tab.  The page then still shows the error
/// of the open, not the text of the kept stems (Step 1 of the M4 plan).
#[wasm_bindgen_test]
async fn a_failed_open_at_the_end_says_why_also_with_no_frame_before_it() {
    let no_check = |_: &StemApp| {};
    let Some(end) = end_with(
        Order::StopThenDone,
        6,
        (false, false),
        true,
        Some(&no_check),
        Tail::Sound,
    )
    .await
    else {
        return;
    };
    assert!(end.app.growing.is_none(), "the growth ended");
    assert!(
        end.app.status.contains("the test fails each decode"),
        "the status: {}",
        end.app.status
    );
}

/// A cut of the stems that fails, with the end's open applied first, as
/// in a hidden tab.  The status keeps the end's text, then says that the
/// stems are not kept (review round 2 of M4, finding 2-1).  The end's
/// open and the kept stems apply in one frame, so the end's text is the
/// text of the kept song (finding 3-2 of review round 3).
#[wasm_bindgen_test]
async fn a_failed_cut_says_so_also_after_the_end() {
    let no_check = |_: &StemApp| {};
    let Some(end) = end_with(
        Order::StopThenDone,
        6,
        (false, false),
        false,
        Some(&no_check),
        Tail::ZerosAndAShortStem,
    )
    .await
    else {
        return;
    };
    assert!(end.app.growing.is_none(), "the growth ended");
    let end_text = crate::song_text(end.app.song.as_deref().expect("the kept song shows"));
    let after_the_end = end.app.status.strip_prefix(end_text.as_str());
    assert!(
        after_the_end.is_some(),
        "the status keeps the end's text {end_text:?} first: {}",
        end.app.status
    );
    assert!(
        after_the_end.is_some_and(|rest| {
            rest.starts_with("  Stems not kept in browser storage: browser storage could not cut")
        }),
        "the not-kept text follows the end's text after two spaces: {}",
        end.app.status
    );
    store::test_wipe().await;
}

/// "Separate 6 stems" stays off after the stop and `done`, until the end
/// opens the kept song (review round 1 of M3, finding 1-3).
#[wasm_bindgen_test]
async fn separate_stays_off_until_the_end_of_a_growing_song() {
    let before_end = |app: &StemApp| {
        assert!(app.growing.is_some(), "the song still grows");
        assert!(
            !app.separate_offered(),
            "Separate is offered before the end"
        );
        assert!(!app.allowed().separate, "the allowed controls");
    };
    let Some(end) = end_with(
        Order::DoneThenStop,
        6,
        (false, false),
        false,
        Some(&before_end),
        Tail::Sound,
    )
    .await
    else {
        return;
    };
    assert!(end.app.growing.is_none(), "the end came");
    assert!(end.app.allowed().separate, "Separate after the end");
}

/// M4: a capture that ends with 5 s of exact zeros is kept without them.
/// With the model ready, in each order of the stop and `done`, the same
/// player stops at the trimmed end.  Each kept stem keeps its bytes, and
/// its header, its lane and the stem overviews state the frames of the
/// kept song.
#[wasm_bindgen_test]
async fn the_trim_cuts_the_stems_in_each_order() {
    for order in [Order::StopThenDone, Order::DoneThenStop] {
        let Some(end) = end_with(order, 6, (false, false), false, None, Tail::Zeros).await else {
            return;
        };
        let Ended {
            app,
            id,
            params,
            frames,
            written,
            ..
        } = end;
        assert!(
            written >= frames + 5 * RATE as usize,
            "{order:?}: {written} frames written, {frames} kept"
        );
        let now = app.params.clone().expect("params");
        assert!(
            Arc::ptr_eq(&now, &params),
            "{order:?}: the same SharedParams"
        );
        assert!(!params.growing(), "{order:?}: growing");
        assert_eq!(params.ready(), frames as u64, "{order:?}: the ready count");
        let Some(Output::Silent(player)) = &app.output else {
            panic!("{order:?}: an output");
        };
        assert!(
            Arc::ptr_eq(player.params(), &params),
            "{order:?}: the same player"
        );
        let edge =
            engine::source::playable_edge(player.frames() as u64, params.ready(), params.growing());
        assert_eq!(edge, frames as u64, "{order:?}: the playable edge");
        let meta = meta_of(&id).await;
        assert_eq!(
            meta.decoded.as_ref().map(|d| d.frames),
            Some(frames),
            "{order:?}: the decoded line"
        );
        assert_eq!(meta.usable_mix(), Some(frames), "{order:?}: the mix line");
        assert!(
            meta.stem_overviews_for(frames),
            "{order:?}: {:?}",
            meta.stem_overviews
        );
        for name in STEMS {
            let path = format!("sessions/{id}/stems/{name}.wav");
            let bytes = store::test_read(&path).await.unwrap_or_default();
            assert_eq!(
                bytes.len(),
                engine::wav::HEADER_BYTES + 4 * written,
                "{order:?}: {name} keeps its bytes"
            );
            let lane = crate::store_meta::stem_lane_file(
                &path,
                &bytes[..engine::wav::HEADER_BYTES],
                bytes.len() as u64,
                frames,
            );
            assert_eq!(
                lane.map(|l| l.data_frames),
                Some(frames as u64),
                "{order:?}: the header of {name}"
            );
        }
        let song = app.song.as_ref().expect("the kept song");
        assert_eq!(song.frames, frames, "{order:?}: the kept song");
        for lane in &song.lanes[..STEMS.len()] {
            let crate::lanes::LaneAudio::Stored { file, .. } = &lane.audio else {
                panic!("{order:?}: {} is not stored", lane.name);
            };
            assert_eq!(
                file.data_frames, frames as u64,
                "{order:?}: the lane of {}",
                lane.name
            );
        }
        let playback = app.playback.as_ref().expect("the same reader");
        assert_eq!(playback.ahead.failed_lanes(), 0, "{order:?}: failed lanes");
    }
    store::test_wipe().await;
}

/// The task of `done` of a capture's job makes the stem overviews for the
/// frames of the kept song.  The stop trimmed the capture, and the page
/// did not see the stop yet, so no end's open runs.  The stem files state
/// the kept frames after the cut, so overviews for the frames of `done`
/// cannot be made.
#[wasm_bindgen_test]
async fn done_of_a_trimmed_capture_makes_the_overviews_of_the_kept_frames() {
    store::test_wipe().await;
    let (mut app, _posts) = ready_app();
    let (frames, written) = (30_000, 40_000);
    app.decoder = decode_responder(Rc::new(std::cell::Cell::new(frames)), false, true);
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let id = "1792640000456";
    let meta = crate::store_meta::Meta {
        name: NAME.into(),
        rate: RATE,
        ..Default::default()
    };
    store::test_write(&format!("sessions/{id}/meta"), meta.to_text().as_bytes())
        .await
        .expect("planted");
    plant_parts(id, written).await;
    let link = link(&app);
    link.first_sound(id, None);
    link.trim(frames);
    app.separating.as_mut().expect("the job").session = Some(id.into());
    deliver_stored_and_done(&app, written);
    app.poll_separator(&eframe::egui::Context::default());
    for _ in 0..500 {
        if app.pending.borrow().stored.is_some() {
            break;
        }
        lt_sleep(20).await;
    }
    let arrived = app.pending.borrow().stored.is_some();
    let no_open = app.pending.borrow().song.is_none();
    let meta = meta_of(id).await;
    store::test_wipe().await;
    assert!(arrived, "the control: the task of done ended");
    assert!(no_open, "the control: no end's open ran");
    assert_eq!(meta.stems.len(), 6, "the control: the stems are kept");
    assert!(
        meta.stem_overviews_for(frames),
        "the overviews of the kept frames: {:?}",
        meta.stem_overviews
    );
}

/// The end's open of a capture starts only after the task of `done` made
/// the stem overviews (D1 of M5 of play-while-stemming-files).  The stop
/// and its decode ended before `done`.  While the fake decode worker holds
/// its reply to the overviews request, a frame starts no open.  After the
/// reply, the task starts the end's open.  The test needs no audio.
#[wasm_bindgen_test]
async fn the_end_of_a_capture_is_not_due_before_the_stem_overviews_are_made() {
    store::test_wipe().await;
    let (mut app, _posts) = ready_app();
    let frames = 30_000;
    let hold = Rc::new(OverviewsHold::default());
    hold.held.set(true);
    let frames_cell = Rc::new(std::cell::Cell::new(frames));
    app.decoder = decode_responder_holding(frames_cell, false, true, Rc::clone(&hold));
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let id = "1792640000789";
    let meta = crate::store_meta::Meta {
        name: NAME.into(),
        rate: RATE,
        ..Default::default()
    };
    store::test_write(&format!("sessions/{id}/meta"), meta.to_text().as_bytes())
        .await
        .expect("planted");
    plant_parts(id, frames).await;
    let link = link(&app);
    link.first_sound(id, None);
    link.stop();
    link.set_decoded();
    app.separating.as_mut().expect("the job").session = Some(id.into());
    let opens = app.opens.get();
    deliver_stored_and_done(&app, frames);
    frame(&mut app);
    for _ in 0..500 {
        if hold.asked.get() > 0 {
            break;
        }
        lt_sleep(20).await;
    }
    let asked = hold.asked.get();
    let stems_kept = meta_of(id).await.stems.len();
    let overviews_before = meta_of(id).await.stem_overviews_for(frames);
    // The path of `follow_capture`, while the reply is held.
    frame(&mut app);
    let opens_held = app.opens.get();
    let ends_held = link.ends_with(opens + 1);
    let song_held = app.pending.borrow().song.is_some();
    hold.held.set(false);
    // No frame runs here: a frame takes the song from the inbox.
    for _ in 0..500 {
        if app.pending.borrow().song.is_some() {
            break;
        }
        lt_sleep(20).await;
    }
    let overviews_after = meta_of(id).await.stem_overviews_for(frames);
    let ends_after = link.ends_with(opens + 1);
    let song_after = app.pending.borrow().song.is_some();
    store::test_wipe().await;
    assert!(link.ended(), "the control: done came, with the stems kept");
    assert_eq!(stems_kept, 6, "the control: the stems moved into place");
    assert_eq!(asked, 1, "the control: the overviews were asked for");
    assert!(!overviews_before, "the control: the reply was held");
    assert_eq!(
        opens_held, opens,
        "no open started while the reply was held"
    );
    assert!(!ends_held, "no end token while the reply was held");
    assert!(!song_held, "no song in the inbox while the reply was held");
    assert!(overviews_after, "the overviews are made after the reply");
    assert!(ends_after, "the end's open has its token after the reply");
    assert!(song_after, "the end's open came after the reply");
}

/// M5 of `plans/completed/play-while-stemming-files.md` (D3): a stem that is
/// muted before the end stays muted on the same player.  The mix lane of
/// the kept song first shows the mix of the sources, from the overviews.
/// The follower starts with that recipe, so it then makes the mix as
/// heard, with no piano.
#[wasm_bindgen_test]
async fn the_mix_lane_follows_a_mute_of_before_the_end() {
    const PIANO: usize = 5;
    let mute = |app: &mut StemApp, _: &str| {
        app.params.as_ref().expect("params").set_muted(PIANO, true);
    };
    let Some(end) = end_around(
        Order::StopThenDone,
        6,
        (false, false),
        false,
        None,
        Tail::Sound,
        Some(&mute),
    )
    .await
    else {
        return;
    };
    let Ended {
        mut app,
        params,
        frames,
        ..
    } = end;
    let now = app.params.clone().expect("params");
    assert!(Arc::ptr_eq(&now, &params), "the control: the same player");
    assert!(params.is_muted(PIANO), "the control: the mute stays");
    let shown_first = app
        .mix_follower
        .as_ref()
        .and_then(|follower| follower.shown().cloned());
    let columns_first = app.lanes[0].columns.clone();
    crate::playback_tests::follow_to_the_end(&mut app).await;
    let shown = app
        .mix_follower
        .as_ref()
        .and_then(|follower| follower.shown().cloned());
    let columns = app.lanes[0].columns.clone();
    store::test_wipe().await;
    assert!(
        !columns_first.is_empty(),
        "the control: the mix lane shows a mix before the follower runs"
    );
    assert_eq!(
        shown_first.as_ref().map(|recipe| recipe.gains()),
        Some(&[1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0][..]),
        "the follower starts with the mix of the sources"
    );
    assert_eq!(
        shown.as_ref().map(|recipe| recipe.gains()),
        Some(&[1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0][..]),
        "the follower shows the mix as heard"
    );
    // The stems of `plant_parts`, as their 16-bit files hold them, less
    // the piano.
    let heard: Vec<Vec<f32>> = (0..PIANO)
        .map(|k| {
            let level = 0.05 * (k + 1) as f32;
            let wave: Vec<f32> = (0..frames)
                .map(|i| level * (0.01 * i as f32).sin())
                .collect();
            crate::separation_tests::as_16_bits(&wave)
        })
        .collect();
    let sides: Vec<&[f32]> = heard.iter().map(Vec::as_slice).collect();
    let mix = dsp::mix(&sides, &[1.0; PIANO]);
    let (want, _) = engine::overview::lane_columns(&mix, &mix);
    assert!(
        columns == want,
        "the mix lane has the columns of the mix as heard"
    );
    assert!(columns != columns_first, "the control: the columns changed");
}

/// Test 7 of M2 of graphs-while-live, in the page: a `usize` has 32 bits
/// here, and `x * view` of the largest lane passes them.
#[wasm_bindgen_test]
fn the_largest_lane_gives_each_pixel_its_column_in_the_page() {
    crate::listen::tests::assert_the_largest_lane_gives_each_pixel_its_column();
}

/// What the link gives of the wave of the original lane.
#[derive(Debug, PartialEq)]
struct WaveSeen {
    columns: Vec<(f32, f32)>,
    column_frames: u64,
    scale: f32,
    frames: u64,
}

fn seen_of(wave: &listen::LaneWave) -> WaveSeen {
    WaveSeen {
        columns: Vec::from(wave.columns),
        column_frames: wave.column_frames,
        scale: wave.scale,
        frames: wave.frames,
    }
}

fn wave_seen(link: &CaptureLink) -> WaveSeen {
    link.original_wave(seen_of)
}

/// The wave that a link with no trim gives for the overview `reference`.
fn wave_of(reference: &GrowingOverview) -> WaveSeen {
    WaveSeen {
        columns: Vec::from(reference.columns()),
        column_frames: reference.column_frames() as u64,
        scale: reference.scale(),
        frames: reference.frames() as u64,
    }
}

/// A capture of zeros with the feed and the link of `app`.  The worklet's
/// own blocks are 10 s long, so the test gives each block to `on_block`
/// with [`give`], and none comes between.
async fn direct_capture(app: &mut StemApp, mut opts: Options) -> (Running, JsValue) {
    opts.feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    assert!(
        opts.feed.is_some(),
        "the click posts the capture's separation"
    );
    opts.link = Some(link(app));
    opts.block_frames = 10 * RATE as usize;
    let zeros = vec![0.0f32; 128];
    let source = lt_source(&zeros, &zeros, RATE).await;
    let running = capture(&source, opts).await;
    // The source plays, as in each other capture test.
    lt_play(&source);
    (running, source)
}

/// Gives the interleaved stereo `block` to the handler of the worklet's
/// port, in a new array: a write transfers its buffer.
fn give(running: &Running, block: &[f32]) {
    let block = js_sys::Float32Array::from(block);
    on_block(&running.state, &running.handles, &block);
}

/// Test 10 of M2 of graphs-while-live: the wave of the original lane holds
/// the kept samples of each block, from the first sound, in their order.
/// No block's kept part is a whole count of columns, so a column spans two
/// blocks.  The asserts read the link before the stop, since the worklet's
/// last block of zeros is kept too.
#[wasm_bindgen_test]
async fn the_wave_of_the_original_lane_holds_the_kept_samples_in_their_order() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, _posts) = ready_app();
    let (running, source) = direct_capture(&mut app, options(usize::MAX, usize::MAX)).await;
    let link = link(&app);
    let before = wave_seen(&link);
    let first: Vec<f32> = std::iter::repeat_n(0.0, 2 * 1_000)
        .chain(noise(1, 2 * 2_345))
        .collect();
    let blocks = [first, noise(2, 2 * 3_001), noise(3, 2 * 1_777)];
    for block in &blocks {
        give(&running, block);
    }
    let seen = wave_seen(&link);
    let live = link.live();
    running.stop();
    finished(&running).await;
    lt_close(&source).await;
    store::test_wipe().await;
    let kept: Vec<f32> = blocks[0][2 * 1_000..]
        .iter()
        .chain(&blocks[1])
        .chain(&blocks[2])
        .copied()
        .collect();
    assert_eq!(
        before,
        wave_of(&GrowingOverview::new()),
        "no block, no column"
    );
    assert_eq!(live, 2_345 + 3_001 + 1_777, "the kept frames");
    assert_eq!(seen, wave_of(&reference(&kept)));
    assert_eq!(seen.column_frames, 256);
    assert_eq!(seen.columns.len(), 27);
    assert_eq!(seen.frames, live / 256 * 256, "the whole columns");
}

/// Test 11: the scale of the wave is the scale of the link's overview
/// after each block.  The link keeps no scale of its own.
#[wasm_bindgen_test]
async fn the_scale_of_the_wave_follows_each_block() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, _posts) = ready_app();
    let (running, source) = direct_capture(&mut app, options(usize::MAX, usize::MAX)).await;
    let link = link(&app);
    let block = |left: f32, right: f32| -> Vec<f32> {
        (0..2 * 600)
            .map(|i| if i % 2 == 0 { left } else { right })
            .collect()
    };
    let before = wave_seen(&link).scale;
    give(&running, &block(0.5, -0.25));
    give(&running, &block(0.25, -0.5));
    let half = wave_seen(&link).scale;
    give(&running, &block(0.25, -1.0));
    let full = wave_seen(&link).scale;
    running.stop();
    finished(&running).await;
    lt_close(&source).await;
    store::test_wipe().await;
    assert_eq!(before, 1.0, "before any block");
    assert_eq!(half, 2.0, "the loudest column has the magnitude 0.5");
    assert_eq!(full, 1.0, "the loudest column has the magnitude 1");
}

/// Test 12: the wave ends at the frames of its overview, and after the
/// trim, at the frames of the kept song.  The trim logs the line of the
/// wave once, with those frames (finding 3-1 of review round 3).
#[wasm_bindgen_test]
fn the_wave_of_the_original_lane_ends_at_the_trim() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let link = link(&app);
    link.put_original(&noise(4, 2 * 3_000));
    let untrimmed = wave_seen(&link);
    crate::decode_tests::start_log();
    link.trim(1_000);
    let logged: Vec<String> = crate::decode_tests::logged("the original lane has")
        .into_iter()
        .map(|(line, _)| line)
        .collect();
    let trimmed = wave_seen(&link);
    let line = link.original_wave_line();
    assert_eq!(untrimmed.frames, 11 * 256, "the frames of the overview");
    assert_eq!(
        line, "listen: the original lane has 11 columns of 256 frames, 1000 frames",
        "the line has the frames that the lane draws to"
    );
    assert_eq!(
        logged,
        ["listen: the original lane has 11 columns of 256 frames, 1000 frames"],
        "the trim logs the line once, after it sets the limit"
    );
    assert_eq!(trimmed.frames, 1_000, "the frames of the kept song");
    assert_eq!(
        trimmed.columns, untrimmed.columns,
        "the trim drops no column"
    );
}

/// Test 12b: after a failed write, the file holds only the first part of
/// the samples that the capture accepted.  The wave ends at the frames
/// written.
#[wasm_bindgen_test]
async fn the_wave_ends_at_the_frames_written_after_a_failed_write() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (_guard, _seen) = scripted(Script::FailAt(3), Rc::new(Cell::new(false)));
    let (mut app, _posts) = ready_app();
    let (left, right) = tone(RATE as usize, 0.25);
    let mut with_feed = options(usize::MAX, usize::MAX);
    with_feed.feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    with_feed.link = Some(link(&app));
    let Some((_, done)) = play_through(&left, &right, with_feed).await else {
        return;
    };
    let seen = wave_seen(&link(&app));
    crate::writer::end_test_client();
    store::test_wipe().await;
    let written = done.written as u64;
    assert_eq!(done.stop, Stop::WriteFailed);
    assert!(written > 0, "blocks before the failure");
    assert!(
        seen.columns.len() as u64 * seen.column_frames > written,
        "the columns hold more than the {written} frames of the file: {} columns",
        seen.columns.len()
    );
    assert_eq!(seen.frames, written, "the wave ends at the frames written");
}

/// Test 13: a block that the backlog refuses adds nothing to the wave, and
/// no later block does.  One write is held, two blocks wait, and the 4th
/// is refused.
#[wasm_bindgen_test]
async fn the_wave_takes_no_block_that_the_backlog_refuses() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let release = Rc::new(Cell::new(false));
    let (_guard, _seen) = scripted(Script::Hold, release.clone());
    let (mut app, _posts) = ready_app();
    let mut small = options(usize::MAX, usize::MAX);
    small.max_waiting = 2;
    let (running, source) = direct_capture(&mut app, small).await;
    let link = link(&app);
    let blocks: Vec<Vec<f32>> = (0..5).map(|k| noise(10 + k, 2 * 4_096)).collect();
    for block in &blocks[..4] {
        give(&running, block);
        lt_sleep(20).await;
    }
    // A local, so a failed assert leaves no borrow.
    let stop = running.state.borrow().stop;
    let after_refusal = wave_seen(&link);
    release.set(true);
    for _ in 0..250 {
        if running.state.borrow().backlog.idle() {
            break;
        }
        lt_sleep(20).await;
    }
    give(&running, &blocks[4]);
    let after_release = wave_seen(&link);
    finished(&running).await;
    lt_close(&source).await;
    store::test_wipe().await;
    let expected = wave_of(&reference(&blocks[..3].concat()));
    assert_eq!(stop, Some(Stop::Backlog));
    assert_eq!(expected.columns.len(), 48, "3 blocks of 4,096 frames");
    assert_eq!(after_refusal, expected, "after the refused block");
    assert_eq!(after_release, expected, "after the release and one block");
}

/// For each stem of `STEMS`, columns `from..to` of its own values: the
/// low and the high of a column name its stem and its place.
pub(super) fn stem_peaks(from: usize, to: usize) -> Vec<Vec<(f32, f32)>> {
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

/// The playable edge of the growing song of `link`, as the lanes view
/// gives it to each lane.
fn edge_of(link: &CaptureLink) -> u64 {
    link.core
        .params
        .playable_edge(crate::listen::LIMIT_FRAMES as u64)
}

/// The playable edge that the lanes view of `app` gives to each lane: 0
/// with no song.
fn edge_in(app: &StemApp) -> u64 {
    match (&app.params, &app.song) {
        (Some(params), Some(song)) => params.playable_edge(song.frames as u64),
        _ => 0,
    }
}

/// What the link gives of the wave of each stem, to the playable edge.
fn stems_seen(link: &CaptureLink) -> Vec<WaveSeen> {
    STEMS
        .iter()
        .map(|name| {
            link.core
                .stem_wave(name, edge_of(link), |wave| seen_of(wave.expect("a stem")))
        })
        .collect()
}

fn columns_seen(link: &CaptureLink) -> Vec<Vec<(f32, f32)>> {
    stems_seen(link)
        .into_iter()
        .map(|wave| wave.columns)
        .collect()
}

fn frames_seen(link: &CaptureLink) -> Vec<u64> {
    stems_seen(link).iter().map(|wave| wave.frames).collect()
}

/// Test 7 of M4 of graphs-while-live: the separator's `onmessage` gives
/// the peaks of each `stored` to the link, with no egui frame, as in a
/// hidden tab.  Each stem has the joined columns of its own lists: 128
/// columns, then 130.  The wave ends at the playable edge of 32,768
/// frames.
#[wasm_bindgen_test]
fn the_peaks_of_each_stored_reach_the_stems_of_the_link_with_no_frame() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let link = link(&app);
    for name in ["original", "mix", ""] {
        assert!(
            link.core.stem_wave(name, u64::MAX, |wave| wave.is_none()),
            "{name:?}"
        );
    }
    assert_eq!(columns_seen(&link), vec![vec![]; 6], "before a stored");
    deliver(&app, stored_with(33_000, usize::MAX, stem_peaks(0, 128)));
    let first = stems_seen(&link);
    deliver(&app, stored_with(33_300, usize::MAX, stem_peaks(128, 130)));
    let second = stems_seen(&link);
    let joined = stem_peaks(0, 130);
    assert_ne!(joined[0], joined[1], "each stem has its own values");
    for stem in 0..6 {
        assert_eq!(first[stem].columns, joined[stem][..128], "stem {stem}");
        assert_eq!(first[stem].frames, 32_768, "stem {stem}: 128 columns");
        assert_eq!(second[stem].columns, joined[stem], "stem {stem}");
        assert_eq!(second[stem].column_frames, 256, "stem {stem}");
        assert_eq!(second[stem].frames, 32_768, "stem {stem}: the edge");
        let loudest = (stem * 100 + 130) as f32 / 1_000.0;
        assert_eq!(second[stem].scale, 1.0 / loudest, "stem {stem}");
    }
    assert_eq!(app.params.clone().expect("params").ready(), 33_300);
}

/// Test 5 of M5 of graphs-while-live (test 8 of M4): the wave of each stem
/// ends at the playable edge, where the fill of its lane ends.  While the
/// song grows, that is a block boundary at or before the ready count.
#[wasm_bindgen_test]
fn the_playable_edge_limits_the_wave_of_each_stem() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let link = link(&app);
    let edge = || link.core.params.playable_edge(listen::LIMIT_FRAMES as u64);
    deliver(&app, stored_with(20_000, usize::MAX, stem_peaks(0, 78)));
    assert_eq!(columns_seen(&link), stem_peaks(0, 78));
    assert_eq!(edge(), 0, "less than one block is ready");
    assert_eq!(frames_seen(&link), [0; 6], "78 columns hold 19,968 frames");
    deliver(&app, stored_with(40_000, usize::MAX, stem_peaks(78, 156)));
    assert_eq!(columns_seen(&link), stem_peaks(0, 156));
    assert_eq!(link.core.params.ready(), 40_000);
    assert_eq!(edge(), 32_768, "one block");
    assert_eq!(
        frames_seen(&link),
        [32_768; 6],
        "156 columns hold 39,936 frames"
    );
}

/// The lines of the suspended state that the page logged since
/// `start_log`.
fn suspended_lines() -> Vec<String> {
    crate::decode_tests::logged("the stem graphs are suspended")
        .into_iter()
        .map(|(line, _)| line)
        .collect()
}

/// Test 9: a `stored` with no peaks gives no column, and sets the ready
/// count as before.  Test 10 of
/// `plans/completed/graphs-while-live-peaks-fallback.md`: it suspends the stem
/// lanes of the link, which logs the line of that state after "listen: ".
#[wasm_bindgen_test]
fn a_stored_with_no_peaks_gives_no_column_and_sets_the_ready_count() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    crate::decode_tests::start_log();
    deliver(&app, stored(294_400, usize::MAX));
    let suspended = suspended_lines();
    let link = link(&app);
    assert_eq!(columns_seen(&link), vec![vec![]; 6]);
    assert_eq!(frames_seen(&link), [0; 6]);
    assert_eq!(app.params.clone().expect("params").ready(), 294_400);
    assert!(link.core.growth.start_at().is_some(), "the first stored");
    assert_eq!(
        link.core.stems_suspended().as_deref(),
        Some("no peaks field")
    );
    assert_eq!(
        suspended,
        ["listen: the stem graphs are suspended until this job ends: no peaks field"]
    );
}

/// Test 9 of `plans/completed/graphs-while-live-peaks-fallback.md`: a `stored`
/// with unusable peaks, then a good one.  The ready count rises as with
/// good peaks.  The stem lanes of the link are suspended: no stem has a
/// column, also after the good `stored`.  The log has one line of the
/// suspended state after "listen: ", and no line of the stem lanes after
/// it.  The original lane keeps its waveform.
#[wasm_bindgen_test]
fn a_stored_with_unusable_peaks_suspends_the_stems_of_the_link() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let link = link(&app);
    link.put_original(&noise(8, 2 * 3_000));
    let original = wave_seen(&link);
    deliver(&app, stored_with(1_024, usize::MAX, stem_peaks(0, 4)));
    let before = (columns_seen(&link), link.core.stems_suspended());
    crate::decode_tests::start_log();
    deliver(&app, stored(40_000, usize::MAX));
    let at_unusable = (link.core.params.ready(), link.core.stems_suspended());
    // With no suspended state, these columns fit the 80,000 frames.
    deliver(&app, stored_with(80_000, usize::MAX, stem_peaks(4, 312)));
    let lanes = crate::decode_tests::logged("the stem lanes");
    assert_eq!(before, (stem_peaks(0, 4), None), "the control");
    assert_eq!(
        at_unusable,
        (40_000, Some("no peaks field".to_string())),
        "the ready count rises, and the lanes are suspended"
    );
    assert_eq!(
        link.core.params.ready(),
        80_000,
        "the ready count still rises"
    );
    assert_eq!(
        link.core.stems_suspended().as_deref(),
        Some("no peaks field")
    );
    assert_eq!(columns_seen(&link), vec![vec![]; 6], "no column");
    assert_eq!(
        suspended_lines(),
        ["listen: the stem graphs are suspended until this job ends: no peaks field"],
        "one line for the job"
    );
    assert!(lanes.is_empty(), "no line of the stem lanes: {lanes:?}");
    assert_eq!(wave_seen(&link), original, "the original lane");
    assert_eq!(original.columns.len(), 11, "3,000 frames");
    assert!(!link.core.failed(), "the job goes on");
}

/// Test 10: each failure of the stems removes the columns of each stem.
/// The original lane keeps its columns.  The separator gives a `stored`
/// of a failed job to no link, so the test gives one to the link: it adds
/// no column, and logs no line of the stems.
#[wasm_bindgen_test]
fn each_failure_of_the_stems_removes_their_waves() {
    for (cause, fail) in failures() {
        let (mut app, _posts) = ready_app();
        let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
        let link = link(&app);
        link.put_original(&noise(8, 2 * 3_000));
        let original = wave_seen(&link);
        deliver(&app, stored_with(1_024, usize::MAX, stem_peaks(0, 4)));
        assert_eq!(columns_seen(&link), stem_peaks(0, 4), "{cause}: before");
        fail(&app);
        assert!(link.core.failed(), "{cause}: failed");
        assert_eq!(columns_seen(&link), vec![vec![]; 6], "{cause}: the stems");
        assert_eq!(wave_seen(&link), original, "{cause}: the original lane");
        assert_eq!(original.columns.len(), 11, "{cause}: 3,000 frames");
        crate::decode_tests::start_log();
        let later = Peaks::Columns(stem_peaks(4, 8));
        link.stored(2_048, usize::MAX, &stem_names(), &later);
        let logged = crate::decode_tests::logged("the stem lanes");
        assert_eq!(
            columns_seen(&link),
            vec![vec![]; 6],
            "{cause}: a stored after the failure"
        );
        assert_eq!(frames_seen(&link), [0; 6], "{cause}");
        assert!(logged.is_empty(), "{cause}: {logged:?}");
    }
}

/// Test 11: the trim limits the wave of each stem, and a later `stored`
/// keeps the limit.  While the song grows, the wave ends at the last block
/// boundary before the trim.  After `done`, it ends at the trim.
#[wasm_bindgen_test]
fn the_trim_limits_the_wave_of_each_stem() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let link = link(&app);
    deliver(&app, stored_with(70_000, usize::MAX, stem_peaks(0, 273)));
    assert_eq!(frames_seen(&link), [65_536; 6], "two blocks are ready");
    link.trim(40_000);
    assert_eq!(link.core.params.ready(), 40_000, "the trim");
    assert_eq!(frames_seen(&link), [32_768; 6], "one block before the trim");
    deliver(&app, stored_with(80_000, usize::MAX, stem_peaks(273, 312)));
    assert_eq!(columns_seen(&link), stem_peaks(0, 312), "no column leaves");
    assert_eq!(frames_seen(&link), [32_768; 6], "a later stored");
    // After `done`, the playable edge is the ready count: the trim.  The
    // last `stored` has no new column.
    deliver(&app, stored_with(80_000, 80_000, vec![Vec::new(); 6]));
    deliver(&app, Reply::Done { secs: 2.0 });
    assert!(link.ended());
    assert_eq!(frames_seen(&link), [40_000; 6], "after done, the trim");
}

/// Test 12 of M4, and test 6 of M5: the last `stored` ends with a column
/// of fewer than 256 frames.  The wave has it.  After `done`, the playable
/// edge is the ready count, so the wave ends at the stored frames.
#[wasm_bindgen_test]
fn the_last_stored_gives_its_short_column_to_each_stem() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let link = link(&app);
    deliver(&app, stored_with(868, 868, stem_peaks(0, 4)));
    assert_eq!(columns_seen(&link), stem_peaks(0, 4));
    assert_eq!(frames_seen(&link), [0; 6], "before done, no block is ready");
    deliver(&app, Reply::Done { secs: 2.0 });
    assert!(link.ended());
    assert_eq!(frames_seen(&link), [868; 6], "4 columns hold 1,024 frames");
}

/// Test 17: the link logs the line of the stem lanes at each `stored`
/// with peaks, after it takes them, with the prefix "listen: ".  A
/// `stored` with no `peaks` field logs no line of the stem lanes, since it
/// suspends them.
#[wasm_bindgen_test]
fn each_stored_with_peaks_logs_the_line_of_the_stem_lanes() {
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let lines = || -> Vec<String> {
        crate::decode_tests::logged("the stem lanes")
            .into_iter()
            .map(|(line, _)| line)
            .collect()
    };
    crate::decode_tests::start_log();
    deliver(&app, stored_with(600, usize::MAX, stem_peaks(0, 2)));
    let with_peaks = lines();
    crate::decode_tests::start_log();
    deliver(&app, stored(900, usize::MAX));
    let with_none = lines();
    let mut expected = listen::StemOverviews::new();
    let took = expected.take(
        stem_names(),
        600,
        usize::MAX,
        &Peaks::Columns(stem_peaks(0, 2)),
    );
    assert_eq!(took, listen::Took::Columns);
    assert!(
        expected.line(600).contains("at 600 stored frames")
            && expected.line(600).contains("drums 2 (peak 0.102)"),
        "{}",
        expected.line(600)
    );
    assert_eq!(with_peaks, [format!("listen: {}", expected.line(600))]);
    assert!(
        with_none.is_empty(),
        "a stored with no peaks: {with_none:?}"
    );
}

/// Test 13 of M4 of graphs-while-live (test 15 of M2): each of the 8
/// lanes that a growing song shows has its wave.  The mix lane and the
/// original lane have the link's wave of the original.  Each stem lane
/// has the wave of its own stem.  With no growing song, no lane has one.
/// The capture is from `source`, and its stems play live or not.
pub(super) fn assert_each_lane_of_a_growing_song_has_its_wave(
    source: crate::listen::Source,
    live_stems: bool,
) {
    let (mut app, _posts) = ready_app();
    let waves = |app: &StemApp| -> Vec<Option<WaveSeen>> {
        (0..9)
            .map(|lane| app.growing_wave_of(lane, edge_in(app), |wave| wave.map(seen_of)))
            .collect()
    };
    let before = waves(&app);
    let _feed = app.begin_capture_separation(NAME, source);
    let link = link(&app);
    link.put_original(&noise(5, 2 * 3_000));
    link.grow(3_000);
    let no_stored = waves(&app);
    deliver(&app, stored_with(33_300, usize::MAX, stem_peaks(0, 130)));
    let seen = waves(&app);
    let of_link = wave_seen(&link);
    let of_stems = stems_seen(&link);
    let shown: Vec<&str> = app.lanes.iter().map(|lane| lane.name.as_str()).collect();
    assert_eq!(link.live_stems(), live_stems);
    assert_eq!(
        shown,
        [
            "mix", "bass", "drums", "other", "vocals", "guitar", "piano", "original"
        ]
    );
    assert!(before.iter().all(Option::is_none), "no growing song");
    assert_eq!(of_link.columns.len(), 11, "3,000 frames");
    assert_eq!(seen[7].as_ref(), Some(&of_link), "the original lane");
    assert_eq!(seen[0].as_ref(), Some(&of_link), "the mix lane");
    let empty = wave_of(&GrowingOverview::new());
    for stem in 0..6 {
        assert_eq!(
            no_stored[1 + stem].as_ref(),
            Some(&empty),
            "stem {stem} before a stored"
        );
        assert_eq!(
            seen[1 + stem].as_ref(),
            Some(&of_stems[stem]),
            "stem {stem}"
        );
        assert_eq!(
            of_stems[stem].columns,
            stem_peaks(0, 130)[stem],
            "stem {stem}"
        );
        assert_eq!(of_stems[stem].frames, 32_768, "stem {stem}");
    }
    assert_eq!(seen[8], None, "no such lane");
}

#[wasm_bindgen_test]
fn each_lane_of_a_growing_song_has_its_wave() {
    assert_each_lane_of_a_growing_song_has_its_wave(crate::listen::Source::Tab, true);
}

/// Finding 5-1 of review round 5 of M5 of graphs-while-live: the close of
/// a song is a change of the song too.  It gives a new serial, and ends a
/// preview that the page holds.
#[wasm_bindgen_test]
fn the_close_of_a_song_removes_a_held_preview() {
    let (mut app, _posts) = ready_app();
    let preview = std::rc::Rc::new(std::cell::RefCell::new(listen::StemPreview::new(1_000)));
    app.placing_graphs = Some(listen::StemGraphs::Preview(std::rc::Rc::clone(&preview)));
    let held = app.stem_graphs().is_some();
    let serial = app.song_serial;
    app.close_song();
    assert!(held, "the control: the page holds the preview");
    assert_eq!(app.song_serial, serial + 1, "a new serial");
    assert!(app.stem_graphs().is_none(), "no preview with no song");
    assert_eq!(
        std::rc::Rc::strong_count(&preview),
        1,
        "the page let the preview go"
    );
}

/// Finding 4-1 of review round 4 of M5 of graphs-while-live: after `done`
/// of a separation, the page holds its preview while it puts the stems in
/// place.  A capture that starts in that time opens a growing song, which
/// is a new song: the preview lanes of the earlier song leave.
#[wasm_bindgen_test]
fn a_capture_that_starts_after_done_removes_the_preview_lanes() {
    use eframe::egui;
    let (mut app, _posts) = ready_app();
    let preview = std::rc::Rc::new(std::cell::RefCell::new(listen::StemPreview::new(1_000)));
    app.placing_graphs = Some(listen::StemGraphs::Preview(std::rc::Rc::clone(&preview)));
    let held = app.stem_graphs().is_some();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let growing = app.capture_live().is_some();
    let shown = app.stem_graphs().is_some();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1_100.0, 1_200.0),
        )),
        ..Default::default()
    };
    let mut output = egui::Context::default().run_ui(input, |ui| app.lanes_view(ui));
    output.textures_delta.clear();
    let rects = app.lane_rects.clone();
    let rows = app.preview_rects.len();
    assert!(held, "the control: the page holds the preview");
    assert!(growing, "the control: the capture is the open song");
    assert_eq!(rects.len(), 8, "the lanes of the growing song");
    assert!(!shown, "a growing song has no preview");
    assert_eq!(rows, 0, "no preview lane under the growing song");
    assert_eq!(
        std::rc::Rc::strong_count(&preview),
        1,
        "the page let the preview go"
    );
}

/// Test 14 (test 16 of M2): the lanes view of a growing song paints the
/// wave of each lane, one line for each pixel of the wave.  The playable
/// edge is behind the live edge, so each stem draws fewer lines than the
/// original, and none at or after the edge.  The mix lane draws the original's wave, past its fill.
/// After a failure, no stem lane draws a line.  The playhead is one line
/// across the lanes, so its height leaves it out.
#[wasm_bindgen_test]
fn the_lanes_view_draws_the_wave_of_each_lane() {
    use eframe::egui;
    let (mut app, _posts) = ready_app();
    let _feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let link = link(&app);
    link.put_original(&noise(6, 2 * 80_000));
    link.grow(80_000);
    deliver(&app, stored_with(40_000, usize::MAX, stem_peaks(0, 156)));
    let lines_of = |app: &mut StemApp| -> (Vec<egui::Rect>, Vec<usize>) {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1_100.0, 700.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.lanes_view(ui));
        output.textures_delta.clear();
        let rects = app.lane_rects.clone();
        let lines_in = |rect: &egui::Rect| {
            output
                .shapes
                .iter()
                .filter(|clipped| match &clipped.shape {
                    egui::Shape::LineSegment { points: [a, b], .. } => {
                        a.x == b.x && (a.y - b.y).abs() <= crate::LANE_HEIGHT && rect.contains(*a)
                    }
                    _ => false,
                })
                .count()
        };
        let lines = rects.iter().map(lines_in).collect();
        (rects, lines)
    };
    let (rects, lines) = lines_of(&mut app);
    assert_eq!(rects.len(), 8, "the mix lane, 6 stems and the original");
    let pixels = rects[7].width().max(1.0) as usize;
    let count = |wave: &listen::LaneWave| listen::wave_pixels(wave, 80_000, pixels).count();
    let original = link.original_wave(count);
    let stems: Vec<usize> = STEMS
        .iter()
        .map(|name| {
            link.core
                .stem_wave(name, edge_of(&link), |wave| count(wave.expect("a stem")))
        })
        .collect();
    assert!(
        original > 100 && original < pixels,
        "the wave ends before the live edge: {original} of {pixels} pixels"
    );
    assert!(
        stems.iter().all(|&stem| stem > 100 && stem < original),
        "the playable edge is behind the live edge: {stems:?} of {original}"
    );
    let edge = link.core.params.playable_edge(listen::LIMIT_FRAMES as u64);
    assert_eq!(edge, 32_768, "one block of the 40,000 ready frames");
    let at_edge = (edge as usize * pixels).div_ceil(80_000);
    assert_eq!(stems, [at_edge; 6], "each wave ends at the playable edge");
    assert_eq!(lines[7], original, "the original lane draws its wave");
    assert_eq!(lines[0], original, "the mix lane draws the original's wave");
    assert_eq!(lines[1..7], stems, "each stem lane draws its wave");

    link.fail();
    let (_, lines) = lines_of(&mut app);
    assert_eq!(lines[1..7], [0; 6], "after a failure, no stem draws a wave");
    assert_eq!(lines[7], original, "the original lane keeps its wave");
    assert_eq!(lines[0], original, "the mix lane keeps its wave");
}

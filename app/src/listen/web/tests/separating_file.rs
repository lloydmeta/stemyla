//! Browser tests of the growing song of a file (M2, M4 and M5 of
//! `plans/completed/play-while-stemming-files.md`).
//!
//! The tests of M2 read its controls and its lanes view, on a song that
//! the test opens ([`separating_app`]).
//!
//! The tests of M4 read the live song that the page opens while a job of
//! the storage path runs.  They use the fake separation worker of
//! `crate::separation_tests`: a spy keeps the posts, and the test delivers
//! the replies.  [`job_with_stems`] posts the job, writes the `.part`
//! files and gives one `stored`.  [`open`] runs the frame whose check
//! opens the live song.  The tests then read the open, the status row,
//! the hold at the playable edge, and each end of the job.
//!
//! The tests of M5 read the end of the job on the player of the live song:
//! the controls, the reader, the mix follower and the status.  They also
//! read each end that makes a new player.

use super::growing::{stem_names, stem_peaks};
use super::separate::{NAME, STEMS, ready_app};
use crate::lanes::Shown;
use crate::listen::growing::{LiveSong, StemGrowth};
use crate::separation_tests as sep;
use crate::{StemApp, listen};
use eframe::egui;
use engine::{Song, Stem};
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use stem_protocol::{Peaks, Reply};
use wasm_bindgen::prelude::*;
use wasm_bindgen_test::*;

#[wasm_bindgen(inline_js = r#"
// Calls `probe` at each move of a file in browser storage, and keeps what
// it gives, until `sf_moves_probed`.  It rejects the move of each file
// whose name is in `rejected`, so that file stays.
let sf_real_move = null;
let sf_probed = [];
export function sf_spy_moves(probe, rejected) {
  const proto = FileSystemFileHandle.prototype;
  sf_real_move = proto.move;
  sf_probed = [];
  proto.move = function () {
    sf_probed.push(probe());
    if (rejected.includes(this.name)) {
      return Promise.reject(new DOMException("refused by the test", "NoModificationAllowedError"));
    }
    return sf_real_move.apply(this, arguments);
  };
}
export function sf_moves_probed() {
  FileSystemFileHandle.prototype.move = sf_real_move;
  return sf_probed;
}
"#)]
extern "C" {
    fn sf_spy_moves(probe: &js_sys::Function, rejected: &js_sys::Array);
    fn sf_moves_probed() -> js_sys::Array;
}

/// The frames of the song: 4 blocks of the reader.
const FRAMES: usize = 4 * engine::source::BLOCK_FRAMES as usize;
/// The frames that the stems hold: half of the song.
const STORED: usize = FRAMES / 2;

/// An app that shows the growing song of a file of `FRAMES` frames in
/// memory, after a `stored` of `STORED` frames.  It gives the core too.
fn separating_app() -> (StemApp, Rc<StemGrowth>) {
    let (mut app, _posts) = ready_app();
    let samples: engine::Samples = (0..FRAMES)
        .map(|i| (i % 100) as f32 / 100.0 - 0.5)
        .collect::<Vec<f32>>()
        .into();
    let source = Shown::in_memory(Song {
        sample_rate: 44_100,
        frames: FRAMES,
        stems: vec![Stem {
            name: "acme".into(),
            left: samples.clone(),
            right: samples,
        }],
    });
    let store = app.lane_store.clone().expect("a lane store");
    let (shown, note) = listen::separating_shown(&source, None, &store);
    assert_eq!(note, None);
    let core = StemGrowth::new(shown.lanes.len(), crate::playback::Start::Cancelled);
    core.stored(
        STORED,
        FRAMES,
        &stem_names(),
        &Peaks::Columns(stem_peaks(0, STORED / 256)),
    );
    let growing = crate::Growing {
        core: Rc::clone(&core),
        status: "The stems grow".into(),
    };
    app.load_song_with(shown, Some(growing));
    app.growing = Some(LiveSong::File {
        core: Rc::clone(&core),
        before: Rc::new(source),
    });
    (app, core)
}

/// One frame of the lanes view with the events `events`.
fn view(app: &mut StemApp, ctx: &egui::Context, events: Vec<egui::Event>) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1_100.0, 700.0),
        )),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| app.lanes_view(ui));
    output.textures_delta.clear();
    output
}

/// A click at `pos`: the seek that the lanes view asks for.
fn seek_of_a_click(app: &mut StemApp, ctx: &egui::Context, pos: egui::Pos2) -> Option<u64> {
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    view(app, ctx, vec![egui::Event::PointerMoved(pos), button(true)]);
    view(app, ctx, vec![button(false)]);
    app.params.as_ref().and_then(|params| params.take_seek())
}

/// A drag from `from` to `to`: the loop region of the song after it.
fn loop_of_a_drag(
    app: &mut StemApp,
    ctx: &egui::Context,
    from: egui::Pos2,
    to: egui::Pos2,
) -> Option<(u64, u64)> {
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    view(
        app,
        ctx,
        vec![egui::Event::PointerMoved(from), button(from, true)],
    );
    view(app, ctx, vec![egui::Event::PointerMoved(to)]);
    view(app, ctx, vec![egui::Event::PointerMoved(to)]);
    view(app, ctx, vec![button(to, false)]);
    app.params.as_ref().and_then(|params| params.loop_region())
}

/// The point at the part `at` of the width of `rect`, at its middle height.
fn point_at(rect: egui::Rect, at: f32) -> egui::Pos2 {
    egui::pos2(rect.left() + at * rect.width(), rect.center().y)
}

/// For each lane of the app: the lines of its waveform, and the lines of
/// its band.  The playhead is one line across the lanes, so its height
/// leaves it out.
fn lines_of(app: &mut StemApp, ctx: &egui::Context) -> (Vec<usize>, Vec<usize>) {
    let output = view(app, ctx, Vec::new());
    let segments: Vec<[egui::Pos2; 2]> = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::LineSegment { points, .. } => Some(*points),
            _ => None,
        })
        .collect();
    let count = |is: &dyn Fn(&egui::Rect, &[egui::Pos2; 2]) -> bool| -> Vec<usize> {
        app.lane_rects
            .iter()
            .map(|rect| segments.iter().filter(|s| is(rect, s)).count())
            .collect()
    };
    let wave = count(&|rect, [a, b]| {
        a.x == b.x && (a.y - b.y).abs() <= crate::LANE_HEIGHT && rect.contains(*a)
    });
    let band = count(&|rect, [a, b]| a.x != b.x && a.y == rect.bottom() && b.y == rect.top());
    (wave, band)
}

#[wasm_bindgen_test]
fn the_song_of_a_file_that_separates_keeps_the_opens_and_has_no_mix_follower() {
    let (app, _core) = separating_app();
    assert_eq!(app.allowed(), listen::allowed(listen::Grows::File));
    assert!(app.allowed().open, "the opens stay on");
    assert!(app.growing_now(), "the song grows");
    assert_eq!(app.capture_live(), None, "a file has no live edge");
    assert!(app.mix_follower.is_none(), "no MixFollower");
}

/// Finding 1-1 of review round 1 of M2: the hover text of "Separate 6
/// stems" and of the save, while they are off.  For the song of a file, it
/// names the separation.  For the song of a capture, it names the capture.
#[wasm_bindgen_test]
fn the_off_text_of_separate_and_of_the_save_names_what_makes_the_stems() {
    let (file, _core) = separating_app();
    assert_eq!(file.separate_off_text(), listen::SEPARATING_HOVER);
    assert_eq!(file.save_off_text(false), Some(listen::SEPARATING_HOVER));
    let (mut capture, _posts) = ready_app();
    let _feed = capture.begin_capture_separation(NAME, listen::Source::Tab);
    assert_eq!(capture.separate_off_text(), listen::LISTENING_HOVER);
    assert_eq!(capture.save_off_text(false), Some(listen::LISTENING_HOVER));
}

/// Each text that `output` draws, with its place.
fn texts_of(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    fn walk(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| walk(shape, out)),
            egui::Shape::Text(text) => {
                out.push((text.galley.text().to_string(), text.visual_bounding_rect()));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

/// The hover text of the control with the text `label`, in the part of the
/// page that `draw` draws: each text that the pointer over the control
/// adds.  It takes three egui passes and one pointer event.  The first
/// pass gives the place of the control.  The second has the pointer event.
/// egui gives a new tooltip its size there, and draws it in the third.
fn hover_text(
    app: &mut StemApp,
    label: &str,
    draw: fn(&mut StemApp, &mut egui::Ui),
) -> Vec<String> {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
    });
    let mut pass = |events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1_100.0, 700.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| draw(app, ui));
        output.textures_delta.clear();
        texts_of(&output)
    };
    let before = pass(Vec::new());
    let (_, rect) = before
        .iter()
        .find(|(text, _)| text == label)
        .unwrap_or_else(|| panic!("no control {label}: {before:?}"));
    pass(vec![egui::Event::PointerMoved(rect.center())]);
    pass(Vec::new())
        .into_iter()
        .map(|(text, _)| text)
        .filter(|text| !before.iter().any(|(old, _)| old == text))
        .collect()
}

/// TD-122: each control that a growing song turns off shows the off text
/// of the song.  For a file, the controls are "Separate 6 stems" and the
/// save of a lane.  For a capture, they are "Open song…", "Demo song" and
/// the save of a lane: its top bar shows the progress of the separation,
/// not "Separate 6 stems".  The save is that of the mix lane, the first
/// of the lanes view.
#[wasm_bindgen_test]
fn the_controls_that_a_growing_song_turns_off_show_its_off_text() {
    type Draw = fn(&mut StemApp, &mut egui::Ui);
    let (mut file, _core) = separating_app();
    for (label, draw) in [
        ("Separate 6 stems", StemApp::transport as Draw),
        ("Save", StemApp::lanes_view),
    ] {
        assert_eq!(
            hover_text(&mut file, label, draw),
            [listen::SEPARATING_HOVER],
            "{label} of a file"
        );
    }
    let (mut capture, _posts) = ready_app();
    let _feed = capture.begin_capture_separation(NAME, listen::Source::Tab);
    for (label, draw) in [
        ("Open song…", StemApp::transport as Draw),
        ("Demo song", StemApp::transport),
        ("Save", StemApp::lanes_view),
    ] {
        assert_eq!(
            hover_text(&mut capture, label, draw),
            [listen::LISTENING_HOVER],
            "{label} of a capture"
        );
    }
}

/// The lanes view of the song of a file spans the song.  A click seeks, and
/// a seek past the playable edge clamps to it.  The count of `lane_rects`
/// is the pin of the playhead: the page draws one playhead from the first
/// rect to the last.
#[wasm_bindgen_test]
fn a_click_on_a_lane_of_a_separating_file_seeks_and_clamps_at_the_edge() {
    let (mut app, core) = separating_app();
    let ctx = egui::Context::default();
    view(&mut app, &ctx, Vec::new());
    let rects = app.lane_rects.clone();
    assert_eq!(rects.len(), 8, "the mix lane, 6 stems and the original");
    assert_eq!(app.preview_rects.len(), 0, "no preview lane");
    let names: Vec<&str> = app.lanes.iter().map(|lane| lane.name.as_str()).collect();
    assert_eq!(names[0], "mix");
    assert_eq!(names[1..7], STEMS);
    assert_eq!(names[7], "original");
    let edge = core.params.playable_edge(FRAMES as u64);
    assert_eq!(edge, STORED as u64, "two blocks are playable");

    let pixel = FRAMES as u64 / rects[1].width() as u64 + 1;
    let quarter = seek_of_a_click(&mut app, &ctx, point_at(rects[1], 0.25)).expect("a seek");
    assert!(
        quarter.abs_diff(FRAMES as u64 / 4) <= pixel,
        "the view spans the song: a seek to {quarter}, not a quarter of {FRAMES}"
    );
    assert_eq!(
        seek_of_a_click(&mut app, &ctx, point_at(rects[1], 0.75)),
        Some(edge),
        "a stem lane"
    );
    assert_eq!(
        seek_of_a_click(&mut app, &ctx, point_at(rects[7], 0.75)),
        Some(edge),
        "the original lane"
    );
}

/// Finding 3-1 of review round 3 of M2: a drag over the loop bar of the
/// song of a file sets the loop.  A loop under the playable edge keeps its
/// two ends.  A drag past the edge ends the loop one crossfade before it.
#[wasm_bindgen_test]
fn a_loop_of_a_separating_file_ends_one_crossfade_before_the_edge() {
    let (mut app, core) = separating_app();
    let ctx = egui::Context::default();
    view(&mut app, &ctx, Vec::new());
    let bar = app.loop_bar_rect.expect("a loop bar");
    let edge = core.params.playable_edge(FRAMES as u64);
    let last = edge - engine::PlayerConfig::default().crossfade as u64;
    let pixel = FRAMES as u64 / bar.width() as u64 + 1;
    let frames = FRAMES as u64;

    let under = loop_of_a_drag(&mut app, &ctx, point_at(bar, 0.125), point_at(bar, 0.25));
    let (start, end) = under.expect("a loop under the edge");
    assert!(
        start.abs_diff(frames / 8) <= pixel && end.abs_diff(frames / 4) <= pixel,
        "a loop under the edge keeps its ends: {start}..{end}"
    );

    let past = loop_of_a_drag(&mut app, &ctx, point_at(bar, 0.25), point_at(bar, 0.75));
    let (start, end) = past.expect("a loop to the edge");
    assert!(
        start.abs_diff(frames / 4) <= pixel,
        "the start stays: {start}"
    );
    assert_eq!(end, last, "the loop ends one crossfade before the edge");
}

/// Each stem lane of the song of a file draws its waveform to the playable
/// edge, then the band to the song's end.  The mix lane and the original
/// lane draw their whole waveforms, as in a kept song, also while the
/// spectrograms are on.
#[wasm_bindgen_test]
fn the_lanes_of_a_separating_file_draw_the_stems_to_the_edge_and_the_rest_whole() {
    let (mut app, core) = separating_app();
    let ctx = egui::Context::default();
    let edge = core.params.playable_edge(FRAMES as u64);
    let has_wave = app.growing_wave_of(1, edge, |wave| wave.is_some());
    assert!(has_wave, "a stem lane has the wave of the core");
    for spectrograms in [false, true] {
        app.show_spectrograms = spectrograms;
        let (wave, band) = lines_of(&mut app, &ctx);
        let pixels = app.lane_rects[1].width().max(1.0) as usize;
        let at_edge = (edge as usize * pixels).div_ceil(FRAMES);
        assert!(at_edge > 100 && at_edge < pixels, "{at_edge} of {pixels}");
        assert_eq!(
            wave[1..7],
            [at_edge; 6],
            "each stem draws to the playable edge (spectrograms {spectrograms})"
        );
        assert!(
            band[1..7].iter().all(|&lines| lines > 10),
            "each stem has its band: {band:?}"
        );
        assert_eq!(
            (wave[0], wave[7]),
            (pixels, pixels),
            "the mix lane and the original lane draw whole (spectrograms {spectrograms})"
        );
        assert_eq!((band[0], band[7]), (0, 0), "no band on a whole lane");
    }
}

/// The frames of the first `stored` of a job of [`job_with_stems`]: more
/// than one block of the reader, and less than two.
const LIVE_STORED: usize = 40_000;
/// The playable edge after that `stored`: one block.
const LIVE_EDGE: u64 = engine::source::BLOCK_FRAMES;

/// The kind of the source song of a job, as the page can hold it.
#[derive(Clone, Copy, Debug)]
enum Source {
    /// One lane in memory: it is the "original".
    OneInMemory,
    /// One stored lane: it is the "original".
    OneStored,
    /// Two lanes in memory: the "original" is their mix.
    TwoInMemory,
    /// Two stored lanes with no mix overview: the song has no "original".
    TwoStoredNoMix,
}

/// A lane of the tone of the stored song, with the name `name`.
fn tone_stem(name: &str) -> Stem {
    Stem {
        name: name.into(),
        left: sep::tone(sep::FRAMES).into(),
        right: sep::tone(sep::FRAMES).into(),
    }
}

/// An app that shows a song of `source` of [`sep::FRAMES`] frames with a
/// session.  Its job runs on the storage path, with the `.part` file of
/// each stem written.  The worker gave one `stored` of [`LIVE_STORED`]
/// frames, with no egui frame.  Gives the session too.
async fn job_with_stems(source: Source) -> (StemApp, String) {
    let (mut app, id) = match source {
        Source::OneInMemory | Source::TwoInMemory | Source::TwoStoredNoMix => {
            let (app, _posts, id) = sep::app_with_a_stored_song().await;
            (app, id)
        }
        Source::OneStored => {
            let (app, id, _worker, _requests) = sep::app_with_a_stored_lane().await;
            (app, id)
        }
    };
    let song = Song {
        sample_rate: 44_100,
        frames: sep::FRAMES,
        stems: vec![tone_stem("acme"), tone_stem("lloyd")],
    };
    match source {
        Source::OneInMemory | Source::OneStored => {}
        Source::TwoInMemory => {
            app.open_memory_song(song);
            app.session = Some(id.clone());
        }
        Source::TwoStoredNoMix => {
            let bytes: Vec<u8> = sep::tone(sep::FRAMES)
                .iter()
                .flat_map(|v| [v.to_le_bytes(), v.to_le_bytes()])
                .flatten()
                .collect();
            let mut files = Vec::new();
            for k in 0..2 {
                let path = format!("sessions/{id}/decoded/{k}.f32");
                crate::store::test_write(&path, &bytes)
                    .await
                    .expect("planted");
                files.push(Some(crate::store_meta::LaneFile::f32(path, sep::FRAMES)));
            }
            let store = app.lane_store.clone().expect("a lane store");
            app.open_song(Shown::with_files(song, files, &store));
            app.session = Some(id.clone());
        }
    }
    sep::plant_parts(&id, &sep::NAMES).await;
    sep::press_separate(&mut app).await;
    assert_eq!(
        app.separating.as_ref().map(|job| job.stage),
        Some(crate::JobStage::Storage),
        "{source:?}: the job runs on the storage path"
    );
    sep::deliver_stored_with(&app, LIVE_STORED, sep::preview_peaks(0, LIVE_STORED / 256));
    (app, id)
}

/// One frame of the page's work on the separation worker and the inbox.
fn frame(app: &mut StemApp) {
    let ctx = egui::Context::default();
    app.poll_separator(&ctx);
    app.apply_inbox(&ctx);
}

/// Runs one frame of `app`, in which the check of the open opens the live
/// song of the job.  Gives the core that the job had before the frame.
fn open(app: &mut StemApp) -> Option<Rc<StemGrowth>> {
    let core = app.job_core().cloned()?;
    frame(app);
    Some(core)
}

/// The names of the lanes of the live song of a file with an "original".
fn live_names() -> Vec<String> {
    let names = sep::NAMES.iter().chain(["original"].iter());
    names.map(|name| name.to_string()).collect()
}

/// Whether the growing state of `app` is that of a file with the core
/// `core`.
fn grows_with(app: &StemApp, core: Option<&Rc<StemGrowth>>) -> bool {
    match (&app.growing, core) {
        (Some(LiveSong::File { core: live, .. }), Some(core)) => Rc::ptr_eq(live, core),
        _ => false,
    }
}

/// Waits until the reader of `app` holds the block `block`, at most 5 s.
async fn until_held(app: &StemApp, block: u64) -> bool {
    for _ in 0..500 {
        let held = app.playback.as_ref();
        if held.is_some_and(|playback| playback.ahead.holds(block)) {
            return true;
        }
        sep::sleep(10).await;
    }
    false
}

/// The 256 frames from the frame `at` of each stored lane of `app`, as its
/// reader holds them.
fn frames_at(app: &StemApp, at: u64) -> Vec<(Vec<f32>, Vec<f32>)> {
    let Some(playback) = &app.playback else {
        return Vec::new();
    };
    let sources = std::sync::Arc::clone(&playback.ahead).sources();
    let read = |source: &std::sync::Arc<dyn engine::source::StemSource>| {
        let (mut left, mut right) = (vec![9.0; 256], vec![9.0; 256]);
        source.read(at, &mut left, &mut right);
        (left, right)
    };
    sources.iter().map(read).collect()
}

/// M4 of `plans/completed/play-while-stemming-files.md` (D4): the open shows
/// the 6 stems as live lanes, then the "original", muted.  The ready count
/// is the stored frames.  The reader holds the first block of each stem,
/// with the bytes of its `.part` file.  The core moves out of the job, so
/// no preview lane draws.  The job goes on.
#[wasm_bindgen_test]
async fn the_open_shows_the_stems_as_live_lanes_that_the_reader_reads() {
    let (mut app, id) = job_with_stems(Source::OneInMemory).await;
    let before = (sep::song_names(&app), sep::preview_rows(&mut app));
    let core = open(&mut app);
    let names = sep::song_names(&app);
    let grows = (grows_with(&app, core.as_ref()), app.grows());
    let job = (app.separating.is_some(), app.job_core().is_some());
    let previews = sep::preview_rows(&mut app);
    let ready = core.as_ref().map(|core| core.params.ready());
    let same_controls = match (&app.params, &core) {
        (Some(params), Some(core)) => std::sync::Arc::ptr_eq(params, &core.params),
        _ => false,
    };
    let muted: Vec<bool> = match &core {
        Some(core) => (0..7).map(|lane| core.params.is_muted(lane)).collect(),
        None => Vec::new(),
    };
    let held = until_held(&app, 0).await;
    let read = frames_at(&app, 0);
    let paths = core.as_ref().map(|core| core.growth.paths());
    sep::finish(app, &id).await;
    assert_eq!(before, (vec!["acme".to_string()], 6), "the control");
    assert_eq!(names, live_names(), "the stems, then the original");
    assert_eq!(grows, (true, listen::Grows::File), "the live state");
    assert_eq!(job, (true, false), "the job goes on, with no core");
    assert_eq!(previews, 0, "no preview lane");
    assert_eq!(ready, Some(LIVE_STORED as u64), "the ready count");
    assert!(same_controls, "the player has the controls of the core");
    assert_eq!(
        muted,
        [false, false, false, false, false, false, true],
        "only the original is muted"
    );
    assert!(held, "the reader holds the first block");
    assert_eq!(read.len(), 6, "the 6 stems play from browser storage");
    for (k, (left, right)) in read.iter().enumerate() {
        let want = sep::as_16_bits(&sep::stem_wave(k)[..256]);
        let negated: Vec<f32> = want.iter().map(|v| -v).collect();
        assert!(
            *left == want,
            "{}: the bytes of its part file",
            sep::NAMES[k]
        );
        assert!(*right == negated, "{}: the right channel", sep::NAMES[k]);
    }
    let folder = format!("sessions/{id}/stems");
    let parts: Vec<String> = sep::NAMES
        .iter()
        .map(|name| format!("{folder}/{name}.wav.part"))
        .collect();
    assert_eq!(paths, Some(parts), "the reader has the path of each part");
}

/// D2 and D4: the open keeps the play state, the tempo and a loop region,
/// clamped.  A playhead under the playable edge stays.  One past it goes
/// to 0:00.  A loop wholly past the edge is off.
#[wasm_bindgen_test]
async fn the_open_keeps_the_play_state_the_tempo_and_a_clamped_loop() {
    let last = LIVE_EDGE - engine::PlayerConfig::default().crossfade as u64;
    let cases: [(u64, bool, (u64, u64), Controls); 3] = [
        (
            20_000,
            true,
            (1_000, 60_000),
            (Some(20_000), true, Some((1_000, last))),
        ),
        (
            50_000,
            false,
            (1_000, 60_000),
            (Some(0), false, Some((1_000, last))),
        ),
        (LIVE_EDGE, true, (40_000, 60_000), (Some(0), true, None)),
    ];
    for (head, playing, (start, end), want) in cases {
        let (mut app, id) = job_with_stems(Source::OneInMemory).await;
        app.tempo_pct = 120.0;
        let params = app.params.clone().expect("params");
        params.request_seek(head);
        params.take_seek();
        params.playing.store(playing, Relaxed);
        params.set_loop(start, end);
        let core = open(&mut app);
        let controls = core.as_ref().map(|core| &core.params);
        let got = controls.map(|params| {
            let playing = params.playing.load(Relaxed);
            (params.take_seek(), playing, params.loop_region())
        });
        let tempo = controls.map(|params| params.tempo());
        let edge = controls.map(|params| params.playable_edge(sep::FRAMES as u64));
        sep::finish(app, &id).await;
        assert_eq!(edge, Some(LIVE_EDGE), "the control: one block is playable");
        assert_eq!(got, Some(want), "a playhead at {head}, playing {playing}");
        assert_eq!(tempo, Some(1.2), "the tempo stays");
    }
}

/// D4: the status of a live song starts with the head of a file.  The note
/// of a song with no "original" follows it.
#[wasm_bindgen_test]
async fn the_status_of_a_live_song_starts_with_the_head_of_a_file() {
    let mut texts = Vec::new();
    for source in [Source::OneInMemory, Source::TwoStoredNoMix] {
        let (mut app, id) = job_with_stems(source).await;
        open(&mut app);
        texts.push(app.status.clone());
        sep::finish(app, &id).await;
    }
    assert_eq!(texts[0], "Separating; the stems play as they are made");
    assert_eq!(
        texts[1],
        format!(
            "Separating; the stems play as they are made  {}",
            crate::NO_ORIGINAL
        )
    );
}

/// D4: the lane count of the live song is that of the core of its job, for
/// each kind of source.  So the open needs no check of the count.
#[wasm_bindgen_test]
async fn the_live_song_has_the_lane_count_of_its_core_for_each_source() {
    let sources = [
        (Source::OneInMemory, 7),
        (Source::OneStored, 7),
        (Source::TwoInMemory, 7),
        (Source::TwoStoredNoMix, 6),
    ];
    for (source, lanes) in sources {
        let (mut app, id) = job_with_stems(source).await;
        let of_core = app.job_core().map(|core| core.params.stems.len());
        let core = open(&mut app);
        let shown = (grows_with(&app, core.as_ref()), sep::song_names(&app).len());
        sep::finish(app, &id).await;
        assert_eq!(of_core, Some(lanes), "{source:?}: the core of the job");
        assert_eq!(shown, (true, lanes), "{source:?}: the live song");
    }
}

/// D3: a change of the song drops the live state.  The song that opens has
/// no live lane.  The job goes on, and a late `done` keeps the stems.
#[wasm_bindgen_test]
async fn a_new_song_drops_the_live_state_and_done_keeps_the_stems() {
    let (mut app, id) = job_with_stems(Source::OneInMemory).await;
    let core = open(&mut app);
    let live = grows_with(&app, core.as_ref());
    app.open_memory_song(Song {
        sample_rate: 44_100,
        frames: sep::FRAMES,
        stems: vec![tone_stem("beachape")],
    });
    app.session = None;
    frame(&mut app);
    let after = (app.grows(), sep::song_names(&app), app.separating.is_some());
    let previews = sep::preview_rows(&mut app);
    sep::deliver_stored_and_done(&mut app);
    sep::settle(&mut app).await;
    let kept = sep::stem_lines(&id).await;
    let end = (app.grows(), sep::song_names(&app), app.status.clone());
    sep::finish(app, &id).await;
    assert!(live, "the control: the live song was open");
    assert_eq!(
        after,
        (listen::Grows::No, vec!["beachape".to_string()], true),
        "the new song does not grow, and the job goes on"
    );
    assert_eq!(previews, 0, "no preview lane");
    assert_eq!(kept, sep::NAMES, "the stems are kept at done");
    assert_eq!(
        (end.0, end.1),
        (listen::Grows::No, vec!["beachape".to_string()])
    );
    assert!(end.2.contains("kept them in this browser"), "{}", end.2);
}

/// Plays `app` through its silent output, 20 ms at a time, until `done`
/// holds, at most 10 s.  The reader fills its blocks between the steps.
async fn play_until(app: &mut StemApp, done: impl Fn(&StemApp) -> bool) -> bool {
    for _ in 0..1_000 {
        if done(app) {
            return true;
        }
        app.pump_silent(0.02);
        sep::sleep(10).await;
    }
    false
}

/// D8: the status row of a live song shows from the open to the drop of
/// the live state, with the time of the playable edge.  The player plays
/// into the edge, and holds with its playhead under it.  The row then says
/// that the player waits.  After the next `stored`, the player plays on,
/// and the row has only its first sentence.
#[wasm_bindgen_test]
async fn the_player_holds_at_the_edge_and_the_row_says_so_then_plays_on() {
    let file =
        |edge: u64, waits: bool| Some(listen::LiveRow::File(listen::FileRow { edge, waits }));
    let (mut app, id) = job_with_stems(Source::OneInMemory).await;
    let before = app.live_row();
    let core = open(&mut app).expect("the core of the job");
    let params = std::sync::Arc::clone(&core.params);
    let at_open = app.live_row();
    let first_block = until_held(&app, 0).await;
    params.playing.store(true, Relaxed);
    // The playhead stays in place while the player holds.
    let mut steps_in_place = 0;
    let mut last = u64::MAX;
    for _ in 0..1_000 {
        app.pump_silent(0.02);
        sep::sleep(10).await;
        let head = params.playhead();
        steps_in_place = if head == last { steps_in_place + 1 } else { 0 };
        last = head;
        if steps_in_place == 5 {
            break;
        }
    }
    let holds = steps_in_place == 5;
    let held_before = params.held_frames.load(Relaxed);
    app.pump_silent(0.02);
    let held_rose = params.held_frames.load(Relaxed) > held_before;
    let (head, still_playing) = (params.playhead(), params.playing.load(Relaxed));
    let at_hold = app.live_row();
    let line_at_hold = at_hold.as_ref().map(listen::LiveRow::line);
    let more = 2 * LIVE_EDGE as usize + 1_000;
    sep::deliver_stored_with(
        &app,
        more,
        sep::preview_peaks(LIVE_STORED / 256, more / 256),
    );
    let after_stored = app.live_row();
    let line_after = after_stored.as_ref().map(listen::LiveRow::line);
    let plays_on = play_until(&mut app, |app| {
        app.params.as_ref().expect("params").playhead() > LIVE_EDGE
    })
    .await;
    app.open_memory_song(Song {
        sample_rate: 44_100,
        frames: sep::FRAMES,
        stems: vec![tone_stem("beachape")],
    });
    let after_drop = app.live_row();
    sep::finish(app, &id).await;

    // Review round 1 of M4, finding 1-2: a player that loops just under
    // the edge does not hold, and the row has no sentence.
    let (mut app, id) = job_with_stems(Source::OneInMemory).await;
    let core = open(&mut app).expect("the core of the job");
    let params = std::sync::Arc::clone(&core.params);
    let crossfade = engine::PlayerConfig::default().crossfade as u64;
    let looping = (LIVE_EDGE - 8_000, LIVE_EDGE - crossfade);
    let loop_block = until_held(&app, 0).await;
    params.set_loop(looping.0, looping.1);
    params.request_seek(looping.0);
    params.playing.store(true, Relaxed);
    // The first steps take the seek.
    for _ in 0..10 {
        app.pump_silent(0.02);
        sep::sleep(10).await;
    }
    let held_before = params.held_frames.load(Relaxed);
    let (mut rows, mut heads) = (Vec::new(), Vec::new());
    for _ in 0..100 {
        app.pump_silent(0.02);
        sep::sleep(10).await;
        rows.push(app.live_row());
        heads.push(params.playhead());
    }
    let held_in_the_loop = params.held_frames.load(Relaxed) - held_before;
    sep::finish(app, &id).await;

    assert_eq!(before, None, "no row before the open");
    assert_eq!(at_open, file(LIVE_EDGE, false), "the row at the open");
    assert!(first_block, "the control: the reader holds the first block");
    assert!(holds, "the playhead stays in place");
    assert!(held_rose, "the player holds: `held_frames` rose");
    assert!(still_playing, "a hold keeps the play state");
    assert!(
        head < LIVE_EDGE && head + 13_230 >= LIVE_EDGE,
        "the playhead holds under the edge, within the bound: {head}"
    );
    assert_eq!(at_hold, file(LIVE_EDGE, true), "the row at the hold");
    assert_eq!(
        line_at_hold.as_deref(),
        Some("Stems ready to 0:00.  Waiting for the next stems.")
    );
    assert_eq!(after_stored, file(2 * LIVE_EDGE, false), "after the stored");
    assert_eq!(line_after.as_deref(), Some("Stems ready to 0:01."));
    assert!(plays_on, "the player plays on past the old edge");
    assert_eq!(after_drop, None, "no row after the drop of the live state");
    assert!(loop_block, "the control: the reader holds the first block");
    assert!(
        heads
            .iter()
            .all(|head| (looping.0..looping.1).contains(head)),
        "the control: the player loops under the edge: {heads:?}"
    );
    assert!(
        heads.windows(2).any(|pair| pair[1] < pair[0]),
        "the control: the loop wraps: {heads:?}"
    );
    assert_eq!(held_in_the_loop, 0, "the player does not hold in the loop");
    assert!(
        rows.iter().all(|row| *row == file(LIVE_EDGE, false)),
        "the row of a player that loops under the edge has no sentence"
    );
}

/// D4, a pin: mute, solo and the master of the page reach the controls of
/// the core, which the player of the live song reads.
#[wasm_bindgen_test]
async fn mute_solo_and_the_master_reach_the_controls_of_the_core() {
    let (mut app, id) = job_with_stems(Source::OneInMemory).await;
    let core = open(&mut app).expect("the core of the job");
    let page = app.params.clone().expect("params");
    page.set_muted(0, true);
    page.set_soloed(1, true);
    page.master.set(0.5);
    let of_core = (
        core.params.is_muted(0),
        core.params.is_soloed(1),
        core.params.master.get(),
    );
    sep::finish(app, &id).await;
    assert_eq!(of_core, (true, true, 0.5));
}

/// The seek that waits, the play state and the loop of a player.
type Controls = (Option<u64>, bool, Option<(u64, u64)>);

/// The state of the player of a live song in the tests of its ends: the
/// playhead at frame 10,000, the song playing, and a loop under the edge.
const LIVE_STATE: Controls = (Some(10_000), true, Some((2_000, 20_000)));

/// Gives the player of the live song of `core` the state [`LIVE_STATE`].
fn set_live_state(core: &StemGrowth) {
    core.params.request_seek(10_000);
    core.params.take_seek();
    core.params.playing.store(true, Relaxed);
    core.params.set_loop(2_000, 20_000);
}

/// An app whose live song is open, with the state [`LIVE_STATE`].
async fn live_app(source: Source) -> (StemApp, String, Rc<StemGrowth>) {
    let (mut app, id) = job_with_stems(source).await;
    let core = open(&mut app).expect("the core of the job");
    set_live_state(&core);
    (app, id, core)
}

/// The left and the right samples of the "original" lane of the shown
/// song of `app`.
fn original_samples(app: &StemApp) -> Option<(engine::Samples, engine::Samples)> {
    let song = app.song.as_ref()?;
    let lane = song.lanes.iter().find(|lane| lane.name == "original")?;
    match &lane.audio {
        crate::lanes::LaneAudio::Memory { left, right } => Some((left.clone(), right.clone())),
        crate::lanes::LaneAudio::Stored { .. } => None,
    }
}

/// D6 of M4: at `done` with the live song open, the stems move with the
/// reader paused for each move.  The live song stays until the stems are
/// in place, and its reader has the new path of each stem.  Then the
/// separated song shows on the player of the live song (M5), and the song
/// grows no more.
#[wasm_bindgen_test]
async fn done_moves_the_stems_with_the_reader_paused_and_keeps_the_player_state() {
    let (mut app, id, core) = live_app(Source::OneInMemory).await;
    let probe = {
        let core = Rc::clone(&core);
        Closure::<dyn FnMut() -> bool>::new(move || core.growth.reads_held())
    };
    sf_spy_moves(probe.as_ref().unchecked_ref(), &js_sys::Array::new());
    sep::deliver_stored_and_done(&mut app);
    let at_done = (
        grows_with(&app, Some(&core)),
        app.reading_stems,
        sep::song_names(&app) == live_names(),
        sep::preview_rows(&mut app),
    );
    sep::settle(&mut app).await;
    let held_at_each_move: Vec<Option<bool>> = sf_moves_probed()
        .iter()
        .map(|held| held.as_bool())
        .collect();
    let paths = core.growth.paths();
    let resumed = !core.growth.reads_held();
    let after = (app.grows(), sep::song_names(&app));
    let same_player = has_the_player_of(&app, &core);
    let status = app.status.clone();
    sep::finish(app, &id).await;
    assert_eq!(
        at_done,
        (true, true, true, 0),
        "the live song stays while the stems move, with no preview lane"
    );
    assert_eq!(
        held_at_each_move,
        vec![Some(true); 6],
        "the reader pauses for each move"
    );
    assert!(resumed, "the reads resume");
    let folder = format!("sessions/{id}/stems");
    let wavs: Vec<String> = sep::NAMES
        .iter()
        .map(|name| format!("{folder}/{name}.wav"))
        .collect();
    assert_eq!(paths, wavs, "the reader has the new path of each stem");
    assert_eq!(
        after,
        (listen::Grows::No, live_names()),
        "the separated song"
    );
    assert!(
        same_player,
        "the separated song has the player of the live song"
    );
    assert!(status.starts_with("Separated into 6 stems"), "{status}");
}

/// Spies on the moves of browser storage, and rejects the move of the
/// `.part` file of each stem of `stems`.  [`sf_moves_probed`] ends it.
/// The caller holds the probe of the spy until then.
fn reject_moves_of(stems: &[&str]) -> Closure<dyn FnMut() -> bool> {
    let no_probe = Closure::<dyn FnMut() -> bool>::new(|| false);
    let rejected: js_sys::Array = stems
        .iter()
        .map(|name| JsValue::from(format!("{name}.wav.part")))
        .collect();
    sf_spy_moves(no_probe.as_ref().unchecked_ref(), &rejected);
    no_probe
}

/// The columns of the mix lane of the stems of [`sep::plant_parts`] at the
/// gains `gains`, as `lane_columns` makes them.
fn mix_columns(gains: &[f32; 6]) -> Vec<(f32, f32)> {
    let lefts: Vec<Vec<f32>> = (0..6)
        .map(|k| sep::as_16_bits(&sep::stem_wave(k)))
        .collect();
    let rights: Vec<Vec<f32>> = lefts
        .iter()
        .map(|left| left.iter().map(|v| -v).collect())
        .collect();
    let sides = |lanes: &[Vec<f32>]| {
        let lanes: Vec<&[f32]> = lanes.iter().map(Vec::as_slice).collect();
        dsp::mix(&lanes, gains)
    };
    engine::overview::lane_columns(&sides(&lefts), &sides(&rights)).0
}

/// The gains of the recipe that the mix follower of `app` shows.
fn shown_gains(app: &StemApp) -> Option<Vec<f32>> {
    let follower = app.mix_follower.as_ref()?;
    follower.shown().map(|recipe| Vec::from(recipe.gains()))
}

/// Whether `app` has the controls of `core`: the player of the live song.
fn has_the_player_of(app: &StemApp, core: &StemGrowth) -> bool {
    let now = app.params.as_ref();
    now.is_some_and(|now| std::sync::Arc::ptr_eq(now, &core.params))
}

/// M5 of `plans/completed/play-while-stemming-files.md` (D4): after `done`,
/// the lanes of the separated song are on the player, the `SharedParams`
/// and the reader of the live song.  The song grows no more.  Mute, solo,
/// the tempo, the loop, the playhead and the play state stay, and the
/// "original" stays muted.  Each stem lane has the columns of its final
/// overview.  After a seek past the old edge, the reader fills a block
/// with the bytes of the `.wav` files.
#[wasm_bindgen_test]
async fn done_keeps_the_player_and_the_reader_of_the_live_song() {
    let (mut app, id, core) = live_app(Source::OneInMemory).await;
    let params = std::sync::Arc::clone(&core.params);
    params.set_tempo(1.2);
    params.set_muted(0, true);
    params.set_soloed(1, true);
    let reader = app
        .playback
        .as_ref()
        .map(|playback| std::sync::Arc::clone(&playback.ahead));
    sep::deliver_stored_and_done(&mut app);
    sep::settle(&mut app).await;
    let same_player = has_the_player_of(&app, &core);
    let same_reader = match (&app.playback, &reader) {
        (Some(playback), Some(reader)) => std::sync::Arc::ptr_eq(&playback.ahead, reader),
        _ => false,
    };
    let ended = (
        app.grows(),
        sep::song_names(&app),
        params.growing(),
        params.ready(),
    );
    let state = (
        params.take_seek(),
        params.playhead(),
        params.playing.load(Relaxed),
        params.loop_region(),
    );
    let controls = (
        params.tempo(),
        params.is_muted(0),
        params.is_soloed(1),
        params.is_muted(6),
    );
    let columns: Vec<Vec<(f32, f32)>> = app
        .lanes
        .iter()
        .skip(1)
        .take(6)
        .map(|lane| lane.columns.clone())
        .collect();
    // A seek past the old edge, with no loop in the way.
    let third_block = 2 * LIVE_EDGE;
    params.clear_loop();
    params.request_seek(third_block + 1_000);
    let held = play_until(&mut app, |app| {
        let playback = app.playback.as_ref();
        playback.is_some_and(|playback| playback.ahead.holds(2))
    })
    .await;
    let read = frames_at(&app, third_block);
    let paths = core.growth.paths();
    let failed_lanes = reader.as_ref().map(|reader| reader.failed_lanes());
    sep::finish(app, &id).await;
    assert!(same_player, "the SharedParams of before done");
    assert!(same_reader, "the reader of before done");
    assert_eq!(
        ended,
        (listen::Grows::No, live_names(), false, sep::FRAMES as u64),
        "the separated song shows, and the growth ended at the song's frames"
    );
    assert_eq!(
        state,
        (None, 10_000, true, Some((2_000, 20_000))),
        "no seek, and the playhead, the play state and the loop of before done"
    );
    assert_eq!(
        controls,
        (1.2, true, true, true),
        "the tempo, the mute and the solo of before done, and the original stays muted"
    );
    assert_eq!(columns.len(), 6, "the 6 stem lanes");
    for (k, got) in columns.iter().enumerate() {
        let left = sep::as_16_bits(&sep::stem_wave(k));
        let right: Vec<f32> = left.iter().map(|v| -v).collect();
        let (want, _) = engine::overview::lane_columns(&left, &right);
        assert!(
            *got == want,
            "{}: the columns of its final overview",
            sep::NAMES[k]
        );
    }
    assert!(held, "the reader holds the block past the old edge");
    let folder = format!("sessions/{id}/stems");
    let wavs: Vec<String> = sep::NAMES
        .iter()
        .map(|name| format!("{folder}/{name}.wav"))
        .collect();
    assert_eq!(paths, wavs, "the reader reads the wav file of each stem");
    assert_eq!(failed_lanes, Some(0), "no lane of the reader failed");
    assert_eq!(read.len(), 6, "the 6 stems play from browser storage");
    for (k, (left, right)) in read.iter().enumerate() {
        let at = third_block as usize;
        let want = sep::as_16_bits(&sep::stem_wave(k)[at..at + 256]);
        let negated: Vec<f32> = want.iter().map(|v| -v).collect();
        assert!(
            *left == want,
            "{}: the bytes of its wav file",
            sep::NAMES[k]
        );
        assert!(*right == negated, "{}: the right channel", sep::NAMES[k]);
    }
}

/// D3: the status of the end on the same player is "Separated into 6 stems
/// in S s.", then the text of the song, then the notes.  A song with no
/// "original" has the note of that.
#[wasm_bindgen_test]
async fn the_status_of_the_end_on_the_same_player_names_the_stems_and_the_song() {
    let no_original = format!("  {}", crate::NO_ORIGINAL);
    for (source, notes) in [
        (Source::OneInMemory, ""),
        (Source::TwoStoredNoMix, no_original.as_str()),
    ] {
        let (mut app, id, core) = live_app(source).await;
        sep::deliver_stored_and_done(&mut app);
        sep::settle(&mut app).await;
        let same_player = has_the_player_of(&app, &core);
        let song = app.song.as_deref().map(crate::song_text);
        let status = app.status.clone();
        sep::finish(app, &id).await;
        assert!(same_player, "{source:?}: the control: the same player");
        let song = song.expect("a song");
        assert_eq!(
            status,
            format!("Separated into 6 stems in 2 s.  {song}{notes}"),
            "{source:?}"
        );
    }
}

/// D3: a stem that is muted before `done` stays muted on the same player.
/// The mix lane of the separated song first shows the mix of the sources,
/// from the mix overview.  The follower starts with that recipe, so it
/// then makes the mix as heard, with no piano.
#[wasm_bindgen_test]
async fn the_mix_lane_follows_a_mute_of_before_done() {
    let (mut app, id, core) = live_app(Source::OneInMemory).await;
    core.params.set_muted(5, true);
    sep::deliver_stored_and_done(&mut app);
    sep::settle(&mut app).await;
    let ended = (app.grows(), sep::song_names(&app));
    let shown_first = shown_gains(&app);
    let columns_first = app.lanes[0].columns.clone();
    crate::playback_tests::follow_to_the_end(&mut app).await;
    let shown = shown_gains(&app);
    let columns = app.lanes[0].columns.clone();
    sep::finish(app, &id).await;
    assert_eq!(
        ended,
        (listen::Grows::No, live_names()),
        "the control: the separated song shows"
    );
    assert!(
        columns_first == mix_columns(&[1.0; 6]),
        "the control: the mix lane first shows the mix of the 6 stems"
    );
    assert_eq!(
        shown_first,
        Some(vec![1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0]),
        "the follower starts with the mix of the sources"
    );
    assert_eq!(
        shown,
        Some(vec![1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0]),
        "the follower shows the mix as heard"
    );
    assert!(
        columns == mix_columns(&[1.0, 1.0, 1.0, 1.0, 1.0, 0.0]),
        "the mix lane has the columns of the mix as heard"
    );
}

/// D4, a pin: a move that failed leaves the `.part` file of its stem.  The
/// song is within the memory limit, so that stem comes in memory.  The
/// separated song then opens with `load_song`, and takes the play state,
/// the playhead and the loop of the live player.
#[wasm_bindgen_test]
async fn a_failed_move_opens_the_separated_song_with_a_new_player() {
    let (mut app, id, core) = live_app(Source::OneInMemory).await;
    let _probe = reject_moves_of(&["piano"]);
    sep::deliver_stored_and_done(&mut app);
    sep::settle(&mut app).await;
    let moves = sf_moves_probed().length();
    let ended = (app.grows(), sep::song_names(&app));
    let in_memory: Vec<bool> = match &app.song {
        Some(song) => song
            .lanes
            .iter()
            .map(|lane| lane.audio.samples().is_some())
            .collect(),
        None => Vec::new(),
    };
    let same_player = has_the_player_of(&app, &core);
    let state = crate::tests::player_state(&app);
    let status = app.status.clone();
    let part = format!("sessions/{id}/stems/piano.wav.part");
    let part_stays = crate::store::test_read(&part).await.is_some();
    sep::finish(app, &id).await;
    assert_eq!(moves, 6, "the control: the page tried each move");
    assert!(part_stays, "the control: the part file of the piano stays");
    assert_eq!(
        ended,
        (listen::Grows::No, live_names()),
        "the separated song shows"
    );
    assert_eq!(
        in_memory,
        [false, false, false, false, false, true, true],
        "the piano comes in memory, beside the original"
    );
    assert!(!same_player, "the song has a new player");
    assert_eq!(state, LIVE_STATE, "the state of the live player is carried");
    assert!(
        status.contains("Stems not kept in browser storage"),
        "{status}"
    );
}

/// D3: with no mix overview of the separated song, the mix lane starts
/// empty on the same player, and the follower makes it.  The decode worker
/// makes no overviews, and the read of the page fails: the file of the
/// bass is away for that time.
#[wasm_bindgen_test]
async fn the_follower_makes_the_mix_lane_when_the_kept_song_has_no_mix_overview() {
    use stem_protocol::decode::DecodeReply;
    let (mut app, id) = job_with_stems(Source::OneInMemory).await;
    let fake = crate::decode_tests::Fake::new();
    app.decoder = fake.client.clone();
    let core = open(&mut app).expect("the core of the job");
    sep::deliver_stored_and_done(&mut app);
    for _ in 0..250 {
        if fake.posts.length() > 0 {
            break;
        }
        sep::sleep(20).await;
    }
    let asked = fake.posts.length();
    let folder = format!("sessions/{id}/stems");
    let away = crate::store::test_move(&folder, "bass.wav", "bass.away").await;
    fake.reply(DecodeReply::Unstored {
        text: "no overviews".into(),
    });
    for _ in 0..250 {
        if app.pending.borrow().stored.is_some() {
            break;
        }
        sep::sleep(20).await;
    }
    let back = crate::store::test_move(&folder, "bass.away", "bass.wav").await;
    app.apply_inbox(&egui::Context::default());
    let same_player = has_the_player_of(&app, &core);
    let ended = (app.grows(), sep::song_names(&app));
    let no_overview = app.song.as_ref().map(|song| song.mix_overview.is_none());
    let first = (shown_gains(&app), app.lanes[0].columns.len());
    crate::playback_tests::follow_to_the_end(&mut app).await;
    let shown = shown_gains(&app);
    let columns = app.lanes[0].columns.clone();
    sep::finish(app, &id).await;
    assert_eq!(asked, 1, "the control: the page asked for the overviews");
    assert!(away && back, "the control: the file of the bass moved");
    assert_eq!(
        ended,
        (listen::Grows::No, live_names()),
        "the control: the separated song shows"
    );
    assert!(same_player, "the control: the same player");
    assert_eq!(no_overview, Some(true), "the control: no mix overview");
    assert_eq!(first, (None, 0), "the mix lane starts empty and unshown");
    assert_eq!(
        shown,
        Some(vec![1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0]),
        "the follower shows the mix as heard"
    );
    assert!(
        columns == mix_columns(&[1.0; 6]),
        "the follower made the mix lane"
    );
}

/// D7: an `error`, `unstored`, the worker's `onerror` and a `done` with
/// fewer frames than the song each pause the live player at once, with no
/// frame.  After one frame, the song of
/// before shows, paused, at the playhead and with the loop of the live
/// song, and with the failure text.  The song grows no more.  After
/// `unstored`, the song goes again on the memory path, with preview lanes.
#[wasm_bindgen_test]
async fn each_failure_of_the_job_shows_the_song_of_before_paused() {
    /// A failure of the job, by its name, with the status after one frame
    /// and the preview lanes that then draw.
    type Failure = (&'static str, fn(&StemApp), &'static str, usize);
    let failures: [Failure; 4] = [
        (
            "an error",
            |app| {
                let (reply, _) = Reply::Error {
                    of: stem_protocol::kind::SEPARATE.into(),
                    text: "the GPU is lost".into(),
                    path: None,
                }
                .to_js();
                sep::deliver(
                    app.separator.as_ref().expect("a separator").worker(),
                    &reply,
                );
            },
            "Separation failed: the GPU is lost",
            0,
        ),
        (
            "unstored",
            // By hand, not `sep::deliver_unstored`, which also runs a
            // frame: the test reads the player before the frame.
            |app| {
                let (reply, _) = Reply::Unstored {
                    text: "QuotaExceededError: the disk is full".into(),
                }
                .to_js();
                sep::deliver(
                    app.separator.as_ref().expect("a separator").worker(),
                    &reply,
                );
            },
            "Separating in memory: browser storage failed (QuotaExceededError: the disk is full), so the stems will not be kept…",
            6,
        ),
        (
            "the worker's onerror",
            |app| {
                let sep = app.separator.as_ref().expect("a separator");
                let error = web_sys::Event::new("error").expect("an event");
                let _ = sep.onerror_for_test().call1(&JsValue::NULL, &error);
            },
            "The separation worker stopped (its script did not load).  Reload the page; if that does not help, press Reset…",
            0,
        ),
        (
            "a done with fewer frames than the song",
            |app| {
                let worker = app.separator.as_ref().expect("a separator").worker();
                let (stored, _) = Reply::Stored {
                    frames: 50_000,
                    len: sep::FRAMES,
                    stems: sep::NAMES.iter().map(|name| name.to_string()).collect(),
                    peaks: Peaks::Unusable(Peaks::NO_FIELD.into()),
                }
                .to_js();
                sep::deliver(worker, &stored);
                sep::deliver(worker, &Reply::Done { secs: 2.0 }.to_js().0);
            },
            "Separation failed: the separation ended with 50000 of 88200 frames stored",
            0,
        ),
    ];
    for (cause, fail, text, previews) in failures {
        let (mut app, id, core) = live_app(Source::OneInMemory).await;
        fail(&app);
        let at_once = (
            core.failed(),
            core.params.playing.load(Relaxed),
            grows_with(&app, Some(&core)),
        );
        frame(&mut app);
        let after = (app.grows(), sep::song_names(&app));
        let state = crate::tests::player_state(&app);
        let status = app.status.clone();
        let stage = app.separating.as_ref().map(|job| job.stage);
        let preview = crate::tests::preview_in(app.stem_graphs()).is_some();
        let rows = sep::preview_rows(&mut app);
        sep::finish(app, &id).await;
        assert_eq!(
            at_once,
            (true, false, true),
            "{cause}: the live player pauses with no frame"
        );
        assert_eq!(
            after,
            (listen::Grows::No, vec!["acme".to_string()]),
            "{cause}: the song of before shows"
        );
        assert_eq!(
            state,
            (Some(10_000), false, Some((2_000, 20_000))),
            "{cause}: paused, at the playhead and with the loop of the live song"
        );
        assert_eq!(status, text, "{cause}: the failure text");
        let retry = previews > 0;
        assert_eq!(
            (stage, preview, rows),
            (retry.then_some(crate::JobStage::Memory), retry, previews),
            "{cause}: the job and the preview lanes after the frame"
        );
    }
}

/// D7: a reset pauses the live player, and no restore runs, also after the
/// reset failed.  A dialog that only asks does not stop the restore.
#[wasm_bindgen_test]
async fn a_reset_pauses_the_live_song_and_no_restore_runs() {
    let (mut app, id, core) = live_app(Source::OneInMemory).await;
    app.prepare_reset();
    let at_once = (core.failed(), core.params.playing.load(Relaxed));
    frame(&mut app);
    let while_it_runs = (
        grows_with(&app, Some(&core)),
        sep::song_names(&app) == live_names(),
    );
    app.reset = crate::ResetStage::Failed(crate::reset::Reset::RefreshFiles, "refused".into());
    frame(&mut app);
    let after_it_failed = (
        grows_with(&app, Some(&core)),
        sep::song_names(&app) == live_names(),
    );
    sep::finish(app, &id).await;
    assert_eq!(at_once, (true, false), "the reset pauses the live player");
    assert_eq!(while_it_runs, (true, true), "no restore while a reset runs");
    assert_eq!(after_it_failed, (true, true), "no restore after it failed");

    let (mut app, id, core) = live_app(Source::OneInMemory).await;
    app.reset = crate::ResetStage::Asking;
    core.fail();
    frame(&mut app);
    let asking = (app.grows(), sep::song_names(&app));
    sep::finish(app, &id).await;
    assert_eq!(
        asking,
        (listen::Grows::No, vec!["acme".to_string()]),
        "a dialog that only asks does not stop the restore"
    );
}

/// D7, a pin: the reset's stop of the worker does not fail the core of a
/// capture, as before M4.  Its growing song stays.
#[wasm_bindgen_test]
fn a_reset_does_not_fail_the_core_of_a_capture() {
    let (mut app, _posts) = ready_app();
    let feed = app.begin_capture_separation(NAME, listen::Source::Tab);
    let link = app.capture_link().cloned().expect("a link");
    app.stop_separation();
    assert!(feed.is_some(), "the control: the capture separates");
    assert!(!link.core.failed(), "the core of the capture did not fail");
    assert_eq!(app.grows(), listen::Grows::Capture, "its song stays");
}

/// D7: `done` whose stems cannot be opened fails the core of the live
/// song, and requests a repaint, since the failure pauses the player.
/// After the next frame, the song of before shows, paused, with the text
/// of that failure.  It is paused also after a press of Play in the frame
/// of the failure.  The piano's file is short, and the song is too long
/// to read it into memory.
#[wasm_bindgen_test]
async fn done_with_stems_that_do_not_open_shows_the_song_of_before() {
    let (mut app, id) = job_with_stems(Source::OneInMemory).await;
    app.memory_limit = 44_100;
    let half = sep::tone(sep::FRAMES / 2);
    crate::store::test_write(
        &format!("sessions/{id}/stems/piano.wav.part"),
        &engine::wav::encode_pcm16(&half, &half, 44_100),
    )
    .await
    .expect("planted");
    let core = open(&mut app).expect("the core of the job");
    set_live_state(&core);
    sep::deliver_stored_and_done(&mut app);
    for _ in 0..250 {
        if app.pending.borrow().stored.is_some() {
            break;
        }
        sep::sleep(20).await;
    }
    let repaints = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let ctx = egui::Context::default();
    {
        let repaints = std::sync::Arc::clone(&repaints);
        ctx.set_request_repaint_callback(move |_| {
            repaints.fetch_add(1, Relaxed);
        });
    }
    app.apply_inbox(&ctx);
    let at_once = (
        core.failed(),
        core.params.playing.load(Relaxed),
        grows_with(&app, Some(&core)),
        repaints.load(Relaxed),
    );
    let text = app.status.clone();
    // A press of Play in the frame of the arm, after the failure paused
    // the player: the restore still shows the song paused.
    core.params.playing.store(true, Relaxed);
    frame(&mut app);
    let after = (app.grows(), sep::song_names(&app), app.status.clone());
    let state = crate::tests::player_state(&app);
    sep::finish(app, &id).await;
    assert!(
        text.starts_with("Separated, but could not open the stems: the stem piano is not complete"),
        "{text}"
    );
    assert_eq!(
        at_once,
        (true, false, true, 1),
        "the arm fails the core, and requests one repaint"
    );
    assert_eq!(
        after,
        (listen::Grows::No, vec!["acme".to_string()], text),
        "the song of before shows, with the text of the failure"
    );
    assert_eq!(
        state,
        (Some(10_000), false, Some((2_000, 20_000))),
        "paused, at the playhead and with the loop of the live song"
    );
}

/// D9 (MEM-1, MEM-4): for a source of several lanes in memory, the
/// "original" of the live song is one new mix.  After a restore, no lane
/// of the shown song is that mix, and the page holds it no more.  The
/// cause is `unstored`: the live song and its player leave before the page
/// makes the input of the memory path.
///
/// Review round 1 of M4, finding 1-1: the restore makes the mix lane of
/// the song of before from a new mix of its lanes.  The page drops the
/// live song, with its mix, before it makes those lanes.  So the two
/// mixes never live at once.  The probe reads the holders of each channel
/// of the mix of the live song at that point.
#[wasm_bindgen_test]
async fn a_restore_drops_the_mix_of_the_live_song() {
    let (mut app, id, core) = live_app(Source::TwoInMemory).await;
    let mix = Rc::new(original_samples(&app).expect("the mix of the live song"));
    let held_live = (mix.0.handles(), mix.1.handles());
    let at_the_lanes = Rc::new(std::cell::Cell::new(None));
    {
        let (mix, at_the_lanes) = (Rc::clone(&mix), Rc::clone(&at_the_lanes));
        crate::probe_lanes_for_test(Some(Box::new(move || {
            at_the_lanes.set(Some((mix.0.handles(), mix.1.handles())));
        })));
    }
    sep::deliver_unstored(&mut app, "QuotaExceededError: the disk is full");
    crate::probe_lanes_for_test(None);
    let names = sep::song_names(&app);
    let song = app.song.clone().expect("a song");
    let shared: Vec<bool> = song
        .lanes
        .iter()
        .map(|lane| match &lane.audio {
            crate::lanes::LaneAudio::Memory { left, right } => [left, right]
                .iter()
                .any(|side| side.shares(&mix.0) || side.shares(&mix.1)),
            crate::lanes::LaneAudio::Stored { .. } => false,
        })
        .collect();
    let stage = app.separating.as_ref().map(|job| job.stage);
    let held = (mix.0.handles(), mix.1.handles());
    sep::finish(app, &id).await;
    assert!(core.failed(), "the control: the job failed");
    assert!(
        held_live.0 > 1 && held_live.1 > 1,
        "the control: the live song held each channel of the mix: {held_live:?}"
    );
    assert_eq!(names, ["acme", "lloyd"], "the song of before shows");
    assert_eq!(
        at_the_lanes.get(),
        Some((1, 1)),
        "only the test holds the mix while the lanes of the song of before are made"
    );
    assert_eq!(
        shared,
        [false, false],
        "no lane is the mix of the live song"
    );
    assert_eq!(stage, Some(crate::JobStage::Memory), "the retry runs");
    assert_eq!(held, (1, 1), "only the test holds the mix of the live song");
}

/// D9 (MEM-1), a pin: for a source of several lanes in memory, the
/// "original" of the separated song shares the samples of the "original"
/// of the live song.  So the end makes no second mix.
#[wasm_bindgen_test]
async fn the_separated_song_shares_the_mix_of_the_live_song() {
    let (mut app, id, _core) = live_app(Source::TwoInMemory).await;
    let mix = original_samples(&app).expect("the mix of the live song");
    sep::deliver_stored_and_done(&mut app);
    sep::settle(&mut app).await;
    let after = (app.grows(), sep::song_names(&app));
    let original = original_samples(&app);
    let shared = original.map(|(left, right)| (left.shares(&mix.0), right.shares(&mix.1)));
    sep::finish(app, &id).await;
    assert_eq!(
        after,
        (listen::Grows::No, live_names()),
        "the separated song"
    );
    assert_eq!(
        shared,
        Some((true, true)),
        "each channel of the original of the separated song is the mix of the live song"
    );
}

/// M5 (D4, MEM-1), a pin: for a source of several lanes in memory, the end
/// on the same player makes no mix.  The mix lane has the columns of the
/// mix overview of the separated song, which is the mix of the 6 stems.
/// Each stem is a stored lane, so `make_lanes` has no sources in memory.
#[wasm_bindgen_test]
async fn the_end_on_the_same_player_makes_no_mix() {
    let (mut app, id, core) = live_app(Source::TwoInMemory).await;
    sep::deliver_stored_and_done(&mut app);
    sep::settle(&mut app).await;
    let same_player = has_the_player_of(&app, &core);
    let names = sep::song_names(&app);
    let overview = app.song.as_ref().and_then(|song| song.mix_overview.clone());
    let columns = app.lanes[0].columns.clone();
    sep::finish(app, &id).await;
    assert!(same_player, "the control: the same player");
    assert_eq!(names, live_names(), "the control: the separated song");
    let overview = overview.expect("the control: a mix overview");
    assert!(
        overview.columns == mix_columns(&[1.0; 6]),
        "the control: the mix overview is the mix of the 6 stems"
    );
    assert!(
        columns == overview.columns,
        "the mix lane has the columns of the mix overview"
    );
}

/// M5 (D2, MEM-1, MEM-4), a pin of the condition of the same player as a
/// guard of memory.  The source has several lanes in memory, and each of
/// the 6 moves fails.  The song is within the memory limit, so each stem
/// comes in memory, and `make_lanes` mixes them.  The end opens with
/// `load_song`, which drops the player and the reader of the live song
/// first.  So the live player does not hold the mix of the live song while
/// the new mix is made.  The probe counts the holders of each channel of
/// that mix: the live song, which `show_separated` holds, the separated
/// song, which shares it, and the test.
#[wasm_bindgen_test]
async fn an_end_with_each_stem_in_memory_drops_the_live_player_before_the_mix() {
    let (mut app, id, core) = live_app(Source::TwoInMemory).await;
    let mix = Rc::new(original_samples(&app).expect("the mix of the live song"));
    let held_live = (mix.0.handles(), mix.1.handles());
    let _probe = reject_moves_of(&sep::NAMES);
    sep::deliver_stored_and_done(&mut app);
    let at_the_lanes = Rc::new(std::cell::Cell::new(None));
    {
        let (mix, at_the_lanes) = (Rc::clone(&mix), Rc::clone(&at_the_lanes));
        crate::probe_lanes_for_test(Some(Box::new(move || {
            at_the_lanes.set(Some((mix.0.handles(), mix.1.handles())));
        })));
    }
    sep::settle(&mut app).await;
    crate::probe_lanes_for_test(None);
    let moves = sf_moves_probed().length();
    let ended = (app.grows(), sep::song_names(&app));
    let in_memory = app.song.as_ref().map(|song| {
        let mut lanes = song.lanes.iter();
        lanes.all(|lane| lane.audio.samples().is_some())
    });
    let same_player = has_the_player_of(&app, &core);
    let shared =
        original_samples(&app).map(|(left, right)| (left.shares(&mix.0), right.shares(&mix.1)));
    sep::finish(app, &id).await;
    assert_eq!(moves, 6, "the control: the page tried each move");
    assert_eq!(
        ended,
        (listen::Grows::No, live_names()),
        "the control: the separated song shows"
    );
    assert_eq!(in_memory, Some(true), "the control: each lane is in memory");
    assert_eq!(
        shared,
        Some((true, true)),
        "the control: the separated song shares the mix of the live song"
    );
    assert_eq!(
        (held_live, at_the_lanes.get()),
        (HELD_LIVE, Some(HELD_AT_THE_LANES)),
        "the holders of each channel of the mix, live and while the lanes are made"
    );
    assert!(!same_player, "the song has a new player");
}

/// The holders of each channel of the mix of the live song of a source of
/// several lanes in memory, while that song plays: the song, its player
/// and the test.
const HELD_LIVE: (usize, usize) = (3, 3);
/// The same while `make_lanes` makes the lanes of an end with a new
/// player: the live song, the separated song and the test.
const HELD_AT_THE_LANES: (usize, usize) = (3, 3);

/// D6, a pin: the end of a separation with no live song keeps only the
/// playhead, as before M4.  The `stored` and the `done` come in one frame,
/// so no live song opens.
#[wasm_bindgen_test]
async fn the_end_with_no_live_song_keeps_only_the_playhead() {
    let (mut app, _posts, id) = sep::app_with_a_stored_song().await;
    sep::plant_parts(&id, &sep::NAMES).await;
    sep::press_separate(&mut app).await;
    crate::tests::set_player_state(&app);
    sep::deliver_stored_and_done(&mut app);
    let live = app.growing_now();
    sep::settle(&mut app).await;
    let after = (app.grows(), sep::song_names(&app));
    let state = crate::tests::player_state(&app);
    sep::finish(app, &id).await;
    assert!(!live, "no live song opened");
    assert_eq!(
        after,
        (listen::Grows::No, live_names()),
        "the separated song"
    );
    assert_eq!(state, (Some(12_345), false, None), "only the playhead");
}

/// D5: the open waits for a save that runs, since an open ends a save.  It
/// comes in the frame after the save ends.
#[wasm_bindgen_test]
async fn the_open_waits_for_a_save_that_runs() {
    let (mut app, id) = job_with_stems(Source::OneInMemory).await;
    let core = app.job_core().cloned();
    app.start_save(None, crate::export::Format::Wav);
    let saving = app.saving.is_some();
    frame(&mut app);
    let while_it_saves = (app.grows(), app.saving.is_some(), app.job_core().is_some());
    frame(&mut app);
    let still = app.grows();
    app.saving = None;
    frame(&mut app);
    let after = (grows_with(&app, core.as_ref()), sep::song_names(&app));
    sep::finish(app, &id).await;
    assert!(saving, "the control: a save runs");
    assert_eq!(
        while_it_saves,
        (listen::Grows::No, true, true),
        "no open while the save runs, and the save goes on"
    );
    assert_eq!(still, listen::Grows::No, "nor in the next frame");
    assert_eq!(after, (true, live_names()), "the open after the save ended");
}

/// D5: a job of the memory path opens no live song, and shows preview
/// lanes.  Its stems come in `segment` replies.
#[wasm_bindgen_test]
async fn a_job_of_the_memory_path_opens_no_live_song() {
    let (mut app, _posts, id) = sep::app_with_a_stored_song().await;
    app.session = None;
    sep::press_separate(&mut app).await;
    let stage = app.separating.as_ref().map(|job| job.stage);
    let stems = sep::NAMES
        .iter()
        .map(|name| stem_protocol::SegmentStem {
            name: name.to_string(),
            left: js_sys::Float32Array::from(&[0.25f32; LIVE_STORED][..]),
            right: js_sys::Float32Array::from(&[0.25f32; LIVE_STORED][..]),
        })
        .collect();
    let (segment, _) = Reply::Segment {
        start: 0,
        len: sep::FRAMES,
        stems,
        peaks: Peaks::Columns(sep::preview_peaks(0, LIVE_STORED / 256)),
    }
    .to_js();
    sep::deliver(
        app.separator.as_ref().expect("a separator").worker(),
        &segment,
    );
    frame(&mut app);
    frame(&mut app);
    let after = (app.grows(), sep::song_names(&app));
    let preview = crate::tests::preview_in(app.stem_graphs()).is_some();
    let rows = sep::preview_rows(&mut app);
    sep::finish(app, &id).await;
    assert_eq!(stage, Some(crate::JobStage::Memory), "the control");
    assert_eq!(
        after,
        (listen::Grows::No, vec!["acme".to_string()]),
        "no live song"
    );
    assert_eq!((preview, rows), (true, 6), "the preview lanes of the job");
}

/// D5: the song of the job is the open song with no condition of its own.
/// An open of another song during the job, before the stems can play,
/// leaves that song with no live lane, and the stems are kept at `done`.
/// An open of the same session again shows no live lane, and the stems
/// show at `done`.
#[wasm_bindgen_test]
async fn a_song_opened_during_the_job_gets_no_live_lane() {
    let (mut app, id) = job_with_stems(Source::OneInMemory).await;
    app.open_memory_song(Song {
        sample_rate: 44_100,
        frames: sep::FRAMES,
        stems: vec![tone_stem("beachape")],
    });
    app.session = None;
    frame(&mut app);
    frame(&mut app);
    let other = (app.grows(), sep::song_names(&app), app.separating.is_some());
    let other_rows = sep::preview_rows(&mut app);
    sep::deliver_stored_and_done(&mut app);
    sep::settle(&mut app).await;
    let kept = sep::stem_lines(&id).await;
    let other_end = (sep::song_names(&app), app.status.clone());
    sep::finish(app, &id).await;
    assert_eq!(
        other,
        (listen::Grows::No, vec!["beachape".to_string()], true),
        "another song: no live lane, and the job goes on"
    );
    assert_eq!(other_rows, 0, "another song: no preview lane");
    assert_eq!(kept, sep::NAMES, "another song: the stems are kept at done");
    assert_eq!(other_end.0, ["beachape"], "another song still shows");
    assert!(
        other_end.1.contains("kept them in this browser"),
        "{}",
        other_end.1
    );

    let (mut app, id) = job_with_stems(Source::OneInMemory).await;
    let again = Shown::clone(app.song.as_ref().expect("a song"));
    app.open_song(again);
    frame(&mut app);
    frame(&mut app);
    let same = (app.grows(), sep::song_names(&app), app.separating.is_some());
    let same_rows = sep::preview_rows(&mut app);
    sep::deliver_stored_and_done(&mut app);
    sep::settle(&mut app).await;
    let same_end = (app.grows(), sep::song_names(&app));
    sep::finish(app, &id).await;
    assert_eq!(
        same,
        (listen::Grows::No, vec!["acme".to_string()], true),
        "the same session again: no live lane, and the job goes on"
    );
    assert_eq!(same_rows, 0, "the same session again: no preview lane");
    assert_eq!(
        same_end,
        (listen::Grows::No, live_names()),
        "the same session again: the stems show at done"
    );
}

/// D9 of M4 (MEM-4): the live song replaces the read-ahead buffer of the
/// song of before.  The old player and the old reader go before the new
/// buffer is made, so two buffers never live at once.  The end on the same
/// player keeps the buffer of the live song, and makes no other (M5).  A
/// restore replaces it.  The source is one stored lane, so the song of
/// before has a buffer too.
#[wasm_bindgen_test]
async fn the_live_song_holds_one_read_ahead_buffer_at_a_time() {
    use engine::readahead::ReadAhead;
    let (mut app, id) = job_with_stems(Source::OneStored).await;
    // The decode client of the page: the stems get their overviews.
    app.decoder = crate::decoder::DecodeClient::new(crate::decoder::LOADER);
    let before = app.playback.as_ref().map(|playback| playback.watch());
    // Other tests can leave a buffer alive: count from those alive now.
    let alive = ReadAhead::live();
    ReadAhead::take_high_water();
    let core = open(&mut app);
    let at_open = ReadAhead::take_high_water();
    let live = app.playback.as_ref().map(|playback| playback.watch());
    let opened = grows_with(&app, core.as_ref());
    let before_gone = before.is_some_and(|watch| watch.ahead.upgrade().is_none());
    sep::deliver_stored_and_done(&mut app);
    sep::settle(&mut app).await;
    let at_end = ReadAhead::take_high_water();
    let ended = (app.grows(), sep::song_names(&app), app.playback.is_some());
    let live_stays = live.is_some_and(|watch| watch.ahead.upgrade().is_some());
    sep::finish(app, &id).await;
    assert!(opened, "the control: the live song opened");
    assert_eq!(at_open, alive, "the open: one read-ahead buffer at a time");
    assert!(before_gone, "the buffer of the song of before is gone");
    assert_eq!(
        ended,
        (listen::Grows::No, live_names(), true),
        "the control: the separated song plays from browser storage"
    );
    assert_eq!(at_end, alive, "the end: one read-ahead buffer at a time");
    assert!(live_stays, "the end keeps the buffer of the live song");

    let (mut app, id, core) = live_app(Source::OneStored).await;
    let live = app.playback.as_ref().map(|playback| playback.watch());
    let alive = ReadAhead::live();
    ReadAhead::take_high_water();
    core.fail();
    frame(&mut app);
    let at_restore = ReadAhead::take_high_water();
    let restored = (app.grows(), sep::song_names(&app), app.playback.is_some());
    let live_gone = live.is_some_and(|watch| watch.ahead.upgrade().is_none());
    sep::finish(app, &id).await;
    assert_eq!(
        restored,
        (listen::Grows::No, vec!["acme".to_string()], true),
        "the control: the song of before plays from browser storage"
    );
    assert_eq!(at_restore, alive, "the restore: one buffer at a time");
    assert!(live_gone, "the buffer of the live song is gone");
}

/// Review round 1 of M4: an open that was in flight at the click of a
/// capture does not show its song while the capture grows.  A drop and
/// "Open song…" take a token, and "Listen…" does not wait for them.  The
/// click of the capture takes a new token, so the older open is stale.
/// The link of the capture stays, and its growing song still shows.
#[wasm_bindgen_test]
fn an_open_in_flight_at_the_click_of_a_capture_does_not_show() {
    let (mut app, _posts) = ready_app();
    // A drop starts an open: it takes a token.
    let token = app.next_open();
    let feed = app.begin_capture_separation(NAME, listen::Source::Tab);
    let link = app.capture_link().cloned();
    let status = app.status.clone();
    let song = Song {
        sample_rate: 44_100,
        frames: sep::FRAMES,
        stems: vec![tone_stem("acme")],
    };
    let opened = crate::Opened::in_memory(song, None, Some("acme".into()));
    app.pending.borrow_mut().put_song(token, Ok(opened));
    app.apply_inbox(&egui::Context::default());
    let same_link = match (&link, app.capture_link()) {
        (Some(before), Some(after)) => Rc::ptr_eq(before, after),
        _ => false,
    };
    assert!(feed.is_some(), "the control: the capture separates");
    assert!(same_link, "the link of the capture stays");
    assert_eq!(app.grows(), listen::Grows::Capture, "the song still grows");
    assert_eq!(
        sep::song_names(&app),
        super::growing::CAPTURE_LANES,
        "the growing song of the capture still shows"
    );
    assert_eq!(app.status, status, "the status is that of the capture");
    assert_eq!(app.song_name.as_deref(), Some(NAME), "the name too");
}

/// M5 (D2), a pin: an open of another session is not the end of the live
/// song of a file.  The song of that session has the lane names of the
/// live song, and each of its lanes is a stored lane.  The live state
/// drops, and the song opens with a new player.
#[wasm_bindgen_test]
async fn an_open_of_another_session_is_not_the_end_of_the_live_song() {
    let (mut app, id, core) = live_app(Source::OneInMemory).await;
    let other = "1792640000777";
    let store = app.lane_store.clone().expect("a lane store");
    let stems = live_names().iter().map(|name| tone_stem(name)).collect();
    let files = live_names()
        .iter()
        .map(|name| {
            let path = format!("sessions/{other}/decoded/{name}.f32");
            Some(crate::store_meta::LaneFile::f32(path, sep::FRAMES))
        })
        .collect();
    let song = Song {
        sample_rate: 44_100,
        frames: sep::FRAMES,
        stems,
    };
    let song = Shown::with_files(song, files, &store);
    let stored = song.lanes.iter().all(|lane| lane.audio.file().is_some());
    let serial = app.song_serial;
    let token = app.next_open();
    let opened = crate::Opened {
        song,
        session: Some(other.into()),
        ..crate::Opened::in_memory(
            Song {
                sample_rate: 44_100,
                frames: 0,
                stems: Vec::new(),
            },
            None,
            Some("beachape".into()),
        )
    };
    app.pending.borrow_mut().put_song(token, Ok(opened));
    app.apply_inbox(&egui::Context::default());
    let after = (app.grows(), sep::song_names(&app), app.session.clone());
    let new_player = match &app.params {
        Some(params) => !std::sync::Arc::ptr_eq(params, &core.params),
        None => false,
    };
    let opened_anew = app.song_serial != serial;
    // The open makes its session current in a task.
    sep::sleep(100).await;
    sep::finish(app, &id).await;
    crate::store::test_wipe().await;
    assert!(stored, "the control: each lane of the song is stored");
    assert_eq!(
        after,
        (listen::Grows::No, live_names(), Some(other.to_string())),
        "the song of the other session shows, and does not grow"
    );
    assert!(new_player, "the song has a new player");
    assert!(opened_anew, "the song opened as another song");
}

/// D5, a pin (review round 3 of M4, finding 3-2): the live song opens only
/// when its stems can play.  The job has its core from the post.  With no
/// `stored`, and with a `stored` under one block of the reader, the
/// playable edge is 0.  Then no live song opens: the job keeps its core,
/// and the preview lanes draw.  A `stored` past one block opens it.
#[wasm_bindgen_test]
async fn the_live_song_opens_only_when_its_stems_can_play() {
    let (mut app, _posts, id) = sep::app_with_a_stored_song().await;
    sep::plant_parts(&id, &sep::NAMES).await;
    sep::press_separate(&mut app).await;
    let stage = app.separating.as_ref().map(|job| job.stage);
    let mut seen = Vec::new();
    frame(&mut app);
    seen.push((
        app.grows(),
        app.job_core().is_some(),
        sep::preview_rows(&mut app),
    ));
    sep::deliver_stored_with(&app, 600, sep::preview_peaks(0, 2));
    frame(&mut app);
    seen.push((
        app.grows(),
        app.job_core().is_some(),
        sep::preview_rows(&mut app),
    ));
    let edge = app
        .job_core()
        .map(|core| core.params.playable_edge(u64::MAX));
    sep::deliver_stored_with(&app, LIVE_STORED, sep::preview_peaks(2, LIVE_STORED / 256));
    frame(&mut app);
    let opened = (
        app.grows(),
        sep::song_names(&app),
        sep::preview_rows(&mut app),
    );
    sep::finish(app, &id).await;
    assert_eq!(stage, Some(crate::JobStage::Storage), "the control");
    let waits = (listen::Grows::No, true, 6);
    assert_eq!(
        seen[0], waits,
        "before a stored: no live song, the core in the job, 6 preview lanes"
    );
    assert_eq!(seen[1], waits, "after a stored under one block: the same");
    assert_eq!(edge, Some(0), "the control: no block is playable yet");
    assert_eq!(
        opened,
        (listen::Grows::File, live_names(), 0),
        "a stored past one block opens the live song"
    );
}

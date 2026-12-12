//! Browser tests of the growing song of a file (M2 of
//! `plans/active/play-while-stemming-files.md`): its controls and its lanes
//! view.  No production code opens such a song before M3, so the test
//! opens it.

use super::growing::{stem_names, stem_peaks};
use super::separate::{NAME, STEMS, ready_app};
use crate::lanes::Shown;
use crate::listen::growing::{LiveSong, StemGrowth};
use crate::{StemApp, listen};
use eframe::egui;
use engine::{Song, Stem};
use std::rc::Rc;
use stem_protocol::Peaks;
use wasm_bindgen_test::*;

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

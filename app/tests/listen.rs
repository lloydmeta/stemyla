//! The source dialog of "Listen…" and the status row of a capture: what
//! they say, and what each button gives (M1 of listen-along).  Native
//! only: egui_kittest renders through wgpu.
#![cfg(not(target_arch = "wasm32"))]

use app::listen::{
    BACK_BUTTON, BEHIND_TEXT, Device, DialogOutcome, GO_LIVE_BUTTON, GrowingRow, INPUT_CHOICE,
    INPUT_OPTION, Listening, MAC_NO_SINK_TEXT, MAC_TEXT, MULTI_OUTPUT_TEXT, NO_LOOPBACK_TEXT,
    NO_SINK_TEXT, NO_TAB_AUDIO_BEFORE, NOT_LOOPBACK_TEXT, NOT_MUTED_TEXT, NOTICE, OUTPUT_CHOICE,
    Offer, PICK_OUTPUT_TEXT, PLAY_TITLE, Platform, Press, SAME_DEVICE_TEXT, SETUP_TITLE,
    SILENT_TEXT, START_BUTTON, STOP_BUTTON, Setup, SetupOutcome, TAB_OPTION, VOICE_PROCESSING_TEXT,
    WAITING_TEXT, WINDOWS_NO_SINK_TEXT, WINDOWS_TEXT, dialog, lane_span, paint_growing_lane, setup,
    status, unstored_text, view_frames, wave_pixels,
};
use app::listen::{Grows, LaneSpan, LaneWave, growing_lane_span};
use eframe::egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, SnapshotResults};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The lock that each snapshot test takes before it renders.
static RENDER: Mutex<()> = Mutex::new(());

/// Lets one snapshot test render through wgpu at a time.  Three parallel
/// renders in this process stopped CI on lavapipe with SIGSEGV (TD-110).
/// A test that failed while it held the lock does not stop the others.
fn one_render_at_a_time() -> MutexGuard<'static, ()> {
    RENDER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The size of the app's window in `ui.rs`.
const SIZE: [f32; 2] = [1100.0, 600.0];

/// The dialog's outcome after the last frame.
fn dialog_harness(offer: Offer) -> Harness<'static, DialogOutcome> {
    let mut h = Harness::builder()
        .with_size(SIZE)
        .with_pixels_per_point(1.0)
        .build_ui_state(
            move |ui, outcome: &mut DialogOutcome| {
                if *outcome == DialogOutcome::Open {
                    *outcome = dialog(ui.ctx(), offer);
                }
            },
            DialogOutcome::Open,
        );
    h.run();
    h
}

#[test]
fn the_dialog_shows_the_title_the_options_and_the_notice() {
    let h = dialog_harness(Offer::default());
    assert!(h.query_by_label("Listen along").is_some());
    assert!(h.query_by_label(TAB_OPTION).is_some());
    assert!(h.query_by_label(INPUT_OPTION).is_some());
    assert!(h.query_by_label(NOTICE).is_some());
    assert!(h.query_by_label(NO_TAB_AUDIO_BEFORE).is_none());
    assert_eq!(*h.state(), DialogOutcome::Open);
    // The tab option stays first.
    let tab = h.get_by_label(TAB_OPTION).rect();
    let input = h.get_by_label(INPUT_OPTION).rect();
    assert!(tab.max.y <= input.min.y, "{tab:?} before {input:?}");
}

/// M4: each option shows only when the browser has its route.
#[test]
fn the_dialog_shows_each_route_that_the_browser_has() {
    let tab_only = dialog_harness(Offer {
        input: false,
        ..Offer::default()
    });
    assert!(tab_only.query_by_label(TAB_OPTION).is_some());
    assert!(tab_only.query_by_label(INPUT_OPTION).is_none());
    let input_only = dialog_harness(Offer {
        tab: false,
        no_tab_audio_before: true,
        ..Offer::default()
    });
    assert!(input_only.query_by_label(TAB_OPTION).is_none());
    assert!(input_only.query_by_label(NO_TAB_AUDIO_BEFORE).is_none());
    assert!(input_only.query_by_label(INPUT_OPTION).is_some());
}

#[test]
fn the_dialog_says_when_the_last_pick_gave_no_sound() {
    let h = dialog_harness(Offer {
        no_tab_audio_before: true,
        ..Offer::default()
    });
    assert!(h.query_by_label(NO_TAB_AUDIO_BEFORE).is_some());
}

/// M4: "An input device" gives its outcome.
#[test]
fn an_input_device_gives_its_outcome() {
    let mut h = dialog_harness(Offer::default());
    h.get_by_label(INPUT_OPTION).click();
    h.run();
    assert_eq!(*h.state(), DialogOutcome::Input);
}

#[test]
fn a_browser_tab_gives_its_outcome() {
    let mut h = dialog_harness(Offer::default());
    h.get_by_label(TAB_OPTION).click();
    h.run();
    assert_eq!(*h.state(), DialogOutcome::Tab);
}

#[test]
fn cancel_and_escape_close_the_dialog() {
    let mut h = dialog_harness(Offer::default());
    h.get_by_label("Cancel").click();
    h.run();
    assert_eq!(*h.state(), DialogOutcome::Cancelled);

    let mut h = dialog_harness(Offer::default());
    h.key_press(eframe::egui::Key::Escape);
    h.run();
    assert_eq!(*h.state(), DialogOutcome::Cancelled);
}

/// The status row of `listening`; the state is true once "Stop listening"
/// was pressed.
fn status_harness(listening: Listening) -> Harness<'static, bool> {
    let mut h = Harness::builder()
        .with_size(SIZE)
        .with_pixels_per_point(1.0)
        .build_ui_state(
            move |ui, stopped: &mut bool| {
                // The app draws the row in its top panel; a panel frame gives
                // the snapshot the app's background.
                eframe::egui::Frame::central_panel(ui.style()).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    if status(ui, Some(&listening), None) == Some(Press::Stop) {
                        *stopped = true;
                    }
                });
            },
            false,
        );
    h.run();
    h
}

/// The lane names of a growing song, in the order of the app.
const GROWING_LANES: [&str; 7] = [
    "bass", "drums", "other", "vocals", "guitar", "piano", "original",
];

/// The waveform of a lane, with its columns, for a harness that keeps it.
#[derive(Clone, Debug)]
struct Wave {
    columns: Vec<(f32, f32)>,
    column_frames: u64,
    scale: f32,
    frames: u64,
}

impl Wave {
    fn lane(&self) -> LaneWave<'_> {
        LaneWave {
            columns: &self.columns,
            column_frames: self.column_frames,
            scale: self.scale,
            frames: self.frames,
        }
    }
}

/// The waves of the lanes of [`GROWING_LANES`], in their order.
type Waves = [Option<Wave>; 7];

/// No lane has a wave.
fn no_wave() -> Waves {
    Default::default()
}

/// The original lane alone has a wave.
fn original_wave(wave: Wave) -> Waves {
    let mut waves = no_wave();
    waves[6] = Some(wave);
    waves
}

/// The status row and the lanes of a growing song (M3 of listen-along),
/// with the status row of the capture while it runs.  Each lane draws its
/// wave of `waves` (M2 and M4 of graphs-while-live).  The state is the
/// last press.
fn growing_harness(
    listening: Option<Listening>,
    row: GrowingRow,
    waves: Waves,
) -> Harness<'static, Option<Press>> {
    let mut h = Harness::builder()
        .with_size(SIZE)
        .with_pixels_per_point(1.0)
        .build_ui_state(
            move |ui, pressed: &mut Option<Press>| {
                eframe::egui::Frame::central_panel(ui.style()).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    if let Some(press) = status(ui, listening.as_ref(), Some(&row)) {
                        *pressed = Some(press);
                    }
                    ui.add_space(8.0);
                    let view = view_frames(row.live);
                    for (name, wave) in GROWING_LANES.into_iter().zip(&waves) {
                        ui.horizontal(|ui| {
                            ui.add_sized([200.0, 60.0], eframe::egui::Label::new(name));
                            let (resp, painter) = ui.allocate_painter(
                                eframe::egui::vec2(860.0, 60.0),
                                eframe::egui::Sense::hover(),
                            );
                            painter.rect_filled(resp.rect, 2.0, ui.visuals().extreme_bg_color);
                            let original = name == "original";
                            let span = lane_span(original, row.live, row.edge);
                            // The app paints a muted lane, as the original
                            // is by default, in grey.
                            let color = if original {
                                eframe::egui::Color32::from_gray(90)
                            } else {
                                eframe::egui::Color32::from_rgb(90, 160, 230)
                            };
                            let wave = wave.as_ref().map(Wave::lane);
                            paint_growing_lane(
                                &painter,
                                resp.rect,
                                view,
                                &span,
                                wave.as_ref(),
                                color,
                            );
                        });
                    }
                });
            },
            None,
        );
    h.run();
    h
}

/// A growing song 2:41 into its capture, whose stems play 18 s behind.
fn playing_row() -> GrowingRow {
    GrowingRow {
        live: 161 * 44_100,
        music: 161 * 44_100,
        edge: 147 * 44_100,
        head: 143 * 44_100,
        armed: false,
        playing: true,
        failed: false,
        growing: true,
        step: 294_400,
        first_part: None,
        no_live: false,
    }
}

/// A growing input capture in a browser with no `setSinkId`: its stems
/// wait for the stop (the maintainer's decision in review round 3 of M4).
fn no_live_row() -> GrowingRow {
    GrowingRow {
        head: 0,
        playing: false,
        no_live: true,
        ..playing_row()
    }
}

/// A growing song 12 s into its capture, before its first `stored`.
fn first_part_row() -> GrowingRow {
    GrowingRow {
        live: 12 * 44_100,
        edge: 0,
        head: 0,
        armed: true,
        playing: false,
        ..playing_row()
    }
}

fn sound(frames: u64) -> Listening {
    Listening {
        frames: frames as usize,
        ..Listening::default()
    }
}

#[test]
fn a_growing_song_says_what_plays_and_go_live_gives_its_press() {
    let row = playing_row();
    let mut h = growing_harness(Some(sound(row.live)), row.clone(), no_wave());
    assert!(h.query_by_label(&row.line()).is_some(), "{}", row.line());
    assert!(h.query_by_label(STOP_BUTTON).is_some());
    h.get_by_label(GO_LIVE_BUTTON).click();
    h.run();
    assert_eq!(*h.state(), Some(Press::GoLive));
}

#[test]
fn go_live_is_off_before_the_stems_play_and_stays_after_the_stop() {
    let first = first_part_row();
    let h = growing_harness(Some(sound(first.live)), first.clone(), no_wave());
    assert!(
        h.query_by_label(&first.line()).is_some(),
        "{}",
        first.line()
    );
    assert!(h.query_by_label(GO_LIVE_BUTTON).is_none());
    let row = playing_row();
    let stopped = growing_harness(None, row.clone(), no_wave());
    assert!(stopped.query_by_label(&row.line()).is_some());
    assert!(
        stopped.query_by_label(STOP_BUTTON).is_none(),
        "after the stop"
    );
    assert!(stopped.query_by_label(GO_LIVE_BUTTON).is_some());
}

/// M4, the maintainer's decision in review round 3: with no live stems,
/// the row says why, and "Go live" does not show.
#[test]
fn with_no_live_stems_the_row_says_why_and_go_live_is_off() {
    let row = no_live_row();
    let h = growing_harness(Some(sound(row.live)), row.clone(), no_wave());
    assert!(h.query_by_label(&row.line()).is_some(), "{}", row.line());
    assert!(row.line().ends_with(NO_SINK_TEXT), "{}", row.line());
    assert!(h.query_by_label(GO_LIVE_BUTTON).is_none());
    assert!(h.query_by_label(STOP_BUTTON).is_some());
}

#[test]
fn growing_snapshots() {
    let _render = one_render_at_a_time();
    let mut results = SnapshotResults::new();
    let first = first_part_row();
    let mut h = growing_harness(Some(sound(first.live)), first, no_wave());
    results.add(h.try_snapshot("growing_first_part"));
    let row = playing_row();
    let mut h = growing_harness(Some(sound(row.live)), row, no_wave());
    results.add(h.try_snapshot("growing_playing"));
    let row = no_live_row();
    let mut h = growing_harness(Some(sound(row.live)), row, no_wave());
    results.add(h.try_snapshot("growing_no_live"));
}

/// The line segments that one lane of 860 by 60 points paints alone, in
/// their order, with the lane's rectangle.
fn lane_segments(
    view: u64,
    span: &LaneSpan,
    wave: Option<&LaneWave>,
) -> (eframe::egui::Rect, Vec<[eframe::egui::Pos2; 2]>) {
    use eframe::egui;
    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SIZE.into())),
        ..Default::default()
    };
    let mut rect = egui::Rect::NOTHING;
    let mut output = ctx.run_ui(input, |ui| {
        let (resp, painter) = ui.allocate_painter(egui::vec2(860.0, 60.0), egui::Sense::hover());
        rect = resp.rect;
        let color = egui::Color32::from_gray(90);
        paint_growing_lane(&painter, rect, view, span, wave, color);
    });
    output.textures_delta.clear();
    let segments = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::LineSegment { points, .. } => Some(*points),
            _ => None,
        })
        .collect();
    (rect, segments)
}

/// A segment of the wave: the lines of the band slope.
fn is_vertical([a, b]: &[eframe::egui::Pos2; 2]) -> bool {
    a.x == b.x
}

/// Test 9 of M2 of graphs-while-live: a lane paints one vertical line for
/// each pixel of its wave, up to the frames of the wave, with the scale of
/// the wave, and before the lines of the band.
fn assert_the_shapes_of_a_wave() {
    let view = 860_000;
    let columns: Vec<(f32, f32)> = (0..2_580)
        .map(|i| 0.2 + 0.006 * (i % 100) as f32)
        .map(|a| (-a, 0.5 * a))
        .collect();
    let wave = LaneWave {
        columns: &columns,
        column_frames: 250,
        scale: 1.25,
        frames: 645_000,
    };
    let pixels: Vec<(usize, f32, f32)> = wave_pixels(&wave, view, 860).collect();
    assert_eq!(pixels.len(), 645, "the wave ends at 3/4 of the view");
    let original = lane_span(true, view, 0);
    let (rect, segments) = lane_segments(view, &original, Some(&wave));
    assert_eq!(rect.width(), 860.0);
    let vertical: Vec<_> = segments.iter().filter(|s| is_vertical(s)).collect();
    assert_eq!(vertical.len(), 645, "one line for each pixel of the wave");
    assert_eq!(segments.len(), 645, "the original lane has no band");
    let end = rect.left() + 645.0;
    assert!(
        vertical
            .iter()
            .all(|[a, _]| a.x >= rect.left() && a.x < end),
        "no line at or after the frames of the wave"
    );
    assert!(
        vertical.iter().any(|[a, _]| a.x == end - 0.5),
        "the last line is at the last pixel before the frames of the wave"
    );
    let (_, low, high) = pixels[0];
    let (mid, half) = (rect.center().y, 60.0 * 0.45 * 1.25);
    let left = rect.left() + 0.5;
    assert_eq!(
        *vertical[0],
        [
            eframe::egui::pos2(left, mid - high * half),
            eframe::egui::pos2(left, mid - low * half - 0.5)
        ],
        "a line spans the high and the low of its pixel, with the scale"
    );
    let (_, none) = lane_segments(view, &original, None);
    assert_eq!(none.len(), 0, "no wave, no line");
    let empty = LaneWave {
        columns: &[],
        ..wave
    };
    let (_, none) = lane_segments(view, &original, Some(&empty));
    assert_eq!(none.len(), 0, "no column, no line");
    // A lane with a band, as a stem of M4: the band stays on top.
    let stem = lane_span(false, view, view / 2);
    let (_, segments) = lane_segments(view, &stem, Some(&wave));
    let first_sloped = segments.iter().position(|s| !is_vertical(s));
    let last_vertical = segments.iter().rposition(is_vertical);
    assert_eq!(last_vertical, Some(644), "the wave of a lane with a band");
    assert_eq!(first_sloped, Some(645), "each line comes before the band");
}

/// A wave whose columns end at 3/4 of `live`: a triangle of 200 columns.
fn three_quarter_wave(live: u64) -> Wave {
    let column_frames = 2_048;
    let count = live * 3 / 4 / column_frames;
    let columns = (0..count)
        .map(|i| (i % 200) as f32 / 200.0)
        .map(|t| 0.1 + 0.8 * (1.0 - (2.0 * t - 1.0).abs()))
        .map(|a| (-a, 0.75 * a))
        .collect();
    Wave {
        columns,
        column_frames,
        scale: 1.0 / 0.9,
        frames: count * column_frames,
    }
}

/// Tests 8 and 9 of M2 of graphs-while-live: the original lane of a
/// growing song draws its waveform, to the frames of its wave.
#[test]
fn growing_original_wave() {
    assert_the_shapes_of_a_wave();
    let _render = one_render_at_a_time();
    let row = playing_row();
    let wave = three_quarter_wave(row.live);
    let mut h = growing_harness(Some(sound(row.live)), row, original_wave(wave));
    h.snapshot("growing_original_wave");
}

/// The shapes of a stem lane of M4 of graphs-while-live, and test 7 of
/// M5: the wave ends at the playable edge, where the band starts.  The
/// band stays on top.
fn assert_the_shapes_of_a_stem_wave() {
    let (view, edge) = (860_000, 400_000);
    let columns: Vec<(f32, f32)> = (0..2_580)
        .map(|i| 0.2 + 0.006 * (i % 100) as f32)
        .map(|a| (-a, 0.5 * a))
        .collect();
    let wave = LaneWave {
        columns: &columns,
        column_frames: 250,
        scale: 1.25,
        frames: edge,
    };
    let span = lane_span(false, view, edge);
    assert_eq!(span.band, Some(edge..view));
    let (rect, segments) = lane_segments(view, &span, Some(&wave));
    let x_of = |frames: u64| rect.left() + frames as f32 / 1_000.0;
    let vertical: Vec<_> = segments.iter().filter(|s| is_vertical(s)).collect();
    assert_eq!(wave_pixels(&wave, view, 860).count(), 400);
    assert_eq!(vertical.len(), 400, "one line for each pixel of the wave");
    assert!(
        vertical
            .iter()
            .all(|[a, _]| a.x >= rect.left() && a.x < x_of(edge)),
        "no line at or after the playable edge"
    );
    assert!(
        vertical.iter().any(|[a, _]| a.x == x_of(edge) - 0.5),
        "the last line is at the last pixel before the playable edge"
    );
    let sloped: Vec<_> = segments.iter().filter(|s| !is_vertical(s)).collect();
    assert!(
        sloped.len() > 10,
        "the band has its lines: {}",
        sloped.len()
    );
    assert!(
        sloped.iter().all(|[a, _]| a.x >= x_of(edge) - 60.0),
        "the band starts at the playable edge, less one lane height for the slope"
    );
    let first_sloped = segments.iter().position(|s| !is_vertical(s));
    let last_vertical = segments.iter().rposition(is_vertical);
    assert_eq!(last_vertical, Some(399));
    assert_eq!(first_sloped, Some(400), "each line comes before the band");
}

/// The wave of stem `stem` to the frame `ready`: a triangle whose period
/// and height are the stem's own.
fn stem_wave(stem: usize, ready: u64) -> Wave {
    let column_frames = 2_048;
    let period = 120 + 40 * stem as u64;
    let height = 0.3 + 0.1 * stem as f32;
    let columns = (0..ready.div_ceil(column_frames))
        .map(|i| (i % period) as f32 / period as f32)
        .map(|t| height * (0.1 + 0.9 * (1.0 - (2.0 * t - 1.0).abs())))
        .map(|a| (-a, 0.75 * a))
        .collect();
    Wave {
        columns,
        column_frames,
        scale: 1.0 / height,
        frames: ready,
    }
}

/// Test 15 of M4 of graphs-while-live, and test 7 of M5: each stem lane
/// of a growing song draws its waveform to the playable edge, where its
/// fill ends and the band starts, as `StemGrowth::stem_wave` gives it.
#[test]
fn growing_stem_waves() {
    assert_the_shapes_of_a_stem_wave();
    let _render = one_render_at_a_time();
    let row = playing_row();
    let mut waves = original_wave(three_quarter_wave(row.live));
    for (stem, wave) in waves.iter_mut().take(6).enumerate() {
        *wave = Some(stem_wave(stem, row.edge));
    }
    let mut h = growing_harness(Some(sound(row.live)), row, waves);
    h.snapshot("growing_stem_waves");
}

/// The lanes of the song of a file that separates, in the order of the
/// app: the mix lane, the stems, then the original.
const SEPARATING_LANES: [&str; 8] = [
    "mix", "bass", "drums", "other", "vocals", "guitar", "piano", "original",
];
/// The frames of the song of the snapshot: 3:20.
const FILE_FRAMES: u64 = 200 * 44_100;
/// Its playable edge: the stems hold half of the song.
const FILE_EDGE: u64 = FILE_FRAMES / 2;

/// A lane of a kept song with the name `name`: its whole waveform is a
/// triangle of 200 columns.
fn kept_lane(name: &str, color: eframe::egui::Color32) -> app::Lane {
    let columns = (0..2_000)
        .map(|i| (i % 200) as f32 / 200.0)
        .map(|t| 0.1 + 0.8 * (1.0 - (2.0 * t - 1.0).abs()))
        .map(|a| (-a, 0.75 * a))
        .collect();
    app::Lane {
        name: name.to_string(),
        stem: None,
        color,
        columns,
        scale: 1.0 / 0.9,
        spectrogram: None,
    }
}

/// The lanes of the song of a file that separates (M2 of
/// play-while-stemming-files), with the stems playable to `FILE_EDGE`.  It
/// paints each lane with the functions that the lanes view of the app
/// calls: a lane with a span of `growing_lane_span` as a growing lane, and
/// each other lane as the lane of a kept song.
fn separating_file_harness() -> Harness<'static, ()> {
    use eframe::egui;
    let mut h = Harness::builder()
        .with_size(SIZE)
        .with_pixels_per_point(1.0)
        .build_ui_state(
            move |ui, _: &mut ()| {
                egui::Frame::central_panel(ui.style()).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    for name in SEPARATING_LANES {
                        ui.horizontal(|ui| {
                            ui.add_sized([200.0, 60.0], egui::Label::new(name));
                            let (resp, painter) =
                                ui.allocate_painter(egui::vec2(860.0, 60.0), egui::Sense::hover());
                            painter.rect_filled(resp.rect, 2.0, ui.visuals().extreme_bg_color);
                            // The app paints a muted lane, as the original
                            // is by default, in grey.
                            let color = match name {
                                "mix" => egui::Color32::from_rgb(220, 220, 220),
                                "original" => egui::Color32::from_gray(90),
                                stem => app::stem_color(stem),
                            };
                            match growing_lane_span(Grows::File, name, FILE_FRAMES, FILE_EDGE) {
                                Some(span) => {
                                    let stem = SEPARATING_LANES[1..7]
                                        .iter()
                                        .position(|stem| *stem == name)
                                        .expect("only a stem lane grows");
                                    paint_growing_lane(
                                        &painter,
                                        resp.rect,
                                        view_frames(FILE_FRAMES),
                                        &span,
                                        Some(&stem_wave(stem, FILE_EDGE).lane()),
                                        color,
                                    );
                                }
                                None => app::draw_wave(
                                    &painter,
                                    resp.rect,
                                    &kept_lane(name, color),
                                    color,
                                ),
                            }
                        });
                    }
                });
            },
            (),
        );
    h.run();
    h
}

/// M2 of play-while-stemming-files: the lanes of a file that separates, at
/// half of its frames.  Each stem lane draws its waveform to the half, then
/// the band to the song's end.  The mix lane and the original lane draw
/// their whole waveforms, as in a kept song.
#[test]
fn separating_file_half() {
    let to_the_half = Some(LaneSpan {
        filled: FILE_EDGE,
        band: Some(FILE_EDGE..FILE_FRAMES),
    });
    for name in &SEPARATING_LANES[1..7] {
        let span = growing_lane_span(Grows::File, name, FILE_FRAMES, FILE_EDGE);
        assert_eq!(span, to_the_half, "{name} grows");
    }
    for name in ["mix", "original"] {
        let span = growing_lane_span(Grows::File, name, FILE_FRAMES, FILE_EDGE);
        assert_eq!(span, None, "{name} draws whole");
    }
    let _render = one_render_at_a_time();
    let mut h = separating_file_harness();
    h.snapshot("separating_file_half");
}

#[test]
fn the_status_waits_for_sound() {
    let h = status_harness(Listening {
        waiting: true,
        ..Listening::default()
    });
    assert!(h.query_by_label(WAITING_TEXT).is_some());
    assert!(h.query_by_label(SILENT_TEXT).is_none());
}

#[test]
fn the_status_shows_the_time_captured_and_each_warning() {
    let h = status_harness(Listening {
        frames: 83 * 44_100,
        waiting: false,
        silent: true,
        not_muted: true,
        voice_processing: true,
        ..Listening::default()
    });
    assert!(
        h.query_by_label("Listening to a tab: 1:23 captured.")
            .is_some()
    );
    for text in [SILENT_TEXT, NOT_MUTED_TEXT, VOICE_PROCESSING_TEXT] {
        assert!(h.query_by_label(text).is_some(), "{text}");
    }
}

#[test]
fn stop_listening_gives_true() {
    let mut h = status_harness(Listening::default());
    assert!(!*h.state());
    h.get_by_label(STOP_BUTTON).click();
    h.run();
    assert!(*h.state());
}

/// A snapshot test that panics with the lock leaves it poisoned.  The
/// next snapshot test still gets the lock.
#[test]
fn a_failed_render_does_not_block_the_next() {
    let failed = std::thread::spawn(|| {
        let _render = one_render_at_a_time();
        panic!("a failed snapshot");
    })
    .join();
    assert!(failed.is_err(), "the first render failed");
    let next = std::panic::catch_unwind(|| drop(one_render_at_a_time()));
    assert!(next.is_ok(), "the next render gets the lock");
}

#[test]
fn snapshots() {
    let _render = one_render_at_a_time();
    let mut results = SnapshotResults::new();
    let mut d = dialog_harness(Offer {
        no_tab_audio_before: true,
        ..Offer::default()
    });
    results.add(d.try_snapshot("listen_dialog"));
    let mut s = status_harness(Listening {
        frames: 83 * 44_100,
        waiting: false,
        silent: true,
        not_muted: false,
        voice_processing: false,
        ..Listening::default()
    });
    results.add(s.try_snapshot("listening"));
}

/// M2 of `plans/completed/listen-along.md`: the status row says when the
/// capture's separation falls behind, and when browser storage refused its
/// stems, which wins over falling behind.
#[test]
fn the_status_says_when_the_separation_falls_behind_or_is_not_kept() {
    let not_kept = unstored_text("QuotaExceededError: full", true);
    let behind = status_harness(Listening {
        frames: 44_100,
        behind: true,
        ..Listening::default()
    });
    assert!(behind.query_by_label(BEHIND_TEXT).is_some());
    assert!(behind.query_by_label(&not_kept).is_none());
    let unstored = status_harness(Listening {
        frames: 44_100,
        behind: true,
        unstored: Some("QuotaExceededError: full".into()),
        ..Listening::default()
    });
    assert!(unstored.query_by_label(&not_kept).is_some());
    assert!(unstored.query_by_label(BEHIND_TEXT).is_none());
    let neither = status_harness(Listening {
        frames: 44_100,
        ..Listening::default()
    });
    assert!(neither.query_by_label(BEHIND_TEXT).is_none());
    assert!(neither.query_by_label(&not_kept).is_none());
}

fn device(id: &str, label: &str, group: &str) -> Device {
    Device {
        id: id.into(),
        label: label.into(),
        group: group.into(),
    }
}

/// The devices of a Mac with BlackHole, as Chrome lists them.
fn mac_devices() -> (Vec<Device>, Vec<Device>) {
    let inputs = vec![
        device(
            "default",
            "Default - MacBook Pro Microphone (Built-in)",
            "g-mic",
        ),
        device("mic", "MacBook Pro Microphone (Built-in)", "g-mic"),
        device("bh", "BlackHole 2ch (Virtual)", "g-bh"),
    ];
    let outputs = vec![
        device(
            "default",
            "Default - External Headphones (Built-in)",
            "g-hp",
        ),
        device("hp", "External Headphones (Built-in)", "g-hp"),
        device("bh-out", "BlackHole 2ch (Virtual)", "g-bh"),
        device("spk", "MacBook Pro Speakers (Built-in)", "g-spk"),
    ];
    (inputs, outputs)
}

/// The setup steps of a Mac with BlackHole, with the choice `output`.
fn mac_setup(has_sink_id: bool, output: Option<&str>) -> Setup {
    let (inputs, outputs) = mac_devices();
    let mut s = Setup::new(Platform::Mac, has_sink_id);
    s.take_list(inputs, outputs, None, output);
    s
}

/// The setup steps of a Windows PC with VB-CABLE.
fn windows_setup() -> Setup {
    let inputs = vec![
        device(
            "default",
            "Default - Microphone (Realtek(R) Audio)",
            "g-mic",
        ),
        device("mic", "Microphone (Realtek(R) Audio)", "g-mic"),
        device("cable", "CABLE Output (VB-Audio Virtual Cable)", "g-cable"),
    ];
    let outputs = vec![
        device("default", "Default - Headphones (Realtek(R) Audio)", "g-hp"),
        device("hp", "Headphones (Realtek(R) Audio)", "g-hp"),
        device(
            "cable-in",
            "CABLE Input (VB-Audio Virtual Cable)",
            "g-cable",
        ),
    ];
    let mut s = Setup::new(Platform::Windows, true);
    s.take_list(inputs, outputs, None, None);
    s
}

/// The setup steps and their outcome after the last frame.
fn setup_harness(start: Setup) -> Harness<'static, (Setup, SetupOutcome)> {
    let mut h = Harness::builder()
        .with_size(SIZE)
        .with_pixels_per_point(1.0)
        .build_ui_state(
            |ui, (s, outcome): &mut (Setup, SetupOutcome)| {
                if *outcome == SetupOutcome::Open {
                    *outcome = setup(ui.ctx(), s);
                }
            },
            (start, SetupOutcome::Open),
        );
    h.run();
    h
}

fn start_is_on(h: &Harness<'_, (Setup, SetupOutcome)>) -> bool {
    !h.get_by_label(START_BUTTON).accesskit_node().is_disabled()
}

/// M4: the macOS steps with BlackHole and a fine output.
#[test]
fn the_mac_steps_find_blackhole_and_a_fine_output() {
    let h = setup_harness(mac_setup(true, None));
    for text in [
        SETUP_TITLE,
        MAC_TEXT.name,
        MAC_TEXT.install_title,
        MAC_TEXT.install_body,
        "Found BlackHole 2ch (Virtual)",
        MAC_TEXT.send_title,
        MAC_TEXT.send_body,
        INPUT_CHOICE,
        PLAY_TITLE,
        MAC_TEXT.play_body,
        OUTPUT_CHOICE,
        NOT_LOOPBACK_TEXT,
        MULTI_OUTPUT_TEXT,
        MAC_TEXT.note,
    ] {
        assert!(h.query_by_label(text).is_some(), "shows {text}");
    }
    for text in [SAME_DEVICE_TEXT, PICK_OUTPUT_TEXT, NO_SINK_TEXT] {
        assert!(h.query_by_label(text).is_none(), "does not show {text}");
    }
    assert!(start_is_on(&h), "\"Start listening\" is on at Fine");
}

/// M4: the Windows steps send only the app that plays the music to the
/// cable.  Step 3 names an output that also plays on the cable, not a
/// Multi-Output Device of macOS (finding 2-8 of review round 2).
#[test]
fn the_windows_steps_find_vb_cable() {
    let h = setup_harness(windows_setup());
    for text in [
        WINDOWS_TEXT.name,
        WINDOWS_TEXT.install_title,
        "Found CABLE Output (VB-Audio Virtual Cable)",
        WINDOWS_TEXT.send_title,
        WINDOWS_TEXT.send_body,
        WINDOWS_TEXT.play_body,
        WINDOWS_TEXT.note,
        NOT_LOOPBACK_TEXT,
        WINDOWS_TEXT.multi_output,
    ] {
        assert!(h.query_by_label(text).is_some(), "shows {text}");
    }
    for text in [MAC_TEXT.install_title, MULTI_OUTPUT_TEXT] {
        assert!(h.query_by_label(text).is_none(), "does not show {text}");
    }
    assert!(start_is_on(&h));
}

/// M4: an output of the loopback device turns "Start listening" off.
#[test]
fn the_refusal_turns_start_off() {
    let h = setup_harness(mac_setup(true, Some("bh-out")));
    assert!(h.query_by_label(SAME_DEVICE_TEXT).is_some());
    assert!(h.query_by_label(NOT_LOOPBACK_TEXT).is_none());
    assert!(!start_is_on(&h), "\"Start listening\" is off at Refuse");
}

/// The setup steps of a Mac with BlackHole 2ch as the system output: the
/// labels of the maintainer's run in Safari.
fn system_output_on_blackhole(platform: Platform, has_sink_id: bool) -> Setup {
    let mut s = Setup::new(platform, has_sink_id);
    s.take_list(
        vec![device("bh", "BlackHole 2ch", "g-bh")],
        vec![device("default", "Default - BlackHole 2ch", "g-bh")],
        None,
        None,
    );
    s
}

/// M4, the maintainer's decision in review round 3: with no `setSinkId`,
/// a default output on the loopback input does not refuse the start.  Step
/// 3 says that the stems play after the stop, with no refusal and no
/// output choice.
#[test]
fn with_no_set_sink_id_the_loopback_output_does_not_refuse() {
    let h = setup_harness(system_output_on_blackhole(Platform::Mac, false));
    assert!(h.query_by_label(NO_SINK_TEXT).is_some());
    assert!(h.query_by_label(MAC_NO_SINK_TEXT.note).is_some());
    assert!(h.query_by_label(MAC_TEXT.send_body).is_some());
    for text in [SAME_DEVICE_TEXT, OUTPUT_CHOICE, MULTI_OUTPUT_TEXT] {
        assert!(h.query_by_label(text).is_none(), "does not show {text}");
    }
    assert!(start_is_on(&h), "\"Start listening\" is on");
    let h = setup_harness(system_output_on_blackhole(Platform::Mac, true));
    assert!(h.query_by_label(SAME_DEVICE_TEXT).is_some());
    assert!(!start_is_on(&h), "with setSinkId, the page refuses");
}

/// M4, review round 3: with no `setSinkId`, the Windows step 3 does not
/// ask for a choice that it does not show.
#[test]
fn with_no_set_sink_id_the_windows_steps_show_no_choice_of_output() {
    let mut s = windows_setup();
    s.has_sink_id = false;
    let h = setup_harness(s);
    assert!(h.query_by_label(WINDOWS_NO_SINK_TEXT.play_body).is_some());
    assert!(h.query_by_label(WINDOWS_TEXT.play_body).is_none());
    assert!(h.query_by_label(OUTPUT_CHOICE).is_none());
    assert!(h.query_by_label(WINDOWS_TEXT.multi_output).is_none());
}

/// M4: with no output label, the steps say to pick an output that is not
/// the loopback device, and "Start listening" stays on.
#[test]
fn an_unknown_output_says_to_pick_another() {
    let (inputs, _) = mac_devices();
    let mut s = Setup::new(Platform::Mac, true);
    s.take_list(inputs, vec![device("default", "", "")], None, None);
    let h = setup_harness(s);
    assert!(h.query_by_label(PICK_OUTPUT_TEXT).is_some());
    assert!(start_is_on(&h), "\"Start listening\" is on at Unknown");
}

/// M4: with no `setSinkId`, the macOS step 2 sends the system output to
/// BlackHole, step 3 says that the stems play after the stop, and the note
/// says to set the system output back (review round 3).  Step 3 has no
/// output choice.
#[test]
fn with_no_set_sink_id_the_mac_steps_play_the_stems_after_the_stop() {
    let h = setup_harness(mac_setup(false, None));
    assert!(h.query_by_label(NO_SINK_TEXT).is_some());
    assert!(h.query_by_label(MAC_TEXT.send_body).is_some());
    assert!(h.query_by_label(MAC_NO_SINK_TEXT.note).is_some());
    assert!(h.query_by_label(MAC_TEXT.note).is_none());
    assert!(h.query_by_label(MAC_TEXT.play_body).is_none());
    assert!(h.query_by_label(OUTPUT_CHOICE).is_none());
    assert!(h.query_by_label(MULTI_OUTPUT_TEXT).is_none());
}

/// M4: with no loopback input, step 1 says so.
#[test]
fn step_1_says_when_no_loopback_device_is_found() {
    let mut s = Setup::new(Platform::Mac, true);
    s.take_list(
        vec![device(
            "default",
            "Default - MacBook Pro Microphone",
            "g-mic",
        )],
        Vec::new(),
        None,
        None,
    );
    let h = setup_harness(s);
    assert!(h.query_by_label(NO_LOOPBACK_TEXT).is_some());
}

/// M4: a refused list shows the browser's error, and "Start listening"
/// stays off.
#[test]
fn a_refused_list_shows_its_error() {
    let mut s = Setup::new(Platform::Mac, true);
    s.take_error("NotAllowedError: Permission denied".into());
    let h = setup_harness(s);
    assert!(
        h.query_by_label("NotAllowedError: Permission denied")
            .is_some()
    );
    assert!(!start_is_on(&h));
}

/// M4: "Back" and "Start listening" give their outcomes.
#[test]
fn back_and_start_give_their_outcomes() {
    let mut h = setup_harness(mac_setup(true, None));
    h.get_by_label(BACK_BUTTON).click();
    h.run();
    assert_eq!(h.state().1, SetupOutcome::Back);
    let mut h = setup_harness(mac_setup(true, None));
    h.get_by_label(START_BUTTON).click();
    h.run();
    assert_eq!(h.state().1, SetupOutcome::Start);
}

/// M4: the choice of the platform switches the text, and only the text.
#[test]
fn the_platform_choice_switches_the_text() {
    let mut h = setup_harness(mac_setup(true, None));
    h.get_by_label(WINDOWS_TEXT.name).click();
    h.run();
    assert_eq!(h.state().0.platform, Platform::Windows);
    assert!(h.query_by_label(WINDOWS_TEXT.install_title).is_some());
    assert!(h.query_by_label(MAC_TEXT.install_title).is_none());
    assert!(start_is_on(&h));
}

/// M4: a choice of the loopback device as the output refuses the start.
#[test]
fn the_output_choice_changes_the_check() {
    let mut h = setup_harness(mac_setup(true, None));
    let boxes = h.get_all_by_role(Role::ComboBox).count();
    assert_eq!(boxes, 2, "the choices of the input and the output");
    h.get_all_by_role(Role::ComboBox)
        .last()
        .expect("the output's choice")
        .click();
    h.run();
    h.get_by_label("BlackHole 2ch (Virtual)").click();
    h.run();
    assert_eq!(h.state().0.output.as_deref(), Some("bh-out"));
    assert!(h.query_by_label(SAME_DEVICE_TEXT).is_some());
    assert!(!start_is_on(&h));
}

/// M4, finding 1-1 of review round 1: the output choice lists no
/// "communications" entry, which follows the system's communications device.
#[test]
fn the_output_choice_lists_no_communications_entry() {
    let communications = "Communications - Speakers (Realtek(R) Audio)";
    let mut s = windows_setup();
    let mut outputs = s.outputs.clone();
    outputs.insert(1, device("communications", communications, "g-hp"));
    s.take_list(s.inputs.clone(), outputs, None, None);
    let mut h = setup_harness(s);
    h.get_all_by_role(Role::ComboBox)
        .last()
        .expect("the output's choice")
        .click();
    h.run();
    assert!(
        h.query_by_label("Headphones (Realtek(R) Audio)").is_some(),
        "the choice is open"
    );
    assert!(
        h.query_by_label(communications).is_none(),
        "the choice lists the communications entry"
    );
}

#[test]
fn setup_snapshots() {
    let _render = one_render_at_a_time();
    let mut results = SnapshotResults::new();
    let mut h = setup_harness(mac_setup(true, None));
    results.add(h.try_snapshot("setup_mac"));
    let mut h = setup_harness(windows_setup());
    results.add(h.try_snapshot("setup_windows"));
    let mut h = setup_harness(mac_setup(true, Some("bh-out")));
    results.add(h.try_snapshot("setup_refused"));
    let mut h = setup_harness(mac_setup(false, None));
    results.add(h.try_snapshot("setup_mac_no_sink"));
    let mut h = setup_harness(system_output_on_blackhole(Platform::Mac, false));
    results.add(h.try_snapshot("setup_mac_no_sink_on_blackhole"));
}

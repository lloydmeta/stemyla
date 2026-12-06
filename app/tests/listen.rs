//! The source dialog of "Listen…" and the status row of a capture: what
//! they say, and what each button gives (M1 of listen-along).  Native
//! only: egui_kittest renders through wgpu.
#![cfg(not(target_arch = "wasm32"))]

use app::listen::{
    BEHIND_TEXT, DialogOutcome, GO_LIVE_BUTTON, GrowingRow, INPUT_OPTION, Listening,
    NO_TAB_AUDIO_BEFORE, NOT_MUTED_TEXT, NOTICE, Offer, Press, SILENT_TEXT, STOP_BUTTON,
    TAB_OPTION, VOICE_PROCESSING_TEXT, WAITING_TEXT, dialog, lane_span, paint_growing_lane, status,
    unstored_text, view_frames,
};
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, SnapshotResults};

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

/// The status row and the lanes of a growing song (M3 of listen-along),
/// with the status row of the capture while it runs.  The state is the
/// last press.
fn growing_harness(
    listening: Option<Listening>,
    row: GrowingRow,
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
                    for name in GROWING_LANES {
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
                            paint_growing_lane(&painter, resp.rect, view, &span, color);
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
    let mut h = growing_harness(Some(sound(row.live)), row.clone());
    assert!(h.query_by_label(&row.line()).is_some(), "{}", row.line());
    assert!(h.query_by_label(STOP_BUTTON).is_some());
    h.get_by_label(GO_LIVE_BUTTON).click();
    h.run();
    assert_eq!(*h.state(), Some(Press::GoLive));
}

#[test]
fn go_live_is_off_before_the_stems_play_and_stays_after_the_stop() {
    let first = first_part_row();
    let h = growing_harness(Some(sound(first.live)), first.clone());
    assert!(
        h.query_by_label(&first.line()).is_some(),
        "{}",
        first.line()
    );
    assert!(h.query_by_label(GO_LIVE_BUTTON).is_none());
    let row = playing_row();
    let stopped = growing_harness(None, row.clone());
    assert!(stopped.query_by_label(&row.line()).is_some());
    assert!(
        stopped.query_by_label(STOP_BUTTON).is_none(),
        "after the stop"
    );
    assert!(stopped.query_by_label(GO_LIVE_BUTTON).is_some());
}

#[test]
fn growing_snapshots() {
    let mut results = SnapshotResults::new();
    let first = first_part_row();
    let mut h = growing_harness(Some(sound(first.live)), first);
    results.add(h.try_snapshot("growing_first_part"));
    let row = playing_row();
    let mut h = growing_harness(Some(sound(row.live)), row);
    results.add(h.try_snapshot("growing_playing"));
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

#[test]
fn snapshots() {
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

/// M2 of `plans/active/listen-along.md`: the status row says when the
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

//! The source dialog of "Listen…" and the status row of a capture: what
//! they say, and what each button gives (M1 of listen-along).  Native
//! only: egui_kittest renders through wgpu.
#![cfg(not(target_arch = "wasm32"))]

use app::listen::{
    BEHIND_TEXT, DialogOutcome, Listening, NO_TAB_AUDIO_BEFORE, NOT_MUTED_TEXT, NOTICE, Offer,
    SILENT_TEXT, STOP_BUTTON, TAB_OPTION, VOICE_PROCESSING_TEXT, WAITING_TEXT, dialog, status,
    unstored_text,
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
fn the_dialog_shows_the_title_the_option_and_the_notice() {
    let h = dialog_harness(Offer::default());
    assert!(h.query_by_label("Listen along").is_some());
    assert!(h.query_by_label(TAB_OPTION).is_some());
    assert!(h.query_by_label(NOTICE).is_some());
    assert!(h.query_by_label(NO_TAB_AUDIO_BEFORE).is_none());
    assert_eq!(*h.state(), DialogOutcome::Open);
}

#[test]
fn the_dialog_says_when_the_last_pick_gave_no_sound() {
    let h = dialog_harness(Offer {
        no_tab_audio_before: true,
    });
    assert!(h.query_by_label(NO_TAB_AUDIO_BEFORE).is_some());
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
                    if status(ui, &listening) {
                        *stopped = true;
                    }
                });
            },
            false,
        );
    h.run();
    h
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

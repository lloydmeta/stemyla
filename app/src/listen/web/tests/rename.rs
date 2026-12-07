//! Browser tests of the rename of a capture (M5 of
//! `plans/completed/listen-along.md`, `plans/completed/listen-along-m5.md`).  A
//! real capture runs with the fake writer, and the test delivers the
//! worker's replies.

use super::growing::{Ended, Order, Tail, end_around};
use super::separate::{NAME, frame, frames_until, meta_of, ready_app};
use super::*;
use crate::{ListenStage, StemApp};

/// The name of session `id` in the page's Storage list.
fn listed_name(app: &StemApp, id: &str) -> Option<String> {
    app.sessions
        .iter()
        .find(|(got, _)| got == id)
        .map(|(_, meta)| meta.name.clone())
}

/// M5: a rename between the stop and `done` of a growing capture stays
/// through `keep_growing_stems` and the end's open, in each order of the
/// stop's decode and `done`.  The Storage list shows it, and the end's
/// `song_name` is the new name.  The end's status names no old name.
#[wasm_bindgen_test]
async fn a_rename_between_the_stop_and_done_stays_through_the_end() {
    for order in [Order::StopThenDone, Order::DoneThenStop] {
        let rename = |app: &mut StemApp, id: &str| app.rename_song(id, "lloyd");
        let Some(end) = end_around(
            order,
            6,
            (false, false),
            false,
            None,
            Tail::Sound,
            Some(&rename),
        )
        .await
        else {
            return;
        };
        let Ended { mut app, id, .. } = end;
        // The end's open asks for the list, which applies in a later frame.
        for _ in 0..100 {
            if listed_name(&app, &id).as_deref() == Some("lloyd") {
                break;
            }
            frame(&mut app);
            lt_sleep(20).await;
        }
        let meta = meta_of(&id).await;
        assert_eq!(meta.name, "lloyd", "{order:?}: the name in meta");
        assert_eq!(meta.stems.len(), 6, "{order:?}: the stems are kept");
        assert_eq!(
            listed_name(&app, &id).as_deref(),
            Some("lloyd"),
            "{order:?}: the Storage list"
        );
        assert_eq!(app.song_name.as_deref(), Some("lloyd"), "{order:?}");
        assert!(
            !app.status.contains(&format!("\"{NAME}\" into")),
            "{order:?}: the end's status: {}",
            app.status
        );
    }
    store::test_wipe().await;
}

/// Shows the song "lloyd" of 1,000 frames in memory, named "acme" for its
/// saves, as the song before a capture's click.
fn show_an_earlier_song(app: &mut StemApp) {
    app.open_memory_song(engine::Song {
        sample_rate: RATE,
        frames: 1_000,
        stems: vec![engine::Stem {
            name: "lloyd".into(),
            left: vec![0.1; 1_000].into(),
            right: vec![0.1; 1_000].into(),
        }],
    });
    app.song_name = Some("acme".into());
}

/// M5: with the model ready, the click of a capture names the growing song
/// after the capture.  A cancelled pick shows the earlier song again, with
/// its name.
#[wasm_bindgen_test]
fn the_click_names_the_capture_and_a_cancelled_pick_names_the_earlier_song() {
    let (mut app, _posts) = ready_app();
    show_an_earlier_song(&mut app);
    let feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    assert!(feed.is_some(), "the click posts the capture's separation");
    assert_eq!(app.song_name.as_deref(), Some(NAME), "the capture's name");
    app.pending.borrow_mut().listen_started = Some(Err("Listening did not start: x".into()));
    frame(&mut app);
    assert_eq!(
        app.song_name.as_deref(),
        Some("acme"),
        "the earlier song's name"
    );
}

/// M5: after a failed end's open, the growing song stays, and "Save" takes
/// the capture's name, never the earlier song's.
#[wasm_bindgen_test]
async fn a_failed_end_keeps_the_name_of_the_capture() {
    let Some(end) = end_around(
        Order::StopThenDone,
        6,
        (false, false),
        true,
        None,
        Tail::Sound,
        None,
    )
    .await
    else {
        return;
    };
    assert!(
        end.app.status.contains("the test fails each decode"),
        "the end's open failed: {}",
        end.app.status
    );
    assert_eq!(end.app.song_name.as_deref(), Some(NAME));
    store::test_wipe().await;
}

/// M5: with no model, the click opens no growing song, so the earlier song
/// and its name stay.  The end's open of the capture names it.
#[wasm_bindgen_test]
async fn with_no_model_the_earlier_name_stays_until_the_end_opens_the_capture() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, _posts) = ready_app();
    if let Some(sep) = &mut app.separator {
        sep.model_ready = false;
    }
    show_an_earlier_song(&mut app);
    let feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    assert!(feed.is_none(), "no separation with no model");
    assert_eq!(
        app.song_name.as_deref(),
        Some("acme"),
        "the earlier song shows"
    );
    let (left, right) = tone(RATE as usize, 0.25);
    let Some((running, done)) = play_through(&left, &right, options(usize::MAX, usize::MAX)).await
    else {
        return;
    };
    let id = done.session.clone().expect("the capture is kept");
    app.listen = ListenStage::Running(running);
    let opened = frames_until(&mut app, |a| a.session.as_deref() == Some(id.as_str())).await;
    assert!(opened, "the end opens the capture: {}", app.status);
    assert_eq!(app.song_name.as_deref(), Some(done.name.as_str()));
    store::test_wipe().await;
}

/// M5: after the stop of a capture with no separation, the status line
/// offers to name it, once its song shows.  An open of another song hides
/// the offer.
#[wasm_bindgen_test]
async fn the_stop_of_a_capture_offers_to_name_it_until_another_song_opens() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, _posts) = ready_app();
    if let Some(sep) = &mut app.separator {
        sep.model_ready = false;
    }
    let (left, right) = tone(RATE as usize, 0.25);
    let Some((running, done)) = play_through(&left, &right, options(usize::MAX, usize::MAX)).await
    else {
        return;
    };
    let id = done.session.clone().expect("the capture is kept");
    app.listen = ListenStage::Running(running);
    frame(&mut app);
    let at_the_stop = app.name_offer.clone();
    let opened = frames_until(&mut app, |a| a.session.as_deref() == Some(id.as_str())).await;
    assert!(opened, "the end opens the capture: {}", app.status);
    let offered = app.name_offered();
    let token = app.next_open();
    let other = crate::Opened::in_memory(
        engine::Song {
            sample_rate: RATE,
            frames: 1_000,
            stems: vec![engine::Stem {
                name: "beachape".into(),
                left: vec![0.1; 1_000].into(),
                right: vec![0.1; 1_000].into(),
            }],
        },
        None,
        Some("beachape".into()),
    );
    app.pending.borrow_mut().put_song(token, Ok(other));
    frame(&mut app);
    let after_another = (app.name_offered(), app.name_offer.clone());
    store::test_wipe().await;
    assert_eq!(at_the_stop.as_deref(), Some(id.as_str()), "the offer");
    assert!(offered, "the offer shows with the capture's song");
    assert_eq!(after_another, (false, None), "another song hides it");
}

/// M5: after the stop of a growing capture, the status line offers to name
/// it.  "Name it…" opens the dialog with the capture's name, and a rename
/// through it ends the offer.
#[wasm_bindgen_test]
async fn a_rename_through_the_offer_ends_it() {
    let Some(end) = end_around(
        Order::StopThenDone,
        6,
        (false, false),
        false,
        None,
        Tail::Sound,
        None,
    )
    .await
    else {
        return;
    };
    let Ended { mut app, id, .. } = end;
    let offer = app.name_offer.clone();
    let offered = app.name_offered();
    app.name_it();
    let dialog = app.rename.clone();
    let kept_name = meta_of(&id).await.name;
    app.rename_song(&id, "lloyd");
    for _ in 0..100 {
        if app.name_offer.is_none() {
            break;
        }
        frame(&mut app);
        lt_sleep(20).await;
    }
    let after = (app.name_offered(), app.name_offer.clone());
    store::test_wipe().await;
    assert_eq!(offer.as_deref(), Some(id.as_str()), "the offer");
    assert!(offered, "the offer shows after the end");
    assert_eq!(
        dialog.map(|d| (d.id, d.text)),
        Some((id.clone(), kept_name)),
        "the dialog starts with the capture's name"
    );
    assert_eq!(after, (false, None), "the rename ends the offer");
}

/// Review round 1 of M5, finding 1-1: a rename of the earlier song while a
/// capture starts, then a cancelled pick.  The earlier song shows again
/// with its new name, so "Save" takes it.
#[wasm_bindgen_test]
fn a_cancelled_pick_gives_back_the_new_name_of_a_renamed_earlier_song() {
    let (mut app, _posts) = ready_app();
    app.session = Some("s1".into());
    show_an_earlier_song(&mut app);
    let feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    assert!(feed.is_some(), "the click posts the capture's separation");
    app.pending.borrow_mut().renamed.push(crate::Renamed {
        id: "s1".into(),
        old: "acme".into(),
        new: Ok("lloyd".into()),
    });
    frame(&mut app);
    app.pending.borrow_mut().listen_started = Some(Err("Listening did not start: x".into()));
    frame(&mut app);
    assert_eq!(app.session.as_deref(), Some("s1"), "the earlier session");
    assert_eq!(app.song_name.as_deref(), Some("lloyd"), "the new name");
}

/// Review round 2 of M5, nit 2-7: the offer shows only while the capture's
/// session is the open song.
#[wasm_bindgen_test]
fn the_offer_needs_the_capture_to_be_the_open_song() {
    let (mut app, _posts) = ready_app();
    app.name_offer = Some("s1".into());
    app.session = Some("s1".into());
    let open = app.name_offered();
    app.session = None;
    let closed = app.name_offered();
    assert!(open, "the offer shows with the capture's song");
    assert!(!closed, "no offer with another song");
    assert_eq!(app.name_offer.as_deref(), Some("s1"), "the offer is kept");
}

/// Review round 2 of M5, nit 2-7: the offer does not show while a capture
/// starts.
#[wasm_bindgen_test]
fn the_offer_waits_while_a_capture_starts() {
    let (mut app, _posts) = ready_app();
    app.name_offer = Some("s1".into());
    app.session = Some("s1".into());
    app.listen = ListenStage::Starting(crate::listen::Source::Tab);
    assert!(!app.name_offered(), "no offer while a capture starts");
}

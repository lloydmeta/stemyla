//! Browser tests of a copy whose stems arrive (`cargo run -p xtask --
//! web-test`): `open_copy` and `give_stem`, with a fake extension and the
//! decode worker of the built page (`app/dist`).

use super::extension_tests::{built, in_frame, names};
use super::separation_tests::{lane_samples, sleep};
use super::*;
use extension::{CopyStem, LaneFormat, Mix, NewCopy};
use std::sync::atomic::Ordering::Relaxed;
use wasm_bindgen::prelude::*;
use wasm_bindgen_test::*;

#[wasm_bindgen(inline_js = r#"
export function ct_blob(bytes) { return new Blob([bytes]); }
"#)]
extern "C" {
    fn ct_blob(bytes: &[u8]) -> web_sys::Blob;
}

/// In the order of the lanes.
const STEMS: [&str; 6] = ["drums", "bass", "guitar", "piano", "vocals", "other"];
const FRAMES: usize = 200_000;
/// The frames that the player gives in one call.
const CALLBACK: usize = 3_072;

/// The one sample value of the stem `k`.  The value of a mix tells its
/// lanes.
fn level(k: usize) -> f32 {
    0.25 / (1 << k) as f32
}

/// A WAV of `frames` frames of the stem `k`.
pub(crate) fn wav(k: usize, frames: usize) -> web_sys::Blob {
    let side = vec![level(k); frames];
    ct_blob(&engine::wav::encode_pcm16(&side, &side, 44_100))
}

pub(crate) fn new_copy(stems: &[&str]) -> NewCopy {
    let stem = |(k, name): (usize, &&str)| CopyStem {
        name: name.to_string(),
        extension: "wav".into(),
        // One column more than the song has.
        peaks: vec![(0.0, level(k)); engine::overview::column_count(FRAMES) + 1],
    };
    NewCopy {
        key: "beachape 1".into(),
        title: "lloyd".into(),
        frames: FRAMES,
        stems: stems.iter().enumerate().map(stem).collect(),
    }
}

/// A page with no song, with the decode worker of the built page.
pub(crate) async fn page() -> StemApp {
    let mut app = StemApp {
        want_device: false,
        ..StemApp::default()
    };
    let worker = built("decode-worker_loader.js").await;
    app.decoder = decoder::DecodeClient::new(&worker);
    app
}

/// Opens a new copy of `stems` in `app`: its session.
pub(crate) async fn opened(app: &mut StemApp, stems: &[&str]) -> String {
    let copy = new_copy(stems);
    in_frame(app, move |host| host.open_copy(copy))
        .await
        .expect("the copy opens")
}

pub(crate) async fn give(
    app: &mut StemApp,
    id: &str,
    k: usize,
    frames: usize,
) -> Result<(), String> {
    let id = id.to_string();
    in_frame(app, move |host| {
        host.give_stem(&id, STEMS[k], wav(k, frames))
    })
    .await
}

/// What the extension sees of the shown song: its load, its key, and
/// whether each lane is here.
pub(crate) fn seen(app: &mut StemApp) -> Option<(u64, Option<String>, Vec<bool>)> {
    in_frame(app, |host| {
        host.song().map(|song| {
            let here = song.lanes.iter().map(|lane| lane.here).collect();
            (song.load, song.copy_of.map(String::from), here)
        })
    })
}

fn here(app: &mut StemApp) -> Vec<bool> {
    seen(app).map(|(_, _, here)| here).unwrap_or_default()
}

fn params(app: &StemApp) -> &SharedParams {
    app.params.as_ref().expect("params")
}

/// Runs the player up to 5 s until the last sample of a call is that of
/// the lanes `playing` at their gains: that sample, and the one it must be.
async fn heard(app: &mut StemApp, playing: &[usize]) -> (f32, f32) {
    let want = playing
        .iter()
        .map(|&k| level(k) * params(app).effective_gain(k))
        .sum::<f32>();
    let (mut l, mut r) = (vec![0.0; CALLBACK], vec![0.0; CALLBACK]);
    let mut last = 0.0;
    for _ in 0..500 {
        let Some(Output::Silent(player)) = &mut app.output else {
            panic!("a silent output");
        };
        player.process(&mut l, &mut r);
        last = l[CALLBACK - 1];
        if (last - want).abs() < 1e-3 {
            return (want, want);
        }
        sleep(10).await;
    }
    (last, want)
}

/// Runs the player up to 5 s until a call has a sound: the loudest sample
/// of that call.
async fn first_sound(app: &mut StemApp) -> f32 {
    let (mut l, mut r) = (vec![0.0; CALLBACK], vec![0.0; CALLBACK]);
    for _ in 0..500 {
        let Some(Output::Silent(player)) = &mut app.output else {
            panic!("a silent output");
        };
        player.process(&mut l, &mut r);
        let loudest = l.iter().fold(0.0f32, |most, x| most.max(x.abs()));
        if loudest > 0.0 {
            return loudest;
        }
        sleep(10).await;
    }
    0.0
}

/// The end of a test: no song shows, and no session stays.
pub(crate) async fn end(mut app: StemApp) {
    app.close_song();
    drop(app);
    store::test_wipe().await;
}

/// The whole way of a copy of six stems, on a page whose memory path takes
/// `memory_limit` frames.
async fn six_stems_arrive(memory_limit: usize) {
    let mut app = page().await;
    app.memory_limit = memory_limit;
    let id = opened(&mut app, &STEMS).await;

    // Before the first stem, each lane draws.
    let (load, copy_of, first) = seen(&mut app).expect("the song shows");
    assert_eq!(
        (copy_of.as_deref(), first),
        (Some("beachape 1"), vec![false; 6])
    );
    let columns = engine::overview::column_count(FRAMES);
    for (k, lane) in app.lanes.iter().skip(1).enumerate() {
        assert_eq!(lane.name, STEMS[k]);
        assert!(
            lane.columns == vec![(0.0, level(k)); columns],
            "{}",
            lane.name
        );
    }
    assert!(store::protected(&id), "with no stem here");
    assert_eq!(app.allowed(), listen::allowed(listen::Grows::Arriving));

    // It plays with two of six stems.
    for k in [0, 1] {
        assert_eq!(give(&mut app, &id, k, FRAMES).await, Ok(()));
    }
    assert_eq!(here(&mut app), [true, true, false, false, false, false]);
    params(&app).playing.store(true, Relaxed);
    let (got, want) = heard(&mut app, &[0, 1]).await;
    assert_eq!(got, want, "two stems play");

    // A third stem arrives during the play.
    in_frame(&mut app, |host| {
        let song = host.song().expect("a song");
        let mut mix = Mix {
            tempo: 0.75,
            looped: Some((20_000, 90_000)),
            lanes: song.mix.lanes,
        };
        mix.lanes[1].muted = true;
        mix.lanes[2].volume = 0.5;
        host.set_mix(&mix);
    });
    params(&app).chipmunk.store(true, Relaxed);
    params(&app).set_soloed(0, true);
    params(&app).set_soloed(2, true);
    params(&app).request_seek(30_000);
    let (got, want) = heard(&mut app, &[0]).await;
    assert_eq!(got, want, "the solo of a lane that is here");
    let given = {
        let id = id.clone();
        in_frame(&mut app, move |host| {
            host.give_stem(&id, STEMS[2], wav(2, FRAMES))
        })
    };
    heard(&mut app, &[0]).await;
    assert_eq!(given.await, Ok(()));
    let status = app.status.clone();
    let head = params(&app).playhead();
    assert_eq!(here(&mut app), [true, true, true, false, false, false]);
    let after = params(&app);
    assert_eq!(
        (after.playhead(), head > 20_000),
        (head, true),
        "the position"
    );
    assert!(after.playing.load(Relaxed), "the play state");
    assert_eq!(after.loop_region(), Some((20_000, 90_000)));
    assert_eq!(after.tempo(), 0.75);
    assert!(after.chipmunk.load(Relaxed), "the kind of the tempo");
    let muted = [0, 1, 2, 3].map(|k| after.is_muted(k));
    let soloed = [0, 1, 2, 3].map(|k| after.is_soloed(k));
    assert_eq!(muted, [false, true, false, false]);
    assert_eq!(soloed, [true, false, true, false]);
    let volumes = [0, 1, 2, 3].map(|k| after.stems[k].volume.get());
    assert_eq!(volumes, [1.0, 1.0, 0.5, 1.0]);
    assert_eq!(app.status, status, "the status line");
    assert_eq!(seen(&mut app).map(|(load, _, _)| load), Some(load));
    let (got, want) = heard(&mut app, &[0, 2]).await;
    assert_eq!(got, want, "the third stem plays");

    // The last stems: one is short, and one is long.
    for (k, frames) in [(3, FRAMES - 60_000), (4, FRAMES + 60_000), (5, FRAMES)] {
        assert_eq!(give(&mut app, &id, k, frames).await, Ok(()));
    }
    assert_eq!(here(&mut app), [true; 6]);
    assert_eq!(seen(&mut app).map(|(load, _, _)| load), Some(load));
    assert_eq!(app.allowed(), listen::allowed(listen::Grows::No));

    // A rewind plays each lane from frame 0.
    let after = params(&app);
    after.clear_loop();
    for k in 0..6 {
        after.set_muted(k, false);
        after.set_soloed(k, false);
    }
    after.request_seek(0);
    let (got, want) = heard(&mut app, &[0, 1, 2, 3, 4, 5]).await;
    assert_eq!(got, want, "each stem plays");
    assert!(
        params(&app).playhead() < FRAMES as u64 / 2,
        "near the start"
    );
    let song = app.song.clone().expect("a song");
    for k in 0..6 {
        let (left, right) = lane_samples(&song, k).await;
        let mut want = vec![level(k); FRAMES];
        if k == 3 {
            want[FRAMES - 60_000..].fill(0.0);
        }
        assert!(left == want && right == want, "lane {k}");
    }

    // The session opens as any other.
    let stored = store::open_stored(&id).await;
    assert!(
        matches!(&stored, Some(Ok(store::StoredSong::Complete { decoded, .. })) if decoded.frames == FRAMES),
        "the session is complete"
    );
    assert_eq!(store::stored_mix_frames(&id).await, Some(FRAMES));
    let mix: f32 = (0..6).map(level).sum();
    let overview = song.mix_overview.clone().expect("the overview of the mix");
    assert!(
        (overview.columns[0].1 - mix).abs() < 1e-6,
        "its first column"
    );
    end(app).await;
}

/// The lanes draw before the first stem, the song plays with the stems that
/// are here, and a stem that arrives changes nothing else.
#[wasm_bindgen_test]
async fn a_copy_plays_while_its_stems_arrive() {
    six_stems_arrive(MEMORY_PATH_MAX_FRAMES).await;
}

/// A song above the limit of the memory path does the same.
#[wasm_bindgen_test]
async fn a_long_copy_plays_while_its_stems_arrive() {
    six_stems_arrive(FRAMES / 2).await;
}

/// A stem that arrives gives a new player, which starts at the gains of the
/// old one.  So a loud lane that is muted makes no sound, not even a short one.
#[wasm_bindgen_test]
async fn a_stem_that_arrives_never_sounds_a_muted_lane() {
    let mut app = page().await;
    let id = opened(&mut app, &STEMS).await;
    let loud = [0, 1, 2];
    for k in [0, 1, 2, 4] {
        assert_eq!(give(&mut app, &id, k, FRAMES).await, Ok(()));
    }
    here(&mut app);
    for k in loud {
        params(&app).set_muted(k, true);
    }
    params(&app).playing.store(true, Relaxed);
    let (got, want) = heard(&mut app, &[4]).await;
    let given = give(&mut app, &id, 5, FRAMES).await;
    let shown = here(&mut app);
    let first = first_sound(&mut app).await;
    end(app).await;
    assert_eq!(got, want, "the muted lanes are silent before");
    assert_eq!(given, Ok(()));
    assert_eq!(shown, [true, true, true, false, true, true]);
    let most = level(4) + level(5) + 1e-4;
    assert!(first > 0.0, "the song plays on");
    assert!(first <= most, "{first} is louder than {most}");
}

/// One frame can give the last stem two times.  Each call gives `Ok`, and
/// the copy is complete, since the calls change its files one at a time.
#[wasm_bindgen_test]
async fn the_last_stem_given_two_times_in_one_frame_completes_the_copy() {
    let mut app = page().await;
    let id = opened(&mut app, &STEMS[..2]).await;
    assert_eq!(give(&mut app, &id, 0, FRAMES).await, Ok(()));
    let (first, second) = {
        let id = id.clone();
        in_frame(&mut app, move |host| {
            (
                host.give_stem(&id, STEMS[1], wav(1, FRAMES)),
                host.give_stem(&id, STEMS[1], wav(1, FRAMES)),
            )
        })
    };
    let ends = (first.await, second.await);
    let shown = here(&mut app);
    let stored = store::open_stored(&id).await;
    let complete = matches!(stored, Some(Ok(store::StoredSong::Complete { .. })));
    end(app).await;
    assert_eq!(ends, (Ok(()), Ok(())));
    assert_eq!(shown, [true, true]);
    assert!(complete, "the session is complete");
}

/// A page that reloads with three stems shows the others as missing, and
/// they can still arrive.  The list of songs has the key.
#[wasm_bindgen_test]
async fn a_reload_shows_the_missing_stems_of_a_copy() {
    let mut app = page().await;
    let id = opened(&mut app, &STEMS).await;
    for k in [0, 2, 4] {
        assert_eq!(give(&mut app, &id, k, FRAMES).await, Ok(()));
    }
    app.close_song();
    let mut app = page().await;
    let again = {
        let id = id.clone();
        in_frame(&mut app, move |host| host.open_kept(&id))
    };
    assert_eq!(again.await, Ok(()));
    let shown = seen(&mut app).map(|(_, key, here)| (key, here));
    refresh_storage(&app.pending).await;
    let kept = in_frame(&mut app, |host| {
        let kept = host.kept().unwrap_or_default();
        kept.iter()
            .map(|song| (song.id.to_string(), song.copy_of.map(String::from)))
            .collect::<Vec<_>>()
    });
    let fourth = give(&mut app, &id, 1, FRAMES).await;
    let later = here(&mut app);
    end(app).await;
    let key = Some("beachape 1".to_string());
    assert_eq!(
        shown,
        Some((key.clone(), vec![true, false, true, false, true, false]))
    );
    assert_eq!(kept, [(id, key)]);
    assert_eq!(fourth, Ok(()));
    assert_eq!(later, [true, true, true, false, true, false]);
}

/// The status line says that a song came from this browser only if each of
/// its stems is here.
#[wasm_bindgen_test]
async fn the_status_of_an_open_tells_if_each_stem_is_here() {
    let mut app = page().await;
    let id = opened(&mut app, &["drums"]).await;
    here(&mut app);
    let arriving = app.status.clone();
    let given = give(&mut app, &id, 0, FRAMES).await;
    let again = in_frame(&mut app, move |host| host.open_kept(&id)).await;
    here(&mut app);
    let whole = app.status.clone();
    end(app).await;
    assert_eq!((given, again), (Ok(()), Ok(())));
    assert_eq!(arriving, "Opened \"lloyd\".");
    assert_eq!(whole, "Opened \"lloyd\" from this browser.");
}

/// A copy of one stem is complete after it: the stem is the mix file.
#[wasm_bindgen_test]
async fn a_copy_of_one_stem_is_complete_after_it() {
    let mut app = page().await;
    let id = opened(&mut app, &["drums"]).await;
    let before = here(&mut app);
    let given = give(&mut app, &id, 0, FRAMES).await;
    let after = here(&mut app);
    let stored = store::open_stored(&id).await;
    let complete = matches!(stored, Some(Ok(store::StoredSong::Complete { .. })));
    let mix = store::stored_mix_frames(&id).await;
    end(app).await;
    assert_eq!((before, after), (vec![false], vec![true]));
    assert_eq!(given, Ok(()));
    assert!(complete);
    assert_eq!(mix, Some(FRAMES));
}

/// A page that stops after the last stem, before the mix file, leaves a copy
/// that the next open completes.
#[wasm_bindgen_test]
async fn an_open_completes_a_copy_that_a_stop_left_with_each_stem() {
    let mut app = page().await;
    let id = opened(&mut app, &STEMS[..2]).await;
    for k in 0..2 {
        assert_eq!(give(&mut app, &id, k, FRAMES).await, Ok(()));
    }
    app.close_song();
    let path = format!("sessions/{id}/meta");
    let meta = store::test_read(&path).await.expect("a meta");
    let meta = String::from_utf8(meta).expect("text");
    let stopped: String = meta
        .lines()
        .filter(|line| !line.starts_with("mix\t") && !line.starts_with("decoded\t"))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_ne!(stopped, meta, "the copy was complete");
    store::test_write(&path, stopped.as_bytes())
        .await
        .expect("planted");
    store::test_remove(&format!("sessions/{id}/mix.f32")).await;
    let before = store::stored_mix_frames(&id).await;
    let mut app = page().await;
    let again = {
        let id = id.clone();
        in_frame(&mut app, move |host| host.open_kept(&id))
    };
    let again = again.await;
    let shown = here(&mut app);
    let stored = store::open_stored(&id).await;
    let complete = matches!(stored, Some(Ok(store::StoredSong::Complete { .. })));
    let mix = store::stored_mix_frames(&id).await;
    end(app).await;
    assert_eq!(before, None, "no mix after the stop");
    assert_eq!(again, Ok(()));
    assert_eq!(shown, [true, true]);
    assert!(complete);
    assert_eq!(mix, Some(FRAMES));
}

/// A stem that cannot be decoded gives `Err` and leaves the lane missing,
/// with no file, and the extension can give it again.  So does a stem that
/// the song does not have.  A stem that is here stays.
#[wasm_bindgen_test]
async fn a_stem_that_cannot_be_decoded_can_be_given_again() {
    let mut app = page().await;
    let id = opened(&mut app, &STEMS).await;
    let give_blob = |app: &mut StemApp, stem: &'static str, file: web_sys::Blob| {
        let id = id.clone();
        in_frame(app, move |host| host.give_stem(&id, stem, file))
    };
    let bad = give_blob(&mut app, "drums", ct_blob(b"not audio, acme")).await;
    let other = give_blob(&mut app, "original", wav(0, 10)).await;
    let missing = here(&mut app);
    let files = names(&format!("sessions/{id}/src")).await;
    let decoded = names(&format!("sessions/{id}/decoded")).await;
    let encoded = in_frame(&mut app, |host| host.encode(0, LaneFormat::Flac, "a.flac")).await;
    let good = give(&mut app, &id, 0, FRAMES).await;
    let again = give_blob(&mut app, "drums", ct_blob(b"not audio, acme")).await;
    let after = here(&mut app);
    end(app).await;
    assert!(bad.is_err(), "{bad:?}");
    assert!(other.is_err(), "{other:?}");
    assert_eq!(missing, [false; 6]);
    assert_eq!(files.unwrap_or_default(), "", "no file in src/");
    assert_eq!(decoded.unwrap_or_default(), "", "no part file");
    assert_eq!(encoded, Err("The stem did not arrive.".into()));
    assert_eq!((good, again), (Ok(()), Ok(())));
    assert_eq!(after, [true, false, false, false, false, false]);
}

/// A decode worker that does not start ends the call, and the stem can be
/// given again.
#[wasm_bindgen_test]
async fn a_stem_with_no_decode_worker_gives_an_error() {
    let mut app = page().await;
    let id = opened(&mut app, &STEMS).await;
    app.decoder = decoder::DecodeClient::new("./no-such-decode-worker.js");
    // A part file as a worker that stops leaves it.
    let decoded = format!("sessions/{id}/decoded");
    store::test_write(&format!("{decoded}/0.f32.decode.part"), b"half")
        .await
        .expect("planted");
    let given = give(&mut app, &id, 0, FRAMES).await;
    let left = names(&decoded).await;
    let missing = here(&mut app);
    end(app).await;
    assert!(given.is_err(), "{given:?}");
    assert_eq!(left.as_deref(), Some(""), "no part file");
    assert_eq!(missing, [false; 6]);
}

/// A "Forget" during a `give_stem` waits for it, and leaves no folder of the
/// song, also with a stem that waits behind the first.
#[wasm_bindgen_test]
async fn a_forget_during_a_give_leaves_no_folder() {
    let mut app = page().await;
    let id = opened(&mut app, &STEMS).await;
    let (first, second) = {
        let id = id.clone();
        in_frame(&mut app, move |host| {
            (
                host.give_stem(&id, "drums", wav(0, FRAMES)),
                host.give_stem(&id, "bass", wav(1, FRAMES)),
            )
        })
    };
    let forgotten = store::forget(&id).await;
    let left = names(&format!("sessions/{id}")).await;
    let (first, second) = (first.await, second.await);
    let late = give(&mut app, &id, 2, FRAMES).await;
    let after = names(&format!("sessions/{id}")).await;
    end(app).await;
    assert!(forgotten);
    assert_eq!((left, after), (None, None), "no folder");
    assert_eq!((first, second), (Ok(()), Ok(())), "they ended first");
    assert!(late.is_err(), "{late:?}");
}

/// A delete of all data during a `give_stem` ends it, and leaves no folder.
/// Later calls are refused, as they are during a capture.
#[wasm_bindgen_test]
async fn a_delete_of_all_data_during_a_give_leaves_no_folder() {
    let mut app = page().await;
    let id = opened(&mut app, &STEMS).await;
    app.listen = ListenStage::Starting(listen::Source::Tab);
    let capture = give(&mut app, &id, 0, FRAMES).await;
    let copy = new_copy(&STEMS);
    let copy_in_capture = in_frame(&mut app, move |host| host.open_copy(copy)).await;
    app.listen = ListenStage::Closed;
    let (first, second) = {
        let id = id.clone();
        in_frame(&mut app, move |host| {
            (
                host.give_stem(&id, "drums", wav(0, FRAMES)),
                host.give_stem(&id, "bass", wav(1, FRAMES)),
            )
        })
    };
    // The first write runs.
    sleep(1).await;
    app.prepare_reset();
    store::close().await;
    store::test_wipe().await;
    let ends = (first.await, second.await);
    let late = give(&mut app, &id, 2, FRAMES).await;
    let copy = new_copy(&STEMS);
    let late_copy = in_frame(&mut app, move |host| host.open_copy(copy)).await;
    let left = names("sessions").await;
    store::test_reopen();
    end(app).await;
    let listening = listen::LISTENING_HOVER.to_string();
    assert_eq!(capture, Err(listening.clone()));
    assert_eq!(copy_in_capture, Err(listening));
    assert!(ends.0.is_err() && ends.1.is_err(), "{ends:?}");
    let deleting = "The page resets now.".to_string();
    assert_eq!(late, Err(deleting.clone()));
    assert_eq!(late_copy, Err(deleting));
    assert_eq!(left, None, "no folder");
}

/// A delete of all data that meets the last stem ends the call with `Err`,
/// also when the stem is in its file.
#[wasm_bindgen_test]
async fn a_delete_of_all_data_ends_the_give_of_the_last_stem() {
    let mut app = page().await;
    let id = opened(&mut app, &["drums"]).await;
    assert_eq!(give(&mut app, &id, 0, FRAMES).await, Ok(()));
    // As a stop before the end of the last stem left it.
    let path = format!("sessions/{id}/meta");
    let meta = store::test_read(&path).await.expect("a meta");
    let meta = String::from_utf8(meta).expect("text");
    let stopped: String = meta
        .lines()
        .filter(|line| !line.starts_with("decoded\t"))
        .map(|line| format!("{line}\n"))
        .collect();
    store::test_write(&path, stopped.as_bytes())
        .await
        .expect("planted");
    let given = {
        let id = id.clone();
        in_frame(&mut app, move |host| {
            host.give_stem(&id, "drums", wav(0, FRAMES))
        })
    };
    app.prepare_reset();
    let given = given.await;
    end(app).await;
    assert_ne!(stopped, meta, "the copy was complete");
    assert!(given.is_err(), "{given:?}");
}

/// An `open_copy` that ends with `Err` leaves no session: one with a wrong
/// stem, and one that a newer open replaced.
#[wasm_bindgen_test]
async fn a_copy_that_does_not_open_leaves_no_session() {
    store::test_wipe().await;
    let mut app = page().await;
    let wrong = new_copy(&["mix"]);
    let wrong = in_frame(&mut app, move |host| host.open_copy(wrong)).await;
    app.opening = None;
    let copy = new_copy(&STEMS);
    let replaced = in_frame(&mut app, move |host| host.open_copy(copy));
    app.next_open();
    let replaced = replaced.await;
    let left = names("sessions").await;
    end(app).await;
    assert!(wrong.is_err(), "{wrong:?}");
    assert_eq!(replaced, Err("Another song opened.".into()));
    assert_eq!(left.unwrap_or_default(), "", "no session");
}

/// A stem that comes while its song opens waits for the song, since the
/// open can have read the files before it.  An arrival for a song that
/// does not show and does not open goes away.
#[wasm_bindgen_test]
async fn a_stem_that_comes_during_the_open_of_its_song_waits() {
    let mut app = page().await;
    let id = opened(&mut app, &STEMS).await;
    seen(&mut app);
    app.close_song();
    let guard = store::OpenGuard::new(&id);
    let given = give(&mut app, &id, 0, FRAMES).await;
    seen(&mut app);
    let waits = app.pending.borrow().arrivals.len();
    drop(guard);
    seen(&mut app);
    let gone = app.pending.borrow().arrivals.len();
    end(app).await;
    assert_eq!(given, Ok(()));
    assert_eq!((waits, gone), (1, 0));
}

/// An open of a song of today writes no key and no last use, and an open of
/// a copy writes its last use.
#[wasm_bindgen_test]
async fn only_a_copy_has_a_key_and_a_last_use() {
    store::test_wipe().await;
    let mut app = page().await;
    let song = store::save_sources(&[("acme.wav".into(), wav(0, FRAMES))], 44_100)
        .await
        .expect("saved");
    let copy = opened(&mut app, &STEMS).await;
    let used = format!("sessions/{copy}/used");
    store::test_remove(&used).await;
    for id in [&song, &copy] {
        let id = id.clone();
        let opened = in_frame(&mut app, move |host| host.open_kept(&id)).await;
        assert_eq!(opened, Ok(()));
        seen(&mut app);
    }
    let files = names(&format!("sessions/{song}")).await;
    let used = store::test_read(&used).await;
    let kept = in_frame(&mut app, |host| host.song().map(|s| s.copy_of.is_some()));
    end(app).await;
    assert_eq!(
        files.as_deref(),
        Some("meta mix.f32 overviews src"),
        "the files of today"
    );
    let ms = used.and_then(|b| String::from_utf8(b).ok()?.parse::<f64>().ok());
    assert!(ms.is_some_and(|ms| (js_sys::Date::now() - ms).abs() < 60_000.0));
    assert_eq!(kept, Some(true));
}

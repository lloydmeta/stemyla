//! Browser tests of the page's side of a separation while a capture grows
//! (Step 5 of `plans/completed/listen-along-m2.md`).  A real capture runs with
//! the fake writer.  The separation worker is the page's `Separator` with
//! a spy on its posts, and the test delivers the worker's replies.

use super::*;
use crate::separator::Separator;
use crate::{JobStage, ListenStage, StemApp, StemsGo, forget_enabled};
use eframe::egui;
use stem_protocol::{Mix, Reply, Request, ToWorker};

#[wasm_bindgen(inline_js = r#"
export function sp_spy(worker) {
  const posts = [];
  worker.postMessage = (data) => { posts.push(data); };
  return posts;
}
export function sp_deliver(worker, data) {
  worker.dispatchEvent(new MessageEvent("message", { data }));
}
"#)]
extern "C" {
    fn sp_spy(worker: &web_sys::Worker) -> js_sys::Array;
    fn sp_deliver(worker: &web_sys::Worker, data: &JsValue);
}

pub(super) const NAME: &str = "Tab capture 2026-11-29 10-00";
/// The stems that the worker writes, in its order.
pub(super) use stem_protocol::STEMS;

/// An app with the model ready, room in browser storage, and a spy on its
/// posts to the separation worker.
pub(super) fn ready_app() -> (StemApp, js_sys::Array) {
    let mut sep = Separator::new(egui::Context::default()).expect("a worker");
    // The test page has no worker script, so its error would stop it.
    sep.worker().set_onerror(None);
    sep.model_ready = true;
    sep.model_loading = false;
    let posts = sp_spy(sep.worker());
    let mut app = StemApp {
        want_device: false,
        ..StemApp::default()
    };
    app.separator = Some(sep);
    app.usage = (0.0, 1e12);
    (app, posts)
}

/// The requests that the page posted.
pub(super) fn requests(posts: &js_sys::Array) -> Vec<Request> {
    posts
        .iter()
        .map(|data| ToWorker::from_js(&data).expect("a request").request)
        .collect()
}

/// Each `capture_grow` posted: (session, frames, end).
pub(super) fn grows(posts: &js_sys::Array) -> Vec<(Option<String>, usize, bool)> {
    requests(posts)
        .into_iter()
        .filter_map(|r| match r {
            Request::CaptureGrow {
                session,
                frames,
                end,
                ..
            } => Some((session, frames, end)),
            _ => None,
        })
        .collect()
}

/// The capture separations posted.
pub(super) fn capture_separations(posts: &js_sys::Array) -> usize {
    requests(posts)
        .iter()
        .filter(|r| {
            matches!(
                r,
                Request::Separate {
                    mix: Mix::Capture { .. },
                    session: None
                }
            )
        })
        .count()
}

/// Delivers a reply of the worker to the app's separator.
pub(super) fn deliver(app: &StemApp, reply: Reply) {
    let sep = app.separator.as_ref().expect("a separator");
    sp_deliver(sep.worker(), &reply.to_js().0);
}

/// The worker's last `stored` of `frames` and its `done`.
pub(super) fn deliver_stored_and_done(app: &StemApp, frames: usize) {
    deliver(
        app,
        Reply::Stored {
            frames,
            len: frames,
            stems: STEMS.iter().map(|n| n.to_string()).collect(),
            peaks: stem_protocol::Peaks::Unusable(stem_protocol::Peaks::NO_FIELD.into()),
        },
    );
    deliver(app, Reply::Done { secs: 2.0 });
}

/// One egui frame of the app, in the order of `update`.
pub(super) fn frame(app: &mut StemApp) {
    let ctx = egui::Context::default();
    app.poll_separator(&ctx);
    app.apply_inbox(&ctx);
    app.listen_dialog(&ctx);
}

/// Runs frames every 20 ms until `done` holds, at most 10 s.
pub(super) async fn frames_until(app: &mut StemApp, done: impl Fn(&StemApp) -> bool) -> bool {
    for _ in 0..500 {
        frame(app);
        if done(app) {
            return true;
        }
        lt_sleep(20).await;
    }
    false
}

/// The worker's `.part` file of each stem of a capture of `frames`, in
/// session `id`.
pub(super) async fn plant_parts(id: &str, frames: usize) {
    for (k, name) in STEMS.iter().enumerate() {
        let level = 0.05 * (k + 1) as f32;
        let wave: Vec<f32> = (0..frames)
            .map(|i| level * (0.01 * i as f32).sin())
            .collect();
        let wav = engine::wav::encode_pcm16(&wave, &wave, RATE);
        let path = format!("sessions/{id}/stems/{name}.wav.part");
        store::test_write(&path, &wav).await.expect("planted");
    }
}

/// Session `id`'s `meta`.
pub(super) async fn meta_of(id: &str) -> crate::store_meta::Meta {
    store::list()
        .await
        .into_iter()
        .find(|(got, _)| got == id)
        .map(|(_, meta)| meta)
        .unwrap_or_default()
}

/// A capture of a tone of `frames`, with the feed of the app's click, and
/// its stop after the source ends.  No egui frame runs, as in a hidden
/// tab.  `None` after a skip, where the browser holds the audio back
/// (TD-96).
async fn capture_with_feed(app: &mut StemApp, frames: usize) -> Option<(Running, Finished)> {
    let feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    assert!(feed.is_some(), "the click posts the capture's separation");
    let (left, right) = tone(frames, 0.25);
    let source = running_source(&left, &right).await?;
    let mut with_feed = options(usize::MAX, usize::MAX);
    with_feed.feed = feed;
    // M3: the page gives a growing song's capture its link.
    with_feed.link = app.capture_link().cloned();
    let running = capture(&source, with_feed).await;
    lt_play(&source);
    let ended = source_ended(&source, frames).await;
    lt_sleep(200).await;
    running.stop();
    let done = finished(&running).await;
    lt_close(&source).await;
    ended.came().then_some((running, done))
}

/// With the model ready and room, the click of "A browser tab" posts the
/// separation of the capture: the job slot is taken, "Separate 6 stems" is
/// off, the job is on the storage path, and the worker runs.  With no
/// model, or with less room than 10 minutes of capture need, it posts
/// nothing.
#[wasm_bindgen_test]
fn the_click_posts_the_capture_separation_only_with_the_model_and_room() {
    let (mut app, posts) = ready_app();
    app.listen = ListenStage::Starting(crate::listen::Source::Tab);
    let feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    assert!(feed.is_some());
    assert_eq!(capture_separations(&posts), 1, "{:?}", requests(&posts));
    let job = app.separating.as_ref().expect("the job slot is taken");
    assert!(job.is_capture());
    assert_eq!(job.stage, JobStage::Storage);
    assert!(app.separator.as_ref().is_some_and(|s| s.running));
    assert!(!crate::separate_enabled(
        app.separating.is_some(),
        app.reading_stems,
        app.listening()
    ));
    assert!(!crate::listen::listen_enabled(
        false,
        false,
        app.separating.is_some()
    ));
    drop(feed);

    let (mut no_model, posts) = ready_app();
    if let Some(sep) = no_model.separator.as_mut() {
        sep.model_ready = false;
    }
    assert!(
        no_model
            .begin_capture_separation(NAME, crate::listen::Source::Tab)
            .is_none()
    );
    assert_eq!(posts.length(), 0, "no model, no post");
    assert!(no_model.separating.is_none());

    let (mut no_room, posts) = ready_app();
    let need = crate::capture_room_needs(crate::listen::CAPTURE_ROOM_FRAMES);
    no_room.usage = (1e9, 1e9 + need - 1.0);
    assert!(
        no_room
            .begin_capture_separation(NAME, crate::listen::Source::Tab)
            .is_none()
    );
    assert_eq!(posts.length(), 0, "too little room, no post");
    // Finding 1-2 of review round 1: the page says so.
    assert_eq!(
        no_room.status,
        "Browser storage has no room for the stems while listening.  Press Separate 6 stems after the stop."
    );
    assert_eq!(no_room.status, crate::listen::NO_ROOM_TEXT);
    let (mut stopped, posts) = ready_app();
    // Finding 1-8 of review round 1: the worker stopped.
    if let Some(sep) = stopped.separator.as_mut() {
        sep.stopped = Some("its script did not load".into());
    }
    assert!(
        stopped
            .begin_capture_separation(NAME, crate::listen::Source::Tab)
            .is_none()
    );
    assert_eq!(posts.length(), 0, "a stopped worker, no post");
    assert!(stopped.separating.is_none(), "a stopped worker, no job");
    no_room.usage = (1e9, 1e9 + need);
    assert!(
        no_room
            .begin_capture_separation(NAME, crate::listen::Source::Tab)
            .is_some()
    );
}

/// A feed that drops with no end, as after a cancelled pick, and a capture
/// that does not start, each post one end with no session.
#[wasm_bindgen_test]
async fn a_dropped_feed_or_a_capture_that_does_not_start_cancels() {
    let (mut app, posts) = ready_app();
    drop(app.begin_capture_separation(NAME, crate::listen::Source::Tab));
    assert_eq!(grows(&posts), vec![(None, 0, true)], "a cancelled pick");

    let (mut app, posts) = ready_app();
    let mut with_feed = options(usize::MAX, usize::MAX);
    with_feed.feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let started = start(context(), lt_video_stream(), with_feed).await;
    assert!(started.is_err(), "a stream with no sound does not start");
    assert_eq!(grows(&posts), vec![(None, 0, true)], "a failed start");
}

/// Each written block posts one `capture_grow` with the frames that the
/// file holds, and the first one names the session.  The stop posts one
/// end with the final frames.  Each is a post with no reply: the worker
/// here never replies, and the blocks go on.
#[wasm_bindgen_test]
async fn each_block_posts_one_grow_and_the_stop_one_end() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, posts) = ready_app();
    let Some((_, done)) = capture_with_feed(&mut app, RATE as usize).await else {
        return;
    };
    let session = kept(&done);
    let folder = store::session_folder(&session);
    let all = grows(&posts);
    assert!(all.len() >= 2, "grows and an end: {all:?}");
    let (end, growth) = all.split_last().expect("grows and an end");
    // M4: the end takes each frame written, also the zeros after the sound,
    // which the kept song leaves out.
    assert_eq!(end, &(Some(folder.clone()), done.written, true), "{all:?}");
    assert!(done.frames < done.written, "the zeros after the source");
    assert!(growth.len() >= 5, "a grow for each block: {all:?}");
    let mut last = 0;
    for (named, frames, is_end) in growth {
        assert_eq!(named.as_deref(), Some(folder.as_str()), "{all:?}");
        assert!(!is_end);
        assert!(
            *frames > last && frames - last <= 4_096,
            "one block of at most 4,096 frames after the last: {all:?}"
        );
        last = *frames;
    }
    assert_eq!(last, done.written, "the last grow holds the whole file");
    store::test_wipe().await;
}

/// A capture of silence posts one end with no session.  A failed write
/// posts one end with the frames that the file holds before it.
#[wasm_bindgen_test]
async fn a_silent_capture_cancels_and_a_failed_write_ends_with_its_frames() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, posts) = ready_app();
    let zeros = vec![0.0f32; RATE as usize / 2];
    let mut with_feed = options(usize::MAX, usize::MAX);
    with_feed.feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let Some((_, done)) = play_through(&zeros, &zeros, with_feed).await else {
        return;
    };
    assert_eq!(done.session, None);
    assert_eq!(grows(&posts), vec![(None, 0, true)], "silence cancels");

    store::test_wipe().await;
    let (_guard, _seen) = scripted(Script::FailAt(3), Rc::new(Cell::new(false)));
    let (mut app, posts) = ready_app();
    let (left, right) = tone(RATE as usize, 0.25);
    let mut with_feed = options(usize::MAX, usize::MAX);
    with_feed.feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let Some((_, done)) = play_through(&left, &right, with_feed).await else {
        return;
    };
    assert_eq!(done.stop, Stop::WriteFailed);
    let session = kept(&done);
    let all = grows(&posts);
    let end = all.last().cloned();
    assert_eq!(
        end,
        Some((Some(store::session_folder(&session)), done.written, true)),
        "{all:?}"
    );
    assert!(done.frames > 0, "blocks before the failure");
    crate::writer::end_test_client();

    // Outside review of the PR, O1: a part-written block makes the file
    // longer than its whole blocks, so the stems would be shorter than the
    // kept song.  The separation is cancelled.
    store::test_wipe().await;
    let (_guard, _seen) = scripted(Script::PartAt(3), Rc::new(Cell::new(false)));
    let (mut app, posts) = ready_app();
    let (left, right) = tone(RATE as usize, 0.25);
    let mut with_feed = options(usize::MAX, usize::MAX);
    with_feed.feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let Some((_, done)) = play_through(&left, &right, with_feed).await else {
        return;
    };
    assert_eq!(done.stop, Stop::WriteFailed);
    kept(&done);
    let all = grows(&posts);
    assert_eq!(
        all.last().cloned(),
        Some((None, 0, true)),
        "a part-written block cancels the separation: {all:?}"
    );
    crate::writer::end_test_client();
    store::test_wipe().await;
}

/// Review round 10, finding 10-7: a part-written block of a growing song
/// cancels the capture's separation.  The worker's error of the cancel
/// fails the link.  Then the stop opens the kept song by M2's path, with
/// no stems.
#[wasm_bindgen_test]
async fn a_part_written_block_of_a_growing_song_opens_it_with_no_stems() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (_guard, _seen) = scripted(Script::PartAt(3), Rc::new(Cell::new(false)));
    let (mut app, posts) = ready_app();
    let (left, right) = tone(RATE as usize, 0.25);
    let mut with_feed = options(usize::MAX, usize::MAX);
    with_feed.feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    // M3: the page gives a growing song's capture its link.
    with_feed.link = app.capture_link().cloned();
    let link = super::growing::link(&app);
    let shown = app.song_serial;
    let Some((running, done)) = play_through(&left, &right, with_feed).await else {
        return;
    };
    assert_eq!(done.stop, Stop::WriteFailed);
    let session = kept(&done);
    let all = grows(&posts);
    assert_eq!(
        all.last().cloned(),
        Some((None, 0, true)),
        "a part-written block cancels the separation: {all:?}"
    );
    assert!(!link.core.failed(), "a failure before the worker's error");
    deliver(
        &app,
        Reply::Error {
            of: stem_protocol::kind::SEPARATE.into(),
            text: stem_protocol::CAPTURE_KEPT_NOTHING.into(),
            path: None,
        },
    );
    assert!(link.core.failed(), "the worker's error fails the link");
    app.listen = ListenStage::Running(running);
    // Review round 11, finding 11-1: M2's path ends the growing song and
    // starts the open in the stop's frame.  M3's path decodes first.
    frame(&mut app);
    assert!(app.growing.is_none(), "M2's path ends the growing song");
    assert!(app.opening.is_some(), "M2's path opens the kept song");
    let opened = frames_until(&mut app, |a| {
        a.growing.is_none()
            && a.opening.is_none()
            && a.separating.is_none()
            && a.session.as_deref() == Some(session.as_str())
    })
    .await;
    assert!(opened, "the kept song opens: {}", app.status);
    assert_ne!(
        app.song_serial, shown,
        "M2's open replaces the growing song"
    );
    let lanes = super::growing::names(&app);
    assert!(!lanes.is_empty(), "the kept song's lanes");
    assert!(
        !lanes.contains(&"bass".to_string()),
        "no stem lanes: {lanes:?}"
    );
    assert!(
        app.status.contains(WRITE_FAILED_TEXT),
        "the status says why the capture stopped: {}",
        app.status
    );
    crate::writer::end_test_client();
    store::test_wipe().await;
}

/// The stop while the app's tab is hidden: the start of the capture, its
/// end and the capture's `done` all come before the first egui frame
/// after the stop.  That frame writes the stems into the capture's `meta`,
/// while another song is open.  Forget of the capture is off until its
/// job ends.
#[wasm_bindgen_test]
async fn a_stop_in_a_hidden_tab_keeps_the_stems_with_the_capture() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, _posts) = ready_app();
    app.load_demo();
    let shown = app.song_serial;
    let Some((running, done)) = capture_with_feed(&mut app, RATE as usize).await else {
        return;
    };
    let session = kept(&done);
    assert_eq!(
        app.separating.as_ref().map(|j| j.destination(0, None)),
        Some(StemsGo::Discarded),
        "no frame has run, so the job has no session yet"
    );
    plant_parts(&session, done.frames).await;
    app.pending.borrow_mut().listen_started = Some(Ok(running));
    deliver_stored_and_done(&app, done.frames);
    frame(&mut app);
    // M3: the growing song is shown from the click.
    let shown = shown + 1;
    assert_eq!(app.song_serial, shown, "the growing song is still shown");
    let kept_stems = async {
        for _ in 0..250 {
            if !meta_of(&session).await.stems.is_empty() {
                return true;
            }
            lt_sleep(20).await;
        }
        false
    };
    assert!(kept_stems.await, "the capture's meta lists its stems");
    let meta = meta_of(&session).await;
    assert_eq!(meta.stems.len(), 6, "{:?}", meta.stems);
    assert!(app.separating.is_none(), "the job ended");
    assert!(forget_enabled(&session, app.separating.as_ref(), false));
    // M3: after its stop, the capture stays the open song, with the same
    // player and its stems.
    let ended = frames_until(&mut app, |a| a.growing.is_none()).await;
    assert!(ended, "the growing song ended: {}", app.status);
    assert_eq!(app.song_serial, shown, "no open after the stop");
    assert_eq!(app.song.as_ref().map(|s| s.lanes.len()), Some(7));
    store::test_wipe().await;
}

/// After the stop, Forget of the capture is off until its job ends.
#[wasm_bindgen_test]
async fn forget_of_the_capture_is_off_until_its_job_ends() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, _posts) = ready_app();
    let Some((running, done)) = capture_with_feed(&mut app, RATE as usize).await else {
        return;
    };
    let session = kept(&done);
    app.listen = ListenStage::Running(running);
    frame(&mut app);
    assert!(
        matches!(app.listen, ListenStage::Closed),
        "the stop's open runs"
    );
    assert!(!forget_enabled(&session, app.separating.as_ref(), false));
    plant_parts(&session, done.frames).await;
    deliver_stored_and_done(&app, done.frames);
    frame(&mut app);
    assert!(app.separating.is_none());
    assert!(forget_enabled(&session, app.separating.as_ref(), false));
    frames_until(&mut app, |a| a.opening.is_none() && !a.reading_stems).await;
    store::test_wipe().await;
}

/// When the job's `done` comes, by the stop's open: before it, while it
/// decodes, or after it.
#[derive(Clone, Copy, Debug)]
enum DoneAt {
    Before,
    During,
    After,
}

/// After the stop, the capture opens with its stems, for each time of the
/// job's `done`.  The open clears `opening`, so the Storage menu's "Open"
/// buttons come back, and it makes the capture current, so a reload
/// restores it.  The `meta` then lists the stems.
#[wasm_bindgen_test]
async fn the_capture_opens_with_its_stems_whenever_done_comes() {
    if held_back_by_the_browser().await {
        return;
    }
    for at in [DoneAt::Before, DoneAt::During, DoneAt::After] {
        store::test_wipe().await;
        let (mut app, _posts) = ready_app();
        let Some((running, done)) = capture_with_feed(&mut app, RATE as usize).await else {
            return;
        };
        let session = kept(&done);
        plant_parts(&session, done.frames).await;
        app.listen = ListenStage::Running(running);
        if matches!(at, DoneAt::Before) {
            deliver_stored_and_done(&app, done.frames);
        }
        frame(&mut app);
        // M3: the stop opens nothing; the capture is the open song.
        assert_eq!(app.opening, None, "{at:?}: the stop opens nothing");
        assert_eq!(app.session.as_deref(), Some(session.as_str()), "{at:?}");
        if matches!(at, DoneAt::During) {
            deliver_stored_and_done(&app, done.frames);
        }
        if matches!(at, DoneAt::After) {
            for _ in 0..10 {
                frame(&mut app);
                lt_sleep(20).await;
            }
            assert!(app.growing.is_some(), "{at:?}: the end waits for done");
            deliver_stored_and_done(&app, done.frames);
        }
        let with_stems = frames_until(&mut app, |a| {
            a.growing.is_none()
                && a.separating.is_none()
                && !a.reading_stems
                && a.song.as_ref().is_some_and(|s| s.lanes.len() >= 7)
        })
        .await;
        let lanes = app.song.as_ref().map_or(0, |s| s.lanes.len());
        assert!(
            with_stems,
            "{at:?}: the stems show: {lanes} lanes, {}",
            app.status
        );
        let meta = meta_of(&session).await;
        assert_eq!(meta.stems.len(), 6, "{at:?}: {:?}", meta.stems);
        let current = store::test_read("sessions/current")
            .await
            .unwrap_or_default();
        assert_eq!(
            String::from_utf8_lossy(&current).trim(),
            session,
            "{at:?}: a reload restores the capture"
        );
    }
    store::test_wipe().await;
}

/// `unstored` of the capture's job leaves the capture listening, frees
/// the job slot, and the status row says so.  After the stop, the open's
/// status line says so too, and the session keeps its files.
#[wasm_bindgen_test]
async fn unstored_of_the_capture_leaves_it_listening_and_says_so() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, _posts) = ready_app();
    let feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let (left, right) = tone(2 * RATE as usize, 0.25);
    let Some(source) = running_source(&left, &right).await else {
        return;
    };
    let mut with_feed = options(usize::MAX, usize::MAX);
    with_feed.feed = feed;
    // M3: the page gives a growing song's capture its link.
    with_feed.link = app.capture_link().cloned();
    let running = capture(&source, with_feed).await;
    lt_play(&source);
    app.listen = ListenStage::Running(running.clone());
    lt_sleep(300).await;
    deliver(
        &app,
        Reply::Unstored {
            text: "QuotaExceededError: full".into(),
        },
    );
    frame(&mut app);
    assert!(app.separating.is_none(), "the job slot is free");
    assert_eq!(
        app.capture_unstored.as_deref(),
        Some("QuotaExceededError: full")
    );
    assert!(running.finished().is_none(), "the capture goes on");
    assert!(matches!(app.listen, ListenStage::Running(_)));
    let ended = source_ended(&source, left.len()).await;
    running.stop();
    let done = finished(&running).await;
    lt_close(&source).await;
    if !ended.came() {
        return;
    }
    let session = kept(&done);
    let opened = frames_until(&mut app, |a| {
        a.opening.is_none() && a.session.as_deref() == Some(session.as_str())
    })
    .await;
    assert!(opened, "the capture opened: {}", app.status);
    assert!(
        app.status.contains(&crate::listen::unstored_text(
            "QuotaExceededError: full",
            false
        )),
        "{}",
        app.status
    );
    // The note after the stop has no "Listening goes on." (finding 4-1 of
    // review round 4).  Another note can follow it, so not `ends_with`.
    assert!(
        !app.status.contains("Listening goes on"),
        "the note after the stop: {}",
        app.status
    );
    assert!(
        listed().await.contains(&session),
        "the session stays, with its files"
    );
    store::test_wipe().await;
}

/// The job of a capture that kept nothing ends with no status text of its
/// own: M1's text stays.
#[wasm_bindgen_test]
fn an_error_of_a_capture_that_kept_nothing_sets_no_status() {
    let (mut app, _posts) = ready_app();
    let feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    app.status = NOTHING_CAPTURED_TEXT.into();
    deliver(
        &app,
        Reply::Error {
            of: stem_protocol::kind::SEPARATE.into(),
            text: stem_protocol::CAPTURE_KEPT_NOTHING.into(),
            path: None,
        },
    );
    app.poll_separator(&egui::Context::default());
    assert!(app.separating.is_none());
    assert_eq!(app.status, NOTHING_CAPTURED_TEXT);
    drop(feed);
}

/// Finding 1-7 of review round 1: a capture whose first block fails wrote
/// no frame, so it kept nothing.  It posts a cancel, not an end of 0
/// frames that names the session.
#[wasm_bindgen_test]
async fn a_capture_that_wrote_no_frame_cancels() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (_guard, _seen) = scripted(Script::FailAt(0), Rc::new(Cell::new(false)));
    let (mut app, posts) = ready_app();
    let (left, right) = tone(RATE as usize / 2, 0.25);
    let mut with_feed = options(usize::MAX, usize::MAX);
    with_feed.feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    let Some((_, done)) = play_through(&left, &right, with_feed).await else {
        return;
    };
    assert_eq!(done.stop, Stop::WriteFailed);
    assert_eq!(done.frames, 0, "no frame was written");
    assert_eq!(grows(&posts), vec![(None, 0, true)], "a cancel");
    crate::writer::end_test_client();
    store::test_wipe().await;
}

/// Finding 1-9 of review round 1: `unstored` of a capture's job after the
/// stop and the open.  The status line says that the stems are not kept.
/// The session keeps its mix file and its `mix` line, no separation is
/// posted again, and the job slot is free.
#[wasm_bindgen_test]
async fn unstored_after_the_stop_keeps_the_mix_and_says_so() {
    if held_back_by_the_browser().await {
        return;
    }
    store::test_wipe().await;
    let (mut app, posts) = ready_app();
    let Some((running, done)) = capture_with_feed(&mut app, RATE as usize).await else {
        return;
    };
    let session = kept(&done);
    app.listen = ListenStage::Running(running);
    // M3: the capture is the open song; its stop decodes with no open.
    let named = frames_until(&mut app, |a| a.session.as_deref() == Some(session.as_str())).await;
    assert!(named, "the capture is the open song: {}", app.status);
    let mix = vec![0u8; 8 * done.frames];
    store::test_write(&store::mix_path(&session), &mix)
        .await
        .expect("planted");
    let mut meta = meta_of(&session).await;
    meta.mix = Some((done.frames, crate::store_meta::MIX_FORMAT.into()));
    store::test_write(
        &format!("sessions/{session}/meta"),
        meta.to_text().as_bytes(),
    )
    .await
    .expect("planted");
    let posted = posts.length();
    deliver(
        &app,
        Reply::Unstored {
            text: "QuotaExceededError: full".into(),
        },
    );
    frame(&mut app);
    lt_sleep(300).await;
    frame(&mut app);
    assert_eq!(
        app.status,
        crate::listen::unstored_text("QuotaExceededError: full", false)
    );
    assert!(app.separating.is_none(), "the job slot is free");
    assert_eq!(posts.length(), posted, "no separation is posted again");
    assert_eq!(
        store::test_read(&store::mix_path(&session))
            .await
            .map(|b| b.len()),
        Some(mix.len()),
        "the mix file stays"
    );
    assert_eq!(
        meta_of(&session).await.mix.map(|(frames, _)| frames),
        Some(done.frames),
        "the mix line stays"
    );
    store::test_wipe().await;
}

/// Finding 2-2 of review round 2: a `progress` of the worker carries
/// `behind` to the capture's job, and a later one clears it.
#[wasm_bindgen_test]
fn a_progress_carries_behind_to_the_capture_job() {
    let (mut app, _posts) = ready_app();
    let feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    for behind in [true, false] {
        deliver(
            &app,
            Reply::Progress {
                done: 1,
                total: 4,
                secs: 0.5,
                behind,
            },
        );
        frame(&mut app);
        assert_eq!(
            app.separating.as_ref().map(|j| j.behind()),
            Some(behind),
            "the job after a progress with behind {behind}"
        );
    }
    drop(feed);
}

/// Finding 3-2 of review round 3: `unstored` of a capture's job keeps the
/// worker's reason, such as a read that failed, while the page listens and
/// after the stop.
#[wasm_bindgen_test]
fn unstored_of_a_capture_says_the_reason_of_the_worker() {
    let why = "the capture file could not be read: NotReadableError: x";
    let (mut app, _posts) = ready_app();
    app.listen = ListenStage::Starting(crate::listen::Source::Tab);
    let feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    deliver(&app, Reply::Unstored { text: why.into() });
    frame(&mut app);
    let row = crate::status_row(
        crate::listen::Listening::default(),
        app.separating.as_ref(),
        app.capture_unstored.as_deref(),
    );
    assert!(
        row.warnings().iter().any(|w| w.contains(why)),
        "the status row while listening: {:?}",
        row.warnings()
    );
    drop(feed);

    let (mut app, _posts) = ready_app();
    let feed = app.begin_capture_separation(NAME, crate::listen::Source::Tab);
    deliver(&app, Reply::Unstored { text: why.into() });
    frame(&mut app);
    assert!(
        app.status.contains(why),
        "the status line after the stop: {}",
        app.status
    );
    drop(feed);
}

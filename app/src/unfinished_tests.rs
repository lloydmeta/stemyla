//! Browser tests of `Host::unfinished` (`cargo run -p xtask -- web-test`).
//! Each kind of work shows while it runs, and goes after its end, a failure
//! or a stop.  The test of a whole capture is in `app/src/listen/web/tests.rs`.

use super::decode_tests::{Fake, decode_ends, wav_file};
use super::extension_tests::in_frame;
use super::save_tests::{self, FakeWorker, posted_flac, sv_deliver, sv_links_now, sv_spy_links};
use super::separation_tests::{self, NAMES, finish, sleep};
use super::*;
use extension::Unfinished::{self, *};
use separator::{Event, Separator};
use stem_protocol::Reply;
use stem_protocol::decode::DecodeReply;
use stem_protocol::encode::{EncodeReply, Encoded};
use wasm_bindgen_test::*;

/// What the extension sees in the next frame.  The steps have the order of
/// `StemApp::ui`.
pub(crate) fn work(app: &mut StemApp) -> Vec<Unfinished> {
    let ctx = egui::Context::default();
    app.poll_separator(&ctx);
    app.apply_inbox(&ctx);
    app.poll_encodes(&ctx);
    app.step_save(&ctx);
    let seen = in_frame(app, |host| host.unfinished());
    // A dialog needs a pass of egui.
    if !matches!(app.listen, ListenStage::Asking) {
        app.listen_dialog(&ctx);
    }
    seen
}

/// The answers of the next frames, with no repeats, up to the first one with
/// no work, or for 10 s.  The frames come as fast as the browser gives them.
/// So work that ends before its result is safe ends this before the result
/// is there.
pub(crate) async fn until_none(app: &mut StemApp) -> Vec<Vec<Unfinished>> {
    let mut seen: Vec<Vec<Unfinished>> = Vec::new();
    let start = js_sys::Date::now();
    while js_sys::Date::now() - start < 10_000.0 {
        let now = work(app);
        let ended = now.is_empty();
        if seen.last() != Some(&now) {
            seen.push(now);
        }
        if ended {
            break;
        }
        sleep(0).await;
    }
    seen
}

/// A page with no song and no audio device.
fn empty_page() -> StemApp {
    StemApp {
        want_device: false,
        ..StemApp::default()
    }
}

/// The link of a capture whose song grows.
pub(crate) fn capture_link() -> std::rc::Rc<listen::growing::CaptureLink> {
    std::rc::Rc::new(listen::growing::CaptureLink::new(
        listen::growing::StemGrowth::new(7, playback::Start::Cancelled),
        None,
        None,
        None,
        16_384,
        listen::Source::Tab,
    ))
}

fn page_with(fake: &Fake) -> StemApp {
    let mut app = empty_page();
    app.decoder = fake.client.clone();
    app
}

/// Delivers `reply` from the worker of the separations.
fn from_separator(app: &StemApp, reply: Reply) {
    let sep = app.separator.as_ref().expect("a separator");
    separation_tests::deliver(sep.worker(), &reply.to_js().0);
}

/// The dialogs of "Listen…" are no work.  A capture is work from the choice
/// of its source, and not after a start that fails.
#[wasm_bindgen_test]
fn a_capture_is_work_from_the_choice_of_its_source() {
    let mut app = empty_page();
    let idle = work(&mut app);
    app.listen = ListenStage::Asking;
    let asking = work(&mut app);
    app.listen = ListenStage::Starting(listen::Source::Tab);
    let starting = work(&mut app);
    app.pending.borrow_mut().listen_started = Some(Err("a test".into()));
    let failed = work(&mut app);
    assert_eq!((idle, asking), (vec![], vec![]));
    assert_eq!(starting, [Capture]);
    assert_eq!(failed, []);
}

/// Chosen files are work from the drop or the pick until their song is the
/// current one in browser storage.  They stay work when a newer open comes,
/// since the page still stores them.
#[wasm_bindgen_test]
async fn chosen_files_are_work_until_their_song_is_current() {
    for pick in [false, true] {
        store::test_wipe().await;
        let fake = Fake::new();
        let mut app = page_with(&fake);
        let ctx = egui::Context::default();
        let chosen = vec![wav_file("lloyd.wav", 100, 1)];
        if pick {
            let opening = app.tasks.start(Opening);
            open_picked(
                chosen,
                &app.decoder,
                &app.pending,
                &ctx,
                &app.opens,
                MEMORY_PATH_MAX_FRAMES,
                opening,
            );
        } else {
            app.open_files(chosen, &ctx);
        }
        let at_once = work(&mut app);
        fake.request(0).await;
        let token = app.opens.get();
        app.next_open();
        let replaced = work(&mut app);
        app.opens.set(token);
        decode_ends(&fake, 0).await;
        let to_the_end = until_none(&mut app).await;
        let (shown, current) = (app.session.clone(), store::test_made_current());
        app.load_demo();
        store::test_wipe().await;
        assert_eq!(at_once, [Opening], "pick {pick}");
        assert_eq!(replaced, [Opening], "pick {pick}");
        assert_eq!(to_the_end, [vec![Opening], vec![]], "pick {pick}");
        assert!(shown.is_some(), "pick {pick}: the song shows");
        assert_eq!(current, shown, "pick {pick}: it is current at the end");
    }
}

/// Files that do not open are no work after that.
#[wasm_bindgen_test]
async fn files_that_do_not_open_are_no_work() {
    store::test_wipe().await;
    let fake = Fake::new();
    let mut app = page_with(&fake);
    app.open_files(
        vec![wav_file("lloyd.wav", 100, 1)],
        &egui::Context::default(),
    );
    fake.request(0).await;
    fake.reply(DecodeReply::Undecodable {
        text: "a test".into(),
    });
    let to_the_end = until_none(&mut app).await;
    let status = app.status.clone();
    store::test_wipe().await;
    assert_eq!(to_the_end, [vec![Opening], vec![]]);
    assert!(status.starts_with("Not opened"), "{status}");
}

/// A stored song is work while it opens, and not after it, also when it is
/// gone.
#[wasm_bindgen_test]
async fn a_stored_song_is_work_while_it_opens() {
    for gone in [false, true] {
        let (mut app, _posts, id) = separation_tests::app_with_a_stored_song().await;
        app.decoder = decoder::DecodeClient::new("./no-such-decode-worker.js");
        if gone {
            store::forget(&id).await;
        }
        let before = work(&mut app);
        store::make_current("acme").await;
        let serial = app.song_serial;
        drop(app.open_from_storage(id.clone()));
        let to_the_end = until_none(&mut app).await;
        let (shows, status) = (app.song_serial != serial, app.status.clone());
        let current = store::test_made_current();
        finish(app, &id).await;
        assert_eq!(before, [], "gone {gone}");
        assert_eq!(to_the_end, [vec![Opening], vec![]], "gone {gone}");
        assert_eq!(shows, !gone, "gone {gone}: {status}");
        assert_eq!(current.is_some_and(|now| now == id), !gone, "gone {gone}");
    }
}

/// Two opens of stored songs that end with no frame between them, as in a
/// hidden tab, leave no work.
#[wasm_bindgen_test]
async fn two_opens_that_end_in_one_frame_are_no_work() {
    let (mut app, _posts, id) = separation_tests::app_with_a_stored_song().await;
    store::forget(&id).await;
    let first = app.open_from_storage(id.clone());
    let opening = app.opening.clone();
    let second = app.open_from_storage(id.clone());
    app.opening = opening;
    let ended = (first.await, second.await);
    sleep(100).await;
    let after = work(&mut app);
    finish(app, &id).await;
    assert!(ended.0.is_err() && ended.1.is_err(), "the song is gone");
    assert_eq!(after, []);
}

/// A recording whose stems play while it grows: after its stop, the decode,
/// the wait for its stems and the open of its song are one piece of work,
/// with no gap.  Here its stems fail after the decode.
#[wasm_bindgen_test]
async fn the_song_of_a_stopped_capture_is_work_until_it_opens() {
    let fake = Fake::new();
    let (mut app, _posts, id) = separation_tests::app_with_a_stored_song().await;
    app.decoder = fake.client.clone();
    let link = capture_link();
    link.first_sound(&id, None);
    app.growing = Some(listen::growing::LiveSong::Capture(link.clone()));
    let recording = work(&mut app);
    link.stop();
    app.decode_at_the_stop(&link, id.clone(), &egui::Context::default());
    let stopped = work(&mut app);
    decode_ends(&fake, 0).await;
    sleep(200).await;
    let decoded = work(&mut app);
    store::make_current("acme").await;
    link.fail();
    let to_the_end = until_none(&mut app).await;
    let grows = app.growing.is_some();
    let current = store::test_made_current();
    finish(app, &id).await;
    assert_eq!(recording, [], "the capture itself is the work");
    assert_eq!(stopped, [Opening]);
    assert_eq!(decoded, [Opening]);
    assert_eq!(to_the_end, [vec![Opening], vec![]]);
    assert!(!grows, "the song opened");
    assert_eq!(current, Some(id));
}

/// A separation on the storage path, then the store of its stems, with no
/// gap between them.
#[wasm_bindgen_test]
async fn a_separation_is_work_until_its_stems_are_stored() {
    let (mut app, _posts, id) = separation_tests::app_with_a_stored_song().await;
    separation_tests::plant_parts(&id, &NAMES).await;
    app.start_separation(&egui::Context::default());
    let starting = work(&mut app);
    for _ in 0..250 {
        if app.separating.as_ref().map(|job| job.stage) == Some(JobStage::Storage) {
            break;
        }
        sleep(20).await;
        app.apply_inbox(&egui::Context::default());
    }
    let running = work(&mut app);
    separation_tests::deliver_stored_and_done(&mut app);
    let to_the_end = until_none(&mut app).await;
    let lanes = app.song.as_ref().map(|song| song.lanes.len());
    let kept = separation_tests::meta_of(&id).await.stems;
    finish(app, &id).await;
    assert_eq!(starting, [Separation]);
    assert_eq!(running, [Separation]);
    assert_eq!(to_the_end, [vec![StoringStems], vec![]]);
    assert_eq!(kept, NAMES, "the stems are in browser storage");
    assert_eq!(lanes, Some(1 + NAMES.len()), "the stems show");
}

/// The stems of the memory path are work until browser storage has them, or
/// refuses them, also for a song that does not show.
#[wasm_bindgen_test]
async fn the_stems_of_the_memory_path_are_work_until_they_are_stored() {
    for gone in [false, true] {
        let (mut app, _posts, id) = separation_tests::app_with_a_stored_song().await;
        let job = SeparationJob {
            stage: JobStage::Memory,
            ..app.separation_job().expect("a job")
        };
        if gone {
            store::forget(&id).await;
        }
        app.load_demo();
        let stems = (0..NAMES.len())
            .map(|k| Stem {
                name: NAMES[k].into(),
                left: separation_tests::stem_wave(k).into(),
                right: separation_tests::stem_wave(k).into(),
            })
            .collect();
        app.apply_separated(job, stems, 2.0);
        let to_the_end = until_none(&mut app).await;
        let status = app.status.clone();
        let kept = separation_tests::meta_of(&id).await.stems;
        finish(app, &id).await;
        assert_eq!(to_the_end, [vec![StoringStems], vec![]], "gone {gone}");
        assert_eq!(kept == NAMES, !gone, "{kept:?}");
        assert_eq!(
            status.starts_with("Stems not kept in browser storage"),
            gone,
            "{status}"
        );
    }
}

/// A separation that fails, or that the page stops, is no work after that.
/// One that browser storage refused goes on in memory.
#[wasm_bindgen_test]
async fn a_separation_that_ends_early_is_no_work() {
    let (mut app, _posts, id) = separation_tests::app_with_a_stored_song().await;
    separation_tests::press_separate(&mut app).await;
    let of = stem_protocol::kind::SEPARATE.into();
    let text = "a test".into();
    from_separator(&app, Reply::Error { of, text });
    let failed = work(&mut app);
    separation_tests::press_separate(&mut app).await;
    let again = work(&mut app);
    separation_tests::deliver_unstored(&mut app, "QuotaExceededError");
    let refused = work(&mut app);
    let stage = app.separating.as_ref().map(|job| job.stage);
    app.stop_separation();
    let stopped = work(&mut app);
    finish(app, &id).await;
    assert_eq!(failed, []);
    assert_eq!(again, [Separation]);
    assert_eq!(refused, [Separation]);
    assert_eq!(stage, Some(JobStage::Memory));
    assert_eq!(stopped, []);
}

/// Another song opens while the page reads the input of a separation from
/// browser storage.  The separation does not start, and Separate comes back.
#[wasm_bindgen_test]
async fn a_song_change_during_the_read_of_the_input_ends_the_separation() {
    let (mut app, id, _worker, _requests) = separation_tests::app_with_a_stored_lane().await;
    let job = app.separation_job().expect("a job");
    app.record_separation(job);
    app.post_separation(JobStage::Memory, None);
    app.load_demo();
    let to_the_end = until_none(&mut app).await;
    let status = app.status.clone();
    finish(app, &id).await;
    assert_eq!(to_the_end, [vec![Separation], vec![]]);
    assert!(
        status.contains("another song was opened meanwhile"),
        "{status}"
    );
}

/// A page with a stored song of about 1 s, and a fake encode worker.
async fn save_page(id: &str) -> (StemApp, FakeWorker) {
    let (song, _) = save_tests::stored_song(id, 50_000, 3).await;
    store::test_remove(store::SAVES).await;
    sv_spy_links();
    let (app, worker) = save_tests::page(id, song, true);
    (app, worker.expect("a worker"))
}

/// Removes the files of [`save_page`] and of its saves, which a download
/// keeps for a time.
async fn end_save_page(id: &str) {
    store::test_remove(&format!("sessions/{id}")).await;
    store::test_remove(store::SAVES).await;
}

/// A WAV of the Save menu is work until the browser has the download.
#[wasm_bindgen_test]
async fn a_save_is_work_until_its_download() {
    let id = "unfinished-wav";
    let (mut app, _worker) = save_page(id).await;
    let before = work(&mut app);
    app.start_save(None, export::Format::Wav);
    let to_the_end = until_none(&mut app).await;
    let downloads = sv_links_now();
    end_save_page(id).await;
    assert_eq!(before, []);
    assert_eq!(to_the_end, [vec![Save], vec![]]);
    assert_eq!(downloads, 1, "the download came before the end");
}

/// An encode of the Save menu is work from the mix, through the answer of
/// its worker, to the download.
#[wasm_bindgen_test]
async fn an_encoded_save_is_work_until_its_download() {
    let id = "unfinished-flac";
    let (mut app, worker) = save_page(id).await;
    let (path, name) = posted_flac(&mut app, &worker).await;
    let posted = work(&mut app);
    store::test_write(&path, b"lloyd").await.expect("planted");
    let file = Encoded::Stored { path };
    let reply = EncodeReply::Flac { name, file };
    sv_deliver(&save_tests::first_worker(&app), &reply.to_js().0);
    let to_the_end = until_none(&mut app).await;
    let downloads = sv_links_now();
    end_save_page(id).await;
    assert_eq!(posted, [Save]);
    assert_eq!(to_the_end, [vec![Save], vec![]]);
    assert_eq!(downloads, 1, "the download came before the end");
}

/// A save whose worker stops is no work, and neither is one whose song goes.
#[wasm_bindgen_test]
async fn a_save_that_ends_early_is_no_work() {
    let id = "unfinished-stop";
    let (mut app, worker) = save_page(id).await;
    posted_flac(&mut app, &worker).await;
    save_tests::stop(&worker);
    let stopped = work(&mut app);
    app.start_save(None, export::Format::Wav);
    let mixing = work(&mut app);
    app.load_demo();
    let dropped = work(&mut app);
    end_save_page(id).await;
    assert_eq!(stopped, []);
    assert_eq!(mixing, [Save]);
    assert_eq!(dropped, []);
}

/// Classic drums are work until their answer, a failure or the lane.
#[wasm_bindgen_test]
async fn classic_drums_are_work_until_their_answer() {
    for made in [false, true] {
        let (mut app, id, worker, requests) = separation_tests::app_with_a_stored_lane().await;
        app.start_classic_drums();
        let running = work(&mut app);
        let request = separation_tests::classic_request_of(&requests).await;
        let reply = if made {
            separation_tests::plant_classic(&request).await;
            DecodeReply::ClassicMade
        } else {
            DecodeReply::Unstored {
                text: "a test".into(),
            }
        };
        separation_tests::deliver(&worker, &reply.to_js().0);
        let to_the_end = until_none(&mut app).await;
        let lanes = app.song.as_ref().map(|song| song.lanes.len());
        let failed = app.status.starts_with("Classic drums failed");
        finish(app, &id).await;
        assert_eq!(running, [ClassicDrums], "made: {made}");
        assert_eq!(to_the_end, [vec![ClassicDrums], vec![]], "made: {made}");
        assert_eq!((lanes, failed), (Some(1 + usize::from(made)), !made));
    }
}

/// An extension holds the future of its own encode, so it is no work of
/// the app.
#[wasm_bindgen_test]
async fn the_encode_of_an_extension_is_no_work() {
    let id = "unfinished-encode";
    let (mut app, worker) = extension_tests::encode_page(id).await;
    let call = in_frame(&mut app, |host| {
        host.encode(0, extension::LaneFormat::Flac, "acme.flac")
    });
    let asked = extension_tests::asked(&worker).await;
    let encoding = work(&mut app);
    drop(call);
    app.load_demo();
    end_save_page(id).await;
    assert!(asked.is_some(), "the encode runs");
    assert_eq!(encoding, []);
}

fn separator(app: &mut StemApp) -> &mut Separator {
    app.separator.as_mut().expect("a separator")
}

/// The worker answers a request about the model, which then is there or not.
fn model(app: &StemApp, there: bool) {
    from_separator(
        app,
        Reply::Model {
            ok: there,
            loaded: there,
            stored: there,
            text: "a test".into(),
        },
    );
}

/// A model that the app downloads, or loads from a file that the person
/// chose, is work until the worker answers.  So is a file while browser
/// storage has a model already.  The load of the stored model at the start,
/// and the removal of a model, are no work.
#[wasm_bindgen_test]
async fn a_new_model_is_work_and_a_stored_one_is_not() {
    let (mut app, _posts, id) = separation_tests::app_with_a_stored_song().await;
    let file = wav_file("lloyd.safetensors", 10, 0).1;
    separator(&mut app).model_loading = true;
    let at_the_start = work(&mut app);
    model(&app, false);
    work(&mut app);
    separator(&mut app).download_model();
    let downloading = work(&mut app);
    let (done, total) = (10.0, 10.0);
    from_separator(&app, Reply::Download { done, total });
    let downloaded = work(&mut app);
    model(&app, false);
    let failed = work(&mut app);
    let mut files = Vec::new();
    for stored in [false, true] {
        model(&app, stored);
        work(&mut app);
        separator(&mut app).send_model_file(&file);
        let dropped = work(&mut app);
        model(&app, stored);
        let loaded = work(&mut app);
        separator(&mut app).push_for_test(Event::ModelLoading);
        let picked = work(&mut app);
        model(&app, stored);
        files.push([dropped, loaded, picked, work(&mut app)]);
    }
    separator(&mut app).forget_model();
    let removing = work(&mut app);
    finish(app, &id).await;
    assert_eq!(at_the_start, []);
    assert_eq!(downloading, [NewModel]);
    assert_eq!(downloaded, [NewModel], "the worker loads it now");
    assert_eq!(failed, []);
    let each = [vec![NewModel], vec![], vec![NewModel], vec![]];
    assert_eq!(files, [each.clone(), each]);
    assert_eq!(removing, []);
}

/// No model is work once the worker of the separations stopped: it does not
/// answer a file that the person drops after that.
#[wasm_bindgen_test]
async fn a_model_is_no_work_after_its_worker_stopped() {
    let (mut app, _posts, id) = separation_tests::app_with_a_stored_song().await;
    separator(&mut app).download_model();
    separator(&mut app).push_for_test(Event::Stopped("a test".into()));
    let stopped = work(&mut app);
    let file = wav_file("lloyd.safetensors", 10, 0).1;
    separator(&mut app).send_model_file(&file);
    let dropped = work(&mut app);
    finish(app, &id).await;
    assert_eq!(stopped, []);
    assert_eq!(dropped, []);
}

/// A new name is work until `meta` has it, or the write fails.
#[wasm_bindgen_test]
async fn a_rename_is_work_until_it_is_stored() {
    for gone in [false, true] {
        let (mut app, _posts, id) = separation_tests::app_with_a_stored_song().await;
        if gone {
            store::forget(&id).await;
        }
        app.rename_song(&id, "lloyd");
        let to_the_end = until_none(&mut app).await;
        let name = separation_tests::meta_of(&id).await.name;
        finish(app, &id).await;
        assert_eq!(to_the_end, [vec![Rename], vec![]], "gone {gone}");
        assert_eq!(name == "lloyd", !gone, "{name}");
    }
}

/// The list has each kind that runs, one time, in the order of the enum.
/// Two tasks of one kind end one at a time, and each end asks for a frame,
/// so an extension sees it with no input of the person.
#[wasm_bindgen_test]
fn the_list_has_each_kind_one_time() {
    let mut app = empty_page();
    let ctx = egui::Context::default();
    app.apply_inbox(&ctx);
    app.listen = ListenStage::Starting(listen::Source::Tab);
    let first = app.tasks.start(StoringStems);
    let second = app.tasks.start(StoringStems);
    let rename = app.tasks.start(Rename);
    let opening = app.tasks.start(Opening);
    let all = work(&mut app);
    for _ in 0..3 {
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
    }
    let waits = ctx.has_requested_repaint();
    drop(first);
    let asks = ctx.has_requested_repaint();
    drop(opening);
    let fewer = work(&mut app);
    drop((second, rename));
    let last = work(&mut app);
    assert_eq!(all, [Capture, Opening, StoringStems, Rename]);
    assert_eq!(fewer, [Capture, StoringStems, Rename]);
    assert_eq!(last, [Capture]);
    assert_eq!((waits, asks), (false, true));
}

/// A reset stops all work, and the page reloads at its end.  So nothing is
/// work after its start, also after a reset that failed.
#[wasm_bindgen_test]
fn nothing_is_work_after_a_reset_started() {
    let mut app = empty_page();
    app.listen = ListenStage::Starting(listen::Source::Tab);
    app.opening = Some((1, "acme".into()));
    app.classic_request = Some((0, 0));
    app.reset = ResetStage::Asking;
    let asking = work(&mut app);
    app.reset = ResetStage::Running;
    let running = work(&mut app);
    app.reset = ResetStage::Failed(reset::Reset::DeleteStored, "a test".into());
    let failed = work(&mut app);
    assert_eq!(asking, [Capture, Opening, ClassicDrums]);
    assert_eq!((running, failed), (vec![], vec![]));
}

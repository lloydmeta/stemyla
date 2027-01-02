//! Browser tests of the extension point (`cargo run -p xtask -- web-test`):
//! the title, the songs in browser storage, `open_kept` and `encode`, with a
//! fake extension and a fake encode worker.  The native tests are in `app/tests/extension.rs`.

use super::save_tests::{self, FakeWorker, first_worker, requests, stored_song, sv_deliver};
use super::separation_tests::{app_with_a_stored_song, finish, sleep};
use super::*;
use encode_worker::SaveEvent;
use extension::{Extension, Host, LaneFormat, MP3_DELAY};
use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;
use stem_protocol::encode::{Encode, EncodeReply, EncodeRequest, Encoded};
use wasm_bindgen_test::*;

/// An extension that calls `work` in one frame and keeps what it gives.
struct Once<T, F> {
    work: Option<F>,
    out: Rc<RefCell<Option<T>>>,
}

impl<T, F: FnOnce(&mut Host<'_>) -> T> Extension for Once<T, F> {
    fn ui(&mut self, _ui: &mut egui::Ui, host: &mut Host<'_>) {
        if let Some(work) = self.work.take() {
            *self.out.borrow_mut() = Some(work(host));
        }
    }
}

/// Runs one frame of the page, with an extension that calls `work`: what
/// `work` gives.
pub(crate) fn in_frame<T: 'static>(
    app: &mut StemApp,
    work: impl FnOnce(&mut Host<'_>) -> T + 'static,
) -> T {
    let out = Rc::new(RefCell::new(None));
    app.extension = Some(Box::new(Once {
        work: Some(work),
        out: Rc::clone(&out),
    }));
    let ctx = egui::Context::default();
    app.apply_inbox(&ctx);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.extension_ui(ui));
    output.textures_delta.clear();
    let given = out.borrow_mut().take();
    given.expect("the app calls the extension")
}

/// The title and the session of the song that the extension sees.
fn shown(app: &mut StemApp) -> Option<(String, Option<String>)> {
    in_frame(app, |host| {
        host.song()
            .map(|song| (song.title.to_string(), song.id.map(String::from)))
    })
}

/// The sessions that the extension sees.
fn kept(app: &mut StemApp) -> Option<Vec<String>> {
    in_frame(app, |host| {
        host.kept()
            .map(|kept| kept.iter().map(|song| song.id.to_string()).collect())
    })
}

/// Waits up to 5 s, with no frame, until the page has read the list.
async fn list_read(app: &StemApp) {
    for _ in 0..250 {
        if app.pending.borrow().sessions.is_some() {
            return;
        }
        sleep(20).await;
    }
}

/// The page of [`app_with_a_stored_song`], with a decode worker that has
/// no script, so the page decodes a stored song itself.
async fn page() -> (StemApp, String) {
    let (mut app, _posts, id) = app_with_a_stored_song().await;
    app.decoder = decoder::DecodeClient::new("./no-such-decode-worker.js");
    (app, id)
}

/// The extension sees the title of the song, and its new title after the
/// person renames it.
#[wasm_bindgen_test]
async fn an_extension_sees_the_title_and_a_later_change_of_it() {
    let (mut app, id) = page().await;
    let before = shown(&mut app);
    app.rename_song(&id, "lloyd");
    list_read(&app).await;
    let after = shown(&mut app);
    let session = Some(id.clone());
    finish(app, &id).await;
    assert_eq!(before, Some(("acme".into(), session.clone())));
    assert_eq!(after, Some(("lloyd".into(), session)));
}

/// `kept` is `None` until the page has read the list, also with songs in
/// browser storage.  Then it names each one.
#[wasm_bindgen_test]
async fn an_extension_sees_the_kept_songs_after_the_list_is_read() {
    let (mut app, id) = page().await;
    let before = kept(&mut app);
    refresh_storage(&app.pending).await;
    let after = kept(&mut app);
    store::forget(&id).await;
    refresh_storage(&app.pending).await;
    let forgotten = kept(&mut app);
    finish(app, &id).await;
    assert_eq!(before, None, "the page has not read the list");
    assert!(
        after.as_ref().is_some_and(|ids| ids.contains(&id)),
        "{after:?}"
    );
    assert!(
        forgotten.as_ref().is_some_and(|ids| !ids.contains(&id)),
        "{forgotten:?}"
    );
}

/// `open_kept` opens a stored song.  Its future ends with no frame, and
/// the song shows in the next one.  A second open in the same frame is
/// refused, since one open runs at a time.
#[wasm_bindgen_test]
async fn an_extension_opens_a_kept_song() {
    let (mut app, id) = page().await;
    app.session = None;
    app.song_name = Some("beachape".into());
    let (first, second) = {
        let id = id.clone();
        in_frame(&mut app, move |host| {
            (host.open_kept(&id), host.open_kept(&id))
        })
    };
    let (first, second) = (first.await, second.await);
    let song = shown(&mut app);
    let opening = app.opening.is_some();
    let session = Some(id.clone());
    finish(app, &id).await;
    assert_eq!(first, Ok(()));
    assert_eq!(second, Err("Another song opens now.".into()));
    assert_eq!(song, Some(("acme".into(), session)));
    assert!(!opening, "the open ended");
}

/// `open_kept` of a session that is gone gives `Err`, and the shown song
/// stays.
#[wasm_bindgen_test]
async fn an_extension_that_opens_a_song_that_is_gone_gets_an_error() {
    let (mut app, id) = page().await;
    app.session = None;
    app.song_name = Some("beachape".into());
    store::forget(&id).await;
    let gone = {
        let id = id.clone();
        in_frame(&mut app, move |host| host.open_kept(&id)).await
    };
    let song = shown(&mut app);
    finish(app, &id).await;
    assert_eq!(
        gone,
        Err("that song is no longer in browser storage".into())
    );
    assert_eq!(song, Some(("beachape".into(), None)));
}

/// `open_kept` refuses while the page listens and while a delete runs, and
/// an open that a delete meets ends with `Err`.
#[wasm_bindgen_test]
async fn an_extension_opens_no_song_during_a_capture_or_a_delete() {
    let (mut app, id) = page().await;
    let open = |app: &mut StemApp| {
        let id = id.clone();
        in_frame(app, move |host| host.open_kept(&id))
    };
    app.listen = ListenStage::Starting(listen::Source::Tab);
    let listening = open(&mut app).await;
    app.listen = ListenStage::Closed;
    // After the stop, the song of a capture that grows still opens.
    let link = unfinished_tests::capture_link();
    link.stop();
    app.growing = Some(listen::growing::LiveSong::Capture(link));
    let stopped = open(&mut app).await;
    app.growing = None;
    let met = open(&mut app);
    app.prepare_reset();
    let met = met.await;
    let after = open(&mut app).await;
    finish(app, &id).await;
    assert_eq!(listening, Err(listen::LISTENING_HOVER.into()));
    assert_eq!(stopped, Err(listen::LISTENING_HOVER.into()));
    assert!(met.is_err(), "an open that a delete meets");
    assert_eq!(after, Err("The page resets now.".into()));
}

/// An open that a newer one replaced gives `Err`, since its song does not
/// show.
#[wasm_bindgen_test]
async fn an_open_that_a_newer_one_replaced_gives_an_error() {
    let (mut app, id) = page().await;
    let replaced = {
        let id = id.clone();
        in_frame(&mut app, move |host| host.open_kept(&id))
    };
    app.next_open();
    let replaced = replaced.await;
    finish(app, &id).await;
    assert_eq!(replaced, Err("Another song opened.".into()));
}

const FRAMES: usize = 50_000;

/// A page with a stored song of three stems, a fake encode worker, and no
/// `encodes` folder.
pub(crate) async fn encode_page(id: &str) -> (StemApp, FakeWorker) {
    encode_page_of(id, 1).await
}

/// [`encode_page`] with `most` encodes at once.
async fn encode_page_of(id: &str, most: usize) -> (StemApp, FakeWorker) {
    let (song, _) = stored_song(id, FRAMES, 3).await;
    store::test_remove("encodes").await;
    store::test_remove(store::SAVES).await;
    let (app, worker) = save_tests::page(id, song, true);
    app.encodes.set_most_for_test(most);
    (app, worker.expect("a worker"))
}

/// The worker of the second encode at once, while it is there.
fn helper_of(app: &StemApp) -> Option<web_sys::Worker> {
    let [_, _, helper] = app.encodes.workers_for_test();
    helper
}

/// What a request to encode names: its kind, its bitrate, its WAV and its
/// output.
pub(crate) type Asked = (&'static str, Option<u32>, String, String);

/// The one request that the page posts in the next 10 s, with no frame.
pub(crate) async fn asked(worker: &FakeWorker) -> Option<Asked> {
    for _ in 0..500 {
        let mut posted = requests(worker);
        assert!(posted.len() < 2, "a worker has one encode at a time");
        if let Some((request, _)) = posted.pop() {
            let kind = request.kind();
            let (kbps, source) = match request {
                EncodeRequest::Mp3 { kbps, source, .. } => (Some(kbps), source),
                EncodeRequest::Flac { source, .. }
                | EncodeRequest::Alac { source, .. }
                | EncodeRequest::Aac { source, .. } => (None, source),
            };
            let Encode::Stored {
                wav,
                frames,
                out,
                rate,
            } = source
            else {
                panic!("an encode with no samples in it");
            };
            assert_eq!((frames, rate), (FRAMES, 44_100));
            return Some((kind, kbps, wav, out));
        }
        sleep(20).await;
    }
    None
}

/// Delivers the end of the encode `asked` from the worker, with no frame.
fn answer_it(app: &StemApp, asked: &Asked, failed: Option<&str>) {
    answer_from(&first_worker(app), asked, failed);
}

/// [`answer_it`] from `worker`.
fn answer_from(worker: &web_sys::Worker, asked: &Asked, failed: Option<&str>) {
    let (kind, _, _, out) = asked;
    let (name, path) = (out.clone(), out.clone());
    let file = match failed {
        None => Encoded::Stored { path },
        Some(text) => Encoded::Failed {
            path,
            text: text.into(),
            in_encoder: false,
        },
    };
    let reply = match *kind {
        "mp3" => EncodeReply::Mp3 { name, file },
        "flac" => EncodeReply::Flac { name, file },
        _ => EncodeReply::Aac { name, file },
    };
    sv_deliver(worker, &reply.to_js().0);
}

/// The first three lanes as FLAC, asked in one frame: `a`, `b` and `c`.
fn three_flacs(app: &mut StemApp) -> Vec<impl Future<Output = Result<String, String>> + use<>> {
    in_frame(app, |host| {
        ["a.flac", "b.flac", "c.flac"]
            .into_iter()
            .enumerate()
            .map(|(lane, name)| host.encode(lane, LaneFormat::Flac, name))
            .collect()
    })
}

/// How a call ended, once it did.
type End = Rc<RefCell<Option<Result<String, String>>>>;

/// Polls `call` in a task of its own.
fn watch(call: impl Future<Output = Result<String, String>> + 'static) -> End {
    let end = End::default();
    let ended = Rc::clone(&end);
    wasm_bindgen_futures::spawn_local(async move {
        let result = call.await;
        *ended.borrow_mut() = Some(result);
    });
    end
}

/// The end of a call, or `None` after 10 s.
async fn ended(end: &End) -> Option<Result<String, String>> {
    for _ in 0..500 {
        if end.borrow().is_some() {
            break;
        }
        sleep(20).await;
    }
    end.borrow().clone()
}

/// Two encodes run at once, the second one in a second worker.
/// Each call gets its own answer, in the order of the ends.  A failure stops
/// no other encode, and neither does a call that is dropped.  The second
/// worker ends after the last encode.
#[wasm_bindgen_test]
async fn two_encodes_run_at_once_and_each_call_gets_its_own_answer() {
    let id = "extension-two";
    let (mut app, stem) = encode_page_of(id, 2).await;
    let mut calls = three_flacs(&mut app);
    drop(in_frame(&mut app, |host| {
        host.encode(0, LaneFormat::Flac, "d.flac")
    }));
    // The shown song guards its files too, so another one opens.
    app.load_demo();
    let c = watch(calls.remove(2));
    let b = watch(calls.remove(1));
    let a = watch(calls.remove(0));
    let second = helper_of(&app).expect("a second worker");
    let helper = FakeWorker::of(&second);
    let one = asked(&stem).await.expect("the first encode");
    sleep(100).await;
    let before = (requests(&stem).len(), requests(&helper).len());
    sv_deliver(&second, &EncodeReply::Alive.to_js().0);
    let two = asked(&helper).await.expect("the second encode");
    answer_from(&second, &two, None);
    let b = ended(&b).await;
    let a_runs = a.borrow().is_none();
    let three = asked(&helper).await.expect("the third encode");
    answer_from(&second, &three, Some("no space"));
    let c = ended(&c).await;
    let dropped = asked(&helper)
        .await
        .expect("the encode of the dropped call");
    let stays = helper_of(&app).is_some();
    answer_from(&second, &dropped, None);
    answer_it(&app, &one, None);
    let a = ended(&a).await;
    sleep(20).await;
    let gone = helper_of(&app).is_none();
    let guarded = store::protected(id);
    finish(app, id).await;
    store::test_remove("encodes").await;
    store::test_remove(store::SAVES).await;
    assert_eq!(before, (0, 0), "no more before the second worker listens");
    assert_eq!(
        [&one, &two, &three, &dropped].map(|asked| asked.3.as_str()),
        ["a", "b", "c", "d"].map(|name| format!("encodes/{name}.flac"))
    );
    assert!(a_runs, "the second encode ended first");
    assert_eq!(a, Some(Ok("encodes/a.flac".into())));
    assert_eq!(b, Some(Ok("encodes/b.flac".into())));
    assert_eq!(c, Some(Err("no space".into())));
    assert!(stays, "the second worker stays while an encode runs");
    assert!(gone, "the second worker ends after the last encode");
    assert!(!guarded, "the encodes release the song");
}

/// A second worker that does not start ends no encode: all run in the first
/// worker, one at a time.  One that stops ends only the encode that it runs.
#[wasm_bindgen_test]
async fn a_second_worker_that_ends_blocks_no_encode() {
    for listens in [false, true] {
        let id = "extension-two-ends";
        let (mut app, stem) = encode_page_of(id, 2).await;
        let ends: Vec<End> = three_flacs(&mut app).into_iter().map(watch).collect();
        let second = helper_of(&app).expect("a second worker");
        let helper = FakeWorker::of(&second);
        if listens {
            sv_deliver(&second, &EncodeReply::Alive.to_js().0);
            assert!(asked(&helper).await.is_some(), "the second encode");
        }
        let event = web_sys::Event::new("error").expect("an event");
        helper
            .stop
            .call1(&wasm_bindgen::JsValue::NULL, &event)
            .expect("stopped");
        let in_stem = if listens { 2 } else { 3 };
        for _ in 0..in_stem {
            let asked = asked(&stem).await.expect("a request");
            answer_it(&app, &asked, None);
        }
        let mut got = Vec::new();
        for end in &ends {
            got.push(ended(end).await);
        }
        finish(app, id).await;
        store::test_remove("encodes").await;
        store::test_remove(store::SAVES).await;
        let ok = |name: &str| Some(Ok(format!("encodes/{name}.flac")));
        let b = if listens {
            Some(Err("The work stopped.".into()))
        } else {
            ok("b")
        };
        assert_eq!(got, [ok("a"), b, ok("c")], "listens: {listens}");
    }
}

/// An MP3 runs alone: two of them would hold twice the memory (TD-59).
#[wasm_bindgen_test]
async fn an_mp3_runs_alone() {
    let id = "extension-mp3-alone";
    let mp3 = LaneFormat::Mp3 { kbps: 256 };
    for formats in [[mp3, mp3], [mp3, LaneFormat::Flac], [LaneFormat::Flac, mp3]] {
        let (mut app, stem) = encode_page_of(id, 2).await;
        let (one, two) = in_frame(&mut app, move |host| {
            (
                host.encode(0, formats[0], "a.lane"),
                host.encode(1, formats[1], "b.lane"),
            )
        });
        let second = helper_of(&app).is_some();
        for _ in 0..2 {
            let asked = asked(&stem).await.expect("a request");
            answer_it(&app, &asked, None);
        }
        let ends = (one.await, two.await);
        finish(app, id).await;
        store::test_remove("encodes").await;
        store::test_remove(store::SAVES).await;
        assert!(!second, "{formats:?}: no second worker");
        assert!(ends.0.is_ok() && ends.1.is_ok(), "{ends:?}");
    }
}

/// A delete of all data ends the encode of the second worker too.
#[wasm_bindgen_test]
async fn a_delete_of_all_data_ends_the_second_encode() {
    let id = "extension-two-deleted";
    let (mut app, stem) = encode_page_of(id, 2).await;
    let ends: Vec<End> = three_flacs(&mut app).into_iter().map(watch).collect();
    let second = helper_of(&app).expect("a second worker");
    let helper = FakeWorker::of(&second);
    sv_deliver(&second, &EncodeReply::Alive.to_js().0);
    let both = (asked(&stem).await, asked(&helper).await);
    app.prepare_reset();
    store::close().await;
    let mut got = Vec::new();
    for end in &ends {
        got.push(ended(end).await);
    }
    let gone = helper_of(&app).is_none();
    store::test_reopen();
    finish(app, id).await;
    store::test_remove("encodes").await;
    store::test_remove(store::SAVES).await;
    assert!(both.0.is_some() && both.1.is_some(), "two run");
    for end in got {
        assert!(matches!(end, Some(Err(_))), "{end:?}");
    }
    assert!(gone, "no second worker");
}

/// The files in the folder `path`.  `None` with no folder.
pub(crate) async fn names(path: &str) -> Option<String> {
    store::tests::names_in(path).await
}

/// Six calls in one frame give six files, in the order of the calls, also
/// after another song opens, and with no frame after the calls.  The Save
/// menu makes no `encodes` folder.
#[wasm_bindgen_test]
async fn six_encodes_of_one_frame_give_six_files_with_no_later_frame() {
    let id = "extension-six";
    let (mut app, worker) = encode_page(id).await;
    let formats = [
        LaneFormat::Flac,
        LaneFormat::Aac,
        LaneFormat::Mp3 { kbps: 256 },
    ];
    let before = names("encodes").await;
    let encodes = in_frame(&mut app, move |host| {
        (0..6)
            .map(|i| host.encode(i % 3, formats[i / 2], &format!("{i}.lane")))
            .collect::<Vec<_>>()
    });
    let guarded = store::protected(id);
    app.load_demo();
    let stems = ["bass", "drums", "vocals"];
    let mut wavs = Vec::new();
    for stem in stems {
        let path = format!("sessions/{id}/stems/{stem}.wav");
        wavs.push(store::test_read(&path).await.expect("the stem"));
    }
    let mut seen = Vec::new();
    let mut same = Vec::new();
    for i in 0..6 {
        let Some(asked) = asked(&worker).await else {
            break;
        };
        // As the worker: it reads the WAV, writes the file, removes the WAV.
        let wav = store::test_read(&asked.2).await.expect("the WAV");
        same.push(wav == wavs[i % 3]);
        store::test_write(&asked.3, &[i as u8])
            .await
            .expect("written");
        store::test_remove(&asked.2).await;
        answer_it(&app, &asked, None);
        seen.push((asked.0, asked.1, asked.3));
    }
    let mut paths = Vec::new();
    for encode in encodes {
        paths.push(encode.await);
    }
    let files = names("encodes").await;
    let saves = names(store::SAVES).await;
    let still_guarded = store::protected(id);
    let events = app.encodes.take_events().len();
    finish(app, id).await;
    store::test_remove("encodes").await;
    let path = |i: usize| format!("encodes/{i}.lane");
    assert_eq!(before, None);
    assert_eq!(paths, (0..6).map(|i| Ok(path(i))).collect::<Vec<_>>());
    assert_eq!(
        seen,
        [
            ("flac", None, path(0)),
            ("flac", None, path(1)),
            ("aac", None, path(2)),
            ("aac", None, path(3)),
            ("mp3", Some(256), path(4)),
            ("mp3", Some(256), path(5)),
        ]
    );
    assert_eq!(same, [true; 6], "the WAV of each lane");
    assert_eq!(
        files.as_deref(),
        Some("0.lane 1.lane 2.lane 3.lane 4.lane 5.lane")
    );
    assert_eq!(saves.unwrap_or_default(), "", "no WAV stays");
    assert!(guarded, "the encodes keep the files of the song");
    assert!(!still_guarded, "the last encode releases them");
    assert_eq!(events, 0, "the Save menu sees no reply of them");
}

/// An encode holds the samples of its own lane only, so the other lanes of a
/// song in memory go when another song opens (MEM-4).  It drops the samples
/// of its lane too, once it has written them as a WAV.
#[wasm_bindgen_test]
async fn an_encode_holds_only_its_lane_after_another_song_opens() {
    let id = "extension-memory";
    store::test_remove("encodes").await;
    let level = |k: usize| 0.125 * (k + 1) as f32;
    let stems: Vec<Stem> = ["bass", "drums", "vocals"]
        .iter()
        .enumerate()
        .map(|(k, name)| Stem {
            name: name.to_string(),
            left: vec![level(k); FRAMES].into(),
            right: vec![-level(k); FRAMES].into(),
        })
        .collect();
    let held: Vec<_> = stems
        .iter()
        .map(|stem| (stem.left.clone(), stem.right.clone()))
        .collect();
    let handles = || -> Vec<(usize, usize)> {
        let handles = held.iter().map(|(l, r)| (l.handles(), r.handles()));
        handles.collect()
    };
    let song = lanes::Shown::in_memory(Song {
        sample_rate: 44_100,
        frames: FRAMES,
        stems,
    });
    let (mut app, worker) = save_tests::page(id, song, true);
    let worker = worker.expect("a worker");
    app.encodes.set_most_for_test(2);
    // The first one runs, and the second one waits.
    let (runs, waits) = in_frame(&mut app, |host| {
        (
            host.encode(1, LaneFormat::Flac, "a.flac"),
            host.encode(2, LaneFormat::Flac, "b.flac"),
        )
    });
    let one = asked(&worker).await.expect("a request");
    let second = helper_of(&app).is_some();
    app.load_demo();
    let during = handles();
    let wav = store::test_read(&one.2).await;
    answer_it(&app, &one, None);
    let runs = runs.await;
    let two = asked(&worker).await.expect("a request");
    answer_it(&app, &two, None);
    let waits = waits.await;
    let after = handles();
    for asked in [&one, &two] {
        store::test_remove(&asked.2).await;
    }
    finish(app, id).await;
    store::test_remove("encodes").await;
    let (left, right) = &held[1];
    let want = engine::wav::encode_pcm16(left, right, 44_100);
    assert!(!second, "samples in memory: one encode at a time");
    assert!(wav == Some(want), "the WAV of the lane");
    assert_eq!(during[0], (1, 1), "the lane that no encode reads is free");
    assert_eq!(during[1], (1, 1), "the lane whose WAV is written is free");
    assert!(during[2].0 > 1, "the lane of the encode that waits");
    assert_eq!(after, [(1, 1); 3], "after the encodes");
    assert_eq!(runs, Ok("encodes/a.flac".into()));
    assert_eq!(waits, Ok("encodes/b.flac".into()));
}

/// The URL of a file of the built page, `app/dist`.  The test runner serves
/// the folder of the crate.  A page that is not built fails the test.
pub(crate) async fn built(file: &str) -> String {
    let url = format!("./dist/{file}");
    let window = web_sys::window().expect("a window");
    let answer = wasm_bindgen_futures::JsFuture::from(window.fetch_with_str(&url)).await;
    let ok = js_sys::Reflect::get(&answer.expect("an answer"), &"ok".into());
    assert_eq!(
        ok.expect("a response").as_bool(),
        Some(true),
        "{url}: build the page first: (cd app && trunk build --release)"
    );
    url
}

#[wasm_bindgen::prelude::wasm_bindgen(inline_js = r#"
export async function et_exports(url) {
  const module = await WebAssembly.compile(await (await fetch(url)).arrayBuffer());
  return WebAssembly.Module.exports(module).map((e) => e.name).join(" ");
}
"#)]
extern "C" {
    /// The names that the module at `url` exports.
    async fn et_exports(url: &str) -> wasm_bindgen::JsValue;
}

/// The encode worker that ships has its own `fma` (`encoder/src/web/encode.rs`),
/// and exports it.  With the slow one of the compiler's library, there is no
/// such export, and a FLAC encode takes about three times as long.  The
/// module of the separation keeps the exact one (decision 0039).
#[wasm_bindgen_test]
async fn only_the_built_encode_worker_has_the_fast_fma() {
    let mut has = Vec::new();
    for module in ["encode-worker_bg.wasm", "stem-worker_bg.wasm"] {
        let names = et_exports(&built(module).await).await;
        let names = names.as_string().expect("the names");
        assert!(names.contains("memory"), "{module}: {names}");
        has.push(names.split(' ').any(|name| name == "fma"));
    }
    assert_eq!(has, [true, false], "the encode worker, the stem worker");
}

/// The encode worker of the built page encodes a lane as FLAC and as an MP3 at
/// 256 kbit/s for `encode`, with two encodes at once.  The files hold the
/// lane.
#[wasm_bindgen_test]
async fn the_real_encode_worker_encodes_a_lane() {
    let id = "extension-real-worker";
    let (song, _) = stored_song(id, FRAMES, 3).await;
    store::test_remove("encodes").await;
    let (mut app, _) = save_tests::page(id, song, false);
    let url = built("encode-worker_loader.js").await;
    app.encodes.set_url_for_test(&url);
    app.encodes.set_most_for_test(2);
    let (bass, flac, mp3) = in_frame(&mut app, |host| {
        (
            host.encode(0, LaneFormat::Flac, "bass.flac"),
            host.encode(1, LaneFormat::Flac, "drums.flac"),
            host.encode(1, LaneFormat::Mp3 { kbps: 256 }, "drums.mp3"),
        )
    });
    let second = helper_of(&app).is_some();
    let (bass, flac, mp3) = (bass.await, flac.await, mp3.await);
    let lane = store::test_read(&format!("sessions/{id}/stems/drums.wav")).await;
    let mut files = Vec::new();
    for path in ["encodes/drums.flac", "encodes/drums.mp3"] {
        files.push(store::test_read(path).await);
    }
    let left = (names("encodes").await, names(store::SAVES).await);
    finish(app, id).await;
    store::test_remove("encodes").await;
    assert!(second, "a second worker starts");
    assert_eq!(bass, Ok("encodes/bass.flac".into()));
    assert_eq!(flac, Ok("encodes/drums.flac".into()));
    assert_eq!(mp3, Ok("encodes/drums.mp3".into()));
    assert_eq!(left.0.as_deref(), Some("bass.flac drums.flac drums.mp3"));
    assert_eq!(left.1.unwrap_or_default(), "", "no WAV stays");
    let decoded = |file: Option<Vec<u8>>, ext: &str| {
        engine::decode::decode_bytes(file.expect("a file"), Some(ext)).expect("decoded")
    };
    let mp3 = files.pop().flatten();
    // The rate of an MPEG-1 Layer III frame is in its third byte: 13 is
    // 256 kbit/s, and 0 is 44.1 kHz.
    let head = mp3.as_ref().and_then(|mp3| mp3.get(..3).map(|h| h[2] >> 2));
    assert_eq!(head, Some(13 << 2), "256 kbit/s at 44.1 kHz");
    let (lane, flac) = (decoded(lane, "wav"), decoded(files.pop().flatten(), "flac"));
    assert!(
        flac.channels == lane.channels,
        "the FLAC is the lane, bit for bit"
    );
    let mp3 = decoded(mp3, "mp3").channels;
    assert!(
        mp3[0].len() >= MP3_DELAY + FRAMES,
        "{} frames",
        mp3[0].len()
    );
    let (heard, lane) = (&mp3[0][MP3_DELAY..][..FRAMES], &lane.channels[0]);
    let square = |a: f32| f64::from(a) * f64::from(a);
    let power: f64 = lane.iter().map(|a| square(*a)).sum();
    let noise: f64 = heard.iter().zip(lane).map(|(a, b)| square(a - b)).sum();
    assert!(
        noise < power / 100.0,
        "the MP3 is the lane: {noise} of {power}"
    );
}

/// A name, a lane or a bitrate that cannot be gives `Err`.  So does a page
/// with no song.  None of them makes a folder or a request.
#[wasm_bindgen_test]
async fn an_encode_that_cannot_be_is_refused() {
    let id = "extension-refused";
    let (mut app, worker) = encode_page(id).await;
    let mut wrong = Vec::new();
    for name in ["", ".", "..", "a/b.flac", "/b.flac", "../b.flac"] {
        let refused = in_frame(&mut app, |host| host.encode(0, LaneFormat::Flac, name)).await;
        wrong.push((refused, format!("{name:?} is not a file name")));
    }
    for kbps in [0, 321] {
        let format = LaneFormat::Mp3 { kbps };
        let refused = in_frame(&mut app, move |host| host.encode(0, format, "a.mp3")).await;
        wrong.push((refused, format!("an MP3 has no bitrate of {kbps} kbit/s")));
    }
    let encode = |app: &mut StemApp, lane: usize| {
        in_frame(app, move |host| {
            host.encode(lane, LaneFormat::Flac, "a.flac")
        })
    };
    wrong.push((encode(&mut app, 3).await, "the song has no lane 3".into()));
    app.song = None;
    wrong.push((encode(&mut app, 0).await, "No song shows now.".into()));
    let posted = requests(&worker).len();
    let folder = names("encodes").await;
    finish(app, id).await;
    for (got, want) in wrong {
        assert_eq!(got, Err(want));
    }
    assert_eq!(posted, 0, "no request");
    assert_eq!(folder, None, "no folder");
}

/// An encode that fails in the worker gives its reason and leaves no file.
/// The next one runs.
#[wasm_bindgen_test]
async fn a_failed_encode_leaves_no_file_and_the_next_one_runs() {
    let id = "extension-failed";
    let (mut app, worker) = encode_page(id).await;
    let (first, second, third) = in_frame(&mut app, |host| {
        (
            host.encode(0, LaneFormat::Aac, "a.m4a"),
            host.encode(1, LaneFormat::Flac, "b.flac"),
            host.encode(2, LaneFormat::Flac, "c.flac"),
        )
    });
    let one = asked(&worker).await;
    if let Some(one) = &one {
        store::test_write(&one.3, b"half").await.expect("written");
        answer_it(&app, one, Some("no space"));
    }
    let first = first.await;
    let left = (names("encodes").await, names(store::SAVES).await);
    // A worker that refuses the request names its output.
    let two = asked(&worker).await;
    refuse(&app, two.as_ref().map(|two| two.3.clone()));
    let second = second.await;
    let three = asked(&worker).await;
    if let Some(three) = &three {
        answer_it(&app, three, None);
    }
    let third = third.await;
    finish(app, id).await;
    store::test_remove("encodes").await;
    assert_eq!(first, Err("no space".into()));
    assert!(two.is_some());
    assert_eq!(second, Err("a bad request".into()));
    assert_eq!(third, Ok("encodes/c.flac".into()));
    let (encodes, saves) = left;
    assert_eq!(encodes.as_deref(), Some(""), "no half file stays");
    assert!(
        !saves.unwrap_or_default().contains(' '),
        "at most the next WAV"
    );
}

/// An `error` of an encode of the same kind ends no encode of the extension
/// when it is for another request: one of the memory path of the Save menu
/// names no file, and one of its storage path names its own.  The Save menu
/// gets both, and not the one for the extension.
#[wasm_bindgen_test]
async fn an_error_of_another_save_ends_no_encode_of_the_extension() {
    let id = "extension-other-save";
    let (mut app, worker) = encode_page(id).await;
    let encode = in_frame(&mut app, |host| host.encode(0, LaneFormat::Flac, "a.flac"));
    let one = asked(&worker).await.expect("a request");
    refuse(&app, None);
    refuse(&app, Some("saves/1-1.flac".into()));
    let of_the_menu = errors(&mut app);
    answer_it(&app, &one, None);
    let ended = encode.await;
    let refused = in_frame(&mut app, |host| host.encode(1, LaneFormat::Flac, "b.flac"));
    let two = asked(&worker).await.expect("a request");
    refuse(&app, Some(two.3));
    let refused = refused.await;
    let of_the_extension = errors(&mut app);
    finish(app, id).await;
    store::test_remove("encodes").await;
    assert_eq!(ended, Ok("encodes/a.flac".into()));
    assert_eq!(of_the_menu, 2, "the Save menu gets its errors");
    assert_eq!(refused, Err("a bad request".into()));
    assert_eq!(of_the_extension, 0, "the error is for the extension only");
}

/// Delivers the refusal of a FLAC encode into `path` from the worker.
fn refuse(app: &StemApp, path: Option<String>) {
    let error = EncodeReply::Error {
        of: "flac".into(),
        text: "a bad request".into(),
        name: None,
        path,
    };
    sv_deliver(&first_worker(app), &error.to_js().0);
}

/// The refusals that the Save menu got since the last call.
fn errors(app: &mut StemApp) -> usize {
    let refused = |event: &SaveEvent| matches!(event, SaveEvent::Refused { .. });
    let events = app.encodes.take_events();
    events.iter().filter(|event| refused(event)).count()
}

/// A worker that stops ends the encode that it runs.  The ones that wait run
/// in a new worker, with no frame.
#[wasm_bindgen_test]
async fn a_worker_that_stops_ends_only_the_encode_that_it_runs() {
    let id = "extension-stopped";
    let (mut app, worker) = encode_page(id).await;
    let (runs, waits) = in_frame(&mut app, |host| {
        (
            host.encode(0, LaneFormat::Flac, "a.flac"),
            host.encode(1, LaneFormat::Flac, "b.flac"),
        )
    });
    let (runs, waits) = (watch(runs), watch(waits));
    let posted = asked(&worker).await;
    let old = first_worker(&app);
    let event = web_sys::Event::new("error").expect("an event");
    worker
        .stop
        .call1(&wasm_bindgen::JsValue::NULL, &event)
        .expect("stopped");
    let runs = ended(&runs).await;
    for _ in 0..500 {
        if !js_sys::Object::is(&first_worker(&app), &old) {
            break;
        }
        sleep(20).await;
    }
    let new = first_worker(&app);
    let next = FakeWorker::of(&new);
    sv_deliver(&new, &EncodeReply::Alive.to_js().0);
    let two = asked(&next).await.expect("the encode that waits");
    answer_it(&app, &two, None);
    let waits = ended(&waits).await;
    store::test_remove(&two.2).await;
    let left = (names("encodes").await, names(store::SAVES).await);
    finish(app, id).await;
    store::test_remove("encodes").await;
    assert!(posted.is_some(), "the worker had the first one");
    assert_eq!(runs, Some(Err("The work stopped.".into())));
    assert_eq!(waits, Some(Ok("encodes/b.flac".into())));
    assert_eq!(left, (Some(String::new()), Some(String::new())), "no file");
}

/// A worker whose script does not load gives each encode its own error.
#[wasm_bindgen_test]
async fn a_worker_that_does_not_start_ends_each_encode() {
    let id = "extension-no-script";
    let (song, _) = stored_song(id, FRAMES, 3).await;
    store::test_remove("encodes").await;
    store::test_remove(store::SAVES).await;
    for most in [1, 2] {
        let (mut app, _) = save_tests::page(id, song.clone(), false);
        app.encodes.set_url_for_test("./no-such-encode-worker.js");
        app.encodes.set_most_for_test(most);
        let ends: Vec<End> = three_flacs(&mut app).into_iter().map(watch).collect();
        let mut got = Vec::new();
        for end in &ends {
            got.push(ended(end).await);
        }
        let left = (names("encodes").await, names(store::SAVES).await);
        app.load_demo();
        for end in got {
            assert!(matches!(end, Some(Err(_))), "{most} at once: {end:?}");
        }
        assert_eq!(left, (Some(String::new()), Some(String::new())), "no file");
    }
    store::test_remove(&format!("sessions/{id}")).await;
    store::test_remove("encodes").await;
}

/// A reset with one encode that runs and two that wait starts no worker.
#[wasm_bindgen_test]
async fn a_reset_starts_no_encode_worker() {
    let id = "extension-reset";
    for most in [1, 2] {
        let (mut app, worker) = encode_page_of(id, most).await;
        let ends: Vec<End> = three_flacs(&mut app).into_iter().map(watch).collect();
        assert!(asked(&worker).await.is_some(), "a request");
        app.prepare_reset();
        store::close().await;
        let mut got = Vec::new();
        for end in &ends {
            got.push(ended(end).await);
        }
        app.poll_encodes(&egui::Context::default());
        sleep(50).await;
        let workers = app.encodes.workers_for_test();
        let can = app.encodes.can_encode();
        store::test_reopen();
        finish(app, id).await;
        store::test_remove("encodes").await;
        for end in got {
            assert!(matches!(end, Some(Err(_))), "{end:?}");
        }
        assert!(workers.iter().all(Option::is_none), "{most}: no worker");
        assert!(!can, "the Save menu encodes no more");
    }
}

/// A delete of all data ends each encode: the one that writes its WAV, or
/// the one that the worker has, and the ones that wait.  The delete does not
/// wait for them for ever, and a later call is refused.
#[wasm_bindgen_test]
async fn a_delete_of_all_data_ends_each_encode() {
    for with_the_worker in [false, true] {
        let id = "extension-deleted";
        let (mut app, worker) = encode_page(id).await;
        let (runs, waits) = in_frame(&mut app, |host| {
            (
                host.encode(0, LaneFormat::Flac, "a.flac"),
                host.encode(1, LaneFormat::Flac, "b.flac"),
            )
        });
        if with_the_worker {
            assert!(asked(&worker).await.is_some(), "a request");
        }
        app.prepare_reset();
        store::close().await;
        let (runs, waits) = (runs.await, waits.await);
        let later = in_frame(&mut app, |host| host.encode(0, LaneFormat::Flac, "c.flac")).await;
        store::test_reopen();
        finish(app, id).await;
        store::test_remove("encodes").await;
        assert!(runs.is_err(), "{runs:?}");
        assert!(waits.is_err(), "{waits:?}");
        assert_eq!(later, Err("The page resets now.".into()));
    }
}

/// The page says whether the browser encodes AAC once its probe ended.
#[wasm_bindgen_test]
fn an_extension_knows_whether_the_browser_encodes_aac() {
    let mut app = StemApp {
        want_device: false,
        ..StemApp::default()
    };
    let seen = [None, Some(true), Some(false)].map(|probe| {
        app.aac_encoder.set(probe);
        in_frame(&mut app, |host| host.encodes_aac())
    });
    assert_eq!(seen, [None, Some(true), Some(false)]);
}

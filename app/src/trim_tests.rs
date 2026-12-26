//! Browser tests of `trim_copies` (`cargo run -p xtask -- web-test`): what
//! it removes, and above all what it never removes.

use super::copy_tests::{end, give, new_copy, opened, page, seen, wav};
use super::extension_tests::{built, in_frame, names};
use super::separation_tests::sleep;
use super::*;
use wasm_bindgen::prelude::*;
use wasm_bindgen_test::*;

#[wasm_bindgen(inline_js = r#"
const NAME = "stemyla-copy-";
// Holds the shared lock of session `id`, as another tab that shows it does.
export function tt_hold(id) {
  return new Promise((held) => {
    navigator.locks.request(NAME + id, { mode: "shared" }, () => new Promise((release) => held(release)));
  });
}
// Whether no page holds the lock of session `id`.
export function tt_free(id) {
  return navigator.locks.request(NAME + id, { ifAvailable: true }, (lock) => !!lock);
}
export function tt_hide_locks() {
  Object.defineProperty(navigator, "locks", { value: undefined, configurable: true });
}
export function tt_show_locks() { delete navigator.locks; }
"#)]
extern "C" {
    async fn tt_hold(id: &str) -> JsValue;
    async fn tt_free(id: &str) -> JsValue;
    fn tt_hide_locks();
    fn tt_show_locks();
}

const KEY: &[u8] = b"stemyla-copy 1\nframes\t10\nkey\tacme\nend\n";
const META: &[u8] = b"name\tlloyd\nrate\t44100\nfile\tdrums.wav\t0.wav\n";

/// Plants a copy of about 10,000 bytes, last used at `used`.
async fn plant(id: &str, used: Option<&str>) {
    let base = format!("sessions/{id}");
    for (file, bytes) in [
        ("copy", KEY),
        ("meta", META),
        ("src/0.wav", &[7; 10_000]),
        ("used", used.unwrap_or_default().as_bytes()),
    ] {
        if file != "used" || used.is_some() {
            let path = format!("{base}/{file}");
            store::test_write(&path, bytes).await.expect("planted");
        }
    }
}

async fn trim(app: &mut StemApp, bytes: u64) {
    in_frame(app, move |host| host.trim_copies(bytes)).await;
}

/// The sessions in browser storage, sorted.
async fn sessions() -> Vec<String> {
    let names = names("sessions").await.unwrap_or_default();
    let ids = names
        .split(' ')
        .filter(|n| !n.is_empty() && *n != "current");
    ids.map(String::from).collect()
}

/// The copies used least recently go first, until the rest fit.  A copy
/// with no last use, or a damaged one, counts from its start.  The list of
/// the extension is new after it.
#[wasm_bindgen_test]
async fn the_trim_removes_the_copies_used_least_recently() {
    store::test_wipe().await;
    let mut app = page().await;
    plant("1000", Some("9000")).await;
    plant("2000", Some("6000")).await;
    plant("5000", None).await;
    plant("5500", Some("lloyd")).await;
    trim(&mut app, 60_000).await;
    let all = sessions().await;
    trim(&mut app, 30_000).await;
    let first = sessions().await;
    trim(&mut app, 15_000).await;
    let last = sessions().await;
    let kept = in_frame(&mut app, |host| {
        let kept = host.kept().unwrap_or_default();
        kept.iter()
            .map(|song| song.id.to_string())
            .collect::<Vec<_>>()
    });
    end(app).await;
    assert_eq!(all, ["1000", "2000", "5000", "5500"], "they fit");
    assert_eq!(first, ["1000", "2000"]);
    assert_eq!(last, ["1000"]);
    assert_eq!(kept, ["1000"]);
}

/// A session with no valid key file is never removed, also with no room for
/// any: a song of today, a stop in the middle of `open_copy`, and a key file
/// that is empty, damaged or not readable.
#[wasm_bindgen_test]
async fn the_trim_never_removes_a_session_with_no_key() {
    store::test_wipe().await;
    let mut app = page().await;
    let today = store::save_sources(&[("acme.wav".into(), wav(0, 1_000))], 44_100)
        .await
        .expect("saved");
    plant("1000", Some("1")).await;
    // A stop before `meta`.
    let stopped = "sessions/2000";
    store::test_write(&format!("{stopped}/copy"), KEY)
        .await
        .expect("planted");
    let overview = format!("{stopped}/overviews/0.f32");
    store::test_write(&overview, &[0; 80])
        .await
        .expect("planted");
    let mut damaged = Vec::from(KEY);
    damaged[20] = b'x';
    let cut = &KEY[..KEY.len() - 1];
    for (id, key) in [
        ("3000", &b""[..]),
        ("4000", &damaged),
        ("5000", cut),
        ("6000", b"\xff\xfe"),
    ] {
        plant(id, Some("1")).await;
        let path = format!("sessions/{id}/copy");
        store::test_write(&path, key).await.expect("planted");
    }
    // A folder of that name cannot be read as a file.
    plant("7000", Some("1")).await;
    store::test_remove("sessions/7000/copy").await;
    store::test_write("sessions/7000/copy/lloyd", KEY)
        .await
        .expect("planted");
    let mut before = Vec::new();
    for id in sessions().await {
        before.push((id.clone(), names(&format!("sessions/{id}")).await));
    }
    trim(&mut app, 0).await;
    let mut after = Vec::new();
    for id in sessions().await {
        after.push((id.clone(), names(&format!("sessions/{id}")).await));
    }
    end(app).await;
    assert_eq!(before.len(), 8);
    before.retain(|(id, _)| id != "1000");
    assert_eq!(after, before, "only the copy with a key goes");
    assert!(after.iter().any(|(id, _)| *id == today));
}

/// A copy with separated stems stays, since the person made them.  It still
/// counts, so the copies can hold more than the number of bytes.
#[wasm_bindgen_test]
async fn the_trim_keeps_a_copy_with_separated_stems() {
    store::test_wipe().await;
    let mut app = page().await;
    for id in ["1000", "2000", "3000"] {
        plant(id, Some(id)).await;
    }
    let mut separated = Vec::from(META);
    separated.extend(b"stem\tbass\nstem\tvocals\n");
    store::test_write("sessions/1000/meta", &separated)
        .await
        .expect("planted");
    trim(&mut app, 25_000).await;
    let first = sessions().await;
    trim(&mut app, 0).await;
    let last = sessions().await;
    end(app).await;
    assert_eq!(first, ["1000", "3000"], "the next one goes in its place");
    assert_eq!(last, ["1000"]);
}

/// The shown song stays, with no stem here, and so does each copy that opens
/// or gets a stem when the trim runs.  A copy that nothing uses goes.
#[wasm_bindgen_test]
async fn the_trim_keeps_each_copy_that_the_page_uses() {
    store::test_wipe().await;
    let mut app = page().await;
    let shown = opened(&mut app, &["drums"]).await;
    seen(&mut app);
    app.publish_separating();
    plant("1000", Some("1")).await;
    trim(&mut app, 0).await;
    let first = sessions().await;
    // Now with the other two uses.
    let given = opened(&mut app, &["drums"]).await;
    seen(&mut app);
    let opens = opened(&mut app, &["drums"]).await;
    seen(&mut app);
    app.close_song();
    app.publish_separating();
    let (stem, open, trimmed) = {
        let (given, opens) = (given.clone(), opens.clone());
        in_frame(&mut app, move |host| {
            (
                host.give_stem(&given, "drums", wav(0, 1_000)),
                host.open_kept(&opens),
                host.trim_copies(0),
            )
        })
    };
    trimmed.await;
    let second = sessions().await;
    let ends = (stem.await, open.await);
    end(app).await;
    assert_eq!(first, [shown], "only the shown song");
    let mut want = vec![given, opens];
    want.sort();
    assert_eq!(second, want, "the copies in use");
    assert_eq!(ends, (Ok(()), Ok(())));
}

/// A copy that opens during a trim opens, or is gone: no open gives `Ok` for
/// a song whose files the trim removed.
#[wasm_bindgen_test]
async fn an_open_during_a_trim_never_shows_a_removed_song() {
    store::test_wipe().await;
    let mut app = page().await;
    let mut results = Vec::new();
    for ms in 0..12 {
        let id = opened(&mut app, &["drums"]).await;
        seen(&mut app);
        app.close_song();
        app.publish_separating();
        let trimmed = in_frame(&mut app, |host| host.trim_copies(0));
        sleep(ms).await;
        let open = {
            let id = id.clone();
            in_frame(&mut app, move |host| host.open_kept(&id))
        };
        let open = open.await.is_ok();
        trimmed.await;
        results.push((open, sessions().await == [id]));
        app.opening = None;
        seen(&mut app);
        app.close_song();
        store::test_wipe().await;
    }
    end(app).await;
    assert!(
        results.iter().all(|(open, stays)| open == stays),
        "{results:?}"
    );
}

/// A copy whose lane an encode reads stays, also when its song shows no more.
/// After the encode it goes.
#[wasm_bindgen_test]
async fn the_trim_keeps_a_copy_until_its_encode_ends() {
    store::test_wipe().await;
    let mut app = page().await;
    let url = built("stem-worker_loader.js").await;
    let separator = separator::Separator::at(&url, egui::Context::default());
    app.separator = Some(separator.expect("a worker"));
    let id = opened(&mut app, &["drums"]).await;
    assert_eq!(give(&mut app, &id, 0, 200_000).await, Ok(()));
    seen(&mut app);
    let format = extension::LaneFormat::Flac;
    let encoded = in_frame(&mut app, move |host| host.encode(0, format, "a.flac"));
    app.close_song();
    app.publish_separating();
    trim(&mut app, 0).await;
    let during = sessions().await;
    let encoded = encoded.await;
    trim(&mut app, 0).await;
    let after = sessions().await;
    end(app).await;
    assert_eq!(during, [id], "during the encode");
    assert_eq!(encoded, Ok("encodes/a.flac".into()));
    assert_eq!(after, [""; 0], "after the encode");
}

/// A copy that a separation of any stage names stays after another song
/// opens.
#[wasm_bindgen_test]
async fn the_trim_keeps_a_copy_that_separates() {
    store::test_wipe().await;
    let mut app = page().await;
    plant("1000", Some("1")).await;
    plant("2000", Some("1")).await;
    for stage in [JobStage::Memory, JobStage::Storage] {
        app.separating = Some(SeparationJob {
            serial: 1,
            session: Some("1000".into()),
            name: Some("lloyd".into()),
            stage,
            keeps_stems: true,
            lanes: 1,
            capture_session: None,
            behind: false,
            graphs: None,
        });
        app.publish_separating();
        trim(&mut app, 0).await;
        assert_eq!(sessions().await, ["1000"], "{stage:?}");
    }
    app.separating = None;
    app.publish_separating();
    trim(&mut app, 0).await;
    let left = sessions().await;
    end(app).await;
    assert_eq!(left, [""; 0], "after the separation");
}

/// A copy that another tab shows stays.  This page holds the same lock for
/// the copy that it shows, also with each stem missing, until another song
/// shows.
#[wasm_bindgen_test]
async fn the_trim_keeps_a_copy_whose_lock_is_held() {
    store::test_wipe().await;
    let mut app = page().await;
    plant("1000", Some("1")).await;
    plant("2000", Some("1")).await;
    let release: js_sys::Function = tt_hold("1000").await.unchecked_into();
    trim(&mut app, 0).await;
    let held = sessions().await;
    let _ = release.call0(&JsValue::NULL);
    trim(&mut app, 0).await;
    let released = sessions().await;

    let id = opened(&mut app, &["drums"]).await;
    seen(&mut app);
    app.publish_separating();
    let shown = tt_free(&id).await;
    // The song before a capture can show again.
    app.listen = ListenStage::Starting(listen::Source::Tab);
    app.close_song();
    app.publish_separating();
    // The browser frees a lock some time after its release.
    sleep(50).await;
    let captures = tt_free(&id).await;
    app.listen = ListenStage::Closed;
    app.publish_separating();
    sleep(50).await;
    let closed = tt_free(&id).await;
    end(app).await;
    assert_eq!(held, ["1000"]);
    assert_eq!(released, [""; 0]);
    let free = [shown, captures, closed].map(|free| free.as_bool());
    assert_eq!(free, [Some(false), Some(false), Some(true)]);
}

/// With no Web Locks, the page cannot see the use of another tab, so each
/// copy stays.  A copy still opens and gets its stem.  A delete of all data
/// refuses the trim too.
#[wasm_bindgen_test]
async fn the_trim_removes_nothing_with_no_web_locks_and_during_a_delete() {
    store::test_wipe().await;
    let mut app = page().await;
    plant("1000", Some("1")).await;
    tt_hide_locks();
    trim(&mut app, 0).await;
    let left = sessions().await;
    let copy = new_copy(&["drums"]);
    let id = in_frame(&mut app, move |host| host.open_copy(copy)).await;
    let given = match &id {
        Ok(id) => give(&mut app, id, 0, 1_000).await,
        Err(e) => Err(e.clone()),
    };
    tt_show_locks();
    app.close_song();
    app.publish_separating();
    let mut deletes = page().await;
    deletes.prepare_reset();
    trim(&mut deletes, 0).await;
    let after = sessions().await.len();
    end(app).await;
    assert_eq!(left, ["1000"]);
    assert_eq!(given, Ok(()));
    assert_eq!(after, 2);
}

/// `start_web` with no extension trims nothing: only a call of the
/// extension does.  The page of a song of today holds no lock.
#[wasm_bindgen_test]
async fn a_song_of_today_holds_no_lock() {
    store::test_wipe().await;
    let mut app = page().await;
    let song = store::save_sources(&[("acme.wav".into(), wav(0, 1_000))], 44_100)
        .await
        .expect("saved");
    let open = {
        let id = song.clone();
        in_frame(&mut app, move |host| host.open_kept(&id)).await
    };
    let shown = seen(&mut app).is_some();
    let free = tt_free(&song).await;
    end(app).await;
    assert_eq!((open, shown), (Ok(()), true));
    assert_eq!(free.as_bool(), Some(true));
}

//! Browser tests of the extension point (`cargo run -p xtask -- web-test`):
//! the title, the songs in browser storage and `open_kept`, with a fake
//! extension.  The native tests are in `app/tests/extension.rs`.

use super::separation_tests::{app_with_a_stored_song, finish, sleep};
use super::*;
use extension::{Extension, Host};
use std::cell::RefCell;
use std::rc::Rc;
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
fn in_frame<T: 'static>(app: &mut StemApp, work: impl FnOnce(&mut Host<'_>) -> T + 'static) -> T {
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
    let met = open(&mut app);
    app.prepare_reset();
    let met = met.await;
    let after = open(&mut app).await;
    finish(app, &id).await;
    assert_eq!(listening, Err(listen::LISTENING_HOVER.into()));
    assert!(met.is_err(), "an open that a delete meets");
    assert_eq!(after, Err("The page deletes its data now.".into()));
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

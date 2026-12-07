//! Browser tests of the rename of a kept song on the page (Step 2 of
//! `plans/completed/listen-along-m5.md`).  The separation worker is the page's
//! `Separator` with a spy on its posts, and the test delivers its replies.

use super::separation_tests::{
    FRAMES, NAMES, app_with_a_stored_song, deliver_stored_and_done, finish, meta_of, plant_parts,
    press_separate, sleep, stem_wave, tone,
};
use super::*;
use wasm_bindgen_test::*;

/// Waits up to 5 s, with no frame, until the inbox holds what `done` asks.
async fn inbox_holds(app: &StemApp, done: impl Fn(&Inbox) -> bool) -> bool {
    for _ in 0..250 {
        if done(&app.pending.borrow()) {
            return true;
        }
        sleep(20).await;
    }
    done(&app.pending.borrow())
}

/// Waits for `count` rename results and the list that follows them, then
/// applies the inbox.
async fn apply_renames(app: &mut StemApp, count: usize) {
    let came = inbox_holds(app, |inbox| {
        inbox.renamed.len() >= count && inbox.sessions.is_some()
    })
    .await;
    assert!(came, "{count} rename results came");
    app.apply_inbox(&egui::Context::default());
}

/// The name of session `id` in the page's Storage list.
fn listed_name(app: &StemApp, id: &str) -> Option<String> {
    app.sessions
        .iter()
        .find(|(got, _)| got == id)
        .map(|(_, meta)| meta.name.clone())
}

/// A song that is not the separated one shows, so the end text of a
/// separation names the separated song.
fn show_another_song(app: &mut StemApp) {
    app.open_memory_song(Song {
        sample_rate: 44_100,
        frames: FRAMES,
        stems: vec![Stem {
            name: "beachape".into(),
            left: tone(FRAMES).into(),
            right: tone(FRAMES).into(),
        }],
    });
    app.session = None;
    app.song_name = Some("beachape".into());
}

/// The open of session `id` that starts now: its token, and what it read.
async fn open_now(app: &StemApp, id: &str) -> (u64, Opened) {
    let token = app.next_open();
    let failing = decoder::DecodeClient::new("./no-such-decode-worker.js");
    let opened = restore_stored(id, &failing, MEMORY_PATH_MAX_FRAMES).await;
    let opened = opened.and_then(Result::ok).map(|(opened, _, _)| opened);
    (token, opened.expect("the song opens"))
}

/// The open of `token` lands with `opened`.
fn land(app: &mut StemApp, token: u64, opened: Opened) {
    app.pending.borrow_mut().put_song(token, Ok(opened));
    app.apply_inbox(&egui::Context::default());
}

/// M5: a rename of the open song shows in its Storage entry, in
/// `song_name` and in the name of a save that starts after it.
#[wasm_bindgen_test]
async fn a_rename_of_the_open_song_names_its_entry_and_a_later_save() {
    let (mut app, _posts, id) = app_with_a_stored_song().await;
    app.rename_song(&id, "  lloyd  ");
    apply_renames(&mut app, 1).await;
    let listed = listed_name(&app, &id);
    let name = app.song_name.clone();
    let status = app.status.clone();
    app.start_save(Some(0), export::Format::Wav);
    let save = app.saving.as_ref().map(|s| s.order.name.clone());
    app.saving = None;
    let meta = meta_of(&id).await;
    store::test_remove(store::SAVES).await;
    finish(app, &id).await;
    assert_eq!(listed.as_deref(), Some("lloyd"), "the Storage entry");
    assert_eq!(name.as_deref(), Some("lloyd"), "song_name");
    assert_eq!(meta.name, "lloyd");
    assert_eq!(status, renamed_text("acme", "lloyd"));
    assert_eq!(save.as_deref(), Some("lloyd - acme.wav"), "the save's name");
}

/// M5: an empty name, or a name of only spaces, is refused: no write runs,
/// and the old name stays in `meta`, `song_name` and the job.
#[wasm_bindgen_test]
async fn an_empty_name_is_refused_and_writes_nothing() {
    let (mut app, _posts, id) = app_with_a_stored_song().await;
    press_separate(&mut app).await;
    store::tests::spy();
    app.rename_song(&id, "");
    app.rename_song(&id, "   ");
    sleep(300).await;
    let record = store::tests::stop_spy();
    let results = app.pending.borrow().renamed.len();
    app.apply_inbox(&egui::Context::default());
    let name = app.song_name.clone();
    let job = app.separating.as_ref().and_then(|j| j.name.clone());
    let meta = meta_of(&id).await;
    finish(app, &id).await;
    assert_eq!(record, "", "no write");
    assert_eq!(results, 0, "no rename result");
    assert_eq!(meta.name, "acme");
    assert_eq!(name.as_deref(), Some("acme"));
    assert_eq!(job.as_deref(), Some("acme"));
}

/// When a rename comes in a storage-path separation.
#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    /// Before `done`: the job in the slot takes the new name.
    BeforeDone,
    /// After `done` and before the stems arrive.
    AfterDone,
    /// Before `done`, of another session: the job keeps its name.
    OfAnotherSession,
}

/// M5: a rename of a song while its storage-path separation runs keeps the
/// stems, and the end text names the new name.  A rename of another session
/// leaves the job's name.
#[wasm_bindgen_test]
async fn a_rename_during_a_stored_separation_keeps_the_stems_and_names_the_end() {
    for when in [When::BeforeDone, When::AfterDone, When::OfAnotherSession] {
        let (mut app, _posts, id) = app_with_a_stored_song().await;
        let wav = engine::wav::encode_pcm16(&tone(FRAMES), &tone(FRAMES), 44_100);
        let other = store::save_sources(
            &[("beachape.wav".into(), separation_tests::wav_blob(&wav))],
            44_100,
        )
        .await
        .expect("another session");
        plant_parts(&id, &NAMES).await;
        press_separate(&mut app).await;
        show_another_song(&mut app);
        match when {
            When::BeforeDone => app.rename_song(&id, "lloyd"),
            When::OfAnotherSession => app.rename_song(&other, "lloyd"),
            When::AfterDone => {}
        }
        if when != When::AfterDone {
            apply_renames(&mut app, 1).await;
        }
        let job = app.separating.as_ref().and_then(|j| j.name.clone());
        deliver_stored_and_done(&mut app);
        if when == When::AfterDone {
            app.rename_song(&id, "lloyd");
        }
        let came = inbox_holds(&app, |inbox| {
            inbox.stored.is_some() && (when != When::AfterDone || !inbox.renamed.is_empty())
        })
        .await;
        app.apply_inbox(&egui::Context::default());
        let status = app.status.clone();
        let meta = meta_of(&id).await;
        store::forget(&other).await;
        finish(app, &id).await;
        assert!(came, "{when:?}: the stems came");
        let (want, job_want) = match when {
            When::OfAnotherSession => ("acme", Some("acme")),
            When::BeforeDone => ("lloyd", Some("lloyd")),
            When::AfterDone => ("lloyd", Some("acme")),
        };
        assert_eq!(job.as_deref(), job_want, "{when:?}: the job's name");
        assert!(
            status.starts_with(&format!("Separated \"{want}\" into 6 stems")),
            "{when:?}: {status}"
        );
        assert_eq!(meta.stems, NAMES, "{when:?}: the stems are kept");
        let name = if when == When::OfAnotherSession {
            "acme"
        } else {
            "lloyd"
        };
        assert_eq!(meta.name, name, "{when:?}: the name in meta");
    }
}

/// M5: on the memory path, a rename while `save_stems` runs keeps the
/// stems, and the kept text names the new name.
#[wasm_bindgen_test]
async fn a_rename_while_the_memory_path_saves_names_the_kept_text() {
    let (mut app, _posts, id) = app_with_a_stored_song().await;
    let job = SeparationJob {
        stage: JobStage::Memory,
        ..app.separation_job().expect("a job")
    };
    show_another_song(&mut app);
    let stems: Vec<Stem> = NAMES
        .iter()
        .enumerate()
        .map(|(k, name)| Stem {
            name: name.to_string(),
            left: stem_wave(k).into(),
            right: stem_wave(k).into(),
        })
        .collect();
    app.apply_separated(job, stems, 2.0);
    app.rename_song(&id, "lloyd");
    let came = inbox_holds(&app, |inbox| {
        !inbox.memory_saved.is_empty() && !inbox.renamed.is_empty()
    })
    .await;
    app.apply_inbox(&egui::Context::default());
    let status = app.status.clone();
    let meta = meta_of(&id).await;
    finish(app, &id).await;
    assert!(came, "the save and the rename ended");
    assert!(
        status.starts_with("Separated \"lloyd\" into 6 stems"),
        "{status}"
    );
    assert_eq!(meta.stems, NAMES, "the stems are kept");
    assert_eq!(meta.name, "lloyd");
}

/// M5: an open reads `meta` with no lock.  An open that read the old name
/// and lands after the rename shows the new name.  An open that starts
/// after the rename takes the name that it read, as from another tab, and
/// the job of the song takes it too.
#[wasm_bindgen_test]
async fn an_open_takes_the_newest_name() {
    let (mut app, _posts, id) = app_with_a_stored_song().await;
    let (token, before) = open_now(&app, &id).await;
    let read = before.name.clone();
    app.rename_song(&id, "lloyd");
    apply_renames(&mut app, 1).await;
    land(&mut app, token, before);
    let after_old_open = app.song_name.clone();
    // Another tab renames the song.
    store::rename(&id, "beachape").await.expect("renamed");
    let (token, later) = open_now(&app, &id).await;
    land(&mut app, token, later);
    let after_new_open = app.song_name.clone();
    let job = SeparationJob {
        name: Some("lloyd".into()),
        ..app.separation_job().expect("a job")
    };
    let job_name = app.job_name(&job);
    sleep(100).await;
    finish(app, &id).await;
    assert_eq!(
        read.as_deref(),
        Some("acme"),
        "the first open read the old name"
    );
    assert_eq!(after_old_open.as_deref(), Some("lloyd"));
    assert_eq!(after_new_open.as_deref(), Some("beachape"));
    assert_eq!(job_name, "beachape", "job_name gives the open song's name");
}

/// M5: a rename that fails says why, and changes nothing.
#[wasm_bindgen_test]
async fn a_failed_rename_says_why_and_keeps_the_name() {
    let (mut app, _posts, id) = app_with_a_stored_song().await;
    assert!(store::forget(&id).await, "forgotten");
    app.rename_song(&id, "lloyd");
    apply_renames(&mut app, 1).await;
    let status = app.status.clone();
    let name = app.song_name.clone();
    finish(app, &id).await;
    assert!(status.starts_with("Not renamed: "), "{status}");
    assert!(status.ends_with('.'), "{status}");
    assert_eq!(name.as_deref(), Some("acme"));
}

/// M5: this page renames a song to "lloyd", then another tab renames it to
/// "acme".  The page opens it and separates it: `song_name` and the end
/// text name "acme".
#[wasm_bindgen_test]
async fn a_rename_of_another_tab_wins_after_an_open() {
    let (mut app, _posts, id) = app_with_a_stored_song().await;
    plant_parts(&id, &NAMES).await;
    app.rename_song(&id, "lloyd");
    apply_renames(&mut app, 1).await;
    store::rename(&id, "acme").await.expect("renamed");
    let (token, opened) = open_now(&app, &id).await;
    land(&mut app, token, opened);
    let name = app.song_name.clone();
    press_separate(&mut app).await;
    show_another_song(&mut app);
    deliver_stored_and_done(&mut app);
    let came = inbox_holds(&app, |inbox| inbox.stored.is_some()).await;
    app.apply_inbox(&egui::Context::default());
    let status = app.status.clone();
    finish(app, &id).await;
    assert!(came, "the stems came");
    assert_eq!(name.as_deref(), Some("acme"));
    assert!(
        status.starts_with("Separated \"acme\" into 6 stems"),
        "{status}"
    );
}

/// M5: two rename results in one inbox both apply.
#[wasm_bindgen_test]
async fn two_rename_results_in_one_inbox_both_apply() {
    let (mut app, _posts, id) = app_with_a_stored_song().await;
    let wav = engine::wav::encode_pcm16(&tone(FRAMES), &tone(FRAMES), 44_100);
    let other = store::save_sources(
        &[("beachape.wav".into(), separation_tests::wav_blob(&wav))],
        44_100,
    )
    .await
    .expect("another session");
    app.rename_song(&other, "acme");
    app.rename_song(&id, "lloyd");
    apply_renames(&mut app, 2).await;
    let names = (listed_name(&app, &id), listed_name(&app, &other));
    let name = app.song_name.clone();
    let entries = (
        app.renamed.get(&id).map(|(n, _)| n.clone()),
        app.renamed.get(&other).map(|(n, _)| n.clone()),
    );
    store::forget(&other).await;
    finish(app, &id).await;
    assert_eq!(names, (Some("lloyd".into()), Some("acme".into())));
    assert_eq!(name.as_deref(), Some("lloyd"));
    assert_eq!(entries, (Some("lloyd".into()), Some("acme".into())));
}

/// M5: a rename in another tab shows in this page's Storage list when the
/// list opens again.  The list asks for the sessions once at each open.
#[wasm_bindgen_test]
async fn a_rename_in_another_tab_shows_when_the_list_opens_again() {
    let (mut app, _posts, id) = app_with_a_stored_song().await;
    app.sessions = store::list().await;
    app.storage_shown(false);
    // Another tab renames the song.
    store::rename(&id, "lloyd").await.expect("renamed");
    app.storage_shown(true);
    let came = inbox_holds(&app, |inbox| inbox.sessions.is_some()).await;
    app.apply_inbox(&egui::Context::default());
    let listed = listed_name(&app, &id);
    app.storage_shown(true);
    sleep(300).await;
    let again = app.pending.borrow().sessions.is_some();
    finish(app, &id).await;
    assert!(came, "the open of the list asks for the sessions");
    assert_eq!(listed.as_deref(), Some("lloyd"));
    assert!(!again, "a list that stays open asks for no refresh");
}

/// Review round 1 of M5, finding 1-7: "Rename…" is on while a song
/// separates, and off while the reset dialog shows or a reset runs.
#[wasm_bindgen_test]
async fn rename_is_on_while_a_song_separates_and_off_during_a_reset() {
    let (mut app, _posts, id) = app_with_a_stored_song().await;
    press_separate(&mut app).await;
    let separating = (app.separating.is_some(), app.rename_on());
    app.reset = ResetStage::Asking;
    let resetting = app.rename_on();
    app.reset = ResetStage::Closed;
    finish(app, &id).await;
    assert_eq!(separating, (true, true), "on while the song separates");
    assert!(!resetting, "off while the reset dialog shows");
}

/// Review round 2 of M5, nit 2-2: the Storage entry of a song whose stems a
/// separation writes has "Rename…" on and "Forget" off.  During a reset,
/// "Rename…" is off.  The open song's entry has no "Open".
#[wasm_bindgen_test]
async fn the_storage_entry_follows_the_separation_the_reset_and_the_open_song() {
    let (mut app, _posts, id) = app_with_a_stored_song().await;
    press_separate(&mut app).await;
    let meta = meta_of(&id).await;
    let separating = app.storage_row_of(&id, &meta);
    let while_separating = (
        separating.can_rename,
        separating.can_forget,
        separating.current,
    );
    app.reset = ResetStage::Asking;
    let resetting = app.storage_row_of(&id, &meta).can_rename;
    app.reset = ResetStage::Closed;
    finish(app, &id).await;
    assert_eq!(
        while_separating,
        (true, false, true),
        "Rename on, Forget off, and the open song's entry has no Open"
    );
    assert!(!resetting, "Rename is off during a reset");
}

/// Review round 2 of M5, nit 2-6: stems held for an open of their song,
/// then a rename of the song, then a failed open.  The status line says
/// where the stems are kept, with the new name.
#[wasm_bindgen_test]
async fn held_stems_of_a_failed_open_name_the_new_name() {
    let (mut app, _posts, id) = app_with_a_stored_song().await;
    plant_parts(&id, &NAMES).await;
    press_separate(&mut app).await;
    show_another_song(&mut app);
    let token = app.next_open();
    app.opening = Some((token, id.clone()));
    deliver_stored_and_done(&mut app);
    let came = inbox_holds(&app, |inbox| inbox.stored.is_some()).await;
    app.apply_inbox(&egui::Context::default());
    let held = app.stems_for_opening.is_some();
    app.rename_song(&id, "lloyd");
    apply_renames(&mut app, 1).await;
    {
        let mut pending = app.pending.borrow_mut();
        pending.put_song(token, Err(anyhow::anyhow!("the test fails the open")));
        pending.open_done = Some(token);
    }
    app.apply_inbox(&egui::Context::default());
    let status = app.status.clone();
    finish(app, &id).await;
    assert!(came && held, "the stems are held for the open");
    assert!(
        status.starts_with("Separated \"lloyd\" into 6 stems"),
        "{status}"
    );
}

/// One frame of the rename dialog alone, with `events`.
fn dialog_frame(app: &mut StemApp, ctx: &egui::Context, events: Vec<egui::Event>) {
    let input = egui::RawInput {
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| app.rename_dialog(ui.ctx()));
    output.textures_delta.clear();
}

/// The flag of the keyboard follows the rename dialog: true while it is
/// open, false after Escape closes it (TD-125).
#[wasm_bindgen_test]
fn the_keyboard_flag_follows_the_rename_dialog() {
    let mut app = StemApp::default();
    let ctx = egui::Context::default();
    app.keyboard_wanted.set(true);
    dialog_frame(&mut app, &ctx, Vec::new());
    let closed_at_start = app.keyboard_wanted.get();
    app.rename = Some(rename::Rename::new("1792640000000", "beachape"));
    dialog_frame(&mut app, &ctx, Vec::new());
    dialog_frame(&mut app, &ctx, Vec::new());
    let open = app.keyboard_wanted.get();
    let escape = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    dialog_frame(&mut app, &ctx, vec![escape]);
    let closed = (app.rename.is_none(), app.keyboard_wanted.get());
    assert!(!closed_at_start, "no dialog, no keyboard");
    assert!(open, "the open dialog wants the keyboard");
    assert_eq!(closed, (true, false), "Escape closes the dialog");
}

/// The DOM shape of eframe's canvas and text agent, in the page's body: a
/// parent with a canvas, then an element of `next_tag` after it.
fn canvas_then(
    next_tag: &str,
) -> (
    web_sys::Element,
    web_sys::HtmlCanvasElement,
    web_sys::HtmlElement,
) {
    use wasm_bindgen::JsCast;
    let document = web_sys::window().unwrap().document().unwrap();
    let parent = document.create_element("div").unwrap();
    let canvas = document
        .create_element("canvas")
        .unwrap()
        .dyn_into::<web_sys::HtmlCanvasElement>()
        .unwrap();
    let next = document
        .create_element(next_tag)
        .unwrap()
        .dyn_into::<web_sys::HtmlElement>()
        .unwrap();
    parent.append_child(&canvas).unwrap();
    parent.append_child(&next).unwrap();
    document.body().unwrap().append_child(&parent).unwrap();
    (parent, canvas, next)
}

/// Whether `element` has the page's focus.
fn has_focus(element: &web_sys::HtmlElement) -> bool {
    let document = web_sys::window().unwrap().document().unwrap();
    document
        .active_element()
        .is_some_and(|active| active == **element)
}

/// The click listener of the keyboard focuses the `<input>` after the
/// canvas only while the flag is on.  The test canvas and input have the
/// DOM shape of eframe's canvas and text agent.  A synthetic click is not a
/// user gesture: this test pins the wiring, not the iOS keyboard (TD-125).
#[wasm_bindgen_test]
fn a_click_focuses_the_text_agent_only_while_the_keyboard_flag_is_on() {
    let (parent, canvas, agent) = canvas_then("input");
    let wanted = std::rc::Rc::new(std::cell::Cell::new(false));
    focus_agent_on_click(&canvas, wanted.clone()).expect("the listener is added");
    canvas.click();
    let focused_while_off = has_focus(&agent);
    wanted.set(true);
    canvas.click();
    let focused_while_on = has_focus(&agent);
    agent.blur().unwrap();
    wanted.set(false);
    canvas.click();
    let focused_after_off = has_focus(&agent);
    parent.remove();
    assert!(!focused_while_off, "no focus while the flag is off");
    assert!(
        focused_while_on,
        "a click focuses the agent while the flag is on"
    );
    assert!(!focused_after_off, "no focus after the flag goes off");
}

/// The click listener focuses only an `<input>` after the canvas: a
/// focusable element of another kind there keeps its focus state.
#[wasm_bindgen_test]
fn a_click_focuses_no_element_after_the_canvas_but_an_input() {
    let (parent, canvas, next) = canvas_then("div");
    next.set_tab_index(-1);
    let wanted = std::rc::Rc::new(std::cell::Cell::new(true));
    focus_agent_on_click(&canvas, wanted).expect("the listener is added");
    canvas.click();
    let focused = has_focus(&next);
    next.focus().unwrap();
    let focusable = has_focus(&next);
    next.blur().unwrap();
    parent.remove();
    assert!(focusable, "the test element can take the focus");
    assert!(!focused, "a click does not focus a div after the canvas");
}

/// The click listener is in the capture phase, so it runs before a
/// listener on the canvas can stop the click.
#[wasm_bindgen_test]
fn the_click_listener_runs_before_the_canvas_can_stop_the_click() {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    let (parent, canvas, agent) = canvas_then("input");
    let stop = Closure::<dyn Fn(web_sys::Event)>::new(|event: web_sys::Event| {
        event.stop_propagation();
    });
    canvas
        .add_event_listener_with_callback("click", stop.as_ref().unchecked_ref())
        .unwrap();
    let wanted = std::rc::Rc::new(std::cell::Cell::new(true));
    focus_agent_on_click(&canvas, wanted).expect("the listener is added");
    canvas.click();
    let focused = has_focus(&agent);
    agent.blur().unwrap();
    parent.remove();
    assert!(
        focused,
        "the click focuses the agent before the canvas stops it"
    );
}

/// The page's options keep the default of a touch's start and end.  The
/// click listener reads the flag of the app that gets it.  So a click
/// focuses the text agent only while the app's rename dialog is open
/// (TD-125).
#[wasm_bindgen_test]
fn the_page_options_keep_a_touch_default_and_the_app_flag_drives_the_click() {
    let (parent, canvas, agent) = canvas_then("input");
    let (options, keyboard_wanted) = web_options(&canvas);
    let press = egui::Event::PointerButton {
        pos: egui::pos2(10.0, 20.0),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    };
    let keeps_press = !(options.should_prevent_default)(&press);
    let keeps_gone = !(options.should_prevent_default)(&egui::Event::PointerGone);
    let mut app = StemApp::default().with_keyboard_flag(keyboard_wanted);
    let ctx = egui::Context::default();
    dialog_frame(&mut app, &ctx, Vec::new());
    canvas.click();
    let focused_while_closed = has_focus(&agent);
    app.rename = Some(rename::Rename::new("1792640000000", "beachape"));
    dialog_frame(&mut app, &ctx, Vec::new());
    canvas.click();
    let focused_while_open = has_focus(&agent);
    agent.blur().unwrap();
    parent.remove();
    assert!(keeps_press, "a touch's start and end keep their default");
    assert!(
        keeps_gone,
        "the PointerGone of a touch's end keeps its default"
    );
    assert!(!focused_while_closed, "no focus with no rename dialog");
    assert!(
        focused_while_open,
        "a click focuses the agent while the app's dialog is open"
    );
}

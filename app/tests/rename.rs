//! The controls of the rename of a kept song: the dialog, an entry of the
//! Storage list, and the status row with "Name it…" (M5 of
//! `plans/completed/listen-along.md`).  Native only: egui_kittest renders
//! through wgpu.
#![cfg(not(target_arch = "wasm32"))]

use app::rename::{
    NAME_IT_BUTTON, RENAME_BUTTON, RENAME_ENTRY, RENAME_TITLE, Rename, RenameOutcome, Row,
    RowPress, STORAGE_MENU_ROOM, dialog, list_room, status_row, storage_list, storage_row,
};
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, SnapshotResults};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The lock that each snapshot test takes before it renders.
static RENDER: Mutex<()> = Mutex::new(());

/// Lets one snapshot test render through wgpu at a time, as in
/// `tests/listen.rs` (TD-110).
fn one_render_at_a_time() -> MutexGuard<'static, ()> {
    RENDER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The size of the app's window in `ui.rs`.
const SIZE: [f32; 2] = [1100.0, 600.0];

/// The name of a capture from its route and its time.
const CAPTURE: &str = "Input capture 2026-12-06 16-51";

/// The dialog's state, and its outcome after the last frame.
type DialogState = (Rename, Option<RenameOutcome>);

/// The dialog for the capture, with `text` in its field.
fn dialog_harness(text: &str) -> Harness<'static, DialogState> {
    dialog_harness_at(text, SIZE)
}

/// The dialog for the capture, with `text` in its field, on a screen of
/// `size` points.
fn dialog_harness_at(text: &str, size: [f32; 2]) -> Harness<'static, DialogState> {
    let rename = Rename {
        text: text.to_string(),
        ..Rename::new("1792640000000", CAPTURE)
    };
    let mut h = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(1.0)
        .build_ui_state(
            |ui, (rename, outcome): &mut DialogState| {
                if outcome.is_none() {
                    *outcome = dialog(ui.ctx(), rename);
                }
            },
            (rename, None),
        );
    h.run();
    h
}

fn outcome(h: &Harness<'static, DialogState>) -> Option<RenameOutcome> {
    h.state().1.clone()
}

fn rename_is_off(h: &Harness<'static, DialogState>) -> bool {
    h.get_by_label(RENAME_BUTTON).accesskit_node().is_disabled()
}

/// On a phone's screen, 390 points wide, the whole dialog shows: its
/// title, its field and its buttons stay inside the screen.
#[test]
fn the_dialog_fits_the_screen_of_a_phone() {
    let phone = [390.0, 844.0];
    let h = dialog_harness_at(CAPTURE, phone);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(phone[0], phone[1]));
    let field = h.get_by_role(egui::accesskit::Role::TextInput).rect();
    let title = h.get_by_label(RENAME_TITLE).rect();
    let cancel = h.get_by_label("Cancel").rect();
    for (what, rect) in [("title", title), ("field", field), ("Cancel", cancel)] {
        assert!(
            screen.contains_rect(rect),
            "the {what} at {rect:?} is off the screen"
        );
    }
}

#[test]
fn the_dialog_starts_with_the_old_name() {
    let h = dialog_harness(&Rename::new("1792640000000", CAPTURE).text);
    assert!(h.query_by_label(RENAME_TITLE).is_some());
    assert!(
        h.query_by_label(&format!("A new name for \"{CAPTURE}\":"))
            .is_some()
    );
    assert!(!rename_is_off(&h), "the old name is a name");
    assert_eq!(outcome(&h), None);
}

#[test]
fn rename_gives_the_text_of_the_field() {
    let mut h = dialog_harness("lloyd at acme");
    h.get_by_label(RENAME_BUTTON).click();
    h.run();
    assert_eq!(
        outcome(&h),
        Some(RenameOutcome::Rename("lloyd at acme".into()))
    );
}

#[test]
fn enter_in_the_field_gives_the_text_of_the_field() {
    let mut h = dialog_harness("beachape");
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(outcome(&h), Some(RenameOutcome::Rename("beachape".into())));
}

/// Intent review of M5, finding I1: the field selects the old name when
/// the dialog opens, so typing replaces it.  A later frame does not select
/// again, so more typing goes after the new text.  An arrow key ends the
/// selection, so the old name can be edited.
#[test]
fn typing_replaces_the_old_name_then_adds_to_the_new_one() {
    let mut h = dialog_harness(CAPTURE);
    let field = h.get_by_role(egui::accesskit::Role::TextInput);
    field.type_text("lloyd");
    h.run();
    h.get_by_role(egui::accesskit::Role::TextInput)
        .type_text(" acme");
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(
        outcome(&h),
        Some(RenameOutcome::Rename("lloyd acme".into()))
    );

    let mut h = dialog_harness(CAPTURE);
    h.get_by_role(egui::accesskit::Role::TextInput)
        .type_text("lloyd");
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(outcome(&h), Some(RenameOutcome::Rename("lloyd".into())));

    // An arrow key ends the selection, so the old name can be edited.
    let mut h = dialog_harness(CAPTURE);
    h.key_press(egui::Key::ArrowRight);
    h.run();
    h.get_by_role(egui::accesskit::Role::TextInput)
        .type_text(" lloyd");
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(
        outcome(&h),
        Some(RenameOutcome::Rename(format!("{CAPTURE} lloyd")))
    );
}

/// The state of a page whose button opens the dialog for the capture.
type OpenedState = (Option<Rename>, Option<RenameOutcome>);

/// Review round 4 of M5, finding 4-1: a dialog opened from the keyboard
/// (Tab, then Enter on the button) selects the old name once the field
/// has the focus, so typing replaces it, as after a click.
#[test]
fn a_dialog_opened_from_the_keyboard_selects_the_old_name() {
    let mut h = Harness::builder()
        .with_size(SIZE)
        .with_pixels_per_point(1.0)
        .build_ui_state(
            |ui, (open, outcome): &mut OpenedState| {
                if ui.button("Name it").clicked() {
                    *open = Some(Rename::new("1792640000000", CAPTURE));
                }
                if let Some(rename) = open
                    && outcome.is_none()
                {
                    *outcome = dialog(ui.ctx(), rename);
                }
            },
            (None, None),
        );
    h.run();
    h.key_press(egui::Key::Tab);
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    h.get_by_role(egui::accesskit::Role::TextInput)
        .type_text("lloyd");
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(h.state().1, Some(RenameOutcome::Rename("lloyd".into())));
}

#[test]
fn an_empty_name_turns_rename_off_and_enter_does_nothing() {
    for text in ["", "   "] {
        let mut h = dialog_harness(text);
        assert!(rename_is_off(&h), "{text:?}: Rename is off");
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(outcome(&h), None, "{text:?}: Enter gives no outcome");
    }
}

#[test]
fn cancel_and_escape_close_the_dialog() {
    let mut h = dialog_harness("lloyd");
    h.get_by_label("Cancel").click();
    h.run();
    assert_eq!(outcome(&h), Some(RenameOutcome::Cancelled));

    let mut h = dialog_harness("lloyd");
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(outcome(&h), Some(RenameOutcome::Cancelled));
}

/// Which song an entry of the Storage list shows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    /// A song that is not open.
    Kept,
    /// The open song.
    Open,
    /// A song whose stems a separation writes now.
    Separating,
}

fn row_of(entry: Entry) -> Row<'static> {
    Row {
        name: CAPTURE,
        separated: entry != Entry::Kept,
        current: entry == Entry::Open,
        can_open: true,
        can_rename: true,
        can_forget: entry != Entry::Separating,
        forget_off: "A separation is writing this song's stems; forget it once the separation ends",
    }
}

/// The entries of the Storage list, one for each of `entries`; the state is
/// the last press, with its entry.
fn rows_harness(entries: &'static [Entry]) -> Harness<'static, Option<(Entry, RowPress)>> {
    let mut h = Harness::builder()
        .with_size([700.0, 180.0])
        .with_pixels_per_point(1.0)
        .build_ui_state(
            move |ui, pressed: &mut Option<(Entry, RowPress)>| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let rows: Vec<Row> = entries.iter().map(|e| row_of(*e)).collect();
                    if let Some((k, press)) = storage_list(ui, &rows, 1_000.0) {
                        *pressed = Some((entries[k], press));
                    }
                });
            },
            None,
        );
    h.run();
    h
}

#[test]
fn each_button_of_an_entry_gives_its_press() {
    for (label, press) in [
        ("Open", RowPress::Open),
        (RENAME_ENTRY, RowPress::Rename),
        ("Forget", RowPress::Forget),
    ] {
        let mut h = rows_harness(&[Entry::Kept]);
        h.get_by_label(label).click();
        h.run();
        assert_eq!(*h.state(), Some((Entry::Kept, press)), "{label}");
    }
}

#[test]
fn the_open_song_has_no_open_and_a_separating_song_cannot_be_forgotten() {
    let h = rows_harness(&[Entry::Open]);
    assert!(
        h.query_by_label("Open").is_none(),
        "no Open for the open song"
    );
    assert!(h.query_by_label(RENAME_ENTRY).is_some());
    let mut h = rows_harness(&[Entry::Separating]);
    let forget = h.get_by_label("Forget").accesskit_node().is_disabled();
    assert!(forget, "Forget is off while a separation writes the stems");
    h.get_by_label(RENAME_ENTRY).click();
    h.run();
    assert_eq!(
        *h.state(),
        Some((Entry::Separating, RowPress::Rename)),
        "a rename is on while a separation writes the stems"
    );
}

/// Review round 1 of M5, finding 1-7: an entry with `can_rename` false,
/// as while the reset dialog shows or a reset runs, has "Rename…" off.
#[test]
fn rename_is_off_in_an_entry_that_cannot_rename() {
    let mut h = Harness::builder()
        .with_size([700.0, 160.0])
        .with_pixels_per_point(1.0)
        .build_ui_state(
            |ui, pressed: &mut Option<RowPress>| {
                let row = Row {
                    can_rename: false,
                    ..row_of(Entry::Kept)
                };
                if let Some(press) = storage_row(ui, &row) {
                    *pressed = Some(press);
                }
            },
            None,
        );
    h.run();
    let off = h.get_by_label(RENAME_ENTRY).accesskit_node().is_disabled();
    assert!(off, "Rename… is off");
    h.get_by_label(RENAME_ENTRY).click();
    h.run();
    assert_eq!(*h.state(), None, "a click gives no press");
}

/// A name of 60 characters.
const LONG_NAME: &str = "lloyd at acme, a long take of beachape, kept in this browser";

/// Intent review of M5, round 2, finding I2-1: on a screen 390 points
/// wide, as a phone's, each button of a separated entry with a long name
/// stays on the screen.  The name wraps on its own line.
#[test]
fn an_entry_with_a_long_name_fits_a_phone() {
    assert_eq!(LONG_NAME.chars().count(), 60);
    let h = Harness::builder()
        .with_size([390.0, 200.0])
        .with_pixels_per_point(1.0)
        .build_ui(|ui| {
            let row = Row {
                name: LONG_NAME,
                ..row_of(Entry::Kept)
            };
            let row = Row {
                separated: true,
                ..row
            };
            storage_row(ui, &row);
        });
    for label in ["Open", RENAME_ENTRY, "Forget"] {
        let right = h.get_by_label(label).rect().max.x;
        assert!(right <= 390.0, "{label} ends at {right}, past 390");
    }
    // Review round 6 of M5: the name wraps on its own line.
    let name = h.get_by_label(&format!("{LONG_NAME}, separated")).rect();
    assert!(
        name.max.x <= 390.0,
        "the name ends at {}, past 390",
        name.max.x
    );
    let button = h.get_by_label("Forget").rect().height();
    assert!(
        name.height() > 1.5 * button,
        "the name is {} high, not more than one line ({button})",
        name.height()
    );
}

/// Intent review of M5, round 3, finding I3-1: on a short screen, a list
/// of 20 entries stays on the screen and scrolls, so the last "Forget"
/// comes into view.
#[test]
fn a_long_list_scrolls_on_a_short_screen() {
    let names: Vec<String> = (1..=20).map(|k| format!("lloyd take {k}")).collect();
    let mut h = Harness::builder()
        .with_size([390.0, 500.0])
        .with_pixels_per_point(1.0)
        .build_ui_state(
            move |ui, list: &mut Option<(egui::Rect, f32)>| {
                let rows: Vec<Row> = names
                    .iter()
                    .map(|name| Row {
                        name,
                        ..row_of(Entry::Kept)
                    })
                    .collect();
                let max_height = ui.available_height() - 100.0;
                let shown = ui.scope(|ui| storage_list(ui, &rows, max_height));
                *list = Some((shown.response.rect, max_height));
            },
            None,
        );
    h.run();
    let (list, max_height) = h.state().expect("the list shows");
    // Review round 8 of M5: the list keeps within its `max_height`, which
    // leaves room for what comes after it.
    assert!(
        list.height() <= max_height + 0.5,
        "the list is {} high, more than its max_height of {max_height}",
        list.height()
    );
    let forget = h.get_all_by_label("Forget").last().expect("Forget").rect();
    assert!(
        forget.min.y > list.max.y,
        "the last Forget starts out of view"
    );
    h.get_all_by_label("Forget")
        .last()
        .expect("Forget")
        .scroll_to_me();
    h.run();
    let forget = h.get_all_by_label("Forget").last().expect("Forget").rect();
    assert!(
        forget.min.y >= list.min.y && forget.max.y <= list.max.y,
        "the scroll brings the last Forget into the list: {forget:?} in {list:?}"
    );
}

/// Review round 8 of M5: the list of the Storage menu takes the screen's
/// height less the room of the rest of the menu, and never less than 80
/// points.
#[test]
fn the_list_takes_the_screen_less_the_room_of_the_menu() {
    assert_eq!(list_room(800.0), 800.0 - STORAGE_MENU_ROOM);
    assert_eq!(list_room(200.0), 80.0, "a floor of 80 points");
}

/// The status row; the state is true after a click of "Name it…".
fn status_harness(offer: bool) -> Harness<'static, bool> {
    let mut h = Harness::builder()
        .with_size([1100.0, 80.0])
        .with_pixels_per_point(1.0)
        .build_ui_state(
            move |ui, clicked: &mut bool| {
                egui::Frame::central_panel(ui.style()).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    let status = "7 stems, 12.0 s at 44100 Hz";
                    if status_row(ui, status, offer) {
                        *clicked = true;
                    }
                });
            },
            false,
        );
    h.run();
    h
}

#[test]
fn name_it_shows_only_with_the_offer_and_gives_its_click() {
    let h = status_harness(false);
    assert!(h.query_by_label("7 stems, 12.0 s at 44100 Hz").is_some());
    assert!(h.query_by_label(NAME_IT_BUTTON).is_none());
    let mut h = status_harness(true);
    assert!(h.query_by_label("7 stems, 12.0 s at 44100 Hz").is_some());
    h.get_by_label(NAME_IT_BUTTON).click();
    h.run();
    assert!(*h.state(), "the click of Name it");
}

#[test]
fn snapshots() {
    let _render = one_render_at_a_time();
    let mut results = SnapshotResults::new();
    let mut h = dialog_harness(CAPTURE);
    results.add(h.try_snapshot("rename_dialog"));
    let mut h = dialog_harness("");
    results.add(h.try_snapshot("rename_dialog_empty"));
    let mut h = rows_harness(&[Entry::Kept, Entry::Open, Entry::Separating]);
    results.add(h.try_snapshot("rename_storage_rows"));
    let mut h = status_harness(false);
    results.add(h.try_snapshot("rename_status"));
    let mut h = status_harness(true);
    results.add(h.try_snapshot("rename_status_name_it"));
}

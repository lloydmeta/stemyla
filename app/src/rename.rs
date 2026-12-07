//! The controls of the rename of a kept song (M5 of
//! `plans/completed/listen-along.md`): the dialog, one entry of the Storage
//! list, and the status row with "Name it…".  They are pure functions, so
//! the native snapshot tests draw them (`tests/rename.rs`).

use crate::store_meta::new_name;
use eframe::egui;

/// The title of the dialog.
pub const RENAME_TITLE: &str = "Rename the song";
/// The button of the dialog that renames.
pub const RENAME_BUTTON: &str = "Rename";
/// The button of each entry of the Storage list that opens the dialog.
pub const RENAME_ENTRY: &str = "Rename…";
/// The button of the status row after the stop of a capture.
pub const NAME_IT_BUTTON: &str = "Name it…";
/// The hover text of "Rename" while the name is empty.
pub const EMPTY_NAME_TEXT: &str = "A name needs at least one character that is not a space.";
/// The hover text of "Rename…".
pub const RENAME_HOVER: &str = "Give this song a new name in this browser";
/// The hover text of "Rename…" while the reset dialog shows or a reset
/// runs.
pub const RESETTING_HOVER: &str = "Wait for the reset to end";
/// The hover text of "Name it…".
pub const NAME_IT_HOVER: &str = "Give the kept song a name of your own";

/// Whether "Rename…" is on: always but while the reset dialog shows or a
/// reset runs (`resetting`).  A separation does not turn it off:
/// `store::rename` writes only the `name` line, under the lock of `meta`,
/// so the stems and the separation stay.
pub fn rename_enabled(resetting: bool) -> bool {
    !resetting
}

/// The state of the dialog: the session, its name now, and the text of the
/// field, which starts as the name now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rename {
    pub id: String,
    pub old: String,
    pub text: String,
    /// The field selected its whole text, when it first had the focus.  So
    /// typing replaces the old name, and later frames keep the cursor where
    /// the user puts it.  A dialog opened from the keyboard gets the focus
    /// one frame later, since the button keeps it at the first frame.
    pub selected: bool,
}

impl Rename {
    /// The dialog for the session `id`, named `old` now.
    pub fn new(id: &str, old: &str) -> Self {
        Self {
            id: id.to_string(),
            old: old.to_string(),
            text: old.to_string(),
            selected: false,
        }
    }
}

/// The widest the dialog's content gets, in points.
const DIALOG_WIDTH: f32 = 440.0;

/// The widest the field gets, in points.
const FIELD_WIDTH: f32 = 420.0;

/// The room, in points, between the dialog's content and the sides of a
/// narrow screen: the modal's frame and a margin.  On a phone the dialog
/// is narrower than [`DIALOG_WIDTH`], so all of it shows.
const SCREEN_MARGIN: f32 = 48.0;

/// What the dialog gave in its last frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenameOutcome {
    /// "Rename", or Enter in the field, with the text of the field.
    Rename(String),
    /// "Cancel", Escape, or a click outside the dialog.
    Cancelled,
}

/// The dialog: the title, a one-line field, "Rename" and "Cancel".  Enter
/// in the field is the same as "Rename".  While the field holds no name
/// ([`new_name`]), "Rename" is off and Enter does nothing.  `None` while it
/// stays open.
#[cfg_attr(mutants, mutants::skip)]
pub fn dialog(ctx: &egui::Context, rename: &mut Rename) -> Option<RenameOutcome> {
    let mut outcome = None;
    let modal = egui::Modal::new(egui::Id::new("rename_dialog")).show(ctx, |ui| {
        ui.set_max_width(DIALOG_WIDTH.min(ui.ctx().content_rect().width() - SCREEN_MARGIN));
        ui.heading(RENAME_TITLE);
        ui.label(format!("A new name for \"{}\":", rename.old));
        // The field takes the focus when the dialog opens, and after a
        // refused Enter.  The check comes before the field: Enter gives up
        // the focus inside it, and `lost_focus` must then stay true.
        let unfocused = ui.memory(|m| m.focused().is_none());
        let field_width = ui.available_width().min(FIELD_WIDTH);
        let field = ui.add(egui::TextEdit::singleline(&mut rename.text).desired_width(field_width));
        if unfocused {
            field.request_focus();
        }
        if !rename.selected && ui.memory(|m| m.has_focus(field.id)) {
            rename.selected = true;
            select_all(ui.ctx(), field.id, &rename.text);
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let named = new_name(&rename.text).is_some();
        ui.horizontal(|ui| {
            let pressed = ui
                .add_enabled(named, egui::Button::new(RENAME_BUTTON))
                .on_disabled_hover_text(EMPTY_NAME_TEXT)
                .clicked();
            if named && (pressed || enter) {
                outcome = Some(RenameOutcome::Rename(rename.text.clone()));
            }
            if ui.button("Cancel").clicked() {
                outcome = Some(RenameOutcome::Cancelled);
            }
        });
    });
    match outcome {
        None if modal.should_close() => Some(RenameOutcome::Cancelled),
        outcome => outcome,
    }
}

/// Selects the whole `text` of the field `id`, which has the focus, from
/// the next frame on.
fn select_all(ctx: &egui::Context, id: egui::Id, text: &str) {
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    let all = egui::text::CCursorRange::two(
        egui::text::CCursor::new(0),
        egui::text::CCursor::new(text.chars().count()),
    );
    state.cursor.set_char_range(Some(all));
    state.store(ctx, id);
}

/// One entry of the Storage list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row<'a> {
    pub name: &'a str,
    /// The song has stems.
    pub separated: bool,
    /// The song is the open song.
    pub current: bool,
    pub can_open: bool,
    /// Off only while the reset dialog shows or a reset runs.
    pub can_rename: bool,
    pub can_forget: bool,
    /// Why "Forget" is off, when it is.
    pub forget_off: &'a str,
}

/// A press of a button of an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowPress {
    Open,
    Rename,
    Forget,
}

/// An entry of the Storage list: the name and ", separated" on a line of
/// their own, which wraps, then "Open" (not for the open song), "Rename…"
/// and "Forget" on the line under it.  So each button stays on a screen of
/// a phone, whatever the name (intent review of M5, round 2).
#[cfg_attr(mutants, mutants::skip)]
pub fn storage_row(ui: &mut egui::Ui, row: &Row) -> Option<RowPress> {
    ui.vertical(|ui| {
        let stems = if row.separated { ", separated" } else { "" };
        let text = egui::RichText::new(format!("{}{stems}", row.name));
        let text = if row.current { text.strong() } else { text };
        ui.add(egui::Label::new(text).wrap());
        ui.horizontal(|ui| {
            let mut press = None;
            if !row.current
                && ui
                    .add_enabled(row.can_open, egui::Button::new("Open").small())
                    .clicked()
            {
                press = Some(RowPress::Open);
            }
            if ui
                .add_enabled(row.can_rename, egui::Button::new(RENAME_ENTRY).small())
                .on_hover_text(RENAME_HOVER)
                .on_disabled_hover_text(RESETTING_HOVER)
                .clicked()
            {
                press = Some(RowPress::Rename);
            }
            if ui
                .add_enabled(row.can_forget, egui::Button::new("Forget").small())
                .on_hover_text("Delete this song and its stems from the browser")
                .on_disabled_hover_text(row.forget_off)
                .clicked()
            {
                press = Some(RowPress::Forget);
            }
            press
        })
        .inner
    })
    .inner
}

/// The height of the Storage menu that is not its list, in points: the
/// top bar, the text above the list, the separators, and the two buttons
/// after the list, with room to spare.
pub const STORAGE_MENU_ROOM: f32 = 190.0;

/// The most height of the Storage list on a screen `screen_height` points
/// high: the screen less [`STORAGE_MENU_ROOM`], and never less than 80
/// points.  So "Remove the model" and "Reset…" stay on the screen.
pub fn list_room(screen_height: f32) -> f32 {
    (screen_height - STORAGE_MENU_ROOM).max(80.0)
}

/// The entries of the Storage list, with a small space between two
/// entries, in a list that scrolls when it is higher than `max_height`
/// (intent review of M5, round 3).  So on a short screen each entry, and
/// what comes after the list, stays in reach.  It gives the index of the
/// entry whose button was pressed, and the press.
#[cfg_attr(mutants, mutants::skip)]
pub fn storage_list(ui: &mut egui::Ui, rows: &[Row], max_height: f32) -> Option<(usize, RowPress)> {
    egui::ScrollArea::vertical()
        .max_height(max_height)
        .show(ui, |ui| {
            let mut press = None;
            for (k, row) in rows.iter().enumerate() {
                if k > 0 {
                    ui.add_space(4.0);
                }
                if let Some(pressed) = storage_row(ui, row) {
                    press = Some((k, pressed));
                }
            }
            press
        })
        .inner
}

/// The status line under the transport, with "Name it…" after it when
/// `offer` is true.  True at the click of "Name it…".
#[cfg_attr(mutants, mutants::skip)]
pub fn status_row(ui: &mut egui::Ui, status: &str, offer: bool) -> bool {
    if !offer {
        ui.label(status);
        return false;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(status);
        ui.button(NAME_IT_BUTTON)
            .on_hover_text(NAME_IT_HOVER)
            .clicked()
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_is_off_only_while_a_reset_runs() {
        assert!(rename_enabled(false), "on, also while a song separates");
        assert!(
            !rename_enabled(true),
            "off while the reset dialog shows or a reset runs"
        );
    }
}

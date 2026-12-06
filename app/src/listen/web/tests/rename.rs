//! Browser tests of the rename of a capture (M5 of
//! `plans/active/listen-along.md`, `plans/active/listen-along-m5.md`).  A
//! real capture runs with the fake writer, and the test delivers the
//! worker's replies.

use super::growing::{Ended, Order, Tail, end_around};
use super::separate::{NAME, frame, meta_of};
use super::*;
use crate::StemApp;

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

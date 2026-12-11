//! Browser tests of the core of a growing song (M1 of
//! `plans/active/play-while-stemming-files.md`): `StemGrowth` with no
//! capture, no player and no shown song.

use super::growing::stem_peaks;
use crate::listen::growing::StemGrowth;
use std::sync::atomic::Ordering::Relaxed;
use stem_protocol::{Peaks, STEMS};
use wasm_bindgen_test::*;

fn stem_names() -> Vec<String> {
    STEMS.iter().map(|name| name.to_string()).collect()
}

/// A `stored` of `frames` frames with the columns `peaks`, of a song
/// whose length is not known.  It gives the line of the core.
fn store(core: &StemGrowth, frames: usize, peaks: Vec<Vec<(f32, f32)>>) -> Option<String> {
    core.stored(frames, usize::MAX, &stem_names(), &Peaks::Columns(peaks))
}

/// The columns of each stem of `STEMS` in `core`.
fn columns(core: &StemGrowth) -> Vec<Vec<(f32, f32)>> {
    STEMS
        .iter()
        .map(|name| {
            core.stem_wave(name, u64::MAX, |wave| {
                Vec::from(wave.expect("a stem").columns)
            })
        })
        .collect()
}

#[wasm_bindgen_test]
fn a_new_core_grows_from_a_ready_count_of_zero() {
    let core = StemGrowth::new(7);
    assert!(core.params.growing(), "growing");
    assert_eq!(core.params.ready(), 0, "the ready count");
    assert_eq!(core.params.stems.len(), 7, "the lanes");
    assert!(!core.failed(), "no failure");
    assert_eq!(core.ready_limit(), None, "no ready limit");
    assert_eq!(columns(&core), vec![vec![]; 6], "no column");
}

#[wasm_bindgen_test]
fn a_stored_sets_the_ready_count_and_takes_the_peaks() {
    let core = StemGrowth::new(7);
    let first = store(&core, 300, stem_peaks(0, 1));
    assert_eq!(core.params.ready(), 300, "the first stored");
    assert_eq!(columns(&core), stem_peaks(0, 1), "the first columns");
    let second = store(&core, 600, stem_peaks(1, 2));
    assert_eq!(core.params.ready(), 600, "the second stored");
    assert_eq!(columns(&core), stem_peaks(0, 2), "the joined columns");
    assert!(core.params.growing(), "a stored does not end the growth");
    for (line, frames) in [(first, 300), (second, 600)] {
        let line = line.expect("a line of the stem lanes");
        let start = format!("the stem lanes at {frames} stored frames");
        assert!(line.starts_with(&start), "{line}");
    }
}

#[wasm_bindgen_test]
fn the_ready_limit_caps_the_ready_count() {
    let core = StemGrowth::new(7);
    store(&core, 70_000, stem_peaks(0, 273));
    core.limit_ready(40_000);
    assert_eq!(core.ready_limit(), Some(40_000));
    assert_eq!(core.params.ready(), 40_000, "the limit lowers the count");
    store(&core, 80_000, stem_peaks(273, 312));
    assert_eq!(core.params.ready(), 40_000, "a later stored");
    assert_eq!(columns(&core), stem_peaks(0, 312), "no column leaves");
    assert!(core.done(Some((80_000, 80_000))), "the stems are whole");
    assert_eq!(core.params.ready(), 40_000, "done");
    assert!(!core.params.growing(), "done ends the growth");

    let under = StemGrowth::new(7);
    store(&under, 20_000, stem_peaks(0, 78));
    under.limit_ready(40_000);
    assert_eq!(
        under.params.ready(),
        20_000,
        "a limit never raises the count"
    );

    let failed = StemGrowth::new(7);
    store(&failed, 70_000, stem_peaks(0, 273));
    failed.fail();
    failed.limit_ready(40_000);
    assert_eq!(
        failed.ready_limit(),
        Some(40_000),
        "the limit after a failure"
    );
    assert_eq!(failed.params.ready(), 0, "a failed core stays at 0");
}

#[wasm_bindgen_test]
fn unusable_peaks_suspend_the_lanes_and_the_ready_count_rises() {
    let core = StemGrowth::new(7);
    store(&core, 1_024, stem_peaks(0, 4));
    let no_field = Peaks::Unusable(Peaks::NO_FIELD.into());
    let line = core.stored(40_000, usize::MAX, &stem_names(), &no_field);
    assert_eq!(core.params.ready(), 40_000, "the ready count rises");
    assert_eq!(core.stems_suspended().as_deref(), Some("no peaks field"));
    assert_eq!(
        line.as_deref(),
        Some("the stem graphs are suspended until this job ends: no peaks field")
    );
    let later = store(&core, 80_000, stem_peaks(4, 312));
    assert_eq!(core.params.ready(), 80_000, "the ready count still rises");
    assert_eq!(columns(&core), vec![vec![]; 6], "no column");
    assert_eq!(later, None, "one line for the job");
    assert!(!core.failed(), "the job goes on");
}

#[wasm_bindgen_test]
fn a_failure_pauses_the_player_and_clears_the_core() {
    let core = StemGrowth::new(7);
    store(&core, 1_024, stem_peaks(0, 4));
    core.params.playing.store(true, Relaxed);
    core.fail();
    assert!(core.failed(), "failed");
    assert_eq!(core.params.ready(), 0, "the ready count");
    assert!(!core.params.playing.load(Relaxed), "the player pauses");
    assert_eq!(columns(&core), vec![vec![]; 6], "the overviews");
    let later = store(&core, 2_048, stem_peaks(4, 8));
    assert_eq!(later, None, "no line after the failure");
    assert_eq!(core.params.ready(), 0, "a stored after the failure");
    assert_eq!(
        columns(&core),
        vec![vec![]; 6],
        "no column after the failure"
    );
    assert!(
        !core.done(Some((2_048, 2_048))),
        "no stems after the failure"
    );
    assert_eq!(core.params.ready(), 0, "done after the failure");
}

#[wasm_bindgen_test]
fn done_with_a_whole_last_stored_ends_the_growth() {
    let core = StemGrowth::new(7);
    store(&core, 300, stem_peaks(0, 1));
    assert!(core.done(Some((500, 500))), "the stems are whole");
    assert_eq!(core.params.ready(), 500, "the final frames");
    assert!(!core.params.growing(), "the growth ends");
    assert!(!core.failed(), "no failure");
}

#[wasm_bindgen_test]
fn done_with_a_short_last_stored_or_none_fails_the_core() {
    for (case, last) in [("short", Some((100, 200))), ("none", None)] {
        let core = StemGrowth::new(7);
        store(&core, 100, Vec::new());
        core.params.playing.store(true, Relaxed);
        assert!(!core.done(last), "{case}: no stems");
        assert!(core.failed(), "{case}: failed");
        assert_eq!(core.params.ready(), 0, "{case}: the ready count");
        assert!(
            !core.params.playing.load(Relaxed),
            "{case}: the player pauses"
        );
    }
}

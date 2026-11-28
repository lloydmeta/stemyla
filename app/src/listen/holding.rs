//! How a capture holds its source, for the browser test of the demo song
//! (`listen/web/tests.rs`).  It compiles natively, so native tests check its
//! bounds (finding 3-2 of review round 3 of M1).
//!
//! The audio track between two audio contexts repeats or drops part of a
//! chunk of 10 ms while it starts, can drop or repeat a chunk once more
//! under load, and can spoil frames near the end of the source (Surprises of
//! `plans/active/listen-along-m1.md`, and `references/browser-quirks.md`).
//! So from [`SETTLE_FRAMES`] on, a capture holds its source bit for bit, at
//! most at two shifts, each within [`MOST_SHIFT_FRAMES`] of the first sound,
//! with at most [`MOST_GLITCH_FRAMES`] between them.  In the last
//! [`END_FRAMES`] of the source, a new alignment must be at another shift
//! and hold to the end.  Else at most [`MOST_LOST_TAIL`] frames there can
//! differ from the source, glitch frames included.  The capture reaches the
//! end of the source, and is silent after it.

/// The frames of one chunk of the browser's audio track: 10 ms.
pub const CHUNK_FRAMES: usize = 441;

/// The most frames in the last [`END_FRAMES`] of the source that can differ
/// from it: the most that a run gave.  In Chrome, the last 256 frames were
/// silence in each of 5 runs.  In Safari, 1,584 frames differed in CI runs
/// 46109890366 and 46130399204, and the last 2,025 in CI run 46141913726
/// (Surprises of the M1 plan).
pub const MOST_LOST_TAIL: usize = 2_025;

/// The frames at the end of the source in which at most [`MOST_LOST_TAIL`]
/// frames can differ from it: five chunks of 10 ms.  In Safari, each span
/// started 2,025 frames before the end of the source.
pub const END_FRAMES: usize = 5 * CHUNK_FRAMES;

/// The most frames that a glitch after the settle frames can spoil before a
/// new alignment: two chunks of 10 ms.
pub const MOST_GLITCH_FRAMES: usize = 2 * CHUNK_FRAMES;

/// The frames at the start of a capture in which the track can repeat or
/// drop a chunk of 10 ms: 100 ms.  In the runs of the M1 plan's Surprises,
/// the alignment was constant from frame 2,646 at the latest.
pub const SETTLE_FRAMES: usize = 4_410;

/// The most frames between the first sound of the source and a shift of
/// the capture: three chunks of 10 ms.  The runs gave 185, -256 and 370.
pub const MOST_SHIFT_FRAMES: i64 = 3 * CHUNK_FRAMES as i64;

/// The frames of a window that sets an alignment.
const WINDOW: usize = 64;

/// How a capture holds its source, from [`SETTLE_FRAMES`] on.
#[derive(Debug, PartialEq, Eq)]
pub struct Holding {
    /// The shift of each alignment: the frame of the source at frame 0 of
    /// the capture.  At most two.
    pub shifts: Vec<i64>,
    /// The frames that a glitch spoiled, between two alignments.
    pub glitch_frames: usize,
    /// The frames in the last [`END_FRAMES`] of the source that differ from
    /// it, as silence or as other values.
    pub lost_tail: usize,
}

/// How the capture `got_left` and `got_right` holds the source `left` and
/// `right`, whose first sound is at frame `start`.  An error says where the
/// capture stops holding it.
pub fn holding(
    got_left: &[f32],
    got_right: &[f32],
    left: &[f32],
    right: &[f32],
    start: i64,
) -> Result<Holding, String> {
    let frames = left.len() as i64;
    let same = |shift: i64, i: usize| {
        let j = i as i64 + shift;
        let (l, r) = if (0..frames).contains(&j) {
            (left[j as usize], right[j as usize])
        } else {
            (0.0, 0.0)
        };
        got_left[i].to_bits() == l.to_bits() && got_right[i].to_bits() == r.to_bits()
    };
    // A new alignment needs a window of the source itself: past the end of
    // the source, silence would match any shift.
    let shift_at = |at: usize, around: i64, accept: &dyn Fn(i64) -> bool| {
        (-MOST_SHIFT_FRAMES..=MOST_SHIFT_FRAMES)
            .map(|d| around + d)
            .filter(|&shift| (shift - start).abs() <= MOST_SHIFT_FRAMES)
            .filter(|&shift| at as i64 + shift >= 0 && at as i64 + shift + WINDOW as i64 <= frames)
            .filter(|&shift| {
                at + WINDOW <= got_left.len() && (at..at + WINDOW).all(|i| same(shift, i))
            })
            .find(|&shift| accept(shift))
    };
    // In the last `END_FRAMES` of the source, a new alignment is a dropped
    // or a repeated chunk: another shift that holds the rest of the capture.
    let holds_to_the_end = |at: usize, shift: i64| {
        (frames - shift).max(0) as usize <= got_left.len()
            && (at..got_left.len()).all(|k| same(shift, k))
    };
    let first =
        shift_at(SETTLE_FRAMES, start, &|_| true).ok_or("no alignment at the settle frame")?;
    let mut held = Holding {
        shifts: vec![first],
        glitch_frames: 0,
        lost_tail: 0,
    };
    let mut shift = first;
    let mut i = SETTLE_FRAMES;
    while i < got_left.len() {
        if same(shift, i) {
            i += 1;
            continue;
        }
        let source_end = (frames - shift).max(0) as usize;
        // In the last `END_FRAMES` of the source, only another shift that
        // holds to the end is a new alignment.  Else each frame that differs
        // there counts against `MOST_LOST_TAIL`.
        let near_the_end = i + END_FRAMES >= source_end;
        let accept =
            |at: usize, new: i64| !near_the_end || (new != shift && holds_to_the_end(at, new));
        let last = (i + MOST_GLITCH_FRAMES).min(got_left.len().saturating_sub(WINDOW));
        let new = (held.shifts.len() < 2)
            .then(|| {
                (i..=last).find_map(|at| shift_at(at, shift, &|s| accept(at, s)).map(|s| (at, s)))
            })
            .flatten();
        let Some((at, new)) = new else {
            if near_the_end {
                return end_of_the_source(held, i, source_end, got_left.len(), |k| same(shift, k));
            }
            if held.shifts.len() == 2 {
                return Err(format!(
                    "frames differ from frame {i}, after one new alignment already: {held:?}"
                ));
            }
            return Err(format!(
                "frames differ from frame {i}, at shift {shift}, with no new alignment within {MOST_GLITCH_FRAMES} frames"
            ));
        };
        held.glitch_frames += at - i;
        held.shifts.push(new);
        shift = new;
        i = at;
    }
    let source_end = (frames - shift).max(0) as usize;
    reaches_the_end(got_left.len(), source_end)?;
    Ok(held)
}

/// The capture from frame `i`, in the last [`END_FRAMES`] of the source,
/// which ends at frame `source_end` of the capture: at most
/// [`MOST_LOST_TAIL`] frames differ from the source there, each frame after
/// the source is silence (`same` holds past the end only for silence), and
/// the capture reaches the end of the source.
fn end_of_the_source(
    mut held: Holding,
    i: usize,
    source_end: usize,
    len: usize,
    same: impl Fn(usize) -> bool,
) -> Result<Holding, String> {
    reaches_the_end(len, source_end)?;
    let differ = (i..source_end).filter(|&k| !same(k)).count();
    if differ > MOST_LOST_TAIL {
        return Err(format!(
            "{differ} frames differ from frame {i}, in the last {END_FRAMES} frames of the source, more than {MOST_LOST_TAIL}"
        ));
    }
    if let Some(k) = (source_end..len).find(|&k| !same(k)) {
        return Err(format!(
            "frame {k} is not silence, after the source ends at {source_end}"
        ));
    }
    held.lost_tail = differ;
    Ok(held)
}

/// An error when a capture of `len` frames ends before the source, which
/// ends at frame `source_end` of the capture.
fn reaches_the_end(len: usize, source_end: usize) -> Result<(), String> {
    if len < source_end {
        return Err(format!(
            "the capture ends at frame {len}, before the source, at {source_end}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAMES: usize = 20_000;

    /// A source with no zero sample, so silence never matches it.
    fn source() -> (Vec<f32>, Vec<f32>) {
        let left = (0..FRAMES)
            .map(|i| 0.1 + (i as f32 * 0.37).sin().abs() * 0.5)
            .collect();
        let right = (0..FRAMES)
            .map(|i| -0.1 - (i as f32 * 0.11).cos().abs() * 0.5)
            .collect();
        (left, right)
    }

    /// The capture of `left` and `right` at `shift`: frame `i` holds source
    /// frame `i + shift`, or silence outside the source; `len` frames.
    fn shifted(left: &[f32], right: &[f32], shift: i64, len: usize) -> (Vec<f32>, Vec<f32>) {
        let at = |side: &[f32], i: usize| {
            let j = i as i64 + shift;
            if (0..side.len() as i64).contains(&j) {
                side[j as usize]
            } else {
                0.0
            }
        };
        (
            (0..len).map(|i| at(left, i)).collect(),
            (0..len).map(|i| at(right, i)).collect(),
        )
    }

    /// Silence from frame `from` of the capture to `to`.
    fn silence(got: &mut (Vec<f32>, Vec<f32>), from: usize, to: usize) {
        for i in from..to {
            got.0[i] = 0.0;
            got.1[i] = 0.0;
        }
    }

    #[test]
    fn a_capture_at_one_shift_holds_its_source() {
        let (l, r) = source();
        let got = shifted(&l, &r, 185, FRAMES + 2_000);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert_eq!(
            held,
            Ok(Holding {
                shifts: vec![185],
                glitch_frames: 0,
                lost_tail: 0
            })
        );
    }

    #[test]
    fn a_lost_tail_of_the_most_frames_holds_and_one_more_does_not() {
        let (l, r) = source();
        let shift = 185;
        let end = FRAMES - shift as usize;
        let mut got = shifted(&l, &r, shift, FRAMES + 2_000);
        silence(&mut got, end - MOST_LOST_TAIL, end);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert_eq!(held.map(|h| h.lost_tail), Ok(MOST_LOST_TAIL));
        let mut got = shifted(&l, &r, shift, FRAMES + 2_000);
        silence(&mut got, end - MOST_LOST_TAIL - 1, end);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert!(held.is_err(), "{held:?}");
    }

    #[test]
    fn one_glitch_moves_the_alignment_and_a_second_fails() {
        let (l, r) = source();
        // From frame 8,000 on, one chunk of the source is lost: the shift
        // grows by 441.
        let early = shifted(&l, &r, 185, 8_000);
        let late = shifted(&l, &r, 185 + 441, FRAMES + 2_000);
        let got: (Vec<f32>, Vec<f32>) = (
            early.0.iter().chain(&late.0[8_000..]).copied().collect(),
            early.1.iter().chain(&late.1[8_000..]).copied().collect(),
        );
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert_eq!(held.map(|h| h.shifts), Ok(vec![185, 626]));
        // A second glitch, from frame 12,000 on.
        let later = shifted(&l, &r, 185 + 882, FRAMES + 2_000);
        let got: (Vec<f32>, Vec<f32>) = (
            got.0[..12_000]
                .iter()
                .chain(&later.0[12_000..])
                .copied()
                .collect(),
            got.1[..12_000]
                .iter()
                .chain(&later.1[12_000..])
                .copied()
                .collect(),
        );
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert!(held.is_err(), "{held:?}");
    }

    #[test]
    fn a_shift_too_far_from_the_first_sound_fails() {
        let (l, r) = source();
        let got = shifted(&l, &r, MOST_SHIFT_FRAMES + 1, FRAMES + 2_000);
        assert!(holding(&got.0, &got.1, &l, &r, 0).is_err());
        let got = shifted(&l, &r, MOST_SHIFT_FRAMES, FRAMES + 2_000);
        assert!(holding(&got.0, &got.1, &l, &r, 0).is_ok());
    }

    /// Spoils the capture from `from` to `to` with a value that is neither
    /// the source nor silence.
    fn spoil(got: &mut (Vec<f32>, Vec<f32>), from: usize, to: usize) {
        for i in from..to {
            got.0[i] = 0.75;
            got.1[i] = -0.75;
        }
    }

    /// Safari, on CI runs 46109890366 and 46130399204: 1,584 frames differ
    /// from 2,025 frames before the end of the source, then the last 441
    /// match (finding 4-13 of review round 4).
    #[test]
    fn a_spoiled_span_near_the_end_of_the_source_holds_up_to_the_most_frames() {
        let (l, r) = source();
        let shift = 185;
        let end = FRAMES - shift as usize;
        let mut got = shifted(&l, &r, shift, FRAMES + 2_000);
        spoil(&mut got, end - 2_025, end - 441);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert_eq!(held.map(|h| h.lost_tail), Ok(1_584));
        let mut got = shifted(&l, &r, shift, FRAMES + 2_000);
        spoil(
            &mut got,
            end - END_FRAMES,
            end - END_FRAMES + MOST_LOST_TAIL + 1,
        );
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert!(held.is_err(), "one frame more than the most: {held:?}");
    }

    /// Finding 6-6: Safari, on CI run 46141913726, at shift 0: the last 2,025
    /// frames of the source differ.  One frame more fails.
    #[test]
    fn the_last_2025_frames_can_differ_and_one_more_cannot() {
        let (l, r) = source();
        let end = FRAMES;
        let mut got = shifted(&l, &r, 0, FRAMES + 2_000);
        spoil(&mut got, end - 2_025, end);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert_eq!(held.map(|h| (h.shifts, h.lost_tail)), Ok((vec![0], 2_025)));
        let mut got = shifted(&l, &r, 0, FRAMES + 2_000);
        spoil(&mut got, end - 2_026, end);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert!(held.is_err(), "2,026 frames: {held:?}");
    }

    /// A span before the last `END_FRAMES` of the source is a glitch, which
    /// needs a new alignment within `MOST_GLITCH_FRAMES`.
    #[test]
    fn a_long_spoiled_span_before_the_end_fails() {
        let (l, r) = source();
        let shift = 185;
        let end = FRAMES - shift as usize;
        let mut got = shifted(&l, &r, shift, FRAMES + 2_000);
        spoil(&mut got, end - END_FRAMES - 1_000, end - END_FRAMES);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert!(held.is_err(), "{held:?}");
    }

    /// Finding 4-2: a glitch cannot move the alignment further than
    /// `MOST_SHIFT_FRAMES` from the first sound.
    #[test]
    fn a_second_alignment_too_far_from_the_first_sound_fails() {
        let (l, r) = source();
        let early = shifted(&l, &r, 1_000, 8_000);
        let late = shifted(&l, &r, 2_000, FRAMES + 2_000);
        let got: (Vec<f32>, Vec<f32>) = (
            early.0.iter().chain(&late.0[8_000..]).copied().collect(),
            early.1.iter().chain(&late.1[8_000..]).copied().collect(),
        );
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert!(held.is_err(), "{held:?}");
    }

    /// Finding 4-3: a glitch of exactly `MOST_GLITCH_FRAMES` holds, and one
    /// frame more fails.
    #[test]
    fn a_glitch_of_the_most_frames_holds_and_one_more_does_not() {
        let (l, r) = source();
        let mut got = shifted(&l, &r, 185, FRAMES + 2_000);
        spoil(&mut got, 9_000, 9_000 + MOST_GLITCH_FRAMES);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert_eq!(held.map(|h| h.glitch_frames), Ok(MOST_GLITCH_FRAMES));
        let mut got = shifted(&l, &r, 185, FRAMES + 2_000);
        spoil(&mut got, 9_000, 9_000 + MOST_GLITCH_FRAMES + 1);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert!(held.is_err(), "{held:?}");
    }

    /// Finding 5-1: sound after the end of the source fails, on the clean
    /// path and after a spoiled span near the end.
    #[test]
    fn sound_after_the_end_of_the_source_fails() {
        let (l, r) = source();
        let shift = 185;
        let end = FRAMES - shift as usize;
        let mut got = shifted(&l, &r, shift, FRAMES + 2_000);
        spoil(&mut got, end + 500, end + 501);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert!(held.is_err(), "clean path: {held:?}");
        let mut got = shifted(&l, &r, shift, FRAMES + 2_000);
        spoil(&mut got, end - 1_000, end - 500);
        spoil(&mut got, end + 500, end + 501);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert!(held.is_err(), "after a spoiled span: {held:?}");
    }

    /// The capture of `left` and `right` at `shift` up to frame `at`, then
    /// at `then`: a chunk dropped (`then` > `shift`) or repeated.
    fn moved_at(
        left: &[f32],
        right: &[f32],
        shift: i64,
        at: usize,
        then: i64,
    ) -> (Vec<f32>, Vec<f32>) {
        let early = shifted(left, right, shift, at);
        let late = shifted(left, right, then, FRAMES + 2_000);
        (
            early.0.iter().chain(&late.0[at..]).copied().collect(),
            early.1.iter().chain(&late.1[at..]).copied().collect(),
        )
    }

    /// Finding 5-3: a chunk dropped or repeated in the last `END_FRAMES` of
    /// the source is a new alignment, as before the end.
    #[test]
    fn a_dropped_or_repeated_chunk_near_the_end_moves_the_alignment() {
        let (l, r) = source();
        let end = FRAMES - 185;
        let dropped = moved_at(&l, &r, 185, end - 2_000, 185 + 441);
        let held = holding(&dropped.0, &dropped.1, &l, &r, 0);
        assert_eq!(held.map(|h| h.shifts), Ok(vec![185, 626]));
        let repeated = moved_at(&l, &r, 185, end - 1_000, 185 - 441);
        let held = holding(&repeated.0, &repeated.1, &l, &r, 0);
        assert_eq!(held.map(|h| h.shifts), Ok(vec![185, -256]));
    }

    /// Finding 6-1: in the last `END_FRAMES` of the source, a return to the
    /// same shift is no new alignment, so each differing frame counts.
    #[test]
    fn more_than_the_most_differing_frames_near_the_end_fail() {
        let (l, r) = source();
        let end = FRAMES - 185;
        for last in [end - 1, end] {
            let mut got = shifted(&l, &r, 185, FRAMES + 2_000);
            spoil(&mut got, end - 2_200, end - 1_800);
            spoil(&mut got, end - 1_700, last);
            let held = holding(&got.0, &got.1, &l, &r, 0);
            assert!(held.is_err(), "spoiled to {last}: {held:?}");
        }
        let mut got = shifted(&l, &r, 185, FRAMES + 2_000);
        spoil(&mut got, end - 2_200, end - 1_800);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert_eq!(
            held,
            Ok(Holding {
                shifts: vec![185],
                glitch_frames: 0,
                lost_tail: 400
            })
        );
    }

    /// The frames `from` to `to` of the capture hold the source at `shift`.
    fn held_at(
        got: &mut (Vec<f32>, Vec<f32>),
        left: &[f32],
        right: &[f32],
        shift: i64,
        from: usize,
        to: usize,
    ) {
        let other = shifted(left, right, shift, to);
        got.0[from..to].copy_from_slice(&other.0[from..to]);
        got.1[from..to].copy_from_slice(&other.1[from..to]);
    }

    /// Finding 6-2: as in Safari, frames that hold the source at a later
    /// shift, then the last chunk at the first shift, are a spoiled span.
    #[test]
    fn a_later_shift_before_the_last_chunk_holds_as_a_spoiled_span() {
        let (l, r) = source();
        let end = FRAMES - 185;
        for later in [441, 185, 1] {
            let mut got = shifted(&l, &r, 185, FRAMES + 2_000);
            held_at(&mut got, &l, &r, 185 + later, end - 2_025, end - 441);
            let held = holding(&got.0, &got.1, &l, &r, 0);
            assert_eq!(
                held.map(|h| (h.shifts, h.lost_tail)),
                Ok((vec![185], 1_584)),
                "a later shift of {later}"
            );
        }
    }

    /// Finding 6-3: with two shifts, a lost tail is still the end of the
    /// source.
    #[test]
    fn a_lost_tail_after_a_new_alignment_holds() {
        let (l, r) = source();
        let mut got = moved_at(&l, &r, 185, 9_000, 185 + 441);
        let end = FRAMES - 626;
        silence(&mut got, end - 256, end);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert_eq!(
            held,
            Ok(Holding {
                shifts: vec![185, 626],
                glitch_frames: 0,
                lost_tail: 256
            })
        );
    }

    /// Finding 4-4: a capture that ends before the source, with silence at
    /// its end, fails.
    #[test]
    fn a_short_capture_with_a_silent_end_fails() {
        let (l, r) = source();
        let shift = 185;
        let end = FRAMES - shift as usize;
        let mut got = shifted(&l, &r, shift, end - 100);
        let len = got.0.len();
        silence(&mut got, len - 500, len);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert!(held.is_err(), "{held:?}");
    }

    #[test]
    fn a_capture_that_ends_before_the_source_fails() {
        let (l, r) = source();
        let got = shifted(&l, &r, 185, FRAMES - 1_000);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert!(held.is_err(), "{held:?}");
    }

    #[test]
    fn a_changed_sample_fails() {
        let (l, r) = source();
        let mut got = shifted(&l, &r, 185, FRAMES + 2_000);
        got.0[10_000] = 0.75;
        let held = holding(&got.0, &got.1, &l, &r, 0);
        // One frame of a glitch is a new alignment at the same shift.
        assert_eq!(held.as_ref().map(|h| h.glitch_frames), Ok(1), "{held:?}");
        got.0[15_000] = 0.75;
        assert!(holding(&got.0, &got.1, &l, &r, 0).is_err());
    }
}

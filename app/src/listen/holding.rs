//! How a capture holds its source, for the browser test of the demo song
//! (`listen/web/tests.rs`).  It compiles natively, so native tests check its
//! bounds (finding 3-2 of review round 3 of M1).
//!
//! The audio track between two audio contexts repeats or drops part of a
//! chunk of 10 ms while it starts, can drop or repeat a chunk once more,
//! also with no other load, and changes the end of the source, in its own
//! way in each browser (Surprises of `plans/completed/listen-along-m1.md`, and
//! `references/browser-quirks.md`).  So from [`SETTLE_FRAMES`] on, up to the
//! last [`END_FRAMES`] of the source, a capture holds its source bit for bit.
//! It holds it at most at two shifts, each within [`MOST_SHIFT_FRAMES`] of
//! the first sound, with at most [`MOST_GLITCH_FRAMES`] between them.  A new
//! alignment moves the shift, as each measured glitch did, and its window
//! ends before the last [`END_FRAMES`] of the source at its shift.  In the
//! last [`END_FRAMES`], only the length counts: the capture lacks at most
//! [`MOST_LOST_TAIL`] frames of the source.  No frame there or after the
//! source is compared, silence included.

/// The frames of one chunk of the browser's audio track: 10 ms.
pub const CHUNK_FRAMES: usize = 441;

/// The most frames at the end of the source that a capture can lack: the
/// most frames that differed in a run.  In Chrome, the last 256 frames were
/// silence in each of 5 runs.  In Safari, 1,584 frames differed in CI runs
/// 46109890366 and 46130399204, and the last 2,025 in CI run 46141913726
/// (Surprises of the M1 plan).
pub const MOST_LOST_TAIL: usize = 2_025;

/// The frames at the end of the source that the compare skips: five chunks
/// of 10 ms.  In Safari, each changed span started 2,025 frames before the
/// end of the source.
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
    /// The frames at the end of the source that the capture lacks, at the
    /// last shift.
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
            .filter(|&shift| accept(shift))
            .find(|&shift| {
                at + WINDOW <= got_left.len() && (at..at + WINDOW).all(|i| same(shift, i))
            })
    };
    // The frame of the capture where the last `END_FRAMES` of the source
    // start, at `shift`.
    let end_window = |shift: i64| (frames - END_FRAMES as i64 - shift).max(0) as usize;
    let first =
        shift_at(SETTLE_FRAMES, start, &|_| true).ok_or("no alignment at the settle frame")?;
    let mut held = Holding {
        shifts: vec![first],
        glitch_frames: 0,
        lost_tail: 0,
    };
    let mut shift = first;
    let mut i = SETTLE_FRAMES;
    while i < end_window(shift).min(got_left.len()) {
        if same(shift, i) {
            i += 1;
            continue;
        }
        if held.shifts.len() == 2 {
            return Err(format!(
                "frames differ from frame {i}, after one new alignment already: {held:?}"
            ));
        }
        let last = (i + MOST_GLITCH_FRAMES).min(got_left.len().saturating_sub(WINDOW));
        // A new alignment moves the shift, as each measured glitch did, and
        // its window ends before the end window of its shift.
        let moved = |at: usize| move |new: i64| new != shift && at + WINDOW <= end_window(new);
        let Some((at, new)) =
            (i..=last).find_map(|at| shift_at(at, shift, &moved(at)).map(|s| (at, s)))
        else {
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
    held.lost_tail = source_end.saturating_sub(got_left.len());
    if held.lost_tail > MOST_LOST_TAIL {
        return Err(format!(
            "the capture ends at frame {}, {} frames before the end of the source, more than {MOST_LOST_TAIL}",
            got_left.len(),
            held.lost_tail
        ));
    }
    Ok(held)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAMES: usize = 20_000;

    /// The left and the right channel of a capture.
    type Capture = (Vec<f32>, Vec<f32>);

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
        let glitch = |frames: usize| {
            let mut got = moved_at(&l, &r, 185, 9_000 + frames, 626, FRAMES + 2_000);
            spoil(&mut got, 9_000, 9_000 + frames);
            holding(&got.0, &got.1, &l, &r, 0)
        };
        let held = glitch(MOST_GLITCH_FRAMES);
        assert_eq!(
            held.map(|h| (h.shifts, h.glitch_frames)),
            Ok((vec![185, 626], MOST_GLITCH_FRAMES))
        );
        let held = glitch(MOST_GLITCH_FRAMES + 1);
        assert!(held.is_err(), "{held:?}");
    }

    #[test]
    fn a_changed_sample_fails() {
        let (l, r) = source();
        let mut got = shifted(&l, &r, 185, FRAMES + 2_000);
        got.0[10_000] = 0.75;
        let held = holding(&got.0, &got.1, &l, &r, 0);
        // A new alignment must move the shift (finding 8-4).
        assert!(held.is_err(), "{held:?}");
    }

    /// Each end of the source that a run gave holds: Chrome's last 256
    /// frames of silence, and Safari's spans of CI runs 46109890366,
    /// 46130399204 and 46141913726, at shift 0.  The end window and the
    /// frames after the source are not compared.
    #[test]
    fn each_measured_end_of_the_source_holds() {
        let (l, r) = source();
        let held_with = |shift: i64, change: &dyn Fn(&mut Capture, usize)| {
            let mut got = shifted(&l, &r, shift, FRAMES + 2_000);
            change(&mut got, FRAMES - shift as usize);
            holding(&got.0, &got.1, &l, &r, 0).map(|h| (h.shifts, h.lost_tail))
        };
        let chrome = held_with(185, &|got, end| silence(got, end - 256, end));
        assert_eq!(chrome, Ok((vec![185], 0)), "Chrome");
        let first_runs = held_with(0, &|got, end| spoil(got, end - 2_025, end - 441));
        assert_eq!(
            first_runs,
            Ok((vec![0], 0)),
            "1,584 frames, then 441 that match"
        );
        let third_run = held_with(0, &|got, end| spoil(got, end - 2_025, end));
        assert_eq!(third_run, Ok((vec![0], 0)), "the last 2,025 frames");
        let after = held_with(185, &|got, end| spoil(got, end + 500, end + 501));
        assert_eq!(after, Ok((vec![185], 0)), "sound after the source");
    }

    /// A capture that lacks `MOST_LOST_TAIL` frames of the source holds, and
    /// one frame fewer fails (decision of review round 7).
    #[test]
    fn a_capture_short_by_the_most_frames_holds_and_one_frame_fewer_fails() {
        let (l, r) = source();
        let end = FRAMES - 185;
        let got = shifted(&l, &r, 185, end - MOST_LOST_TAIL);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert_eq!(held.map(|h| h.lost_tail), Ok(MOST_LOST_TAIL));
        let got = shifted(&l, &r, 185, end - MOST_LOST_TAIL - 1);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert!(held.is_err(), "{held:?}");
    }

    /// The compare ends where the last `END_FRAMES` of the source start: a
    /// changed frame just before them fails.
    #[test]
    fn the_compare_ends_where_the_end_window_starts() {
        let (l, r) = source();
        let window = FRAMES - 185 - END_FRAMES;
        let changed_at = |k: usize| {
            let mut got = shifted(&l, &r, 185, FRAMES + 2_000);
            got.0[k] = 0.75;
            holding(&got.0, &got.1, &l, &r, 0)
        };
        assert!(changed_at(window - 1).is_err(), "just before the window");
        assert_eq!(changed_at(window).map(|h| h.shifts), Ok(vec![185]));
    }

    /// The capture of `left` and `right` at `shift` up to frame `at`, then
    /// at `then`, `len` frames: a chunk dropped (`then` > `shift`) or
    /// repeated.
    fn moved_at(
        left: &[f32],
        right: &[f32],
        shift: i64,
        at: usize,
        then: i64,
        len: usize,
    ) -> Capture {
        let early = shifted(left, right, shift, at);
        let late = shifted(left, right, then, len);
        (
            early.0.iter().chain(&late.0[at..]).copied().collect(),
            early.1.iter().chain(&late.1[at..]).copied().collect(),
        )
    }

    /// Finding 8-1: after a new alignment at frame 8,000, the end window and
    /// the length are those of the new shift.
    #[test]
    fn the_end_follows_the_shift_of_the_new_alignment() {
        let (l, r) = source();
        let dropped = |len: usize| moved_at(&l, &r, 185, 8_000, 626, len);
        let repeated = |len: usize| moved_at(&l, &r, 185, 8_000, -256, len);
        let dropped_end = FRAMES - 626;
        let repeated_end = FRAMES + 256;
        let p1 = dropped(dropped_end - MOST_LOST_TAIL);
        let held = holding(&p1.0, &p1.1, &l, &r, 0);
        assert_eq!(held.map(|h| h.lost_tail), Ok(MOST_LOST_TAIL), "P1");
        let p3 = repeated(repeated_end - MOST_LOST_TAIL - 1);
        let held = holding(&p3.0, &p3.1, &l, &r, 0);
        assert!(held.is_err(), "P3: {held:?}");
        let mut p2 = dropped(FRAMES + 2_000);
        spoil(&mut p2, dropped_end - 2_025, dropped_end);
        let held = holding(&p2.0, &p2.1, &l, &r, 0);
        assert_eq!(held.map(|h| h.shifts), Ok(vec![185, 626]), "P2");
        let mut p5 = repeated(FRAMES + 2_000);
        p5.0[17_800] = 0.75;
        let held = holding(&p5.0, &p5.1, &l, &r, 0);
        assert!(held.is_err(), "P5: {held:?}");
    }

    /// Finding 8-1: a capture that ends long before the source gives an
    /// error, not a panic.
    #[test]
    fn a_capture_that_ends_long_before_the_source_fails() {
        let (l, r) = source();
        let got = shifted(&l, &r, 185, 15_000);
        let held = holding(&got.0, &got.1, &l, &r, 0);
        assert!(held.is_err(), "{held:?}");
    }

    /// Finding 8-2: a new alignment compares no frame of the end window.
    /// One whose 64 frames fit before it holds, with any end.  One that
    /// needs frames of the end window fails, with any end.
    #[test]
    fn a_new_alignment_uses_no_frame_of_the_end_window() {
        let (l, r) = source();
        let w = FRAMES - 185 - END_FRAMES;
        let with_end = |at: usize, then: i64, safari: bool| {
            let mut got = moved_at(&l, &r, 185, at, then, FRAMES + 2_000);
            spoil(&mut got, at - 100, at);
            if safari {
                let end = (FRAMES as i64 - then) as usize;
                spoil(&mut got, end - 2_025, end);
            }
            holding(&got.0, &got.1, &l, &r, 0).map(|h| h.shifts)
        };
        for safari in [false, true] {
            assert_eq!(
                with_end(w - 300, -256, safari),
                Ok(vec![185, -256]),
                "fits before the window, Safari's end {safari}"
            );
            let held = with_end(w - 20, 626, safari);
            assert!(
                held.is_err(),
                "needs the window, Safari's end {safari}: {held:?}"
            );
        }
    }

    /// Finding 9-1: the window of a new alignment can end at the end window
    /// of the new shift, and not one frame later.
    #[test]
    fn a_new_alignment_fits_up_to_the_end_window_of_its_shift() {
        let (l, r) = source();
        let e = FRAMES - END_FRAMES - 626;
        let moved = |at: usize| {
            let mut got = moved_at(&l, &r, 185, at, 626, FRAMES + 2_000);
            spoil(&mut got, at - 100, at);
            holding(&got.0, &got.1, &l, &r, 0).map(|h| h.shifts)
        };
        assert_eq!(moved(e - 64), Ok(vec![185, 626]), "an exact fit");
        let held = moved(e - 63);
        assert!(held.is_err(), "one frame later: {held:?}");
    }
}

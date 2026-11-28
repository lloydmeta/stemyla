//! How a capture holds its source, for the browser test of the demo song
//! (`listen/web/tests.rs`).  It compiles natively, so native tests check its
//! bounds (finding 3-2 of review round 3 of M1).
//!
//! The audio track between two audio contexts repeats or drops part of a
//! chunk of 10 ms while it starts, can drop or repeat a chunk once more
//! under load, and can lose the end of the source (Surprises of
//! `plans/active/listen-along-m1.md`, and `references/browser-quirks.md`).
//! So from [`SETTLE_FRAMES`] on, a capture holds its source bit for bit, at
//! most at two shifts, each within [`MOST_SHIFT_FRAMES`] of the first sound,
//! with at most [`MOST_GLITCH_FRAMES`] between them.  At most
//! [`MOST_LOST_TAIL`] frames at the end of the source can be silence, and
//! the capture is silent after the source.

/// The frames of one chunk of the browser's audio track: 10 ms.
pub const CHUNK_FRAMES: usize = 441;

/// The most frames at the end of the source that a capture can lose: four
/// chunks of 10 ms.  Chrome lost 256 in each of 5 runs, and Safari 1,584 in
/// CI run 46109890366 (Surprises of the M1 plan).
pub const MOST_LOST_TAIL: usize = 4 * CHUNK_FRAMES;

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
    /// The frames at the end of the source that are silence.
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
    let silent = |i: usize| got_left[i] == 0.0 && got_right[i] == 0.0;
    // A new alignment needs a window of the source itself: past the end of
    // the source, silence would match any shift.
    let shift_at = |at: usize, around: i64| {
        (-MOST_SHIFT_FRAMES..=MOST_SHIFT_FRAMES)
            .map(|d| around + d)
            .filter(|&shift| (shift - start).abs() <= MOST_SHIFT_FRAMES)
            .filter(|&shift| at as i64 + shift >= 0 && at as i64 + shift + WINDOW as i64 <= frames)
            .find(|&shift| {
                at + WINDOW <= got_left.len() && (at..at + WINDOW).all(|i| same(shift, i))
            })
    };
    let first = shift_at(SETTLE_FRAMES, start).ok_or("no alignment at the settle frame")?;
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
        if i + MOST_LOST_TAIL >= source_end
            && (i..got_left.len()).all(|k| silent(k) || same(shift, k))
        {
            held.lost_tail = source_end.saturating_sub(i);
            return Ok(held);
        }
        if held.shifts.len() == 2 {
            return Err(format!(
                "frames differ from frame {i}, after one new alignment already: {held:?}"
            ));
        }
        let last = (i + MOST_GLITCH_FRAMES).min(got_left.len().saturating_sub(WINDOW));
        let Some((at, new)) = (i..=last).find_map(|at| shift_at(at, shift).map(|s| (at, s))) else {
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
    if got_left.len() < source_end {
        return Err(format!(
            "the capture ends at frame {}, before the source, at {source_end}",
            got_left.len()
        ));
    }
    Ok(held)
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

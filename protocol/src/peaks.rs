//! Peak columns: the lowest and the highest sample of both channels in
//! each [`PEAK_COLUMN_FRAMES`] frames of a lane.  The stem worker sends
//! them with each `stored` reply and each `segment` reply.  The page
//! makes the waveform of a growing lane from them, and that of a preview
//! lane of a separation.  So the two sides use one code (LAYER-1).  This
//! module is pure Rust, with no JS type (decision 0036).  A test of this
//! file checks the usual routes to a JS type.

/// The frames of one peak column: of a `stored` reply, of a `segment`
/// reply, and of a first column of a growing lane.
pub const PEAK_COLUMN_FRAMES: usize = 256;

/// The frames after the last whole column: their count, and the lowest
/// and the highest sample of each side.
#[derive(Clone, Copy)]
pub struct OpenColumn {
    frames: usize,
    left: (f32, f32),
    right: (f32, f32),
}

impl OpenColumn {
    /// The open column with no frames.
    pub const EMPTY: OpenColumn = OpenColumn {
        frames: 0,
        left: (0.0, 0.0),
        right: (0.0, 0.0),
    };

    /// The open column with one more frame.  Each side starts with its
    /// first sample, and then compares with `<` and `>`.  So a NaN in the
    /// first sample of a side stays, and a later NaN is ignored.
    pub fn with(self, left: f32, right: f32) -> OpenColumn {
        if self.frames == 0 {
            OpenColumn {
                frames: 1,
                left: (left, left),
                right: (right, right),
            }
        } else {
            OpenColumn {
                frames: self.frames + 1,
                left: lowest_and_highest(self.left, left),
                right: lowest_and_highest(self.right, right),
            }
        }
    }

    /// The column of the two sides, or `None` when it has no frames.  It
    /// joins the sides with `f32::min` and `f32::max`, which ignore a NaN
    /// on one side.
    pub fn column(self) -> Option<(f32, f32)> {
        (self.frames > 0).then(|| (self.left.0.min(self.right.0), self.left.1.max(self.right.1)))
    }

    /// The frames of the open column.
    pub fn frames(self) -> usize {
        self.frames
    }
}

/// Makes columns of [`PEAK_COLUMN_FRAMES`] frames from the frames of a
/// lane, one frame at a time.  It holds only the open column.
pub struct PeakColumns {
    open: OpenColumn,
}

impl PeakColumns {
    pub fn new() -> PeakColumns {
        PeakColumns {
            open: OpenColumn::EMPTY,
        }
    }

    /// Takes the next frame.  Gives the column, if the frame makes it
    /// whole.
    pub fn push(&mut self, left: f32, right: f32) -> Option<(f32, f32)> {
        let open = self.open.with(left, right);
        let whole = open.frames == PEAK_COLUMN_FRAMES;
        self.open = if whole { OpenColumn::EMPTY } else { open };
        if whole { open.column() } else { None }
    }

    /// The open column, or `None` when it has no frames.
    pub fn open(&self) -> Option<(f32, f32)> {
        self.open.column()
    }

    /// The frames of the open column: 0 to `PEAK_COLUMN_FRAMES - 1`.
    pub fn open_frames(&self) -> usize {
        self.open.frames
    }
}

impl Default for PeakColumns {
    fn default() -> PeakColumns {
        PeakColumns::new()
    }
}

fn lowest_and_highest((low, high): (f32, f32), x: f32) -> (f32, f32) {
    (lower(low, x), higher(high, x))
}

/// The comparison for the lowest sample: of two equal values, the first
/// stays.
fn lower(first: f32, next: f32) -> f32 {
    if next < first { next } else { first }
}

/// The comparison for the highest sample: of two equal values, the first
/// stays.
fn higher(first: f32, next: f32) -> f32 {
    if next > first { next } else { first }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `frames` samples from a small linear congruential generator, so
    /// each column has its own lowest and highest sample on each side.
    fn noise(frames: usize, seed: u32) -> Vec<f32> {
        let mut state = seed;
        (0..frames)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 8) as f32 / (1 << 23) as f32 - 1.0
            })
            .collect()
    }

    /// The lowest and the highest sample of `side`, written by hand: the
    /// first sample, then `<` and `>`.
    fn side_by_hand(side: &[f32]) -> (f32, f32) {
        let mut low = side[0];
        let mut high = side[0];
        for &x in &side[1..] {
            if x < low {
                low = x;
            }
            if x > high {
                high = x;
            }
        }
        (low, high)
    }

    /// The columns of a signal by hand, the last one shorter.
    fn by_hand(left: &[f32], right: &[f32]) -> Vec<(f32, f32)> {
        left.chunks(256)
            .zip(right.chunks(256))
            .map(|(l, r)| {
                let (l, r) = (side_by_hand(l), side_by_hand(r));
                (f32::min(l.0, r.0), f32::max(l.1, r.1))
            })
            .collect()
    }

    fn pair_bits((low, high): (f32, f32)) -> (u32, u32) {
        (low.to_bits(), high.to_bits())
    }

    fn column_bits(columns: &[(f32, f32)]) -> Vec<(u32, u32)> {
        columns.iter().copied().map(pair_bits).collect()
    }

    /// Each whole column comes at its last frame.  The open column is the
    /// last, shorter column of the reference.
    #[test]
    fn peak_columns_give_the_columns_of_256_frames() {
        for frames in [0, 1, 255, 256, 257, 100_003] {
            let (left, right) = (noise(frames, 5), noise(frames, 6));
            let want = by_hand(&left, &right);
            let whole = frames / 256;
            let mut peaks = PeakColumns::new();
            let got: Vec<(usize, (f32, f32))> = (0..frames)
                .filter_map(|i| peaks.push(left[i], right[i]).map(|column| (i, column)))
                .collect();
            let (at, columns): (Vec<usize>, Vec<(f32, f32)>) = got.into_iter().unzip();
            let last_frames: Vec<usize> = (1..=whole).map(|k| k * 256 - 1).collect();
            assert_eq!(at, last_frames, "{frames} frames: where a column comes");
            assert!(
                column_bits(&columns) == column_bits(&want[..whole]),
                "{frames} frames: the whole columns"
            );
            assert_eq!(
                peaks.open().map(pair_bits),
                want.get(whole).copied().map(pair_bits),
                "{frames} frames: the open column"
            );
            assert_eq!(peaks.open_frames(), frames % 256, "{frames} frames");
        }
    }

    /// The one column of 256 frames, where `frame(i)` gives frame `i`.
    /// Only the last frame gives a column.
    fn column_of(frame: impl Fn(usize) -> (f32, f32)) -> (f32, f32) {
        let mut peaks = PeakColumns::new();
        let given: Vec<(usize, (f32, f32))> = (0..256)
            .filter_map(|i| {
                let (left, right) = frame(i);
                peaks.push(left, right).map(|column| (i, column))
            })
            .collect();
        assert_eq!(given.len(), 1, "one column of 256 frames");
        assert_eq!(given[0].0, 255, "the column comes at its last frame");
        assert_eq!(peaks.open_frames(), 0, "no frame stays open");
        assert!(peaks.open().is_none(), "no column stays open");
        given[0].1
    }

    #[test]
    fn a_column_by_hand_follows_the_comparisons_of_one_sample() {
        let nan = f32::NAN;
        // The low is from the right side, and the high from the left.
        let sides = column_of(|i| match i {
            3 => (0.75, 0.125),
            7 => (-0.25, -0.5),
            _ => (0.0, 0.0),
        });
        assert_eq!(pair_bits(sides), pair_bits((-0.5, 0.75)), "two sides");
        // The low is from the left side, and the high from the right.
        let sides = column_of(|i| match i {
            3 => (-0.75, 0.5),
            _ => (0.0, 0.25),
        });
        assert_eq!(pair_bits(sides), pair_bits((-0.75, 0.5)), "the reverse");

        // A NaN at the first frame of one side stays on that side, so the
        // column is that of the other side.
        let one_side = column_of(|i| match i {
            0 => (nan, 0.125),
            5 => (-0.9, -0.25),
            6 => (0.9, 0.5),
            _ => (0.0, 0.0),
        });
        assert_eq!(
            pair_bits(one_side),
            pair_bits((-0.25, 0.5)),
            "a NaN at the first frame of the left side"
        );
        let other_side = column_of(|i| match i {
            0 => (0.125, nan),
            5 => (-0.25, -0.9),
            6 => (0.5, 0.9),
            _ => (0.0, 0.0),
        });
        assert_eq!(
            pair_bits(other_side),
            pair_bits((-0.25, 0.5)),
            "a NaN at the first frame of the right side"
        );
        let both = column_of(|i| match i {
            0 => (nan, nan),
            _ => (-0.5, 0.5),
        });
        assert!(
            both.0.is_nan() && both.1.is_nan(),
            "a NaN at the first frame of both sides: {both:?}"
        );
        let later = column_of(|i| match i {
            0 => (-0.125, 0.25),
            1 => (nan, nan),
            2 => (-0.5, 0.75),
            _ => (0.0, 0.0),
        });
        assert_eq!(
            pair_bits(later),
            pair_bits((-0.5, 0.75)),
            "a NaN in a later frame is ignored"
        );

        // Of two equal values, the first stays.
        for first in [0.0_f32, -0.0] {
            let zeros = column_of(|i| {
                if i % 2 == 0 {
                    (first, first)
                } else {
                    (-first, -first)
                }
            });
            assert_eq!(pair_bits(zeros), pair_bits((first, first)), "{first:?}");
        }

        // The open column: `EMPTY` has no column, and `with` counts each
        // frame, also past the size of a column.
        assert_eq!(PEAK_COLUMN_FRAMES, 256);
        assert!(OpenColumn::EMPTY.column().is_none());
        assert_eq!(OpenColumn::EMPTY.frames(), 0);
        let mut open = OpenColumn::EMPTY;
        for count in 1..=600 {
            open = open.with(0.25, -0.25);
            assert_eq!(open.frames(), count);
            assert_eq!(open.column(), Some((-0.25, 0.25)), "{count} frames");
        }
        let first = OpenColumn::EMPTY.with(-0.5, 0.75);
        assert_eq!(first.column(), Some((-0.5, 0.75)), "one frame");
        let two = first.with(0.5, -0.75);
        assert_eq!(two.column(), Some((-0.75, 0.75)), "two frames");
        assert_eq!(first.frames(), 1, "`with` changes no column");

        let mut peaks = PeakColumns::default();
        assert_eq!(peaks.open_frames(), 0);
        assert!(peaks.open().is_none());
        assert!(peaks.push(0.5, -0.5).is_none());
        assert_eq!(peaks.open(), Some((-0.5, 0.5)));
        assert_eq!(peaks.open_frames(), 1);
    }

    /// Decision 0036: `engine` takes this module, so it has no JS type.
    /// The test reads the text of this file before its tests.  It fails if
    /// that text names `js_sys`, `wasm_bindgen` or `web_sys`.  It fails on a
    /// path with `crate::` or `super::`.  It fails on a line that starts
    /// with `use` or `pub use`.  It does not read a child module, or an
    /// alias of the crate (`extern crate self as`).  It does not read a
    /// `use` with another visibility (`pub(crate) use`).  Review covers
    /// those.
    #[test]
    fn the_peak_columns_name_no_js_crate() {
        let file = include_str!("peaks.rs");
        let marker = ["#[cfg(", "test)]"].concat();
        let (code, tests) = file
            .split_once(&format!("\n{marker}\n"))
            .expect("the marker of the test module");
        assert!(code.contains("pub struct PeakColumns"), "the cut is wrong");
        assert!(tests.contains("mod tests"), "the cut is wrong");
        for (crate_name, ending) in [("js", "sys"), ("wasm", "bindgen"), ("web", "sys")] {
            let needle = format!("{crate_name}_{ending}");
            assert!(!code.contains(&needle), "the code names `{needle}`");
        }
        for root in ["crate", "super"] {
            let needle = format!("{root}::");
            assert!(!code.contains(&needle), "the code has a path `{needle}`");
        }
        let import = ["us", "e "].concat();
        for line in code.lines().map(str::trim_start) {
            let line = line.strip_prefix("pub ").unwrap_or(line);
            assert!(!line.starts_with(&import), "the code imports: `{line}`");
        }
    }
}

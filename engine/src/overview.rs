//! The overview of a lane: the waveform that the app draws.  It is
//! [`COLUMNS`] columns at most, each the lowest and the highest sample of
//! both channels in its part of the lane.  The app draws it again at the
//! width of each pixel.
//!
//! [`lane_columns`] makes it from two whole channels.  [`OverviewBuilder`]
//! makes the same columns and scale from blocks of any size, when it knows
//! the frames first, so a decode does not hold the song to make them.
//!
//! [`GrowingOverview`] makes the columns of a lane whose length is not
//! known.  It takes frames, blocks, or columns of [`PEAK_COLUMN_FRAMES`]
//! frames.  `stem_protocol::peaks` has those columns ([`PeakColumns`]) and
//! the open column of [`OverviewBuilder`], so the stem worker makes them
//! with the same code.

use stem_protocol::peaks::OpenColumn;
use stem_protocol::{PEAK_COLUMN_FRAMES, PeakColumns};

/// The most columns in an overview.
pub const COLUMNS: usize = 4096;

/// The frames in each column of a lane of `frames` frames.  The last
/// column can have fewer.
pub fn column_frames(frames: usize) -> usize {
    frames.div_ceil(COLUMNS).max(1)
}

/// The columns of a lane of `frames` frames: at most [`COLUMNS`].
pub fn column_count(frames: usize) -> usize {
    frames.div_ceil(column_frames(frames))
}

/// Peak columns for a stereo signal: `dsp::peaks` on each channel, then the
/// lower minimum and higher maximum of the two.  The scale makes the
/// loudest column fill the lane.
pub fn lane_columns(left: &[f32], right: &[f32]) -> (Vec<(f32, f32)>, f32) {
    let block = column_frames(left.len());
    let pl = dsp::peaks(left, block);
    let pr = dsp::peaks(right, block);
    let cols: Vec<(f32, f32)> = pl
        .iter()
        .zip(&pr)
        .map(|(a, b)| (a.0.min(b.0), a.1.max(b.1)))
        .collect();
    let scale = overview_scale(&cols);
    (cols, scale)
}

/// The scale that makes the loudest of `cols` fill the lane, with
/// `dsp::biggest`.  A silent lane has the scale 1.  [`lane_columns`] and
/// [`OverviewBuilder`] use it.  So does a reader of an overview file,
/// which holds only the columns.  [`GrowingOverview::scale`] reads no
/// column but the first.  It shares the magnitude of a column and the
/// scale of the loudest magnitude with this function.
pub fn overview_scale(cols: &[(f32, f32)]) -> f32 {
    let magnitudes: Vec<f32> = cols.iter().copied().map(magnitude).collect();
    let loudest = if magnitudes.is_empty() {
        0.0
    } else {
        dsp::biggest(&magnitudes)
    };
    scale_of(loudest)
}

/// The magnitude of a column.  `f32::max` ignores a NaN, so it is a NaN
/// only when the low and the high are both a NaN.
fn magnitude((low, high): (f32, f32)) -> f32 {
    low.abs().max(high.abs())
}

/// The scale of a lane whose loudest magnitude is `loudest`: 1 for a silent
/// lane, and for a NaN.
fn scale_of(loudest: f32) -> f32 {
    if loudest > 1e-6 { 1.0 / loudest } else { 1.0 }
}

/// Makes the columns of [`lane_columns`] from blocks of a lane.  It holds
/// only the columns, at most [`COLUMNS`].
pub struct OverviewBuilder {
    /// The frames in each column.
    column: usize,
    columns: Vec<(f32, f32)>,
    open: OpenColumn,
}

impl OverviewBuilder {
    /// For a lane of `frames` frames.  The columns equal those of
    /// [`lane_columns`] when the blocks hold exactly `frames` frames.
    pub fn new(frames: usize) -> OverviewBuilder {
        OverviewBuilder {
            column: column_frames(frames),
            columns: Vec::with_capacity(column_count(frames)),
            open: OpenColumn::EMPTY,
        }
    }

    /// Takes the next block of the lane.  `left` and `right` have the same
    /// length.
    pub fn put(&mut self, left: &[f32], right: &[f32]) {
        assert_eq!(left.len(), right.len(), "the sides of a block differ");
        for (&l, &r) in left.iter().zip(right) {
            self.open = self.open.with(l, r);
            if self.open.frames() == self.column {
                self.close();
            }
        }
    }

    /// The columns and the scale, as [`lane_columns`] gives them.
    pub fn finish(mut self) -> (Vec<(f32, f32)>, f32) {
        self.close();
        let scale = overview_scale(&self.columns);
        (self.columns, scale)
    }

    /// Adds the open column, if it has frames.
    fn close(&mut self) {
        self.columns.extend(self.open.column());
        self.open = OpenColumn::EMPTY;
    }
}

/// Makes the overview of a lane whose length is not known, from frames,
/// blocks or columns of [`PEAK_COLUMN_FRAMES`] frames.  It holds whole
/// columns only, at most [`COLUMNS`].  When it is full, it joins each pair
/// of columns, so each column has twice the frames.
pub struct GrowingOverview {
    /// The whole columns of the current column size.  It never grows past
    /// its first capacity, [`COLUMNS`].
    columns: Vec<(f32, f32)>,
    /// The first columns in each column: a power of two.
    firsts_in_column: usize,
    /// The join of the first columns after the last whole column, with
    /// their count.
    pending: Option<((f32, f32), usize)>,
    /// The frames of `put_frame` after the last whole first column.
    peaks: PeakColumns,
    /// The largest magnitude, not a NaN, of the columns that went into
    /// `columns`.  The pending column is not in it.
    loudest: f32,
}

impl GrowingOverview {
    pub fn new() -> GrowingOverview {
        GrowingOverview {
            columns: Vec::with_capacity(COLUMNS),
            firsts_in_column: 1,
            pending: None,
            peaks: PeakColumns::new(),
            loudest: 0.0,
        }
    }

    /// Takes the next frame of samples.
    pub fn put_frame(&mut self, left: f32, right: f32) {
        if let Some(first) = self.peaks.push(left, right) {
            self.put_column(first);
        }
    }

    /// Takes the next block of samples.  `left` and `right` have the same
    /// length.
    pub fn put(&mut self, left: &[f32], right: &[f32]) {
        assert_eq!(left.len(), right.len(), "the sides of a block differ");
        for (&l, &r) in left.iter().zip(right) {
            self.put_frame(l, r);
        }
    }

    /// Takes the next columns of [`PEAK_COLUMN_FRAMES`] frames.  It
    /// counts each one as a whole column.
    pub fn put_columns(&mut self, columns: &[(f32, f32)]) {
        for &first in columns {
            self.put_column(first);
        }
    }

    /// The whole columns, each of `column_frames()` frames: at most
    /// [`COLUMNS`].
    pub fn columns(&self) -> &[(f32, f32)] {
        &self.columns
    }

    /// The frames of each column: [`PEAK_COLUMN_FRAMES`] times a power
    /// of two.
    pub fn column_frames(&self) -> usize {
        PEAK_COLUMN_FRAMES * self.firsts_in_column
    }

    /// The frames that `columns()` holds.
    pub fn frames(&self) -> usize {
        self.columns.len() * self.column_frames()
    }

    /// The scale of the lane.  It allocates nothing and reads one column.
    /// It equals `overview_scale(columns())`, bit for bit, when each first
    /// column has its low at or below its high, or is `(NaN, NaN)`.
    /// [`PeakColumns`] gives only such columns.  For another first column,
    /// a join can make the largest magnitude of `columns()` smaller.  Then
    /// this scale stays that of the larger value.
    pub fn scale(&self) -> f32 {
        // `dsp::biggest` starts with column 0, and no value is above a NaN.
        match self.columns.first() {
            Some(&first) if !magnitude(first).is_nan() => scale_of(self.loudest),
            _ => 1.0,
        }
    }

    /// The largest magnitude of the columns that went into `columns()`,
    /// which `scale()` uses.  It is 0 for no column.  A NaN is not in it.
    pub fn loudest(&self) -> f32 {
        self.loudest
    }

    /// Takes the next first column.  A column that becomes whole when the
    /// lane is full stays pending, as the first half of a column of twice
    /// the frames.
    fn put_column(&mut self, first: (f32, f32)) {
        let (column, firsts) = match self.pending {
            Some((pending, firsts)) => (join(pending, first), firsts + 1),
            None => (first, 1),
        };
        if firsts < self.firsts_in_column {
            self.pending = Some((column, firsts));
        } else if self.columns.len() < COLUMNS {
            self.columns.push(column);
            self.loudest = self.loudest.max(magnitude(column));
            self.pending = None;
        } else {
            self.join_each_pair();
            self.pending = Some((column, firsts));
        }
    }

    /// Makes one column of each pair of columns, in place.
    fn join_each_pair(&mut self) {
        let pairs = self.columns.len() / 2;
        for pair in 0..pairs {
            self.columns[pair] = join(self.columns[2 * pair], self.columns[2 * pair + 1]);
        }
        self.columns.truncate(pairs);
        self.firsts_in_column *= 2;
    }
}

impl Default for GrowingOverview {
    fn default() -> GrowingOverview {
        GrowingOverview::new()
    }
}

/// The column of two columns that are side by side, `first` before `next`.
/// A NaN is ignored when the other value is a number, and two NaNs give a
/// NaN.  Of two equal values, the first stays.  The rule is associative, so
/// each grouping of the same first columns gives the same column.  It is
/// not the rule of one sample in `stem_protocol::peaks`, where a NaN in the
/// first sample of a side stays.
fn join(first: (f32, f32), next: (f32, f32)) -> (f32, f32) {
    (
        if next.0 < first.0 || first.0.is_nan() {
            next.0
        } else {
            first.0
        },
        if next.1 > first.1 || first.1.is_nan() {
            next.1
        } else {
            first.1
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `frames` samples that move up and down by different steps, from a
    /// small linear congruential generator, so every column has its own
    /// lowest and highest sample on each side.
    fn noise(frames: usize, seed: u32) -> Vec<f32> {
        let mut state = seed;
        (0..frames)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 8) as f32 / (1 << 23) as f32 - 1.0
            })
            .collect()
    }

    fn built(left: &[f32], right: &[f32], block: usize) -> (Vec<(f32, f32)>, f32) {
        let mut builder = OverviewBuilder::new(left.len());
        for (l, r) in left.chunks(block).zip(right.chunks(block)) {
            builder.put(l, r);
        }
        builder.finish()
    }

    fn bits(overview: &(Vec<(f32, f32)>, f32)) -> (Vec<(u32, u32)>, u32) {
        let (cols, scale) = overview;
        let cols = cols
            .iter()
            .map(|(lo, hi)| (lo.to_bits(), hi.to_bits()))
            .collect();
        (cols, scale.to_bits())
    }

    #[test]
    fn the_block_overview_gives_lane_columns() {
        for frames in [0, 1, 4_095, 4_096, 4_097, 1_000_003] {
            let (left, right) = (noise(frames, 1), noise(frames, 2));
            let want = lane_columns(&left, &right);
            assert_eq!(want.0.len(), column_count(frames), "{frames} frames");
            for block in [1, 7, 4_096, 131_072, frames.max(1)] {
                let got = built(&left, &right, block);
                assert!(
                    bits(&got) == bits(&want),
                    "{frames} frames in blocks of {block}"
                );
            }
        }
    }

    /// The scale makes the loudest column fill the lane: 1 / its peak.
    #[test]
    fn the_scale_is_one_over_the_loudest_peak() {
        let left = [0.1, -0.5, 0.2, 0.25];
        let right = [0.0, 0.125, -0.25, 0.0];
        let (_, scale) = lane_columns(&left, &right);
        assert_eq!(scale, 2.0);
        assert_eq!(built(&left, &right, 3).1, 2.0);
    }

    /// A -0.0 after a 0.0 in a column keeps 0.0 as its lowest, as
    /// `dsp::peaks` compares with `<`, and the reverse keeps -0.0.
    #[test]
    fn a_signed_zero_keeps_the_first_of_equal_samples() {
        // 8,192 frames: two in each column.
        for first in [0.0_f32, -0.0] {
            let lane: Vec<f32> = (0..8_192)
                .map(|i| if i % 2 == 0 { first } else { -first })
                .collect();
            assert_eq!(column_frames(lane.len()), 2);
            let want = lane_columns(&lane, &lane);
            assert!(bits(&built(&lane, &lane, 1)) == bits(&want), "{first}");
            assert_eq!(want.0[0].0.to_bits(), first.to_bits(), "{first}");
        }
    }

    #[test]
    fn a_quiet_lane_has_the_scale_of_lane_columns() {
        for level in [0.0, 1e-7, 0.5] {
            let lane = vec![level; 5_000];
            let want = lane_columns(&lane, &lane);
            assert!(bits(&built(&lane, &lane, 333)) == bits(&want), "{level}");
        }
    }

    /// The scale of an overview read from a file (D4 of the M7 plan) is
    /// the scale that `lane_columns` gives with the same columns.
    #[test]
    fn an_overview_scale_is_the_scale_of_lane_columns() {
        for (frames, level) in [(0, 1.0), (1, 0.5), (5_000, 1e-7), (1_000_003, 0.75)] {
            let left: Vec<f32> = noise(frames, 3).iter().map(|x| x * level).collect();
            let right: Vec<f32> = noise(frames, 4).iter().map(|x| x * level).collect();
            let (cols, scale) = lane_columns(&left, &right);
            assert_eq!(
                overview_scale(&cols).to_bits(),
                scale.to_bits(),
                "{frames} frames"
            );
        }
        assert_eq!(overview_scale(&[(-0.25, 0.5)]), 2.0);
        assert_eq!(overview_scale(&[]), 1.0, "no columns");
    }

    #[test]
    fn a_long_lane_has_at_most_4096_columns() {
        for frames in [4_096, 4_097, 1_000_003, 30 * 60 * 44_100] {
            let count = column_count(frames);
            assert!(count <= COLUMNS, "{frames} frames: {count} columns");
            assert!(count * column_frames(frames) >= frames, "{frames}");
        }
    }

    /// The columns of `size` frames of a signal, as `lane_columns` joins the
    /// two sides.  The last column can have fewer frames.
    fn reference(left: &[f32], right: &[f32], size: usize) -> Vec<(f32, f32)> {
        dsp::peaks(left, size)
            .iter()
            .zip(&dsp::peaks(right, size))
            .map(|(a, b)| (a.0.min(b.0), a.1.max(b.1)))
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
            let want = reference(&left, &right, PEAK_COLUMN_FRAMES);
            let whole = frames / PEAK_COLUMN_FRAMES;
            let mut peaks = PeakColumns::new();
            let got: Vec<(usize, (f32, f32))> = (0..frames)
                .filter_map(|i| peaks.push(left[i], right[i]).map(|column| (i, column)))
                .collect();
            let (at, columns): (Vec<usize>, Vec<(f32, f32)>) = got.into_iter().unzip();
            let last_frames: Vec<usize> = (1..=whole).map(|k| k * PEAK_COLUMN_FRAMES - 1).collect();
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
            assert_eq!(
                peaks.open_frames(),
                frames % PEAK_COLUMN_FRAMES,
                "{frames} frames"
            );
        }
    }

    fn grown(left: &[f32], right: &[f32], block: usize) -> GrowingOverview {
        let mut overview = GrowingOverview::new();
        for (l, r) in left.chunks(block).zip(right.chunks(block)) {
            overview.put(l, r);
        }
        overview
    }

    /// Where the columns of an overview are, and how many it can hold.
    fn home(overview: &GrowingOverview) -> (*const (f32, f32), usize) {
        (overview.columns().as_ptr(), overview.columns.capacity())
    }

    #[test]
    fn a_growing_overview_gives_the_whole_columns_before_a_join() {
        for frames in [0, 1, 255, 256, 257, 100_003] {
            let (left, right) = (noise(frames, 7), noise(frames, 8));
            let want = reference(&left, &right, PEAK_COLUMN_FRAMES);
            let whole = frames / PEAK_COLUMN_FRAMES;
            for block in [1, 7, 4_096, 131_072, frames.max(1)] {
                let overview = grown(&left, &right, block);
                assert!(
                    column_bits(overview.columns()) == column_bits(&want[..whole]),
                    "{frames} frames in blocks of {block}"
                );
                assert_eq!(overview.column_frames(), 256, "{frames} frames");
                assert_eq!(overview.frames(), whole * 256, "{frames} frames");
            }
        }
    }

    /// Join `n` comes at first column 4,097 x 2^(n-1).  After each block,
    /// the lane holds the first whole columns of its column size.
    #[test]
    fn each_join_gives_the_whole_columns_of_the_doubled_size() {
        let frames = 4_097 * 256 * 4 + 777;
        let (left, right) = (noise(frames, 9), noise(frames, 10));
        let references: Vec<Vec<(f32, f32)>> = (0..4)
            .map(|joins| reference(&left, &right, 256 << joins))
            .collect();
        for block in [7_919, 131_072] {
            let mut overview = GrowingOverview::new();
            let first_home = home(&overview);
            assert_eq!(first_home.1, COLUMNS, "the reserve of a lane");
            let mut put = 0;
            for (l, r) in left.chunks(block).zip(right.chunks(block)) {
                overview.put(l, r);
                put += l.len();
                let firsts = put / 256;
                let joins = (1..=3).filter(|n| firsts >= 4_097 << (n - 1)).count();
                let size = 256 << joins;
                let count = overview.columns().len();
                assert_eq!(overview.column_frames(), size, "{put} frames by {block}");
                assert_eq!(count, put / size, "{put} frames by {block}");
                assert!(count <= COLUMNS, "{put} frames by {block}");
                assert_eq!(overview.frames(), count * size, "{put} frames by {block}");
                assert!(
                    column_bits(overview.columns()) == column_bits(&references[joins][..count]),
                    "{put} frames by {block}"
                );
                assert_eq!(home(&overview), first_home, "{put} frames by {block}");
            }
            assert_eq!(overview.column_frames(), 2_048, "blocks of {block}");
        }

        let mut overview = GrowingOverview::new();
        let first_home = home(&overview);
        let mut given: usize = 0;
        for join in 1..=3 {
            let firsts_in_column = 1 << (join - 1);
            while given < (4_097 << (join - 1)) - 1 {
                overview.put_columns(&[(-0.5, 0.5)]);
                given += 1;
                assert_eq!(
                    overview.columns().len(),
                    given / firsts_in_column,
                    "{given} first columns"
                );
            }
            assert_eq!(overview.columns().len(), 4_096, "before join {join}");
            assert_eq!(overview.column_frames(), 256 << (join - 1), "join {join}");
            overview.put_columns(&[(-0.5, 0.5)]);
            given += 1;
            assert_eq!(overview.columns().len(), 2_048, "after join {join}");
            assert_eq!(overview.column_frames(), 256 << join, "join {join}");
            assert_eq!(home(&overview), first_home, "join {join}");
        }
    }

    #[test]
    fn put_columns_of_peak_columns_equals_put() {
        let frames = 4_097 * 512 + 300 * 256 + 77;
        let (left, right) = (noise(frames, 11), noise(frames, 12));
        let want = grown(&left, &right, 131_072);
        assert_eq!(want.column_frames(), 1_024, "the signal passes 2 joins");
        let mut peaks = PeakColumns::new();
        let firsts: Vec<(f32, f32)> = (0..frames)
            .filter_map(|i| peaks.push(left[i], right[i]))
            .collect();
        for slice in [1, 5, firsts.len()] {
            let mut got = GrowingOverview::new();
            for columns in firsts.chunks(slice) {
                got.put_columns(columns);
            }
            assert!(
                column_bits(got.columns()) == column_bits(want.columns()),
                "slices of {slice}"
            );
            assert_eq!(got.column_frames(), want.column_frames(), "{slice}");
            assert_eq!(got.frames(), want.frames(), "slices of {slice}");
            assert_eq!(got.scale().to_bits(), want.scale().to_bits(), "{slice}");
        }
    }

    /// The longest growing song has 2^27 frames, so 2^19 first columns.
    #[test]
    fn the_longest_growing_song_fills_4096_columns() {
        let slice = vec![(-0.25_f32, 0.25_f32); 1_000];
        let firsts: usize = (1 << 27) / PEAK_COLUMN_FRAMES;
        let mut overview = GrowingOverview::new();
        let mut given = 0;
        while given < firsts {
            let count = slice.len().min(firsts - given);
            overview.put_columns(&slice[..count]);
            given += count;
            let held = overview.columns().len();
            assert!(held <= COLUMNS, "{given} first columns: {held} columns");
        }
        let full = |overview: &GrowingOverview, when: &str| {
            assert_eq!(overview.column_frames(), 32_768, "{when}");
            assert_eq!(overview.columns().len(), COLUMNS, "{when}");
            assert_eq!(overview.frames(), 1 << 27, "{when}");
        };
        full(&overview, "at 2^27 frames");
        overview.put_columns(&slice[..127]);
        full(&overview, "after 127 more first columns");
        overview.put_columns(&slice[..1]);
        assert_eq!(overview.columns().len(), 2_048);
        assert_eq!(overview.column_frames(), 65_536);
        assert!(overview.columns().iter().all(|&c| c == (-0.25, 0.25)));
    }

    /// 4,097 columns, so the last one joins each pair of the first 4,096.
    /// Gives the lane before and after that join.
    fn across_a_join(column: impl Fn(usize) -> (f32, f32)) -> (GrowingOverview, GrowingOverview) {
        let firsts: Vec<(f32, f32)> = (0..=COLUMNS).map(column).collect();
        let mut before = GrowingOverview::new();
        before.put_columns(&firsts[..COLUMNS]);
        let mut after = GrowingOverview::new();
        after.put_columns(&firsts);
        (before, after)
    }

    fn assert_scale(overview: &GrowingOverview, want: f32, when: &str) {
        assert_eq!(overview.scale().to_bits(), want.to_bits(), "{when}");
        assert_eq!(
            overview.scale().to_bits(),
            overview_scale(overview.columns()).to_bits(),
            "{when}"
        );
    }

    /// Test 1 of M5 of graphs-while-live: the loudest magnitude of the
    /// columns that went in.  A join keeps it.
    #[test]
    fn the_loudest_magnitude_of_a_growing_overview() {
        assert_eq!(GrowingOverview::new().loudest(), 0.0, "no column");
        let mut overview = GrowingOverview::new();
        overview.put_columns(&[(-0.25, 0.125)]);
        assert_eq!(overview.loudest(), 0.25);
        overview.put_columns(&[(-0.125, 0.5), (-0.25, 0.25)]);
        assert_eq!(overview.loudest(), 0.5, "the high of column 1");
        let column = |i: usize| {
            if i == 100 {
                (-0.5, 0.25)
            } else {
                (-0.25, 0.125)
            }
        };
        let (before, after) = across_a_join(column);
        assert_eq!(before.column_frames(), 256);
        assert_eq!(after.column_frames(), 512, "a join came");
        assert_eq!(before.loudest(), 0.5, "before the join");
        assert_eq!(after.loudest(), 0.5, "after the join");
    }

    #[test]
    fn the_scale_of_a_growing_overview_is_the_overview_scale() {
        let lane = |columns: &[(f32, f32)]| {
            let mut overview = GrowingOverview::new();
            overview.put_columns(columns);
            overview
        };
        assert_scale(&lane(&[]), 1.0, "no column");
        assert_scale(&lane(&[(0.0, 0.0); 10]), 1.0, "a silent lane");
        assert_scale(&lane(&[(-1e-7, 1e-7); 10]), 1.0, "a lane of level 1e-7");
        assert_scale(
            &lane(&[(0.0, 0.0), (-1e-6, 1e-6)]),
            1.0,
            "a loudest magnitude of exactly 1e-6",
        );
        assert_scale(
            &lane(&[(0.0, 0.0), (-2e-6, 1e-6)]),
            1.0 / 2e-6,
            "a loudest magnitude of 2e-6",
        );
        let known = [(-0.25, 0.125), (-0.5, 0.25), (0.0, 0.25)];
        assert_scale(&lane(&known), 2.0, "a loudest magnitude of 0.5");

        // A stream of 4 x 4,097 first columns, which passes 3 joins.  It
        // starts silent.  Column 100, the first of its pair, is the loudest
        // of the start.  Columns 200 and 301 are a NaN in the first and in
        // the second place of a pair.  After join 1, each even column is
        // pending when it comes: column 5,000 is the loudest of the stream,
        // and column 5,002 is a NaN.
        let nan = (f32::NAN, f32::NAN);
        let firsts = 4 * (COLUMNS + 1);
        let levels = noise(firsts + 1, 23);
        let stream = |i: usize| match i {
            0..50 => (0.0, 0.0),
            100 => (-0.8, 0.4),
            200 | 301 | 5_002 => nan,
            5_000 => (-0.95, 0.9),
            _ => (-0.5 * levels[i].abs(), 0.5 * levels[i + 1].abs()),
        };
        let mut overview = GrowingOverview::new();
        for i in 0..firsts {
            overview.put_columns(&[stream(i)]);
            assert_eq!(
                overview.scale().to_bits(),
                overview_scale(overview.columns()).to_bits(),
                "after first column {i}"
            );
            let want = match i {
                0..50 => 1.0,
                100..5_001 => 1.0 / 0.8,
                5_001.. => 1.0 / 0.95,
                _ => overview.scale(),
            };
            assert_eq!(overview.scale().to_bits(), want.to_bits(), "column {i}");
        }
        assert_eq!(overview.column_frames(), 2_048, "the stream passes 3 joins");

        let (before, after) = across_a_join(|i| if i == 100 { (-0.8, 0.4) } else { (-0.1, 0.1) });
        assert_eq!(before.columns().len(), COLUMNS);
        assert_scale(&before, 1.0 / 0.8, "the loudest in the first half");
        assert_eq!(after.columns().len(), COLUMNS / 2);
        assert_scale(&after, 1.0 / 0.8, "the loudest in the first half, joined");

        // The join of columns 2 and 3 ignores the NaN and keeps the 0.9.
        let (before, after) = across_a_join(|i| match i {
            2 => nan,
            3 => (-0.9, 0.9),
            _ => (-0.5, 0.5),
        });
        assert_scale(&before, 1.0 / 0.9, "a NaN column before the loudest");
        assert_scale(&after, 1.0 / 0.9, "a NaN column joined with the loudest");

        // `dsp::biggest` starts with column 0, and no value is above a NaN.
        // The join of columns 0 and 1 ignores the NaN.
        let (before, after) = across_a_join(|i| match i {
            0 => nan,
            _ => (-0.5, 0.5),
        });
        assert_scale(&before, 1.0, "a NaN in column 0");
        assert_scale(&after, 2.0, "a NaN in column 0, joined with a number");

        // Two NaN columns join to a NaN column.
        let (before, after) = across_a_join(|i| match i {
            0 | 1 => nan,
            _ => (-0.5, 0.5),
        });
        assert_scale(&before, 1.0, "a NaN in columns 0 and 1");
        assert_scale(&after, 1.0, "a NaN in columns 0 and 1, joined");
    }

    /// The limit of `GrowingOverview::scale`: `PeakColumns` gives no
    /// column with its low above its high.  With such first columns, a
    /// join can make the largest magnitude smaller, and `scale()` keeps
    /// the larger value.
    #[test]
    fn the_scale_keeps_the_loudest_of_a_column_with_low_above_high() {
        let (before, after) = across_a_join(|i| match i {
            0 => (0.9, 0.0),
            1 => (0.1, 0.0),
            _ => (0.0, 0.0),
        });
        assert_scale(&before, 1.0 / 0.9, "before the join");
        assert_eq!(pair_bits(after.columns()[0]), pair_bits((0.1, 0.0)));
        assert_eq!(
            after.scale().to_bits(),
            (1.0_f32 / 0.9).to_bits(),
            "`scale()` keeps the loudest first column"
        );
        assert_eq!(
            overview_scale(after.columns()),
            10.0,
            "the scale of the joined columns"
        );
    }

    /// 4,096 columns of 256 frames, so `OverviewBuilder` has the same
    /// column size and the lane has no join.
    #[test]
    fn a_nan_at_the_first_size_has_the_effect_of_the_block_overview() {
        let frames = COLUMNS * 256;
        let nan_at = |nans: &[usize], seed: u32| -> Vec<f32> {
            let mut lane = noise(frames, seed);
            for &i in nans {
                lane[i] = f32::NAN;
            }
            lane
        };
        // Left only at the start of column 3 and in column 5.  Both sides
        // at the start of column 9.  Right only in column 11.
        let left = nan_at(&[256 * 3, 256 * 5 + 17, 256 * 9], 13);
        let right = nan_at(&[256 * 9, 256 * 11 + 100], 14);
        let overview = grown(&left, &right, 4_096);
        assert_eq!(overview.columns().len(), COLUMNS);
        assert_eq!(overview.column_frames(), 256);
        let want = reference(&left, &right, 256);
        assert!(column_bits(overview.columns()) == column_bits(&want));
        let (block_overview, _) = built(&left, &right, 4_096);
        assert!(column_bits(overview.columns()) == column_bits(&block_overview));
        let nan_columns: Vec<usize> = (0..COLUMNS)
            .filter(|&i| overview.columns()[i].0.is_nan() || overview.columns()[i].1.is_nan())
            .collect();
        assert_eq!(nan_columns, [9], "only a NaN on both sides shows");
    }

    type Column = (f32, f32);

    /// The first column of a pair, the next one, their join, and the case.
    /// The rule of a join: a NaN is ignored when the other value is a
    /// number, and two NaNs give a NaN.  Of two equal values, the first
    /// stays.  The low and the high follow the rule apart.
    const JOINS: [(Column, Column, Column, &str); 10] = {
        let nan = f32::NAN;
        [
            ((nan, nan), (-0.7, 0.7), (-0.7, 0.7), "a NaN column first"),
            (
                (-0.25, 0.25),
                (nan, nan),
                (-0.25, 0.25),
                "a NaN column next",
            ),
            ((nan, 0.3), (-0.6, 0.6), (-0.6, 0.6), "a NaN low first"),
            ((-0.3, nan), (-0.6, 0.2), (-0.6, 0.2), "a NaN high first"),
            ((-0.3, 0.3), (nan, 0.9), (-0.3, 0.9), "a NaN low next"),
            ((-0.3, 0.3), (-0.4, nan), (-0.4, 0.3), "a NaN high next"),
            ((nan, 0.3), (nan, 0.1), (nan, 0.3), "two NaN lows"),
            ((-0.3, nan), (-0.1, nan), (-0.3, nan), "two NaN highs"),
            ((0.0, -0.0), (-0.0, 0.0), (0.0, -0.0), "0.0 low, -0.0 high"),
            ((-0.0, 0.0), (0.0, -0.0), (-0.0, 0.0), "-0.0 low, 0.0 high"),
        ]
    };

    /// The columns `a`, `b`, a NaN column and `d` of M1: one column for
    /// each path.  Also each rule of a join by hand, in a join of whole
    /// columns.
    #[test]
    fn a_join_gives_one_column_for_the_same_first_columns() {
        let nan = (f32::NAN, f32::NAN);
        let plain = (-0.5_f32, 0.5_f32);
        let group = [(-0.1_f32, 0.2_f32), (-0.3, 0.1), (-0.2, 0.4), (-0.9, 0.9)];
        // The fold from the left by hand, with the place `k` of the NaN
        // column.
        let folds = [(-0.9, 0.9), (-0.9, 0.9), (-0.9, 0.9), (-0.3, 0.4)];
        let fold = |columns: &[(f32, f32)]| {
            let (mut low, mut high) = columns[0];
            for &(next_low, next_high) in &columns[1..] {
                if next_low < low || low.is_nan() {
                    low = next_low;
                }
                if next_high > high || high.is_nan() {
                    high = next_high;
                }
            }
            (low, high)
        };
        let mut differences: Vec<String> = Vec::new();
        for k in 0..4 {
            let mut firsts = group;
            firsts[k] = nan;
            let want = fold(&firsts);
            assert_eq!(pair_bits(want), pair_bits(folds[k]), "the fold, k = {k}");

            // Two joins of whole columns: the group is the first 4 columns.
            let mut joined = GrowingOverview::new();
            joined.put_columns(&firsts);
            joined.put_columns(&vec![plain; 2 * COLUMNS + 2 - firsts.len()]);
            assert_eq!(joined.column_frames(), 4 * PEAK_COLUMN_FRAMES);
            let by_joins = joined.columns()[0];

            // The pending path: after 2 joins, with no pending column.
            let mut grown = GrowingOverview::new();
            grown.put_columns(&vec![plain; 2 * COLUMNS + 4]);
            assert_eq!(grown.column_frames(), 4 * PEAK_COLUMN_FRAMES);
            let held = grown.columns().len();
            assert_eq!(held, COLUMNS / 2 + 1);
            for (given, &first) in firsts.iter().enumerate() {
                grown.put_columns(&[first]);
                let whole = usize::from(given == 3);
                assert_eq!(grown.columns().len(), held + whole, "k = {k}");
            }
            let by_pending = *grown.columns().last().expect("a column");

            if pair_bits(by_pending) != pair_bits(want) {
                differences.push(format!(
                    "k = {k}: the pending path gives {by_pending:?}, not {want:?}"
                ));
            }
            if pair_bits(by_joins) != pair_bits(want) {
                differences.push(format!(
                    "k = {k}: the joins of whole columns give {by_joins:?}, not {want:?}"
                ));
            }
            if pair_bits(by_joins) != pair_bits(by_pending) {
                differences.push(format!("k = {k}: the two paths differ"));
            }
        }
        assert!(differences.is_empty(), "{differences:#?}");

        let (_, after) = across_a_join(|i| match JOINS.get(i / 2) {
            Some(&(first, next, _, _)) => {
                if i % 2 == 0 {
                    first
                } else {
                    next
                }
            }
            None => plain,
        });
        for (pair, (_, _, want, when)) in JOINS.iter().enumerate() {
            assert_eq!(pair_bits(after.columns()[pair]), pair_bits(*want), "{when}");
        }
    }

    /// M1's test of the join, with the rule of M3: a NaN beside a number
    /// is ignored, in the first and in the second column of a pair.
    #[test]
    fn a_join_ignores_a_nan_beside_a_number() {
        let nan = f32::NAN;
        let (_, after) = across_a_join(|i| match i {
            0 => (nan, nan),
            1 => (-0.7, 0.7),
            2 => (-0.25, 0.25),
            3 => (nan, nan),
            4 => (nan, 0.3),
            5 => (-0.6, 0.6),
            6 => (-0.3, 0.3),
            7 => (nan, 0.9),
            8 | 9 => (nan, nan),
            _ => (-0.5, 0.5),
        });
        let want = [
            (-0.7, 0.7),
            (-0.25, 0.25),
            (-0.6, 0.6),
            (-0.3, 0.9),
            (nan, nan),
            (-0.5, 0.5),
        ];
        assert_eq!(after.columns().len(), COLUMNS / 2);
        assert_eq!(column_bits(&after.columns()[..6]), column_bits(&want));

        // A signal: a NaN at the first frame of a column, on both sides.
        // Column 6 is the first of its pair, and column 9 is the second.
        let frames = (COLUMNS + 1) * 256;
        let with_nans = |seed: u32| -> Vec<f32> {
            let mut lane = noise(frames, seed);
            lane[256 * 6] = nan;
            lane[256 * 9] = nan;
            lane
        };
        let (left, right) = (with_nans(15), with_nans(16));
        let firsts = reference(&left, &right, 256);
        assert!(firsts[6].0.is_nan() && firsts[6].1.is_nan(), "column 6");
        assert!(firsts[9].0.is_nan() && firsts[9].1.is_nan(), "column 9");
        let mut from_columns = GrowingOverview::new();
        from_columns.put_columns(&firsts);
        let from_signal = grown(&left, &right, 7_919);
        assert_eq!(from_signal.columns().len(), COLUMNS / 2);
        assert!(column_bits(from_signal.columns()) == column_bits(from_columns.columns()));
        let joined = from_signal.columns();
        assert_eq!(
            pair_bits(joined[3]),
            pair_bits(firsts[7]),
            "column 6 is ignored"
        );
        assert_eq!(
            pair_bits(joined[4]),
            pair_bits(firsts[8]),
            "column 9 is ignored"
        );
    }

    /// As `a_signed_zero_keeps_the_first_of_equal_samples`: the comparisons
    /// are `<` and `>`, so the first of two equal values stays.
    #[test]
    fn a_signed_zero_keeps_the_first_in_a_column_and_in_a_join() {
        for first in [0.0_f32, -0.0] {
            let kept = (first.to_bits(), first.to_bits());
            let lane: Vec<f32> = (0..512)
                .map(|i| if i % 2 == 0 { first } else { -first })
                .collect();
            let overview = grown(&lane, &lane, 512);
            assert_eq!(column_bits(overview.columns()), [kept; 2], "{first}");

            let (_, after) = across_a_join(|i| {
                if i % 2 == 0 {
                    (first, first)
                } else {
                    (-first, -first)
                }
            });
            assert_eq!(
                column_bits(after.columns()),
                vec![kept; COLUMNS / 2],
                "{first}: a join"
            );
        }
    }

    /// After the first join, each column is the join of a pending column
    /// with the next first column.  That join has the rule and the order
    /// of a join of a pair: the pending column is first.
    #[test]
    fn a_pending_column_joins_as_the_first_of_a_pair() {
        let plain = (-0.5_f32, 0.5_f32);
        let mut overview = GrowingOverview::new();
        // 4,098 first columns: one join, and no pending column.
        overview.put_columns(&vec![plain; COLUMNS + 2]);
        assert_eq!(overview.column_frames(), 512);
        assert_eq!(overview.columns().len(), COLUMNS / 2 + 1);
        for (pending, next, want, when) in JOINS {
            overview.put_columns(&[pending]);
            overview.put_columns(&[next]);
            let made = *overview.columns().last().expect("a column");
            assert_eq!(pair_bits(made), pair_bits(want), "{when}");
        }
        assert_eq!(overview.columns().len(), COLUMNS / 2 + 1 + JOINS.len());
    }

    /// From join 2, the column that becomes whole at a join has more than
    /// one first column.  It stays pending with each of them, as the first
    /// half of the next column.
    #[test]
    fn a_pending_column_keeps_its_first_columns_across_a_join() {
        let plain = (-0.5_f32, 0.5_f32);
        let loud = (-0.9_f32, 0.9_f32);
        for join in 2..=4_u32 {
            // The first columns in a column before and after the join.
            let (before, after) = (1_usize << (join - 1), 1_usize << join);
            for loud_at in 0..before - 1 {
                let mut overview = GrowingOverview::new();
                overview.put_columns(&vec![plain; COLUMNS * before]);
                assert_eq!(overview.columns().len(), COLUMNS, "join {join}");
                let next: Vec<(f32, f32)> = (0..after)
                    .map(|first| if first == loud_at { loud } else { plain })
                    .collect();
                overview.put_columns(&next);
                let when = format!("join {join}, the loud column at {loud_at}");
                assert_eq!(
                    overview.column_frames(),
                    PEAK_COLUMN_FRAMES * after,
                    "{when}"
                );
                assert_eq!(overview.columns().len(), COLUMNS / 2 + 1, "{when}");
                assert_eq!(overview.columns()[COLUMNS / 2], loud, "{when}");
            }
        }
    }

    /// No user does this.  The open column of `put` stays open, and the
    /// columns of `put_columns` go after the whole ones.
    #[test]
    fn put_columns_with_an_open_column_keeps_the_column_open() {
        let (left, right) = (noise(512, 17), noise(512, 18));
        let want = reference(&left, &right, 256);
        let given = (-0.5, 0.5);
        let mut overview = GrowingOverview::new();
        overview.put(&left[..356], &right[..356]);
        overview.put_columns(&[given]);
        assert_eq!(
            column_bits(overview.columns()),
            column_bits(&[want[0], given])
        );
        overview.put(&left[356..511], &right[356..511]);
        assert_eq!(
            overview.columns().len(),
            2,
            "the open column has 255 frames"
        );
        overview.put(&left[511..], &right[511..]);
        assert_eq!(
            column_bits(overview.columns()),
            column_bits(&[want[0], given, want[1]])
        );
        assert_eq!(overview.frames(), 3 * 256);
    }

    #[test]
    #[should_panic(expected = "the sides of a block differ")]
    fn a_growing_overview_refuses_sides_of_different_lengths() {
        GrowingOverview::new().put(&[0.0; 3], &[0.0; 2]);
    }

    /// The stem worker sends the whole columns of a stem, then its open
    /// column.  The lane counts the open column as 256 frames.
    #[test]
    fn an_open_column_from_the_worker_counts_as_a_whole_column() {
        let frames = 256 * 10 + 100;
        let (left, right) = (noise(frames, 19), noise(frames, 20));
        let mut peaks = PeakColumns::new();
        let whole: Vec<(f32, f32)> = (0..frames)
            .filter_map(|i| peaks.push(left[i], right[i]))
            .collect();
        let open = peaks.open().expect("an open column of 100 frames");
        let mut overview = GrowingOverview::new();
        overview.put_columns(&whole);
        overview.put_columns(&[open]);
        assert_eq!(overview.frames(), 256 * 11);
        assert_eq!(overview.frames() - frames, 156);
        assert_eq!(overview.columns().len(), 11);
        assert_eq!(pair_bits(overview.columns()[10]), pair_bits(open));
    }

    #[test]
    fn put_frame_of_each_frame_equals_put() {
        let frames = 4_097 * 256 + 300;
        let (left, right) = (noise(frames, 21), noise(frames, 22));
        let want = grown(&left, &right, 4_096);
        let mut got = GrowingOverview::new();
        for i in 0..frames {
            got.put_frame(left[i], right[i]);
        }
        assert_eq!(got.column_frames(), 512, "the signal passes a join");
        assert_eq!(got.columns().len(), frames / 512);
        assert!(column_bits(got.columns()) == column_bits(want.columns()));
        assert_eq!(got.frames(), want.frames());
    }
}

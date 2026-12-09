//! The overview of a lane: the waveform that the app draws.  It is
//! [`COLUMNS`] columns at most, each the lowest and the highest sample of
//! both channels in its part of the lane.  The app draws it again at the
//! width of each pixel.
//!
//! [`lane_columns`] makes it from two whole channels.  [`OverviewBuilder`]
//! makes the same columns and scale from blocks of any size, when it knows
//! the frames first, so a decode does not hold the song to make them.
//!
//! [`PeakColumns`] makes columns of a fixed size, [`GROWING_COLUMN_FRAMES`]
//! frames, one frame at a time.  [`GrowingOverview`] makes the columns of a
//! lane whose length is not known, from frames, blocks or such columns.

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
/// `dsp::biggest`.  A silent lane has the scale 1.  [`lane_columns`],
/// [`OverviewBuilder`] and [`GrowingOverview`] use it.  So does a reader of
/// an overview file, which holds only the columns.
pub fn overview_scale(cols: &[(f32, f32)]) -> f32 {
    let magnitudes: Vec<f32> = cols.iter().map(|(lo, hi)| lo.abs().max(hi.abs())).collect();
    let loudest = if magnitudes.is_empty() {
        0.0
    } else {
        dsp::biggest(&magnitudes)
    };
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
            if self.open.frames == self.column {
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

/// The frames in each column that [`PeakColumns`] gives, and in each column
/// of a [`GrowingOverview`] before its first join.
pub const GROWING_COLUMN_FRAMES: usize = 256;

/// Makes columns of [`GROWING_COLUMN_FRAMES`] frames from the frames of a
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
        let whole = open.frames == GROWING_COLUMN_FRAMES;
        self.open = if whole { OpenColumn::EMPTY } else { open };
        if whole { open.column() } else { None }
    }

    /// The open column, or `None` when it has no frames.
    pub fn open(&self) -> Option<(f32, f32)> {
        self.open.column()
    }

    /// The frames of the open column: 0 to `GROWING_COLUMN_FRAMES - 1`.
    pub fn open_frames(&self) -> usize {
        self.open.frames
    }
}

impl Default for PeakColumns {
    fn default() -> PeakColumns {
        PeakColumns::new()
    }
}

/// Makes the overview of a lane whose length is not known, from frames,
/// blocks or columns of [`GROWING_COLUMN_FRAMES`] frames.  It holds whole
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
}

impl GrowingOverview {
    pub fn new() -> GrowingOverview {
        GrowingOverview {
            columns: Vec::with_capacity(COLUMNS),
            firsts_in_column: 1,
            pending: None,
            peaks: PeakColumns::new(),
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

    /// Takes the next columns of [`GROWING_COLUMN_FRAMES`] frames.  It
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

    /// The frames of each column: [`GROWING_COLUMN_FRAMES`] times a power
    /// of two.
    pub fn column_frames(&self) -> usize {
        GROWING_COLUMN_FRAMES * self.firsts_in_column
    }

    /// The frames that `columns()` holds.
    pub fn frames(&self) -> usize {
        self.columns.len() * self.column_frames()
    }

    /// The scale of `columns()`, as [`overview_scale`] gives it.  Each call
    /// reads each column, and allocates one `f32` for each column.
    pub fn scale(&self) -> f32 {
        overview_scale(&self.columns)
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

/// The frames after the last whole column: their count, and the lowest and
/// the highest sample of each side.
#[derive(Clone, Copy)]
struct OpenColumn {
    frames: usize,
    left: (f32, f32),
    right: (f32, f32),
}

impl OpenColumn {
    const EMPTY: OpenColumn = OpenColumn {
        frames: 0,
        left: (0.0, 0.0),
        right: (0.0, 0.0),
    };

    /// The open column with one more frame.  It uses the comparisons of
    /// `dsp::peaks`, so a NaN has the same effect.
    fn with(self, left: f32, right: f32) -> OpenColumn {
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

    /// The column of the two sides, as `lane_columns` joins them, or `None`
    /// when it has no frames.
    fn column(self) -> Option<(f32, f32)> {
        (self.frames > 0).then(|| (self.left.0.min(self.right.0), self.left.1.max(self.right.1)))
    }
}

/// The column of two columns that are side by side, `first` before `next`.
/// A NaN in `first` stays, and a NaN in `next` is ignored.
fn join(first: (f32, f32), next: (f32, f32)) -> (f32, f32) {
    (lower(first.0, next.0), higher(first.1, next.1))
}

fn lowest_and_highest((low, high): (f32, f32), x: f32) -> (f32, f32) {
    (lower(low, x), higher(high, x))
}

/// The comparison of `dsp::peaks` for the lowest sample.
fn lower(first: f32, next: f32) -> f32 {
    if next < first { next } else { first }
}

/// The comparison of `dsp::peaks` for the highest sample.
fn higher(first: f32, next: f32) -> f32 {
    if next > first { next } else { first }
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
            let want = reference(&left, &right, GROWING_COLUMN_FRAMES);
            let whole = frames / GROWING_COLUMN_FRAMES;
            let mut peaks = PeakColumns::new();
            let got: Vec<(usize, (f32, f32))> = (0..frames)
                .filter_map(|i| peaks.push(left[i], right[i]).map(|column| (i, column)))
                .collect();
            let (at, columns): (Vec<usize>, Vec<(f32, f32)>) = got.into_iter().unzip();
            let last_frames: Vec<usize> =
                (1..=whole).map(|k| k * GROWING_COLUMN_FRAMES - 1).collect();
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
                frames % GROWING_COLUMN_FRAMES,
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
            let want = reference(&left, &right, GROWING_COLUMN_FRAMES);
            let whole = frames / GROWING_COLUMN_FRAMES;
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
        let firsts: usize = (1 << 27) / GROWING_COLUMN_FRAMES;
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
        let known = [(-0.25, 0.125), (-0.5, 0.25), (0.0, 0.25)];
        assert_scale(&lane(&known), 2.0, "a loudest magnitude of 0.5");

        let (before, after) = across_a_join(|i| if i == 100 { (-0.8, 0.4) } else { (-0.1, 0.1) });
        assert_eq!(before.columns().len(), COLUMNS);
        assert_scale(&before, 1.0 / 0.8, "the loudest in the first half");
        assert_eq!(after.columns().len(), COLUMNS / 2);
        assert_scale(&after, 1.0 / 0.8, "the loudest in the first half, joined");

        // The join of columns 2 and 3 keeps the NaN and drops the 0.9.
        let (before, after) = across_a_join(|i| match i {
            2 => (f32::NAN, f32::NAN),
            3 => (-0.9, 0.9),
            _ => (-0.5, 0.5),
        });
        assert_scale(&before, 1.0 / 0.9, "a NaN column before the loudest");
        assert_scale(&after, 2.0, "a NaN column joined with the loudest");

        // `dsp::biggest` starts with column 0, and no value is above a NaN.
        let (before, after) = across_a_join(|i| match i {
            0 => (f32::NAN, f32::NAN),
            _ => (-0.5, 0.5),
        });
        assert_scale(&before, 1.0, "a NaN in column 0");
        assert_scale(&after, 1.0, "a NaN in column 0, joined");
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

    #[test]
    fn a_join_keeps_a_nan_of_the_first_column_only() {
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
            _ => (-0.5, 0.5),
        });
        let want = [
            (nan, nan),
            (-0.25, 0.25),
            (nan, 0.6),
            (-0.3, 0.9),
            (-0.5, 0.5),
        ];
        assert_eq!(after.columns().len(), COLUMNS / 2);
        assert_eq!(column_bits(&after.columns()[..5]), column_bits(&want));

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
        let mut from_columns = GrowingOverview::new();
        from_columns.put_columns(&firsts);
        let from_signal = grown(&left, &right, 7_919);
        assert_eq!(from_signal.columns().len(), COLUMNS / 2);
        assert!(column_bits(from_signal.columns()) == column_bits(from_columns.columns()));
        let joined = from_signal.columns();
        assert!(
            joined[3].0.is_nan() && joined[3].1.is_nan(),
            "column 6 stays"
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
    /// with the next first column.  That join has the order of a join of a
    /// pair: the pending column is first.
    #[test]
    fn a_pending_column_is_the_first_of_its_join() {
        let plain = (-0.5_f32, 0.5_f32);
        let nan = (f32::NAN, f32::NAN);
        let pairs = [
            (nan, (-0.7, 0.7), nan, "a NaN in the pending column stays"),
            (
                (-0.25, 0.25),
                nan,
                (-0.25, 0.25),
                "a NaN after it is ignored",
            ),
            ((0.0, 0.0), (-0.0, -0.0), (0.0, 0.0), "0.0 stays"),
            ((-0.0, -0.0), (0.0, 0.0), (-0.0, -0.0), "-0.0 stays"),
        ];
        let mut overview = GrowingOverview::new();
        // 4,098 first columns: one join, and no pending column.
        overview.put_columns(&vec![plain; COLUMNS + 2]);
        assert_eq!(overview.column_frames(), 512);
        assert_eq!(overview.columns().len(), COLUMNS / 2 + 1);
        for (pending, next, want, when) in pairs {
            overview.put_columns(&[pending]);
            overview.put_columns(&[next]);
            let made = *overview.columns().last().expect("a column");
            assert_eq!(pair_bits(made), pair_bits(want), "{when}");
        }
        assert_eq!(overview.columns().len(), COLUMNS / 2 + 1 + pairs.len());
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
                    GROWING_COLUMN_FRAMES * after,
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

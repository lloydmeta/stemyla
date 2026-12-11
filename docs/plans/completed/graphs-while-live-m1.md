# Waveforms while a capture grows, M1: the growing overview (engine)

## Purpose

M1 of `docs/plans/completed/graphs-while-live.md`.  A growing song has no known length, so `engine::overview::OverviewBuilder` cannot make its waveform.  After M1, `engine::overview` has a type that makes the waveform of a lane whose length is not known.  It also has a type that makes peak columns of a fixed size from blocks.  M2 to M5 use the two types from the page and from the stem worker.  M1 changes no behaviour of the app.

## Context and orientation

Terms:

* Column: a pair `(low, high)`, the lowest and the highest sample of both channels in its frames.
* First column: a column of `GROWING_COLUMN_FRAMES` frames.
* Whole column: a column that holds each of its frames.
* Open column: the frames after the last whole column.
* Join: two columns that are side by side become one column.

The state at `e011719`:

* `engine/src/overview.rs` has `COLUMNS` (4,096), `column_frames`, `column_count`, `lane_columns`, `overview_scale` and `OverviewBuilder`.
* `OverviewBuilder::new(frames)` needs the frames first.  Its `put` keeps the lowest and the highest sample of each side.  It compares with `<` and `>`, as `dsp::peaks` does (`lowest_and_highest`).  Its `close` joins the two sides with `f32::min` and `f32::max`.
* `overview_scale(cols)` gives 1 / the loudest magnitude, or 1 for a silent lane.
* The longest growing song has `app::listen::LIMIT_FRAMES` frames, 2^27.  `engine` cannot name that constant (LAYER-1), so a test writes `1 << 27`.

The later users:

* M2, the page: gives the samples of each block of the capture to one `GrowingOverview`.  The block in `on_block` (`app/src/listen/web.rs`, `State::scan`) is interleaved, so the page gives one frame at a time, with `put_frame`.
* M3, the stem worker: makes first columns from each segment of a stem with `PeakColumns`.  The peaks come from the 16-bit values of the file (`pcm16` in `worker/src/web.rs`), which the worker makes one sample at a time.  So the worker gives one frame at a time, with `push`.  It sends the whole columns with `stored`.  It sends the open column with the last `stored`.
* M4 and M5, the page: give the columns of each `stored` to one `GrowingOverview` for each stem, with `put_columns`.

## Plan of work

Each new test fails first, on an assert.  Write the test against a body that compiles and gives a wrong value, such as no columns.  Record the failed assert of each test in Progress.

The change is in `engine/src/overview.rs` only, with its tests in the same file, and `docs/ARCHITECTURE.md`.  No new public module and no new crate.  If the file's tests grow too long for one file, the tests of the two new types can go in `engine/src/overview/tests.rs`.

### Step 1: `PeakColumns`

```rust
pub const GROWING_COLUMN_FRAMES: usize = 256;

pub struct PeakColumns { /* the open column: its frames, and (low, high) of each side */ }

impl PeakColumns {
    pub fn new() -> PeakColumns;
    /// Takes the next frame.  Gives the column, if the frame makes it whole.
    pub fn push(&mut self, left: f32, right: f32) -> Option<(f32, f32)>;
    /// The open column, or `None` when it has no frames.
    pub fn open(&self) -> Option<(f32, f32)>;
    /// The frames of the open column: 0 to `GROWING_COLUMN_FRAMES - 1`.
    pub fn open_frames(&self) -> usize;
}
```

* `push` is the only way in.  A caller with interleaved samples, or with samples that it converts one at a time, makes no copy of the block (MEM-1).  The type has no `put` of a block, because no milestone has a user for it.
* Each of the two types also has `impl Default`, which calls `new()` (`clippy::new_without_default`).
* `push` uses the comparisons of `OverviewBuilder`: `lowest_and_highest` for each side, then `min` and `max` of the two sides.  Share that code with `OverviewBuilder`; do not write it twice.
* `open_frames()` lets the worker and the tests state the frames of the open column.
* The implementer can change a name or a signature when a test shows a need.  Record each change in the Decision log.

### Step 2: `GrowingOverview`

```rust
pub struct GrowingOverview { /* see below */ }

impl GrowingOverview {
    pub fn new() -> GrowingOverview;
    /// Takes the next frame of samples.
    pub fn put_frame(&mut self, left: f32, right: f32);
    /// Takes the next block of samples.
    pub fn put(&mut self, left: &[f32], right: &[f32]);
    /// Takes the next first columns.
    pub fn put_columns(&mut self, columns: &[(f32, f32)]);
    /// The whole columns, each of `column_frames()` frames: at most `COLUMNS`.
    pub fn columns(&self) -> &[(f32, f32)];
    /// The frames of each column: `GROWING_COLUMN_FRAMES` times a power of two.
    pub fn column_frames(&self) -> usize;
    /// The frames that `columns()` holds: `columns().len() * column_frames()`.
    pub fn frames(&self) -> usize;
    /// `overview_scale(columns())`.
    pub fn scale(&self) -> f32;
}
```

The rules:

* It holds the whole columns of the current column size, at most `COLUMNS`.  It also holds one pending column: the join of the first columns after the last whole column, with their count.  For `put`, it also holds one `PeakColumns`.
* `put_frame` gives the frame to `PeakColumns::push`, and takes a whole first column as `put_columns` does.  `put` calls `put_frame` for each frame, and asserts that the two sides have the same length.  So the type needs no scratch buffer.
* When a column becomes whole and the type holds `COLUMNS` columns, it joins each pair of columns first.  Then it holds `COLUMNS / 2` columns, and the column size doubles.  The new column becomes the first half of the pending column.  So join `n` comes at first column 4,097 x 2^(n-1), and the type holds exactly 2,048 columns just after a join.
* To empty a lane, the user makes a new one with `new()` (M4, a failure of the stems).
* The join of `(a, b)`, with `a` first: the low is `b.low` if `b.low < a.low`, else `a.low`.  The high is `b.high` if `b.high > a.high`, else `a.high`.  These are the comparisons of `lowest_and_highest`.
* `columns()` holds whole columns only.  The pending column and the open column do not show.  They are less than one column, which is less than 1/2048 of the lane after the first join.  Before the first join, they are less than 256 frames (5.8 ms).  So the missing part is smaller than a pixel of a lane, and the type needs no partial column.
* `put_columns` counts each column that it gets as a whole first column.  The worker's last, open column (M3) thus counts as 256 frames.  `frames()` can then pass the frames of the stem by at most 255.  M4 draws to the smaller of `frames()` and the ready count, so no frame after the stem shows.
* A lane uses `put` or `put_columns`.  If `put_columns` comes while the `PeakColumns` of `put` has an open column, the open column stays open, and the new columns go after the whole ones.  No user does this.  It does not panic, because a panic in the page stops the app.
* `scale()` is `overview_scale(columns())` (decision 2 of the plan).  It keeps no running value: a running maximum is wrong with a NaN, since a join can remove a NaN column or keep it.  `overview_scale` allocates 16 kB for each call, so a painter (M2) reads it once for each frame that it draws, or keeps it until the columns change.
* Memory: one lane holds at most 4,096 pairs, 32 kB.  Seven lanes hold about 230 kB (MEM-4).  Reserve `COLUMNS` pairs in `new()`, so the `Vec` never grows.  A test asserts that the pointer and the capacity of `columns()` do not change across the joins.

The value of `GROWING_COLUMN_FRAMES`, 256:

* A capture of 10 s has 441,000 frames, so 1,722 columns of 256 frames.  That is more than the pixels of a lane on a phone (about 400) and about the pixels of a lane on a desktop.
* A capture of 3 s has 516 columns.  A value of 512 gives 258 columns for 3 s, fewer than the pixels of a phone's lane.  A value of 128 doubles the peaks on the wire (M3) for no pixel that shows after 5 s.
* The first join comes at 4,097 x 256 frames, 23.8 s.
* A segment of a stem of about 8 s gives about 1,380 pairs, 11 kB for each stem in a `stored` (M3).
* 2^27 frames are 2^19 first columns.  The last column size is 32,768 frames, and the lane then holds exactly 4,096 columns.

A NaN:

* At the first column size, a NaN has the effect that it has in `OverviewBuilder`, bit for bit, because `PeakColumns` uses the same code.
* For some signals with a NaN, a column after a join does not equal that of an `OverviewBuilder` of the doubled size.  Example: the left side of a doubled column starts with a NaN, and the right side has none.  `OverviewBuilder` keeps the NaN on the left for the whole column, so the column has the lows of the right side only.  The join has the low of the second half's left side too.  An exact match needs the columns of each side apart, which the peaks on the wire (M3) do not have.
* So the rule after a join is the join rule above: a NaN in `a` stays, and a NaN in `b` is ignored.  Two tests pin it: one for a join of a pair, and one for the join of the pending column with the next first column.
* A column of 4 or more first columns can have two results for the same first columns with a NaN.  The pending column joins the first columns from the left, one at a time.  A join of whole columns joins two halves.  With the first columns `a`, `b`, a NaN column and `d`, the first way counts `d`, and the second does not.  The plan accepts this.
* The stems are 16-bit values, so only a capture's block can hold a NaN.
* The team leader gives the orchestrator the text for the plan's M1 acceptance line on NaN.

### Step 3: the doc

`docs/ARCHITECTURE.md`, the `engine` bullet: after the sentence on `engine::overview`, say that it also makes the columns of a lane of unknown length (`GrowingOverview`) and peak columns of a fixed size (`PeakColumns`).  The module doc of `engine/src/overview.rs` names the two types (DOC-1).

### Acceptance

`cargo test -p engine overview` passes, with these tests, each of which failed first on an assert:

1. `PeakColumns`: the signals are noise of 0, 1, 255, 256, 257 and 100,003 frames.  The columns that `push` of each frame gives equal, bit for bit, those of a reference.  The reference is `dsp::peaks(left, 256)` and `dsp::peaks(right, 256)` joined as `lane_columns` joins them, without a last, shorter column.  `open()` equals that last, shorter column, or `None`.  `open_frames()` equals `frames % 256`.
2. `GrowingOverview::put`, before a join: the same signals go in blocks of 1, 7, 4,096, 131,072 and the whole signal.  They give the reference's whole columns, `column_frames()` of 256 and `frames()` of the whole columns.
3. `GrowingOverview::put`, after each join: noise of 4,097 x 256 x 4 + 777 frames passes 3 joins.  In blocks of 7,919 and of 131,072, after each block, the columns equal the first whole columns of the reference with the column size `column_frames()`.  The test makes the 4 references (256 to 2,048) once.  At the end, `column_frames()` is 2,048.  A second part gives `put_columns` one column at a time: for join `n` of 1 to 3, the count is 4,096 after first column 4,097 x 2^(n-1) - 1, and 2,048 after the next, with the column sizes 512, 1,024 and 2,048.  The pointer and the capacity of `columns()` never change, and the capacity is `COLUMNS`.
4. `put_columns` equals `put`: the columns of `PeakColumns` over a signal, given to `put_columns` in slices of 1, 5 and all, give the `columns()`, `column_frames()`, `frames()` and `scale()` that `put` of the signal gives.  The signal passes 2 joins.
5. The bound: `put_columns` of 2^19 first columns (the columns of `1 << 27` frames), in slices of 1,000, never gives more than `COLUMNS` columns, at each slice.  At the end, `column_frames()` is 32,768 and `frames()` is `1 << 27`.  After 127 more columns, nothing changes.  After 128 more, it has 2,048 columns of 65,536 frames, with no panic.
6. The scale: `scale()` equals `overview_scale(columns())` bit for bit, with no column (1), a silent lane (1), a lane of level 1e-7, and before and after a join where the loudest column is in the first half.  A known lane, with a loudest magnitude of 0.5, gives 2.  Two NaN cases across a join, each with its value by hand.  Case 1: `(NaN, NaN)` and `(-0.9, 0.9)` are columns 2 and 3, and each other column is `(-0.5, 0.5)`.  The scale is 1 / 0.9 before the join and 2 after it.  Case 2: column 0 is `(NaN, NaN)`, and the scale is 1 before and after the join.
7. A NaN: at the first size, a signal with a NaN at the start of a column, in a column and on one side only gives the columns of an `OverviewBuilder`-equal reference, bit for bit.  For the join, a test gives `put_columns` hand-made columns: a NaN in the first of a pair stays, and a NaN in the second is ignored.  A signal can make only a `(NaN, NaN)` column, from a NaN at the first frame of the column on both sides.  The same test gives `put` such a signal across a join, and gets the columns that `put_columns` gets.
8. A signed zero: 0.0 then -0.0, and the reverse, in one column keep the first, as the test `a_signed_zero_keeps_the_first_of_equal_samples` shows for `OverviewBuilder`.  The test uses the same signal on the two sides, as that test does.  The join of two columns that differ only in the sign of zero keeps the first.
9. `put_columns` while `put` has an open column does not panic, and the next whole columns follow the rule above.
10. `GrowingOverview::put` with sides of different lengths panics (`#[should_panic]` with the message).  This test fails first on "did not panic", not on an assert.
11. The worker's pattern (M3): the whole columns of a signal of 256 x 10 + 100 frames, then its open column, go to `put_columns`.  Then `frames()` is 256 x 11, which passes the signal by 156 frames, and the last column equals the open column.
12. `put_frame` of each frame of a signal gives the `columns()` that `put` of the signal gives, across a join.
13. The pending join (`a_pending_column_is_the_first_of_its_join`, from review round 1): after 4,098 first columns, 4 pairs of first columns each make one column.  A NaN in the first of a pair stays, and a NaN in the second is ignored.  Of 0.0 and -0.0, the first stays, in each order.  The test passed at once, and failed with the two columns of the pending join in the reverse order.
14. The pending column across a join (`a_pending_column_keeps_its_first_columns_across_a_join`, from review round 3): for joins 2 to 4, a loud first column is in the column that becomes whole at the join.  The next whole column holds the loud column.  The test passed at once, and failed when the pending column kept only its newest first column.

Also:

* `cargo test -p engine` passes (engine alone).
* `cargo run -p xtask -- check --tier push` passes.
* `cargo mutants` of the review round finds no missed mutant in the two types, or each one gets a test.

## Validation and acceptance

* `cargo test -p engine overview`: each test of "Acceptance" passes.
* `cargo clippy --workspace --all-targets -- -D warnings` and the wasm32 clippy line of `CLAUDE.md` pass: `engine` compiles for the page and the workers.
* `cargo run -p xtask -- check --tier push` passes.
* `git diff --stat e011719..HEAD` names only `engine/`, `docs/` and no other folder.

## Idempotence and recovery

Each step is one signed commit, or two, on `graphs/while-live`.  A session that resumes reads Progress below.  The two types have no user before M2, so a revert of M1's commits breaks nothing.

## Progress

* [x] Step 1: `PeakColumns`, with test 1.  Done 2026-12-09.  The first failed assert, with bodies that give no column:
  * Test 1, `peak_columns_give_the_columns_of_256_frames`: "1 frames: the open column", `None` for a column.
* [x] Step 2: `GrowingOverview`, with tests 2 to 12.  Done 2026-12-09.  The first failed assert of each test, with bodies that give no column, 256 frames for a column and the scale 1:
  * Test 2, `a_growing_overview_gives_the_whole_columns_before_a_join`: the columns of 256 frames, none for 1.
  * Test 3, `each_join_gives_the_whole_columns_of_the_doubled_size`: "7919 frames by 7919", 0 columns for 30.
  * Test 4, `put_columns_of_peak_columns_equals_put`: "the signal passes 2 joins", 256 frames for 1,024.
  * Test 5, `the_longest_growing_song_fills_4096_columns`: "at 2^27 frames", 256 frames for 32,768.
  * Test 6, `the_scale_of_a_growing_overview_is_the_overview_scale`: "a loudest magnitude of 0.5", the scale 1 for 2.
  * Test 7, `a_nan_at_the_first_size_has_the_effect_of_the_block_overview`: 0 columns for 4,096.
  * Test 7, `a_join_keeps_a_nan_of_the_first_column_only`: 0 columns for 2,048.
  * Test 8, `a_signed_zero_keeps_the_first_in_a_column_and_in_a_join`: no column for 2.
  * Test 9, `put_columns_with_an_open_column_keeps_the_column_open`: no column for 2.
  * Test 10, `a_growing_overview_refuses_sides_of_different_lengths`: "test did not panic as expected".
  * Test 11, `an_open_column_from_the_worker_counts_as_a_whole_column`: 0 frames for 2,816.
  * Test 12, `put_frame_of_each_frame_equals_put`: "the signal passes a join", 256 frames for 512.
* [x] Step 3: the doc.  Done 2026-12-09.
* [x] `check --tier push` passes.  Done 2026-12-09: 12 lines passed.  `cargo test -p engine` and `cargo build -p xtask` pass too.
* [x] The review rounds.  Done 2026-12-09: 4 rounds, and the stop rule of decision 0024 holds at round 4.
  * 2026-12-09: round 1, at `e97d4d2`.  2 confirmed should-fix, both weak tests (the order of the pending join; the size of the reserve), and 8 nits.  The round fixed all but one nit, which has no fix at `HEAD`.  Mutants: 147 tested, 0 missed.
  * 2026-12-09: round 2, at `9cdfbdd`.  No blocker and no should-fix; 3 nits on this plan, all fixed.  Mutants: none in the diff.
  * 2026-12-09: round 3, at `358e92e`.  1 confirmed should-fix, a weak test (the pending column across join 2 and later), fixed with test 14.  1 nit on the parent plan, sent to the orchestrator as a diff.  Mutants: none in the diff.
  * 2026-12-09: round 4, at `ba732d4`, with the late rule.  No findings.  Mutants: none in the diff.  It is the last round.

## Surprises and discoveries

* 2026-12-09: a join cannot give the NaN effect of an `OverviewBuilder` of the doubled column size for each signal (see "A NaN").  The plan's M1 line "A NaN has the effect that it has in `OverviewBuilder`" holds at the first column size only.
* 2026-12-09: the first test 12 asked for 2,048 columns from a signal of 4,097 x 256 + 300 frames.  The signal has 4,098 first columns, so 2,049 columns.  The test now asks for `frames / 512` columns.
* 2026-12-09: `xtask check --tier commit` takes about 7 minutes for a change in `engine/`, since it tests `app`, `decode-worker`, `engine` and `xtask`.

## Decision log

* 2026-12-09, agent (team leader): `GROWING_COLUMN_FRAMES` is 256.  Reason: 1,722 columns for a capture of 10 s, and 11 kB of peaks for each stem in a `stored`; see "The value of `GROWING_COLUMN_FRAMES`".
* 2026-12-09, agent (team leader): the small type is `PeakColumns`, not a function `peaks_of` with a `carry` argument.  Reason: the open column is state, and M3 reads it at the last `stored`.
* 2026-12-09, agent (team leader): `columns()` holds whole columns only, and `frames()` counts them.  Reason: the part that is not whole is smaller than a pixel, and a partial column needs more state.
* 2026-12-09, agent (team leader), from the plan review: the two types take one frame at a time (`push`, `put_frame`), and `PeakColumns` has no `put` of a block.  Reason: the capture's block is interleaved, and the worker makes 16-bit values one sample at a time; a slice API forces a copy of each block.
* 2026-12-09, agent (team leader), from the plan review: `scale()` keeps no running value.  Reason: a running maximum is wrong with a NaN.
* 2026-12-09, agent (team leader): after a join, a NaN follows the join rule, not `OverviewBuilder` of the doubled size.  Reason: the exact match needs each side's columns, which the wire of M3 does not carry.
* 2026-12-09, agent (team leader), review round 1: a column of 4 or more first columns with a NaN can differ between the pending path and a join of whole columns.  The plan accepts it.  Reason: only a capture's block can hold a NaN, and one rule for the two paths needs more pending state, one column for each power of two.
* 2026-12-09, agent (implementer): no public name or signature of the plan changed.
* 2026-12-09, agent (implementer): the shared code is a private `OpenColumn`, with `with(left, right)` and `column()`.  `OverviewBuilder` and `PeakColumns` each hold one.  Reason: the two types then use one copy of the comparisons and of the join of the two sides.
* 2026-12-09, agent (implementer): `lowest_and_highest` and the private `join` of two columns both use two new private functions, `lower` and `higher`.  Reason: the join rule then is the comparisons of `lowest_and_highest` in the code, not only in the text.
* 2026-12-09, agent (implementer): test 7 is two tests, one for the first column size and one for the join.  Reason: each test then has one cause of failure.
* 2026-12-09, agent (implementer): the tests stay in `engine/src/overview.rs`.  Reason: no check asked for a second file.
* 2026-12-09, agent (implementer): the tests read the capacity from the private field `columns`.  Reason: a slice does not give its capacity, and the plan has no public reader for it.

## Outcomes and retrospective

Written 2026-12-09.

Achieved:

* `engine::overview` has `GROWING_COLUMN_FRAMES` (256), `PeakColumns` and `GrowingOverview`, with 15 new tests.  `cargo test -p engine overview` passes 21 tests.
* `OverviewBuilder` shares its comparisons with the two types (`OpenColumn`), and gives the same columns and scale as before.
* `docs/ARCHITECTURE.md` and the module doc name the two types.
* The review had 4 rounds.  The code of the two types did not change in a round.  Three confirmed findings were weak tests, and each got a test that failed first with its mutant.

Not achieved, or left for later:

* `scale()` allocates 16 kB for each call.  M2's painter must read it once for each draw, or keep it until the columns change.
* A column of 4 or more first columns with a NaN can differ between the pending path and a join of whole columns.  The plan accepts it (Decision log).
* A mutant at `overview_scale` (`>` to `>=`), in code that this branch does not change, passes the tests.  The orchestrator lists it in the PR.

To do differently:

* `cargo-mutants` does not swap operands, change a reserve or drop a carried value.  For a type with state across calls, write a test with hand-made values for each path of the state before the first review round.
* A step that makes the parent plan wrong gives a step checkpoint before its commit, so the parent plan changes in the same commit (finding 1-6).
* The plan review caught the two largest design faults (a slice API that forced copies, and wrong join numbers) before any code.  Keep its 2 rounds.

# Waveforms while a capture grows, M3: the worker sends the peaks of each stem with `stored`

## Purpose

M3 of `docs/plans/completed/graphs-while-live.md`.  Today, a `stored` reply says only how many frames each stem file holds.  After M3, each `stored` also carries the peaks of the new frames of each stem.  M4 and M5 draw the waveforms of the stems from these peaks, with no read of a stem file.  M3 changes the wire (`protocol/`), the stem worker (`worker/`) and `xtask e2e stored-stems`.  The page does not use the peaks until M4, so M3 changes nothing that a user sees.  M3 also moves `PeakColumns` from `engine` to `stem-protocol`, so the worker and the page use one code.  With the move, it makes four repairs of M1 and M2 (Step 1).

## Context and orientation

Terms:

* Column, first column, whole column, open column: as `docs/plans/completed/graphs-while-live-m1.md` defines them.  A first column has 256 frames: `GROWING_COLUMN_FRAMES` of `engine` before Step 1, `PEAK_COLUMN_FRAMES` of `stem-protocol` after it.
* Peaks of a stem: its first columns, in the order of its frames.
* Storage path: a separation with a session.  The worker writes each stem to `<session>/stems/<file>.part` and sends `stored`.  A capture's job and a job of a stored mix are on it.
* Memory path: a separation with no session.  The worker sends `segment` with the samples, and no `stored`.
* Last `stored`: the `stored` after which each stem file holds each frame of the song.

The state at `65d76c6`:

* `protocol/src/lib.rs`: `Reply::Stored { frames, len, stems }`.  `Reply::to_js` is the one encoder and `Reply::from_js` the one decoder (PROTO-1).  The module doc at the top gives the wire text.  `protocol/tests/web.rs` has the round trips, through `post` (a structured clone with its transfers).
* The wire has no version: `Alive` is `{type: "alive"}`, and TD-16 says "There is no version handshake".  The newest field before M3 is `behind` of `progress`.  Its rule: the decoder reads a missing `behind` as false, and nothing else changes.
* `worker/src/web.rs`: `emit(seg, song_len, writer)` calls `StemWriter::put(&seg)`, then sends `stored`.  `separate_chunks` (a song: a stored mix or two arrays, on the storage path or the memory path) and `capture::capture_chunks` (a capture) call it.  `pcm16(x)` gives the 16-bit value of a sample.
* `worker/src/web/stems.rs`: `StemWriter::put` makes the 16-bit values of each stem of a segment, one frame at a time, and writes them.
* `capture_chunks` (`worker/src/web/capture.rs`): `growing` is `d.needs().is_some()`.  While it is true, `len` is the known frames, and the song has no end yet.  After the end, `len` is `d.output_len()`, the final frames.
* The page reads a 16-bit sample `v` of a stem file as `v / 32768` (`engine::readahead::pcm16_to_f32`).
* The tests' `send` of the worker keeps each message, and no transfer list (`worker/src/web.rs`).
* `app/src/separator.rs` reads `Reply::Stored` in `onmessage`.  Tests of `app` make a `Reply::Stored` in `app/src/lib.rs`, `app/src/separator.rs`, `app/src/listen/web/tests/separate.rs` and `app/src/listen/web/tests/growing.rs`.
* `xtask/e2e/worker.js` gives each `stored` to `opts.stored`.  Only `e2e stored-stems` (`xtask/src/e2e.rs`) passes `opts.stored`: it keeps `frames`, `len` and `stems`.  `worker-check` and `weights` read no field of `stored`.  No script of `xtask` writes a `stored` by hand.

The state of M1 and M2 that Step 1 changes:

* `engine/src/overview.rs`: `GROWING_COLUMN_FRAMES` (256), `PeakColumns` and `GrowingOverview`.  `GrowingOverview` holds one `PeakColumns` for `put_frame` and `put`.  A private `OpenColumn` holds the comparisons, and `OverviewBuilder` and `PeakColumns` share it.
* `GrowingOverview::scale()` is `overview_scale(columns())`: it allocates 16 kB and reads each column on each call.  So M2 keeps the scale in `Link::original_scale`, a `Cell` that `Link::put_original` sets after each block (`app/src/listen/growing.rs`).
* The join of two columns, `join(first, next)`: a NaN in `first` stays, and a NaN in `next` is ignored.  This rule is not associative.  With the first columns `a`, `b`, a NaN column and `d`, the pending path gives the join of `a`, `b` and `d`, and a join of two whole columns gives the join of `a` and `b` only.  M1 accepted that.
* `app/src/listen.rs`: `put_kept(overview, kept)` gives each frame of a block to `GrowingOverview::put_frame`.  `Link::put_original` calls it.
* `docs/reviews/graphs-while-live-m2.md`: the nits 4-2, 4-4 and 5-2 are `reported, not fixed`.  Each is a doc comment in `app/src/listen.rs` or `app/src/listen/growing.rs`.

A fact that the parent plan and M1 did not see.  `stem-worker` cannot take `engine` as a normal dependency: LAYER-1 lets the page side and the worker side share only `stem-protocol`.  `the_page_and_the_worker_meet_only_through_stem_protocol` follows the normal edges, and fails such a dependency.  So the worker's shipped code cannot call `engine::overview::PeakColumns`.

The maintainer's choice, 2026-12-09 (decision 4 of the parent plan's "Decisions for the maintainer"): `PeakColumns` and the column size move to `stem-protocol`, so the worker and the page use one code.  The first milestone plan gave the worker its own code; the maintainer refused that.  The maintainer also asked for a repair of each similar choice of M1 and M2.  The orchestrator named four: one constant, a scale with no cost, one result of a join for the same first columns, and M2's three open nits.

How `engine` gets `PeakColumns` after the move.  The options, each checked against LAYER-1 and the layers table of `docs/ARCHITECTURE.md`:

* a) `engine` takes `stem-protocol`.  LAYER-1 allows it: `stem-protocol` is in a lower layer (Pure), and the page side and the worker side still share only `stem-protocol`.  The open column and its comparisons then exist one time, in `stem-protocol`: `PeakColumns` and `OverviewBuilder` both use them.  `GrowingOverview` keeps `put_frame` and `put`, and `app` does not change for the move.  The cost in `engine`: one row of the layers table, one line of `engine/Cargo.toml`, and the `engine` entry of `Cargo.lock`.  The cost in `xtask`: the graph fixture of `xtask/src/check.rs`, and `stem-protocol` as a normal dependency.  `stem-protocol` takes `js-sys`, `wasm-bindgen` and `web-sys` for each target.  So a native build of `engine` alone, and the native build of `xtask`, get them; `app` and `decode-worker` have them natively already.  The audio crate then depends on the crate of the wire.
* b) `engine` takes no new edge.  `GrowingOverview` keeps only `put_columns`, and `new` takes the first column size from its caller.  `app` gives each frame to a `stem_protocol::PeakColumns`, and each whole column to `put_columns`.  The cost: the open column and its comparisons exist in `engine` (for `OverviewBuilder`) and in `stem-protocol`, with a test of `app` that ties the two.  That is the kind of second code that the maintainer refused for the worker.  Also, 7 tests of M1 and `put_kept` of M2 change or move.
* c) A new shared crate, or the code in `dsp`.  LAYER-1 refuses a second crate that the two sides share, and DSP-1 refuses a type with methods in `dsp`.

The plan takes a).  Reasons: it is the only option with one code, and it is the smaller change.  The orchestrator leaned to b) before the plan review showed its second code, and chose a) at the step checkpoint (2026-12-09).  The PR lists the new edge for the maintainer.

## Plan of work

Each new test fails first, on an assert.  Write the test against a body that compiles and gives a wrong value, such as no peaks.  A test that moves with its code is not new: it passes before and after the move.  Record the failed assert of each new test in Progress.  Run `cargo run -p xtask -- check --tier commit` before each commit, and sign each commit (`git commit -S`).  Each step is one commit, but Step 1 is two: the move with the one constant, then the scale, the join and the nits.

No new crate.  One new module, `stem_protocol::peaks`, by the maintainer's choice, and one new edge, `engine` to `stem-protocol`.

### Step 1: one `PeakColumns`, in `stem-protocol`, and the repairs of M1 and M2

`protocol/src/peaks.rs`, a new module of pure Rust, with no JS type:

```rust
/// The frames of one peak column: of a `stored` reply, and of a first
/// column of a growing lane.
pub const PEAK_COLUMN_FRAMES: usize = 256;

/// The frames after the last whole column: their count, and the lowest
/// and the highest sample of each side.
#[derive(Clone, Copy)]
pub struct OpenColumn { /* private fields */ }

impl OpenColumn {
    pub const EMPTY: OpenColumn;
    /// The open column with one more frame.
    pub fn with(self, left: f32, right: f32) -> OpenColumn;
    /// The column of the two sides, or `None` when it has no frames.
    pub fn column(self) -> Option<(f32, f32)>;
    pub fn frames(self) -> usize;
}

pub struct PeakColumns { /* one OpenColumn */ }

impl PeakColumns {
    pub fn new() -> PeakColumns;
    /// Takes the next frame.  Gives the column, if the frame makes it whole.
    pub fn push(&mut self, left: f32, right: f32) -> Option<(f32, f32)>;
    /// The open column, or `None` when it has no frames.
    pub fn open(&self) -> Option<(f32, f32)>;
    /// The frames of the open column: 0 to `PEAK_COLUMN_FRAMES - 1`.
    pub fn open_frames(&self) -> usize;
}
```

* The code of `PeakColumns`, `OpenColumn`, `lowest_and_highest`, `lower` and `higher` moves from `engine/src/overview.rs` as it is, with `impl Default for PeakColumns`.  `OpenColumn` becomes public, with a reader for its frames.  `lower` and `higher` stay private to `stem_protocol::peaks`.  In commit 1a, `join` in `engine` keeps M1's rule, with the two comparisons written in its body (`if next.0 < first.0 { next.0 } else { first.0 }`, and `>` for the high).  Commit 1b replaces that body with the new rule.  `protocol/src/lib.rs` gets `pub mod peaks;` and `pub use peaks::{PEAK_COLUMN_FRAMES, PeakColumns};`.
* `engine/Cargo.toml` takes `stem-protocol` (a path dependency, as `dsp`).  The `engine` row of the layers table in `docs/ARCHITECTURE.md` lists it, in the same commit.  `crates_depend_only_downwards` and `the_page_and_the_worker_meet_only_through_stem_protocol` must pass.  `THIRD-PARTY.md` does not change, and `third_party_lists_what_ships` passes: the web app has each crate already.
* `xtask/src/check.rs`: `fixture()` gets `("engine", "engine", &["dsp", "m4a", "stem-protocol"])`, in the same commit; `the_fixture_graph_is_the_real_graph` fails without it.  The doc comment of `merges_into_engine` says that `stem-protocol` is in the closure of `engine`, and that `stem-worker` and `write-worker`, its dependents, are outside the family.  No other expected line of the tests of `check.rs` changes.
* `xtask/Cargo.toml` moves `stem-protocol` from `[dev-dependencies]` to `[dependencies]`, with its comment changed: shipped code of `xtask` now names it (`original_wave_ok`, and `stored_stems_checks` in Step 3).  The `xtask` row of the layers table lists it already.
* `Cargo.toml` and `Cargo.lock` are strict paths of DEPS-1, so `check --tier commit` runs tier `push` for commit 1a.  The longer run is not a fault.
* `engine/src/overview.rs`: `OverviewBuilder` and `GrowingOverview` use `stem_protocol::peaks::OpenColumn` and `stem_protocol::PeakColumns`.  The API of `GrowingOverview` does not change.  `engine` does not export the two names again: each user names `stem_protocol`.
* One constant (repair 1): `GROWING_COLUMN_FRAMES` leaves `engine`.  Each user names `stem_protocol::PEAK_COLUMN_FRAMES`.  `original_wave_ok` in `xtask/src/e2e/capture.rs` has the literal `256.0` for the column size: it uses the constant too.
* The scale (repair 2): `GrowingOverview` keeps `loudest`, the largest magnitude of its whole columns that is not a NaN.  The magnitude of a column is `low.abs().max(high.abs())`, as in `overview_scale`.
  * `loudest` starts at 0.0.  When a column goes into `columns`, `self.loudest = self.loudest.max(magnitude)`: `f32::max` ignores a NaN, and the line has no comparison operator.  A join does not change it.  The pending column is not in it.
  * `scale()` is 1 if there is no column, or if the magnitude of column 0 is a NaN (as `dsp::biggest` gives, which starts with column 0).  Else it is the scale of `loudest`.
  * `overview_scale` and `scale()` share one private function for `if loudest > 1e-6 { 1.0 / loudest } else { 1.0 }`.  So the doc comment of `overview_scale`, which names `GrowingOverview`, stays true; write it again to say what each one shares.
  * `scale()` allocates nothing and reads one column.
  * It equals `overview_scale(columns())`, bit for bit, when each first column has `low <= high` or is `(NaN, NaN)`.  `PeakColumns` gives only such columns.  Proof: for two such columns, the largest magnitude of the join is the largest of the two, and a `(NaN, NaN)` column adds nothing; the lane has an even count of columns at each join.  For a first column with `low > high`, or with one NaN, a join can make the largest magnitude smaller; then `scale()` keeps the larger value.  The doc comment of `scale()` says this.
* The join (repair 3).  The new rule, for the low: `if next < first || first.is_nan() { next } else { first }`.  For the high, the same with `>`.  So a NaN is ignored when the other value is a number; two NaNs give a NaN; of two equal values, the first stays (0.0 and -0.0 are equal).
  * The rule is associative: without a NaN, it gives the first of the lowest values of a list, for each grouping; and a NaN changes no number.  So the pending path and a join of whole columns give the same column for the same first columns.
  * It keeps the first-size behaviour that M1 pins: a column of `PEAK_COLUMN_FRAMES` frames still equals that of `OverviewBuilder`, bit for bit, since the open column does not change.
  * It changes what M1 pinned for a join: a NaN in the first column of a pair no longer stays when the second is a number.  M1's tests of that change with the rule (below).
  * The join stays in `engine`, since only `GrowingOverview` joins columns.  The comparisons of one sample (in the open column) do not change: they are those of `dsp::peaks`, where a NaN in the first sample of a side stays.  So the rule for samples and the rule for columns differ.  Reason: the first must equal `dsp::peaks` and `OverviewBuilder`, and the second must be associative.  No rule on one `f32` is both: the join of `(NaN, d)` would have to be a NaN, and then it cannot say that `d` counts later.
* `app/src/listen/growing.rs` (repair 2): `Link::original_scale` leaves; the wave reads `scale()` of the overview.  The doc comment of `put_original` ("It sets the scale once for each block") and of the field change.  Remove each note that tells a caller to keep the scale, in `app/` and `engine/`.  `put_kept` does not change.
* M2's nits (repair 4): fix the doc comments of 4-2 (`app/src/listen.rs`, "the whole column that holds the end"), 4-4 (two doc comments of `Link`) and 5-2 (`Link::trim`).  Each must be true for an end on a column boundary and for an end inside a column: the waveform ends at the last whole column at or before the limit, and its last line reads its whole column.  `docs/reviews/graphs-while-live-m2.md` gives each row.
* Docs in the same commit (DOC-1):
  * `docs/ARCHITECTURE.md`: the layers table, the `engine` bullet and the `stem-protocol` bullet, and each place in `docs/` that names `engine::overview::PeakColumns` or `GROWING_COLUMN_FRAMES`.  A completed plan and a review log are not edited.
  * The module docs of `engine/src/overview.rs` and `protocol/src/lib.rs`, and the `description` of `protocol/Cargo.toml`: the crate also holds the peak columns.
  * `README.md`, the row of `protocol/` in its table of folders: one clause for the peak columns.
  * `docs/README.md`, the line of M1's completed plan: add "moved to `stem-protocol` in M3".
  * `docs/decisions/`, a new record with the next free number, `engine-takes-stem-protocol`, status `proposed`: the options a) to c) of this plan and the choice a).  `docs/README.md` lists it.  Only a person accepts it.
  * `CLAUDE.md`, Layout, the `protocol/` line: one clause for the peak columns, on the same line (the file has a budget of 100 lines).  The team leader gives the orchestrator this diff, and the diff of the parent plan, at a step checkpoint before the commit of Step 1.  The commit adds the two files by name.

Tests of Step 1.  cargo-mutants runs the tests of the crate that it changes.  So `stem-protocol` has its own tests of the moved code, with a reference by hand, since it cannot take `dsp` (the layers table).

* R1, `protocol/src/peaks.rs`, native, `peak_columns_give_the_columns_of_256_frames`: the signals are noise of 0, 1, 255, 256, 257 and 100,003 frames.  The reference is a loop in the test: for each side, the first sample of a column, then `<` and `>`; then `f32::min` and `f32::max` of the two sides.  The columns, `open()` and `open_frames()` equal the reference, bit for bit.  It fails first with a `push` that gives no column.
* R2, the same file, each column by hand: a NaN at the first frame of a column on one side, on both sides, and in a later frame.  0.0 then -0.0, and the reverse, with the same signal on the two sides, keep the first.  A low from one side and a high from the other.  `OpenColumn::EMPTY.column()` is `None`, and `frames()` counts each `with`.
* M1's tests in `engine/src/overview.rs` stay, with the new names of the constant and the types.  `peak_columns_give_the_columns_of_256_frames` there is now the tie of `stem-protocol` to `dsp::peaks`; `a_nan_at_the_first_size_has_the_effect_of_the_block_overview` is the tie to `OverviewBuilder`.  No test of M1 or M2 leaves.  Name each changed test in Progress.
* R4, `the_scale_of_a_growing_overview_is_the_overview_scale`: M1's test 6, changed.  After each first column of a stream that passes 3 joins, `scale()` equals `overview_scale(columns())`, bit for bit.
  * The stream has columns with `low <= high`, a silent start, the loudest column in a first half, and `(NaN, NaN)` columns in the first and the second place of a pair and in the pending column.
  * Streams by hand: a loudest magnitude of 1e-7 (scale 1), of exactly `1e-6_f32` (scale 1) and of `2e-6` (scale `1 / 2e-6`); columns 0 and 1 both `(NaN, NaN)` (scale 1 before and after the join).
  * The two cases by hand of M1 get their new values.  With `(NaN, NaN)` and `(-0.9, 0.9)` as columns 2 and 3 among `(-0.5, 0.5)`, the scale is `1 / 0.9` before and after the join.  With `(NaN, NaN)` as column 0, it is 1 before the join and 2 after it.
  * It fails first with a `loudest` that takes each first column when it comes, the pending ones included.
* R4b, `the_scale_keeps_the_loudest_of_a_column_with_low_above_high`: the limit of the doc comment, pinned.  The first columns are `(0.9, 0.0)`, `(0.1, 0.0)`, then `(0.0, 0.0)` up to a join.  After the join, `scale()` is `1 / 0.9`, and `overview_scale(columns())` is 10.  The test states both.
* R5, `a_join_gives_one_column_for_the_same_first_columns`: the new rule.
  * By hand: a NaN in the first of a pair is ignored; a NaN in the second is ignored; two NaNs give a NaN; of 0.0 and -0.0, the first stays, in each order; each for the low and the high apart.
  * The paths: for each place `k` of 0 to 3 of a `(NaN, NaN)` column in a group of 4 first columns with different values, one overview gets the group in a column that the pending path makes, and one gets it through two joins of whole columns.  The two columns are equal, bit for bit, and equal the fold from the left by hand.  With M1's rule, it fails at `k` = 0 on the fold by hand, and the two paths differ at `k` = 2; record both.
  * M1's tests `a_join_keeps_a_nan_of_the_first_column_only` and `a_pending_column_is_the_first_of_its_join` change to the new rule, with new names.  `a_pending_column_keeps_its_first_columns_across_a_join` stays.
* R8, `app/src/listen/web/tests/growing.rs`: the wasm tests of the link's wave keep their asserts.  `the_scale_of_the_wave_follows_each_block` is the check of the removal of `original_scale`: it stays, and its doc comment changes, since the link no longer keeps the scale.
* `xtask/src/e2e/capture.rs`: the native tests of `original_wave_ok` pass with the constant.
* `cargo run -p xtask -- e2e capture-separate` with the model still passes its check of the wave's log line (the GPU runs, below).

### Step 2: the field on the wire (`protocol/`, and what `app/` and `worker/` need to compile)

The Rust type:

```rust
Stored {
    frames: usize,
    len: usize,
    stems: Vec<String>,
    /// For each stem, in the order of `stems`: the `(low, high)` of each
    /// new whole column of `PEAK_COLUMN_FRAMES` frames.  The last `stored`
    /// of a song also has, as its last pair, the column of the frames after
    /// the last whole column, if there are any.  Empty: the reply has no
    /// peaks.
    peaks: Vec<Vec<(f32, f32)>>,
}
```

The wire: `{type: "stored", frames, len, stems: [name, ...], peaks?: [Float32Array, ...]}`.  Each array holds `low, high, low, high, ...` of one stem.

* The Rust type holds pairs, not `Float32Array`s.  Reason: a native test can make the reply, the worker makes no JS array itself, and M4 gives the pairs to `GrowingOverview::put_columns(&[(f32, f32)])` as they are.  The peaks of one `stored` are small: a segment of one default step (294,400 frames, 6.7 s) gives 1,150 pairs, 9.2 kB, for each stem.  So they are not song-sized (MEM-1).
* The encoder: if `peaks` is empty, it writes no `peaks` field.  Else it makes one new `Float32Array` for each stem, and puts the buffer of each in the transfer list (MEM-2).
* The decoder:
  * A missing `peaks` (`undefined`) gives an empty `peaks` (TD-16).  This is the rule of `behind` and of `in_encoder`: a reply of an older worker decodes, with the default.  The page then shows no waveform for the stems, and nothing else changes.
  * A `peaks` that is not an array is refused: "peaks is not an array".
  * A count of arrays that differs from the count of `stems` is refused.  This includes an empty array.
  * An entry that is not a `Float32Array` is refused.
  * An array of an odd length is refused.
  * Arrays of different lengths are refused: each stem of one `stored` has the same new frames.
  * Arrays of length 0 are allowed: a `stored` with no new whole column.  From Step 3, the worker sends one array for each stem in each `stored`, also when each is empty.  So an empty `peaks` in Rust means only a worker with no peaks.
* The decoder copies each array into pairs.  If it uses `Float32Array::to_vec`, the statement gets `#[expect(clippy::disallowed_methods, reason = "MEM-1: the peaks of one segment, about 9 kB for each stem")]`.
* The module doc of `protocol/src/lib.rs` gives the new wire text in the same commit (DOC-1): the field, the pairs and their order `low, high`, the column size, the words of the doc comment above for the last `stored`, a missing `peaks`, and "A job of the memory path sends no `stored`".
* `Alive` gets no version.  Reason: the wire has none today (TD-16), and the new field follows the rule of `behind`.  A version handshake is the fix of TD-16, which is not in this plan.  Record this in the Decision log.
* `worker/src/web.rs`: `emit` sends `peaks: Vec::new()` in this step, so the wire does not change yet.
* A refusal test asserts on the `Result` (`assert!(matches!(...))`), so it fails first on an assert, not on the panic of `expect_err`.
* `app/`: each match of `Reply::Stored` ignores `peaks` (`..`), and each test that makes one gives `peaks: Vec::new()`.  No other change of `app/` in this step.

Tests, in `protocol/tests/web.rs`:

1. `a_stored_reply_keeps_its_peaks_and_transfers_them`: a `stored` of 3 stems with peaks of 2 pairs each, with values that differ for each stem, each pair and each side.  After `reply_trip`, `frames`, `len`, `stems` and `peaks` are equal, bit for bit and in order.  The array of stem 0 in the message equals `[low0, high0, low1, high1]`, value by value, so the order on the wire is pinned.  The transfer list of `to_js` holds 3 buffers, and each is the buffer of its array in the message.  After `post`, each of the 3 arrays of the sent message has a length of 0 (detached), as `a_segment_keeps_its_stems_in_order_and_transfers_them` checks for a segment.
2. `a_stored_reply_with_no_peaks_has_no_peaks_field`: with empty `peaks`, the message has no `peaks` property, the transfer list is empty, and the trip gives empty `peaks`.  A hand-written `stored` with no `peaks` decodes with empty `peaks`.  A hand-written `stored` with 1 stem and `peaks: [new Float32Array([-0.5, 0.25])]` decodes to `[[(-0.5, 0.25)]]`.  A `stored` of 2 stems with 2 empty lists of pairs keeps them: the message has 2 arrays of length 0, and the trip gives 2 empty lists.  The existing `stored_and_unstored_replies_arrive_intact` also checks `peaks`.
3. `a_stored_reply_with_wrong_peaks_is_refused`: one case for each refusal above (not an array, with `null` and with a number; fewer arrays than stems; more arrays; an empty array with 1 stem; an entry that is a plain array; an odd length; two arrays of different lengths).  Each gives `Malformed` with the kind `stored`, and a text that names `peaks`.

`each_reply_names_its_type` (native) gets the field.

### Step 3: the worker computes and sends the peaks (`worker/`, `xtask/src/e2e.rs`)

`worker/src/web/stems.rs`:

* `StemWriter` holds one `stem_protocol::PeakColumns` for each stem.
* `put(&mut self, seg: &Segment) -> Result<Vec<Vec<(f32, f32)>>, StemError>`.  In the loop that makes the 16-bit values, it gives each frame to the stem's `PeakColumns`: `push(pcm16(l) as f32 / 32768.0, pcm16(r) as f32 / 32768.0)`.  It gives the new whole columns of each stem, in the order of the stems: one list for each stem, also when the list is empty.
* `open_peaks(&self) -> Vec<Option<(f32, f32)>>`: `open()` of each stem.  It changes nothing.  `emit` reads it one time, at the end of the song, and no frame follows the end.
* The argument list of `put` stays.  Of its 7 callers in the tests, 6 do not change.  `a_refused_stem_write_removes_the_stem_files` (`worker/src/web/tests.rs`) keeps the result in a variable: it maps the value away (`.map(|_| ())`).
* The division by 32,768 is exact in `f32`.  It is the value that the page reads from the file (`engine::readahead::pcm16_to_f32`).  So the peaks equal those of the file, bit for bit.  A 16-bit value is never a NaN or -0.0.
* A refusal or a failed write gives no peaks.  The separation then stops and removes the files, so the state of the open columns does not matter.
* Memory: one `Vec` of at most `n / 256 + 2` pairs for each stem of a segment of `n` frames.  No copy of a segment (MEM-1).

`worker/src/web.rs` and `worker/src/web/capture.rs`:

* `emit(seg, song_len, ended, writer)`.  `ended` says that `song_len` is the final length of the song.  After `put`, if `ended && w.frames() == song_len`, `emit` adds the pair of `open_peaks()` to each stem's list, for each stem that has one.  Then it sends `stored` with the peaks.
* `separate_chunks` gives `ended: true`: `Demixer::new` has the final length from the start.
* `capture_chunks` gives `ended: !growing`.
* No segment of a growing capture ends at the known frames.  A chunk runs only when the known frames reach `pos + chunk - border`, and its segment ends at `pos + step - border` (`Demixer::needs` and `take_ready`, `roformer/src/demix.rs`).  A growing demixer has `chunk > step`.  So `ended` is a guard against a change of the demixer, and test 8 pins it on `emit` alone.
* After the end, exactly one segment ends at the final length: the segments follow on, none is empty, and `StemWriter::finish` refuses any other count of frames.  So the open column is always sent, for a song and for a capture.
* A song of fewer than 256 frames sends one `stored` with one pair for each stem.  A song of 0 frames sends no `stored`, so it sends no peaks.

Tests, in `worker/src/web/tests.rs` and `worker/src/web/tests/capture.rs`.  A helper reads each `stored` that the test's `send` kept (`sent("stored")`), and joins the pairs of each stem.  A second helper makes the reference of a stem from the bytes of its `.part` file: the 16-bit values after the 44-byte header, as `v / 32768.0`, in columns of 256 frames, the last one shorter.  The reference is written by hand in the test, with `f32::min` and `f32::max`; it does not call `PeakColumns`.

4. `a_stored_separation_sends_the_peaks_of_its_stem_files`: the fake run of `a_stored_separation_sends_no_samples` (`separate_song` with `FakeNetwork`).  `FAKE_FRAMES` is not a multiple of 256; the test asserts that, so the open column is in the test.  For each stem, the joined pairs equal the reference, bit for bit.  Also, at each `stored`:
   * the count of arrays equals the count of `stems`;
   * before the last `stored`, the pairs so far of each stem are `frames / 256` (the floor): only whole columns;
   * at the last `stored`, they are `len.div_ceil(256)`.
   * The test also asserts that the reference of two stems differs, so an order of stems that is wrong fails.
   * A second run has a chunk of 2,000 (step 1,000), through `separate_mix` or the demixer that the test makes.  The test asserts that a `stored` before the last has `frames % 256 != 0`, so a segment ends inside a column.  The same asserts hold.
5. `a_capture_sends_the_peaks_of_its_stem_files`: the same asserts for a capture, for each `Feed` of `a_capture_grown_in_blocks_gives_the_stems_of_the_stored_path` (or the feeds that give the stems of the stored path).  At least one feed has a `stored` before the end of the capture.  For that `stored`, the pairs so far are `frames / 256`.  One more feed has a chunk of 2,000, so a segment of a growing capture ends inside a column; the test asserts `frames % 256 != 0` for a `stored` before the end.
6. `a_song_of_whole_columns_has_no_open_column`: hand-made segments of 256 and 512 frames for `StemWriter::put`.  The two `put`s give 1 and 2 pairs for each stem, and `open_peaks()` then gives `None` for each stem.
7. `put_gives_only_whole_columns_until_the_end`, on `StemWriter` alone, with hand-made segments of 100, 300 and 200 frames of known values:
   * the first `put` gives 6 empty lists; the second gives 1 pair, of frames 0 to 255; the third gives 1 pair, of frames 256 to 511; `open_peaks()` then gives the column of frames 512 to 599.
   * Each value is given by hand: the low comes from one side and the high from the other, and a value at full scale (`1.0`, which clips to 32,767) gives `32767.0 / 32768.0`.  A value at negative full scale (`-1.0`, 16-bit value -32,768) gives exactly `-1.0`, and a value below it (`-1.5`) clips to `-1.0`.  A sample of `0.25` gives exactly `0.25`, which pins the scale `/ 32768.0`.
   * This test runs in CI's `browser-tests` job.  It is the check that CI runs of the worker's use of `PeakColumns`: the column boundary, the open column, negative full scale and the scale `/ 32768.0` (the orchestrator, 2026-12-09).
8. `emit_sends_the_open_column_only_at_the_end_of_a_song_that_ended`: `emit` with a `StemWriter` and hand-made segments.
   * a) 100 frames, `song_len` 1,000, `ended` true: the `stored` has 6 arrays, each of length 0.
   * b) Next, 200 frames that end at `song_len` 300, `ended` false: 1 pair for each stem, and no open column.
   * c) A new writer, the same two segments, `song_len` 300 and `ended` true for both: the second `stored` has 2 pairs for each stem.
   * d) A new writer, one segment of 512 frames, `song_len` 512, `ended` true: the `stored` has exactly 2 pairs for each stem.  It fails first with a body that adds a pair for an open column with no frames.
   * It fails first with a body that always adds the open column.

Each writer of tests 6 to 8 ends with `abandon()`, since a held handle fails the tests after it.  Test 1 is the check of MEM-2: the tests' `send` of the worker keeps no transfer list.

`xtask/src/e2e.rs`, `e2e stored-stems`, in the same commit (PROTO-1):

* The script's `stored` handler also keeps `peaks`: for each array, its values as a plain array of numbers (a `Float32Array` does not pass through JSON).
* `stored_stems_checks` gets one check: "each `stored` has the peaks of its stems, and the joined peaks equal those of the stem files".  For each stem, it decodes the stem file that the scenario already reads (16-bit values, `v / 32768.0`), gives each frame, through `engine::readahead::pcm16_to_f32`, to `stem_protocol::PeakColumns::push`, and adds `open()` at the end.  So the check uses the page's reader.  The joined pairs of the replies must equal these, bit for bit.  This shows, on the real model, that the peaks on the wire are those of the files.
* The native tests of `stored_stems_checks` (the fixture `stored_stems_reply`) get the peaks, and one case for each of: a missing `peaks`, a wrong pair, a missing last column.  Each fails first.
* The new check reads only `peaks` and the stem files.  It compares the count of arrays of each `stored` with the 6 stems of `roformer::STEMS`, not with the reply's `stems`, `frames` or `len`.  So each existing case of the test still fails exactly one check.  The existing case `/stored` gets the peaks of the whole clip in its one reply: 1 pair for each stem.
* The fixture gives each pair by hand, from the values of its clip as 16-bit values divided by 32,768.  It does not call `PeakColumns`.
* The count of checks that the test asserts goes from 16 to 17.  The fixture's clip has 4 frames, so its peaks are no pair in the first `stored` and 1 open pair in the last.
* `xtask/e2e/worker.js` needs no change: it gives the whole reply to `opts.stored`.  `worker-check` and `weights` read no field of `stored`.  Their runs still show that a worker with the new field passes them.

### Step 4: the docs (DOC-1)

* The docs of the move are in Step 1.  This step has the docs of the wire.
* `docs/invariants.md`: PROTO-1 "Enforced by" names tests 1 to 3.  MEM-2 "Enforced by" names test 1.  LAYER-1 needs no change.
* `docs/tech-debt.md`, TD-16: no change of text.  The missing `peaks` is one more silent default of the kind that it names; the Decision log line names TD-16.
* `docs/ARCHITECTURE.md`: where it says what `stored` carries (the worker's bullet, and "Listen…" if it gives the fields), add the peaks.  Do not say that the page draws them: that is M4.
* `.claude/rules/protocol.md` needs no change, and `CLAUDE.md` changes only in Step 1.  If a step shows another need, the team leader gives a step checkpoint first.
* The parent plan: the team leader gives the orchestrator a diff for the M1, M2 and M3 bullets and the Decision log, at the step checkpoint before the commit of this plan.

### Acceptance

* The new edge (the orchestrator, 2026-12-09): `cargo test -p engine` passes alone; the wasm32 clippy line of `CLAUDE.md` passes; `THIRD-PARTY.md` needs no change (DEPS-1).  The sizes of the built wasm files of the page and of each worker (`app/dist`, after `trunk build --release`) at `0825603` and after Step 1 go in Progress.  A growth of more than the peak code (a few kB) is a finding: report it.
* `cargo test -p stem-protocol`, `cargo test -p engine` and `cargo test -p app` pass, with tests R1, R2, R4, R4b and R5.
* `cargo run -p xtask -- web-test` passes in Chrome, with tests 1 to 8.  To run one crate's tests while working, use the filter of `web-test` (`docs/references/local-browser-testing.md`).
* `cargo test -p xtask stored_stems` passes, with the new cases.
* `git grep -n -E 'GROWING_COLUMN_FRAMES|original_scale' -- app engine protocol worker xtask` finds nothing.
* On this Mac's GPU, with `--weights` set to the model file in `third_party/models/`:
  * `cargo run -p xtask -- e2e stored-stems --browser chrome --weights <model>` passes, with the new check.
  * `cargo run -p xtask -- e2e worker-check --browser chrome --weights <model>` passes.
  * `cargo run -p xtask -- e2e weights --browser chrome --weights <model>`: each check passes but the known one, "part 1: the f32 stems have M3's six hashes" (`docs/references/local-browser-testing.md`, "Known local failures").  Compare its failed checks with a run at `65d76c6` only if another check fails.
  * `cargo run -p xtask -- e2e capture-separate --browser chrome --weights <model>` passes: the page still reads `stored` of a capture, and the log line of the original lane's wave is as before Step 1.
* `STEMYLA_PERF_WEIGHTS=<model> cargo run -p xtask -- check --tier push` passes, with the perf gate.  The cost of the peaks is two comparisons for each sample; the gate shows that the chunk time does not change beyond its bound.
* `<model>` is the absolute path of `third_party/models/bs_roformer_sw.f16.safetensors`.  The brief of each agent gives it.

## Validation and acceptance

* Each line of "Acceptance" passes.  The close-out names each GPU run, its browser and its result.
* `git diff --stat 65d76c6..HEAD` names only `protocol/`, `worker/`, `engine/Cargo.toml`, `engine/src/overview.rs`, `Cargo.lock`, `xtask/Cargo.toml`, `xtask/src/check.rs`, `xtask/src/e2e.rs`, `xtask/src/e2e/capture.rs`, `docs/`, `README.md`, `CLAUDE.md`, and in `app/` only `src/listen.rs`, `src/listen/growing.rs`, their tests, and the matches and tests of `Reply::Stored`.
* With no GPU or no model file, the GPU runs go under "Not verified".  On this Mac, both are there.

## Idempotence and recovery

Each step is one signed commit on `graphs/while-live`, and Step 1 is two.  A session that resumes reads Progress below.  Step 1 changes no wire message.  After Step 2 alone, the wire is as before: no `stored` has a `peaks` field.  A revert of Step 3 gives that state back.  A revert of a step needs a revert of each later step first.  M4 reads the field, so a revert of M3 needs a revert of M4 first.

## Progress

* [x] Step 1a: `PeakColumns`, its open column and the one constant move to `stem-protocol`; `engine` takes `stem-protocol`; tests R1 and R2.  Done 2026-12-09.
  * The first failed assert of each new test, with a `push` that gives no column:
    * R1, `peak_columns_give_the_columns_of_256_frames` (`protocol/src/peaks.rs`): "256 frames: where a column comes", `[]` for `[255]`.
    * R2, `a_column_by_hand_follows_the_comparisons_of_one_sample` (`protocol/src/peaks.rs`): "one column of 256 frames", 0 for 1.
  * Moved, not new: `PeakColumns`, `OpenColumn`, `lowest_and_highest`, `lower` and `higher`, from `engine/src/overview.rs`.
  * Changed tests of M1 in `engine/src/overview.rs`, each only by the name `PEAK_COLUMN_FRAMES` of the constant: `peak_columns_give_the_columns_of_256_frames`, `a_growing_overview_gives_the_whole_columns_before_a_join`, `the_longest_growing_song_fills_4096_columns` and `a_pending_column_keeps_its_first_columns_across_a_join`.  No test left.
  * `xtask/src/e2e/capture.rs`: `original_wave_ok` divides by `PEAK_COLUMN_FRAMES`.  Its test `the_line_of_the_original_wave_is_checked_against_the_kept_frames` did not change and passes.
  * `check --tier commit` ran tier `push` (the strict paths `Cargo.lock` and the manifests): 13 lines passed in 700.9 s.  They include `cargo test -p engine` alone, the wasm32 clippy line and the workspace tests with `third_party_lists_what_ships`, `crates_depend_only_downwards`, `the_page_and_the_worker_meet_only_through_stem_protocol` and `the_fixture_graph_is_the_real_graph`.  `THIRD-PARTY.md` did not change.
  * The sizes of the `.wasm` files of `app/dist` (`trunk build --release`), in bytes:

    | File | At `c503d05` | After Step 1a |
    | - | - | - |
    | `app_bg.wasm` | 6,640,852 | 6,640,920 |
    | `decode-worker_bg.wasm` | 1,380,915 | 1,380,948 |
    | `stem-worker_bg.wasm` | 1,430,437 | 1,430,437 |
    | `write-worker_bg.wasm` | 72,229 | 72,229 |
* [x] Step 1b: the scale, the join and M2's nits, with tests R4, R4b and R5.  Done 2026-12-09.
  * The first failed assert of each new or changed test, in `engine/src/overview.rs`:
    * R4, `the_scale_of_a_growing_overview_is_the_overview_scale` (M1's test 6, changed).  With M1's join and M1's `scale()`: "a NaN column joined with the loudest", the scale 2 for 1 / 0.9.  With the new join and a `loudest` that takes each first column when it comes: "after first column 5000", the scale 1 / 0.95 for 1 / 0.8.
    * R4b, `the_scale_keeps_the_loudest_of_a_column_with_low_above_high`, with M1's `scale()`: "`scale()` keeps the loudest first column", the scale 10 for 1 / 0.9.
    * R5, `a_join_gives_one_column_for_the_same_first_columns`, with M1's join.  Its one assert gave 4 lines: at `k` = 0, the pending path and the joins of whole columns both gave `(NaN, NaN)`, not `(-0.9, 0.9)`; at `k` = 2, the joins of whole columns gave `(-0.3, 0.2)`, not `(-0.9, 0.9)`, and the two paths differed.
    * `a_join_ignores_a_nan_beside_a_number` (M1's `a_join_keeps_a_nan_of_the_first_column_only`, changed), with M1's join: the first 6 joined columns, `(NaN, NaN)` for `(-0.7, 0.7)` in column 0.
    * `a_pending_column_joins_as_the_first_of_a_pair` (M1's `a_pending_column_is_the_first_of_its_join`, changed), with M1's join: "a NaN column first", `(NaN, NaN)` for `(-0.7, 0.7)`.
  * Not changed: `a_pending_column_keeps_its_first_columns_across_a_join`, `a_signed_zero_keeps_the_first_in_a_column_and_in_a_join` and each other test of M1.
  * R8: `the_scale_of_the_wave_follows_each_block` (`app/src/listen/web/tests/growing.rs`) keeps its asserts; only its doc comment changed.  `web-test --browser chrome the_wave` passed its 6 tests, with this test.
  * M2's nits: 4-2 in `wave_pixels` (`app/src/listen.rs`); 4-4 in `Link::original_wave` and `Link::original_wave_line`; 5-2 in `Link::trim`.
  * `check --tier commit`: 7 lines passed in 460.6 s.
  * `git grep -n -E 'GROWING_COLUMN_FRAMES|original_scale' -- app engine protocol worker xtask` finds nothing.
  * `e2e capture-separate --browser chrome --weights <model>` on the page of Step 1b: passed, 17 checks ok and 0 failed.  The line of the wave: "the original lane has 1589 columns of 256 frames, 406784 frames", with 406,798 kept frames.
  * The sizes after Step 1b, in bytes: `app_bg.wasm` 6,650,382 (9,530 more than at `c503d05`); `decode-worker_bg.wasm` 1,380,858 (57 fewer); `stem-worker_bg.wasm` 1,430,437 and `write-worker_bg.wasm` 72,229 (no change).  See "Surprises and discoveries".
* [x] Step 2: the field on the wire, with tests 1 to 3.  Done 2026-12-09.
  * The first failed assert of each new test of `protocol/tests/web.rs`, with an encoder that writes no `peaks` and a decoder that gives empty peaks (`web-test --browser chrome a_stored_reply`):
    * Test 1, `a_stored_reply_keeps_its_peaks_and_transfers_them`: "one array for each stem", 0 for 3.
    * Test 2, `a_stored_reply_with_no_peaks_has_no_peaks_field`: "a hand-written stored with peaks", `Ok([])` for `Ok([[(-0.5, 0.25)]])`.
    * Test 3, `a_stored_reply_with_wrong_peaks_is_refused`: the case "null" gave `Ok(Stored { .. peaks: [] })`, not a refusal.
  * Changed, not new: `stored_and_unstored_replies_arrive_intact` also checks `peaks`; `each_reply_names_its_type` (native) gives the field.
  * `web-test --browser chrome stored`, with the real bodies: each crate passed; `stem-protocol` passed 8 tests.  `check --tier commit`: 12 lines passed in 596.7 s.
  * `worker/src/web.rs`: `emit` sends `peaks: Vec::new()`, so no `stored` has a `peaks` field yet.  `app/`: the one match ignores `peaks`, and 4 tests give `peaks: Vec::new()`.
* [x] Step 3: the worker computes and sends the peaks, with tests 4 to 8, and the check of `e2e stored-stems`.  Done 2026-12-09.
  * The first failed assert of each new test, in Chrome.  Body A: `put` gives 6 empty lists and `open_peaks` gives `None`.
    * Test 4, `a_stored_separation_sends_the_peaks_of_its_stem_files`, body A: "a chunk of 2,048: stored 0 of 10, 1024 of 10000 frames: the pairs so far of stem 0", 0 for 4.
    * Test 5, `a_capture_sends_the_peaks_of_its_stem_files`, body A: "n=1500, a chunk of 2048: stored 0 of 2, 1024 of 1500 frames: the pairs so far of stem 0", 0 for 4.
    * Test 6, `a_song_of_whole_columns_has_no_open_column`, body A: "256 frames: one column", `[0; 6]` for `[1; 6]`.
    * Test 7, `put_gives_only_whole_columns_until_the_end`, body A: "the column of frames 0 to 255", 6 empty lists for 6 lists of one pair.
    * Test 8, `emit_sends_the_open_column_only_at_the_end_of_a_song_that_ended`.  Body A: "b) 300 of 300 frames, not ended: no open column", no pair for one.  With the real `put` and an `emit` that always adds the open column: "a) 100 of 1,000 frames", one pair for none.  With an `emit` that adds a pair for an open column with no frames: "d) 512 of 512 frames: exactly two pairs", 3 pairs for 2.
    * `the_stored_stems_checks_pass_a_good_reply_and_fail_wrong_ones` (`xtask/src/e2e.rs`, changed), with a check that always passes: the case `/stored/0/peaks` failed no check.
  * Changed, not new: `a_refused_stem_write_removes_the_stem_files` maps the value of `put` away.  In the test of `stored_stems_checks`, the fixture has the peaks, the count is 17, the case `/stored` has the peaks of the whole clip, and the wrong piano file keeps the peaks of the piano.
  * `check --tier commit`: 12 lines passed in 381.5 s.  `cargo test -p xtask stored_stems`: 6 tests and 1 test passed.
  * The sizes after Step 3, in bytes: `app_bg.wasm` 6,645,434; `decode-worker_bg.wasm` 1,380,734; `stem-worker_bg.wasm` 1,436,503 (6,066 more than at `c503d05`); `write-worker_bg.wasm` 71,461.
* [x] Step 4: the docs.  Done 2026-12-09.
  * `docs/invariants.md`: PROTO-1 names tests 1 to 3, and MEM-2 names test 1.
  * `docs/ARCHITECTURE.md`: the `stem-worker` bullet says what `stored` carries.  "Listen…" gives no field of `stored`, so it did not change.
  * The module doc of `xtask/src/e2e.rs` names the new check of `stored-stems`.  This is a doc comment; no code changed in this step.
  * `docs/tech-debt.md`, `.claude/rules/protocol.md` and `CLAUDE.md` did not change.
* [x] The GPU runs: `e2e stored-stems`, `worker-check`, `weights`, `capture-separate`; `web-test`.  Done 2026-12-09, on the page of Step 3, in Chrome 158 on the M2 Pro, each with `--weights <model>`:
  * `web-test --browser chrome`: each of the 6 crates passed; 611 tests passed and 0 failed (`app` 371, 14, 1 and 4; `stem-worker` 134; `decode-worker` 15; `write-worker` 12; `stem-protocol` 42; `engine` 18).
  * `e2e stored-stems`: passed, 17 checks ok and 0 failed, with "each stored reply has the peaks of its stems, and the joined peaks equal those of the stem files (equal)".
  * `e2e worker-check`: passed, 2 checks ok and 0 failed.  With no `--reference`, the comparison with PyTorch did not run: the fixtures are not on this Mac.
  * `e2e weights`: 16 checks ok and 1 failed.  The failed check is the known one, "part 1: the f32 stems have M3's six hashes" (`docs/references/local-browser-testing.md`, "Known local failures").
  * `e2e capture-separate`: passed, 17 checks ok and 0 failed.  The line of the wave: "the original lane has 1585 columns of 256 frames, 405760 frames".
* [x] `check --tier push` passes, with the perf gate.  Done 2026-12-09, at `061848d`, with `STEMYLA_PERF_WEIGHTS` and `CHROMEDRIVER` set: 15 lines passed in 516.3 s.  `cargo build -p xtask` passed after it.
  * The gate in Chrome 158.0.8127.108: chunk lower quartile 3.46 s, baseline 3.43 s, bound 3.77 s.
  * The gate in Safari 27.2: chunk lower quartile 5.50 s, baseline 5.37 s, bound 5.91 s.
* [x] `cargo run -p xtask -- web-test --browser safari` at `bdde098`, 2026-12-09, at the orchestrator's request (CI's macOS job failed on `65d76c6` with a page that did not load): each of the 6 crates passed (`app`, `stem-worker`, `decode-worker`, `write-worker`, `stem-protocol`, `engine`), 0 failed.
* [x] The review rounds.  Done 2026-12-10: 5 rounds, and the stop rule of decision 0024 holds at round 5.
  * Review round 1, at `128dc7b`.  Fixed 2026-12-09: the confirmed findings 1-4, 1-5 and 1-14, and the nits 1-1, 1-2, 1-3 and 1-6 to 1-10.  The finding of 16 missed mutants of `Reply::to_js` and `stored_peaks` is refuted: that code runs only in a browser, and the wasm tests cover it.  For each new assert, the mutant and the assert that fails first:
    * 1-5, `crate_tests_of_stem_protocol_run_engine_alone` (`xtask/src/check.rs`), with the fixture row of `engine` without `stem-protocol`: the decisions differ from the expected ones, which run `cargo test -p engine` alone.
    * 1-14, `the_peaks_problem_names_the_first_pair_that_differs` (`xtask/src/e2e.rs`), with the mutant `==` for `!=` in `stored_peaks_problem`: "first difference at Some(0)" for "first difference at Some(1)".
    * 1-8, in `the_stored_stems_checks_pass_a_good_reply_and_fail_wrong_ones`.  With no guard of the count of arrays: "five arrays", the text "piano: 0 pairs in the replies and 1 in the file, first difference at None".  With no guard of whole pairs: "half a pair", the text "other: 0 pairs in the replies and 1 in the file, first difference at None".
    * 1-10: test 8 names the two pairs `two_pairs`; no assert changed.
  * Review round 2, at `631ad3d`: no blocker, no should-fix, 3 nits, and no mutants in the diff.  Fixed 2026-12-09: 2-1, 2-2 and 2-3.
    * 2-1: the new test `the_peak_columns_name_no_js_crate` (`protocol/src/peaks.rs`) replaces "review enforces it" in decision 0036.  With a comment line that names `js_sys` in the code of the module, it failed first on "the code names `js_sys`".  `cargo test -p xtask --test rules` passes with the `include_str!` of the module's own file.
  * Review round 3, at `7dc35be`: one confirmed should-fix (3-1, VERIFY-1), one nit (3-2), and no mutants in the diff.  Fixed 2026-12-09.
    * 3-1: `the_peak_columns_name_no_js_crate` also fails on a path with `crate::` or `super::`, and on a `use` line.  The first failed assert for each line in the code of the module, one at a time:
      * `pub fn leak(value: &super::JsValue) -> bool { value.is_null() }`: "the code has a path `super::`".
      * `pub fn js_peaks(p: &[f32]) -> crate::Float32Array { crate::Float32Array::from(p) }`: "the code has a path `crate::`".
      * `use super::*;`: "the code has a path `super::`".
      * `pub use core::f32::consts::PI;`, with 4 spaces before it: "the code imports: `use core::f32::consts::PI;`".  This line shows the assert of a `use` line alone.
    * 3-2: a comment at the call of `emit` in `capture_chunks` says that `!growing` is a guard, and names the test of `emit`.  No code changed.
  * Review round 4, at `17533a8`, under the late rule: one confirmed should-fix (4-1, DOC-1 and VERIFY-1) and one nit (4-2).
    * 4-1, fixed in words on 2026-12-10: decision 0036, the module doc of `protocol/src/peaks.rs` and the doc comment of the test say what the test checks, and what it does not read.  The conclusion "it can reach no JS type" left.  No code of the test changed.
    * 4-2, reported, not fixed: in the comment at the call of `emit` in `capture_chunks`, "The test of `emit` pins it" can be read as a test of the caller.
  * Review round 5, at `05c1168`, under the late rule: no blocker, no should-fix, and 4 nits on the words of decision 0036 and of the test's doc comment.  Each is reported, not fixed.  Mutants: none in the diff.  The round has no fix commit.  It is the last round.
    * 5-1: "It does not read a child module" is true only for a child module in another file.
    * 5-2: the list of what the test does not read has no line for a later dependency that gives JS types under another crate name.
    * 5-3: "does not read" names two things; for a crate alias and for `pub(crate) use`, the test reads the line and does not fail on it.
    * 5-4: "reads the code of `protocol/src/peaks.rs` before its tests" can be read as an order in time.

## Surprises and discoveries

* 2026-12-09: `stem-worker` cannot take `engine` (LAYER-1), so the worker cannot call `engine::overview::PeakColumns`.  The parent plan's M1 bullet "The worker and the page use the same code" did not hold for the worker.  See "Context and orientation".
* 2026-12-09: the first plan of M3 gave the worker its own code for the peaks.  The maintainer refused it, and asked for one code in `stem-protocol` and for a repair of each similar choice of M1 and M2.  An implementer had started, and stopped with no change of a file.
* 2026-12-09: the wire has no version in `Alive` (TD-16).  The brief asked whether the version changes; there is none to change.
* 2026-12-09: `decode::tests::an_aiff_decodes_through_a_fifo` of `engine` failed one time in a run of `cargo test -p engine` after the move, at "the write to the FIFO".  It passed alone, and in each later run.  The test does not read `engine::overview`, so the move is not the cause.
* 2026-12-09: Step 1b grows `app_bg.wasm` by 9,462 bytes (6,640,920 after Step 1a, 6,650,382 after Step 1b).  The new edge is not the cause: Step 1a added 68 bytes.  The new body of `GrowingOverview::scale()` is the cause, and its own code is small.  Measured, each with the other code of Step 1b: with the old body `overview_scale(&self.columns)`, the file has 6,642,568 bytes; with the new body and `#[inline(never)]` on `scale()`, 6,642,061 bytes; with M1's join, 6,650,352 bytes.  So about 8.3 kB come from the inlining that the compiler chooses when `scale()` is small.  The implementer stopped after the commit of Step 1b, as its brief asks for a growth of more than a few kB, and reported the numbers.
* 2026-12-09: the first whole `web-test` of Step 3 failed one test, `a_cancel_before_the_first_sound_ends_the_separation`.  The new test 5 used the capture number 41 of that test.  Test 5 now has the numbers 111 to 113, and the next whole run passed.
* 2026-12-09: the check "the last stored reply covers the song" of `e2e stored-stems` printed the whole reply, which now has the peaks.  It prints the frames and the len only.
* 2026-12-09: the sizes of the `.wasm` files move by some kB with each step, also down: `app_bg.wasm` has 4,948 bytes fewer after Step 3 than after Step 1b, with no change of the page's code but the new field.

## Decision log

* 2026-12-09, the maintainer: `PeakColumns` moves to `stem-protocol`, so the worker and the page use one code (decision 4 of the parent plan's "Decisions for the maintainer").  This replaces the team leader's first choice, the worker's own code.
* 2026-12-09, the maintainer, through the orchestrator: repair each similar choice of M1 and M2.  The four repairs of Step 1: one constant; a scale with no cost; one result of a join; M2's nits 4-2, 4-4 and 5-2.
* 2026-12-09, agent (team leader): `engine` takes `stem-protocol` (option a), and `OverviewBuilder` uses the public open column of `stem-protocol`.  Reason: it is the only option with one code of the comparisons, and the smaller change: no test of M1 or M2 leaves, and `app` does not change for the move.  The cost: one row of the layers table, the graph fixture of `xtask/src/check.rs`, and the JS crates of `stem-protocol` in the native builds of `engine` alone and of `xtask`.  A decision record, `proposed`, holds the choice.  The orchestrator leaned to option b), no new edge; the plan review showed that b) keeps a second code with a tie test.  The PR lists the choice for the maintainer.
* 2026-12-09, agent (the orchestrator): option a) stands, with a decision record as `proposed`.  The limit of M2 stays: after a stop inside a column, the last line of the wave reads its whole column.
* 2026-12-09, agent (team leader): the join of two columns ignores a NaN when the other value is a number.  Reason: the rule is associative, so each path gives one result; it keeps the first-size behaviour, which the open column makes.  It replaces M1's rule "a NaN in the first stays".  The rule for one sample does not change, since it must equal `dsp::peaks`.
* 2026-12-09, agent (team leader): `scale()` keeps a running value, and reads column 0 for the NaN case of `dsp::biggest`.  It equals `overview_scale(columns())` for each first column with `low <= high` or `(NaN, NaN)`.  M1 refused a running value because its join could remove or keep a NaN column; the check of column 0 at the call makes that right.
* 2026-12-09, agent (team leader): `Alive` gets no version, and a `stored` with no `peaks` decodes with empty peaks.  Reason: the wire has no version (TD-16), and the newest field, `behind`, decodes as its default when it is missing.  This is one more silent default of TD-16.  The parent plan calls the field optional.
* 2026-12-09, agent (team leader): `Reply::Stored::peaks` is `Vec<Vec<(f32, f32)>>`, and the encoder writes no `peaks` field for empty peaks.  Reason: native tests and the tests of `app` make the reply with no JS array; M4 gives the pairs to `put_columns` as they are; and an empty `peaks` array with 6 stems would be refused by the count rule.
* 2026-12-09, agent (team leader): `emit` takes `ended`, and finds the last segment as the one that ends at the final length.  Reason: a capture that grows has no last segment, and a song has no flag for its last segment in `separate_chunks`.
* 2026-12-09, agent (team leader), from the plan review: `StemWriter` gets `open_peaks()`, and `put` keeps its argument list.  Reason: 6 of the 7 callers of `put` in the tests then do not change.
* 2026-12-09, agent (team leader), from the plan review: the decoder refuses arrays of different lengths.  Reason: each stem of one `stored` has the same new frames, so a difference is a fault of the sender.
* 2026-12-09, agent (implementer): the decision record is `docs/decisions/0036-engine-takes-stem-protocol.md`, the next free number.
* 2026-12-09, agent (implementer): R2 is one test, `a_column_by_hand_follows_the_comparisons_of_one_sample`.  It also holds the checks of `OpenColumn::EMPTY`, of `frames()` and of `Default`.  Reason: each new test then failed first.
* 2026-12-09, agent (implementer): `engine` and `xtask` name `stem-protocol` with `version = "0.1.0"` and its path, as they name `dsp`.
* 2026-12-09, agent (implementer): M1's two tests of the join have the names `a_join_ignores_a_nan_beside_a_number` and `a_pending_column_joins_as_the_first_of_a_pair`.  They share one table of pairs, `JOINS`, with R5.  Reason: each rule of a join is then checked in a join of whole columns and in the pending join.
* 2026-12-09, agent (implementer): R5 collects each difference of the two paths and asserts one time.  Reason: one failed assert then shows `k` = 0 and `k` = 2 with M1's rule.
* 2026-12-09, agent (implementer): `overview_scale` and `scale()` share two private functions, `magnitude` and `scale_of`.  Reason: the magnitude of a column is then one code too.
* 2026-12-09, agent (implementer): no `#[inline(never)]` on `scale()` for the size of `app_bg.wasm`.  Reason: the attribute would steer the compiler for 8 kB of 6.6 MB; the choice is the orchestrator's.
* 2026-12-09, agent (team leader): the 9.5 kB of `app_bg.wasm` after Step 1b stand, with no `#[inline(never)]`.  Reason: the size check was for the new edge, which adds 68 bytes (6,640,852 to 6,640,920).  The rest is the compiler's inlining of a smaller `scale()`: 6,650,382 bytes with it, 6,642,061 with `scale()` out of line, 0.14 % of the file.  An attribute to hold a size would be a workaround.
* 2026-12-09, agent (implementer): test 3 has one more case, an empty array beside an array of one pair.  Reason: it pins that the length rule also holds for a length of 0.
* 2026-12-09, agent (implementer): the decoder is a private function, `stored_peaks`, which gives the text of each refusal.  Reason: `Reply::from_js` stays short.
* 2026-12-09, agent (implementer): the check of `e2e stored-stems` is a function of its own, `stored_peaks_problem`, with `stem_file_peaks`.  The test has 5 new cases: no peaks, a wrong pair, a missing last column, five arrays, and an array that is not whole pairs.
* 2026-12-09, agent (implementer): tests 4 and 5 share one function of asserts, `assert_the_peaks_of`.  Reason: a song and a capture then have the same asserts.

## Outcomes and retrospective

Written 2026-12-10.

Achieved:

* Each `stored` reply carries the peaks of the new frames of each stem: one transferred `Float32Array` of `low, high` pairs for each stem (`Reply::Stored::peaks`, PROTO-1, MEM-2).  The last `stored` of a song also has the open column.
* The stem worker makes the peaks in `StemWriter::put`, from the 16-bit values that the file holds, with `stem_protocol::PeakColumns`.  The worker and the page use one code.
* `PeakColumns`, its open column and the one constant `PEAK_COLUMN_FRAMES` are in `stem_protocol::peaks`.  `engine` takes `stem-protocol` (decision 0036, `proposed`).
* The repairs of M1 and M2: one constant for the column size; `GrowingOverview::scale()` reads one column and allocates nothing, and `Link::original_scale` left; the join of two columns is associative, so each path gives one column; M2's nits 4-2, 4-4 and 5-2 are fixed.
* `e2e stored-stems` checks, on the real model, that the peaks of the replies are those of the stem files.
* The review had 5 rounds, 27 agents, 1,605,588 tokens and 36.8 wall minutes.  Round 1 confirmed one doc fault and two weak tests.  Rounds 3 and 4 each confirmed one fault in the guard test of decision 0036 and its words.  No round found a fault in the peaks, the wire, the scale or the join.

Not achieved, or left for later:

* The page does not use the peaks: `app/src/separator.rs` ignores the field.  M4 and M5 draw them.
* Decision 0036 waits for a person.
* The test `the_peak_columns_name_no_js_crate` checks the usual routes to a JS type, not each route.  Decision 0036 lists what it does not read; review covers those.
* 5 nits are reported and not fixed: 4-2, and 5-1 to 5-4.
* `e2e weights` has the known local failure of its f32 hashes on this Mac (`docs/references/local-browser-testing.md`).  `e2e worker-check` ran without the PyTorch fixtures (TD-8).  No e2e scenario ran in Safari; `web-test` and the perf gate did.

To do differently:

* Before a plan gives code to a crate, read the layers table.  The first plan of M3 was written, reviewed two times and committed before the maintainer chose the shared crate; the fact that `stem-worker` cannot take `engine` was in the table from the start.
* A second code that a test ties to the first is a workaround.  Name the clean option and its cost to the maintainer first.
* When a review shows that an option keeps a second code, say so to the orchestrator at once, with the smaller option.  That changed the choice from option b) to option a) before any code.
* Do not close a nit with a new check in a late round, or in round 2 when one more round follows.  The guard test for nit 2-1 cost rounds 3, 4 and 5.  A sentence that states the limit was enough.
* A doc sentence about a check must say only what the check reads.  "Enforces" and "can reach no" each cost one round.


# Waveforms while a capture grows, M4: the stem lanes draw their waveforms, and the docs

## Purpose

M4 of `docs/plans/completed/graphs-while-live.md`.  Today, each stem lane and the mix lane of a growing song are a plain fill, with no waveform until the end.  After M4, each stem lane draws its waveform as each part of the stems is stored.  The mix lane draws the waveform of the original lane.  The user sees the shape of each stem during the capture.  M4 also makes the native type that M5 uses, with no `Link`, for the preview lanes of a normal separation.  M4 changes no wire message and no worker.

## Context and orientation

Terms:

* Growing song, live edge, playable edge, overview, peaks: as the parent plan defines them.
* Link: `app::listen::growing::Link`, the state of a growing song.  It is wasm32 only.
* Ready count: `SharedParams::ready()`, the frames of the stems that the worker stored, and at most the limit of the trim.
* Wave: the waveform of one lane of a growing song, `listen::LaneWave`.
* Lane overview: the new native type of this milestone, `listen::LaneOverview`.

The state at `4b2e93c`:

* `Reply::Stored { frames, len, stems, peaks }` (`protocol/src/lib.rs`).  `peaks` is `Vec<Vec<(f32, f32)>>`: empty, or one list for each stem, in the order of `stems`, each of the same length.  A list can be empty.  Each pair is one column of `stem_protocol::PEAK_COLUMN_FRAMES` (256) frames.  The pairs of all `stored` so far, joined, are the columns from frame 0.  The last `stored` (`frames == len`) can add one pair of fewer than 256 frames.
* The separator's `onmessage` (`app/src/separator.rs`) matches `Reply::Stored { frames, len, stems, .. }`.  It calls `link.stored(frames)` and drops `peaks`.
* `engine::overview::GrowingOverview`: `new()`, `put_frame`, `put`, `put_columns(columns)`, `columns()`, `column_frames()`, `frames()` and `scale()`.  `put_columns` counts each pair as a whole column of 256 frames.  `scale()` reads one column and allocates nothing.
* `app/src/listen.rs` (native): `LaneWave { columns, column_frames, scale, frames }`, `wave_pixels`, `paint_growing_lane(painter, rect, view, span, wave, color)`, `put_kept(overview, kept)` and `wave_frames(overview_frames, limit)`.
* `Link` (`app/src/listen/growing.rs`) holds `original: RefCell<GrowingOverview>`.  `put_original` calls `put_kept`.  `original_wave(f)` gives the wave, with `frames` from `wave_frames` and the limit.  `stored(frames)` returns at once after a failure; else it sets the ready count.  `fail()` sets the ready count to 0.  `trim(frames)` sets the limit and lowers the ready count.
* `StemApp::growing_wave_of(lane, f)` (`app/src/lib.rs`, wasm32 logic) gives a wave only for the lane with the name `original`.  `lanes_view` gives it to `paint_growing_lane`, with `listen::lane_span(original, live, edge)`.
* A growing song shows 8 lanes: `mix`, the 6 stems in the order of `stem_protocol::STEMS`, and `original`.
* Tests: `app/src/listen.rs` (native tests of the wave), `app/tests/listen.rs` (`growing_harness`, `assert_the_shapes_of_a_wave`, 4 snapshots of a growing song), `app/src/listen/web/tests/growing.rs` (wasm tests 15 and 16 of M2, `wave_seen`, `stored(frames, len)`, `failures()`).
* `xtask/src/e2e/capture.rs`: `capture-separate` checks the line of the original lane with `original_wave_ok`.  The page logs `listen: stored N frames ...` at each `stored` (`listen::stored_line`).
* `docs/ARCHITECTURE.md` ("A growing song") says "The mix lane and each stem have no waveform until the end".

## Plan of work

Each new test fails first, on an assert.  Write the test against a body that compiles and gives a wrong value.  Record the failed assert of each test in Progress.  A test that passes at once gets a mutant by hand: break the code, see the failed assert, restore, and record it.  Run `cargo run -p xtask -- check --tier commit` before each commit, and sign each commit.  Each step is one commit.

The design is the smallest that the parent plan allows: two small native types, two more arguments of `Link::stored`, six more overviews in the link, three names more in `growing_wave_of`, and one log line.  No new module, no new crate, no change of `engine`, `protocol/` or a worker.

### Step 1: the lane overview (`app/src/listen.rs`)

```rust
/// The overview of one lane of unknown length: of a growing song, or of
/// a separation that runs.  It needs no `Link` and no JS type.
#[derive(Default)]
pub struct LaneOverview { /* one GrowingOverview */ }

impl LaneOverview {
    pub fn new() -> LaneOverview;
    /// Takes samples, interleaved stereo, each frame in its order.
    /// Panics on an odd length.
    pub fn put(&mut self, kept: &[f32]);
    /// Takes peak columns of `PEAK_COLUMN_FRAMES` frames, in their order.
    pub fn put_columns(&mut self, columns: &[(f32, f32)]);
    /// The wave of the lane, which draws only before `frames`.
    pub fn wave(&self, frames: u64) -> LaneWave<'_>;
}
```

* `wave(frames)` gives the overview's columns, its `column_frames()`, its `scale()` at the call, and `frames` as the smaller of the argument and the overview's `frames()`.  The type keeps no scale (the parent plan's Decision log, 2026-12-10).
* `put` replaces `put_kept`, and the clamp of `wave` replaces `wave_frames`.  Remove the two functions, and move their tests to the type.  A caller with no limit passes `u64::MAX`.  Reason: one code for the clamp; the maintainer's rule prefers the clean design.
* The last `stored` can give a column of fewer than 256 frames.  `put_columns` takes it as a whole column, so the overview's frames can pass the stored frames by at most 255.  The caller's `frames` limits each draw.
* After the first join (4,096 columns, about 24 s), the overview shows whole joined columns only (M1).  So the last part of a lane, less than one joined column, can stay without a line until the end.  The short last column can be in that part.  The kept song's overviews replace the lanes at the end.
* A type holds at most 4,096 pairs, 32 kB.  Seven hold about 230 kB (MEM-4).  `put` and `put_columns` borrow their input (MEM-1).
* To empty a lane, the owner replaces the value with `LaneOverview::new()`.

The stems of one job, also native, in `app/src/listen.rs`.  M5 needs the same routing, clamp and log line with no `Link`, so they are not in `Link`:

```rust
/// The overviews of the 6 stems of one job, in the order of
/// `stem_protocol::STEMS`.
#[derive(Default)]
pub struct StemOverviews { /* [LaneOverview; 6] */ }

impl StemOverviews {
    pub fn new() -> StemOverviews;
    /// The peaks of one `stored`: list `k` is of the stem `stems[k]`.
    pub fn put(&mut self, stems: &[String], peaks: &[Vec<(f32, f32)>]);
    /// The wave of stem `stem` of `STEMS`, which draws only before
    /// `frames`.  `None` for an index of 6 or more.
    pub fn wave(&self, stem: usize, frames: u64) -> Option<LaneWave<'_>>;
    /// Removes each column.
    pub fn clear(&mut self);
    /// The log line of Step 4, for a `stored` of `frames` frames.
    pub fn line(&self, frames: usize) -> String;
}
```

* `put` finds the index of each name in `STEMS`, and ignores a name that `STEMS` lacks.  Empty `peaks` gives no column.  It borrows the lists (MEM-1).

Native tests, in the tests of `app/src/listen.rs`:

1. `put`: 3 slices of a known signal, whose lengths are not multiples of 512 samples.  The wave's columns equal those of a reference `GrowingOverview::put` of the whole signal.  (The test of `put_kept`, moved.)
2. `put` with an odd length panics.  (Moved.)
3. `put_columns`: two calls with the peaks of a signal give the columns, the column frames and the scale of a reference.  A new type has no column, the scale 1 and `frames` 0.
4. The clamp of `wave`: with 8 columns (2,048 frames), `wave(1_000).frames` is 1,000, `wave(3_000).frames` is 2,048 and `wave(u64::MAX).frames` is 2,048.
5. The last short column: 3 whole columns, then one more column that stands for 100 frames.  `wave(868)` has 4 columns and `frames` 868.  `wave_pixels` of it, with `view` 868 and 868 pixels, gives 868 pixels, and the last pixel has the values of column 3.
6. The scale follows the loudest column: after columns with the magnitude 0.5 the scale is 2; after one more with the magnitude 1 it is 1.
6b. After a join: 4,097 whole columns, then one short column, for 1,048,932 stored frames.  The short column completes a joined column: the wave has 2,049 columns of 512 frames, and its `frames` is 1,048,932.  `wave_pixels` gives its pixels with no panic.
6c. `StemOverviews::put`: two calls, each stem with its own values.  Each stem's wave has the joined columns of its own lists.  With the names in another order, each stem has the list of its name.  A name that `STEMS` lacks changes no lane.  Empty `peaks` changes no lane.
6d. `StemOverviews::wave`: the clamp on the two sides.  With 2 columns, `wave(k, 600)` has `frames` 512, and `wave(k, 300)` has `frames` 300.  Index 6 gives `None`.
6e. `StemOverviews::clear`: each stem has no column, the scale 1 and `frames` 0 for any limit.

### Step 2: the link holds the overview of each stem (`app/src/listen/growing.rs`, `app/src/separator.rs`)

* `Link::original` becomes `RefCell<LaneOverview>`.  `put_original` calls `put`.  `original_wave` calls `wave` with the limit, or `u64::MAX` with none.  The tests of M2 (10 to 13) still pass, with no change of an assert.
* `Link` gets `stems: RefCell<StemOverviews>`.
* `Link::stored(&self, frames: usize, stems: &[String], peaks: &[Vec<(f32, f32)>])`.  After the check of the failure, it calls `StemOverviews::put`.  A reply with no peaks draws as today.  The mutable borrow ends before the link reads the log line.
* `Link::stem_wave<R>(&self, stem: usize, f: impl FnOnce(Option<&LaneWave>) -> R) -> R`: it gives `f` the result of `StemOverviews::wave` with the ready count (`params.ready()`) as the limit.  `f` gets `None` for an index of 6 or more, so `growing_wave_of` passes its own `f` on.  The ready count is at most the limit of the trim, so the trim limits the wave too.
* `Link::fail` calls `StemOverviews::clear`.  The original lane keeps its overview.  A `stored` after a failure adds nothing, since `stored` returns first.  The parent plan asks for the removal; the ready count of 0 alone also draws nothing, so test 14 has an assert at the draw.
* A new capture makes a new `Link`, so a new job gets new overviews.
* `separator.rs`: the `Reply::Stored` arm takes `peaks`, and calls `link.stored(frames, &stems, &peaks)` in `onmessage`, before it moves `stems` into `last`.  So a hidden tab keeps the peaks.  With no link, the peaks drop; M5 uses them.
* The end is as today: `keep_growing` puts the kept song's lanes, with the overviews of the decode worker, on the player, and the link leaves.  M4 changes no code of the end; the tests of the end in `growing.rs` still pass.

wasm tests, in `app/src/listen/web/tests/growing.rs`.  A helper `stored_with(frames, len, peaks)` makes the reply; `stored(frames, len)` stays.  The replies go through the fake separation worker to the separator's `onmessage`, with no egui frame, as `a_stored_and_done_with_no_frame_set_the_ready_count_and_the_end` does:

7. Two `stored` replies with peaks, each stem with its own values: 1 column with 300 frames, then 1 more with 600 frames.  Each stem's wave has the joined columns of its own lists and `column_frames` 256.  Its `frames` is 256 after the first reply (the columns limit it) and 512 after the second.  No frame ran.  It fails first with a separator that drops `peaks`.
8. The ready count limits the wave: with 4 columns and a ready count of 600 (a reply of 600 frames), `frames` is 600.
9. A reply with empty `peaks` leaves each stem with no column, and sets the ready count as today.
10. A failure: for each cause of `failures()`, after a `stored` with peaks, each stem has no column, and the original lane keeps its columns.  Then the test calls `link.stored(frames, &names, &peaks)` on the link itself, since the separator gives a failed job's `stored` to no link.  It adds no column, and logs no line of the stems.
11. The trim: after `stored` of 20,000 frames with 78 columns, `trim(10_000)` gives each stem's wave `frames` 10,000.  A later `stored` of 30,000 frames keeps `frames` at 10,000.
12. The last `stored`: `frames == len == 868`, with 4 columns.  Each stem's wave has 4 columns and `frames` 868.

### Step 3: each lane gets its wave (`app/src/lib.rs`)

* `growing_wave_of(lane, f)` picks the wave by the lane's name:
  * `original`: the link's original wave, as today.
  * `mix`: the same original wave, to the live edge (the parent plan's Decision log, 2026-12-09).
  * a name of `STEMS`: `link.stem_wave(index, ..)`.
  * any other name, or no growing song: `None`.
* The mix lane keeps its span: the fill to the playable edge, and the band from there to the live edge.  The wave draws under the band, which the painter's order gives.  Reason: the span says what plays, and the mix lane plays the stems.
* A stem's wave can end after the fill, inside the band: the ready count can pass the playable edge.  The parent plan sets the draw limit to the ready count.
* A capture with no live stems has the same link and the same `stored`, so its stems draw too.  Test 13b is test 13 for a link with no live stems.  The tests of `app/src/listen/web/tests/input.rs` make one (`play_while_listening(Source::Input, false)`, about line 627); the implementer uses their way.
* A native build gives `None`, as today.

wasm tests (M2's tests 15 and 16, changed, and they fail first on the new asserts):

13. `growing_wave_of`: after blocks of the original and a `stored` with peaks, lane 0 (`mix`) has the original's wave, lanes 1 to 6 each have the wave of their own stem (each stem has its own values), lane 7 has the original's wave, and lane 8 has none.  With no growing song, no lane has one.  Before any `stored`, each stem's wave has no column.
14. `lanes_view`: the vertical segments in each of the 8 rectangles equal the count of `wave_pixels` for that lane's wave.  The stems' count is more than 0 and less than the original's, since the ready count is behind the live edge.  The mix lane's count equals the original's, so its wave passes its fill, under the band.  After `link.fail()`, no stem lane has a vertical segment, and the mix lane and the original keep theirs.

UI test, in `app/tests/listen.rs`:

15. `growing_harness` takes a wave for each lane in place of one for the original lane.  A new test, `growing_stem_waves`, first asserts on shapes, as `assert_the_shapes_of_a_wave` does, for one stem lane with `lane_span(false, live, edge)` and a wave whose `frames` is the ready count:
    * the count of the vertical segments equals the count of `wave_pixels`;
    * the ready count is on a pixel boundary, as in M2's test; no vertical segment is at or after `x_of(ready)`, and one is at the last pixel before it;
    * the sloped segments of the band start at `x_of(edge)` or after it, less one lane height for the slope, and each comes after the vertical segments in the output;
    * then a snapshot `growing_stem_waves` of the 7 lanes of `playing_row()`, each stem with its own wave to the ready count, and the original with its wave.
    * No snapshot that exists changes.  `GROWING_LANES` of the harness has no mix lane; tests 13 and 14 cover the mix lane.

### Step 4: the log line and `e2e capture-separate` (`app/src/listen.rs`, `app/src/listen/growing.rs`, `xtask/src/e2e/capture.rs`)

* `StemOverviews::line(frames)` gives the stored frames, the column size, and for each stem its name, its columns and its loudest magnitude:
  `listen: the stem lanes at 20000 stored frames have columns of 256 frames: bass 78 (peak 0.412), drums 78 (peak 0.731), ...`.
  The loudest magnitude comes from the columns: the largest of `|low|` and `|high|` over the lane, and 0 for a lane with no column.  It is not `1 / scale`: the scale is 1 for a silent lane and for a full lane.  Native test 16 pins the text and each peak: each stem has its own magnitude, and one stem is silent.
* `Link::stored` logs the line after it takes the peaks, only when `peaks` is not empty.  One line for each `stored`, about one each step of the demixer.
* A wasm test (test 17) reads the page's log (`crate::decode_tests::start_log`, `logged`): after a `stored` of 600 frames with peaks, the log has the line of `StemOverviews::line(600)`.  After a `stored` with no peaks, no such line comes.
* `xtask/src/e2e/capture.rs`: a pure function `stem_waves_ok(line) -> Result<(), String>` with a test (test 18).  It reads one line, so the order of the page's log lines does not matter.  It passes when all of these hold:
  * the line has the stored frames, and names the 6 stems of `STEMS`, each with a count and a peak;
  * the column size is 256 times a power of two;
  * each stem has the same count, from 1 to 4,096;
  * `count * column size` is less than the stored frames plus 256;
  * the stored frames less `count * column size` is less than one column;
  * at least one stem has a peak above 0, and each peak is from 0 to 1.
* The two bounds hold for each `stored`: before a join the count is the floor of `frames / 256`, or one more at the last `stored`; after a join the part with no whole column is less than one joined column.
* Test 18 gives a good line, a good line of the last `stored` (a short last column), a good line after a join, and one bad line for each rule.
* `capture-separate` finds the first line of the stem lanes after the mark of the capture's start, and checks it with `stem_waves_ok`: "each stem lane has columns after a `stored`, and they are not all zero".
* Run, in Chrome on this Mac, with the absolute path of the model file `third_party/models/bs_roformer_sw.f16.safetensors`: `cargo run -p xtask -- e2e capture-separate --browser chrome --weights <the model file>`, `cargo run -p xtask -- e2e capture-input --browser chrome` (with `--weights` if the scenario takes the model), and `cargo run -p xtask -- e2e capture-play --browser chrome --weights <the model file>`.  `docs/references/local-browser-testing.md` gives the setup.  On macOS the fake route is the evidence (TD-109).  Never quit a person's browser, and never stop `caffeinate`.

### Step 5: the docs (DOC-1)

* `docs/ARCHITECTURE.md` ("A growing song"): in place of "The mix lane and each stem have no waveform until the end", say this.  Each stem lane draws its waveform to the ready count, from the peaks of each `stored`, which the separator gives the link in `onmessage`.  The mix lane draws the original's waveform.  A failure of the stems removes their waveforms.  Name `listen::LaneOverview`, `listen::StemOverviews` and the log line.  Also the list of what `capture-separate` checks (the paragraph of the capture's job, about line 130), and the module doc of `xtask/src/e2e.rs`, which lists each scenario's checks.
* The wire text of `protocol/src/lib.rs`: where it says what the page does with `peaks`, say that the link of a growing song draws them.
* `README.md`: only if it says when the lanes of a capture show a waveform.
* The doc comments of `Link`, `growing_wave_of`, `paint_growing_lane` and the module doc of `growing.rs`.
* A doc change goes in the commit of the step that makes the doc wrong.  Step 5 is a last check, and a commit only if something is left.
* The UI text does not change.  If a text changes, it names no app or service.

### Acceptance

* `cargo test -p app --lib listen` and `cargo test -p app --test listen` pass, with tests 1 to 6e, 15 and 16.
* `cargo test -p xtask` passes, with test 18.
* `cargo run -p xtask -- web-test` passes in Chrome, with tests 7 to 14 (13b too) and 17.  It passes once in Safari (`--browser safari`) before review round 1.
* `e2e capture-separate` passes in Chrome with the model, with the new check.  The run's log has the line of the stems.
* `e2e capture-input` passes.  `e2e capture-play` passes, or its result is under "Not verified" with the cause.
* `STEMYLA_PERF_WEIGHTS=third_party/models/bs_roformer_sw.f16.safetensors cargo run -p xtask -- check --tier push` passes.

## Validation and acceptance

* The commands of "Acceptance".
* `git diff --stat 4b2e93c..HEAD` names `app/`, `xtask/`, `docs/` and `protocol/src/lib.rs` (doc text only).  No file of `worker/`, `decoder/`, `writer/` or `engine/` changes.
* No snapshot that exists in `app/tests/snapshots/` changes.

## Idempotence and recovery

Each step is one signed commit on `graphs/while-live`.  A session that resumes reads Progress below.  After Step 1 or Step 2 alone, the app paints as before.  A revert of Step 3 turns the stems' waveforms off and leaves the rest unused.

## Progress

* [x] Step 1: the lane overview and the stems' overviews, with tests 1 to 6e.  Done 2026-12-10.  The first failed assert of each test, with a `put`, a `put_columns` and a `clear` that do nothing, and a `wave` that gives the caller's frames, the scale 0 and the column frames 1:
  * Test 1, `a_lane_overview_takes_each_frame_in_its_order`: no column for the 5 of the reference.
  * Test 2, `a_lane_overview_refuses_an_odd_length`: "test did not panic as expected".
  * Test 3, `a_lane_overview_takes_peak_columns`: "a new lane", the scale 0 and `u64::MAX` frames for the scale 1 and 0 frames.
  * Test 4, `the_wave_of_a_lane_overview_ends_at_the_smaller_of_two_frames`: 3,000 for 2,048.
  * Test 5, `the_short_last_column_draws_to_the_stored_frames`: 0 columns for 4.
  * Test 6, `the_scale_of_a_lane_overview_follows_the_loudest_column`: 0 for 2.
  * Test 6b, `the_short_last_column_after_a_join_completes_a_joined_column`: "one waits", 0 columns for 2,048.
  * Test 6c, `the_stem_overviews_give_each_list_to_the_stem_of_its_name`: no column in each stem for the first lists.
  * Test 6d, `the_wave_of_a_stem_ends_at_the_smaller_of_two_frames`: "stem 0", 600 for 512.
  * Test 6e, `a_clear_removes_each_column_of_the_stems`: "stem 0", the scale 0 for 1.
  * `cargo test -p app --lib listen`: 109 passed.
* [x] Step 2: the link holds the overview of each stem, and the separator gives the peaks, with tests 7 to 12.  Done 2026-12-10.  The first failed assert of each test in Chrome (`web-test --browser chrome tests::growing`).  First, with a separator that drops `peaks`, and a link with no limit of the ready count in `stem_wave` and no clear in `fail`:
  * Test 7, `the_peaks_of_each_stored_reach_the_stems_of_the_link_with_no_frame`: "stem 0", no column for the first column.
  * Tests 8, 10 and 12 failed on the columns too, and test 11 on "the columns limit", 0 for 19,968.
  * Then, with a separator that gives `peaks`, and the same link:
  * Test 8, `the_ready_count_limits_the_wave_of_each_stem`: "4 columns hold 1,024 frames", 1,024 for 600.
  * Test 10, `each_failure_of_the_stems_removes_their_waves`: "unstored: the stems", 4 columns in each stem for none.
  * Test 11, `the_trim_limits_the_wave_of_each_stem`: "the trim", 19,968 for 10,000.
  * Test 12, `the_last_stored_gives_its_short_column_to_each_stem`: 1,024 for 868.
  * Test 9, `a_stored_with_no_peaks_gives_no_column_and_sets_the_ready_count`, passed at once.  Mutant by hand, restored: with a `stored` that returns on empty `peaks`, it failed on the ready count, 0 for 294,400.
  * One more mutant by hand, restored: with the `put` before the check of the failure in `stored`, test 10 failed on "unstored: a stored after the failure", 4 columns in each stem for none.
  * The log assert of test 10 has its mutant in Step 4, with the line.
  * On the real code: 55 passed, with M2's tests 10 to 13 and no change of their asserts.
* [x] Step 3: each lane gets its wave, with tests 13 to 15.  Done 2026-12-10.  The first failed assert of each wasm test in Chrome, with the `growing_wave_of` of M2:
  * Test 13, `each_lane_of_a_growing_song_has_its_wave`: "the mix lane", `None` for the link's wave of 11 columns.
  * Test 13b, `each_lane_of_a_capture_with_no_live_stems_has_its_wave` (`app/src/listen/web/tests/input.rs`, with the spy that removes `setSinkId`): the same assert.
  * Test 14, `the_lanes_view_draws_the_wave_of_each_lane`: "the mix lane draws the original's wave", 0 lines for 889.
  * Test 15, `growing_stem_waves`: its shape asserts passed at once, since the painter is M2's.  It failed first on "Missing snapshot".  Mutants by hand, each restored: with a `wave_pixels` that ignores the frames of the wave, the count of the pixels failed, 645 for 500.  With a painter that draws no wave on a lane with a band, "one line for each pixel of the wave" failed, 0 for 500.  The assert on the order of the lines and the band has no mutant of its own: M2's test has the same assert on the same painter.
  * The new snapshot is `app/tests/snapshots/growing_stem_waves.png`.  No other snapshot changed.
  * On the real code: `web-test --browser chrome`, each crate passed, 378 tests of `app`'s lib.  `cargo test -p app --test listen`: 32 passed.
* [x] Step 4: the log line and `e2e capture-separate`, with tests 16 to 18.  Done 2026-12-10.  The first failed assert of each test:
  * Test 16, `the_log_line_of_the_stem_lanes`: with a `line` of no text, "" for the line of a new value.
  * Test 17, `each_stored_with_peaks_logs_the_line_of_the_stem_lanes` (Chrome): with a link that logs nothing, no line for the line of `StemOverviews::line(600)`.
  * Mutant by hand, restored: with the log before the check of the failure and before the `put`, test 17 failed (a line with 0 columns for 2), and test 10 failed on its log assert ("unstored", one line of the stem lanes for none).
  * Test 18, `the_line_of_the_stem_lanes_is_checked_against_its_stored_frames`: with a `stem_waves_ok` that passes each line, "a line with no column size".
  * Mutants by hand, each restored: with each of the 7 rules of `stem_waves_ok` off in turn, test 18 failed on a bad line of that rule: "columns of 300 frames", "a stem with fewer columns", "no column", "columns past the stored frames", "a gap of one column", "a peak above 1", "each stem is silent".
  * On the real code: `cargo test -p app --lib listen`, 110 passed.  `web-test --browser chrome tests::growing`, 56 passed.
* [x] Step 5: the docs.  Done 2026-12-10, with no commit of its own.  `docs/ARCHITECTURE.md` changed with Step 3 (the waveforms of the stem lanes and the mix lane) and with Step 4 (the log line and the check of `e2e capture-separate`).  The module doc of `xtask/src/e2e.rs` and the doc of the field `peaks` in `protocol/src/lib.rs` changed with Step 4.  The doc comments of `Link`, `growing_wave_of` and the module doc of `growing.rs` changed with their steps.  The doc of `paint_growing_lane` is still true.  `README.md` says nothing of the waveform of a capture, so it did not change.  No UI text changed.
* [x] `web-test` in Chrome and in Safari, the e2e runs and `check --tier push`.  Done 2026-12-10, at the commit of Step 4, on the Apple silicon Mac, with Chrome 158 and Safari 27.2.
  * `cargo run -p xtask -- web-test --browser chrome`: each crate passed.  `app`: 379 tests of its lib and 134 of `tests/web.rs`, with tests 7 to 14, 13b and 17.
  * `cargo run -p xtask -- web-test --browser safari`, once: each crate passed, with the same counts.
  * `e2e capture-separate --browser chrome --weights <the f16 model>`: passed, with the new check.  The first line of the stem lanes after the click, which the check read: "listen: the stem lanes at 8192 stored frames have columns of 256 frames: bass 32 (peak 0.289), drums 32 (peak 0.486), other 32 (peak 0.105), vocals 32 (peak 0.000), guitar 32 (peak 0.000), piano 32 (peak 0.000)".  The last of its 51 lines: "listen: the stem lanes at 407623 stored frames have columns of 256 frames: bass 1593 (peak 0.335), drums 1593 (peak 0.486), other 1593 (peak 0.429), vocals 1593 (peak 0.000), guitar 1593 (peak 0.221), piano 1593 (peak 0.170)".  It has the short last column: 1,593 columns hold 407,808 frames.  The original lane had 1,592 columns for 407,623 kept frames.
  * `e2e capture-input --browser chrome`: passed.
  * `e2e capture-play --browser chrome --weights <the f16 model>`: passed.  Its last line of the stem lanes shows two joins: "listen: the stem lanes at 3464078 stored frames have columns of 1024 frames: bass 3383 (peak 0.302), ...".
  * The fake route is the evidence of each capture scenario (TD-109).
  * `STEMYLA_PERF_WEIGHTS=<the f16 model> cargo run -p xtask -- check --tier push`: 15 passed.  The perf gate passed in Chrome (chunk lower quartile 3.44 s, bound 3.77 s) and in Safari (5.49 s, bound 5.91 s).
  * `git diff --stat 4b2e93c..HEAD` names files of `app/`, `xtask/`, `docs/` and `protocol/src/lib.rs` (2 lines of doc text).  No file of `worker/`, `decoder/`, `writer/` or `engine/` changed.  The one change in `app/tests/snapshots/` is the new `growing_stem_waves.png`.
* [x] The review rounds.  Done 2026-12-10: 3 rounds, 12 agents, 735,343 tokens, 20.2 wall minutes, 0 interventions.  The log is `docs/reviews/graphs-while-live-m4.md`.
  * Round 1, 2026-12-10: 1 confirmed should-fix (1-1, VERIFY-1), 5 nits, and 4 missed mutants of `StemApp::growing_wave_of`, refuted (wasm32 only).  Fixed: 1-1, with a case of test 16 after a join.  With the column size fixed at 256, the case failed: "columns of 256 frames" for "columns of 512 frames".  Fixed nits 1-2 to 1-5 in words.  Nit 1-6 has no change: `StemOverviews::clear` allocates 197 kB one time for each failed capture, and a clear in place needs a change of `engine`.
  * Round 2, 2026-12-10: 3 nits, and no mutant in the diff.  Fixed 2-1 (the doc of `StemOverviews::line` names the stem that gives the column size) and 2-3 (a sentence of 29 words).  Nit 2-2 has no change: a first `stored` of fewer than 256 frames gives a line of 0 columns, which the e2e check refuses.  The scenario's `stored` has 8,192 frames.
  * Round 3, 2026-12-10: 2 nits, and no mutant in the diff.  No fix and no commit.  Nit 3-1: a quiet first `stored` prints the peak 0.000 for each stem, and the e2e check of the first line then fails.  The capture starts at the first sound.  Nit 3-2: the doc of `StemOverviews::line` states the equal counts for each stem of `STEMS`.  The worker names the 6 stems in each `stored`.  The stop rule of decision 0024 holds, so round 3 is the last round.

## Surprises and discoveries

* 2026-12-10, Step 1: the first form of test 6b made its 4,097 columns with the columns of a reference `GrowingOverview`.  That reference joins at 4,097 columns, so the helper gave 2,048 columns of 512 frames, and the test failed on the real code: the column frames were 256 for 512.  The test now makes its first columns by hand, and the helper `peaks_of` asserts its count.
* 2026-12-10, Step 3: in the snapshot `growing_stem_waves`, the wave of a stem passes the playable edge, and covers the start of the label "separating": the label and the wave have the same colour.  The plan asks for the wave to the ready count, under the band, so the code does that.  The ready count passes the playable edge by less than one block of the reader, 32,768 frames (`engine::source::playable_edge`).  That is 0.74 s: a few pixels of a long capture, and up to 64 of 860 pixels of a capture of 10 s.  The snapshot has 30,000 frames.  A question for the team leader: is that label good enough for a short capture?
* 2026-12-10, the e2e runs: `e2e capture-separate` has a small chunk, so a `stored` comes each 8,192 frames, and the page logged 51 lines of the stem lanes in a capture of 9 s.  With the default chunk, `e2e capture-play` logged 12 lines in 79 s.  The plan's "about one each step of the demixer" holds.
* 2026-12-10, the e2e runs: the vocals stem of the test song has the peak 0.000 in each line.  The check asks for one peak above 0, so it passed.

## Decision log

* 2026-12-10, agent (M4's team leader): the native type is `listen::LaneOverview`.  Its `put` takes interleaved stereo, as the capture's block is.  `put_kept` and `wave_frames` leave, since the type has their code.  M5 adds what its memory path needs.
* 2026-12-10, agent (M4's team leader), after the plan review: the 6 stems of a job are `listen::StemOverviews`, native, with the routing by name, the clamp, the clear and the log line.  Reason: M5 needs each of them with no `Link`; in `Link` they are wasm32 only, and M5 must then copy them.
* 2026-12-10, agent (M4's team leader): after a join, the last part of a lane of less than one joined column can stay without a line until the end.  Reason: `GrowingOverview` shows whole columns only (M1), and the kept song's overviews replace the lanes at the end.
* 2026-12-10, agent (M4's team leader): `Link::stored` takes the names of the stems with the peaks, and finds each lane by its name.  Reason: the wire gives the order of `stems`, and the link's lanes have the order of `STEMS`; a name is the tie with no assumption.
* 2026-12-10, agent (M4's team leader): the mix lane keeps its fill and its band, and draws the original's waveform under the band, to the live edge.
* 2026-12-10, agent (M4's team leader): the page logs one line of the stems' columns at each `stored` with peaks.  The line holds the stored frames, so `e2e capture-separate` checks it.  `capture-play` gets no new check.
* 2026-12-10, agent (M4's team leader): the peak of the log line is a fold of the lane's columns, in `app`.  `GrowingOverview` keeps the same value for its scale, but has no accessor.  Reason: the fold runs one time for each `stored`, only for a log line; an accessor is a change of `engine` for a log line.

* 2026-12-10, agent (M4's implementer): Step 1 also changes `Link::original` to `LaneOverview`, which the plan has in Step 2.  Reason: Step 1 removes `put_kept` and `wave_frames`, and the link was their only caller, so the wasm32 build needs the change in the same commit.
* 2026-12-10, agent (M4's implementer): `StemOverviews::line` comes with Step 4, with its test 16, not with the type in Step 1.  Reason: each step commits no code without a test.
* 2026-12-10, agent (M4's implementer): `StemOverviews::put` reads the names and the lists in pairs, so a count of lists that differs from the count of names gives no panic.  The decoder refuses such a `stored` (M3).  `StemOverviews::clear` replaces the value with a new one.

* 2026-12-10, agent (M4's implementer): test 13 is one function, `assert_each_lane_of_a_growing_song_has_its_wave(source, live_stems)`, and tests 13 and 13b call it.  Test 13b is in `input.rs`, where the spy of `setSinkId` is.
* 2026-12-10, agent (M4's implementer): `growing_harness` takes `[Option<Wave>; 7]`, one wave for each lane of `GROWING_LANES`.

* 2026-12-10, agent (M4's implementer): `stem_waves_of` reads the lanes of the line as 6 entries in the order of `STEMS`, each with its name first.  Reason: a search for the next "(peak" after a name took the peak of the next stem when a stem had none.
* 2026-12-10, agent (M4's implementer): the column size of the log line is that of the first stem.  Each stem of one job gets the same count of columns, so each has the same column size; `stem_waves_ok` checks the counts.
* 2026-12-10, agent (M4's implementer): the wire text of `protocol/src/lib.rs` did not say what the page does with `peaks`.  The doc of the field `peaks` now has one sentence on the link.  No code of `protocol/` changed.
* 2026-12-10, agent (M4's team leader): a stem's wave can pass the playable edge by at most one block of the reader, and then draws under the start of the label "separating".  It stays, and the label does not move.  Reason: the parent plan sets the draw limit to the ready count; the PR names it for the maintainer.

## Outcomes and retrospective

Written 2026-12-10.

Achieved:

* Each stem lane of a growing song draws its waveform to the ready count, from the peaks of each `stored`.  The separator gives the peaks to the link in `onmessage`, so a hidden tab keeps them.
* The mix lane draws the original's waveform to the live edge, under its band.
* A failure of the stems removes their waveforms; the original lane keeps its waveform.  The trim limits each wave.  A capture with no live stems draws its stems too.
* Two native types in `app/src/listen.rs`, with no `Link` and no JS type: `LaneOverview` (one lane) and `StemOverviews` (the 6 stems of a job, with the routing by name, the clamp, the clear and the log line).  M5 uses both.
* `put_kept` and `wave_frames` left; `LaneOverview` has their code.
* The page logs one line of the stem lanes at each `stored` with peaks, and `e2e capture-separate` checks the first one against its stored frames.
* No wire message, no worker and no file of `engine` changed.
* The review had 3 rounds, 12 agents, 735,343 tokens and 20.2 wall minutes.  Round 1 confirmed one weak test (the column size of the log line after a join).  Rounds 2 and 3 had nits only.

Not achieved, or left for later:

* After a join, the last part of a lane of less than one joined column has no line until the end.
* A stem's wave can pass the playable edge by at most one block of the reader, and then draws under the start of the label "separating".  The PR names it for the maintainer.
* `StemOverviews::clear` allocates 6 new buffers (197 kB) one time for each failed capture.  A clear in place needs a change of `engine`.
* `e2e capture-separate` checks the first line of the stem lanes only.  A first `stored` of fewer than 256 frames, or a first `stored` with each peak below 0.0005, fails the check on a correct page.  The scenario's first `stored` has 8,192 frames, from the first sound.
* The tab route did not run (TD-109).  No e2e scenario ran in Safari; `web-test` and the perf gate did.
* The e2e scenarios ran at the commit of Step 4.  The review fixes after it changed tests, comments and docs only, and the scenarios did not run again.

To do differently:

* Ask the plan reviewer where the next milestone needs each new function.  The first plan had the stems' routing and log line in `Link`, which is wasm32 only; the review moved them to a native type before any code.
* Pin each number of a log line in the case where it changes.  The column size of the line had tests only before a join, and round 1 found it.
* Set `CHROMEDRIVER` for the push check from the start.  The first push check failed at the perf gate without it, after 13 lines.
* Write a `no change:` reason of the review log with no semicolon; `review log-check` reads a semicolon as the end of the action.

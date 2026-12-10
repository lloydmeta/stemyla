# Waveforms while a capture grows, M2: the original lane draws its waveform while the song grows

## Purpose

M2 of `docs/plans/completed/graphs-while-live.md`.  Today, the original lane of a growing song is a plain fill.  After M2, it draws its waveform up to the live edge, while the capture runs.  The user sees the shape of the capture at once.  M2 also makes the painter that M4 and M5 use for the stems: it takes the columns, the column frames and the scale of any lane.  M2 changes no wire message and no worker.

## Context and orientation

Terms:

* Growing song, live edge, playable edge, overview: as the parent plan defines them.
* Link: `app::listen::growing::Link`, the state that the capture glue, the separator and `StemApp` share.  It exists only for a capture whose separation started at the click, so only with the model loaded.
* Kept samples: the samples of a block that the capture writes to its file, `Pushed::write` of `Capture::push`.  The zeros before the first sound are not kept.
* Wave: the waveform of one lane of a growing song.
* Pixel: one column of 1 point of the lane's rectangle.

The state at `8e78f5b`:

* `engine::overview::GrowingOverview` (M1): `new()`, `put_frame(left, right)`, `put_columns(columns)`, `columns()`, `column_frames()`, `frames()` and `scale()`.  `columns()` holds whole columns only.  `scale()` allocates 16 kB for each call.  `docs/plans/completed/graphs-while-live-m1.md` gives the rules.
* `on_block` (`app/src/listen/web.rs`) copies each block to `State::scan`.  `Capture::push(&scan)` gives `Pushed::write`, the range of the kept samples in `scan`.  If the backlog takes the block, `s.kept` grows by the kept frames, and `link.grow(s.kept)` sets the live edge.  If the backlog refuses the block, nothing is kept.
* `finish` (`app/src/listen/web.rs`) calls `link.trim(frames)` at each stop that keeps a file and is not `Stop::Gone`.  `frames` is the kept song without the zeros at its end, or the frames written after a failed write.  So it can be less than the live edge, and it comes at most one time for each capture.
* The live edge counts the blocks that the backlog accepted, before their writes.  After a failed write, `fail` drops the blocks that wait, so the file holds only the first part of the accepted samples.
* `listen::paint_growing_lane(painter, rect, view, span, color)` (`app/src/listen.rs`) paints a fill to `LaneSpan::filled` and the hatched band.  It has `mutants::skip`, since it only paints.
* `StemApp::lanes_view` (`app/src/lib.rs`) calls it for each lane when `growing_live()` gives the live edge.  `lanes_view` compiles for native and for wasm32; `self.growing` is wasm32 only.
* `draw_wave` (`app/src/lib.rs`) paints the lanes of each other song: for each pixel, one vertical line from the lowest low to the highest high of its columns.  Its half height is `rect.height() * 0.45 * scale`.
* `app/tests/listen.rs` has `growing_harness`, which paints the 7 lanes with `paint_growing_lane`, and 3 snapshots: `growing_playing`, `growing_no_live` and `growing_first_part`.
* `app/src/listen/web/tests/growing.rs` has the wasm tests of the link, with a fake separation worker (`link(app)`, `grow`).
* `e2e capture` runs with no model, so it has no link and no growing song.  `e2e capture-separate` and `capture-play` have a growing song; they need a GPU and the model.  So the parent plan's M2 line that names `e2e capture` for the log line cannot hold.  The team leader gives the orchestrator a diff of that line: `e2e capture-separate` asserts the log line, and `e2e capture` still passes.

## Plan of work

Each new test fails first, on an assert.  Write the test against a body that compiles and gives a wrong value, such as no pixel.  Record the failed assert of each test in Progress.  Run `cargo run -p xtask -- check --tier commit` before each commit, and sign each commit.  Each step is one commit.

The simplest design that the parent plan allows: one pure function that gives the lines of a wave, one painter argument, one field of the link, and one log line.  No new module, no new crate, no new type in `engine`.

### Step 1: the lines of a wave (`app/src/listen.rs`)

```rust
/// The waveform of one lane of a growing song.
#[derive(Clone, Copy, Debug)]
pub struct LaneWave<'a> {
    /// Whole columns, each of `column_frames` frames, from frame 0.
    pub columns: &'a [(f32, f32)],
    pub column_frames: u64,
    /// The scale of the lane: `GrowingOverview::scale()`.
    pub scale: f32,
    /// The lane draws its wave only before this frame.
    pub frames: u64,
}

/// For each pixel of a lane of `pixels` pixels that spans `view` frames:
/// the pixel, and the lowest low and the highest high of its columns.
pub fn wave_pixels(wave: &LaneWave, view: u64, pixels: usize) -> impl Iterator<Item = (usize, f32, f32)>;
```

The rules of `wave_pixels`:

* The end of the wave is `end`: the smallest of `wave.frames`, `view` and `columns.len() * column_frames`.  So a caller with a wrong `frames` gets no panic and no column that does not exist.
* Pixel `x` spans the frames from `x * view / pixels` to `(x + 1) * view / pixels`, with integer division in `u64`.  It gives a line only if its first frame is less than `end`.
* Its columns are `a..b`.  `a` is its first frame / `column_frames`.  `b` is the smaller of its last frame and `end`, divided by `column_frames` and rounded up.  `b` is at least `a + 1`.  `b` is at most `columns.len()`, because `end` is; the code has no second clamp.
* Each product is in `u64`, never in `usize`: the page is wasm32, where `x * view` passes 32 bits.  The product `columns.len() * column_frames` uses `saturating_mul`.
* Its low is the lowest low, and its high is the highest high, with `f32::min` and `f32::max`, so a NaN is ignored.  A pixel whose low or high is not finite gives no line.  (`draw_wave` draws such a pixel with `f32::MAX`; that code is not in this milestone.)
* `view` of 0, `pixels` of 0, `column_frames` of 0 or no column gives no pixel, with no panic.
* It allocates nothing: it gives an iterator.
* The scale is not applied here.  The painter applies it.

`paint_growing_lane` gets one more argument, `wave: Option<&LaneWave>`, after `span`.  With `Some`, it paints one vertical line of 1 point for each pixel of `wave_pixels`, over the fill.  The pixels are `rect.width().max(1.0) as usize`.  The line is at `rect.left() + x + 0.5`, from `mid - high * half` to `mid - low * half - 0.5`, with `half = rect.height() * 0.45 * wave.scale`, as `draw_wave` paints it.  The colour is `color`; the fill stays at `color.gamma_multiply(0.55)`.  It paints the wave before the band, so the band and its label stay on top.  With `None`, it paints as today.  Each caller that exists passes `None` in this step.

Tests, in the tests of `app/src/listen.rs`, with hand-made columns:

1. The bound of `frames`: 8 columns of 100 frames, `view` 1,000, 10 pixels, `frames` 450.  The pixels are 0 to 4.  Pixel 4 (frames 400 to 500) has column 4 only.  With `frames` 400, the pixels are 0 to 3.  With `frames` 401, the pixels are 0 to 4.  Test 1b, `frames` in a pixel: 8 columns of 100 frames, `view` 800, 4 pixels, `frames` 250.  The pixels are 0 and 1.  Pixel 1 (frames 200 to 400) has column 2 only: column 3 holds the loudest value of the lane, and pixel 1's high does not have it.
2. The bound of the columns: the lane of test 1 with `frames` 10,000 gives pixels 0 to 7, and no panic.
3. The value: each column has its own low and high.  The first case has more columns than pixels: 8 columns, 4 pixels, `view` 800.  Each pixel has the lowest low and the highest high of its 2 columns.  In one pixel, the lowest low is in the second column and the highest high is in the first.  With more pixels than columns (2 columns, `view` 200, 8 pixels), each pixel has the column of its first frame.  Test 3b, more pixels than frames: 2 columns of 2 frames, `view` 4, 8 pixels.  Each of the 8 pixels gives a line: pixels 0 to 3 have column 0, and pixels 4 to 7 have column 1.  It pins "`b` is at least `a + 1`", for a first block of few frames in a wide lane.
4. A pixel whose frames are not a whole count of columns: 3 columns of 100 frames, `view` 300, 2 pixels.  Pixel 0 (frames 0 to 150) has columns 0 and 1.  Pixel 1 (frames 150 to 300) has columns 1 and 2.
5. A NaN: a column `(NaN, NaN)` beside a column with values gives the values.  A pixel with only `(NaN, NaN)` gives no line, and the next pixel gives its line.  A pixel with one bound that is not finite gives no line (review round 1).
6. Nothing to draw: `view` 0, `pixels` 0, `column_frames` 0, no column, and `frames` 0 each give no pixel.  `view` 0 is the test of the `view` term of `end`.  `column_frames` of `u64::MAX` with 2 columns gives no panic.
7. The largest lane: 4,096 columns of 32,768 frames, `view` and `frames` of `1 << 27`, 4,096 pixels: 4,096 pixels come, and pixel `x` has column `x`.  A native test has a `usize` of 64 bits, so the same values also run as a `#[wasm_bindgen_test]` in `app/src/listen/web/tests/growing.rs`, through a shared helper.  That test pins the `u64` arithmetic in the page.

UI tests, in `app/tests/listen.rs`:

8. `growing_harness` takes an optional wave for the original lane.  A new snapshot test, `growing_original_wave`, paints `playing_row()` with a wave of a known signal whose columns end at 3/4 of the live edge.  Before the painter change, the test fails on its first assert: see test 9.  The 3 snapshots that exist do not change: `git status` shows no change of their files.  This shows that a lane with no columns paints as today.
9. The same test first asserts on shapes, not on pixels.  It paints one lane alone with `paint_growing_lane` in an `egui::Context` (`ctx.run_ui`, as `app/src/rename_tests.rs` does), and reads the shapes of the output.  A vertical segment has two points with the same `x`; the band's lines slope, so they do not count.  If the shapes of an `egui` output are not readable in a test of `app/tests/`, report that to the team leader before another design.  The asserts:
   * The lane's rectangle has a whole width (860 points, as `growing_harness`), and `wave.frames` is 3/4 of `view`, so `x_of(wave.frames)` is `left + 645`.  A pixel's line is at `left + x + 0.5`.
   * The count of the vertical segments in the rectangle equals the count of `wave_pixels`, 645.
   * No vertical segment has `x >= x_of(wave.frames)`, and one has `x == x_of(wave.frames) - 0.5`.
   * With `None`, the count is 0.  With `Some` wave of no columns, as the app has before 256 kept frames, the count is 0.
   * The order: a lane with a band (`lane_span(false, live, edge)`) and a wave.  In the output, each vertical segment comes before the first sloped segment.  M4 needs this order; the original lane has no band.

### Step 2: the link holds the wave of the original lane (`app/src/listen/growing.rs`, `app/src/listen/web.rs`)

* `Link` gets `original: RefCell<GrowingOverview>` and `original_scale: Cell<f32>`, which starts at 1.
* `Link` is wasm32 only, and `.cargo/mutants.toml` excludes `growing.rs` and `web.rs`.  So the two pieces of logic are pure functions in `app/src/listen.rs`, with native tests:
  * `listen::put_kept(overview: &mut GrowingOverview, kept: &[f32])`: `kept` is interleaved stereo.  It gives each frame to `put_frame`, in order.  It asserts an even length, as `Capture::push` does.
  * `listen::wave_frames(overview_frames: u64, limit: Option<u64>) -> u64`: the smaller of the two, or `overview_frames` with no limit.
* `Link::put_original(&self, kept: &[f32])` calls `put_kept`.  Then it sets `original_scale` from `scale()`, each time.  A block has about 1 s of frames, so this is one allocation of at most 16 kB each second, and never in a draw.
* `Link::original_wave<R>(&self, f: impl FnOnce(&LaneWave) -> R) -> R`: gives `f` the columns, the column frames, the kept scale, and `frames`.  `frames` is `wave_frames` of the overview's `frames()` and the trim's limit.  A closure keeps the `RefCell` borrow inside the link.  The implementer can give a `Ref` in place of the closure if a test or `lanes_view` needs it; record it.
* `on_block`: its first borrow scope also gives out `pushed.write`.  Its second scope calls `link.put_original(&s.scan[write])` just before `link.grow(s.kept)`, inside `if queued.is_ok()`.  `s.scan` holds the block until the next block.  It copies no block (MEM-1): `put_original` borrows `scan`.
* So the overview holds the samples that the backlog accepted, in the order of the file, and a refused block adds nothing.  After a failed write, the file holds only the first part of them; `trim(written)` then limits the wave.
* Memory: one `GrowingOverview` reserves 4,096 pairs, 32 kB, for each link (MEM-4).
* `on_block` runs outside egui frames, and no `await` holds a borrow, so the `RefCell` never has two borrows.

Native tests, in the tests of `app/src/listen.rs`:

10a. `put_kept`: 3 slices of a known signal, whose lengths are not multiples of 512 samples, so a column spans two slices.  The columns equal those of a reference: `GrowingOverview::put` of the two sides of the whole signal.  The slices have other values, so a wrong order fails.
12a. `wave_frames`: `(2_000, Some(1_000))` gives 1,000; `(2_000, Some(3_000))` gives 2,000; `(2_000, None)` gives 2,000.
14. `put_kept` with an odd length panics (`#[should_panic(expected = ...)]`).  This test fails first on "did not panic".

wasm tests, in `app/src/listen/web/tests/growing.rs` (or the test file of the capture, where the helpers are).  The blocks go straight to `on_block`, with a source of zeros and `block_frames` of 10 s, as `a_block_after_a_full_backlog_is_never_written` (`app/src/listen/web/tests.rs`) does.  The asserts run before the stop, since the worklet's last block of zeros is kept after the first sound:

10. The order and the kept part: a capture with a link gets 3 blocks of a known signal.  The first block starts with zeros, so its kept part starts in the block.  No block's kept part is a multiple of 256 frames, so a column spans two blocks.  Each block has other values, so a wrong order fails.  The columns of the link equal those of a reference: a `GrowingOverview` that gets the kept samples of the 3 blocks, from the first sound.  `column_frames` is 256, and `frames` is the whole columns of the live edge: `live / 256 * 256`.
11. The scale: before any block it is 1.  After blocks whose loudest column has the magnitude 0.5, the wave's scale is 2.  After one more block with the magnitude 1, it is 1.
12. The trim: with a wave of more than 1,000 frames, `trim(1_000)` gives `frames` 1,000, and the wave line of Step 4 ends with `, 1000 frames`.  The test keeps the page's log (`decode_tests::start_log`), and the trim logs that line one time (review round 3).  With no trim, `frames` equals the overview's frames.
12b. A failed write: in the fixture of `a_silent_capture_cancels_and_a_failed_write_ends_with_its_frames` (`app/src/listen/web/tests/separate.rs`), with a link, the wave's `frames` is at most `Finished::written` after the end.
13. A refused block: with the fixture of `a_block_after_a_full_backlog_is_never_written` (`Script::Hold`, `max_waiting` of 2) plus a link, 4 blocks go in.  After the 4th, the link's columns and `frames` equal those of a reference of the first 3 blocks.  After the release and one more block, they still do.

### Step 3: `lanes_view` gives the wave to the painter (`app/src/lib.rs`)

* In `lanes_view`, the original lane of a growing song gets `Some` wave from the link.  Each other lane gets `None`; M4 gives the stems theirs.
* The choice is in one small function that a test can call, not in the paint code, for example `StemApp::growing_wave_of(lane, f)`.  On a native build, it gives `None`.
* wasm test 15, in `app/src/listen/web/tests/growing.rs`: an app with a growing song whose capture got blocks.  The original lane has a wave with the link's columns and `frames`.  Each stem lane has none.  An app with no growing song has none for each lane.
* wasm test 16 (VERIFY-1: without it, a `lanes_view` that passes `None` passes each other check).  It runs `ctx.run_ui(input, |ui| app.lanes_view(ui))`, as `app/src/rename_tests.rs` runs a private method, for an app with a growing song whose capture got blocks.  `lane_rects` has 8 rectangles: `make_lanes` puts the mix lane first, then the 6 stems, then the original.  The output has vertical segments in `lane_rects[7]` (the original), with the count of `wave_pixels` for that width, and none in the 7 other rectangles.  The playhead is one vertical segment across all lanes: the test leaves it out by its height or its colour.  It fails first with `None` passed in `lanes_view`.

### Step 4: the log line and `e2e capture-separate` (`app/src/listen.rs`, `app/src/listen/growing.rs`, `xtask/src/e2e/capture.rs`)

* `listen::original_wave_line(columns, column_frames, frames) -> String` gives `listen: the original lane has {columns} columns of {column_frames} frames, {frames} frames`.  A native test pins the text (test 17), as `the_log_lines_of_capture_play` does for `stored_line`.
* `Link::original_wave_line(&self) -> String` makes the line from the wave.  `Link::trim` logs it, after it sets the limit.  So the line comes at the stop, at most one time for each capture, and `frames` is the clamped value that the lane draws to (test 12).
* `xtask/src/e2e/capture.rs`: a pure function `original_wave_ok(line, kept_frames) -> Result<(), String>` with tests (test 18).  It passes when all of these hold:
  * the line has the three numbers;
  * `columns` is from 1 to 4,096 (the scenario keeps some seconds of sound; a capture of fewer than 256 frames has 0 columns);
  * `column_frames` is 256 times a power of two;
  * `frames` is at most `columns * column_frames` and at most `kept_frames`;
  * `kept_frames - frames` is less than `column_frames`.
* The last rule holds because the part of the capture that is not in a whole column is less than one column (M1), and the trim's limit is at most the frames written.
* Test 18 gives a good line, and one bad line for each rule.  The bad lines: no line, 0 columns, 4,097 columns, and a column size of 300.  Also `frames` past the columns, `frames` past the kept frames, and a gap of one column or more.
* `capture-separate` takes `kept_frames` from the line `listen: capture stopped (User): N frames`, with `stopped_frames`.  `trim` runs in `finish`, so the wave line comes before the stop line.  The scenario looks for it from the mark before the click of "Stop listening", and checks it with `original_wave_ok`: "the original lane has the waveform of the kept song".
* This step makes the parent plan's M2 acceptance line wrong (it names `e2e capture`).  Before the commit, the team leader gives a step checkpoint with the diff of the parent plan.  The commit adds the parent plan by name.
* Run, in Chrome on this Mac: `cargo run -p xtask -- e2e capture-separate --browser chrome --weights third_party/models/<the model file>` (with the absolute path), and `cargo run -p xtask -- e2e capture --browser chrome`.  `docs/references/local-browser-testing.md` gives the setup.  On macOS, the fake route is the evidence (TD-109).

### Step 5: the docs (DOC-1)

* `docs/ARCHITECTURE.md` ("Listen…"): where it says that the lanes have no waveform until the end, say that the original lane draws its waveform to the last whole column before the live edge, from the blocks of the capture, and that the stems have none until the end.  M4 changes the stems' part.
* The doc comments of `paint_growing_lane`, `Link` and `on_block`.  Also the module doc of `xtask/src/e2e/capture.rs`, if it lists what `capture-separate` checks.
* `README.md` only if it says that the lanes of a capture have no waveform.
* `docs/plans/completed/listen-along-m3.md` is a completed plan, so it stays.
* A doc change goes in the commit of the step that makes the doc wrong.  Step 5 is a last check, and a commit only if something is left.

### Acceptance

* `cargo test -p app --lib listen` and `cargo test -p app --test listen` pass, with tests 1 to 9, 10a, 12a, 14 and 17.
* `cargo run -p xtask -- web-test` passes in Chrome, with tests 7 (wasm), 10 to 13, 15 and 16.
* `cargo test -p xtask` passes, with test 18.
* `cargo run -p xtask -- e2e capture-separate` passes in Chrome with the model, with the new check.  With no GPU or model, the team leader lists it under "Not verified".
* `cargo run -p xtask -- e2e capture` passes in Chrome.
* `cargo run -p xtask -- check --tier push` passes.
* Each test failed first on an assert, but test 14, which failed on "did not panic".  A test that passes at once, such as test 13 or 12b with the right order of the code, gets a mutant by hand: the implementer breaks the code, sees the failed assert, and records it.

## Validation and acceptance

* The commands of "Acceptance".
* `git diff --stat 8e78f5b..HEAD` names `app/`, `xtask/`, `docs/` and no other folder.  No file of `protocol/`, `worker/`, `decoder/`, `writer/` or `engine/` changes.
* The 3 snapshots that exist in `app/tests/snapshots/` (`growing_playing`, `growing_no_live`, `growing_first_part`) do not change.

## Idempotence and recovery

Each step is one signed commit on `graphs/while-live`.  A session that resumes reads Progress below.  After Step 1 or Step 2 alone, the app paints as before, since each caller passes `None`.  A revert of Step 3 turns the waveform off and leaves the rest unused.

## Progress

* [x] Step 1: `LaneWave`, `wave_pixels` and the painter argument, with tests 1 to 9 (1b and 3b too; test 7 also as a wasm test).  Done 2026-12-09.  The first failed assert of each test, with a `wave_pixels` that gives no pixel and a painter that ignores the wave:
  * Test 1, `a_wave_ends_at_its_frames`: "pixel 4 spans the frames 400 to 500, and has column 4 only", no pixel for 5.
  * Test 1b, `a_pixel_has_no_column_after_the_frames_of_the_wave`: "pixel 1 spans the frames 200 to 400, and has column 2 only", no pixel for 2.
  * Test 2, `a_wave_ends_at_its_columns`: no pixel for 8.
  * Test 3, `a_pixel_has_the_lowest_low_and_the_highest_high_of_its_columns`: "more columns than pixels", no pixel for 4.
  * Test 3b, `a_pixel_of_no_whole_frame_has_the_column_of_its_first_frame`: no pixel for 8.
  * Test 4, `a_pixel_has_each_column_that_it_touches`: "pixel 0 has the frames 0 to 150, and pixel 1 the frames 150 to 300", no pixel for 2.
  * Test 5, `a_nan_column_is_ignored_and_a_pixel_of_nan_gives_no_line`: no pixel for 2.
  * Test 6, `a_wave_with_nothing_to_draw_gives_no_pixel`: "the frames of the columns saturate", no pixel for 4.  Its other asserts ask for no pixel, so they passed at once.  With the `view` term out of the end of the wave, "view 0" failed: 4 pixels for none.
  * Test 7, `the_largest_lane_gives_each_pixel_its_column`: 0 pixels for 4,096.  In Chrome, `the_largest_lane_gives_each_pixel_its_column_in_the_page` failed on the same assert.
  * Tests 8 and 9, `growing_original_wave`: with the stub of `wave_pixels`, "the wave ends at 3/4 of the view", 0 for 645.  With the real `wave_pixels` and a painter that ignores the wave, "one line for each pixel of the wave", 0 for 645.
  * Mutants by hand, each restored: without `b` at least `a + 1`, test 3b failed (6 pixels for 8).  Without the end of the wave in `b`, test 1b failed (pixel 1 had the loudest column).  With `b` rounded down, test 4 failed (pixel 0 had column 0 only).
* [x] Step 2: the link holds the wave of the original lane, with tests 10 to 14 (10a, 12a and 12b too).  The wave line part of test 12 comes with Step 4.  Done 2026-12-09.  The first failed assert of each native test, with a `put_kept` that does nothing and a `wave_frames` that gives 0:
  * Test 10a, `put_kept_gives_each_frame_in_its_order`: no column for 5.
  * Test 12a, `the_wave_ends_at_the_limit_of_the_trim`: 0 for 1,000.
  * Test 14, `put_kept_refuses_an_odd_length`: "test did not panic as expected".
  * The first failed assert of each wasm test in Chrome, with the link's code and an `on_block` that does not call `put_original`:
  * Test 10, `the_wave_of_the_original_lane_holds_the_kept_samples_in_their_order`: no column for the 27 of the reference.
  * Test 11, `the_scale_of_the_wave_follows_each_block`: "the loudest column has the magnitude 0.5", 1 for 2.
  * Test 12, `the_wave_of_the_original_lane_ends_at_the_trim`: it gives the samples to `put_original`, so it passed at once.  With `original_wave` and no limit, "the frames of the kept song" failed: 2,816 for 1,000.
  * Test 12b, `the_wave_ends_at_the_frames_written_after_a_failed_write`: "the columns hold more than the 11150 frames of the file: 0 columns".  With `original_wave` and no limit, "the wave ends at the frames written" failed: 15,104 for 11,150.
  * Test 13, `the_wave_takes_no_block_that_the_backlog_refuses`: "after the refused block", no column for 48.  With `put_original` before the push to the backlog, the same assert failed: the wave had the 4th block.
  * One more mutant by hand, restored: with `put_original` of the whole block, test 10 failed (3 columns of zeros first).
* [x] Step 3: `lanes_view` gives the wave to the painter, with tests 15 and 16.  Done 2026-12-09.  The first failed assert of each test in Chrome:
  * Test 15, `only_the_original_lane_of_a_growing_song_has_a_wave`: with a `growing_wave_of` that gives `None`, "the original lane", `None` for the link's wave of 11 columns.
  * Test 16, `the_lanes_view_draws_the_wave_on_the_original_lane_only`: with `None` passed in `lanes_view`, "the original lane draws its wave", 0 lines for 889.
* [x] Step 4: the log line and `e2e capture-separate`, with tests 17 and 18.  Done 2026-12-09.  The first failed assert of each test:
  * Test 17, `the_log_line_of_the_original_wave`: with a line of no text, "" for the line.
  * Test 18, `the_line_of_the_original_wave_is_checked_against_the_kept_frames`: with an `original_wave_ok` that passes each line, "no line".
  * Mutants by hand of `original_wave_ok`, each restored.  With 4,097 columns allowed, "4,097 columns" failed.  With 0 columns allowed, "0 columns" failed.  With no least column size, "columns of 128 frames" failed.  With no power of two, "columns of 300 frames" failed.  With no bound of the columns, "frames past the columns" failed.  With no bound of the kept frames, "frames past the kept frames" failed.  With a gap of one column allowed, "a gap of one column" failed.
  * Test 12 has the wave line part: after `trim(1_000)`, `Link::original_wave_line` is "listen: the original lane has 11 columns of 256 frames, 1000 frames".
* [x] Step 5: the docs.  Done 2026-12-09.  `docs/ARCHITECTURE.md` changed with Step 3 (the waveform) and with Step 4 (the log line and the check of `e2e capture-separate`).  `README.md` says nothing of the waveform of a capture, so it did not change.
* [x] `check --tier push`, `web-test`, `e2e capture` and `e2e capture-separate` pass.  Done 2026-12-09, with the changes of Step 4 in the tree, in Chrome 158 on the Apple silicon Mac.
  * `check --tier push`: 12 lines passed.  It ran no perf gate and no GPU test line, since the paths change no code of `roformer/`, `roformer-gpu/` or `worker/`.
  * `web-test --browser chrome`: each crate passed, after Step 3 and after Step 4.  `app` ran 371 tests.
  * `e2e capture --browser chrome`: passed, on the fake route (TD-109).
  * `e2e capture-separate --browser chrome --weights <the f16 model>`: passed.  The page logged "listen: the original lane has 1587 columns of 256 frames, 406272 frames", and the capture kept 406,343 frames.
* [x] The review rounds.  Done 2026-12-09: 5 rounds, and the stop rule of decision 0024 holds at round 5.
  * 2026-12-09: round 1, at `b7bd259`.  No blocker.  1 confirmed should-fix, a weak test that cargo-mutants and the reviewer both found: a pixel with one bound that is not finite.  Test 5 has the case now.  5 nits: 3 fixed in the docs and the plan, and 2 accepted with a Decision log line.  2 missed mutants refuted: their code is wasm32 only, and wasm tests 15 and 16 cover it.  Mutants: 88 tested, 3 missed.
  * 2026-12-09: round 2, at `fe56367`.  No blocker and no should-fix.  2 nits on this plan, both fixed: the words of Step 5 for the end of the wave, and the order of the Decision log.  Mutants: none in the diff.
  * 2026-12-09: round 3, at `42632d0`.  1 confirmed should-fix on VERIFY-1 (3-1): no test read the line that `Link::trim` logs.  Test 12 now reads the page's log; it failed with the log before the limit ("2816 frames" for "1000 frames").  1 nit (3-2), fixed in the docs: the last line of the wave reads the whole column that holds the limit.  Mutants: none in the diff.  Round 4 follows.
  * 2026-12-09: round 4, at `03b9553`, with the late rule.  1 confirmed should-fix (4-1), significant: the sentence that round 3 added to `docs/ARCHITECTURE.md` was false when the last kept frame is in the open column.  The sentence now gives the two cases.  3 nits, reported and not fixed.  Mutants: none in the diff.  Round 5 follows.
  * 2026-12-09: round 5, at `6ba84b0`, with the late rule.  No blocker and no should-fix.  2 nits on wording, reported and not fixed.  Mutants: none in the diff.  It is the last round.

## Surprises and discoveries

* 2026-12-09: `e2e capture` has no growing song, since it runs with no model and `begin_capture_separation` makes the link only with the model ready.  The parent plan's M2 line names `e2e capture` for the log line.  The check goes in `e2e capture-separate`.
* 2026-12-09: a growing song shows 8 lanes, not 7: `make_lanes` puts the mix lane first.  So `lane_rects` has 8 rectangles, and the original lane is `lane_rects[7]`.  The mix lane paints as a stem lane does, and gets no wave.  Tests 15 and 16 assert 8 lanes.
* 2026-12-09: `xtask web-test --browser chrome <filter>` takes about 25 s for one filter on this Mac.

## Decision log

* 2026-12-09, agent (team leader): the log line's check is in `e2e capture-separate`, not `e2e capture`.  Reason: only a capture with the model has a link.  A fake model for `e2e capture` is a new tool for one check; the wasm tests cover the link with a fake worker in CI.
* 2026-12-09, agent (team leader): the painter takes `Option<&LaneWave>`: the columns, the column frames, the scale and the frames to draw to.  Reason: M4 and M5 draw the stems with the same painter, with `frames` as the smaller of the columns' frames and the ready count.
* 2026-12-09, agent (team leader): the link keeps the scale, and sets it after each block.  Reason: `scale()` allocates 16 kB, and a draw runs 60 times a second; a block comes about once a second.
* 2026-12-09, agent (team leader), from the plan review: the loop over a block and the clamp of the trim are pure functions in `listen.rs` (`put_kept`, `wave_frames`).  Reason: `Link` is wasm32 only and outside cargo-mutants.
* 2026-12-09, agent (team leader), from the plan review: the overview holds the samples that the backlog accepted, not the file's.  Reason: the live edge counts them too, and `trim(written)` limits the wave after a failed write.
* 2026-12-09, agent (team leader): the wave has the colour of the lane, over the fill at 0.55, with the half height of `draw_wave`.  Reason: the lane looks the same after the end (decision 2 of the parent plan).
* 2026-12-09, agent (team leader): a pixel with no finite value draws no line.  Reason: `draw_wave` draws a line of `f32::MAX` there; the new code does not copy that.

* 2026-12-09, agent (implementer): `wave_pixels` is `wave_pixels<'a>(wave: &LaneWave<'a>, view: u64, pixels: usize) -> impl Iterator<Item = (usize, f32, f32)> + 'a`.  Reason: the iterator borrows the columns, not the `LaneWave`, so the lifetime is in the signature.
* 2026-12-09, agent (implementer): tests 8 and 9 are one test, `growing_original_wave`, as the plan says.  The shape asserts also pin the two ends of the first line, with a scale of 1.25.  Reason: no other check sees a painter that ignores the scale.
* 2026-12-09, agent (implementer): the shared helper of test 7 is `listen::tests::assert_the_largest_lane_gives_each_pixel_its_column`, `pub(crate)`.  Reason: the page's test in `listen::web::tests::growing` calls it.
* 2026-12-09, agent (implementer): no name or signature of Step 2 changed.  Test 12 gives its samples to `Link::put_original`, with no capture.  Reason: the trim needs only a wave of more than 1,000 frames, and tests 10 and 13 cover `on_block`.
* 2026-12-09, agent (implementer): test 12b is its own test with the fixture's script (`Script::FailAt(3)`).  It asserts that the wave ends at `Finished::written` exactly, after it asserts that the columns hold more.  Reason: "at most" passes with no column.
* 2026-12-09, agent (implementer): the wasm tests of the wave have "wave" in their names.  Reason: `xtask web-test --browser chrome wave` runs them alone.
* 2026-12-09, agent (implementer): the choice of Step 3 is `StemApp::growing_wave_of<R>(&self, lane: usize, f: impl FnOnce(Option<&listen::LaneWave>) -> R) -> R`, private.  `lane` is an index into `StemApp::lanes`.  Reason: the wave borrows the link's `RefCell`, so the function takes a closure, as `Link::original_wave` does.
* 2026-12-09, agent (implementer): `original_wave_ok` is `original_wave_ok(line: Option<&str>, kept_frames: f64) -> Result<(), String>`, with a reader of the three numbers, `original_wave_of`.  Reason: the scenario has no line when the page logs none, and `stopped_frames` gives an `f64`.
* 2026-12-09, agent (team leader), review round 1 (finding 1-2): no test in CI sees that `Link::trim` logs the wave line.  Test 12 pins the text and the clamp of `Link::original_wave_line`; only `e2e capture-separate` reads the page's log.  Reason: a test of the log call needs a change of `trim` for the test alone.
* 2026-12-09, agent (team leader), review round 1 (finding 1-6): no test pins that a draw does not call `scale()`.  It is a choice of cost, 16 kB for each lane in each draw, not a rule: a draw is not the audio callback (RT-1).
* 2026-12-09, agent (team leader), review round 3 (finding 3-1): test 12 reads the page's log with the test logger of `decode_tests`, so the line of finding 1-2 above no longer holds.  Reason: the round found that the order of the limit and the log had no check, and the logger was there already.
* 2026-12-09, agent (team leader), review round 3 (finding 3-2): after the trim, the last line of the wave reads the whole column that holds the limit, so it can hold samples of less than one column after the kept song.  The plan accepts it.  Reason: after a user stop those samples are zeros, and a split of a column needs the samples, which the link does not keep.

## Outcomes and retrospective

Written 2026-12-09.

Achieved:

* The original lane of a growing song draws its waveform while the capture runs.  The waveform ends at the last whole column before the live edge.  After the stop, it ends at the last kept frame, or at the last whole column before it.
* `listen::paint_growing_lane` takes `Option<&LaneWave>`: the columns, the column frames, the scale and the frames to draw to.  M4 and M5 use it for the stems with no change of the painter.
* `listen::wave_pixels`, `listen::put_kept` and `listen::wave_frames` are pure functions with native tests, in scope of cargo-mutants.  `Link` holds one `GrowingOverview` and its scale.
* `e2e capture-separate` checks the page's line of the wave against the frames of the kept song.  It passed in Chrome with the model: 1,587 columns of 256 frames, 406,272 frames, for 406,343 kept frames.
* 23 new tests: 13 native, 1 UI test with a new snapshot, 8 wasm tests (one is the copy of test 7 for the page), and 1 `xtask` test.  The 3 snapshots that existed did not change.
* The review had 5 rounds.  The code of the app changed in no round.  Round 1 and round 3 each added one assert to a test, and each failed first with its mutant.  Rounds 2, 4 and 5 changed docs only.

Not achieved, or left for later:

* The mix lane of a growing song has no waveform.  The parent plan gives it to M4.
* After the trim, the last line of the wave reads its whole column, so it can hold samples of less than one column after the kept song.  The plan accepts it (Decision log, finding 3-2).
* No test pins that a draw does not call `scale()` (Decision log, finding 1-6).
* Five nits of rounds 4 and 5 are reported and not fixed.  Each is wording: the doc comments of `wave_pixels`, `Link::original_wave` and `Link::trim`, and two Decision log lines of this plan.
* No Safari run of `web-test` or `e2e`, and no run of the tab route (TD-109).

To do differently:

* A sentence that a review round adds to a doc needs the same care as code.  Round 3 added one sentence to `docs/ARCHITECTURE.md` that was false in the usual case, and rounds 4 and 5 existed only for it.  Before the commit of a doc fix, work the sentence against the code for each case of its inputs.
* A nit that says "no test sees this" is a finding on VERIFY-1.  Round 1 accepted such a nit (1-2) with a Decision log line; round 3 raised it again as a should-fix.  Fix it in the round that finds it, when a helper for the test exists.
* The parent plan named `e2e capture` for a check that needs a growing song.  The plan of a milestone must check, for each scenario that it names, that the scenario reaches the code.
* The team leader sent one report in the same step as a file write that the Write tool refused.  List a file with `ls` before the report names it.

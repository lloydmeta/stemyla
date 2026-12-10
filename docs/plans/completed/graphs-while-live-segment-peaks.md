# Waveforms while a capture grows, follow-up: the worker sends the peaks of each stem with `segment`

## Purpose

A follow-up of `docs/plans/completed/graphs-while-live.md`, in the same PR.  A separation on the memory path shows a preview lane for each stem while it runs.  Today the page makes the peaks of those lanes itself: it reads each sample of each `segment` on its main thread.  After this plan, the stem worker sends the peaks with each `segment`, as it does with each `stored`.  The page reads no sample for a preview lane on either path, and the two paths use one mechanism.  The maintainer chose this on 2026-12-10 ("do 2", Decision log of the parent plan).  The PR shows the time of the page's peak work for one `segment`, before and after, from a browser.

The section "How the work runs" of the parent plan governs this follow-up: the same branch, the same PR and the same review rule.  One team does it.

## Context and orientation

Terms:

* Storage path, memory path, sink, preview, preview lane, peaks: as `docs/plans/completed/graphs-while-live-m5.md` defines them.
* Peak column: the lowest and the highest sample of `stem_protocol::PEAK_COLUMN_FRAMES` (256) frames of one stem, both channels together.
* Open column: the frames of a stem after its last whole column (`PeakColumns::open`).
* The scan: the page's read of each sample of a `segment` for the preview (`StemPreview::put_sides`).
* Default segment: 294,400 frames, the step of the default chunk of 588,800 samples.  It has 1,150 whole columns.

The state at `2586fde`:

* `protocol/src/lib.rs`: `Reply::Segment { start, len, stems: Vec<SegmentStem> }` and `Reply::Stored { frames, len, stems, peaks: Vec<Vec<(f32, f32)>> }`.  The encoder of `stored` writes `peaks` in its match arm.  The decoder reads it with `stored_peaks(field, stems)`.  The module text at the top of the file is the wire text.
* `worker/src/web/stems.rs`: `StemWriter` holds `peaks: Vec<PeakColumns>`, one for each stem.  `StemWriter::put` gives each frame's 16-bit values to them, and returns the new whole columns.  `StemWriter::open_peaks` gives the open columns.
* `worker/src/web.rs`: `emit(seg, song_len, ended, writer: Option<&mut StemWriter>)`.  With a writer, it calls `put`, adds the open columns when `ended && w.frames() == song_len`, and sends `stored`.  With no writer, it calls `post_segment(seg, song_len)`, which sends `segment` with no peaks.  `post_segment` is the only sender of `segment`.  `separate_chunks`, `worker/src/web/capture.rs` and a test in `worker/src/web/tests.rs` call `emit`.  A capture is always on the storage path.  `separate_song` uses the writer for `finish` and `abandon`.
* `app/src/separator.rs`: the `Reply::Stored` arm of `onmessage` gives the peaks to the sink of the front job (`Sink::Link` or `Sink::Preview`).  The `Reply::Segment` arm calls `Assembly::segment` with a closure that calls `place_stems(asm, start, len, &stems, preview)`.  `place_stems` copies each side into `Assembly`, and gives the two slices to `StemPreview::put_sides`: the scan.  Then it calls `StemPreview::segment_end` and logs the line of the stem lanes.
* `app/src/assemble.rs`: `Assembly::place` refuses a segment whose start is not the filled frames.  After a failure, `Assembly::segment` returns `Ok(())` for each later segment of the job, and does not run its closure.  So a call inside the closure runs only for a segment that `Assembly` takes.  A second segment with start 0 starts a new song; the worker sends none inside a job.
* `app/src/listen.rs`: `StemPreview::stored(frames, stems, peaks)` calls `StemOverviews::put(stems, peaks)`, with no guard of its own.  `StemPreview::put_sides`, `StemPreview::segment_end`, `StemOverviews::put_sides` and `LaneOverview::put_sides` serve only the scan and their own tests.
* `engine::overview::GrowingOverview::put(left, right)`: after this plan only tests call it.
* `xtask/src/e2e.rs`: `stored_stems` posts a separation on the memory path and one on the storage path, with messages written by hand.  Its page script reads each `segment` in `place`, and each `stored` in `stored`.  `stored_peaks_problem` compares the peaks of the `stored` replies with those of the stem files.  `xtask/e2e/worker.js` gives each reply to the script as it is.  Two more scripts read `segment` by hand, and read only `d.stems`: `worker-check --reference` (`xtask/src/e2e.rs`) and `weights` (`xtask/src/e2e/weights.rs`).  They need no change.
* `e2e separate` and `e2e perf` run the storage path only.  The page takes the memory path only when the song has no session or browser storage fails.  No e2e scenario reaches the memory path in the page.  The wasm tests of `app` reach it with a fake worker (`app/src/separator.rs`, `app/src/lib.rs`).
* `xtask web-test` builds the tests with the `dev` profile: the workspace's own crates have no optimisation there.  The page ships with the profile `web-release`.
* `docs/ARCHITECTURE.md` (the preview of a separation) says that the preview of the memory path takes the two sides of each `segment`, and shows whole columns only.
* The one figure of the scan is native: about 9 ms for a default segment (the doc comment of `place_stems`).

What the maintainer accepted: the peaks of a `segment` come from the `f32` samples.  The peaks of a `stored` come from the 16-bit values of the files.

## Plan of work

Each new test fails first, on an assert.  Write the test against a body that compiles and gives a wrong value.  Record the failed assert of each test in Progress.  A test that passes at once gets a mutant by hand: break the code, see the failed assert, restore, and record it.  Run `cargo run -p xtask -- check --tier commit` before each commit, joined to the commit with `&&`.  Sign each commit.  Each step is one commit.  A step fixes each doc that it makes wrong, in its commit (DOC-1).

The design is the smallest that the Goal allows.  It adds one optional wire field, one small type and one small enum in the worker.  The page uses `StemPreview::stored`, which exists.  It removes the scan and its three `put_sides`.  It adds no module, no crate and no new message.

### Step 1: the timing line, before the change (`app/src/separator.rs`)

* In the `Reply::Segment` arm of `onmessage` and in `place_stems`, with a preview, measure two times with `performance.now()` (`crate::listen::growing::now_ms`):
  * the whole: from before `Reply::from_js` of the message to the end of the arm;
  * the peaks: the calls of `StemPreview::put_sides` of the segment, as a sum over the stems, without `copy_to`.
* Log one line for each `segment` with a preview: "separator: a segment of N frames took W ms in the page, P ms of them for the peaks".
* A wasm test in the tests of `app/src/separator.rs` runs 20 jobs of the memory path, each with a preview and one segment of the default size, 6 stems of noise, then `done`.  A job of one segment frees its stems at `done`, so the test holds about 42 MB at a time: the noise, the 12 arrays and the stems of `Assembly`.  It asserts one line for each segment, and that each line names 294,400 frames.  It asserts no bound on the time.
* Take the figures from an optimised build, through `xtask web-test` (`docs/references/local-browser-testing.md`: never run a wasm test with a driver directly).  Run `cargo run -p xtask -- web-test --browser chrome <test name>`, and the same with `--browser safari`, with these variables in the environment: `CARGO_PROFILE_TEST_OPT_LEVEL=3`, `CARGO_PROFILE_TEST_DEBUG_ASSERTIONS=false` and `CARGO_PROFILE_TEST_OVERFLOW_CHECKS=false`.  The runner's command takes the environment.  First show that the variables reach the build: the figures of a run with them are well below those of a run without.  If they do not reach it, stop and report to the team leader; do not run a driver by hand.
* Say beside the figures: the dependencies stay at `opt-level = 2`, `wasm-opt` does not run on a test build, and the page ships with the profile `web-release`.
* Make the figures readable from the run, for example with a failed assert that is not committed.
* Record in "Surprises and discoveries", for each browser: the exact command, the 20 values of W and of P, their median and their sum, and the step of the clock that the values show.  A value below the step of the clock is "below the clock's step", not a number.
* This step changes no behaviour.  It is a commit of its own, before each other change.

### Step 2: the wire, the worker and the hand-written reader (`protocol/`, `worker/src/web/`, `xtask/src/e2e.rs`, the tests of `app/src/separator.rs`, docs)

One commit holds the wire field, its sender and the change of `xtask e2e` (PROTO-1).

The wire (`protocol/src/lib.rs`):

* `Reply::Segment` gets `peaks: Vec<Vec<(f32, f32)>>`, with the form of `Reply::Stored::peaks`: empty, or one list for each stem of `stems`, in their order, each of the same length.
* One function writes the field for the two replies, and one function reads it.  `stored_peaks` gets a name that fits both, and the encoder's code leaves the `Stored` arm for the shared function.  The field is not written twice.
* The encoder writes no `peaks` for empty peaks.  It makes one new `Float32Array` for each stem, and transfers its buffer (MEM-2).
* The decoder refuses, for `segment` as for `stored`: a `peaks` that is not an array, a count that differs from the count of `stems`, an entry that is not a `Float32Array`, an odd length, and arrays of different lengths.  A `segment` with no `peaks` decodes with empty peaks (TD-16).
* A refused `segment` fails its separation in the page, as each other malformed `segment` does.  So a `segment` with good samples and malformed peaks ends its job.  This is the cost of one decoder with one rule; record it in the Decision log.
* Each constructor and each match of `Reply::Segment` in the workspace gets `peaks`.  In this step the page ignores the field.

The worker (`worker/src/web/stems.rs`, `worker/src/web.rs`, `worker/src/web/capture.rs`):

* `StemPeaks` in `worker/src/web/stems.rs` holds one `PeakColumns` for each stem of one job:
  * `new(stems)`;
  * `push(stem, left, right) -> Option<(f32, f32)>`, one frame of one stem;
  * `put(&Segment) -> Vec<Vec<(f32, f32)>>`, the new whole columns of each stem from the `f32` samples of a segment, with no copy of the samples (MEM-1);
  * one function that adds the open column of each stem to the lists of a reply.
* `StemWriter` holds a `StemPeaks` in place of its `Vec<PeakColumns>`, and gives it each 16-bit frame through `push`.
* `emit` takes the place of the stems as an enum in place of `Option<&mut StemWriter>`, for example `Stems::Stored(&mut StemWriter)` and `Stems::Memory(&mut StemPeaks)`.  `separate_chunks` and `emit` each take `&mut Stems`.  One rule adds the open columns for the two arms: `ended`, and the frames so far equal `song_len`.  The frames so far of the memory arm are `seg.start` plus the frames of the segment.  `post_segment` takes the peaks and sends them with the `segment`.
* `separate_song` makes the `StemPeaks` of a job with no session, so each job of the memory path starts its peaks at frame 0.  It still owns the writer for `finish` and `abandon`.
* The new scan reads each sample of each stem one more time in the worker: about 9 ms for a default segment in a native build, beside a chunk of more than 3 s.

`xtask` (`xtask/src/e2e.rs`):

* The page script of `stored_stems` keeps the `peaks` of each `segment` of the memory path, as it keeps those of each `stored`.  It returns them in the field `segment_peaks`: one entry for each `segment`, in order.  The check reads that field.
* `stored_stems_checks` runs the new check.  The fixture `stored_stems_reply()` gets `segment_peaks`, and the count of checks in its test goes from 17 to 18.
* A new check, `stored_stems_segment_peaks_problem`: each such `segment` has one array of whole pairs for each stem, and the joined pairs of each stem equal `stem_protocol::PeakColumns` over that stem's `f32` samples of the memory path, with the open column last, bit for bit.  It shares the reading of the arrays with `stored_peaks_problem`.  Its name starts with `stored_stems`, so `xtask attention` lists it as a hand-run line (TD-76).
* The doc comment of the scenario and the module text name the check.

Docs, in this commit:

* The wire text at the top of `protocol/src/lib.rs`, the docs of `Reply::Segment` and `Reply::Stored::peaks`, and the text of `protocol/src/peaks.rs` where it names only a `stored` reply (the module text and the doc of `PEAK_COLUMN_FRAMES`).
* `docs/ARCHITECTURE.md`, the paragraph on the stem worker's peaks: the worker also sends peaks with each `segment`, from the `f32` samples.  The text on the preview stays for Step 3.
* `docs/invariants.md`: MEM-2's text on the peak arrays, and PROTO-1's "Enforced by" list if it names the wire tests of the peaks.
* `docs/tech-debt.md`, TD-16: the silent default of a `segment` with no `peaks`.
* The module text of `worker/src/web/stems.rs`, and the doc of `emit`.
* `.claude/rules/protocol.md` needs no change unless a sentence of it becomes wrong.  A change of it is a step checkpoint: give the diff to the orchestrator and wait.

Tests:

1. `protocol/tests/web.rs`, through a structured clone with its transfers: a `segment` with peaks makes the round trip.  It has the same pairs, and the buffers of the peaks are in the transfer list beside those of the samples.
2. A `segment` with empty peaks has no `peaks` field (a mutant by hand, since it passes at once).  A `segment` with no `peaks` field decodes with empty peaks.
3. Each of the 5 refusals, for `segment`.  The tests of `stored` stay and pass.
4. A worker test (`worker/src/web/tests.rs`), with the fake network: a job of the memory path with several segments, whose length is no multiple of 256.  Each `segment` has 6 lists of the same length.  The joined pairs of each stem equal `PeakColumns` over the whole stem as the page assembles it from the segments, with the open column last.  Only the last `segment` adds the open column.  It fails first with a `post_segment` that sends empty peaks.
5. The same test runs a second job of the memory path after the first, with other samples.  The joined pairs of the second job equal `PeakColumns` over its own stems: its peaks start at frame 0.  It passes at once with a `StemPeaks` made in `separate_song`.  Its mutant by hand: a `StemPeaks` that outlives the job.  If that mutant needs more than a few lines, drop this test and record why.
5b. A wasm test in `app/src/separator.rs`: a `segment` with good samples and malformed peaks (an odd array) gives the error event of its separation.  It fails first on its assert before the decoder reads the field.
6. `emit` has one end rule.  `emit_sends_the_open_column_only_at_the_end_of_a_song_that_ended` gets the same cases for the memory arm: a song of whole columns adds no pair at its end, and `ended` false adds none.
7. The tests of the storage path's peaks (`a_stored_separation_sends_the_peaks_of_its_stem_files`, `a_capture_sends_the_peaks_of_its_stem_files`) pass with no change of an assert.
8. A native test in `xtask`, through `stored_stems_checks` and its table of cases: equal peaks pass; a missing `peaks`, a wrong count, an odd array and one wrong pair each fail the new check with a problem text.  So the test also fails if `stored_stems_checks` does not run the check.
9. `e2e stored-stems` on this Mac's GPU, with the model: the new check passes.  Run `e2e worker-check` and `e2e weights` too.

### Step 3: the page takes the peaks of each `segment`, and the scan leaves (`app/src/separator.rs`, `app/src/listen.rs`, `app/src/lib.rs`, docs)

* `place_stems` takes no preview, reads no sample for a waveform, and returns the end of the segment.  Its doc comment loses the text on the scan.
* The closure that the `Reply::Segment` arm gives to `Assembly::segment` calls `place_stems`.  After a good return, it calls `StemPreview::stored(end, names, &peaks)` on the preview of the front job's sink.  The call is inside the closure, so it runs only for a segment that `Assembly` takes.  A segment after a failure of the job, or one that does not follow on, adds no column and does not move the stored frames.
* `StemPreview::stored` gets no guard and no second entry: the memory path has the trust of the storage path.  A second start 0 inside one job is not defended, as on the storage path.
* The names come from the `SegmentStem` values.  `StemOverviews::put` and `StemPreview::stored` take the names as an iterator of `&str`, so a `segment` makes no new list of names.  The calls of the `stored` arm and of the link follow.
* `StemPreview::put_sides`, `StemPreview::segment_end`, `StemOverviews::put_sides` and `LaneOverview::put_sides` leave, with their tests.
* `GrowingOverview::put(left, right)` of `engine` stays.  Reason: the tests of `engine` and of `app` use it as the reference of `put_frame` and `put_columns`, and its removal is a change of `engine` beyond the Goal.
* The line of the stem lanes is logged after each `segment` with peaks, as after each `stored` with peaks.  A `segment` with a preview still asks for a repaint.
* Each end of a job still ends the preview, and late peaks of an old job still go nowhere: the sink did not change.
* The timing line of Step 1 stays in this step.  Its second time is now the call of `StemPreview::stored`.  Its first time, the whole, now holds the decode of the `peaks` field.  The timing test sends peaks of 1,150 pairs for each stem.  Read the figures again in Chrome and in Safari, with the command of Step 1.  Record them beside the figures of Step 1, in the same form.
* Docs, in this commit: `docs/ARCHITECTURE.md` (the preview of the memory path takes the peaks of each `segment` from the worker; the last `segment` gives the open column, so the last part of a lane shows; the page reads no sample for a waveform; the text on the log line follows), `README.md` if it says where the peaks of a preview come from, and the docs of `Sink`, `Posted::Memory`, `StemOverviews::put` and `StemOverviews::line`.

Tests (wasm, `app/src/separator.rs` and `app/src/lib.rs`):

10. `the_sides_of_each_segment_reach_the_preview_of_the_job` becomes a test of the peaks: two segments with peaks of known pairs fill the preview with those pairs, in order; the stored frames, the repaints, the log lines and the stems at `done` are as before.  It fails first with an arm that ignores the peaks.
11. No scan: a `segment` whose samples are loud and whose peaks are small gives the columns of the wire, not those of the samples.  A `segment` with no peaks adds no column, sets the stored frames, and logs no line of the stem lanes (a mutant by hand where it passes at once).
12. A `segment` with a gap before its start fails the job; it and a later `segment` add no column and do not move the stored frames of the preview.
13. The `segment` with malformed peaks of test 5b adds no column to the preview.
14. A `segment` after the app dropped the preview adds nothing and asks for no repaint (the test of M5 stays).
15. `a_segment_fills_the_preview_on_the_memory_path` and `a_stored_input_on_the_memory_path_gets_a_preview` (`app/src/lib.rs`) send peaks, and assert the columns of the wire.

### Step 4: the timing line's future

* Decide if the timing line and its test stay.  The line stays only if it is cheap and useful after the change.  The expected choice: the line and its test leave, since the work that it measured is gone, and a line for each `segment` adds noise to the log.  Record the choice and the two sets of figures in the Decision log.

## Validation and acceptance

* `cargo run -p xtask -- check --tier push` passes, with the perf gate (`STEMYLA_PERF_WEIGHTS` names the model, `CHROMEDRIVER` names the driver).  The gate runs the storage path: it bounds the change of `StemWriter`, not the new scan of the memory path.
* `cargo build -p xtask` passes.
* `cargo run -p xtask -- web-test` passes in Chrome and in Safari.
* On this Mac's GPU, with `--weights third_party/models/<file>`: `e2e stored-stems` (with the new check of the `segment` peaks), `worker-check`, `weights` (its one known local failure), `separate` and `capture-separate` pass.
* The before and the after figures of the page's work for one `segment`, for Chrome and for Safari, are in this plan and in the PR.
* Not verified, to list in the PR: the memory path in the page under WebDriver, which no scenario reaches; the time of the worker's new scan in a browser, which has a native figure only; `worker-check --reference` (TD-8).

## Idempotence and recovery

Each step is one signed commit on `graphs/while-live`.  A session that resumes reads Progress first.  After Step 2, the worker sends peaks and the page still scans, and ignores the field: a valid pair.  A revert of Step 3 alone brings the scan back.  A revert of Step 2 needs a revert of Step 3 first, else the preview of the memory path has no waveform.

## Progress

* [x] Step 1: the timing line and its figures before the change.  Done 2026-12-10, in `c97df92`, "Log the time of the page's work for each segment with a preview".  The test `the_page_logs_its_time_for_each_segment_with_a_preview` failed first on its assert of the line, against a line that named 0 frames: "separator: a segment of 0 frames took 39.690 ms in the page, 36.210 ms of them for the peaks".  The figures are in "Surprises and discoveries".
* [x] Step 2: the wire, the worker and the check of `e2e stored-stems`.  Done 2026-12-10, in `9ba365f`, "The stem worker sends the peaks of each stem with each segment".  The failed assert of each test, before its code:
  * Test 1, `a_segment_reply_keeps_its_peaks_and_transfers_them`, against an encoder that wrote no `peaks`: "one array for each stem", left 0, right 2.
  * Test 2, `a_segment_reply_with_no_peaks_has_no_peaks_field`, against a decoder that read no `peaks`: "a hand-written segment with peaks", left `Ok([])`, right `Ok([[(-0.5, 0.25)]])`.  It did not pass at once, so it has no mutant.
  * Test 3, `a_segment_reply_with_wrong_peaks_is_refused`, against the same decoder: "null: Ok(Segment { .. peaks: [] })".
  * Tests 4 and 5, `a_memory_separation_sends_the_peaks_of_its_stems`, against a `post_segment` that sent empty peaks: "the first job: segment 0: one list of peaks for each stem", left 0, right 6.  The mutant of test 5 kept the `StemPeaks` in a thread-local cell from one job to the next, in 3 lines: "the second job: stem 0: the joined peaks are those of the samples".
  * Tests 5b and 13, `a_segment_with_malformed_peaks_fails_its_separation`, before the decoder read the field: "one error of the separation: []", left 0, right 1.
  * Test 6, `emit_sends_the_open_column_only_at_the_end_of_a_song_that_ended`, against the same `post_segment`: "memory: a) 100 of 1,000 frames", left `[]`, right 6 empty lists.
  * Test 7: the two tests of the storage path's peaks pass with no change of an assert.
  * Test 8, `the_stored_stems_checks_pass_a_good_reply_and_fail_wrong_ones`, against a `stored_stems_checks` that did not run the new check: "twelve checks, and one for each stem", left 17, right 18.
  * Test 9, on this Mac's GPU in Chrome 158, with `third_party/models/bs_roformer_sw.f16.safetensors`: `e2e stored-stems` 18 ok, 0 failed, with the new check; `e2e worker-check` 2 ok, 0 failed; `e2e weights` 16 ok, 1 failed, the known local failure "part 1: the f32 stems have M3's six hashes".
* [x] Step 3: the page takes the peaks, the scan leaves, and the figures after the change.  Done 2026-12-10, in `282f706`, "The page takes the peaks of each segment, and reads no sample for a waveform".  The figures are in "Surprises and discoveries".  The failed assert of each test, against the arm that ignored the peaks and scanned the samples:
  * Test 10, `the_peaks_of_each_segment_reach_the_preview_of_the_job`: "the columns of the first segment", left the columns of the noise, right the pairs of the wire.
  * Test 11, `a_segment_gives_the_columns_of_the_wire_not_of_its_samples`: "the columns of the wire", left two columns of `(0.25, 0.25)`, right the pairs of the wire.
  * Test 11, `a_segment_with_no_peaks_sets_the_stored_frames_of_the_preview`: left one column of `(0.25, 0.25)` for the bass, right no column.  It did not pass at once, so it has no mutant.
  * Test 12, `a_segment_after_a_gap_gives_no_peaks_to_the_preview`: "the segment before the gap", left a column of `(0.25, 0.25)`, right the pair of the wire.  Its asserts on the gap passed at once after the change.  The mutant gave the peaks to the preview before `place_stems` returned: "no column and no frame after the gap", left 2 columns and 900 frames, right 1 column and 300 frames.
  * Test 13: the test of Step 2, `a_segment_with_malformed_peaks_fails_its_separation`, has the asserts of no column and no stored frame.
  * Test 14: `a_segment_of_a_dropped_preview_requests_no_repaint` stays and passes.
  * Test 15, `a_segment_fills_the_preview_on_the_memory_path` and `a_stored_input_on_the_memory_path_gets_a_preview`: each "the columns of the wire", left the columns of the samples, right the pairs of the wire.
* [x] Step 4: the timing line's future.  Done 2026-12-10, in `98317ea`, "Remove the timing line of a segment".  The line and its test left (Decision log).  No new test: the tests of Step 3 pass with no change.
* [x] The runs of "Validation and acceptance".  Done 2026-12-10, at `98317ea`, on the M2 Pro, with `CHROMEDRIVER` set and the model file `third_party/models/bs_roformer_sw.f16.safetensors`:
  * `cargo run -p xtask -- web-test --browser chrome`: 6 crates passed, 650 tests ok, 0 failed.
  * `cargo run -p xtask -- web-test --browser safari`: 6 crates passed, 650 tests ok, 0 failed.  Safari 27.2.
  * `(cd app && trunk build --release)`: passed.
  * `e2e stored-stems`, Chrome 158: 18 ok, 0 failed, with the check of the `segment` peaks.
  * `e2e worker-check`, Chrome 158, without `--reference` (TD-8): 2 ok, 0 failed.
  * `e2e weights`, Chrome 158: 16 ok, 1 failed, the known local failure "part 1: the f32 stems have M3's six hashes".
  * `e2e separate`, Chrome 158: 9 ok, 0 failed.
  * `e2e capture-separate`, Chrome 158: 18 ok, 0 failed.
  * `STEMYLA_PERF_WEIGHTS=third_party/models/<file> cargo run -p xtask -- check --tier push`: 15 lines passed.  The perf gate: Chrome 158.0.8127.108, chunk lower quartile 3.44 s (bound 3.77 s); Safari 27.2, 5.29 s (bound 5.91 s).
  * `cargo build -p xtask`: passed.
* [x] Review round 1, 2026-12-10: 8 findings fixed in the commit "review round 1 fixes".  The failed asserts:
  * 1-1, `the_peaks_of_a_segment_reach_only_the_preview_of_the_front_job`, against a mutant by hand that took the preview of the back job (`.back()`): "the first segment fills only the first preview", left no column and 0 frames for the first preview, and 1 column and 600 frames for the second.
  * 1-7, `the_segment_peaks_check_reads_minus_zero_as_zero`, before the change of the compare: "a column of -0.0", left "bass: 1 pairs in the replies and 1 in the samples, first difference at Some(0)", right `None`.
* [x] Review round 2, 2026-12-10: 4 nits fixed in the commit "review round 2 fixes", in words and names only.  No test changed.
* [x] Review round 3, 2026-12-10: 3 findings fixed in the commit "review round 3 fixes".  3-1 and 3-2 are older than the round's range.  3-1 is a rename.  3-2 is one new case of a native test of `xtask`, seen to fail with a mutant by hand (Decision log).
* [x] Review round 4, 2026-12-10, a late round: 1 nit on this plan's text (finding 4-1), reported and not fixed.  No fix commit.  It is the last round.
* [x] The review rounds (decision 0024).  Done 2026-12-10: 4 rounds on base `2586fde`, 17 agents, 1,167,007 tokens, 42.4 wall minutes, 0 interventions in the rounds.  No blocker and no confirmed finding.  3 should-fix were older than their range, none significant, and each is fixed: 2 weak tests on VERIFY-1 and 1 helper name on TD-76.  2 missed mutants of round 1 are refuted.  The orchestrator copies the log to `docs/reviews/graphs-while-live-segment-peaks.md`.
* [x] The checks at the last code commit, `31153a5`, 2026-12-10: the push check with the perf gate, 15 lines passed; `cargo build -p xtask` passed; the full `web-test` passed in Chrome and in Safari, 6 crates each.

## Surprises and discoveries

The figures of Step 1, before the change, on the M2 Pro, 2026-12-10.  Each is from 20 segments of 294,400 frames with 6 stems of noise.  W is the whole of the page's work for one `segment`, in ms.  P is the part for the peaks, in ms.  The dependencies stay at `opt-level = 2`, `wasm-opt` does not run on a test build, and the page ships with the profile `web-release`.  The test page delivers each message with no structured clone.

* The command, with `<browser>` as `chrome` or `safari`: `CARGO_PROFILE_TEST_OPT_LEVEL=3 CARGO_PROFILE_TEST_DEBUG_ASSERTIONS=false CARGO_PROFILE_TEST_OVERFLOW_CHECKS=false cargo run -p xtask -- web-test --browser <browser> the_page_logs_its_time_for_each_segment_with_a_preview`, with `CHROMEDRIVER` set for Chrome.  An assert that is not committed printed the 20 lines.
* The variables reach the build.  In Chrome, without them, the median of W is 32.288 and that of P is 31.783.  With them, the medians are 7.890 and 7.390.
* Chrome 158, before.  The values show a clock step of 0.005 ms.
  * W: 10.115, 8.540, 7.885, 8.040, 8.135, 7.945, 7.865, 8.045, 7.855, 7.980, 7.930, 7.805, 7.775, 7.970, 7.895, 7.700, 7.760, 7.715, 7.775, 7.815.  Median 7.890, sum 160.545.
  * P: 7.670, 7.545, 7.280, 7.455, 7.420, 7.410, 7.330, 7.500, 7.390, 7.505, 7.415, 7.295, 7.360, 7.490, 7.390, 7.265, 7.240, 7.270, 7.355, 7.360.  Median 7.390, sum 147.945.
* Safari 27.2, before.  The values show a clock step of 0.020 ms.
  * W: 11.160, 9.960, 9.280, 9.020, 9.000, 9.120, 8.880, 9.060, 9.140, 9.640, 9.020, 8.760, 8.760, 8.640, 8.660, 8.620, 8.620, 8.700, 8.680, 8.760.  Median 8.940, sum 181.480.
  * P: 9.040, 8.600, 8.460, 8.380, 8.320, 8.420, 8.200, 8.320, 8.460, 8.660, 8.420, 8.160, 8.260, 8.200, 8.220, 8.200, 8.200, 8.220, 8.240, 8.160.  Median 8.290, sum 167.140.
* The scan is about 93 % of the page's work for one `segment` in each browser.  The rest, about 0.5 ms, is the decode and the 12 copies.

The figures of Step 3, after the change, with the same command, the same build settings and the same 20 segments.  Each `segment` has peaks of 1,150 pairs for each stem.  W now holds the decode of the `peaks` field.  P is the call of `StemPreview::stored`.  No value is below the clock's step.

* Chrome 158, after.  The values show a clock step of 0.005 ms.
  * W: 2.575, 1.670, 0.550, 0.595, 0.580, 0.555, 0.575, 0.590, 0.545, 0.575, 0.615, 0.595, 0.550, 0.560, 0.575, 0.665, 0.565, 0.560, 0.550, 0.640.  Median 0.575, sum 14.685.
  * P: 0.125, 0.105, 0.040, 0.035, 0.045, 0.040, 0.045, 0.040, 0.045, 0.040, 0.045, 0.055, 0.045, 0.045, 0.050, 0.040, 0.040, 0.040, 0.040, 0.040.  Median 0.0425, sum 1.000.
* Safari 27.2, after.  The values show a clock step of 0.020 ms.
  * W: 2.480, 1.720, 2.700, 0.660, 0.700, 1.000, 0.900, 1.140, 0.840, 0.860, 0.800, 0.920, 0.960, 0.580, 0.540, 0.540, 0.480, 0.520, 0.480, 0.480.  Median 0.820, sum 19.300.
  * P: 0.220, 0.060, 0.040, 0.040, 0.040, 0.060, 0.060, 0.060, 0.040, 0.060, 0.040, 0.040, 0.040, 0.040, 0.040, 0.060, 0.040, 0.040, 0.040, 0.040.  Median 0.040, sum 1.100.
* Before and after, the medians in ms:

| Browser | W before | W after | P before | P after |
| - | - | - | - | - |
| Chrome 158 | 7.890 | 0.575 | 7.390 | 0.0425 |
| Safari 27.2 | 8.940 | 0.820 | 8.290 | 0.040 |

* The page's work for one `segment` went down by 7.3 ms in Chrome and by 8.1 ms in Safari.  What stays is the decode and the 12 copies.
* The PyTorch fixtures came to `third_party/roformer/` during the run.  With them, `forward_matches_pytorch` failed the commit check of Step 1, and the orchestrator moved them away.  The failure is a separate task.

## Decision log

* 2026-12-10, the maintainer: the stem worker sends the peaks with each `segment` (option 2 of 3), and the page's scan leaves.  The peaks of a `segment` come from the `f32` samples.
* 2026-12-10, agent (the team leader): the browser figure comes from a wasm test with segments of the default size, built with optimisation.  Reason: no e2e scenario reaches the memory path in the page.  `xtask web-test` builds the workspace's crates with no optimisation, so the run sets the optimisation of the test profile from the environment.
* 2026-12-10, agent (the team leader): the plan had 2 review rounds by a `Plan` agent.  Round 1: 1 blocker (the figures came from a build with no optimisation) and 8 should-fix.  Round 2: no blocker and 4 should-fix, all plan text.  Each is in the plan.
* 2026-12-10, agent (the team leader): the check of the memory path with the real model is a new check of `e2e stored-stems`, which already runs the worker's memory path.  `e2e separate` stays on the storage path.
* 2026-12-10, agent (the team leader), after the plan review: the preview takes the peaks of a `segment` through `StemPreview::stored`, called inside the closure of `Assembly::segment`, with no guard of its own.  Reason: `Assembly` runs the closure only for a segment that it takes, and the storage path has no guard either.
* 2026-12-10, agent (the team leader), after the plan review: the wire field, the worker's sender and the reader of `e2e stored-stems` are one commit (PROTO-1), and each step holds its doc fixes (DOC-1).
* 2026-12-10, agent (the implementer): the timing line prints each time with 3 decimals, and `place_stems` returns the time of the peaks.  The page reads the clock one time for each message of the worker, before the decode.  Reason: the page knows that a message is a `segment` only after the decode, and one read of the clock costs less than the clock's step.
* 2026-12-10, agent (the implementer): the timing test reads the step of the test page's settings, and asserts that it is 294,400 frames.  Reason: the figures are for the default segment, so a change of the default fails the test.
* 2026-12-10, agent (the implementer): a `segment` with good samples and malformed peaks ends its job in the page.  Reason: `segment` and `stored` have one decoder of `peaks` with one rule, and a refused `segment` fails its separation as each other malformed `segment` does.  This is the cost that the plan names.
* 2026-12-10, agent (the implementer): the shared functions of the wire are `put_peaks` and `read_peaks` in `protocol/src/lib.rs`.  The enum of `emit` is `Stems`, with `Stems::Stored` and `Stems::Memory`.  `StemWriter::open_peaks` left: `StemWriter::peaks` gives the `StemPeaks`, and `StemPeaks::add_open` adds the open columns for the two paths.
* 2026-12-10, agent (the implementer): the test of `emit` runs each of its 4 cases on the two paths, not only the 2 cases that the plan names.  Reason: one table of cases, and each sample of the test is a whole 16-bit value, so the two paths give the same pairs.
* 2026-12-10, agent (the implementer): the test of the refusals of a `segment` shares its 9 wrong fields with the test of `stored` (`wrong_peaks` in `protocol/tests/web.rs`).  The asserts of the test of `stored` did not change.
* 2026-12-10, agent (the implementer): the page script of `stored-stems` gives `null` for a `segment` with no `peaks`.  `stored_stems_segment_peaks_problem` shares `joined_peaks` and `peaks_difference` with `stored_peaks_problem`.  The texts of the problems of `stored` did not change.
* 2026-12-10, agent (the implementer): `.claude/rules/protocol.md` needs no change.  No sentence of it became wrong.
* 2026-12-10, agent (the implementer): `StemOverviews::put` and `StemPreview::stored` take the names as `impl IntoIterator<Item = impl AsRef<str>>`, not as an iterator of `&str` only.  Reason: a `segment` gives the names of its `SegmentStem` values with no new list, and the `stored` arm and the link give their `&[String]` as before, with no change of a call.  Clippy refuses `&stem_names()` for this form, so the tests give the list by value.
* 2026-12-10, agent (the implementer): the test of no scan is two tests, one for the columns of the wire and one for a `segment` with no peaks.  The four tests of the scan in `app/src/listen.rs` left with the scan: `a_lane_overview_takes_two_sides`, `a_lane_overview_refuses_sides_of_different_lengths`, `the_stem_overviews_give_two_sides_to_the_stem_of_their_name` and `a_preview_takes_the_sides_of_each_segment_in_order`.
* 2026-12-10, agent (the implementer): `README.md` needs no change.  It does not say where the peaks of a preview come from.
* 2026-12-10, agent (the implementer): the timing line of Step 1 and its test leave, with the read of the clock for each message.  Reason: the work that the line measured is gone, and a line for each `segment` adds noise to the log.  The two sets of figures, as medians of 20 segments of 294,400 frames in ms: Chrome 158, W 7.890 before and 0.575 after, P 7.390 before and 0.0425 after; Safari 27.2, W 8.940 before and 0.820 after, P 8.290 before and 0.040 after.  "Surprises and discoveries" has each value and the command.  To measure again, check out `282f706`, which has the line and the test.
* 2026-12-10, agent (the implementer), review round 1, finding 1-3: a second `segment` from frame 0 inside one job starts `Assembly` again, and the preview takes its peaks a second time.  No code defends it, as the plan decided: the worker sends none.  The doc of `StemPreview::stored` says so.
* 2026-12-10, agent (the implementer), review round 1, finding 1-7: the check of the `segment` peaks in `e2e stored-stems` reads -0.0 as 0.0 on the two sides.  Reason: the peaks cross to `xtask` as JSON, which drops the sign of -0.0, and the samples cross as bytes.  A column of digital silence that starts with -0.0 gave a false difference.  The compare of the `stored` peaks did not change: a 16-bit value divided by 32,768 is never -0.0.  The test of the rule is a small test of its own, on `stored_stems_segment_peaks_problem`.
* 2026-12-10, agent (the implementer), review round 1, finding 1-4: the page reads no sample for a preview lane.  At `done` on the memory path, the page makes the waveform of the final lane from the samples, as before.
* 2026-12-10, agent (the team leader), review round 2, finding 2-3: the two helpers that read the `peaks` fields in `xtask/src/e2e.rs` are now `stored_stems_joined_peaks` and `stored_stems_peaks_difference`.  Reason: `xtask attention` finds a hand-run helper by the prefix `stored_stems` (TD-76).  This replaces the names in the implementer's line on the page script of `stored-stems`.
* 2026-12-10, agent (the team leader), review round 3, finding 3-1: `stored_peaks_problem`, which reads the `peaks` field of each `stored` reply by its name, is now `stored_stems_stored_peaks_problem`.  Reason: the rename of round 2 missed it, and it is the helper that names the field (TD-76).  The helper is from M3.  `stem_file_peaks` keeps its name: it reads a WAV file, and no message.
* 2026-12-10, agent (the team leader), review round 3, finding 3-2: the test of the checks of `stored-stems` has a case with `null` in a pair of a `segment`.  A mutant by hand that read a value that is not a number as 0 failed its assert: "a null in a pair", with the text "guitar: 2 pairs in the replies and 1 in the samples".
* 2026-12-10, agent (the team leader), review round 2, findings 2-2 and 2-4: the sign of -0.0 is lost in the browser's JSON text of a number, not in JSON as a format.  A NaN peak crosses as `null`, and the check then reports an array that is not whole pairs.  The doc of the check says both.  No code changed: a NaN stem also fails the hash checks.

## Outcomes and retrospective

### What was achieved

* Each `segment` reply of the stem worker carries the peaks of each stem, in the form of the peaks of `stored`.  One function writes the field and one reads it, for the two replies (PROTO-1).  The arrays are transferred (MEM-2).
* The worker makes the peaks of the two paths with one type, `StemPeaks`, and `emit` has one end rule for the open column.  The memory path reads each sample one more time in the worker, with no copy (MEM-1).
* The preview of a separation takes its columns from the wire on the two paths, through `StemPreview::stored`.  The scan of the samples on the page's main thread is gone, with its three `put_sides`.
* The last `segment` of a song gives the open column.  So the last part of a preview lane of the memory path now shows.
* The page's work for one `segment` of 294,400 frames, as medians of 20 on the M2 Pro: Chrome 158 from 7.89 ms to 0.58 ms, Safari 27.2 from 8.94 ms to 0.82 ms.  The part for the peaks went from 7.39 ms to 0.04 ms in Chrome, and from 8.29 ms to 0.04 ms in Safari.
* `e2e stored-stems` checks the peaks of the `segment` replies of the real model against the `f32` samples.
* The review found 3 gaps that were older than the follow-up, and each is fixed: no test of the front job for a `segment`, a helper name that `xtask attention` did not see, and a guard of the hand-written reader with no test.

### What was not

* Not verified: the memory path in the page under WebDriver, which no scenario reaches.  The wasm tests with a fake worker cover it.
* Not verified: the time of the worker's new scan in a browser.  It has a native figure only, about 9 ms for a default segment.  The perf gate runs the storage path.
* Not verified: `worker-check --reference` (TD-8), and each e2e scenario in Safari.
* The figures are from a test build at `opt-level` 3, with no `wasm-opt`, and with no structured clone of the message.  They are not figures of the shipped page.
* Finding 4-1 stays: the text of Step 2 of this plan names `stored_peaks_problem`, which round 3 renamed.  The Decision log has the new name.
* A second `segment` from frame 0 inside one job is not defended, as on the storage path.  The worker sends none.

### What to do differently

* Name the build of a measure in the plan before the first run.  The first plan would have measured a build with no optimisation; the plan review found it.
* When a review asks for a rename by a rule, find each item that the rule covers in one search.  The rename for TD-76 took two rounds, since round 2 renamed two helpers of three.
* Keep fixtures of another task out of the folders that the checks read while a team works.  The PyTorch fixtures came during the run and failed the commit check of Step 1.
* Do not state a behaviour in a doc without a test of it.  The sentence on a NaN peak, added for a nit in round 2, gave the should-fix of round 3.

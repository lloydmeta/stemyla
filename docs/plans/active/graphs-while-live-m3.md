# Waveforms while a capture grows, M3: the worker sends the peaks of each stem with `stored`

## Purpose

M3 of `docs/plans/active/graphs-while-live.md`.  Today, a `stored` reply says only how many frames each stem file holds.  After M3, each `stored` also carries the peaks of the new frames of each stem.  M4 and M5 draw the waveforms of the stems from these peaks, with no read of a stem file.  M3 changes the wire (`protocol/`), the stem worker (`worker/`) and `xtask e2e stored-stems`.  The page does not use the peaks until M4, so M3 changes nothing that a user sees.

## Context and orientation

Terms:

* Column, first column, whole column, open column: as `docs/plans/completed/graphs-while-live-m1.md` defines them.  A first column has `GROWING_COLUMN_FRAMES` (256) frames.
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

A fact that the parent plan and M1 did not see.  `stem-worker` cannot take `engine` as a normal dependency: LAYER-1 lets the page side and the worker side share only `stem-protocol`.  `the_page_and_the_worker_meet_only_through_stem_protocol` follows the normal edges, and fails such a dependency.  A dev-dependency fails `crates_depend_only_downwards` until the `stem-worker` row of the layers table lists `engine`.  So the worker's shipped code cannot call `engine::overview::PeakColumns`.  The options:

* a) The worker has its own small code for the peaks, on the 16-bit values.  `stem-protocol` holds the column size as a constant, and a test of `app` ties it to `GROWING_COLUMN_FRAMES`.  `e2e stored-stems`, which can take `engine`, compares the worker's peaks with `PeakColumns` over the stem files.  The cost: about 40 lines in the worker.  The repo does the same for the WAV header and for `pcm16` (`worker/src/web/stems.rs`, "which the worker cannot take (LAYER-1)").
* b) Move `PeakColumns` to `stem-protocol`.  The cost: M1's type moves to the wire crate, `engine` cannot name it (LAYER-1: `engine` takes only `dsp` and `m4a`), and `GrowingOverview` loses its `put_frame`.
* c) Change LAYER-1.  Only a person can.
* d) With a), `stem-worker` also takes `engine` as a dev-dependency, and its browser tests compare with `PeakColumns`.  The cost: a new edge in the layers table, and `engine` in the worker's test build.  The plan does not take it: the hand-made reference of tests 4 and 5 needs no new edge, and `e2e stored-stems` compares with `PeakColumns`.

The plan takes a).  It is the simplest, and it changes no rule and no code of M1.  The worker's code is simpler than `PeakColumns`: a 16-bit value is an integer, so it has no NaN and no signed zero, and the lowest and the highest are a plain `min` and `max`.

## Plan of work

Each new test fails first, on an assert.  Write the test against a body that compiles and gives a wrong value, such as no peaks.  Record the failed assert of each test in Progress.  Run `cargo run -p xtask -- check --tier commit` before each commit, and sign each commit (`git commit -S`).  Each step is one commit.

No new module, no new crate and no new dependency.

### Step 1: the field on the wire (`protocol/`, and what `app/` and `worker/` need to compile)

The Rust type:

```rust
/// The frames of one peak column of a `stored` reply.
pub const PEAK_COLUMN_FRAMES: usize = 256;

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
  * Arrays of length 0 are allowed: a `stored` with no new whole column.  From Step 2, the worker sends one array for each stem in each `stored`, also when each is empty.  So an empty `peaks` in Rust means only a worker with no peaks.
* The decoder copies each array into pairs.  If it uses `Float32Array::to_vec`, the statement gets `#[expect(clippy::disallowed_methods, reason = "MEM-1: the peaks of one segment, about 9 kB for each stem")]`.
* The module doc of `protocol/src/lib.rs` gives the new wire text in the same commit (DOC-1): the field, the pairs and their order `low, high`, the column size, the words of the doc comment above for the last `stored`, a missing `peaks`, and "A job of the memory path sends no `stored`".
* `Alive` gets no version.  Reason: the wire has none today (TD-16), and the new field follows the rule of `behind`.  A version handshake is the fix of TD-16, which is not in this plan.  Record this in the Decision log.
* `worker/src/web.rs`: `emit` sends `peaks: Vec::new()` in this step, so the wire does not change yet.
* `app/`: each match of `Reply::Stored` ignores `peaks` (`..`), and each test that makes one gives `peaks: Vec::new()`.  No other change of `app/`, but the tie test below.
* The tie (`app/src/listen.rs`, beside `a_stem_file_starts_after_the_header_of_engine_wav`): `the_peak_column_of_the_wire_is_the_first_column` asserts `stem_protocol::PEAK_COLUMN_FRAMES == engine::overview::GROWING_COLUMN_FRAMES`.  It fails first with the constant at another value.

Tests, in `protocol/tests/web.rs`:

1. `a_stored_reply_keeps_its_peaks_and_transfers_them`: a `stored` of 3 stems with peaks of 2 pairs each, with values that differ for each stem, each pair and each side.  After `reply_trip`, `frames`, `len`, `stems` and `peaks` are equal, bit for bit and in order.  The array of stem 0 in the message equals `[low0, high0, low1, high1]`, value by value, so the order on the wire is pinned.  The transfer list of `to_js` holds 3 buffers, and each is the buffer of its array in the message.  After `post`, each of the 3 arrays of the sent message has a length of 0 (detached), as `a_segment_keeps_its_stems_in_order_and_transfers_them` checks for a segment.
2. `a_stored_reply_with_no_peaks_has_no_peaks_field`: with empty `peaks`, the message has no `peaks` property, the transfer list is empty, and the trip gives empty `peaks`.  A hand-written `stored` with no `peaks` decodes with empty `peaks`.  A hand-written `stored` with 1 stem and `peaks: [new Float32Array([-0.5, 0.25])]` decodes to `[[(-0.5, 0.25)]]`.  A `stored` of 2 stems with 2 empty lists of pairs keeps them: the message has 2 arrays of length 0, and the trip gives 2 empty lists.  The existing `stored_and_unstored_replies_arrive_intact` also checks `peaks`.
3. `a_stored_reply_with_wrong_peaks_is_refused`: one case for each refusal above (not an array, with `null` and with a number; fewer arrays than stems; more arrays; an empty array with 1 stem; an entry that is a plain array; an odd length; two arrays of different lengths).  Each gives `Malformed` with the kind `stored`, and a text that names `peaks`.

`each_reply_names_its_type` (native) gets the field.

### Step 2: the worker computes and sends the peaks (`worker/`, `xtask/src/e2e.rs`)

`worker/src/web/stems.rs`:

* `StemWriter` holds one open column for each stem: the lowest and the highest 16-bit value so far, as `i32`, and its frames (0 to 255).
* `put(&mut self, seg: &Segment) -> Result<Vec<Vec<(f32, f32)>>, StemError>`.  In the loop that makes the 16-bit values, it gives each frame's two values to the stem's open column.  When the column has `PEAK_COLUMN_FRAMES` frames, it pushes `(low as f32 / 32768.0, high as f32 / 32768.0)` and empties the open column.  It gives the new pairs of each stem, in the order of the stems: one list for each stem, also when the list is empty.
* `take_open(&mut self) -> Vec<Option<(f32, f32)>>`: the open column of each stem, or `None` for a column with no frames.  It empties each open column.  The argument list of `put` stays.  Of its 7 callers in the tests, 6 do not change.  `a_refused_stem_write_removes_the_stem_files` (`worker/src/web/tests.rs`) keeps the result in a variable: it maps the value away (`.map(|_| ())`).
* The division by 32,768 is exact in `f32`, and it keeps the order of the values.  So a pair equals, bit for bit, the lowest and the highest of the samples that the page reads from the file.
* A refusal or a failed write gives no peaks.  The separation then stops and removes the files, so the state of the open columns does not matter.
* Memory: one `Vec` of at most `n / 256 + 2` pairs for each stem of a segment of `n` frames.  No copy of a segment (MEM-1).

`worker/src/web.rs` and `worker/src/web/capture.rs`:

* `emit(seg, song_len, ended, writer)`.  `ended` says that `song_len` is the final length of the song.  After `put`, if `ended && w.frames() == song_len`, `emit` adds the pair of `take_open()` to each stem's list.  Then it sends `stored` with the peaks.
* `separate_chunks` gives `ended: true`: `Demixer::new` has the final length from the start.
* `capture_chunks` gives `ended: !growing`.
* No segment of a growing capture ends at the known frames.  A chunk runs only when the known frames reach `pos + chunk - border`, and its segment ends at `pos + step - border` (`Demixer::needs` and `take_ready`, `roformer/src/demix.rs`).  A growing demixer has `chunk > step`.  So `ended` is a guard against a change of the demixer, and test 8 pins it on `emit` alone.
* After the end, exactly one segment ends at the final length: the segments follow on, none is empty, and `StemWriter::finish` refuses any other count of frames.  So the open column is always sent, for a song and for a capture.
* A song of fewer than 256 frames sends one `stored` with one pair for each stem.  A song of 0 frames sends no `stored`, so it sends no peaks.

Tests, in `worker/src/web/tests.rs` and `worker/src/web/tests/capture.rs`.  A helper reads each `stored` that the test's `send` kept (`sent("stored")`), and joins the pairs of each stem.  A second helper makes the reference of a stem from the bytes of its `.part` file: the 16-bit values after the 44-byte header, as `v / 32768.0`, in columns of 256 frames, the last one shorter.  The reference is written by hand in the test, with `f32::min` and `f32::max`; it does not call the worker's code.

4. `a_stored_separation_sends_the_peaks_of_its_stem_files`: the fake run of `a_stored_separation_sends_no_samples` (`separate_song` with `FakeNetwork`).  `FAKE_FRAMES` is not a multiple of 256; the test asserts that, so the open column is in the test.  For each stem, the joined pairs equal the reference, bit for bit.  Also, at each `stored`:
   * the count of arrays equals the count of `stems`;
   * before the last `stored`, the pairs so far of each stem are `frames / 256` (the floor): only whole columns;
   * at the last `stored`, they are `len.div_ceil(256)`.
   * The test also asserts that the reference of two stems differs, so an order of stems that is wrong fails.
   * A second run has a chunk of 2,000 (step 1,000), through `separate_mix` or the demixer that the test makes.  The test asserts that a `stored` before the last has `frames % 256 != 0`, so a segment ends inside a column.  The same asserts hold.
5. `a_capture_sends_the_peaks_of_its_stem_files`: the same asserts for a capture, for each `Feed` of `a_capture_grown_in_blocks_gives_the_stems_of_the_stored_path` (or the feeds that give the stems of the stored path).  At least one feed has a `stored` before the end of the capture.  For that `stored`, the pairs so far are `frames / 256`.  One more feed has a chunk of 2,000, so a segment of a growing capture ends inside a column; the test asserts `frames % 256 != 0` for a `stored` before the end.
6. `a_song_of_whole_columns_has_no_open_column`: hand-made segments of 256 and 512 frames for `StemWriter::put`.  The two `put`s give 1 and 2 pairs for each stem, and `take_open()` then gives `None` for each stem.
7. `put_gives_only_whole_columns_until_the_end`, on `StemWriter` alone, with hand-made segments of 100, 300 and 200 frames of known values:
   * the first `put` gives 6 empty lists; the second gives 1 pair, of frames 0 to 255; the third gives 1 pair, of frames 256 to 511; `take_open()` then gives the column of frames 512 to 599.
   * Each value is given by hand: the low comes from one side and the high from the other, and a value at full scale (`1.0`, which clips to 32,767) gives `32767.0 / 32768.0`.  A value at negative full scale (`-1.0`, 16-bit value -32,768) gives exactly `-1.0`, and a value below it (`-1.5`) clips to `-1.0`.  A sample of `0.25` gives exactly `0.25`, which pins the scale `/ 32768.0`.
   * This test runs in CI's `browser-tests` job.  It is the check of the worker's peak code that CI runs, since CI does not run `e2e stored-stems` (the orchestrator, 2026-12-09).
   * `take_open()` empties the open column: a second `take_open()` gives `None` for each stem, and a fourth `put` of 256 frames gives exactly 1 pair of its own values.
8. `emit_sends_the_open_column_only_at_the_end_of_a_song_that_ended`: `emit` with a `StemWriter` and hand-made segments.
   * a) 100 frames, `song_len` 1,000, `ended` true: the `stored` has 6 arrays, each of length 0.
   * b) Next, 200 frames that end at `song_len` 300, `ended` false: 1 pair for each stem, and no open column.
   * c) A new writer, the same two segments, `song_len` 300 and `ended` true for both: the second `stored` has 2 pairs for each stem.
   * d) A new writer, one segment of 512 frames, `song_len` 512, `ended` true: the `stored` has exactly 2 pairs for each stem.  It fails first with a body that adds a pair for an open column with no frames.
   * It fails first with a body that always adds the open column.

Each writer of tests 6 to 8 ends with `abandon()`, since a held handle fails the tests after it.  Test 1 is the check of MEM-2: the tests' `send` of the worker keeps no transfer list.

`xtask/src/e2e.rs`, `e2e stored-stems`, in the same commit (PROTO-1):

* The script's `stored` handler also keeps `peaks`: for each array, its values as a plain array of numbers (a `Float32Array` does not pass through JSON).
* `stored_stems_checks` gets one check: "each `stored` has the peaks of its stems, and the joined peaks equal those of the stem files".  For each stem, it decodes the stem file that the scenario already reads (16-bit values, `v / 32768.0`), gives each frame, through `engine::readahead::pcm16_to_f32`, to `engine::overview::PeakColumns::push`, and adds `open()` at the end.  So the check uses the page's reader.  The joined pairs of the replies must equal these, bit for bit.  This ties the worker's code to M1's type, on the real model.
* The native tests of `stored_stems_checks` (the fixture `stored_stems_reply`) get the peaks, and one case for each of: a missing `peaks`, a wrong pair, a missing last column.  Each fails first.
* The new check reads only `peaks` and the stem files.  It compares the count of arrays of each `stored` with the 6 stems of `roformer::STEMS`, not with the reply's `stems`, `frames` or `len`.  So each existing case of the test still fails exactly one check.  The existing case `/stored` gets the peaks of the whole clip in its one reply: 1 pair for each stem.
* The fixture gives each pair by hand, from the values of its clip as 16-bit values divided by 32,768.  It does not call `PeakColumns`.
* The count of checks that the test asserts goes from 16 to 17.  The fixture's clip has 4 frames, so its peaks are no pair in the first `stored` and 1 open pair in the last.
* `xtask/e2e/worker.js` needs no change: it gives the whole reply to `opts.stored`.  `worker-check` and `weights` read no field of `stored`.  Their runs still show that a worker with the new field passes them.

### Step 3: the docs (DOC-1)

* `docs/invariants.md`: PROTO-1 "Enforced by" names tests 1 to 3.  MEM-2 "Enforced by" names test 1.  LAYER-1 needs no change.
* `docs/tech-debt.md`, TD-16: no change of text.  The missing `peaks` is one more silent default of the kind that it names; the Decision log line names TD-16.
* `docs/ARCHITECTURE.md`: where it says what `stored` carries (the worker's bullet, and "Listen…" if it gives the fields), add the peaks.  Do not say that the page draws them: that is M4.
* `.claude/rules/protocol.md` and `CLAUDE.md` need no change.  If a step shows a need, the team leader gives a step checkpoint first.
* The parent plan: the team leader gives the orchestrator a diff for the M1 bullet "The worker and the page use the same code" and for the M3 bullets (LAYER-1, the Rust type, the missing field).

### Acceptance

* `cargo test -p stem-protocol` passes.
* `cargo run -p xtask -- web-test` passes in Chrome, with tests 1 to 8.  To run one crate's tests while working, use the filter of `web-test` (`docs/references/local-browser-testing.md`).
* `cargo test -p xtask stored_stems` passes, with the new cases.
* `cargo test -p app the_peak_column_of_the_wire_is_the_first_column` passes.
* On this Mac's GPU, with `--weights` set to the model file in `third_party/models/`:
  * `cargo run -p xtask -- e2e stored-stems --browser chrome --weights <model>` passes, with the new check.
  * `cargo run -p xtask -- e2e worker-check --browser chrome --weights <model>` passes.
  * `cargo run -p xtask -- e2e weights --browser chrome --weights <model>`: each check passes but the known one, "part 1: the f32 stems have M3's six hashes" (`docs/references/local-browser-testing.md`, "Known local failures").  Compare its failed checks with a run at `65d76c6` only if another check fails.
  * `cargo run -p xtask -- e2e capture-separate --browser chrome --weights <model>` passes: the page still reads `stored` of a capture.
* `STEMYLA_PERF_WEIGHTS=<model> cargo run -p xtask -- check --tier push` passes, with the perf gate.  The cost of the peaks is a `min` and a `max` for each sample; the gate shows that the chunk time does not change beyond its bound.
* `<model>` is the absolute path of `third_party/models/bs_roformer_sw.f16.safetensors`.  The brief of each agent gives it.

## Validation and acceptance

* Each line of "Acceptance" passes.  The close-out names each GPU run, its browser and its result.
* `git diff --stat 65d76c6..HEAD` names only `protocol/`, `worker/`, `xtask/src/e2e.rs`, `docs/`, and in `app/` only the matches and tests of `Reply::Stored` and the tie test.
* With no GPU or no model file, the GPU runs go under "Not verified".  On this Mac, both are there.

## Idempotence and recovery

Each step is one signed commit on `graphs/while-live`.  A session that resumes reads Progress below.  After Step 1 alone, the wire is as before: no `stored` has a `peaks` field.  A revert of Step 2 gives that state back.  A revert of Step 1 needs a revert of Step 2 first.  M4 reads the field, so a revert of M3 needs a revert of M4 first.

## Progress

* [ ] Step 1: the field on the wire, with tests 1 to 3 and the tie test.
* [ ] Step 2: the worker computes and sends the peaks, with tests 4 to 8, and the check of `e2e stored-stems`.
* [ ] Step 3: the docs.
* [ ] The GPU runs: `e2e stored-stems`, `worker-check`, `weights`, `capture-separate`; `web-test`.
* [ ] `check --tier push` passes, with the perf gate.
* [ ] The review rounds.

## Surprises and discoveries

* 2026-12-09: `stem-worker` cannot take `engine` (LAYER-1), so the worker cannot call `engine::overview::PeakColumns`.  The parent plan's M1 bullet "The worker and the page use the same code" does not hold for the worker.  See "Context and orientation".
* 2026-12-09: the wire has no version in `Alive` (TD-16).  The brief asked whether the version changes; there is none to change.

## Decision log

* 2026-12-09, agent (team leader): the worker has its own code for the peaks, on the 16-bit values, in `StemWriter`.  Reason: LAYER-1 refuses `engine` to `stem-worker`.  `stem_protocol::PEAK_COLUMN_FRAMES` holds the column size, a test of `app` ties it to `GROWING_COLUMN_FRAMES`, and `e2e stored-stems` compares the worker's peaks with `PeakColumns` over the stem files.
* 2026-12-09, agent (team leader): `Alive` gets no version, and a `stored` with no `peaks` decodes with empty peaks.  Reason: the wire has no version (TD-16), and the newest field, `behind`, decodes as its default when it is missing.  This is one more silent default of TD-16.  The parent plan calls the field optional.
* 2026-12-09, agent (team leader): `Reply::Stored::peaks` is `Vec<Vec<(f32, f32)>>`, and the encoder writes no `peaks` field for empty peaks.  Reason: native tests and the tests of `app` make the reply with no JS array; M4 gives the pairs to `put_columns` as they are; and an empty `peaks` array with 6 stems would be refused by the count rule.
* 2026-12-09, agent (team leader): `emit` takes `ended`, and finds the last segment as the one that ends at the final length.  Reason: a capture that grows has no last segment, and a song has no flag for its last segment in `separate_chunks`.
* 2026-12-09, agent (team leader), from the plan review: `StemWriter` gets `take_open()`, and `put` keeps its argument list.  Reason: 6 of the 7 callers of `put` in the tests then do not change.
* 2026-12-09, agent (team leader), from the plan review: the decoder refuses arrays of different lengths.  Reason: each stem of one `stored` has the same new frames, so a difference is a fault of the sender.
* 2026-12-09, agent (team leader), from the plan review: `stem-worker` does not take `engine` as a dev-dependency (option d).  Reason: it adds an edge to the layers table for a check that `e2e stored-stems` already makes.

## Outcomes and retrospective

Not yet written.

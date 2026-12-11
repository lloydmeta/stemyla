# Waveforms while a capture grows, follow-up: peaks never end a separation, and `e2e weights` knows each GPU

## Purpose

A follow-up of `docs/plans/completed/graphs-while-live.md`, in the same PR.  It does the maintainer's two decisions of 2026-12-10.

* Part A: a `stored` or a `segment` reply with good frames or samples and unusable `peaks` no longer ends its separation.  The separation goes on to `done`.  The lanes that draw from peaks show no waveform for the rest of that job.  The final waveforms come from the samples at the end, as today.  The maintainer's reason: a visualisation must not break a separation.
* Part B: the check "part 1: the f32 stems have M3's six hashes" of `e2e weights` fails on the M2 Pro, since its recorded hashes come from another GPU.  After this plan the check passes on a known set of hashes for each known GPU, and names the set that matched.

The section "How the work runs" of the parent plan governs this follow-up: the same branch, the same PR and the same review rule.  One team does it.

## Context and orientation

Terms:

* Storage path, memory path, sink, preview, preview lane, link, peaks, peak column, open column: as `docs/plans/completed/graphs-while-live-segment-peaks.md` defines them.
* Peak lane: a lane that draws its waveform from the peaks of the wire while a job runs.  It is a preview lane of a separation of the open song (the two paths), or a stem lane of a growing song.
* Unusable peaks: a `peaks` field that is missing, that the decoder cannot read, or whose column count does not fit the frames of its message.
* Suspended: the state of the peak lanes of one job after unusable peaks.  The lanes draw no waveform, and take no more peaks, until the job ends.

The state at `0e73083`, part A:

* `protocol/src/lib.rs`: `Reply::Segment` and `Reply::Stored` each have `peaks: Vec<Vec<(f32, f32)>>`.  `put_peaks` writes the field for the two replies, and `read_peaks` reads it.  `read_peaks` gives empty peaks for a missing field (TD-16).  It gives an error for 5 malformed forms: not an array, a count of arrays that differs from the count of stems, an entry that is not a `Float32Array`, an odd length, and arrays of different lengths.  `Reply::from_js` then refuses the whole message.  The module text at the top of the file is the wire text, and says so.
* `app/src/separator.rs`, `onmessage`: a refused `segment` gives an error event, so the job fails.  A refused `stored` is logged and dropped.  The last `stored` so far and the link's ready count then do not move, so the job fails at `done` only if the dropped reply was the last `stored`.  The `Reply::Segment` arm gives the peaks to `StemPreview::stored` inside the closure of `Assembly::segment`.  The `Reply::Stored` arm gives them to `Link::stored` (`Sink::Link`) or to `StemPreview::stored` (`Sink::Preview`).  Each arm logs the line of the stem lanes when the peaks are not empty.
* `app/src/listen.rs`: `StemOverviews` holds the 6 `LaneOverview` values of one job.  `StemOverviews::put(stems, peaks)` adds the columns.  `StemPreview` and `Link` (`app/src/listen/growing.rs`) each hold one `StemOverviews`.  `StemPreview::stored` has no guard against peaks that come twice: a second `segment` from frame 0 inside one job adds its columns again.
* `app/src/lib.rs`: a preview lane is painted from `StemPreview::span` and `StemPreview::wave_of`.  A stem lane of a growing song is painted through `growing_wave_of`.  `listen::paint_growing_lane` draws a lane with no waveform when it gets no wave: the fill and the band, the look of the lanes before the waveforms of this PR.
* The worker (`worker/src/web.rs`, `emit`): each reply of a job gives each stem the new whole columns of 256 frames.  The open column comes only with the reply that ends the song: `ended`, and the frames so far equal the song's frames.  So after a reply at `frames` frames of a song of `len`, a stem has `frames / 256` columns, rounded down.  Only if `frames == len` can it have one more, for the open column.
* `xtask/src/e2e.rs`: the page script of `stored-stems` reads `peaks` of each `segment` and each `stored` by hand, and its checks compare them with the samples.  `xtask/e2e/worker.js` gives each reply as it is.
* Text that states the refusals: the wire text of `protocol/src/lib.rs`, the doc of `Reply::Stored::peaks`, the comment above the refused `segment` in `onmessage`, and the "Enforced by" list of PROTO-1 in `docs/invariants.md`, which names `a_stored_reply_with_wrong_peaks_is_refused` and `a_segment_reply_with_wrong_peaks_is_refused`.  TD-16 in `docs/tech-debt.md` names the silent defaults.  `docs/ARCHITECTURE.md` describes the preview and the stem lanes, and does not state the refusal.  The Decision log of the segment-peaks plan is history, and is not edited.
* `StemOverviews::wave_of` gives `None` only for a name that is not a stem.  A wave with no column paints no waveform (`wave_pixels`).  `Link::stem_wave` and `growing_wave_of` read the link's overviews through `wave_of`.
* The fit rule takes replies of 0 frames and 0 columns from frame 0.  The real worker sends none (corrected in review round 1, finding 1-8; see "Surprises and discoveries").

The state at `0e73083`, part B:

* `xtask/src/e2e/weights.rs`: `M3_HASHES` holds six SHA-256 values of the 16-bit stem files of part 1, from the Radeon Pro 5500M of the other Mac.  The check is `hashes == M3_HASHES`.  Its text does not show the hashes of a failed run; `note_run` writes them as notes.
* `docs/references/local-browser-testing.md`, the note that starts "On the M2 Pro, `e2e weights`": the check fails on the M2 Pro in Chrome and in Safari, with four hashes that differ.  The cause is the GPU.  The note gives each hash by its first 8 digits only.
* `docs/tech-debt.md`: TD-8 has no bullet on this check at `0e73083`.  The Goal names one; a search for `M3_HASHES`, "six hashes" and "Radeon" finds none in the file.

## Plan of work

Each new test fails first, on an assert.  Write the test against a body that compiles and gives a wrong value.  Record the failed assert of each test in Progress.  A test that passes at once gets a mutant by hand: break the code, see the failed assert, restore, and record it.  Run `cargo run -p xtask -- check --tier commit` before each commit, joined to the commit with `&&`.  Sign each commit.  Each step is one commit.  A step fixes each doc that it makes wrong, in its commit (DOC-1).

The design is the smallest that the Goal allows.  It adds one small enum to the wire's decoded value, and one state with one counter to `StemOverviews`.  It adds no module, no crate, no message, no wire field and no asset.  The painter does not change.

### Step A1: the decoder keeps the frames and the samples (`protocol/`, each user of the field, `xtask` if a reader changes, docs)

The decoded value:

* `Reply::Segment::peaks` and `Reply::Stored::peaks` get one new type of `stem_protocol`, an enum.  The names are the implementer's choice; this plan calls it `Peaks`.  It has two cases:
  * the columns: one list for each stem of `stems`, each of the same length, which can be 0;
  * unusable, with the cause as a text for a log line.
* The wire's bytes do not change.  `read_peaks` returns `Peaks` and never fails.  A missing field gives unusable peaks with the cause "no peaks field" (an old cached worker, TD-16).  Each of the 5 malformed forms gives unusable peaks with the cause that `read_peaks` gives today.
* `put_peaks` writes the field for the columns, and no field for unusable peaks.  The worker never makes unusable peaks.  Say in the doc of the enum that the cause does not cross the wire.
* The worker (`worker/src/web.rs`, `post_segment` and the `stored` of `emit`) always sends the columns, with one list for each stem.  A reply of no stems writes an empty array.  Check each site that builds a reply with `Vec::new()` for "no peaks", in the worker and in each test, and give it the case that it means.
* `Reply::from_js` still refuses each other malformed part of a `segment` and of a `stored`: `start`, `len`, `frames`, `stems`, a stem entry, a channel.
* One function writes the field and one reads it, for the two replies, as today (PROTO-1).  No code of the rule is written twice.
* In this step the page keeps today's drawing.  For unusable peaks, the two arms of `onmessage` give no columns and log no line of the stem lanes.  So this commit alone is a valid state: the job goes on, and the lanes get no new column.  Step A2 adds the suspended state.
* `xtask` (`xtask/src/e2e.rs`, `xtask/src/e2e/weights.rs`, `xtask/e2e/worker.js`): read each hand-written reader of `peaks`.  The checks of `stored-stems` still fail a reply of the real worker with missing or malformed peaks: the real worker must send good peaks.  Change a reader or its doc only where a sentence or a check becomes wrong, in this commit.  Record the result in the Decision log.

Docs, in this commit: the wire text at the top of `protocol/src/lib.rs` (the decoder keeps a reply with unusable peaks, and the page suspends the lanes; no "A refused `segment` fails its separation" for peaks), the docs of the two fields, the comment above the refused `segment` in `onmessage` if it becomes wrong, the "Enforced by" list of PROTO-1 in `docs/invariants.md` (the new names of the two tests of test 1), and TD-16 (a missing `peaks` is no silent default now: it is a named state).  `.claude/rules/protocol.md` changes only if a sentence becomes wrong; then give the diff to the team leader before the commit, and wait.

Tests (`protocol/tests/web.rs`, through a structured clone where the test has one today):

1. Each of the wrong fields of `wrong_peaks`, for `segment` and for `stored`: the reply decodes, with unusable peaks whose cause names the fault, and with the same `start`, `len`, `frames`, stem names and samples as the good reply.  The two tests `a_segment_reply_with_wrong_peaks_is_refused` and its `stored` twin become these tests.
2. A reply with no `peaks` field decodes with unusable peaks, cause "no peaks field", for the two replies.
3. Each other refusal stays, for the two replies, with unusable peaks in the same message: at least a missing `len`, a malformed stem entry of a `segment` and a stem name of a `stored` that is not text.  Use the tests that exist where they cover a case, and add the cases with a wrong `peaks` beside the other fault.
4. The round trip of good columns passes with no change of an assert but the type.  A reply of unusable peaks writes no field (a mutant by hand if it passes at once).
5. `app/src/separator.rs`: `a_segment_with_malformed_peaks_fails_its_separation` becomes `a_segment_with_malformed_peaks_does_not_fail_its_separation`: no error event, the samples reach `Assembly`, `done` gives the stems, and the preview has no column.  The same for a `stored` with malformed peaks on the storage path.  That `stored` is the last one (`frames == len`), and `done` gives `Event::StemsStored`.  At `0e73083` the page drops it, and `done` gives the error "the separation ended before any stems were stored".  These fail first before the decoder changes.

### Step A2: the peak lanes of the job are suspended (`app/src/listen.rs`, `app/src/listen/growing.rs`, `app/src/separator.rs`, docs)

One state and one rule, in `StemOverviews`, since the preview and the link each hold one:

* `StemOverviews` gets the suspended state and one count for the job: the columns that each list gave so far.  The count is of wire columns, not of the columns of `GrowingOverview`, which merges them.  The decoder makes sure that each list of one reply has the same length, so one count serves each list, also for a reply of fewer than 6 stems.  `StemOverviews::suspended() -> Option<&str>` gives the cause.
* One function takes a reply: the stem names, `frames` (the frames so far: `frames` of a `stored`, the end of a `segment`), `len`, and the `Peaks`.  It replaces `StemOverviews::put`, or wraps it.
  * Suspended already: it changes nothing.  Later good peaks of the job do not draw, so no column is misplaced.
  * Unusable peaks: it becomes suspended, with the cause of the decoder.
  * The columns do not fit: it becomes suspended, with a cause that names the counts.  The fit rule: the count after the reply equals `frames / 256` rounded down, or, only when `frames == len`, that value or the value rounded up.  `256` is `stem_protocol::PEAK_COLUMN_FRAMES`.  This covers a second `segment` from frame 0 that has columns.  Repeated replies of 0 frames and 0 columns fit.  The rule cannot see an open column that comes too soon at `frames == len` of a capture that grows; the next reply then does not fit.
  * Else it adds the columns.
  * At the change to suspended, it removes each column, and returns the cause one time.  A caller logs it.
* Suspended overviews have no column and take none, so each wave has no column, and `paint_growing_lane` draws the fill and the band with no waveform.  `wave_of`, `Link::stem_wave`, `growing_wave_of` and the painter do not change: `None` of `wave_of` keeps its one meaning, a name that is not a stem.  No label and no new colour: the plain lane is the fallback look that the maintainer named.
* `StemPreview::stored` and `Link::stored` pass the reply to that one function.  Each still sets its stored or ready frames from `frames`, with good or unusable peaks: the fill and playback go on.
* The log line, one for each job, from one function of `listen.rs` that makes the text: "the stem graphs are suspended until this job ends: CAUSE".  The separator logs it after "separator: " for a preview, and the link after "listen: ".  After it, no line of the stem lanes is logged for the job.
* A new job starts with new overviews (`StemPreview::new`, a new `Link`), so the state ends with its job.  `StemOverviews::clear` (a failure of the link's stems) keeps what it does today; check that a cleared link takes no more peaks, as today.
* If the fit rule suspends a lane in a real run (`e2e separate`, `e2e capture-separate`, `e2e stored-stems`, the wasm tests with the real worker), the rule or this plan's reading of the worker is wrong.  Stop, and report to the team leader with the cause line.  Do not loosen the rule alone.

Docs, in this commit: `docs/ARCHITECTURE.md` (the preview of a separation and the stem lanes of a growing song: the suspended state, its three causes, the log line), the docs of `StemOverviews`, `StemPreview::stored` (its text on no guard becomes wrong) and `Link::stored`, the docs of `Sink` if a sentence becomes wrong, and `README.md` only if it describes the lanes of a running separation in a way that becomes wrong.

Tests:

6. Native, `app/src/listen.rs`, on `StemOverviews` and `StemPreview`: good replies in order add their columns; unusable peaks suspend, remove the columns, and return the cause one time; a later good reply adds nothing and returns no cause; the stored frames still rise.  The fit rule, as a table: whole columns in the middle of a song; the open column at `frames == len`; no open column at `frames == len` (a song of whole columns, or a capture that grows); too few columns; too many columns; an open column before the end, in the middle of a song; a second `segment` from frame 0 with columns; repeated replies of 0 frames and 0 columns, which fit.
7. Wasm, `app/src/separator.rs`, the memory path: a `segment` with an odd array, then a good `segment`, then `done`.  The job gives its stems and no error.  The preview is suspended (`suspended()` gives the cause), each stem's wave has no column, and its stored frames are those of the second segment.  The log has one line "separator: the stem graphs are suspended until this job ends: " with the cause of the odd length, and no line of the stem lanes after it.  Read the log as the tests of the line of the stem lanes read it.
8. Wasm, the storage path with a preview: the same with `stored` replies, and `done` gives `Event::StemsStored`.  That assert is a control: it passes after Step A1.  The test fails first on the suspended state and the log line.
9. Wasm or native, the link (`app/src/listen/growing.rs` has the tests of `Link::stored`): a `stored` with unusable peaks, then a good one.  The ready frames rise as with good peaks, the link's overviews are suspended, each stem's wave has no column, and the log has one line "listen: the stem graphs are suspended until this job ends: ".  The original lane keeps its waveform.
10. A reply with no `peaks` field suspends: `a_segment_with_no_peaks_sets_the_stored_frames_of_the_preview` and `a_stored_with_no_peaks_sets_the_stored_frames_of_the_preview` keep their assert of the stored frames, and get the asserts of the state and the line.  The link's twin, `a_stored_with_no_peaks_gives_no_column_and_sets_the_ready_count` (`app/src/listen/web/tests/growing.rs`), gets the state and the "listen: " line.
11. A second `segment` from frame 0 inside one job, with columns, suspends the preview, and the job's stems at `done` are those of the second song, as `Assembly` gives them today.
12. The next job after a suspended job draws: a new preview takes good peaks.
13. A test at the level of the app (`app/src/lib.rs`, beside `a_segment_fills_the_preview_on_the_memory_path`): after unusable peaks, the preview is suspended, the preview lane's wave has no column, and its span is that of the stored frames.  The painter does not change, so no pixel test is needed.  If the painter must change after all, add a snapshot or a pixel test of a suspended lane, and record why.
14. Each test of today that sends good peaks passes with no change of an assert.  Their fixtures must fit the fit rule; where a fixture sends columns that do not fit its frames, correct the fixture and record each one in the Decision log.  A known one: `segment_with(0, 600, 600, column(0))` of `app/src/separator.rs` has 1 column where the rule needs 2 or 3.  A fixture of "no new column" is one empty list for each stem; the columns case with no list, for a reply with stems, does not fit the decoder's count rule.

### Step B: a set of hashes for each known GPU (`xtask/src/e2e/weights.rs`, docs)

* Get the six hashes of part 1 on the M2 Pro first.  After `(cd app && trunk build --release)`, run `cargo run -p xtask -- e2e weights --browser chrome --weights third_party/models/bs_roformer_sw.f16.safetensors` with `CHROMEDRIVER` set.  `note_run` prints the six hashes.  Run it two times: the six hashes must be equal.  Then run it with `--browser safari`.
* Replace `M3_HASHES` by a table of named sets, for example `HASH_SETS: [(&str, [&str; 6]); N]`:
  * "Radeon Pro 5500M": the six values of today;
  * "Apple M2 Pro": the six of the Chrome run here;
  * only if Safari's six differ from Chrome's: "Apple M2 Pro, Safari", and name the Chrome set "Apple M2 Pro, Chrome".
* One pure function gives the name of the set that equals the six hashes of a run, or nothing.  A set matches only when each of its six values is equal, in the stem order.
* The check passes when a set matches.  Its text names the set: "part 1: the f32 stems have the six hashes of a known GPU: NAME".  With no match it fails, and its text holds the six hashes of the run, each with its stem name.
* The comment of the constant says where each set comes from: the GPU, the browser, the date and the commit.  Each other user of `M3_HASHES` in the workspace follows (search `xtask/` and `docs/`).
* Docs, in this commit: the note of `docs/references/local-browser-testing.md` (the check now passes on the M2 Pro; keep the facts on the cause), the module text of `weights.rs`, and each other doc line that says the check fails here.
* The two sets differ by the GPU's floating-point results.  This plan does not make the kernels give equal bits on each GPU.

Tests (native, `xtask`):

15. The function: the Radeon set gives its name; the M2 Pro set gives its name; six hashes with one value of another set give nothing; a set in another stem order gives nothing; fewer than six give nothing.  It fails first against a body that gives the first set's name always, and one that gives nothing always.
16. The table: each set has six values of 64 lower-case hex digits, and no two sets are equal.
17. The text of the failed check holds each of the six hashes of the run.  Make the text in a pure function so the test reads it.
18. `e2e weights --browser chrome --weights third_party/models/bs_roformer_sw.f16.safetensors` passes each check on the M2 Pro, and its output names "Apple M2 Pro".  Record the counts.  Record the Safari run and what it matched.

## Validation and acceptance

At the last code commit, on the M2 Pro, with `CHROMEDRIVER` set and the model file `third_party/models/bs_roformer_sw.f16.safetensors`:

* `STEMYLA_PERF_WEIGHTS=third_party/models/<file> cargo run -p xtask -- check --tier push` passes, with the perf gate and the PyTorch reference tests.
* `cargo build -p xtask` passes.
* `cargo run -p xtask -- web-test` passes in Chrome, and with `--browser safari`.
* After `(cd app && trunk build --release)`, each of these passes each check, with `--browser chrome --weights third_party/models/<file>`: `e2e stored-stems`, `e2e worker-check`, `e2e worker-check --reference third_party/roformer/web`, `e2e weights`, `e2e separate`, `e2e capture-separate`.
* In `e2e separate` and `e2e capture-separate`, the log has no line "the stem graphs are suspended": the real worker's peaks fit the rule.  Read the log or the scenario's notes to show it; if the scenario does not show the log, add a check that the line is absent to the scenario, with a native test of it.
* Not verified, to list in the PR: the memory path in the page under WebDriver, which no scenario reaches (the wasm tests with a fake worker cover it); a suspended lane on a screen, which no person saw; the Radeon set on the Radeon Mac at this commit.

## Idempotence and recovery

Each step is one signed commit on `graphs/while-live`.  A session that resumes reads Progress first.  After Step A1 alone, unusable peaks give a job that goes on with lanes that get no more columns: a valid state.  Step B does not depend on part A.  A revert of A1 needs a revert of A2 first.

## Progress

* [x] The plan, reviewed by a `Plan` agent in 1 round, and committed.  Done 2026-12-10.
* [x] Step A1: the decoder keeps the frames and the samples.  Done 2026-12-10, in `ef8f096`, "The decoder keeps a reply whose peaks it cannot use".  The commit check ran tier `push` for the strict paths: 12 lines passed.  The full `web-test` in Chrome passed: 6 crates, 653 tests ok, 0 failed.  The failed assert of each test, against a decoder that refused the 5 malformed forms and gave empty columns for a missing field:
  * Test 1, `a_stored_reply_with_wrong_peaks_keeps_its_frames`: "null: Err(Malformed { kind: "stored", text: "stored message: peaks is not an array" })".
  * Test 1, `a_segment_reply_with_wrong_peaks_keeps_its_samples`: "null: Err(Malformed { kind: "segment", text: "segment message: peaks is not an array" })".
  * Test 2, `a_stored_reply_with_no_peaks_has_no_peaks_field`: "a hand-written stored", left `Ok(Columns([]))`, right `Ok(Unusable("no peaks field"))`.  Its `segment` twin, `a_segment_reply_with_no_peaks_has_no_peaks_field`: "a hand-written segment", with the same two values.
  * Test 3, `each_other_fault_is_refused_beside_wrong_peaks`: "the control of stored".  The 9 refusals are a missing `frames`, `len` and `stems` and a stem name that is not text of a `stored`, and a missing `start`, `len` and `stems` and two malformed stem entries of a `segment`.  Each has `peaks: null` beside the fault.
  * Test 4: the two round trips of good columns pass with no change of an assert but the type.  The columns of a reply of no stems, against an encoder that wrote no field for an empty list: "a field for no stems".  A reply of unusable peaks writes no field: the mutant by hand wrote an empty array for unusable peaks, and the two tests of test 2 failed on "no peaks field".
  * Test 5, `a_segment_with_malformed_peaks_does_not_fail_its_separation`: "no error of the separation", left `[("separate", "segment message: an array of peaks has the odd length 3")]`, right `[]`.
  * Test 5, `a_stored_with_malformed_peaks_does_not_fail_its_separation`: "no error at done", left `[("separate", "the separation ended before any stems were stored")]`, right `[]`.
* [x] Step A2: the peak lanes of the job are suspended.  Done 2026-12-10, in `4a07547`, "Unusable peaks suspend the stem graphs of their job".  The commit check ran tier `push`: 12 lines passed.  At this commit, in Chrome 158 with the real worker: `e2e separate` 10 ok, `e2e capture-separate` 19 ok and `e2e stored-stems` 18 ok, each with 0 failed, and no line of suspended stem graphs.  The failed assert of each test, against a `StemOverviews::take` that did nothing for unusable peaks and a fit rule that passed each count:
  * Test 6, `unusable_peaks_suspend_the_stem_overviews_for_the_rest_of_the_job`: "the cause, one time", left `Nothing`, right `Suspended("an array of peaks has the odd length 3")`.
  * Test 6, `a_suspended_preview_keeps_its_stored_frames_and_draws_no_column`: left `None`, right `Some("the stem graphs are suspended until this job ends: no peaks field")`.  It holds test 12 at the native level: a new preview draws.
  * Test 6, the fit rule, `the_columns_of_each_reply_must_fit_its_frames`: "too few columns", left `None`, right `Some(0)`.  The table has 12 cases.  `a_preview_takes_the_peaks_and_the_frames_of_each_stored` failed too, on its new assert `preview.suspended().is_some()`.
  * Tests 7 and 12, `a_segment_with_malformed_peaks_suspends_the_preview_of_its_job`: "at the odd array", left `(None, 300)`, right `(Some("an array of peaks has the odd length 3"), 300)`.
  * Test 8, `a_stored_with_malformed_peaks_suspends_the_preview_of_its_job`: "at the odd arrays", with the same two values.
  * Test 9, `a_stored_with_unusable_peaks_suspends_the_stems_of_the_link`: "the ready count rises, and the lanes are suspended", left `(40000, None)`, right `(40000, Some("no peaks field"))`.
  * Test 10, `a_segment_with_no_peaks_sets_the_stored_frames_of_the_preview`, `a_stored_with_no_peaks_sets_the_stored_frames_of_the_preview` and `a_stored_with_no_peaks_gives_no_column_and_sets_the_ready_count`: each on its new assert of the state, left `None`, right `Some("no peaks field")`.
  * Test 11, `a_second_segment_from_frame_0_suspends_the_preview`: "the second segment from frame 0", left no cause and 4 columns of the bass, right `Some("the peaks have 4 columns at 600 of 600 frames, where 2 fit")` and no column.  Since review round 1, the cause ends "where 2 or 3 fit".
  * Test 13, `unusable_peaks_suspend_the_preview_lanes_of_the_app`: left `None`, right `Some("no peaks field")`.  The painter did not change, so the step has no pixel test.
  * Test 14: each fixture that did not fit is in the Decision log.  The first full `web-test` in Chrome after the change had 1 failed test, `the_preview_stays_from_done_until_the_stems_show`, from its fixture.  After its correction, the tests of the preview passed.
  * The check of the scenarios, `a_line_of_suspended_graphs_fails_its_check` (`xtask`), against a check that passed each log: "separator: no stem graph is suspended (lines: [...])".
* [x] Step B: a set of hashes for each known GPU.  Done 2026-12-10, in `c984b16`, "e2e weights takes the hashes of each known GPU".  The commit check ran tier `push`: 12 lines passed.  The six hashes of part 1 on the M2 Pro, at `ef8f096`: two runs in Chrome 158.0.8127.108 and one run in Safari 27.2 gave the same six values.  So the table has two sets, and Safari has no set of its own.  The failed assert of each test:
  * Test 15, `a_run_matches_only_the_set_with_its_six_hashes_in_order`.  Against a body that gave the first set's name always: left `Some("Radeon Pro 5500M")`, right `Some("Apple M2 Pro")`.  Against a body that gave nothing always: left `None`, right `Some("Radeon Pro 5500M")`.
  * Test 16, `each_set_has_six_hashes_and_no_two_sets_are_equal`, passed at once.  The mutant by hand gave the bass of the M2 Pro set an upper-case digit: "Apple M2 Pro: 55B981ea...".
  * Test 17, `the_hashes_check_names_the_set_or_gives_the_six_hashes`.  Against the first wrong body: left the text with "Radeon Pro 5500M", right the text with "Apple M2 Pro".  Its asserts of the failed text passed at once.  The mutant by hand gave the count of the hashes in place of the hashes: "bass: part 1: the f32 stems have the six hashes of a known GPU: none (6)".
  * Test 18 is in the runs of "Validation and acceptance", below.
* [x] The runs of "Validation and acceptance".  Done 2026-12-10, at `c984b16`, the last code commit, on the M2 Pro, with `CHROMEDRIVER` set and the model file `third_party/models/bs_roformer_sw.f16.safetensors`:
  * `STEMYLA_PERF_WEIGHTS=third_party/models/<file> cargo run -p xtask -- check --tier push`: 15 lines passed.  The perf gate: Chrome 158.0.8127.108, chunk lower quartile 3.44 s (bound 3.77 s); Safari 27.2, 5.37 s (bound 5.91 s).
  * `cargo build -p xtask`: passed.
  * `cargo run -p xtask -- web-test --browser chrome`: 6 crates passed, 658 tests ok, 0 failed.
  * `cargo run -p xtask -- web-test --browser safari`: 6 crates passed, 658 tests ok, 0 failed.  Safari 27.2.
  * `(cd app && trunk build --release)`: passed.
  * `e2e stored-stems`, Chrome 158: 18 ok, 0 failed.
  * `e2e worker-check`, Chrome 158: 2 ok, 0 failed.
  * `e2e worker-check --reference third_party/roformer/web`, Chrome 158: 4 ok, 0 failed.  The worst stem was 114.6 dB against the mix; the bound is 30 dB.
  * Test 18, `e2e weights`, Chrome 158: 17 ok, 0 failed, with "ok: part 1: the f32 stems have the six hashes of a known GPU: Apple M2 Pro".
  * `e2e weights --browser safari`, Safari 27.2: 17 ok, 0 failed, with the same line: it matched "Apple M2 Pro".
  * `e2e separate`, Chrome 158: 10 ok, 0 failed, with "ok: no stem graph is suspended (lines: [])".
  * `e2e capture-separate`, Chrome 158: 19 ok, 0 failed, with the same line for its two separations.
  * Not verified, to list in the PR: the memory path in the page under WebDriver; a suspended lane on a screen, which no person saw; the Radeon set on the Radeon Mac at this commit.
* [x] Review round 1, 2026-12-11: 9 findings and 12 missed mutants fixed in the commit "review round 1 fixes".  Finding 1-2 is the orchestrator's edit of `.claude/rules/protocol.md`, and 1-21 is refuted.  The failed asserts:
  * 1-3, `the_columns_of_no_stem_give_no_line`, passed at once.  The mutant by hand `if false {` in `StemOverviews::take`: "the columns of no stem", left `Columns`, right `Nothing`.
  * 1-4, `the_columns_of_each_reply_must_fit_its_frames`, before the change of `misfit`: left `Suspended("the peaks have 5 columns at 868 of 868 frames, where 3 fit")`, right the same text with "where 3 or 4 fit".
  * 1-9, `the_suspended_graphs_line_is_the_text_of_the_app` (`xtask`), with the constant changed to "the stem graphs were suspended": "suspended_line has no "format!(\"the stem graphs were suspended": ...".
  * 1-10 to 1-20 and 1-22: `Peaks::columns` left, so its 12 mutants left with it.
  * 1-1, 1-5, 1-6, 1-7 and 1-8 are text only.
* [x] Review round 2, 2026-12-11: 5 findings fixed in the commit "review round 2 fixes": 1 should-fix on the plan's text (2-1) and 4 nits.  `misfit` makes the text of the counts only for columns that do not fit (2-5).  No test changed: the tests of the cause pass with no change of an assert.  The mutants run of the round missed none.
* [x] Review round 3, 2026-12-11: 3 findings fixed in the commit "review round 3 fixes": 1 should-fix on VERIFY-1 (3-1) and 2 nits on a test doc and the comment of `HASH_SETS` (3-2, 3-3).  Finding 3-1 has 4 new cases, each with 4 columns at 868 of 2,000 frames.  Each passed at once.  The mutant by hand at each of the five call sites gave the frames so far in the place of the song's frames, and each failed the same assert: left `None`, right `Some("the peaks have 4 columns at 868 of 2000 frames, where 3 fit")`.
  * `StemPreview::stored` (`app/src/listen.rs`): the native test `a_preview_gives_the_songs_frames_of_a_reply_to_the_fit_rule`.
  * `Link::stored` (`app/src/listen/growing.rs`), and `link.stored` of the `stored` arm of `onmessage`: the wasm test `a_stored_gives_the_songs_frames_to_the_fit_rule_of_the_link`, one mutant for each site.
  * `preview.stored` of the `segment` arm: the wasm test `a_segment_gives_the_songs_frames_to_the_fit_rule_of_the_preview`, with `end` in the place of `len`.
  * `preview.stored` of the `stored` arm: the wasm test `a_stored_gives_the_songs_frames_to_the_fit_rule_of_the_preview`.
* [x] Review round 4, 2026-12-11, a late round on the fix range of round 3: no findings from 3 reviewers, and no mutant in the diff.  No fix commit.  It is the last round.
* [x] The review rounds (decision 0024).  Done 2026-12-11: 4 rounds on base `0e73083`, 21 agents, 1,323,793 tokens, 38.1 wall minutes, 0 interventions in the rounds.  No blocker.  Confirmed: 5 should-fix from reviewers, 1 of them significant (1-2, the sentence of `.claude/rules/protocol.md`), and 12 missed mutants of one method that left.  1 missed mutant is refuted (1-21, code for wasm32 only).  Each confirmed finding and each nit of rounds 1 to 3 is fixed.  No finding is reported and not fixed.  The orchestrator copies the log to `docs/reviews/`.
* [x] The checks at the last code commit, `a56aadc`, 2026-12-11, on the M2 Pro, with `CHROMEDRIVER` set and the model file `third_party/models/bs_roformer_sw.f16.safetensors`.  The commit that completes this plan changes only the plan's path in docs and in test comments.
  * `STEMYLA_PERF_WEIGHTS=third_party/models/<file> cargo run -p xtask -- check --tier push`: 15 lines passed (the orchestrator's run).  `cargo build -p xtask`: passed.
  * `cargo run -p xtask -- web-test --browser chrome`: 6 crates passed, 661 tests ok, 0 failed.
  * `cargo run -p xtask -- web-test --browser safari`: 6 crates passed, 661 tests ok, 0 failed.
  * `(cd app && trunk build --release)`: passed.
  * `e2e stored-stems`, Chrome: 18 ok, 0 failed.
  * `e2e worker-check`, Chrome: 2 ok, 0 failed.  With `--reference third_party/roformer/web`: 4 ok, 0 failed.
  * `e2e weights`, Chrome: 17 ok, 0 failed, with "the six hashes of a known GPU: Apple M2 Pro".  `e2e weights --browser safari`: 17 ok, 0 failed, with the same set.
  * `e2e separate`, Chrome: 10 ok, 0 failed, with "no stem graph is suspended (lines: [])".
  * `e2e capture-separate`, Chrome: 19 ok, 0 failed, with the same line.

## Surprises and discoveries

* The fit rule sees less of a capture that grows than the plan says.  While the song grows, `len` is the known frames, so `frames == len` can hold at each `stored`.  The rule then allows the count of whole columns or one more at each reply.  So an open column that comes too soon is found only by a later reply with `frames` before `len`.  The table of test 6 has the two cases.  The rule did not change: the plan forbids a change of the rule by the implementer, and the real worker sends the open column only at the end.
* The real worker sends no reply of 0 frames (review round 1, finding 1-8).  `Demixer::take_ready` in `roformer/src/demix.rs` has two guards.  It gives no segment when nothing new is ready: `if ready <= self.base { return None; }`.  It gives no segment when the ready part is all padding, as at the start of a song: `(hi > lo).then_some(..)`.  The second guard covers the case that the plan's Context named (review round 2, finding 2-1).  `emit` runs only for a segment.  The plan's Context said that the worker sends several such replies at the start of a song.  The fit rule takes them, and its table case stays, but no real reply needs it.
* Each commit of this plan touches a strict path, so the commit check runs tier `push`: about 22 minutes on the M2 Pro.

## Decision log

* 2026-12-10, the maintainer: peaks never end a separation.  A reply with good frames or samples and unusable peaks decodes; the peak lanes of that job are suspended; the final waveforms come at the end, as today.  One rule and one code for `stored` and `segment`.
* 2026-12-10, the maintainer: `e2e weights` gets a second set of hashes, of the M2 Pro, beside the Radeon set.  The check names the set that matched.
* 2026-12-10, agent (the team leader): the decoded value is an enum with two cases, the columns or unusable with its cause.  Reason: the page must tell "no new column" (a list of length 0 for each stem) from "no usable peaks", which an empty list held as one value before.  A missing field is unusable too, so TD-16's silent default of `peaks` ends.
* 2026-12-10, agent (the team leader): the suspended state and the fit rule are in `StemOverviews`.  Reason: the preview and the link each hold one, so one code serves the two replies and the three kinds of peak lane.
* 2026-12-10, agent (the team leader): the fit rule is in the plan.  Reason: it is one counter and one compare, and it closes the gap of a second `segment` from frame 0 that the segment-peaks plan left.
* 2026-12-10, agent (the team leader): the plan had 1 review round by a `Plan` agent: no blocker, 6 should-fix and 5 nits, each checked against the code and now in the plan.  It found no real job that the fit rule suspends.  A second round was not needed.
* 2026-12-10, agent (the team leader), after the plan review: `wave_of` does not change.  Reason: a wave with no column paints nothing already, and `None` of `wave_of` means a name that is not a stem.
* 2026-12-10, agent (the team leader), after the plan review: the Goal's edit of a TD-8 bullet has no target.  TD-8 has no bullet on the hashes check at `0e73083`, so the plan adds none.
* 2026-12-10, agent (the team leader): a suspended lane is the plain fill and band, with no label and no new colour.  Reason: the painter draws it today with no wave, and the maintainer asked for a visible fallback only if it is simple.
* 2026-12-10, agent (the implementer): the enum is `stem_protocol::Peaks`, with the cases `Peaks::Columns` (the lists) and `Peaks::Unusable` (the cause).  `Peaks::NO_FIELD` is the cause "no peaks field".  `Peaks::columns` gives the lists, or `None`.  `read_peaks` never fails, and `read_columns` holds the 5 causes with the texts of before.
* 2026-12-10, agent (the implementer): `put_peaks` writes an empty array for the columns of a reply of no stems.  Before, an empty list wrote no field.  Reason: no field now means unusable peaks, and the plan asks for an empty array.  The worker sends no reply of no stems.
* 2026-12-10, agent (the implementer): the fixtures of "no peaks" (`Vec::new()` before) are now unusable peaks with `Peaks::NO_FIELD`, so their messages have no `peaks` field as before.  They are `stored` and `segment` of `app/src/separator.rs`, `stored` of `app/src/listen/web/tests/growing.rs`, and the two `deliver_stored_and_done` of `app/src/lib.rs` and `app/src/listen/web/tests/separate.rs`.  The `segment` of no stems in the unit test of the kinds has the columns with no list.
* 2026-12-10, agent (the implementer): in Step A1 the page gives the arms an empty list for unusable peaks (`peaks.columns().unwrap_or(&[])`), and `StemPreview::stored` and `Link::stored` keep their forms.  Reason: the smallest valid state; Step A2 changes the two forms one time.
* 2026-12-10, agent (the implementer): `xtask` needs no change in Step A1.  `stored_stems_joined_peaks` still fails a reply of the real worker with a missing field ("has no peaks"), another count of arrays, or an array that is not whole pairs.  `xtask/e2e/worker.js` and `xtask/src/e2e/weights.rs` read no `peaks`.  No sentence of their docs became wrong.
* 2026-12-10, agent (the implementer): `.claude/rules/protocol.md` is not edited.  Its sentence "A missing field of a stem worker message decodes silently as a default today (TD-16)" stays true for each field but `peaks`, and it sends the reader to TD-16, which now names the `peaks` case.  The team leader gets a possible diff in the final report.
* 2026-12-10, agent (the implementer): the function of Step A2 is `StemOverviews::take(stems, frames, len, peaks)`, which replaces `StemOverviews::put`.  It gives a `listen::Took`: `Took::Columns`, `Took::Nothing` or `Took::Suspended(cause)`.  `StemOverviews::line_after` gives the line to log for a `Took`: the line of the stem lanes, the line of `listen::suspended_line`, or none.  Reason: one function chooses the line for the preview and for the link, so the rule "no line of the stem lanes after the suspended line" is in one place.  `listen::misfit` is the fit rule.  Its cause is "the peaks have C columns at F of L frames, where W fit".
* 2026-12-10, agent (the implementer): `StemPreview::stored(frames, len, stems, peaks)` gives the line to log, and the separator logs it after "separator: ".  `Link::stored(frames, len, stems, peaks)` logs its line after "listen: ".  The two lines are at the level `info`, as the line of the stem lanes.  `StemPreview::suspended` and `Link::stems_suspended` give the cause.
* 2026-12-10, agent (the implementer): `StemOverviews::clear` also ends a suspended state.  Reason: only `Link::fail` calls it, and a failed link gives no more reply to its overviews (`Link::stored` returns first), as today.
* 2026-12-10, agent (the implementer): the fixtures that did not fit the fit rule, each corrected (test 14):
  * `app/src/separator.rs`, `the_peaks_of_a_segment_reach_only_the_preview_of_the_front_job`: each `segment` of 600 of 600 frames had 1 column, and now has 2.
  * `app/src/listen/web/tests/growing.rs`, `the_peaks_of_each_stored_reach_the_stems_of_the_link_with_no_frame`: 33,000 frames had 1 column and 33,300 had 2; now 128 and 130.  Each wave now ends at the playable edge of 32,768 frames, so the test no longer shows a wave that ends at its columns before the edge.  The fit rule makes that state not reachable before the end.
  * The same file, `assert_each_lane_of_a_growing_song_has_its_wave`: 33,300 frames had 2 columns, and now 130.
  * The same file, `the_trim_limits_the_wave_of_each_stem`: the last `stored` had no `peaks` field, which now suspends the lanes.  It now has 6 empty lists.
  * `app/src/lib.rs`, `the_preview_stays_from_done_until_the_stems_show`: the last `stored` had no `peaks` field.  It now has the other 343 columns of the song (`deliver_last_stored_and_done`).
  * `app/src/listen.rs`, `a_preview_takes_the_peaks_and_the_frames_of_each_stored`: the `stored` of fewer frames is now at 520 frames with 6 empty lists.  The `stored` past the song's frames does not fit, and the test asserts that it suspends the lanes while the stored frames rise.
  * `app/src/listen.rs`, `the_picker_of_a_preview_gives_the_wave_of_each_stem_by_its_name`: its early case had 4 columns at 300 frames.  It now has 1 column, and the wave ends at the 256 frames of the column.
  * `app/src/listen.rs`, `the_span_of_a_preview_fills_to_the_stored_frames`: its replies now have no `peaks` field.
* 2026-12-10, agent (the implementer): the fixtures with no `peaks` field now suspend the lanes of their job, and log the line of that state.  The tests that use them for the frames only did not change.
* 2026-12-10, agent (the implementer): `e2e separate` and `e2e capture-separate` get one new check each, `no_suspended_graphs_check`: the log has no line "the stem graphs are suspended".  Reason: the scenarios print only the notes of their checks, not the page's log, and "Validation and acceptance" asks for this check then.  `e2e stored-stems` talks to the worker with no page, so it has no such line to read.
* 2026-12-10, agent (the implementer): `start_preview` of `app/tests/ui.rs` calls the new form of `StemPreview::stored`, and asserts that its columns fit.  Its columns were whole columns of its stored frames before, so no snapshot changed.
* 2026-12-10, agent (the implementer): the table of Step B is `HASH_SETS` in `xtask/src/e2e/weights.rs`, with the sets "Radeon Pro 5500M" and "Apple M2 Pro".  `known_gpu` gives the name of the set that equals a run, and `known_gpu_check` gives the pass and the text of the check.  `M3_HASHES` left.  A run of fewer or more than six hashes matches no set.
* 2026-12-10, agent (the implementer): the note on the hashes in `docs/references/local-browser-testing.md` moved from "Known local failures" to "The model".  Reason: the check passes on the M2 Pro now.  The facts on the cause stay.
* 2026-12-10, agent (the implementer): `README.md` needs no change.  Its one sentence on the lanes of a running separation stays right.
* 2026-12-10, agent (the implementer): the test of the other refusals is one test for the two replies, `each_other_fault_is_refused_beside_wrong_peaks`, and PROTO-1's list names it.  `a_stored_reply_without_its_counts_is_refused` stays as it is.
* 2026-12-11, the orchestrator and the team leader: `.claude/rules/protocol.md` got the exception of a missing `peaks` after the commit of Step A1.  The commit is "Name the exception of a missing peaks field in the protocol rule".  It came later since only the orchestrator edits `.claude/**`.  Review round 1 (finding 1-2) then narrowed the sentence to a job that draws stem graphs.  This line replaces the claim of the implementer's line of 2026-12-10 that the rule file is not edited.
* 2026-12-11, agent (the implementer), review round 1, findings 1-10 to 1-20 and 1-22: `Peaks::columns` left `stem_protocol`.  Reason: after Step A2 its one caller was `peak_bits` of `protocol/tests/web.rs`, which now matches on the enum.  A search of the workspace found no product caller.
* 2026-12-11, agent (the implementer), review round 1, finding 1-4: the cause of `misfit` names each count that fits.  At the song's frames with a short last column it says "where W or W+1 fit"; else "where W fit".
* 2026-12-11, agent (the implementer), review round 1, finding 1-9: the test of `xtask` reads the body of `suspended_line` in `app/src/listen.rs`, and asserts that its `format!` text starts with `SUSPENDED_GRAPHS_LINE`.  Reason: `xtask` cannot take `app` as a dependency for one text, and the scenarios that read the line need the model.
* 2026-12-11, agent (the implementer), review round 3, finding 3-1: the cases of the three callers in `onmessage` are three small wasm tests in `app/src/separator.rs`, and the case of the link is there too.  Reason: that file reaches `onmessage` with a link and with a preview, and one mutant then fails one test.

## Outcomes and retrospective

### What was achieved

* Peaks never end a separation.  The decoder of `stored` and `segment` keeps a reply whose `peaks` it cannot use, with its frames or its samples.  It still refuses each other malformed part.  One function writes the field and one reads it, for the two replies (PROTO-1).
* The decoded value is `stem_protocol::Peaks`: the columns, or unusable with the cause.  A missing `peaks` field is unusable too, so that silent default of TD-16 ended.
* Unusable peaks, and columns that do not fit the frames of their reply, suspend the stem graphs of their job.  The state and the fit rule are in `StemOverviews`, one code for the preview of the two paths and for the link of a growing song.  A suspended lane is the plain fill and band.  Later peaks of the job do not draw.  The stored and ready frames still rise, and the final waveforms come from the samples.
* The page logs one line for a job when its lanes become suspended, with the cause.  `e2e separate` and `e2e capture-separate` check that the real worker gives no such line.
* A second `segment` from frame 0 with columns now suspends the preview.  The segment-peaks plan left that case with no guard.
* `e2e weights` passes each check on the M2 Pro, in Chrome and in Safari.  Its hashes check takes the set of each known GPU, names the set that matched, and gives the six hashes of the run on no match.
* The review found gaps that the first tests did not see, and each is fixed: a method with a test caller only, a branch with no test, a hand copy of a log text in `xtask`, and callers of the fit rule with no test of their `len`.

### What was not

* Not verified: the memory path in the page under WebDriver, which no scenario reaches.  The wasm tests with a fake worker cover it.
* Not verified: a suspended lane on a screen.  No person saw one, and no pixel test draws one: the painter did not change.
* Not verified: the Radeon set on the Radeon Mac at this commit.  Its six values did not change.
* The fit rule cannot see an open column that comes too soon at the known frames of a capture that grows.  A later reply finds it.
* The page logs a missing `peaks` only for a job that draws stem graphs.  A job with no sink logs nothing (`.claude/rules/protocol.md`).
* The Goal named a bullet of TD-8 on the hashes check.  No such bullet was there, so none changed.

### What to do differently

* Check each claim of a plan reviewer on the code before it goes in the plan.  The claim that the worker sends replies of 0 frames was wrong, and cost two review findings.
* When a rule takes a new argument, write one test for each caller that tells the argument from its neighbour.  The table test of the rule did not see the five call sites.
* Do not add a public method for one test helper.  `Peaks::columns` gave 12 missed mutants, and left.
* Give each wait loop an end.  A loop that waited for a log line that never came ran for 3 hours.
* Join a script of edits to its commit with `&&`.  The first plan commit held the plan before its review fixes, since the edit script failed and the commit still ran.

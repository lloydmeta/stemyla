# Play the stems of a file while it separates, M1: one core for each growing song

## Purpose

This is the milestone plan for M1 of `plans/completed/play-while-stemming-files.md` (the parent plan).  The parent's M1 section and its DRY rules stay the criteria.  This plan gives the design and the steps.

After M1, the parts that each growing song needs are in one type, the core.  A capture's `Link` holds a core and keeps only the parts of a capture.  The separator gives each reply of a growing song's job to one sink arm, which serves a capture and a core with no capture.  The user sees no change.  No message changes (PROTO-1).

## Context and orientation

The state at the start, on 2026-12-12, at commit `be8e31d` on the branch `play-while-stemming-files`.  The parent plan's terms apply.

* `app/src/listen/growing.rs` (wasm32 only): `Link` holds the `SharedParams` (`params`), the reader's `Growth` (`growth`), the stem waveforms (`stems`, a `listen::StemOverviews`), the failed flag, and the state of a capture.  `Link::new` sets the ready count to 0 and `growing`.  `stored`, `done` and `fail` mix the parts of each growing song with the parts of a capture:
  * `stored`: the peaks, the ready count and the wake are for each growing song.  The limit of the trim (`ready_of`), the time of the automatic start, the time of the last `stored` and the two `listen:` log lines are parts of a capture.
  * `done`: the final ready count, the end of `growing` and the wake are for each growing song.  The limit and the `ended` flag are parts of a capture.
  * `fail`: the failed flag, the pause, the ready count of 0 and the cleared waveforms are for each growing song.  The monitor's gain is a part of a capture.
* `app/src/separator.rs`: `Sink::Link(Rc<Link>)` is the sink of a capture's job.  `onmessage` calls `progress`, `stored`, `done`, `unstored` and `fail` of the link.  `onerror` calls `fail` of each link.  `Separator::separate_capture` takes `Option<Rc<Link>>`.  The tests make a link with no player (`fn link()`).
* `app/src/lib.rs`:
  * `type Growing = Rc<playback::Growth>` on wasm32, and `Infallible` on native.
  * `load_song_with(song, growth: Option<Growing>)` makes the `SharedParams`.  With a growth, it sets `growing` and a ready count of 0.  `lane_sources` gives the growth to `playback::Playback::start`.
  * `begin_capture_separation` makes the `Growth`, calls `load_song_with`, then makes the `Link` from `self.params` and the growth.  So today a `Link` cannot exist before its song shows.
  * `StemApp::growing` is `Option<Rc<Link>>`.  `lib.rs` reads `link.growth`, `link.failed()`, `link.stem_wave` and the capture parts.
* The tests of a growing song are wasm32 tests: `app/src/listen/web/tests/` (`growing.rs`, `separate.rs`, `input.rs`), the tests of `app/src/separator.rs`, and `app/src/playback_tests/growing.rs`.  Many asserts read `link.params`, `link.growth`, `link.failed()`, `link.ended()`, `link.stem_wave` and `link.stems_suspended()`.
* `xtask/src/e2e/capture.rs` reads the log lines of a capture after `listen: `, and has fixtures that name `app/src/listen/growing.rs`.  The log text of a capture must stay the same, from the same module.
* `.cargo/mutants.toml` leaves `app/src/listen/growing.rs` out of the mutants run (`docs/tech-debt.md`).

What M3 needs from M1 (decision 2 of the parent: the live lanes of a file start at the first `stored`):

* M3 makes the core at the post of the job, and gives it to the separator as the job's sink.  No song with `growing` set shows then.
* `onmessage` gives each `stored` to the core, which sets the ready count and takes the peaks.
* At the first `stored`, M3 opens the song with `load_song_with`.  That player must use the `SharedParams` and the `Growth` of the core, with the ready count that the core has by then.

So the core makes its own `SharedParams` and `Growth`, and `load_song_with` takes them from the core.  A capture then goes the same way: it makes the core, then opens the song with it.  That is one code path for the two.

Three parts of the shared path stay as a capture needs them in M1, since M1 changes no behaviour.  M2 and M3 handle each for a file:

* The automatic start.  `Growth::new` gives `Start::Armed`, and the reader then starts playback at the first block that it holds.  Decision 2 keeps the play state of a file, so M3 calls `growth.cancel_start()` for a file's core, as `Link::new` does for a capture with no live stems.
* The status and the controls.  `load_song_with` gives the status row of a capture (`growing_source.growing_status()`) and `listen::allowed(true)` to each growing song.  M2 gives `listen::allowed` the case of a file, and M3 gives the status.
* `?checkreads=1`.  M4 needs it for a file.  So the core sets it at its making (D1), at one place.

## Plan of work

### How the team works

The team leader wrote this plan, has it reviewed, and runs the review rounds.  One implementer (a `general-purpose` subagent) does the steps and the review fixes.  It starts no other agent.  Before each commit it runs `cargo run -p xtask -- check --tier commit` (GIT-2).  It commits signed (`git commit -S`), with the attribution lines that the team leader gives.  It never pushes.

Each new test fails first, on an assert.  For a test of a type that does not exist yet, first add the type with methods that do nothing, so the test compiles and fails on its assert.  Then move the code.  No existing assert changes: not its text, and not its expected value.  A test helper can change where the API changed, such as `fn link()` of `app/src/separator.rs`.

The DRY rules of the parent plan apply ("Plan of work").  A doc that a step makes wrong changes in that step's commit (DOC-1).  The implementer does not edit `CLAUDE.md`, `.claude/**` or the parent plan.  It gives each such change to the team leader as text.

### The design

The names are in `app/src/listen/growing.rs`.

* D1, the core: `growing::StemGrowth`, the state of the growth of the stems of one growing song.
  * Its fields: `pub params: Arc<SharedParams>`, `pub growth: Rc<Growth>`, the `StemOverviews`, the failed flag, and the ready limit: the most frames of the ready count, or none.
  * `StemGrowth::new(lanes: usize) -> Rc<StemGrowth>` makes a `SharedParams` of `lanes` lanes and a `Growth`.  It sets the ready count to 0 and `growing`.  It sets `check_reads` of the growth from `separator::has_param("checkreads")`.  It needs no player and no shown song.
  * `stored(frames, len, stems, peaks) -> Option<String>`: after a failure, it changes nothing and gives `None`.  Else the overviews take the peaks, the ready count becomes `frames`, or the ready limit if that is less, and the reader wakes.  It gives the line of the stem lanes (`StemOverviews::line_after`), if there is one.  The caller logs it with its own prefix.
  * `done(last: Option<(usize, usize)>) -> bool`: with a whole last `stored` and no failure, it sets the final ready count (at most the ready limit), ends `growing`, wakes the reader and gives true.  Else it calls `fail` and gives false.
  * `fail()`: it sets the failed flag, pauses the player (`params.playing`), sets the ready count to 0 and clears the overviews.
  * `limit_ready(frames)`: it sets the ready limit, and lowers the ready count to it.  After a failure, the ready count is 0, and stays 0.  `ready_limit()` gives it.
  * `failed()`, `stem_wave(name, edge, f)` and `stems_suspended()`, with the code that `Link` has today.
  * The ready limit is a field of the core, so one function clamps the ready count (`ready_of` of today), for `stored`, `done` and `limit_ready`.  The name does not name a capture: it is the most frames that can become ready.  The other way is a `limit` parameter of `stored` and `done`.  It gives two signatures for each: the core's and the sink's.  `Link::trim` then writes the ready count directly.
* D2, `Link`: it holds one `StemGrowth`, and keeps only the parts of a capture.
  * `Link::new(core: Rc<StemGrowth>, earlier, earlier_session, earlier_name, step, (source, live_stems))`.  The fields `params`, `growth`, `failed`, `stems` and `limit` leave `Link`.  `Link::new` does not set the ready count or `growing`: the core did.  It keeps the `cancel_start` with no live stems.
  * `Link` has the public field `core: Rc<StemGrowth>`, and no `Deref`.  A reader of the core through a link writes `link.core.params`, `link.core.growth`, `link.core.failed()`, `link.core.stem_wave(..)` and `link.core.stems_suspended()`.  `Link` has no pass-on function and no second field.
  * `Link::stored`, `Link::done` and `Link::fail` keep their names and their signatures:
    * `Link::stored` returns at once after a failure, as today.  Else it calls the core's `stored`, logs its line after `listen: `, and does the parts of a capture: the start delay with its log line, the time of the last `stored`, and `stored_line`.  The log lines keep their text and their order.
    * `Link::done` calls the core's `done`.  On true, it sets `ended`.  On false, it does the capture part of a failure.
    * `Link::fail` calls the core's `fail`, then does the capture part of a failure.
    * The capture part of a failure is one private function: the monitor's gain of a tab capture goes to 1.
  * `Link::trim` sets the limit with `limit_ready`, then logs its line, since the line reads the limit.  `Link::limit()` and `original_wave` read `ready_limit()`.
  * Steps 1 to 3 gave the core through `Deref<Target = StemGrowth>`, so that no existing assert changed its text.  Review round 1 found that `Deref` is not the clean form (finding 1-1).  `Link` is not a pointer.  It hid `stored`, `done` and `fail` of the core behind functions of the same names with other effects.  With the field, a call that skips the parts of a capture shows `.core` in its text, such as `link.core.limit_ready(..)`.
  * The cost of the field: the receiver text changes in the tests that read the core through a link.  At `be8e31d`, 14 places of the tests read `link.params` or `link.growth`, and 16 call `failed`, `stem_wave` or `stems_suspended`.  No expected value changes.  That edit is the one exception to "no existing assert changes", in the commit of the round 1 fixes.
* D3, the sink: the trait `growing::JobSink`, which is what `onmessage` and `onerror` of the separator call for the job of a growing song.
  * `stored(&self, frames, len, stems, peaks)`, `done(&self, last) -> bool` and `fail(&self)` are required.
  * `progress(&self, done: u32, at: f64)` does nothing by default.  `unstored(&self, reason: &str)` calls `fail` by default.
  * `Link` implements it with its functions of today.  `StemGrowth` implements it, and logs the line of the stem lanes after `separator: `, as the preview arm does for a separation of the open song.
  * `Sink::Link(Rc<Link>)` becomes `Sink::Growing(Rc<dyn JobSink>)`.  `Sink::link` and `Posted::link` become `growing`.  `separate_capture` takes `Option<Rc<dyn JobSink>>`.  The separator imports no `Link`.
  * In M1, production code makes a `JobSink` only from a `Link`.  The implementation for `StemGrowth` is not dead code.  Decision 2 of the parent needs a core that takes `stored` in `onmessage` with no capture.  The parent's M1 asks for one arm for a capture and a file.  The other way, a `Sink` variant for each, is two arms.
* D4, the open: `type Growing = Rc<listen::growing::StemGrowth>` on wasm32.  `Infallible` stays on native.
  * `load_song_with(song, growing: Option<Growing>)` takes the `SharedParams` of the core, when one is given.  It does not set `growing` or the ready count: the core did.  It sets the tempo and the muted lanes as today, on one path.  `lane_sources` gives the core's `Growth` to `Playback::start`.
  * One small function with a `cfg` for each target gives the `SharedParams` of a `Growing`.  On native, it has no value to give.  So the rest of `load_song_with` has no `cfg` copy.
  * The caller makes the core with the lane count of the song that it opens.  `load_song_with` has a `debug_assert_eq!` of the two counts, and no runtime branch.
  * `begin_capture_separation` makes the shown song, then `StemGrowth::new` with its lane count, then calls `load_song_with`, and makes the `Link` from the core.

### Steps

Each step is one signed commit, or more.  Each leaves `cargo test -p app` and the wasm32 clippy line of `CLAUDE.md` green.

1. The core.  Write the new tests of `growing::StemGrowth` with no capture and no player (wasm32 tests, beside the tests of `app/src/listen/web/tests/growing.rs` or in a new file of that folder):
   * `StemGrowth::new(7)`: `growing` is set, the ready count is 0, and no failure.
   * `stored` sets the ready count to its frames, gives the overviews the peaks (`stem_wave` shows the columns), and wakes the reader.  For the wake, use a reader with a long idle time, as `the_waker_starts_a_read_at_once` does (`app/src/playback_tests/growing.rs`).  Add no test-only hook.
   * After `limit_ready`, the ready count is at most the limit, also after a later `stored` and after `done`.  Unusable peaks suspend the lanes, and the ready count still rises.
   * `fail` sets the ready count to 0, clears `playing`, clears the overviews and sets `failed`.  A later `stored` changes nothing.
   * `done` with a whole last `stored` sets the final frames and ends `growing`.  `done` with a short one, or with none, fails.
   * A pin of a capture, which passes before and after: after `Link::fail`, a `stored` leaves `last_stored_ms()` and `growth.start_at()` as they were.  Write it and commit it before the move.
   Then move the code from `Link` into `StemGrowth`, and make `Link` hold one (D1, D2).  The code that moves leaves `Link` in this commit.
2. The sink (D3).  Write the new tests in `app/src/separator.rs` first, with a `StemGrowth` of no capture as the sink of a storage job:
   * a `progress`, a `stored`, then `done`: the ready count, the columns, and `growing` off;
   * an `error` of the job, an `unstored`, and the worker's `onerror`: each fails the core.
   A test-only way to post a storage job with a sink is allowed, if `separate_capture` does not serve.  Then change `Sink`, `Posted` and `separate_capture`.
3. The open (D4).  Write the new test first: a core that has a `stored` before the open keeps its ready count through `load_song_with`, `growing` stays set, and `app.params` is the core's `SharedParams` (`Arc::ptr_eq`).  Then change `Growing`, `load_song_with`, `lane_sources` and `begin_capture_separation`.
4. The docs (DOC-1), in the step that makes them wrong, or here: `docs/ARCHITECTURE.md` ("A growing song") names the core and the link's parts; the module doc of `growing.rs`; each comment that names the link where the core now does the work.
5. The checks.  Record each result in Progress.  A scenario that cannot run is recorded with its reason.
   * `cargo run -p xtask -- check --tier push`.
   * `cargo run -p xtask -- web-test` in Chrome and in Safari (`docs/references/local-browser-testing.md`).
   * `cargo run -p xtask -- e2e capture-separate` and `capture-play` in Chrome with `--weights third_party/models/bs_roformer_sw.f16.safetensors`, if that doc says that an agent can run them on this Mac.

### Acceptance

* `cargo test -p app` passes.
* `cargo run -p xtask -- web-test` passes in Chrome and in Safari, with the new tests of steps 1 to 3 in the run.
* No existing assert changes: `git diff be8e31d -- app xtask | grep -E '^-[^-].*assert'` finds nothing.  If it finds a line, Progress says why that line is not an assert of before, such as a line of a test helper.  After review round 1, the command finds the lines whose receiver changed from `link` to `link.core` (D2): each such line has the same expected value.
* No message changes: `git diff be8e31d --stat -- protocol worker decoder writer xtask/e2e` is empty.
* Each new test failed first on an assert.  Progress names the failure text of each.  The pin of step 1 is the one exception: it passes before and after.
* `grep -nE "Sink::Link|growing::Link" app/src/separator.rs` finds a line only in the test module.
* In `struct Link`, `grep -nE "^\s+(pub )?(params|growth|failed|stems|limit):" app/src/listen/growing.rs` finds no field of `Link`.
* `cargo run -p xtask -- check --tier push` passes.

## Validation and acceptance

The commands of "Acceptance" above.  The review rounds follow decision 0024, through `/review-rounds be8e31d <round> "<criteria>"`.  The criteria are the M1 section and the DRY rules of the parent plan, and this plan.

## Idempotence and recovery

Each step is a signed commit on `play-while-stemming-files`.  A session that resumes reads Progress below, then `git log be8e31d..HEAD`.  M1 changes no behaviour, no message and no stored file.  A revert of its commits gives the tree of `be8e31d`.

## Progress

* [x] Step 1: the core `growing::StemGrowth`, and `Link` holds one.
  * 2026-12-12: the pin `a_stored_after_a_failure_leaves_the_times_of_the_capture` (`app/src/listen/web/tests/growing.rs`) passes in Chrome before the move, and after it.
  * 2026-12-12: the new tests of the core are in `app/src/listen/web/tests/stem_growth.rs`.  The test of the wake is in `app/src/playback_tests/growing.rs`, which has the reader of the test.  Each failed first in Chrome, against a `StemGrowth` whose `new`, `stored`, `done`, `fail` and `limit_ready` did nothing:
    * `a_new_core_grows_from_a_ready_count_of_zero`: "growing".
    * `a_stored_sets_the_ready_count_and_takes_the_peaks`: "assertion `left == right` failed: the first stored", left 18446744073709551615.
    * `the_ready_limit_caps_the_ready_count`: "assertion `left == right` failed", left `None`, right `Some(40000)`.
    * `unusable_peaks_suspend_the_lanes_and_the_ready_count_rises`: "assertion `left == right` failed: the ready count rises", left 18446744073709551615, right 40000.
    * `a_failure_pauses_the_player_and_clears_the_core`: "failed".
    * `done_with_a_whole_last_stored_ends_the_growth`: "the stems are whole".
    * `done_with_a_short_last_stored_or_none_fails_the_core`: "short: failed".
    * `a_stored_of_the_core_starts_a_read_at_once`: "nothing is ready".  With the final code less the wake in `StemGrowth::stored`, it failed with "the block was not read within 2 s of the stored".
  * 2026-12-12: after the move, in Chrome: `web-test --browser chrome stem_growth` 7 passed; `a_stored_of_the_core` 1 passed; `growing` 63 passed in the app's lib, with the pin.
* [x] Step 2: the sink `growing::JobSink`.
  * 2026-12-12: the new tests are in `app/src/separator.rs`.  `separate_capture` serves to post the job with a core as its sink, so no test-only post was added.  Each failed first in Chrome, against an `impl JobSink for StemGrowth` whose functions did nothing:
    * `the_replies_of_a_job_reach_a_core_with_no_capture`: "assertion `left == right` failed: the first stored", left `(0, [[], [], [], [], [], []], true)`.  With `stored` done and `done` empty: "done ends the growth".
    * `each_failure_of_a_job_fails_a_core_with_no_capture`: "assertion `left == right` failed: an error: the control".  With `stored` done and `fail` empty: "an error: failed".
  * 2026-12-12: after the change, in Chrome: `web-test --browser chrome separator::` 37 passed.
* [x] Step 3: the open takes the core.
  * 2026-12-12: the new test is `the_open_of_a_growing_song_takes_the_controls_of_its_core` (`app/src/listen/web/tests/growing.rs`).  It failed first in Chrome with "the core's params".  Then `Growing` was the core, and `load_song_with` still made its own `SharedParams`.
  * 2026-12-12: `StemGrowth::of` of step 1 left.  `growing_params` is the function with a `cfg` for each target.
* [x] Step 4: the docs.
  * 2026-12-12: the module doc of `growing.rs` changed in step 1.  The sink in `docs/ARCHITECTURE.md` ("The waveforms of the stems while a separation runs") changed in step 2.  "A growing song" and the comments changed in step 3.
* [x] Step 5: the checks, with `web-test` in Chrome and in Safari.  Each ran on 2026-12-12, on the M2 Pro, at `726035c`.
  * `cargo run -p xtask -- check --tier push`: 12 lines passed.  It skipped the GPU test line and the perf gate, since the paths change no code of theirs.
  * `cargo test -p app`: 365 passed, 0 failed, 1 ignored.
  * `cargo run -p xtask -- web-test --browser chrome` (Chrome 158): each of the 6 crates passed.  673 tests passed, 0 failed, 0 ignored: 428 in the lib of `app`, with each new test of steps 1 to 3.
  * `cargo run -p xtask -- web-test --browser safari` (Safari 27.2, the screen unlocked): each of the 6 crates passed.  673 tests passed, 0 failed, 0 ignored.  The runner counts a test that skips as passed, and prints no skip line (TD-96).  So the count of skips in Safari is not known.
  * `cargo run -p xtask -- e2e capture-separate --browser chrome --weights third_party/models/bs_roformer_sw.f16.safetensors`: passed, on the Apple GPU (fallback adapter no).
  * `cargo run -p xtask -- e2e capture-play --browser chrome --weights third_party/models/bs_roformer_sw.f16.safetensors`: passed.  Each of its 25 playback lines has no underrun, no held frame and no failed lane.
  * The acceptance commands:
    * `git diff be8e31d -- app xtask | grep -E '^-[^-].*assert'` finds nothing.
    * `git diff be8e31d --stat -- protocol worker decoder writer xtask/e2e` is empty.
    * `grep -nE "Sink::Link|growing::Link" app/src/separator.rs` finds nothing.  The test module imports `Link` in a group.
    * `grep -nE "^\s+(pub )?(params|growth|failed|stems|limit):" app/src/listen/growing.rs` finds only fields of `StemGrowth`, and lines of functions.  `struct Link` has none.
* [x] The review rounds.  Done 2026-12-12, in 3 rounds.  The log is `docs/reviews/play-while-stemming-files-m1.md`.
  * 2026-12-12, round 1 at `59cc06a`: 13 findings.  2 confirmed should-fix (1-1 `Deref`, 1-2 the count in D2), 10 nits, and 1 missed mutant, refuted (wasm32-only code).  Mutants: full, tested 8, caught 5, missed 1, unviable 2.
  * 2026-12-12, the fixes of round 1, by the implementer:
    * 1-1: `impl Deref for Link` left.  `Link` has the public field `core`.  The receiver text changed from `link` to `link.core` in 32 places of the tests and 7 of `app/src/lib.rs`.  2 calls of a test helper give `&link.core`.  No expected value and no message changed.  `git diff 59cc06a -- app | grep -cE '^-[^-].*assert'` gives 25: lines with the new receiver, lines that `rustfmt` wrapped, and lines of M1's own tests with the new name of the helper.
    * 1-3: `stem_names` of `tests/growing.rs` is `pub(super)`, and `stem_growth.rs` uses it.  `growing::stem_columns` (`#[cfg(test)]`) replaces `columns` of `stem_growth.rs` and `growth_columns` of `app/src/separator.rs`.
    * 1-8, 1-9, 1-10, 1-12 and 1-7: the texts of `growing.rs`, `listen.rs`, `lib.rs` and `docs/ARCHITECTURE.md`.
    * The checks after the fixes: `check --tier commit` 12 lines passed; the wasm32 clippy line and `docs-check` passed; `cargo test -p app` 365 passed, 0 failed, 1 ignored; `web-test --browser chrome` 673 passed, 0 failed, 0 ignored.
  * 2026-12-12, round 2 at `2a45751`: 6 findings.  1 confirmed should-fix (2-1, a comment of `app/tests/listen.rs` that named `Link::stem_wave`) and 5 nits, each one fixed.  Mutants: full, tested 2, caught 1, missed 0, unviable 1.
  * 2026-12-12, after the fixes of round 2, at `a9090b0`, on the M2 Pro: `web-test` in Safari 673 passed, 0 failed; `web-test` in Chrome with the filters `stem_growth` (7 passed) and `growing` (67 passed); `e2e capture-separate` and `e2e capture-play` in Chrome with the local model passed.  `e2e capture-input` in Chrome passed at `59cc06a`.
  * 2026-12-12, round 3 at `a9090b0`: 1 finding, a nit on the order of these lists, fixed.  No blocker and no should-fix.  Two reviewers proved that no path raises the ready count after a failure.  Mutants: none, no mutants in the diff.  Round 3 meets the stop rule of decision 0024.

## Surprises and discoveries

* 2026-12-12: at `be8e31d`, a `Link` cannot exist before its song shows, since `load_song_with` makes the `SharedParams`.  Decision 2 of the parent needs the other order, so D4 moves the making of the `SharedParams` and the `Growth` into the core.

* 2026-12-12: `Link::trim` cannot set the limit after its log line, as D2 says.  The line gives the frames that the original lane draws to, and `Link::original_wave` reads them from the limit.  So `Link::trim` calls `limit_ready` first, then logs the line, as the code of before did.
* 2026-12-12: step 1 cannot make `Link` hold a core of `StemGrowth::new` while `load_song_with` still makes the `SharedParams` (step 3).  So step 1 adds `StemGrowth::of(params, growth)`, which `StemGrowth::new` calls.  `begin_capture_separation` and no other caller uses it.  It leaves in step 3.

* 2026-12-12: `Rc::clone(&link)` does not compile where the type `Rc<dyn JobSink>` is expected, since the expected type sets the type of `Rc::clone`.  So each caller of `separate_capture` writes the cast: `Rc::clone(&link) as Rc<dyn JobSink>`.  The tests of `app/src/separator.rs` have the helper `sink_of` for it.
* 2026-12-12: the test helper `link_columns` of `app/src/separator.rs` now takes a core, so its name is `growth_columns`.  `Grown::start` of `app/src/playback_tests/growing.rs` calls the new `Grown::start_with`, which takes the `SharedParams` and the `Growth` of a core.  `stem_peaks` of `app/src/listen/web/tests/growing.rs` is `pub(super)`.  No assert changed.

## Decision log

* 2026-12-12, agent (the team leader): the core is `growing::StemGrowth`, and the sink is the trait `growing::JobSink` (D1, D3).  Reason: the parent lets the team name the type.  The name says the state, not a song (`engine::Song` and `Shown` are songs), and names no capture.
* 2026-12-12, agent (the team leader): the core makes its `SharedParams` and `Growth`, and `load_song_with` takes them (D4).  Reason: decision 2 of the parent; one path for a capture and a file.
* 2026-12-12, agent (the team leader): `Link` gives the core through `Deref` (D2).  Reason: no existing assert changes, with no pass-on function and no second field.  Review round 1 reversed it: see the line of the round below.
* 2026-12-12, agent (the team leader): the ready limit is a field of the core, which `Link::trim` sets (D1).  Reason: one clamp and one signature.  The parent's list of the core's parts does not name it; it is the cap of the ready count, which the list names.
* 2026-12-12, agent (the team leader): the plan review ran 1 round (a `Plan` agent): no blocker, 5 should-fix and 6 nits, each one fixed in this text.  The fixes:
  * `Link::stored` returns first after a failure, and `Link::done` does the capture part of a failure.
  * The three parts that M2 and M3 handle.
  * No runtime branch for a lane-count mismatch.
  * The name of the core, and the ready limit as a field.
  * The `cfg` function, and the acceptance commands.

* 2026-12-12, agent (the implementer): `Link::trim` sets the ready limit before its log line.  Reason: the line reads the limit, and M1 changes no log text ("Surprises and discoveries").
* 2026-12-12, agent (the implementer): step 1 has `StemGrowth::of(params, growth)` until step 3.  Reason: each step leaves the app green, and the open takes the core only in step 3.
* 2026-12-12, agent (the implementer): `limit_ready` takes `u64` frames and `ready_limit` gives `Option<u64>`, as the ready count is `u64`.  `Link::trim` and `Link::limit` keep their `usize`.
* 2026-12-12, agent (the team leader): after review round 1, `Link` has the public field `core` and no `Deref` (finding 1-1, from four reviewers, confirmed).  Reason: the DRY and clean rules of the parent, and the orchestrator asked the round to judge this point.  The cost: the tests that read the core through a link change their receiver text (`link.params` to `link.core.params`), with no change of an expected value.  This is the one exception to "no existing assert changes".
* 2026-12-12, agent (the team leader): the comment of `protocol/src/lib.rs` that names the two sinks stays for M3 (finding 1-9).  Reason: M1 changes no file of `protocol`, and no production code makes a core with no capture in M1.
* 2026-12-12, agent (the team leader): `StemGrowth::new` keeps its read of `?checkreads=1` (finding 1-5).  Reason: one place sets the flag (D1).  M3 can make it a parameter if it makes a core at more places.
* 2026-12-12, agent (the team leader): `limit_ready` has no guard on the failed flag (finding 2-6).  Reason: after a failure the ready count is 0, so the guard changed nothing, and no test could fail without it.

## Outcomes and retrospective

Written on 2026-12-12.

Achieved:

* `listen::growing::StemGrowth` is the core of each growing song.  It makes its `SharedParams` and its `Growth`.  It holds the stem overviews, the failed flag and the ready limit.  It needs no player and no shown song, so M3 can make it at the post of the job.
* `listen::growing::JobSink` is the one sink of the separator for the job of a growing song (`Sink::Growing`).  `Link` and `StemGrowth` implement it.
* `Link` holds one core in the public field `core`, and keeps only the parts of a capture.
* `load_song_with` takes the `SharedParams` and the `Growth` of the core.  A capture makes the core, then opens the song.
* No behaviour and no message changed.  No expected value of an existing assert changed.
* 11 new tests, each failed first on an assert, and one pin.
* The checks at `a9090b0`: `web-test` 673 passed in Chrome and in Safari; `e2e capture-separate`, `capture-play` and `capture-input` passed in Chrome.

Not achieved, and left for later milestones:

* The comment of `protocol/src/lib.rs` that names the two sinks stays for M3.
* M3 cancels the automatic start of a file's core, and gives a file its status text at the open.  M2 gives `listen::allowed` the case of a file.
* `load_song_with` checks the lane count of the core with a `debug_assert_eq!` only.  M3 adds the second caller, and must make the core with the lane count of its song.
* The ready count has one owner, the core.  M3 must add no other call of `params.set_ready`.

The review: 3 rounds, 14 agents, 868,826 tokens, 13.3 wall minutes, 0 interventions.  Round 1 had 2 confirmed should-fix.  Rounds 2 and 3 had no significant finding.  No debt.

To do differently:

* The plan chose `Deref` to keep the text of each assert.  Four reviewers then found that it was not the clean form, and round 1 reversed it.  A rule such as "no assert changes" must say what it protects: the expected values.  Then the plan can choose the clean form at the start.
* The plan gave a count ("about 33 places") that nobody measured.  Measure a number before it becomes the reason for a design.

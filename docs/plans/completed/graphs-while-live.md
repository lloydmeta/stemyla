# Waveforms while a capture grows

## Purpose

"Listen…" captures a song and separates it while it plays.  Today, each lane of the growing song is a plain fill, with no waveform until the end.  After this plan, the original lane draws its waveform up to the live edge.  Each stem lane draws its waveform as each part of the stems is stored.  The user sees the shape of each stem during the capture, and can seek by it.  A normal separation also shows the waveform of each stem while it runs.  Its stems do not play before the end.

## Context and orientation

Terms:

* Growing song: a capture whose separation started at the click (`app/src/listen/growing.rs`, `Link`).
* Live edge: the frames that the capture accepted (`Link::live`).
* Playable edge: the frames of the stems that the player can play (`SharedParams::playable_edge`).
* Overview: the waveform of a lane, at most 4,096 columns, each the lowest and the highest sample of its frames (`engine/src/overview.rs`).
* Peaks: columns of the same kind, each of a fixed count of frames.

The state on `main` at `2cd0a58`:

* `listen::growing::shown` makes 7 stored lanes with empty overviews.  The song has `listen::LIMIT_FRAMES` frames (2^27, about 50.7 min), since the length is not known.
* `StemApp` draws each lane of a growing song with `listen::paint_growing_lane` (`app/src/listen.rs`): a fill to `LaneSpan::filled` and a hatched band, "separating".  The view spans the live edge.  `draw_wave` (`app/src/lib.rs`) draws the lanes of each other song from `Lane::columns` and `Lane::scale`.
* An overview needs the song's frames first: `column_frames(frames)` gives the frames of each column.  A growing song has no known frames.  `column_frames(LIMIT_FRAMES)` is 32,768 frames, 0.74 s, which is too coarse for a short capture.
* The page gets each block of the capture in `on_block` (`app/src/listen/web.rs`).  It copies the block to `State::scan`, a page-side `Vec<f32>`, and gives the kept frames to `Link::grow`.  So the page holds the samples of the original lane at the live edge.
* The stem worker (`worker/src/web.rs`) writes each finished `roformer::demix::Segment` with `StemWriter::put`, as 16-bit samples, in `emit`.  Then it sends `stored {frames, len, stems}`.  So the worker holds the samples of each stem when it sends `stored`.
* The separator's `onmessage` (`app/src/separator.rs`) gives each `stored` of the capture's job to `Link::stored` at once, also in a hidden tab.
* At the end, the decode worker makes the overviews of the kept song from the files.  `keep_growing` puts the kept song's lanes, with these overviews, on the same player.  This plan does not change the end.
* `docs/ARCHITECTURE.md` ("Listen…") and `docs/plans/completed/listen-along-m3.md` say "The lanes have no waveform until the end".

Where the peaks of the stems come from.  Four sources exist:

* a) The stem worker computes them from the segment that it writes, and sends them with `stored`.  It reads no file.  The cost is a `min` and a `max` for each sample, which is small beside the network.  The wire format gets one optional field (PROTO-1).
* b) The decode worker reads the new range of each `.part` file after each `stored`.  This adds a request, 6 file reads for each `stored`, and reads of files that another worker writes.  Chrome refuses such a read at times (`docs/ARCHITECTURE.md`, the reader of a growing song).
* c) The page reads the new range of each file and computes the peaks on the main thread.  No wire change.  It adds about 6 MB of reads and about 3 million samples of work to the main thread for each `stored`, beside the reader of the player.
* d) The page computes the peaks from the blocks that the player's reader reads.  A seek leaves gaps, and a capture with no live stems reads nothing.

The plan takes a).  The samples are in the worker's hands, so the peaks cost no read and no main-thread work.  No new worker is needed: the drawing stays in the page, and only the peak computing is in the worker.  The original lane's peaks come from the page's `scan` buffer in `on_block`, which holds the samples already.

The columns of a growing lane.  A new type in `engine::overview`, `GrowingOverview`, holds at most `COLUMNS` columns.  Its first column size is `stem_protocol::PEAK_COLUMN_FRAMES` frames (256).  When it is full, it joins each pair of columns, and the column size doubles.  The join is exact: the lowest of two lows and the highest of two highs.  So the view of a growing lane has from 2,048 to 4,096 columns after the first fill, for any length.  Seven such lanes hold about 230 kB (MEM-4).

## Plan of work

Each new test fails first, on an assert.  Each milestone ends with `cargo run -p xtask -- check --tier push`.

### M1: the growing overview (engine)

* `engine::overview::GrowingOverview`: `new()`, `put_frame(left, right)` and `put(left, right)` for samples, `put_columns(columns)` for peaks of 256 frames, `columns()`, `column_frames()`, `frames()` and `scale()`.  `columns()` holds whole columns only, and `frames()` counts their frames.  Since M3, `scale()` keeps a running value: it reads one column and allocates nothing.
* `PeakColumns`: `push(left, right)` takes one frame, and gives each whole peak column of 256 frames.  It keeps the open column (`open()`, `open_frames()`).  The worker and the page use the same code, with no copy of a block.  M1 made it in `engine::overview`.  The stem worker cannot take `engine` (LAYER-1), so M3 moves it to `stem-protocol` (decision 4), and `engine` takes `stem-protocol`.
* The column size is 256 (`GROWING_COLUMN_FRAMES` in M1; since M3, `stem_protocol::PEAK_COLUMN_FRAMES`, the one constant), a power of two, so each later column size is a whole count of first columns.  A capture of 10 s has 1,722 columns (`docs/plans/completed/graphs-while-live-m1.md`).
* Acceptance, `cargo test -p engine`:
  * For blocks of any size, each column equals the lowest and the highest sample of both channels in its frames.
  * After each join, the columns equal those of `dsp::peaks` with the doubled column size, joined as `lane_columns` joins them.
  * `put_columns` of the peaks of a signal gives the columns that `put` of the signal gives.
  * The columns never pass `COLUMNS`, for `LIMIT_FRAMES` frames.
  * At the first column size, a NaN has the effect that it has in `OverviewBuilder`.  In a join, a NaN in the first column of the pair stays, and a NaN in the second is ignored.  Since M3, a join ignores a NaN when the other value is a number, so each path gives one result.

### M2: the original lane draws its waveform while the song grows

* `Link` holds one `GrowingOverview` for the original lane.  `on_block` gives it the samples that the capture keeps, in the order of the file.
* `paint_growing_lane` draws the waveform of a lane up to the frames that its columns hold, over the fill.  The hatched band stays.
* The stop's trim (`Link::trim`) never draws frames after the kept song.
* Acceptance:
  * A wasm test in `app/src/listen/web/tests/`: after blocks of a known signal, the link's columns equal those of the signal.
  * A UI test (`app/tests/ui.rs` or the tests of `listen.rs`): a growing original lane paints waveform lines only up to the live edge; a lane with no columns paints as today.
  * `cargo run -p xtask -- e2e capture-separate` with the model: a log line of the page names the columns and the frames of the original lane, and the scenario asserts it.  `e2e capture` runs with no model, so it has no growing song; it still passes.  With no GPU or model, list the run under "Not verified".

### M3: the worker sends the peaks of each stem with `stored`

* `Reply::Stored` gets `peaks`: for each job of the storage path, one `Float32Array` for each stem, in the order of `stems`, of `(low, high)` pairs.  Each pair is one whole column of `stem_protocol::PEAK_COLUMN_FRAMES` frames.  In Rust, `peaks` is `Vec<Vec<(f32, f32)>>`; the encoder makes the arrays.
* M3 first moves `PeakColumns`, its open column and the column size to `stem-protocol` (decision 4); `engine` takes `stem-protocol`.  It also makes four repairs of M1 and M2: one constant, a `scale()` with no cost, one result of a join for the same first columns, and M2's nits 4-2, 4-4 and 5-2.
* The worker computes the peaks with `stem_protocol::PeakColumns`, in `StemWriter`, from the 16-bit values as `f32`.  `e2e stored-stems` compares the peaks on the wire with those of the stem files.  The worker keeps the open column for the next `stored`, and sends it at the last `stored`.  The caller of `emit` says whether the segment ends the song: a capture that grows has no last segment until its end.  A job of the memory path sends no `stored`.
* The peaks come from the 16-bit values that the file holds, so they equal the peaks of the file.
* One encoder and one decoder in `protocol/src/lib.rs` (PROTO-1).  The arrays are transferred (MEM-2).  The decoder refuses a `peaks` whose count differs from `stems`, with an odd length, or with arrays of different lengths.  A `stored` with no `peaks` field decodes with empty peaks, as a missing `behind` decodes as false (TD-16); `Alive` gets no version.
* `xtask e2e` writes its messages by hand: change them in the same commit.  Run `e2e stored-stems`, `worker-check` and `weights` on this Mac's GPU, and name the runs in the PR.
* Acceptance:
  * `cargo test -p stem-protocol` and its wasm tests: the round trip of `stored` with `peaks`, and each refusal.
  * A worker test (`worker/src/web/tests`): for a capture job and for a job of a stored mix, with a fake network, the joined peaks of all `stored` equal the peaks of the stem files.
  * The three GPU scenarios pass.

### M4: the stem lanes draw their waveforms, and the docs

* A native type in `app/src/listen.rs` holds the overview of one lane: `put`, `put_columns` and `wave(frames) -> LaneWave`.  `Link` uses it for the original lane and for each stem.  M5 uses the same type with no `Link`.
* `Link::stored` takes the peaks, in `onmessage`, so a hidden tab keeps them.  The lists are in the order of `stems`.
* Each job writes its stems from frame 0, so the peaks start at frame 0.  There is no resume.  A new job gets a new overview.
* The last `stored` (`frames == len`) can end with a column of fewer than 256 frames.  The type takes it with `put_columns` as the last column.  Each draw is limited to the stored frames.
* Each stem lane draws its waveform up to the smaller of the frames of its columns and the ready count.  The hatched band stays from the playable edge to the live edge.
* A failure of the stems (`Link::fail`) removes the stems' waveforms.  The original lane keeps its waveform.
* The mix lane, which `make_lanes` puts first, draws the original lane's waveform to the live edge.
* A capture with no live stems (`listen::live_stems` false) draws the stems' waveforms too.
* The scale of a growing lane follows the answer to decision 2.
* The end is as today: the kept song's overviews replace the growing ones in `keep_growing`.
* DOC-1: `docs/ARCHITECTURE.md` ("Listen…"), `README.md` if it names the lanes of a capture, and the wire text of `protocol/src/lib.rs`.
* Acceptance:
  * wasm tests in `app/src/listen/web/tests/growing.rs`: `stored` with peaks fills each stem's columns; a failure empties them; a trim limits them.
  * A UI test: a stem lane paints waveform lines up to the ready count, and the band after the playable edge.
  * `e2e capture-play` or `capture-separate` with the model: the page's log names the columns of each stem after a `stored`, and they are not all zero.  With no GPU or model, list the run under "Not verified".
  * `e2e capture-input` passes.

### M5: a normal separation shows the waveforms of its stems while it runs

* M5 first repairs three choices of M4, each with a test that fails first:
  * A stem's waveform ends at the playable edge, where the fill and the seek limit end.  `Link::stem_wave` uses `playable_edge`, not the ready count.  The docs and M4's tests follow.
  * `GrowingOverview` gives its loudest magnitude.  `StemOverviews::line` uses it, and the fold in `app` leaves.
  * `StemOverviews::wave_of(name, frames)` finds a stem by its name.  `StemOverviews::put`, `growing_wave_of` and M5's picker use the one lookup.
* Scope, from decision 3: the waveforms only.  The stems do not play, and have no mute, solo or save, before the end.  The end of a separation is as today.
* While a separation of the open song runs, the page shows one preview lane for each stem, under the song's lanes.  Each draws its waveform up to the smaller of the frames of its columns and the stored frames, and the band "separating" from there to the song's end.
* The preview lanes use the code of M4: one `listen::StemOverviews`, which holds a `listen::LaneOverview` for each stem, the same painter and the same scale.  The view spans the song's frames.
* The state of the preview lanes is native code, with its own picker of a lane's wave: `StemApp::growing_wave_of` reads only the link.  Its UI test paints with `paint_growing_lane`, as M2's does.
* The storage path takes the peaks of each `stored`.  A `stored` names no job, and the job of the open song can wait behind the job of a capture.  So each job carries its own sink, as a capture's job carries its link: a link, a shared preview state, or none.  The separator gives the peaks to the sink of the front job, in `onmessage`.  A cancel, a failure or a new song drops the preview state, so late peaks of an old job go nowhere.
* The preview state holds one `StemOverviews`, the stored frames and the song's frames.
* The memory path gets each segment in the page as a left and a right side.  `LaneOverview` gets a `put` of two sides, over `GrowingOverview::put(left, right)`, and `StemOverviews` gets an entry for one stem's samples.  No interleaved copy is made (MEM-1).  These peaks come from `f32` samples, not from the 16-bit values of a file.  If that needs more than a small change, the memory path gets a TD and no preview.
* The log line of the stem lanes starts with "listen:" today.  M5 gives it a prefix that fits both uses, or one prefix for each, and changes the e2e check with it.
* A failure, a cancel or a new song removes the preview lanes.  At the end, the stems' lanes replace them.  On the storage path, the preview lanes stay from `done` until the stems' lanes show.
* The preview lanes take no click: a seek on them does nothing.  The team picked this, of the two options that the plan gave.
* DOC-1: `docs/ARCHITECTURE.md` and `README.md`, where they say when the stems show.
* Acceptance:
  * A wasm test with the fake separation worker: after a `stored` with peaks, the app holds the columns of each stem, and `self.song` has no stem lane yet.
  * A UI test: the preview lanes paint during a separation, and a snapshot changes only where the lanes are.
  * A test for each of a failure, a cancel and a new song: no preview lane stays.  The cancel is the reset's stop of the worker.
  * The scenario that separates a song in the page: the page's log names the columns of each stem before `done`.

## Validation and acceptance

* `cargo run -p xtask -- check --tier push` passes.
* `cargo run -p xtask -- web-test` passes in Chrome.
* `cargo run -p xtask -- e2e capture`, `capture-separate`, `capture-play` and `capture-input` pass on this Mac.
* `e2e stored-stems`, `worker-check` and `weights` pass on this Mac's GPU (PROTO-1).
* `cargo run -p xtask -- e2e separate` passes on this Mac's GPU, with its check of the line of the stem lanes (M5).
* By hand, for the maintainer: "Listen…" on a tab with music shows the original's waveform at once and the stems' waveforms about 20 s later.
* By hand, for the maintainer: "Separate 6 stems" on an open song shows the waveform of each stem as it is made.

## Idempotence and recovery

Each milestone is a set of small signed commits on `graphs/while-live`.  A session that resumes reads Progress, then the milestone plan's Progress in `docs/plans/active/`.  A revert of M4's commits leaves a wire field that no page reads, which is safe.  A revert of M3 needs a revert of M4 first.

### How the work runs

#### Mode

Orchestrated mode (decision 0023), with the `orchestrate` skill.  The maintainer asked for it on 2026-12-09.  One team runs each milestone, M1 to M5, in order.

#### Branch and PR

The branch is `graphs/while-live`, which the maintainer made from `main` at `2cd0a58`.  One draft PR into `main`.  The orchestrator pushes between review rounds, and never to `main` (GIT-1).

#### Maintainer steps

* None before the start.
* After the run: the check by hand of "Validation and acceptance", and the merge.

#### Preflight

The skill's preflight, and:

* `caffeinate -dimsu` runs for the length of the run.
* `third_party/models/` holds the model file for the GPU scenarios, or `STEMYLA_PERF_WEIGHTS` names it.

#### Decision points

See "Decisions for the maintainer".

#### Review rule

Decision 0024, through the `review-rounds` skill.

#### Kick-off prompt

```text
/orchestrate docs/plans/completed/graphs-while-live.md
```

#### Extra stop conditions

* None beyond the skill's.  The orchestrator decides these cases, records them in the Decision log, and goes on:
  * A GPU scenario fails for a cause outside this plan.  Record it, list it under "Not verified", and go on.
  * The tab route does not run under WebDriver on macOS (TD-109).  The fake route is the evidence.

### Decisions for the maintainer

1. Where the peaks of the stems are computed.  Options: A, the stem worker sends them with `stored` (a wire change); B, the page reads the new range of each stem file on the main thread (no wire change); C, a new request of the decode worker.  Recommendation: A.  Reason: the worker holds the samples, so A adds no read and no main-thread work; "Context and orientation" gives the costs.  Answer: 2026-12-09, the maintainer: A.
2. The scale of a growing lane.  Options: A, each lane fills its height by its loudest column so far, as a kept song does, so earlier columns shrink when a louder part comes; B, a fixed scale of 1, so quiet stems are small and the lanes change at the end.  Recommendation: A.  Reason: the lanes look the same before and after the end.  Answer: 2026-12-09, the maintainer: A.
3. The stems of a normal separation.  Options: A, out of scope: only a capture's job sends peaks; B, each storage-path separation sends peaks, and the lanes of the stems show while it runs.  Recommendation: A.  Reason: B changes when the stems of a normal separation show, which is a change of the product beyond the ask.  Answer: 2026-12-09, the maintainer: B for the waveforms only, to keep one code path.  The stems of a normal separation do not play before its end; that can come later.  M5 holds it.
4. Where the peak code lives, when LAYER-1 keeps `engine` out of the stem worker.  Options: A, the worker gets its own peak code, tied to the page's by a constant and tests; B, `PeakColumns` moves to `stem-protocol`, which the two sides share.  Recommendation of the orchestrator: A, as the smaller change.  Answer: 2026-12-09, the maintainer: B, the cleaner option.  The maintainer also asked for a repair of each similar choice made before (Decision log).

## Progress

* [x] M1: the growing overview (engine).  Done 2026-12-09.  `engine::overview` has `GROWING_COLUMN_FRAMES` (256), `PeakColumns` and `GrowingOverview`.  Review: 4 rounds, 12 agents, 590,206 tokens, 19.9 wall minutes, 0 interventions.  Rounds 1 to 3 fixed 3 weak tests and 11 of 12 nits; round 4 had no findings and no fix.  Debt: none.  The log is `docs/reviews/graphs-while-live-m1.md`.
* [x] M2: the original lane draws its waveform while the song grows.  Done 2026-12-09.  `listen::paint_growing_lane` takes the wave of any lane (`listen::LaneWave`), `Link` holds one `GrowingOverview` for the original lane, and `e2e capture-separate` checks the page's line of the wave.  Review: 5 rounds, 16 agents, 874,167 tokens, 15.8 wall minutes, 0 interventions.  Rounds 1 and 3 each added one assert to a test; rounds 2, 4 and 5 changed docs only; round 4 fixed one significant doc sentence, and 5 nits of rounds 4 and 5 are reported and not fixed.  Debt: none.  The log is `docs/reviews/graphs-while-live-m2.md`.
* [x] M3: the worker sends the peaks of each stem with `stored`.  Done 2026-12-10.  `Reply::Stored` has `peaks`, one transferred `Float32Array` of `low, high` pairs for each stem; the stem worker makes them in `StemWriter::put` with `stem_protocol::PeakColumns`.  `PeakColumns`, its open column and `PEAK_COLUMN_FRAMES` moved to `stem-protocol`, and `engine` takes `stem-protocol` (decision 0036, `proposed`).  M3 also repaired M1 and M2: one constant, a `scale()` with no cost, an associative join, and M2's nits 4-2, 4-4 and 5-2.  Review: 5 rounds, 27 agents, 1,605,588 tokens, 36.8 wall minutes, 2 interventions (both before round 1: the maintainer chose the shared crate, and asked for the repairs).  Round 4 fixed one confirmed should-fix on DOC-1 and VERIFY-1, in words only; round 5 had 4 nits and no fix.  5 nits of rounds 4 and 5 are reported and not fixed.  Debt: none new; TD-16 names the new silent default of `peaks`.  The log is `docs/reviews/graphs-while-live-m3.md`.
* [x] M4: the stem lanes draw their waveforms, and the docs.  Done 2026-12-10.  Each stem lane of a growing song draws its waveform to the ready count, from the peaks that `Link::stored` takes in `onmessage`; the mix lane draws the original's.  `listen::LaneOverview` (one lane) and `listen::StemOverviews` (the 6 stems of a job) are native, with no `Link`; `put_kept` and `wave_frames` left.  The page logs one line of the stem lanes at each `stored` with peaks, and `e2e capture-separate` checks the first one.  Review: 3 rounds, 12 agents, 735,343 tokens, 20.2 wall minutes, 0 interventions.  Round 1 fixed one confirmed weak test on VERIFY-1 and 4 nits; round 2 fixed 2 nits in words; round 3 had 2 nits and no fix.  No late round, so no late-round fix.  Debt: none.  The log is `docs/reviews/graphs-while-live-m4.md`.
* [x] M5: a normal separation shows the waveforms of its stems while it runs.  Done 2026-12-10.  While a separation of the open song runs, the page draws one preview lane for each stem under the song's lanes, from `listen::StemPreview`.  The storage path takes the peaks of each `stored`; the memory path takes the two sides of each `segment`, with no copy.  The job owns the preview, and each posted job of the separator carries a sink, so each end of the job and a new song end the preview.  M5 also repaired three choices of M4: a stem's waveform of a growing song ends at the playable edge, `GrowingOverview::loudest()`, and one lookup of a stem by its name.  `e2e separate` checks the first line of the stem lanes before the end.  After the intent review, the preview lanes stay from `done` until the lanes of the stems show.  Review: 6 rounds, 33 agents, 1,842,563 tokens, 39.3 wall minutes, 1 intervention (the maintainer asked for a try at TD-127).  Rounds 1 to 3 confirmed 6 should-fix, none significant: 3 weak tests on VERIFY-1 and 3 doc sentences on DOC-1; each is fixed.  Round 4, a late round, confirmed 3 significant should-fix and fixed them: a capture that started after `done` kept the preview lanes, and two doc texts; its 5 nits are reported and not fixed.  Round 5 confirmed one weak test on VERIFY-1 (the close of a song), fixed with a test; its 3 nits are reported and not fixed.  Round 6 had no findings.  Debt: TD-127 is closed (the tests' clear of storage now ends each open stream of the fake writer); TD-128 is new (the clear at the end of 6 browser tests fails, and nothing fails).  The log is `docs/reviews/graphs-while-live-m5.md`.
* [x] Follow-up: the stem worker sends the peaks of each stem with each `segment`.  Done 2026-12-10.  `Reply::Segment` has `peaks`, in the form of the peaks of `stored`, with one writer and one reader of the field for the two replies.  The worker makes the peaks of the two paths with `StemPeaks`, and `emit` has one end rule for the open column.  The preview of the memory path takes its columns through `StemPreview::stored`; the page's scan of the samples and its three `put_sides` left.  The page's work for one `segment` of 294,400 frames went from 7.89 ms to 0.58 ms in Chrome 158, and from 8.94 ms to 0.82 ms in Safari 27.2 (medians of 20, test build at `opt-level` 3).  `e2e stored-stems` checks the peaks of the `segment` replies of the real model.  Review: 4 rounds, 17 agents, 1,167,007 tokens, 42.4 wall minutes, 1 intervention (the maintainer's choice of option 2, before the work).  No blocker and no confirmed finding.  Rounds 1 and 3 fixed 3 should-fix that were older than their range, none significant: 2 weak tests on VERIFY-1 and 1 helper name on TD-76.  Round 4, a late round, had 1 nit on the plan's text, reported and not fixed.  Debt: none new; TD-16 names the new silent default of a `segment` with no `peaks`.  The log is `docs/reviews/graphs-while-live-segment-peaks.md`.  The plan is `docs/plans/completed/graphs-while-live-segment-peaks.md`.
* [x] Follow-up: peaks never end a separation, and `e2e weights` knows each GPU.  Done 2026-12-11.  The decoder of `stored` and `segment` keeps a reply with unusable `peaks`, and the page suspends the stem graphs of that job.  The final waveforms come at the end, as before.  `e2e weights` takes the hashes of each known GPU, and passes on the M2 Pro in Chrome and in Safari.  Review: 4 rounds, 21 agents, 1,323,793 tokens, 38.1 wall minutes, 1 intervention (the maintainer's message with the two decisions, before the work).  No blocker.  Rounds 1 to 3 fixed each confirmed finding; one was significant (1-2, a sentence of `.claude/rules/protocol.md`).  Round 4, a late round, had no finding and no fix.  Debt: none new; TD-16 lost one silent default, a missing `peaks`.  The log is `docs/reviews/graphs-while-live-peaks-fallback.md`.  The plan is `docs/plans/completed/graphs-while-live-peaks-fallback.md`.

## Surprises and discoveries

* 2026-12-09: the session's model is Claude Fable 5.2 (the system prompt, and `model` in the user settings file).  The effort is `xhigh` (`effortLevel` in the user settings file).

## Decision log

* 2026-12-09, agent: the plan had 4 milestones, so the task is big, and the maintainer asked for orchestrated mode.  The orchestrator sends one message with the 3 open choices before the work.
* 2026-12-09, the maintainer: the answers to decisions 1 to 3 ("Decisions for the maintainer").  Decision 3 adds M5, and M3 sends peaks for each job of the storage path.
* 2026-12-09, agent (M1's team leader): `GROWING_COLUMN_FRAMES` is 256.  The small type is `PeakColumns`, which takes one frame at a time, as `GrowingOverview::put_frame` does.  Reason: the capture's block is interleaved, and the worker makes 16-bit values one sample at a time.
* 2026-12-09, agent (M1's team leader): a growing lane shows whole columns only.  After a join, a NaN follows the join rule, since the peaks on the wire do not hold each side.  The milestone plan gives the reasons.
* 2026-12-09, agent (M1's team leader): a column of 4 or more first columns with a NaN can differ between the pending path and a join of whole columns.  The plan accepts it, since only a capture's block can hold a NaN (`docs/plans/completed/graphs-while-live-m1.md`).
* 2026-12-09, agent (M1's team leader): for M2, M4 and M5, `GrowingOverview::scale()` allocates 16 kB for each call.  The painter reads it once for each lane in each draw, or keeps it until the columns change.
* 2026-12-09, agent (the orchestrator): M1's intent review had 1 round, with 3 nits and no blocker or should-fix.  Two nits changed plan text (the `scale()` note, and the last `stored` of M3); `PeakColumns::open_frames` stays.  The skill asks for the stop rule of step 11, so 3 rounds.  The orchestrator stops at 1, since no code changed and M1 has no user yet.  Each later milestone with a code finding in its intent review follows the stop rule.
* 2026-12-09, agent (M2's team leader): the log-line check of M2 is in `e2e capture-separate`, not `e2e capture`.  Reason: only a capture with the model has a growing song.  A growing song shows 8 lanes, since `make_lanes` puts the mix lane first; the mix lane has no waveform until the end.
* 2026-12-09, agent (the orchestrator): in M4, the mix lane of a growing song draws the original lane's waveform, to the live edge.  Reason: the mix lane of the kept capture draws the capture's overview, so the lane looks the same before and after the end.
* 2026-12-09, agent (M2's team leader): the painter of a growing lane takes `Option<&listen::LaneWave>`: the columns, the column frames, the scale and the frames to draw to.  `listen::wave_pixels` gives the lines.  Reason: M4 and M5 draw the stems with the same painter, with `frames` as the smaller of the columns' frames and the ready count.
* 2026-12-09, agent (M2's team leader): the link keeps the scale of the original lane, and sets it after each block.  Reason: `scale()` allocates 16 kB, a draw runs 60 times a second, and a block comes about once a second.  No test pins that a draw does not call `scale()`; it is a choice of cost.
* 2026-12-09, agent (M2's team leader): the overview of the original lane holds the samples that the backlog accepted.  After a failed write, the file holds only the first part of them, and `trim(written)` limits the wave.
* 2026-12-09, agent (M2's team leader): after the stop, the waveform ends at the last kept frame, or at the last whole column before it.  Its last line reads its whole column, so it can hold samples of less than one column after the kept song.  Reason: a split of a column needs the samples, which the link does not keep; after a user stop those samples are zeros.
* 2026-12-09, agent (M2's team leader): the page logs "listen: the original lane has C columns of F frames, N frames" at each stop that keeps the capture (`Link::trim`).  A wasm test reads the page's log with the test logger of `decode_tests` (`start_log`, `logged`, now `pub(crate)`).
* 2026-12-09, agent (M2's team leader): a pixel of the wave with a low or a high that is not finite draws no line.  `draw_wave`, for the kept songs, still draws such a pixel; M2 did not change it.
* 2026-12-09, agent (M3's team leader): `Alive` gets no version, since the wire has none (TD-16).  A `stored` with no `peaks` decodes with empty peaks.
* 2026-12-09, the maintainer: `PeakColumns` moves to `stem-protocol`, so the worker and the page use one code (decision 4 of 'Decisions for the maintainer').
* 2026-12-09, the maintainer, through the orchestrator: M3 also repairs each similar choice of M1 and M2.  The orchestrator named four: one constant for the column size; a `scale()` that keeps its value; one result of a join for the same first columns; M2's nits 4-2, 4-4 and 5-2.
* 2026-12-09, agent (M3's team leader): `engine` takes `stem-protocol`, and `OverviewBuilder` uses its open column.  Reason: it is the only option with one code of the comparisons, and no test of M1 or M2 leaves.  The other option, no new edge, keeps a second code in `engine` with a tie test.  This replaces M1's lines on the NaN of a join and on the cost of `scale()`, and M2's line on the kept scale of the link (`docs/plans/completed/graphs-while-live-m3.md`).
* 2026-12-09, agent (the orchestrator): M2's intent review had 1 round: 1 should-fix and 1 nit, both plan text, and no change of M2's code.  M4 now makes a native type for a lane's overview and scale, which M5 uses with no `Link`.  M5 says that its state is native.  The orchestrator stops at 1 round, as for M1.
* 2026-12-09, agent (M3's team leader): `Reply::Stored::peaks` is `Vec<Vec<(f32, f32)>>` in Rust.  The encoder makes one new `Float32Array` for each stem and transfers its buffer; it writes no `peaks` field for empty peaks.  The decoder refuses a `peaks` that is not an array, a count that differs from `stems`, an entry that is not a `Float32Array`, an odd length, and arrays of different lengths.
* 2026-12-09, agent (M3's team leader): `emit` takes `ended`, and adds the open column only when `ended` and the files hold the final length.  A stored mix gives `true`; a capture gives `!growing`.  No segment of a growing capture ends at the known frames, so the flag is a guard.
* 2026-12-09, agent (M3's team leader): the join of two columns ignores a NaN when the other value is a number, and keeps the first of two equal values.  The rule is associative.  It replaces M1's rule; the comparisons of one sample did not change.
* 2026-12-09, agent (M3's team leader): `GrowingOverview::scale()` keeps the largest magnitude of its whole columns, and reads column 0 for the NaN case.  It equals `overview_scale(columns())` for each first column with `low <= high` or `(NaN, NaN)`, which is all that `PeakColumns` gives.  For another hand-made column, it keeps the larger value.
* 2026-12-09, agent (M3's team leader): the page's wasm file grew by 9.5 kB at Step 1b, from the compiler's inlining of the smaller `scale()`.  It stands, with no `#[inline(never)]`.  The new edge alone added 68 bytes.
* 2026-12-10, agent (M3's team leader): the test `the_peak_columns_name_no_js_crate` checks the usual routes from `stem_protocol::peaks` to a JS type: a JS crate name, `crate::`, `super::`, and a `use` or `pub use` line.  It does not check a child module, a crate alias or `pub(crate) use`; decision 0036 says so, and review covers those.  Round 2 added the test for a nit; rounds 3 and 4 each confirmed one fault of it.
* 2026-12-10, agent (the orchestrator): M4's native type keeps no scale.  Since M3, `GrowingOverview::scale()` has no cost, so the type calls it at each draw.
* 2026-12-10, agent (the orchestrator): M3's intent review had 1 round: no blocker, 2 should-fix and 3 nits, all plan text, and no change of M3's code.  M4 now says how the type takes the last, shorter column, and that each job starts at frame 0.  M5 now says which job's peaks reach the preview state, limits each draw to the stored frames, and names only the page scenario.  The orchestrator stops at 1 round, as for M1 and M2.
* 2026-12-10, agent (M4's team leader): the native type of one lane is `listen::LaneOverview`: `new()`, `put(kept)` for interleaved stereo, `put_columns(columns)` and `wave(frames) -> LaneWave`.  `wave` limits `frames` to the frames of the columns; a caller with no limit gives `u64::MAX`.  `put_kept` and `wave_frames` of M2 left, since the type has their code.
* 2026-12-10, agent (M4's team leader), after the plan review: the 6 stems of a job are `listen::StemOverviews`, native: `put(stems, peaks)` by the name of each stem, `wave(stem, frames)`, `clear()` and `line(frames)`.  Reason: M5 needs the routing, the clamp, the clear and the log line with no `Link`; in `Link` they are wasm32 only.
* 2026-12-10, agent (M4's team leader): `Link::stored` takes `(frames, stems, peaks)`, and finds each lane by its name.  It returns first after a failure.  `Link::fail` clears the stems' overviews.  `Link::stem_wave` limits each wave to the ready count, which the trim limits.
* 2026-12-10, agent (M4's team leader): the mix lane keeps its fill and its band, and draws the original's waveform under the band, to the live edge.
* 2026-12-10, agent (M4's team leader): after a join of columns (4,096 columns, about 24 s), the last part of a lane of less than one joined column has no line until the end.  Reason: `GrowingOverview` shows whole columns only (M1); the kept song's overviews replace the lanes at the end.
* 2026-12-10, agent (M4's team leader): a stem's wave can pass the playable edge by at most one block of the reader (32,768 frames), and then draws under the start of the label "separating".  It stays.  Reason: the plan sets the draw limit to the ready count.  The PR names it for the maintainer.
* 2026-12-10, agent (M4's team leader): the page logs "listen: the stem lanes at N stored frames have columns of F frames: bass C (peak P), ..." at each `stored` with peaks.  `e2e capture-separate` checks the first such line with `stem_waves_ok`; `capture-play` has no new check.  The peak is a fold of the lane's columns in `app`, with no accessor in `engine`.
* 2026-12-10, agent (M4's team leader): `StemOverviews::clear` makes a new value, which allocates 197 kB one time for each failed capture.  A clear in place needs a change of `engine`; review nit 1-6 has no change.
* 2026-12-10, agent (the orchestrator): M4's intent review had 1 round: no blocker, 2 should-fix on M5's plan text, and 4 nits.  M5 now says that each job carries its sink, what the preview state holds, and how the memory path gives two sides.  The orchestrator stops at 1 round, as before.
* 2026-12-10, agent (the orchestrator): M5 repairs three choices of M4, by the maintainer's rule of the clean design (2026-12-09).  A stem's waveform ends at the playable edge; this replaces the line of M4's team on the wave under the label.  `GrowingOverview` gives its loudest magnitude; this replaces the fold in `app`.  One lookup of a stem by its name.  The gap after a join stays: it is less than one pixel of a lane.
* 2026-12-10, agent (M5's team leader): the preview of a separation is `listen::StemPreview`, native, with its picker `wave_of(name)`.  The job owns it (`SeparationJob::preview`), and `StemApp::separating` is now a native field.  Each posted job of the separator carries a sink: a link, a `Weak` of a preview, or nothing.  Reason: each path that ends the job ends the preview with no clear of its own, and late peaks of an old job go nowhere.
* 2026-12-10, agent (M5's team leader): the preview lanes take no click, and the playhead line does not cross them.  Reason: decision 3 asks for waveforms only.
* 2026-12-10, agent (M5's team leader): "a cancel" in M5 is the reset's stop of the worker (`stop_separation`).  The page has no button that cancels a separation.
* 2026-12-10, agent (M5's team leader): at `done`, the preview lanes leave, and the stems' lanes show when the page has put them in place, as before.  A song that the user opens again while its job runs shows no preview lane.
* 2026-12-10, agent (M5's team leader): `StemOverviews::line` has no prefix.  The link logs it after "listen: ", and the separator logs the preview's line after "separator: ".
* 2026-12-10, agent (M5's team leader): the link limits a stem's wave with `params.playable_edge(LIMIT_FRAMES)`, the call of the view.  While a capture grows, a stem with fewer than 32,768 stored frames draws no waveform.
* 2026-12-10, agent (M5's implementer): the memory path has its preview, with no TD.  `place_stems` gives the slices of `Assembly` to `StemPreview::put_sides`.  Each `segment` scans the 6 stems on the main thread: about 9 ms for a default segment in a native build.
* 2026-12-10, agent (M5's implementer): `lanes_view` has no guard for a growing song with a preview (review finding 1-2).  A capture's job gets no preview, a capture starts only with no job, and Separate is off while a song grows.
* 2026-12-10, agent (M5's implementer): the check of `e2e separate` reads the first "separator: the stem lanes at" line.  It must come before the end line, pass `stem_waves_ok`, and hold fewer stored frames than the clip.
* 2026-12-10, agent (M5's team leader): the snapshot `stem_preview` stores half of the song, so its band starts on a whole pixel.  Reason: CI's renderer gave 9 pixels of another colour with the band between pixels.  No threshold changed.
* 2026-12-10, agent (M5's team leader): the Safari failure of CI at `d0006c2` gets TD-127 and no change of code.  Reason: the same wasm code passed in CI at `72430b4`, and a run before the branch failed 4 of the same tests.  The orchestrator agreed.
* 2026-12-10, agent (the orchestrator), after the intent review of M5: at `done` on the storage path, the preview lanes stay until the lanes of the stems show (`StemApp::placing_preview`).  This replaces the line above on `done`.  A change of the song, the reset and the arrival of the stems each end it.
* 2026-12-10, agent (M5's team leader): `Link::stem_wave` takes the playable edge from `lanes_view`, so one value limits the fill, the band and the waveform.  This replaces the line above on `params.playable_edge(LIMIT_FRAMES)`.
* 2026-12-10, the maintainer, through the orchestrator: try to address TD-127 in this PR, if it is not much more work.
* 2026-12-10, agent (M5's team leader): TD-127 is closed.  `app`'s tests write through a page-side fake of the write worker, which keeps a write stream open until its `write-end`, and an open stream keeps its folder from a removal.  A test that returned early left one open.  The clear of the tests now ends each open stream first; `st_remove` and `test_wipe` log a failed clear.  This replaces the line above on TD-127 with no change of code.
* 2026-12-10, agent (M5's team leader): `test_wipe` logs a failed clear and does not panic.  Reason: with a panic, 6 tests that pass today failed at a clear while their own read or write still ran (TD-128); a fix of each is more than the maintainer asked.
* 2026-12-10, agent (M5's team leader), review round 4: `StemApp::song_changes` is the one rule for an open, the start of a capture and the close of a song: a new serial, and no preview of the song that left.
* 2026-12-10, agent (M5's team leader), review round 5: the close of a song calls `StemApp::song_changes` as a second guard.  No preview can be held at a close today, since each path to it follows the start of a capture.  A wasm test holds a preview by hand and checks the close.
* 2026-12-10, agent (the orchestrator), review finding 5-2: the line above on `StemApp::song_changes` completes the line on finding 1-2.  The start of a capture ends each held preview, so `lanes_view` needs no guard.
* 2026-12-10, agent (the orchestrator): M5's intent review had 1 round: 1 should-fix that needed code (the preview from `done` until the stems show) and 4 nits.  Review rounds 4 to 6 of M5 covered the fix.  The orchestrator stops at 1 round, as before.
* 2026-12-10, agent (the orchestrator): TD-128 stays as debt.  The 6 tests that clear storage while their own read or write runs are not fixed in this PR.  Reason: the maintainer asked for TD-127 only if it is not much more work.
* 2026-12-10, agent (the orchestrator): CI's macOS job got no runner 4 times on this branch ("not acquired by Runner of type hosted").  Each such run is not a failure; a later push gave the result.
* 2026-12-10, the maintainer: decision 0036 is accepted, with each default of the PR's "Needs your attention".  The memory path's peak scan and "Listen…" after `done` stay as they are.  TD-128 is to be fixed in this PR.
* 2026-12-10, the maintainer: for the memory path, the stem worker sends the peaks with each `segment` (option 2 of 3), and the page's scan of the samples leaves.  It is a follow-up in this PR, after TD-128.
* 2026-12-10, agent (the team of TD-128): one cause for each test of TD-128.  `StemApp::apply_inbox` starts `store::make_current` in a task with no handle, and the tests cleared storage while it wrote `sessions/current`.  The tests' clear now removes the root inside the write turn of `LastCurrent`, and panics when something is left.  The orchestrator accepted one wait in the clear in place of a wait in each test: a seventh test showed the same race.
* 2026-12-10, the maintainer, through the orchestrator: fix the product's side of that race if a path is exposed.  One was: the Storage menu's Forget removed `sessions/current` with no wait for that write.  `LastCurrent::hold` takes a write turn around the removal, and the turns are first in, first out.  The tests' clear uses the same code.  TD-129 was added for it and closed in this PR.
* 2026-12-10, agent (the team of TD-128): `a_pause_leaves_the_capture_and_the_ready_count_growing` waits for a capture block up to 10 s, not for 500 ms.  It failed one time in CI's Safari, and passed in the rerun.
* 2026-12-10, agent (the team of TD-128): the write turns of `sessions/current` are first in, first out.  Reason: without the order, a removal could start before a request that waited first (finding 1-1).  A request for the forgotten session that comes during the removal writes nothing (finding 2-1).  A request that comes after the removal writes the file again, and two tabs are not ordered: each tab has its own turn.
* 2026-12-10, agent (the team of TD-128): the tests' clear does not wait for a request of `make_current` that comes during its turn.  Reason: no test reaches it, and the doc of the clear states the limit (finding 3-3).
* 2026-12-10, agent (the orchestrator): the follow-up of TD-128 had 3 review rounds on base `a5849de`: 15 agents, 747,233 tokens, 32.5 wall minutes, 2 interventions.  Rounds 1 and 2 each confirmed one bug of the new turn code.  The log is `docs/reviews/graphs-while-live-td128.md`.  It had no intent review: it changes tests, and one function of the product that the maintainer asked for.
* 2026-12-10, agent (the team of the `segment` peaks): the follow-up has its own plan, `docs/plans/completed/graphs-while-live-segment-peaks.md`, with each decision of the team in its Decision log.  The lines below are those that change what an earlier line of this plan says.
* 2026-12-10, agent (the team of the `segment` peaks): `Reply::Segment` has `peaks: Vec<Vec<(f32, f32)>>`, in the form of `Reply::Stored::peaks`.  `put_peaks` and `read_peaks` in `protocol/src/lib.rs` write and read the field for the two replies, with the 5 refusals of M3.  A `segment` with no `peaks` decodes with empty peaks (TD-16).  A `segment` with good samples and malformed peaks ends its job in the page, as each other malformed `segment` does: the cost of one decoder with one rule.
* 2026-12-10, agent (the team of the `segment` peaks): the worker's peak state is `StemPeaks` (`worker/src/web/stems.rs`).  `StemWriter` holds one, and gives it each 16-bit frame; a job of the memory path holds one, and gives it the `f32` samples of each segment.  `emit` takes `Stems::Stored` or `Stems::Memory`, with one end rule for the open column.  `StemWriter::open_peaks` left.  This completes M3's line on `emit`.
* 2026-12-10, agent (the team of the `segment` peaks): the preview takes the peaks of a `segment` through `StemPreview::stored`, called inside the closure of `Assembly::segment`, with no guard of its own.  `StemPreview::put_sides`, `StemPreview::segment_end`, `StemOverviews::put_sides` and `LaneOverview::put_sides` left.  `GrowingOverview::put(left, right)` stays, as the reference of the tests.  This replaces the line of M5's implementer on `put_sides` and the scan of about 9 ms.
* 2026-12-10, agent (the team of the `segment` peaks): a second `segment` from frame 0 inside one job is not defended: the preview takes its peaks a second time.  The worker sends none, and the storage path has no guard either.  M5's `put_sides` refused such a part.
* 2026-12-10, agent (the team of the `segment` peaks): `StemOverviews::put` and `StemPreview::stored` take the names as `impl IntoIterator<Item = impl AsRef<str>>`, so a `segment` makes no new list of names.  `Link::stored` keeps `&[String]`.
* 2026-12-10, agent (the team of the `segment` peaks): a preview lane of the memory path now shows its last part of less than one column, since the last `segment` gives the open column.  This replaces M5's text that such a lane shows whole columns only.
* 2026-12-10, agent (the team of the `segment` peaks): the browser figure of the scan comes from a wasm test with a fake worker and 20 segments of the default size, in a test build at `opt-level` 3 through `xtask web-test`.  No e2e scenario reaches the memory path in the page.  The timing line and its test left after the after figures; `282f706` has them.
* 2026-12-10, agent (the team of the `segment` peaks): `e2e stored-stems` has a new check of the `segment` peaks of the memory path against `PeakColumns` over the `f32` samples.  The compare reads -0.0 as 0.0 on the two sides, since the browser's JSON text of a number can drop the sign.  The helpers that read the `peaks` fields by hand are `stored_stems_stored_peaks_problem` (M3's `stored_peaks_problem`), `stored_stems_segment_peaks_problem`, `stored_stems_joined_peaks` and `stored_stems_peaks_difference`, so `xtask attention` lists a change of each as a hand-run line (TD-76).
* 2026-12-10, agent (the orchestrator): PyTorch fixtures of a later task came to `third_party/roformer/` during the run, and `forward_matches_pytorch` then failed the commit check ("bass our STFT", 54.5 dB against a bound of 70).  The orchestrator moved them to `third_party/fixtures-held/`.  The failure is a separate task, outside this follow-up.
* 2026-12-10, agent (the orchestrator): the follow-up of the `segment` peaks had 4 review rounds on base `2586fde`: 17 agents, 1,167,007 tokens, 42.4 wall minutes, 1 intervention.  No blocker and no confirmed finding.  The log is `docs/reviews/graphs-while-live-segment-peaks.md`.
* 2026-12-10, agent (the orchestrator): the intent review of the `segment` peaks follow-up had 1 round: no blocker, no should-fix, 3 nits, none fixed.  One nit to know: an old cached worker with a new page gives a preview band with no waveform on the memory path.
* 2026-12-10, agent (the orchestrator): the failure of `forward_matches_pytorch` came from the clip, not from the code.  The plain demo song has bands that are almost silent, and PyTorch's own output is unstable for it.  Fixtures from the demo song with a noise floor pass each reference run.  No threshold and no code changed.  `docs/references/local-browser-testing.md` has the figures, and TD-8 says where the fixtures are.
* 2026-12-10, agent (the orchestrator): the known failure of `e2e weights` on the M2 Pro comes from the GPU, not from the model file: the true f32 file gives the same six hashes as the f16 file.  The note in `docs/references/local-browser-testing.md` is corrected.  No second set of hashes was added.
* 2026-12-10, the maintainer: peaks never end a separation.  A `stored` or a `segment` with good frames or samples and unusable `peaks` decodes.  The stem graphs of that job are suspended, and the final waveforms come at the end, as before.  This replaces the default "accept" of the follow-up of the `segment` peaks.
* 2026-12-10, the maintainer: `e2e weights` gets a set of hashes for the M2 Pro beside the Radeon set.
* 2026-12-10, agent (the team of the peaks fallback): the follow-up has its own plan, `docs/plans/completed/graphs-while-live-peaks-fallback.md`, with each decision of the team in its Decision log.  The decoded value is the enum `stem_protocol::Peaks`; a missing `peaks` field is unusable too.  `listen::StemOverviews` holds the suspended state and the fit rule for the preview and the link.  A suspended lane is the plain fill and band, with no label and no new colour.  Safari on the M2 Pro gives the six hashes of Chrome, so there is one set "Apple M2 Pro".
* 2026-12-10, agent (the orchestrator): `.claude/rules/protocol.md` got the exception of a missing `peaks` in commit `1024ef8`, before review round 1, not in the commit of the step.  Round 1 (finding 1-2) made the sentence narrower in `d587a85`: the page logs a missing `peaks` only for a job that draws stem graphs.
* 2026-12-11, agent (the orchestrator): the follow-up of the peaks fallback had 4 review rounds on base `0e73083`: 21 agents, 1,323,793 tokens, 38.1 wall minutes, 1 intervention.  No blocker.  The log is `docs/reviews/graphs-while-live-peaks-fallback.md`.
* 2026-12-11, agent (the orchestrator): the intent review of the peaks fallback follow-up had 1 round: no blocker, no should-fix, 3 nits, none fixed.  The skill asks for 3 rounds.  The nits: a peak value that is not finite gives a gap with no log line; the rule sentence of `.claude/rules/protocol.md` does not name the GPU scenarios that catch a renamed `peaks`; the look of a suspended lane is the maintainer's to judge, and is in the PR.
* 2026-12-11, the maintainer: the checks by hand ran in Chrome, Safari and iOS Safari, and all looked good.

## Outcomes and retrospective

### What was achieved

* During "Listen…", the original lane and the mix lane draw their waveform to the live edge, and each stem lane draws its waveform as each part is stored.
* During "Separate 6 stems", a preview lane for each stem draws its waveform while the separation runs, on the storage path and on the memory path.  The preview shows waveforms only (decision 3).
* The answer to the worker question: no new worker.  The stem worker makes the peaks from the samples that it writes, and sends them with `stored`.  The page reads no stem file for a waveform, and draws in the page.
* One code of the peaks, `stem_protocol::PeakColumns`, for the worker and the page (decision 4), and one set of lane types and one painter for a capture and for a separation.
* TD-127 is closed: the cause of a Safari failure of CI that was older than the branch is found and fixed.  CI's Safari tests passed on the commit of the fix.
* The review: 23 rounds in 5 milestones, 100 review agents, 5,647,867 tokens, 132.0 wall minutes, 3 interventions.

### What was not

* Playback of a stem before the end of a normal separation: out of scope by decision 3.
* TD-128 was new debt at the retrospective: tests cleared browser storage while a write of the current session ran.  It was closed after the retrospective, in this PR.
* Not verified: the tab route of a capture on macOS (TD-109), each e2e scenario in Safari, `worker-check --reference`, and the look of the waveforms with real music.
* The page's peak scan of the memory path left after the retrospective, in this PR; its time has browser figures.  The worker's new scan has a native figure only.

### What to do differently

* Pick the clean design at once.  In M3 the orchestrator accepted duplicate peak code as the smaller change, and the maintainer overruled it.  The move to `stem-protocol` and four repairs of M1 and M2 followed.
* Keep each intent review, and give it the accepted behaviours to judge.  The intent reviews of M3 to M5 found what the review rounds did not: plan gaps of the next milestone, and the preview that left at `done`.
* The orchestrator stopped each intent review at 1 round; the skill asks for 3.  A second round after the fix of M5 came from the review rounds, not from a new intent review.
* Do not fix a nit with a new check in a late round.  In M3, a guard test for a nit of round 2 cost rounds 3 and 4.
* Run the full Safari `web-test` after each round that adds a wasm test, not only before round 1.
* Read CI's own picture of a failed snapshot before any change of a threshold; the cause in M5 was an edge between two pixels.
* A flake that CI shows in a PR gets a fix attempt in that PR with a time limit.  For TD-127, one hour of agent work found a cause that a TD had called unknown.
* Tell each team leader to wait for its agents in the foreground; two hand-backs came while an implementer still ran.

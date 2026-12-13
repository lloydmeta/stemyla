# Play the stems of a file while it separates, M3: the job of an open song has the core

## Purpose

This is the milestone plan for M3 of `plans/completed/play-while-stemming-files.md` (the parent plan).  The parent's M3 section and its DRY rules stay the criteria.  This plan gives the design and the steps.

After M3, a separation of the open song on the storage path gives its `stored` replies to a core of M1 (`listen::growing::StemGrowth`).  The separator's `onmessage` sets the ready count of that core and takes its peaks, also in a hidden tab.  The preview lanes draw from that core.  M3 also makes each other thing that the open of M4 needs.  No live song opens in M3, so the user sees no change.  No message changes (PROTO-1), and no behaviour of a capture changes.

## Context and orientation

The state at the start, on 2026-12-12, at commit `9f0e7ee` on the branch `play-while-stemming-files`.  The parent plan's terms apply.  `plans/completed/play-while-stemming-files-m1.md` and `plans/completed/play-while-stemming-files-m2.md` tell what M1 and M2 give.

* `app/src/listen/growing.rs` and `app/src/playback.rs` compile for wasm32 only.  `app/src/listen.rs`, `app/src/store_meta.rs` and most of `app/src/lib.rs` also compile for the native target.
* `StemGrowth::new(lanes)` makes a core whose `Growth` has `Start::Armed` (`playback::Growth::new`).  `Link::new` calls `core.growth.cancel_start()` for a capture with no live stems.  That is a cancel after the fact.
* `StemApp::load_song_with` (`app/src/lib.rs`) sets the status of a growing song to `self.growing_source.growing_status()`, a capture's text.  After that text, it can add the note `PLAYS_SILENT`, and a text of the output: ", playing on" with the device, ", audio failed" or ", no audio device".  `report_save_queue` can then replace the whole status with the report of a save.  `growing_source` has one writer, `begin_capture_separation`, and that one reader.
* `StemApp::growing_row` and `StemApp::follow_growing` read only `capture_link()`.  `listen::GROWING_STATUS` is the text "Stems of the captured tab".
* `growing::capture_lane_paths(id)` gives the 6 `.part` paths (`store_meta::stem_part_paths`), then the capture file.  `listen::kept_lane_paths(names, paths, unmoved, capture)` gives the reader's paths after the move, with one last path, the capture file.  `store::keep_stored_now` (`app/src/store.rs`) makes that path with `stem_protocol::capture_path`, so the paused move assumes a capture.
* `StemApp::start_separation` starts a task that gets the free storage and `store::stored_mix_frames(id)`.  `separation_ready` posts on the storage path when the session has a usable mix of the song's frames, or the input is the mix file.  Else `write_mix_first` writes the mix, and `mix_written` posts.
* `post_separation` gives the job a preview (`StemApp::begin_stem_preview`, a `listen::StemPreview`), and calls `Separator::separate(mix, session, preview)`.  `SeparationJob::preview` owns the preview.  The separator's sink holds a `Weak`.  `StemApp::stem_preview` gives the preview of the job, or `placing_preview` after `done` on the storage path.  The lanes view draws 6 preview lanes from it.
* `SeparationJob`, `begin_stem_preview` and `stem_preview` compile for the native target, and `app/tests/ui.rs` uses them.  A `StemGrowth` does not exist there.
* The separator (`app/src/separator.rs`) has the private `Sink`: `None`, `Growing(Rc<dyn JobSink>)` and `Preview(Weak<..>)`.  `separate_capture` takes a growing sink.  The `Stored` arm of `onmessage` requests a repaint only for a preview.  `stored_at_done` makes an error of a `done` with fewer frames than the song.  `poll_separator` then drops the job, and its preview with it.
* `listen::separating_shown(source, mix, store)` makes the song of M2.  It calls `with_original_files`, which makes a new mix for a source of several lanes in memory.
* `store_meta::fits_read_ahead(formats)` is the fit check, over `ReadAhead::slot_counts`.  The song of M2 has at most 6 lanes of 16 bits and one f32 lane.  The buffer takes 21 f32 lanes (`engine::readahead::ReadAhead::slot_counts`), so the song of M2 fits with the constants of today.
* `playback::refuse_for_test` makes `Playback::start` give no reader in a test build, as for lanes that do not fit.
* The snapshot harness `separating_file_harness` of `app/tests/listen.rs` has a `match` on `growing_lane_span` that copies the choice of the painter of `StemApp::lanes_view`.
* The helper `separated_names` of the tests of `app/src/lib.rs` calls `with_original_files`, which `separating_shown` also calls.  So its 5 asserts compare one function with itself.
* `protocol/src/lib.rs` has one comment that says "A sink is the link of a growing song, or the preview of a separation of the open song".

## Plan of work

### How the team works

The team leader wrote this plan, has it reviewed, and runs the review rounds.  One implementer (a `general-purpose` subagent) does the steps and the review fixes.  It starts no other agent.  Before each commit it runs `cargo run -p xtask -- check --tier commit` (GIT-2).  It commits signed (`git commit -S`), with the attribution lines that the team leader gives.  It never pushes.

Each new test fails first, on an assert.  For a test of a function that does not exist yet, first add the function with a body that gives an empty or default value.  A pin is a test of a behaviour that M3 keeps: it passes before and after.  For each pin, change the code in the working tree to show that the pin can fail.  Record the failure text in Progress.  Then restore the file.

No expected value of an existing assert changes.  The text of an assert can change where a name, a receiver or a parameter changed.

The DRY rules of the parent plan apply ("Plan of work").  For M3:

* One paths function serves the reader of a capture and of a file.
* M3 adds no fit check, and no code has a fit guard (review findings 2-1 and 3-4).  A native test pins that the lanes fit.
* The post makes no song and no mix.
* No caller cancels the automatic start after the fact.
* No state has no user, unless the parent's M4 or M5 section names its user.
* A name that serves a capture and a file does not name a capture.  A part that only a capture uses says so.

A doc that a step makes wrong changes in that step's commit (DOC-1).  The implementer does not edit `CLAUDE.md`, `.claude/**` or the parent plan.  It gives each such change to the team leader as text.

No existing PNG of `app/tests/snapshots/`, no `threshold` and no `kittest.toml` changes.  If an existing snapshot fails, the implementer stops and reports.

Each new function that compiles for wasm32 only gets `#[cfg_attr(mutants, mutants::skip)]`, as `.cargo/mutants.toml` asks.

### The design

* D1, the three repairs of M2.
  * The painter.  Reason: the harness holds a copy of the choice between the painter of a growing lane and the painter of a kept lane, so a change of the view does not reach the snapshot.  One public function of `app` paints the waveform of one lane: with a span of `listen::growing_lane_span`, it calls `listen::paint_growing_lane`; else it calls `draw_wave`.  `StemApp::lanes_view` and the harness call it.  The spectrogram branch of the view stays in the view: the harness has no spectrogram.  The harness then has no `match` on `growing_lane_span`.  The snapshot `separating_file_half.png` stays as it is.
  * `separated_names`.  Reason: the helper calls the function under test, so its asserts prove nothing.  The helper leaves.  Each of its 5 asserts leaves, or becomes a literal name list where the test has none.
  * The two sources of the kind of growth.  Reason: the two values are two facts.  `StemApp::grows` says what makes the stems of the shown song.  `params.growing()` says whether the song still grows.  After `done` of a capture's job, the link still shows, and the song grows no more: no clamp applies.  So the simple fix is a comment in `lanes_view` that says so.  No code changes.
* D2, the automatic start.  `playback::Growth::new` and `StemGrowth::new` take the start state: `StemGrowth::new(lanes: usize, start: playback::Start)`.
  * A capture with live stems gives `Start::Armed`.  A capture with no live stems gives `Start::Cancelled`.  The core of a file gives `Start::Cancelled`.
  * `begin_capture_separation` knows `listen::live_stems(..)` before it makes the core.  `Link::new` no longer calls `cancel_start`.
  * One fact has one place: `Link::new` takes no `live_stems`.  It reads the fact from the start state of its core, when it is made.  So the core and the link cannot disagree.
  * The doc of `Start::Cancelled` says: no automatic start comes; a press of Play or Pause came first, or the song has none.  The doc of `StemGrowth::new` names no capture.
  * The press of Play in the transport keeps its `cancel_start`: it is the user's press, not a cancel after the fact.
  * The line "listen: the stems start" logs only at an automatic start, so it stays.
* D3, the status and the names of a capture.
  * `load_song_with` names no capture and reads no `growing_source`.  The caller of a growing song gives the head of the status with the core: the parameter `growing` holds the core and that text.  A song that does not grow gets `song_text`, as today.  The notes after the head stay as today (`PLAYS_SILENT`, the output, the report of a save).
  * `begin_capture_separation` gives `source.growing_status()`.  The open of M4 gives the text of a file.  So the parameter has a second user that the parent names.
  * This form differs from the words of the parent ("the caller sets its status after the open").  It keeps the parent's goal: `load_song_with` sets no status of a capture.  Reason: a text set after the open must find and keep each note, and it has a failure case when the report of a save replaced the status.  The team leader gives the orchestrator the change of the parent's sentence.
  * The field `StemApp::growing_source` leaves: it has no reader.
  * `growing_row` becomes `capture_row`, and `follow_growing` becomes `follow_capture`.  `listen::GROWING_STATUS` becomes `TAB_GROWING_STATUS`, beside `INPUT_GROWING_STATUS`.
  * `listen::GrowingRow` keeps its name in M3.  Reason: the parent's M4 says that the status row says when the player holds at the edge.  That row has the edge, the head and the play state.  So M4 gives it its second user, or a capture's name.
* D4, the paths of the reader.
  * `store_meta::growing_lane_paths(folder: &str, others: impl IntoIterator<Item = String>) -> Vec<String>`, for each target: `stem_part_paths(folder)`, then `others`.  `others` holds the path of each stored lane that is not a stem, in the order of the lanes.
  * `growing::capture_lane_paths` calls it with the capture file.
  * For a file, `others` is the path of each lane with a file after the stem lanes of `listen::separating_shown`: the stored "original", or nothing.  One function of `app/src/listen.rs`, for each target, gives the paths of the reader of the song of a file: it takes the session's folder and the `Shown` of `separating_shown`, and calls `growing_lane_paths` with those paths.  Its caller is the open of M4 ("The paths function of M3 gives the reader its lane files").  In M3, the tests call it.
  * `listen::kept_lane_paths(names, paths, unmoved, others)` takes the same list `others` in the place of `capture`.
  * The paused move takes that list from its caller.  `store::keep_stored_stems_paused` and the growing case of `store::keep_stored_now` get it as a parameter, and `keep_stored_now` no longer calls `stem_protocol::capture_path`.  `keep_growing_stems` gives the capture file.  The implementer picks the form: one more parameter, or one struct for the `Growth`, the cut and the list.
* D5, the lanes of the song of M2, with no song made.
  * One function of `app/src/listen.rs`, for each target, gives the lane count of the song of `separating_shown(source, mix, ..)` and the format of each of its stored lanes.  It makes no song, no mix and no overview.  The team names it; this plan calls it `separating_lanes`.  After review finding 3-4, it is `listen::separating_lane_count`, and gives only the lane count.  The older lines of this plan keep the first name.
  * One source: `with_original_files` and `separating_lanes` call one private function that chooses the "original" of a source.  It gives an enum that holds no samples: the index of a lane of the source, the mix of the lanes in memory, the mix file, or none.  `with_original_files` makes the mix only from the case of the mix in memory.  So the type proves that `separating_lanes` makes no mix.  After finding 3-4, the function gives no format, so the stem format has one user again, `growing_stem_lanes`.  `separating_shown` and the lane count cannot disagree on the "original".  A native test also ties the count to the song of `separating_shown`.
  * The mix file.  At the post of the storage path, the session has a usable mix of the song's frames, or the input is the mix file (`separation_ready`, `mix_written`).  So the page makes the `LaneFile` with `store_meta::mix_lane_file(folder, song.frames)`, with no async call.  The task of `start_separation` already gets the one fact that a frame cannot get: the frames of the usable mix.  `store::stored_mix_frames` and `store::mix_lane_now` accept the same mix: each asks `meta.usable_mix()` and a file of 8 bytes for each frame.
  * One private function of `StemApp` gives that optional `LaneFile` for the open song at the post.  It gives one only when the chooser takes the mix file: the source has no lane that is the "original", and its lanes are not all in memory.  When the input is the mix file, the source has one lane, which is the "original", so no usable mix is needed.  The implementer checks that claim in `input_is_the_mix_file`, and records it.  A test covers the function for each case.
  * M3 uses the function for the lane count of the core.  M4 uses it for the open.  The job holds no copy.  `store::mix_lane_now` stays at `done` for the stems of a song with no live song.  Such a song is being opened, or keeps its preview lanes.  M4 and M5 decide whether the end of a live song uses it.
  * The lane count of the core is the count at the post.  The shown song is an immutable `Rc<Shown>`, and classic drums cannot add a lane while a separation runs.  M4 asks `separating_lanes` again at the open, and opens no live song if the count differs from that of the core.
* D6, the choice of the sink.  Review finding 2-1 replaced the first text of D6, which had a fit check at the post.
  * Each job of the storage path gets a core as its sink.  The memory path gets a preview, as today.
  * The post has no fit check, and no branch to a preview on the storage path.  Reason: the lanes of the song of M2 always fit the read-ahead buffer ("Context and orientation").  So only a test hook reached that branch.
  * No code has a fit guard, also not the open of M4 (review finding 3-4).  A native test pins that the stored lanes of the song of `separating_shown` fit.
  * `StemApp::begin_job_sink`, which `post_separation` calls, makes the sink and the stem graphs of the job.  One condition there tells the storage path from the memory path.
  * `listen::separating_lane_count` gives the lane count of the core.  It gives no format: the formats had no reader in production (review finding 3-4).
* D7, the separator.
  * `Separator::separate(mix, session, sink)` takes the sink of the job: nothing, a preview or a growing sink.  `separator::Sink` becomes public, with a constructor for a preview that keeps the `Weak`.  `separate_capture` keeps its parameter, an optional growing sink.  Reason: a capture's job never has a preview, so its type allows none.
  * A job of the memory path never has a growing sink.  `separate` has a `debug_assert!` for it.
  * The `Stored` arm requests a repaint for a growing sink.  A preview takes no `stored`: it is the sink only of a job of the memory path (finding 3-1).  For a capture, this is one more repaint request at each `stored`.  It is the one exception to "no behaviour of a capture changes": the parent asks for it, and no text and no sound of a capture changes.
  * The core is the sink through its `JobSink` impl of M1.  It logs "separator: the stem lanes at", which `e2e separate` reads.  The line logs on after a change of the song; the parent accepts that.
  * No message changes.  The comment of `protocol/src/lib.rs` on the sinks says: a sink is the sink of a growing song's job, or the preview of a separation of the open song.
* D8, the job holds the core.
  * `SeparationJob::preview` and `StemApp::placing_preview` hold one value of a new enum for each target (the team names it; this plan calls it `StemGraphs`).  Its cases are a preview (`Rc<RefCell<StemPreview>>`) and, for wasm32 only, a core with the song's frames.
  * `StemGraphs` gives the lanes view what it draws: the song's frames, the span, and the wave of a stem.  For a core, the stored frames are `core.params.ready()`, not the playable edge.  The span is `lane_span(false, frames, ready)`.  The wave is `core.stem_wave(name, ready, ..)`.  The lanes view has one loop of preview lanes, with one call of `paint_growing_lane`.
  * `listen::StemPreview` stays for the memory path.  Reason: a core is for wasm32 only, and makes the controls and the reader state of a player.  A job of the memory path has no reader, and the native UI tests draw a preview.  The two share `listen::StemOverviews`, the one type that holds the columns.
  * `post_separation` makes the core with `StemGrowth::new(count, Start::Cancelled)`, where `count` is the lane count of `separating_lanes`.  It gives one `Rc` to the separator as the sink, and one to the job.
  * `StemApp::song_changes` drops the job's value and `placing_preview`, as today.  The sink holds the core to the end of the job.
  * `separation_stored` moves the job's value to `placing_preview` for the open song, as today.  After `done`, the ready count of the core is the song's frames, so each lane draws whole, with no band.
  * Each end of the job drops the job, and the page's hold of the core with it: an `error`, `unstored`, the stop of the worker and the reset.  The code of these paths does not change.
  * One private accessor of `StemApp` gives the core of the job that runs.  Its users are the tests of M3 and the open of M4 ("the playable edge of the job's core").
  * `growing::LiveSong` does not change.  M3 sets no `LiveSong::File`, and `song_changes` drops no live state: the parent's M4 does both.
  * The page adds no call of `SharedParams::set_ready`.  It calls no `stored`, `done`, `fail` or `limit_ready` of a core.
  * MEM-4: a core holds the controls of 7 lanes and 6 overviews, about 200 kB, as a preview does.  It makes no read-ahead buffer.

Each simpler form that this design does not take, with the proof:

* No `StemGraphs`, with one `StemPreview` that wraps a core.  It fails: `SeparationJob` and `StemPreview` compile for the native target, where no core exists, and the sink of a growing song must be an `Rc<dyn JobSink>` that outlives the page's hold.
* A core for the memory path too.  It fails by decision 3 of the parent: the memory path keeps its preview lanes, and a core is for wasm32 only.
* The call of `separating_shown` at the post for the formats.  It fails by the parent: it makes a mix of the song's length for a source of several lanes in memory.
* An overwrite of the status after the open of a capture.  It loses the note `PLAYS_SILENT` of a capture whose lanes get no reader, which the user sees today.  A replace of only the head after the open keeps the notes, but fails when the report of a save replaced the whole status.  So the head is a parameter (D3).

### Steps

Each step is one signed commit, or more.  Each leaves `cargo test -p app` and the wasm32 clippy line of `CLAUDE.md` green.  The wasm tests run with `cargo run -p xtask -- web-test --browser chrome <filter>` (`docs/references/local-browser-testing.md`).  The tests of the separation worker use the fake worker of `app/src/listen/web/tests/separate.rs` and `app/src/decode_tests.rs`.

1. The repairs (D1).
   * The painter: the snapshot test `separating_file_half` passes with no change of the PNG.  It is a pin.  To show that the harness now follows the view, give the new function the kept painter for each lane in the working tree.  The snapshot test then fails.
   * `separated_names` leaves.  `cargo test -p app` passes.
   * The comment in `lanes_view`.
2. The automatic start (D2).
   * A wasm test first, beside the tests of the automatic start (`app/src/playback_tests/growing.rs`, or `app/src/listen/web/tests/stem_growth.rs`): a core made with `Start::Cancelled` has `growth.start() == Start::Cancelled`.  Its reader holds the first block after a `stored`, and `playing` stays false.  It fails first with a `StemGrowth::new` that ignores the parameter.
   * A wasm pin first, through `begin_capture_separation`: a capture of a source with no live stems has a core that is `Start::Cancelled`, and its link gives `live_stems()` false.  A capture with live stems has `Start::Armed`.  Show that it fails with `Start::Armed` for each source in `begin_capture_separation`.
   * Then change each caller.
3. The status and the names (D3).
   * A wasm pin first: with `playback::refuse_for_test(true)`, the status after the click of a capture is the capture's text, then `PLAYS_SILENT`, as today.  Show that it fails with a head of `song_text` for each song.
   * Then the change of `load_song_with` and `begin_capture_separation`, and the renames.  The acceptance grep of the old names finds nothing.
4. The paths (D4).
   * Native tests of `store_meta::growing_lane_paths` first, for the folder `sessions/7`:
     * a capture: the 6 `.part` paths, then `stem_protocol::capture_path` of the folder;
     * a file with a stored "original", through the function of a file's song: the 6 `.part` paths, then the path of the "original" of `separating_shown`, for a source of one stored lane, and for a source of several stored lanes with a mix file;
     * a file with no stored lane after the stems, through the same function: the 6 `.part` paths, for a source of one lane in memory, and for a source of several stored lanes with no mix.
   * The tests of `kept_lane_paths` pass with the list in the place of the capture path, and get one case with an empty list.
   * Then the paused move takes the list.  The tests of `store::keep_stored_stems_paused` pass with no change of an expected value.
5. The lanes of the song of M2 (D5).  After review finding 3-4, the tests read the formats from the song of `separating_shown`, and the function gives only the count.  Native tests of `separating_lanes` first, with a literal count and literal formats, for each source of the tests of `separating_shown`: one lane in memory; one stored lane; several stored lanes with a mix file; several stored lanes with no mix; several lanes in memory.  A native test of the chooser asserts the case of the mix in memory for a source of several lanes in memory; the enum holds no samples.  Native tests of the function that gives the mix `LaneFile`, where it compiles.  The first text also asked for tests of the pure function of D6, which left (finding 2-1).
6. The separator (D7).
   * A wasm test of `app/src/separator.rs` first: a `stored` of a job with a growing sink requests a repaint.  It fails first on the count of repaints.
   * Then `separate` takes the sink, and each caller and test changes its argument.  The comment of `protocol/src/lib.rs` changes in this step.
7. The job holds the core (D6, D8).  Wasm tests first, with the fake worker, in a new file `app/src/listen/web/tests/separating_job.rs` or beside the tests of the preview:
   * A pin, before any change of this step: a `done` with fewer frames than the song ends the job.  After one frame, `preview_rects` is empty, and the status is the failure text of today.
   * A `stored` that comes with no egui frame sets the ready count of the job's core to its frames.  The test runs no frame between the post and the assert.
   * After a `stored` and one frame, `preview_rects` has 6 lanes.  The value that the lanes view draws gives the columns of the core for each stem.  Its span fills to the ready count, for a ready count that is not a block boundary.
   * The core of the job has `Start::Cancelled`.
   * Review finding 2-1 removed the test of a job whose lanes do not fit, with its branch.
   * A job of the memory path gets a preview, and the accessor gives no core.  A pin: show that it fails with a core for each job.
   * An open of another song drops the page's hold: no preview lane draws.  A late `stored` still sets the ready count of the core that the test holds.  The first part is a pin: show that it fails with a `song_changes` that keeps the job's value.
   * After `done` on the storage path, the preview lanes stay until the stems show, each to the song's end.  A pin: show that it fails when `separation_stored` drops the job's value.
   * For each of an `error` of `separate`, `unstored` and the stop of the worker, on a job with a core: after one frame, no preview lane draws, and the core that the test holds has `failed()`.  For the reset: no preview lane draws.  Name an existing test in the place of a new one where it covers the same end on the storage path.
8. The docs (DOC-1), in the step that makes them wrong, or here.
   * `docs/ARCHITECTURE.md`: "The waveforms of the stems while a separation runs" (the job holds a preview or a core; the sinks; the repaint), and "A growing song" (the start state of a core, the paths function).
   * The comment of `listen::separating_shown` that names "the M3 section" names the M4 section.
   * The module doc of `app/src/listen/growing.rs`, where it says who makes a core.
9. The checks.  Record each result in Progress.
   * `cargo run -p xtask -- check --tier push`.
   * `cargo run -p xtask -- web-test` in Chrome and in Safari.
   * `cargo run -p xtask -- e2e capture-separate`, `capture-play` and `separate` in Chrome, with `--weights third_party/models/bs_roformer_sw.f16.safetensors`.

### Acceptance

* `cargo test -p app` passes, with the new native tests of steps 4 and 5, and with no changed PNG.
* `cargo run -p xtask -- web-test` passes in Chrome and in Safari, with the wasm tests of steps 2, 3, 6 and 7.
* `e2e capture-separate`, `capture-play` and `separate` pass in Chrome on this Mac's GPU.
* Each new test failed first on an assert, or is a pin that was shown to fail.  Progress names the failure text of each.
* No message changes: `git diff 9f0e7ee --stat -- worker decoder writer xtask/e2e xtask/src/e2e` is empty, and `git diff 9f0e7ee -- protocol` shows only comment lines.
* No old name: `grep -rnE "growing_source|growing_row|follow_growing|\bGROWING_STATUS|separated_names" app docs/ARCHITECTURE.md | grep -v TAB_GROWING_STATUS | grep -v INPUT_GROWING_STATUS` finds nothing.
* No cancel after the fact: `grep -rn "cancel_start" app/src --include='*.rs' | grep -v test` finds only `playback.rs` and the press of Play in `lib.rs`.
* No capture in the move: `grep -n "capture_path" app/src/store.rs` finds no line between `async fn keep_stored_now` and the next `fn`; lines of other functions and of tests stay.
* No new call of `set_ready`: `git diff 9f0e7ee -- app/src | grep '^+' | grep set_ready` finds nothing outside test code and comments.
* `git diff 9f0e7ee --stat -- app/tests/snapshots engine` is empty.
* `cargo run -p xtask -- check --tier push` passes.

## Validation and acceptance

The commands of "Acceptance" above.  The review rounds follow decision 0024, through `/review-rounds 9f0e7ee <round> "<criteria>"`.  The criteria are the M3 section and the DRY rules of the parent plan, and this plan.

## Idempotence and recovery

Each step is a signed commit on `play-while-stemming-files`.  A session that resumes reads Progress below, then `git log 9f0e7ee..HEAD`.  M3 changes no message and no stored file.  A revert of its commits gives the tree of `9f0e7ee`.

## Progress

* [x] Step 1: the repairs.  Done 2026-12-12.
  * The painter: `app::paint_lane_wave` paints the waveform of one lane, for `StemApp::lanes_view` and for `separating_file_harness`.  `draw_wave` is private.
  * `separating_file_half`: pin, shown to fail.  With `draw_wave` for each lane in `paint_lane_wave`, it fails with "'separating_file_half' Image did not match snapshot. Diff: 201988".  The PNG did not change.
  * `separated_names` and its 5 asserts left.  `cargo test -p app` passes.
  * The comment on the two sources of the kind of growth is in `lanes_view`.
* [x] Step 2: the automatic start.  Done 2026-12-12.
  * `a_core_made_cancelled_does_not_start_by_itself` (`app/src/playback_tests/growing.rs`): failed first, with a `StemGrowth::new` that ignored `start`: "assertion `left == right` failed: when it is made", left `Armed`, right `Cancelled`.
  * `the_core_of_a_capture_is_armed_only_with_live_stems` (`app/src/listen/web/tests/input.rs`): pin, shown to fail.  It passed before the change.  With `Start::Armed` for each source in `begin_capture_separation`, it fails with "assertion `left == right` failed: an input, no setSinkId", left `(Armed, true)`, right `(Cancelled, false)`.
  * `playback::Growth::new` and `StemGrowth::new` take the start state.  `Link::new` takes no `live_stems` and calls no `cancel_start`.
  * After the change, each wasm test of `app` whose name holds an "a" passed in Chrome: 431 passed, 4 filtered out.
* [x] Step 3: the status and the names.  Done 2026-12-12.
  * `the_status_of_a_capture_with_no_reader_keeps_its_text_and_its_note` (`app/src/listen/web/tests/growing.rs`): pin, shown to fail.  It passed before the change.  The change is a head of `song_text` for each song in `load_song_with`.  The test then fails with "assertion `left == right` failed".  The values: left "7 stems, 3043.5 s at 44100 Hz.  Its stored lanes play silent: they do not fit the read-ahead buffer.", right "Stems of the captured tab.  Its stored lanes play silent: they do not fit the read-ahead buffer.".
  * `load_song_with` takes the head of the status with the core, in the struct `Growing`.  The field `growing_source` left.  The new names are `capture_row`, `follow_capture` and `TAB_GROWING_STATUS`.
  * After the change, each wasm test of `listen::` passed in Chrome: 145 passed.  The acceptance grep of the old names finds nothing.
* [x] Step 4: the paths.  Done 2026-12-12.
  * `the_reader_of_a_growing_capture_reads_the_parts_then_the_capture_file` (`app/src/store_meta.rs`): failed first, with a `growing_lane_paths` that gave no path: "assertion `left == right` failed", left `[]`, right the 6 `.part` paths, then "sessions/7/src/0.wav".
  * `the_reader_of_a_separating_file_reads_the_parts_then_the_stored_original` (`app/src/lib.rs`): failed first, with a `listen::separating_lane_paths` that gave no path.  The text is "assertion `left == right` failed: one stored lane".  Left is `[]`, and right is the 6 `.part` paths, then "sessions/7/decoded/0.f32".
  * `the_reader_of_a_separating_file_with_no_stored_original_reads_only_the_parts` (`app/src/lib.rs`): failed first, with the same body: "assertion `left == right` failed: one lane in memory", left `[]`, right the 6 `.part` paths.
  * `the_reader_takes_each_kept_stem_by_its_name` (`app/src/listen.rs`): the existing test, with the list in the place of the capture path, and one new assert with an empty list.  Pin, shown to fail, with a `kept_lane_paths` that also adds "s/src/0.wav".  The text is "assertion `left == right` failed".  Left is 6 `.wav` paths and two "s/src/0.wav".  Right is 6 `.wav` paths and one "s/src/0.wav".
  * The paused move takes the list: `store::PausedReader { growth, others, cut }`.  `the_paused_keep_gives_the_reader_each_stem_by_its_name` and `the_cut_writes_each_stem_header_whole_while_the_reader_pauses` passed in Chrome, with no change of an expected value.  Each wasm test of `tests::growing::` passed in Chrome.
* [x] Step 5: the lanes of the song of M2.  Done 2026-12-12.  Each test is in `app/src/lib.rs`, and each failed first with a function body that gave a default value.
  * `the_lanes_of_a_separating_song_have_their_count_and_their_formats`: "assertion `left == right` failed: one lane in memory", left `(0, [])`, right `(7, [Pcm16, Pcm16, Pcm16, Pcm16, Pcm16, Pcm16])`.
  * `the_chooser_of_the_original_names_the_mix_in_memory_and_holds_no_samples`: "assertion `left == right` failed", left 5 times "nothing", right `["lane 0", "lane 0", "the mix file sessions/7/mix.f32", "nothing", "a mix in memory"]`.
  * `the_mix_file_of_a_separating_song_is_made_only_for_several_stored_lanes`: "assertion `left == right` failed", left 5 times `None`, right `None`, `None`, 2 times the `LaneFile` of "sessions/7/mix.f32" with 4 frames, `None`.
  * `a_job_gets_a_core_only_on_the_storage_path_with_lanes_that_fit`: "one lane in memory", from `assert!(listen::job_gets_core(true, &formats))`, with a body that gave `false`.
  * `cargo test -p app --lib` passes: 296 tests.
  * The comment of `listen::separating_shown` names the M4 section (step 8).
* [x] Step 6: the separator.  Done 2026-12-12.
  * `a_stored_of_a_growing_sink_requests_a_repaint` (`app/src/separator.rs`): failed first, before the change of the `Stored` arm.  The text is "assertion `left == right` failed: a repaint for the stored of a growing sink", left 0, right 1.
  * `Separator::separate(mix, session, sink)` takes a `separator::Sink`.  `Sink::preview_of` makes the sink of a preview, with its `Weak`.  `Sink::stored` gives a `stored` to the sink, and the `Stored` arm requests a repaint when a sink took it.
  * Each wasm test of `separator::` passed in Chrome: 38 passed.  The comment of `protocol/src/lib.rs` changed, and no other line of `protocol/`.
* [x] Step 7: the job holds the core.  Done 2026-12-12.  The team leader held each browser run while the maintainer used the Mac, so the code came before the runs.  After the hold, each new test ran first with the first body of the accessor `job_core`, which gives no core, and failed on its assert.  Each pin ran with its change.  Each test is in `app/src/lib.rs` (`separation_tests`).  With the code of the commit, the 53 tests of `separation_tests` passed in Chrome.
  * New tests, failed first with a `job_core` that gave `None`:
    * `a_stored_with_no_frame_sets_the_ready_count_of_the_core_of_the_job`: "assertion `left == right` failed: a core of 7 lanes that never starts by itself", left `None`, right `Some((0, true, 7, Cancelled))`.  It also covers "the core of the job has `Start::Cancelled`".
    * `the_preview_lanes_draw_the_columns_of_the_core_to_the_ready_count`: "assertion `left == right` failed: the core has the columns", left `None`, right `Some` of the 2 columns of each of the 6 stems.
    * `a_new_song_drops_the_hold_of_the_core_and_a_late_stored_reaches_it`: "assertion `left == right` failed: the late stored reaches the core", left `None`, right `Some(1200)`.
    * `each_failure_of_the_job_fails_its_core_and_drops_it`: "assertion `left == right` failed: an error: the core failed", left `None`, right `Some(true)`.
  * Pins, each shown to fail:
    * `a_short_done_ends_the_job_and_its_preview_lanes`: with an error of `separate` that keeps the job in `poll_separator`, it fails with "the job ended" (`assert!(!job)`).  The pin passes on the code of before step 7.  Two reviewers of review round 1 each ran the test text of `23cb44b` in a worktree at `37ec7a5`.  `web-test --browser chrome a_short_done_ends` gave "1 passed; 0 failed".  The source of this line is the reviewers' runs of round 1.
    * `a_job_whose_lanes_do_not_fit_gets_a_preview_and_no_core`: with a post that does not read the test hook, it fails with "no core" (`assert!(!core)`).
    * `a_job_of_the_memory_path_gets_a_preview_and_no_core`: with a core for each job, it fails with "a growing sink only on the storage path".  That is the `debug_assert!` of `Separator::separate`, which guards the same fact, before the assert of the test.  The wire reviewer of review round 1 ran the mutation `job_gets_core(true, ..)` in `begin_job_sink`, with that `debug_assert!` made neutral.  The test then failed on its own assert, at `23cb44b`: "panicked at app/src/lib.rs:11304:9: no core".
    * `a_new_song_drops_the_hold_of_the_core_and_a_late_stored_reaches_it`, its first part.  The change is a `song_changes` that keeps the job's value.  The text is "assertion `left == right` failed: no preview lane after a new song".  Left is the columns and 6, and right is `(None, 0)`.
    * `the_preview_stays_from_done_until_the_stems_show`, an existing test that now runs with a core.  The change is a `separation_stored` that drops the job's value.  The text is "assertion `left == right` failed: the preview stays after done".  Left is `(None, 0)`, and right is the 345 columns of each stem and 6.
  * Existing tests stand in the place of new ones.  Each now runs with a core on the storage path.  They are `a_failed_separation_leaves_no_preview` (an error), `unstored_starts_a_new_preview_on_the_memory_path` (`unstored`) and `a_new_song_or_a_stop_after_done_leaves_no_preview`.  `a_stop_of_the_worker_leaves_no_preview` covers the reset and the stop of the worker.
* [x] Step 8: the docs.  Done 2026-12-12, in the commits of the steps that made them wrong.  `docs/ARCHITECTURE.md` has the stem graphs, the sinks, the repaint, the start state and the paths function.  The comment of `listen::separating_shown` names the M4 section.  The module doc of `app/src/listen/growing.rs` says who makes a core.  `cargo run -p xtask -- docs-check` passes.
* [x] Step 9: the checks.  Done 2026-12-12, on the M2 Pro, at `a8bbe85`.
  * `cargo run -p xtask -- check --tier push`: 12 passed.  It ran at `94ff1b9`; the commit after it changes only this plan.  `STEMYLA_PERF_WEIGHTS` was not set, so the perf gate did not run.
  * `cargo run -p xtask -- web-test --browser chrome`: each crate passed.  `app`: 444 passed.
  * `cargo run -p xtask -- web-test --browser safari`: each crate passed.  `app`: 444 passed.
  * `(cd app && trunk build --release)`: passed.
  * `e2e capture-separate`, `e2e capture-play` and `e2e separate` in Chrome, with `--weights third_party/models/bs_roformer_sw.f16.safetensors`: each passed.  The adapter is "apple metal-3, fallback adapter no".
  * The acceptance greps pass.  No message changes, and no old name stays.  No caller cancels after the fact, and `keep_stored_now` has no `capture_path`.  No call of `set_ready` is new, and `app/tests/snapshots` and `engine` did not change.
* [x] The review rounds.  Done 2026-12-12, in 5 rounds.  The log is `docs/reviews/play-while-stemming-files-m3.md`.
  * 2026-12-12, round 1 at `23cb44b`: 14 findings.  3 are confirmed should-fix (1-1, 1-3, 1-4), none significant.  1 should-fix is refuted (1-2).  8 are nits.  2 are missed mutants, refuted as code for wasm32 only.  Mutants: full, tested 50, caught 32, missed 2, unviable 16.
  * 1-1: `the_preview_lanes_draw_the_columns_of_the_core_to_the_ready_count` reads the wave of each stem through `StemGraphs::wave_of`, and asserts its frames.  It failed first with `core.params.playable_edge(u64::MAX)` in the place of `core.params.ready()` in `StemGraphs::wave_of`.  The text is "assertion `left == right` failed: each wave draws to the columns before the ready count".  Left is 6 times `Some(0)`, and right is 6 times `Some(512)`.  With the code restored, it passed in Chrome.
  * 1-2: refuted, no change.
  * 1-3: the line of `a_short_done_ends_the_job_and_its_preview_lanes` has the reviewers' runs at `37ec7a5`.
  * 1-4: `docs/ARCHITECTURE.md`, "Peaks never end a separation".  The page logs the line for a core or a preview, and the next job has new stem graphs.
  * 1-5: the doc of `StemGraphs::span` says how a preview and a core differ.
  * 1-6: this plan has 21 f32 lanes for the buffer and 22 for the tests, in each place.
  * 1-7: the line of `a_job_of_the_memory_path_gets_a_preview_and_no_core` has the wire reviewer's proof, and the test has one comment.
  * 1-8: the docs of `Sink::stored` and `StemOverviews::line` say which line `e2e separate` reads.
  * 1-9: each sentence of more than 25 words that the implementer wrote in `docs/ARCHITECTURE.md` and in this plan is split.  The findings file names no sentence, so the implementer took each one of its own.
  * 1-10: the module doc of `separating_file.rs` says "before M4".
  * 1-11: the two tests of `separating_lane_paths` take their sources from `separating_sources()`.  No expected value changed.  One input changed: the case "one stored lane" got a mix file.  Round 2 added the case with no mix file again (2-7).
  * 1-12: one comment at the `OriginalOf::MemoryMix` arm of `with_original_files`.
  * 1-13 and 1-14: the wasm32 body of `growing_parts` has `#[cfg_attr(mutants, mutants::skip)]`.  The native body stays in the mutants run.
  * 2026-12-12, round 2 at `f1825af`: 9 findings.  1 is a confirmed should-fix, significant (2-1, a conflict of two criteria).  8 are nits.  No mutant is missed.  Mutants: full, tested 3, caught 0, missed 0, unviable 3.
  * 2-1: the first fix kept the fit check and its preview branch as a guard.  The orchestrator then decided the other way: see the second fix of round 2, below.
  * 2-2: no change.  The test stays with the guard branch that it runs on, and two other tests cover the core.
  * 2-3: no change.  The tests of `app/src/playback_tests.rs` set and clear the same hook in the same form.  A guard for each use is its own change.
  * 2-4: in `lanes_view`, the painter's tuple has the name `lane_grows`, which shadows no name.
  * 2-5: the long sentences of D6, of the first line of Surprises and of the line of 1-4 are split.
  * 2-6: D6 names `StemApp::begin_job_sink` and `playback::refused_for_test`.
  * 2-7: `the_reader_of_a_separating_file_reads_the_parts_then_the_stored_original` has the case "one stored lane, no mix" again, which is the input of production.  Pin, shown to fail, with an `original_of` that takes a lane only with a mix file.  The text is "assertion `left == right` failed: one stored lane, no mix".  Left is the 6 `.part` paths.  Right is the 6 `.part` paths, then "sessions/7/decoded/0.f32".
  * 2-8: the quoted panic line names `23cb44b`.
  * 2-9: no change.  One form asks `separating_lanes` only for the storage path, and then gives `job_gets_core` an option or an empty list.  The function then gets a second sign of the storage path beside its parameter.  The other form changes what the pure function gives, and so the expected values of its native test.  The cost of today is a few small allocations for each post of the memory path.
  * 2026-12-12, the whole checks again at `c406bdb`, after the fixes of round 2.  `web-test --browser chrome` and `web-test --browser safari`: each crate passed, and `app` had 444 passed in each.  `(cd app && trunk build --release)` passed.  `e2e capture-separate`, `e2e capture-play` and `e2e separate` in Chrome, with the f16 model file: each passed.
  * 2026-12-12, the second fix of round 2, for finding 2-1, on `562b027`: no fit branch at the post.
    * Left: the `#[cfg(test)]` hook of `begin_job_sink`, the branch to a preview on the storage path, `listen::job_gets_core` and `playback::refused_for_test`.  `Playback::start` reads its hook as before M3.
    * Stayed: `listen::separating_lanes`, with its formats.  They need no `dead_code` attribute, and `the_lanes_of_a_separating_song_have_their_count_and_their_formats` reads them.
    * Tests removed: `a_job_whose_lanes_do_not_fit_gets_a_preview_and_no_core` and `a_job_gets_a_core_only_on_the_storage_path_with_lanes_that_fit`.  The helper `app_with_preview_lanes` left; `app_with_a_preview` has no flag.
    * Tests joined: `a_new_song_leaves_no_preview_and_the_old_job_goes_on` runs with a core, and has the asserts of `a_new_song_drops_the_hold_of_the_core_and_a_late_stored_reaches_it`, which left.  No expected value of an assert that stays changed.
    * The joined test, shown to fail two times.  With a `song_changes` that keeps the job's value: "assertion `left == right` failed: no preview after a new song".  Left is the columns and 6, and right is `(None, 0)`.  With a `job_core` that gives `None`: "assertion `left == right` failed: the late stored reaches the core", left `None`, right `Some(1200)`.
    * `a_job_of_the_memory_path_gets_a_preview_and_no_core` did not change.  With a core for each job in `begin_job_sink`, it fails with "a growing sink only on the storage path", the `debug_assert!` of `Separator::separate`.
    * With the code of the fix, the 51 tests of `separation_tests` passed in Chrome.
  * 2026-12-12, the whole checks again at `140f2ce`, after the second fix of round 2.  `web-test --browser chrome` and `web-test --browser safari`: each crate passed, and `app` had 442 passed in each.  `(cd app && trunk build --release)` passed.  `e2e capture-separate`, `e2e capture-play` and `e2e separate` in Chrome, with the f16 model file: each passed.
  * 2026-12-12, round 3 at `fb144fa`: 11 findings.  4 are confirmed should-fix: 3-1, 3-2, 3-3, and 3-4, which is significant and on the parent plan.  7 are nits.  No mutant is missed.  Mutants: full, tested 1, caught 1, missed 0.
  * 3-1: the Preview arm of `Sink::stored` left, with `Sink::stored`.  The `Stored` arm of `onmessage` gives the reply to a growing sink only.  `Sink::fits` states the pair for the `debug_assert!` of `separate` (Decision log).  The separator tests that posted a preview with a session:
    * `the_peaks_reach_only_the_sink_of_the_front_job`: moved.  The job with the preview is on the memory path, and a `segment` reaches it.  Mutation: the `Segment` arm gives the preview nothing.  The text is "assertion `left == right` failed: the preview has its peaks".  Left is 6 empty lists.  Right has the column `(-0.003, 0.0015)` for the bass.
    * `the_peaks_of_a_dropped_preview_go_nowhere`: moved to the memory path, with `segment` replies.  It took the asserts of `a_segment_of_a_dropped_preview_requests_no_repaint`, which left.  Mutation: the `Segment` arm requests a repaint for each `segment`.  The text is "assertion `left == right` failed: no repaint after the drop", left 1, right 0.
    * `a_stored_with_malformed_peaks_does_not_fail_its_separation`: moved to a core as the sink, on the storage path.  It pins that `done` gives the stems after a `stored` with malformed peaks.  Mutation: the `Stored` arm keeps the frames only with good peaks.  The text is "assertion `left == right` failed: no error at done".  Left is the error "the separation ended before any stems were stored", and right is `[]`.
    * `the_peaks_of_each_stored_reach_the_preview_of_the_job`: removed, covered by `the_peaks_of_each_segment_reach_the_preview_of_the_job` and `the_replies_of_a_job_reach_a_core_with_no_capture`.
    * `a_stored_with_no_peaks_sets_the_stored_frames_of_the_preview`: removed, covered by `a_segment_with_no_peaks_sets_the_stored_frames_of_the_preview`.
    * `a_stored_with_malformed_peaks_suspends_the_preview_of_its_job`: removed, covered by `a_segment_with_malformed_peaks_suspends_the_preview_of_its_job`.
    * `a_stored_gives_the_songs_frames_to_the_fit_rule_of_the_preview`: removed, covered by `a_stored_gives_the_songs_frames_to_the_fit_rule_of_the_link` and `a_segment_gives_the_songs_frames_to_the_fit_rule_of_the_preview`.
    * The 33 tests of `separator::` passed in Chrome.
  * 3-2: `docs/ARCHITECTURE.md` says that only a core takes a `stored`, and which sink gets the repaint and the log line on each path.
  * 3-3: the doc of `StemGraphs::Preview` names only the memory path.
  * 3-4: the parent plan, no change here.  One new native pin: `the_stored_lanes_of_a_separating_song_fit_the_read_ahead_buffer`.  Shown to fail with a `separating_lanes` that gives 22 f32 lanes: "one lane in memory", from its `assert!`.
  * 3-5: `unstored_starts_a_new_preview_on_the_memory_path` asserts that the new stem graphs are a preview, and that the job has no core.  Shown to fail with a core for the retry, and the `debug_assert!` of `separate` made neutral: "the new stem graphs are a preview".
  * 3-6: fixed by the second fix of round 3, below.  The field `SeparatingLanes::stored` left.
  * 3-7 and 3-8: step 5, D5 and D7 name no check of M3 and no pure function of D6.  The dated lines of the Decision log stay.
  * 3-9: `docs/ARCHITECTURE.md` has the sentence on the fit before the sentence on the memory path.
  * 3-10: the parent plan, no change here.
  * 3-11: the doc of `begin_job_sink` says when the storage path gives no sink.
  * 2026-12-12, the second fix of round 3, for findings 3-4 and 3-6, on `a1417ce`: the lane formats have a real reader.
    * `listen::separating_lanes` and the struct `SeparatingLanes` left.  `listen::separating_lane_count(source, mix)` gives a `usize`.  `GROWING_STEM_FORMAT` left: `growing_stem_lanes` names the format, as before step 5.
    * `the_stored_lanes_of_a_separating_song_fit_the_read_ahead_buffer` takes the formats from the song of `listen::separating_shown`.  Pin, shown to fail with a `growing_stem_lanes` that gives 22 f32 lanes: "one lane in memory", from its `assert!`.
    * `the_lanes_of_a_separating_song_have_their_count_and_their_formats` keeps its asserts of the count, with the same expected values.  Its asserts of the formats of `separating_lanes` left.  The same test already had them on the song of `separating_shown`, and that assert stays.  One new assert ties the count to the lane count of that song.
    * `the_mix_file_of_a_separating_song_is_made_only_for_several_stored_lanes` reads the format of the last lane from the song of `separating_shown`.
  * 2026-12-12, the whole checks again at `b91983a`, after the fixes of round 3.  `web-test --browser chrome` and `web-test --browser safari`: each crate passed, and `app` had 437 passed in each.  `(cd app && trunk build --release)` passed.  `e2e capture-separate`, `e2e capture-play` and `e2e separate` in Chrome, with the f16 model file: each passed.
  * 2026-12-12, round 4 at `65768bf`, a late round: 5 findings.  3 are confirmed should-fix, none significant.  4-3 is on VERIFY-1, and is fixed.  4-1 and 4-2 are on docs, reported and not fixed.  2 are nits, reported and not fixed.  Mutants: full, tested 7, caught 6, missed 0, unviable 1.
  * 4-3: the new wasm test `a_sink_fits_only_the_path_of_its_kind` (`app/src/separator.rs`) asserts the six pairs of a sink and a session.  It failed first with `Sink::Preview(_) => true` in `Sink::fits`.  The text is "assertion `left == right` failed: a preview", left `(true, true)`, right `(false, true)`.  With the code restored, it passed in Chrome.
  * 2026-12-12, round 5 at `c8b1739`, a late round: 1 finding, a nit, reported and not fixed (5-1).  The reviewer and the wire reviewer had no finding.  Mutants: none, since the diff has no mutant.  No fix commit.  Round 5 meets the stop rule of decision 0024.
  * 5-1: no test pins that `Separator::separate` calls `Sink::fits`; its one caller is a `debug_assert!`.  No path of M3 posts a sink that does not fit.  It is a note for M4.
  * The orchestrator put findings 4-1 and 4-2 in the parent plan as repairs of M4, so this PR fixes them.
  * The browser checks of `b91983a` stand: after it, only a test, plan text and this Progress changed.

## Surprises and discoveries

* 2026-12-12: with the constants of today, the lanes of the song of M2 always fit the read-ahead buffer.  The song has at most 6 lanes of 16 bits and one f32 lane, and the buffer takes 21 f32 lanes.  So no real song reaches the case "the lanes do not fit".  The first code had a test of that case through a hook.  Review finding 2-1 removed the case and its test.
* 2026-12-12: the task of `start_separation` already gets the frames of the usable mix.  At the post of the storage path the mix file is there, so `store_meta::mix_lane_file` makes the `LaneFile` with no async call (D5).
* 2026-12-12: `SeparationJob` and the preview compile for the native target, and a core does not.  So the job holds an enum of the two (D8).
* 2026-12-12 (the implementer): the read-ahead buffer takes 21 f32 lanes.  The first text of this plan said 20; review round 1 corrected each place.  21 lanes need 5,376 KiB a slot, and 6 slots of them fit 32 MiB.  22 lanes do not fit.  The test of `store_meta` has 20 f32 lanes and one 16-bit lane, which fit, and 21 with one, which do not.  So the tests of D6 use 22 f32 lanes.
* 2026-12-12 (the implementer): the claim of D5 on `input_is_the_mix_file` holds.  That function is true only when `original_index_of` finds a lane, and the file of that lane is the mix file.  The chooser then gives that lane, so `separating_mix_file` gives no file.  The source can have more lanes than one: a lane named "original", or one source beside derived lanes.  A test asserts the case of one lane.
* 2026-12-12 (the implementer): one existing assert cannot hold for a core.  `a_new_song_leaves_no_preview_and_the_old_job_goes_on` asserts that a late `stored` logs no line of the stem lanes.  A core logs its line on, which the parent accepts.  So that test now runs with a job whose lanes do not fit, which has a preview.  Its expected values stay, and it still covers the `Weak` of a preview.  A new test covers the core.
* 2026-12-12 (the implementer): after `unstored`, preview lanes draw again at once when the song fits the memory path: they are those of the new job.  So the test of the failures expects 6 preview lanes after `unstored`, and none after an error or a stop of the worker.
* 2026-12-12 (the implementer): after finding 2-1, `a_new_song_leaves_no_preview_and_the_old_job_goes_on` runs with a core again.  Its assert "late peaks go nowhere" left: it holds only for a preview.  Two tests of `app/src/separator.rs` cover a dropped preview.  The test took the asserts of `a_new_song_drops_the_hold_of_the_core_and_a_late_stored_reaches_it`, which left.

## Decision log

* 2026-12-12, agent (the team leader): `listen::StemPreview` stays, for the memory path (D8).  The first text also named a job whose lanes do not fit, which finding 2-1 removed.  Reason: a core is for wasm32 only and makes the state of a player; the two share `listen::StemOverviews`.
* 2026-12-12, agent (the team leader): the start state is a parameter of `StemGrowth::new` (D2).  Reason: each caller knows it before it makes the core, and a second constructor would be a copy with a small change.
* 2026-12-12, agent (the team leader): the caller of a growing song gives the head of the status to `load_song_with` with the core (D3).  The parent says "after the open".  Reason: a text set after the open loses `PLAYS_SILENT` and the text of the output, or must find them again; the parent's goal holds.
* 2026-12-12, agent (the team leader): the plan review ran 1 round (a `Plan` agent): no blocker, 7 should-fix and 8 nits, each one fixed in this text.  The fixes: the function of a file's reader paths (D4); the head of the status as a parameter (D3); the mix `LaneFile` only when the chooser takes it (D5); one place for the live stems (D2); the pure choice of a core or a preview, with a native test (D6); the pin through `begin_capture_separation` (step 2); the chooser enum as the proof of no mix (D5).
* 2026-12-12, agent (the team leader): `listen::GrowingRow` keeps its name (D3).  Reason: the parent's M4 gives the status row of a file, and decides its second user.
* 2026-12-12, agent (the team leader): the kind of growth keeps its two sources, with a comment (D1).  Reason: they are two facts, and they differ after `done` of a capture's job.
* 2026-12-12, agent (the team leader): the job holds no mix file (D5).  Reason: one function gives it from the session and the song's frames, for the check of M3 and the open of M4.
* Replaced by the orchestrator's line on finding 2-1, below.  2026-12-12, agent (the team leader): the case "the lanes do not fit" has a test through the hook of `playback::refuse_for_test` (D6).  Reason: no real song reaches it with the constants of today, and the parent asks for the test.
* 2026-12-12, agent (the implementer): the one painter is `app::paint_lane_wave(painter, rect, lane, color, growing)` (D1).  `growing` holds the view's frames, the span and the waveform of a lane that grows.  Reason: the caller asks `growing_lane_span` one time, and the lanes view needs the span for its spectrogram branch.  The function has no `mutants::skip`: it compiles for each target, and the snapshot covers it.
* 2026-12-12, agent (the implementer): each of the 5 asserts of `separated_names` leaves, and no literal list is new (D1).  Reason: each test already has its names: one literal list of 7, or `names()[6..]` with `assert_the_stems_grow`, which compares `names()[..6]` with `stem_protocol::STEMS`, or `names()` with `STEMS`.
* 2026-12-12, agent (the implementer): `Link::new` sets its `live_stems` to `core.growth.start() != Start::Cancelled` (D2).  Reason: the link keeps the fact of the time when it is made, since a later press of Play also gives `Start::Cancelled`.
* 2026-12-12, agent (the implementer): each test that made a core with no capture's choice gives `Start::Armed`, the state of before.  The helper of `separating_file.rs` gives `Start::Cancelled`, since its core is that of a file.
* 2026-12-12, agent (the implementer): the parameter `growing` of `load_song_with` is the private struct `Growing { core, status }` of `app/src/lib.rs` (D3).  Reason: two named fields say what each part is, and a native build keeps its empty type.  One function, `growing_parts`, gives the controls and the head of the status for each target.
* 2026-12-12, agent (the implementer): `listen::Source::growing_status` keeps its name (D3).  Reason: it is a method of the route of a capture, so its receiver names the capture.
* 2026-12-12, agent (the implementer): the function of a file's reader paths is `listen::separating_lane_paths(folder, song)` (D4).  It gives `growing_lane_paths` the path of each lane after the 6 stem lanes that has a file.
* 2026-12-12, agent (the implementer): the paused move takes one struct, `store::PausedReader { growth, others, cut }` (D4).  Reason: the three values are one fact, the reader of a growing song at the move, and a tuple of three has no names.  `keep_stored_now` takes it as its option.
* Replaced in part by the line on finding 3-4, below: `separating_lanes`, `SeparatingLanes` and `GROWING_STEM_FORMAT` left.  2026-12-12, agent (the implementer): the names of D5 and D6.  `OriginalOf` and `original_of` (`app/src/lib.rs`, private) are the chooser.  `listen::separating_lanes(source, mix)` gives a `listen::SeparatingLanes { count, stored }`.  `listen::separating_mix_file(source, folder)` gives the optional mix `LaneFile`, for each target, so native tests cover it.  `listen::job_gets_core(storage_path, formats)` is the pure choice, and gives a `bool`.  `GROWING_STEM_FORMAT` is the one place of the stem format.
* 2026-12-12, agent (the implementer): the case of the mix file of `OriginalOf` holds the file, the mix overview and the store.  Reason: `with_original_files` then takes each part from the chooser, with no second check.  They are no samples.
* 2026-12-12, agent (the implementer): the tests of D6 give 22 f32 lanes.  The first text of D6 said 21.  Reason: 21 f32 lanes fit the buffer (Surprises).
* 2026-12-12, agent (the implementer): the constructor of the sink of a preview is `Sink::preview_of(Option<&Rc<RefCell<StemPreview>>>)` (D7).  Reason: `begin_stem_preview` gives an option, and no preview gives `Sink::None`, at each of its callers.
* 2026-12-12, agent (the implementer): the private `Sink::stored` holds the code of a `stored` for each sink, and gives whether a sink took it (D7).  Reason: one `match` says which sinks take the reply, and the arm of `onmessage` has one repaint request.
* 2026-12-12, agent (the implementer): the enum is `listen::StemGraphs`, with the cases `Preview` and, for wasm32, `Core { core, frames }` (D8).  It gives `frames`, `span` and `wave_of(name, f)`.  The fields are `SeparationJob::graphs` and `StemApp::placing_graphs`, and the accessor is `StemApp::stem_graphs`.  Reason: a name that serves a preview and a core names no preview.  `preview_rects` and `begin_stem_preview` keep their names: the lanes are preview lanes, and that function makes a preview.
* 2026-12-12, agent (the implementer): `StemApp::begin_job_sink(song, to_storage)` makes the sink of the job and its stem graphs at the post (D6, D8).  `begin_stem_growth` makes the core, `separating_mix` gives the mix file, and `job_core` is the accessor.  `job_for_graphs` holds the part that `begin_stem_preview` and `begin_stem_growth` share.
* 2026-12-12, agent (the implementer): `job_core` has `expect(dead_code)` outside test builds, with the reason that the open of M4 reads it (D8).  Reason: the plan asks for the accessor in M3, and only tests call it before M4.
* 2026-12-12, agent (the implementer): `playback::refused_for_test` reads the test hook, for `Playback::start` and for the post (D6).  With the hook, the post gives the pure function 22 f32 lanes.
* 2026-12-12, agent (the implementer): the test `a_new_song_leaves_no_preview_and_the_old_job_goes_on` runs with the hook of `playback::refuse_for_test` (Surprises).  Reason: no expected value changes, and the simple other form changes the expected value of an existing assert.
* Replaced by the orchestrator's line on finding 2-1, below.  2026-12-12, agent (the team leader): the fit check and its preview branch stay (review round 2, finding 2-1).  The preview branch of the storage path is a guard that only a test hook reaches.  The rule "no dead path" does not apply to it.  Reasons: the parent's M3 section asks for the check before the post and for its test.  The open of M4 must know that the lanes fit before it replaces the song of before.  So a removal in M3 only moves the check and its hook to M4.
* Its last sentence is replaced by the line on finding 3-4, below.  2026-12-12, agent (the orchestrator), finding 2-1: each job of the storage path gets a core as its sink.  The post has no fit check, and no branch to a preview there.  Reasons: one sink for the storage path, no flag between two near-equal paths, and no dead path.  The guard sits where it has an effect, at the open of M4.
* 2026-12-12, agent (the implementer): `listen::job_gets_core` leaves, and `begin_job_sink` has one condition on the storage path (finding 2-1).  Reason: with no fit check, the function only gave its first parameter back.  The lines of this log on `job_gets_core`, on 22 f32 lanes and on `refused_for_test` tell the first code.
* 2026-12-12, agent (the implementer), finding 3-1: the pair of the sink and the path is the `debug_assert!` of `separate`, through `Sink::fits`.  The other form gives `Posted::Storage` an optional growing sink and `Posted::Memory` an optional `Weak`.  Reason: `separate` takes one `Sink`, so that form needs a conversion with arms for the pairs that must not occur.  That is more code than today.
* 2026-12-12, agent (the orchestrator), finding 3-4: no code has a fit guard, and `SeparatingLanes::stored` leaves.  Reason: a field that only a test reads is state with no user.  The open of M4 has no fit check, so nothing of M4 reads the field.  A native test pins that the lanes fit, with the formats of the song of `separating_shown`.
* 2026-12-12, agent (the implementer), finding 3-4: the function is `listen::separating_lane_count`, and gives a `usize`.  Reason: with one value, a struct says no more than the name.

## Outcomes and retrospective

Written on 2026-12-12.

Achieved:

* Each job of the storage path of an open song has a core, `listen::growing::StemGrowth`, as its sink.  `StemApp::begin_job_sink` makes it at the post.  The separator's `onmessage` sets its ready count and takes its peaks, also in a hidden tab.
* The preview lanes draw from one value, `listen::StemGraphs`: the core of a job of the storage path, or the preview of a job of the memory path.  The user sees no change.
* A core gets its automatic start when it is made (`StemGrowth::new(lanes, start)`).  The core of a file has none.  No caller cancels after the fact.
* `load_song_with` names no capture.  The caller of a growing song gives the head of its status with the core.
* One paths function, `store_meta::growing_lane_paths`, serves the reader of a capture and of a file.  `listen::separating_lane_paths` gives the paths of a file's song.  The paused move takes its other paths from its caller (`store::PausedReader`).
* One chooser of the "original", `original_of`, serves `with_original_files` and `listen::separating_lane_count`.  The post makes no song and no mix.
* A sink fits one path: a growing sink only with a session, a preview only with no session (`Sink::fits`).  A preview takes no `stored`.
* A native test pins that the stored lanes of each song of `listen::separating_shown` fit the read-ahead buffer.  No code has a fit guard.
* The three repairs of M2: one painter for the view and the harness (`app::paint_lane_wave`), no `separated_names`, and a comment on the two sources of the kind of growth.
* No message changed (PROTO-1), no call of `SharedParams::set_ready` is new, and no existing snapshot changed.
* The checks at `b91983a`: `web-test` passed in Chrome and in Safari, and `e2e capture-separate`, `capture-play` and `separate` passed in Chrome.

Not achieved, and left for later milestones:

* No production code opens the live song of a file, sets `LiveSong::File`, or reads `StemApp::job_core`.  M4 does that.
* Two comments still name a preview as a taker of a `stored` (findings 4-1 and 4-2).  They are repairs of M4 in the parent plan.
* No test pins that `Separator::separate` calls `Sink::fits` (finding 5-1).
* `listen::GrowingRow` keeps its general name.  M4 gives the status row of a file, and decides it.
* No test reads the off texts at the controls themselves (TD-122).

The review: 5 rounds, 31 agents, 2,238,064 tokens, 52.3 wall minutes, 0 interventions.  40 findings.  11 were confirmed should-fix, and 2 of them were significant (2-1 and 3-4).  3 were refuted: 1-2 and the 2 missed mutants.  26 were nits.  Rounds 4 and 5 were late rounds; round 4 fixed one finding on VERIFY-1, and round 5 fixed nothing.

To do differently:

* The parent asked for a fit check with a branch that no real song reaches.  This plan found that fact before the code, and kept the branch with a test hook.  Three rounds then removed it step by step: at the post, at the open, and in the separator.  When a plan asks for a branch, ask first which input reaches it.  With no real input, pin the fact with a test and write no branch.
* The team leader decided finding 2-1 against the plan's owner, and the orchestrator reversed it after the fix commit.  That cost one more cycle of fixes and browser runs.  When a finding is a conflict in the parent plan, give the two forms to the orchestrator before the fix commit.  Round 3 did so for finding 3-4.
* Each removal left docs and comments of the removed path: rounds 3 and 4 found six such texts.  After a removal, search each doc and comment for the names and the words of the removed path, in the same commit.
* A removal of a branch also removes the tests that only it reached.  Say for each such test where its real behaviour is pinned, in the same commit, so the next round does not ask.
* The hold on browser runs came while step 7 was in work, so its code came before its failing runs.  The patches of the stub kept the proof.  Keep each stub as a patch file from the start of a step.

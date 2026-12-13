# Play the stems of a file while it separates, M2: a growing song of a known length

## Purpose

This is the milestone plan for M2 of `plans/completed/play-while-stemming-files.md` (the parent plan).  The parent's M2 section and its DRY rules stay the criteria.  This plan gives the design and the steps.

After M2, the page has each part that the growing song of a file needs: its shown song, its lanes view, its clamps and its controls.  A capture and a file share one builder of the stem lanes and one function of the `.part` paths.  No production code opens the growing song of a file yet: M3 does that (decision 2 of the parent).  So the user sees no change.  No message changes (PROTO-1), and no behaviour of a capture changes.

## Context and orientation

The state at the start, on 2026-12-12, at commit `e490ed5` on the branch `play-while-stemming-files`.  The parent plan's terms apply.  `plans/completed/play-while-stemming-files-m1.md` tells what M1 gives.

* `app/src/listen/growing.rs` compiles for wasm32 only.  `app/src/listen.rs`, `app/src/lanes.rs`, `app/src/store_meta.rs` and `with_original_files` of `app/src/lib.rs` also compile for the native target, so `cargo test -p app` runs their tests.
* `growing::LANES` is the 7 lane names of a capture's growing song.  `growing::lane_paths(id)` gives the 6 `.part` paths, then the capture file.  `growing::shown(store)` makes the 7 stored lanes of `listen::LIMIT_FRAMES` frames, with empty paths: the reader takes each path from the `Growth` of the core.  The three names are general, and the three parts are a capture's.
* The page makes the session path of a stem's `.part` file at four places.  One is `growing::lane_paths`.  Three are in `store::keep_stored_now` (`app/src/store.rs`): the closures `unread` and `part`, and the push of the path of a move that failed.
* `with_original_files(source, stems, mix)` gives the stem lanes, then the "original" lane when it can make one, and a note when it cannot.  Its song has no mix overview.
* `StemApp::growing` (wasm32 only) is `Option<Rc<growing::Link>>`.  `growing_now`, `growing_live`, `growing_wave_of`, `allowed` and `play_off_text` read it.
* `StemApp::lanes_view` (`app/src/lib.rs`):
  * The view spans `growing_live()` when a song grows, else the song's frames.
  * With a live edge, each lane draws with `listen::paint_growing_lane` and the span of `listen::lane_span`.  Else a lane draws its spectrogram, or its waveform with `draw_wave`.
  * The seek of a click and the loop of a drag clamp with `listen::clamp_seek` and `listen::clamp_loop`, from `params.growing()` and `params.playable_edge(song.frames)`.  So they clamp for each song whose `SharedParams` grows, with no change.
* `listen::allowed(growing: bool)` turns each control off for a growing song.  `Allowed::mix_follower` has one reader, `load_song_with`.  `listen::GROWING_HOVER` is "Wait for the end of listening."; review round 1 renames it `LISTENING_HOVER`.  The off states of "Open song…", "Demo song", "Separate 6 stems" and the save give it.
* `make_lanes` draws the mix lane from the sources in memory, when each source is in memory, else from the song's mix overview.  The stem lanes of a growing song are stored.  So for such a song, `make_lanes` draws only the song's mix overview, and an empty lane with none.  A song in memory has no mix overview.
* The UI snapshots of a growing song are in `app/tests/listen.rs`.  Its harness paints each lane with the public functions of `listen`.  A native `StemApp` cannot hold a growing song (`Growing` is `Infallible` there).
* `engine::Player::at_edge` (`engine/src/player.rs`) holds at the playable edge while the song grows.  The tests of the hold are in `engine/tests/realtime.rs` (the phase "growing") and `engine/src/readahead/tests/growing.rs`.  The test module of `engine/src/player.rs` has the helpers `song()` and `player()`, with sources in memory, and no test of a song that grows.

## Plan of work

### How the team works

The team leader wrote this plan, has it reviewed, and runs the review rounds.  One implementer (a `general-purpose` subagent) does the steps and the review fixes.  It starts no other agent.  Before each commit it runs `cargo run -p xtask -- check --tier commit` (GIT-2).  It commits signed (`git commit -S`), with the attribution lines that the team leader gives.  It never pushes.

Each new test fails first, on an assert.  For a test of a function that does not exist yet, first add the function with a body that gives an empty or default value.  Then the test compiles and fails on its assert.  The pin of step 6 is the one exception: it passes before and after.

No expected value of an existing assert changes.  The text of an assert can change where a name or a parameter type changed, such as `allowed(true)` to `allowed(Grows::Capture)`.

The DRY rules of the parent plan apply ("Plan of work").  A doc that a step makes wrong changes in that step's commit (DOC-1).  The implementer does not edit `CLAUDE.md`, `.claude/**` or the parent plan.  It gives each such change to the team leader as text.

No existing PNG of `app/tests/snapshots/`, no `threshold` and no `kittest.toml` changes.  If an existing snapshot fails, the implementer stops and reports (`docs/working-with-agents.md`, "Change the UI").

### The design

* D1, the `.part` paths: two functions in `app/src/store_meta.rs`, which each target compiles.
  * `stem_part_path(folder: &str, stem: &str) -> String` gives `<folder>/stems/<stem file>.part`, with `stem_protocol::stem_file`.  `folder` is the session's folder.
  * `stem_part_paths(folder: &str) -> Vec<String>` gives that path for each stem of `stem_protocol::STEMS`, in that order.  M3 gives it to `core.growth.set_paths`, with the path of the "original" after it when that lane is stored.
  * The four places of "Context and orientation" call them.  The loop of `keep_stored_now` pushes `stem_part_path` for a move that failed.  Only the relative name `<file>.part` that `move_file` takes stays.
  * The worker makes its own relative name (`worker/src/web/stems.rs`).  It stays: M2 changes no file of `protocol` or `worker`.
* D2, the builder: `listen::growing_stem_lanes(frames: usize, store: &Rc<dyn LaneStore>) -> Vec<ShownLane>` in `app/src/listen.rs`, for each target.
  * It gives the 6 stems in the order of `stem_protocol::STEMS`.  Each is a `LaneAudio::Stored` with `LaneFormat::Pcm16`, `data_offset` `STEM_HEAD_BYTES`, `data_frames` `frames`, an empty overview and an empty path.
  * The path stays empty, as today: the reader takes each path from the `Growth` (D1), and a capture has no session at the click.
* D3, the parts of a capture get names that say so, in `app/src/listen/growing.rs`:
  * `LANES` becomes `CAPTURE_LANES`.  `lane_paths` becomes `capture_lane_paths`: `stem_part_paths`, then the capture file.  `shown` becomes `capture_shown`: `growing_stem_lanes(LIMIT_FRAMES, store)`, then the capture's lane.
  * `listen::kept_lane_paths` keeps its name and its code.  M4 makes its caller give the paths of the lanes that are not stems (the parent's M4).
* D4, the shown song of a file's separation: `listen::separating_shown(source: &Shown, mix: Option<LaneFile>, store: &Rc<dyn LaneStore>) -> (Shown, Option<String>)`, for each target.
  * It is `with_original_files(source, growing_stem_lanes(source.frames, store), mix)`, with a mix overview in place of none.  It gives the note of `with_original_files` as it is.
  * The mix overview is that of `source`.  When `source` has none and the "original" lane of the result is in memory, it is the columns and the scale of that lane's samples (`lane_columns`).  That is what `make_lanes` draws as the mix lane of `source`, since the "original" is the one source, or the mix of the sources.  It reads the samples, and copies none (MEM-1).  With neither, the song has no mix overview.
  * For a source of several lanes in memory, the "original" is a new mix of the song's length in memory (review round 1, finding 1-3).  It is the "original" of `with_original_files`, which makes a new mix at each call.  `show_separated` makes an equal mix today at the end.  The M3 section of the parent plan says which one stays.  The mix overview is the columns of that lane.
  * So the lane names equal those of the song that `show_separated` makes, by construction.
  * Its user is the open of M3 ("The page opens the song of M2 with `load_song_with` and the core").  In M2, the tests call it.
* D5, the kind of growth: `listen::Grows`, an enum for each target with `No`, `Capture` and `File`.
  * `listen::allowed(song: Grows) -> Allowed` is one rule: `open` is on unless the song is a capture's; each other control is on only for `Grows::No`.
  * `Grows::off_hover(self) -> &'static str` gives `LISTENING_HOVER` for a capture, and the new `SEPARATING_HOVER`, "Wait for the end of the separation.", for a file.  `LISTENING_HOVER` is the `GROWING_HOVER` of before, with a name that says that it is a capture's.  Each off control that gives that text today gives `off_hover` of the shown song.
  * `load_song_with` reads no `listen::allowed`: it turns the mix follower off when a core is given, since each growing song has it off.  `Allowed::mix_follower` then has no reader, so the field leaves, with its line in the tests.  The doc of `Allowed` says where the mix follower goes off.
  * "Listen…" stays off through `separating` and `growing_now`, with `LISTEN_BUSY_HOVER`, as today.  An existing test of `app/src/listen.rs` pins that text, so M2 adds none.
  * The parent's M2 lists the mix follower with the controls of `listen::allowed`.  The behaviour is the parent's: the mix follower is off.  Only the place of the rule differs.
* D6, the growing state of the shown song: `growing::LiveSong` in `app/src/listen/growing.rs`, an enum with `Capture(Rc<Link>)` and `File { core: Rc<StemGrowth> }`.  M3 adds a field to `File`, and the match arms stay.
  * `StemApp::growing` becomes `Option<growing::LiveSong>`.  This is the one value that the parent's M3 names ("`StemApp` holds the growing state as one value").  M2 needs it now: `StemApp::allowed` and the lanes view must tell a file from a capture, and the lanes view needs the core of a file for the waveforms.
  * Its functions: `core() -> &Rc<StemGrowth>`, `capture() -> Option<&Rc<Link>>` and `grows() -> Grows`.  No other function.
  * `LiveSong`, `Grows`, `separating_shown` and `SEPARATING_HOVER` are `pub`.  Else the wasm32 clippy line fails a case that only the tests make.
  * Each reader of `StemApp::growing` that needs a part of a capture reads `capture()`: one private accessor of `StemApp` gives it.  At `e490ed5`, `app/src/lib.rs` has about 20 readers.  The implementer reads each one, and records the list in Progress:
    * `core()`: the `stem_wave` of `growing_wave_of`, and the `cancel_start` of the transport.
    * `grows()`: `StemApp::allowed`.
    * `capture()`: each other reader.  These include `capture_live`, `play_enabled`, `play_off_text`, the status row, "Go live", the end of a capture and `keep_growing`.  Two of them test `is_none()`: the `of_growing` arm of the stems' arrival, and `no_sink` of the status row.  With `capture()`, they keep their meaning for a file.
  * `growing_now` stays true for each case.
  * `song_changes` does not drop the value in M2: the parent's M3 bullet does that.  No M2 test opens another song while `LiveSong::File` is set.
  * In M2, production code makes only `LiveSong::Capture`.  The tests make `LiveSong::File`.  No behaviour of a capture changes.
* D7, the lanes view:
  * `listen::growing_lane_span(song: Grows, name: &str, end: u64, edge: u64) -> Option<LaneSpan>`, for each target.  For a capture, it gives `lane_span(name == "original", end, edge)` for each lane, as today.  For a file, it gives `lane_span(false, end, edge)` for a stem of `stem_protocol::STEMS`, and none for each other lane.  For `Grows::No`, it gives none.
  * `end` is the frame where the view ends.  `StemApp::growing_live` reads `capture()`.  Review round 2 renames it `capture_live` (finding 2-9): it gives the live edge of a capture only, and none for the growing song of a file.  With no live edge, `lanes_view` spans the song's frames, as today.  `lanes_view` gives the frames of its view as `end`.
  * `lanes_view` paints a lane with a span with `paint_growing_lane` and `growing_wave_of`.  It paints a lane with no span as a kept song's lane.  While the spectrograms are not allowed, such a lane draws its waveform, not a spectrogram.
  * `growing_wave_of` gives a stem lane of a file the core's `stem_wave`.  The "original" lane and the mix lane of a file have no span, so they draw their whole waveforms with `draw_wave`, from the lanes of `make_lanes`.
  * The playhead crosses each lane of `lane_rects`, and a click on one seeks with `clamp_seek`.  The stem lanes of a file are lanes of the song, so no code changes for this; a test pins it.
  * No new painter.  The harness of the new snapshot calls the functions that `lanes_view` calls for a lane: `growing_lane_span`, `paint_growing_lane`, and the painter of a kept lane.  If that painter is not public, it becomes public; the harness holds no copy of its code.
* D8, the engine: one pin test in the test module of `engine/src/player.rs`, with its helpers `song()` and `player()`.  The pin differs from the phase "growing" of `engine/tests/realtime.rs`: the frames are known, and the player plays to the song's end.  No code of `engine` changes unless the pin fails (decision 1 of the parent).  If it fails, the implementer stops and reports to the team leader.

Each simpler form that this design does not take, with the proof:

* No `LiveSong` in M2, with the kind from `params.growing()` and `StemApp::growing`.  It fails: the lanes view cannot get the waveforms of a file's stems, since no field holds the core.  After `done` of a capture's job, `params.growing()` is off while the link still shows, so the two values do not give the kind.
* `allowed` with two `bool` parameters.  It is not simpler than one enum, and it allows a state that does not exist (a file and a capture at once).

### Steps

Each step is one signed commit, or more.  Each leaves `cargo test -p app` and the wasm32 clippy line of `CLAUDE.md` green.

1. The `.part` paths (D1).  Write the native tests in `app/src/store_meta.rs` first: the path of one stem, and the 6 paths in the order of `STEMS`, for the folder `sessions/7`.  Then make the four places call the functions.
2. The builder and the names of a capture (D2, D3).  Write the native test of `growing_stem_lanes` first: 6 lanes, their names, and the format, the offset, the frames and the empty path of each file.  Then change `growing.rs`, and each user of the old names in `app/` and in `docs/ARCHITECTURE.md`.
3. The shown song of a file (D4).  Write the native tests first, beside the tests of `with_original_files` in `app/src/lib.rs` or in `app/src/listen.rs`.  For each source below, assert the lane names, the frames and the sample rate of the song.  Assert the file of each stem lane and the audio of the "original" lane.  Assert the mix overview and the note.  Also assert that the names equal those of `with_original_files` with kept stem lanes.
   * A source of one lane in memory, with no mix overview: the mix overview has columns.
   * A source of one stored lane.
   * A source of several stored lanes with a mix file and a mix overview.
   * A source of several stored lanes with no mix: no "original", and the note.
4. The controls (D5).  Write the native tests first: `allowed` for each of the three kinds, and `off_hover` for the two kinds that grow.  Then change `allowed`, its callers and the hover texts.  `StemApp::allowed` gives `Grows::Capture` for a song that grows, until step 5.
5. The state and the lanes view (D6, D7).
   * Write the native test of `growing_lane_span` first: each lane name of a file's song and of a capture's, and `Grows::No`.
   * Change `StemApp::growing` to `Option<LiveSong>`.  The wasm tests of a capture pass with no change of an expected value.
   * Write a wasm test in `app/src/listen/web/tests/` first.  It makes a `StemApp` with the song of `separating_shown`.  It opens the song with `load_song_with` and a core, after a `stored` of half of the frames.  It sets `growing` to `LiveSong::File`.  It asserts:
     * `allowed()` equals `listen::allowed(Grows::File)`, and no mix follower runs;
     * after a frame, `lane_rects` has the mix lane, the 6 stems and the "original", and `preview_rects` is empty;
     * a click at a quarter of a stem lane asks a seek to a quarter of the song's frames, so the view spans the song;
     * a click at three quarters of a stem lane, and of the "original" lane, asks a seek to the playable edge;
     * `growing_wave_of` gives a wave for a stem lane.
   * The UI test and the snapshot, in `app/tests/listen.rs`: the lanes of a file that separates at half of its frames.  The mix lane and the "original" lane draw whole waveforms.  Each stem lane draws its waveform to the half, then the band to the end.  The test asserts the span of each lane before the snapshot.  The new PNG is `app/tests/snapshots/separating_file_half.png`.  Make it with `UPDATE_SNAPSHOTS=1` and a filter for this one test.  Look at the PNG.  `git status` shows no other PNG.
6. The engine pin (D8): `a_growing_song_of_known_frames_holds_at_the_edge_then_plays_to_its_end`.  A song of known frames grows, with a ready count of about half.  The player plays to the playable edge and holds there with silence.  A seek past the edge does not play past it.  Then the ready count becomes the frames and `growing` goes off: the player plays to the song's end.  To show that the pin can fail, remove the edge term of `at_edge` in the working tree.  Run the pin, and record its failure text in Progress.  Then restore the file.
7. The docs (DOC-1), in the step that makes them wrong, or here: `docs/ARCHITECTURE.md` ("A growing song"), and the module doc of `growing.rs`.
8. The checks.  Record each result in Progress.
   * `cargo run -p xtask -- check --tier push`.
   * `cargo run -p xtask -- web-test` in Chrome and in Safari (`docs/references/local-browser-testing.md`).
   * `cargo run -p xtask -- e2e capture-separate` and `capture-play` in Chrome, with `--weights third_party/models/bs_roformer_sw.f16.safetensors`.

### Acceptance

* `cargo test -p app` passes, with the new native tests of steps 1 to 5 and the new snapshot.
* `cargo test -p engine` passes, with the pin of step 6.
* `cargo run -p xtask -- web-test` passes in Chrome and in Safari, with the wasm test of step 5.
* `e2e capture-separate` and `capture-play` pass in Chrome.
* Each new test failed first on an assert.  Progress names the failure text of each.
* No message changes: `git diff e490ed5 --stat -- protocol worker decoder writer xtask/e2e xtask/src/e2e` is empty.
* One text of the `.part` path: `grep -rnE '\.part"' app/src --include='*.rs' | grep -v test | grep stem_file` finds only `store_meta.rs` and the relative name of the move.
* No old name: `grep -rnE "growing::(shown|LANES|lane_paths)\b|allowed\((true|false)\)" app docs/ARCHITECTURE.md` finds nothing.
* `git diff e490ed5 --stat -- app/tests/snapshots` shows one new PNG and no changed PNG.  `git diff e490ed5 -- engine/src` has only lines of the test module of `player.rs`.
* `cargo run -p xtask -- check --tier push` passes.

## Validation and acceptance

The commands of "Acceptance" above.  The review rounds follow decision 0024, through `/review-rounds e490ed5 <round> "<criteria>"`.  The criteria are the M2 section and the DRY rules of the parent plan, and this plan.

## Idempotence and recovery

Each step is a signed commit on `play-while-stemming-files`.  A session that resumes reads Progress below, then `git log e490ed5..HEAD`.  M2 changes no message and no stored file.  A revert of its commits gives the tree of `e490ed5`.

## Progress

* [x] Step 1: the `.part` paths.  Done 2026-12-12.  The two tests of `store_meta::lane_tests` failed first, with bodies that gave an empty value:
  * `the_part_path_of_a_stem_is_in_the_stems_folder_of_its_session`: `left: ""`, `right: "sessions/7/stems/vocals.wav.part"`.
  * `the_part_paths_of_a_session_follow_the_order_of_the_stems`: `left: []`, `right: ["sessions/7/stems/bass.wav.part", ...]`.
  * The four places call the functions: `growing::lane_paths`, and `unread`, `part` and the push of `keep_stored_now` in `app/src/store.rs`.
* [x] Step 2: the builder, and the names of a capture.  Done 2026-12-12.  `listen::tests::the_stem_lanes_of_a_growing_song_play_the_part_files_of_its_frames` failed first, with a body that gave no lane: `left: []`, `right: ["bass", "drums", "other", "vocals", "guitar", "piano"]`.
  * `listen::growing_lane` makes one stored lane of a growing song.  `growing_stem_lanes` and `growing::capture_shown` call it.
  * `growing.rs` has `CAPTURE_LANES`, `capture_lane_paths` and `capture_shown`.  The wasm tests and `begin_capture_separation` use the new names.
* [x] Step 3: the shown song of a file.  Done 2026-12-12.  The three tests of `app/src/lib.rs` failed first, with a `separating_shown` that gave no lane.  Each failed on its assert of the lane names: `left: []`, `right: ["bass", "drums", "other", "vocals", "guitar", "piano", "original"]`.
  * `a_separating_song_of_one_lane_in_memory_shares_it_and_draws_its_mix`.
  * `a_separating_song_of_one_stored_lane_keeps_its_file_and_its_mix_overview`.
  * `a_separating_song_of_several_stored_lanes_takes_the_mix_file_or_no_original`: with a mix file and a mix overview, then with no mix (no "original", and the note).
* [x] Step 4: the controls.  Done 2026-12-12.  `listen::tests::a_separating_file_keeps_the_opens_and_turns_off_each_reader_of_its_stems` failed first, two times:
  * With the rule of before for each kind: `left: Allowed { open: false, classic_drums: false, save: false, spectrograms: false, separate: false }`, `right: Allowed { open: true, ... }`.
  * Then with an `off_hover` that gave an empty text: `left: ""`, `right: "Wait for the end of listening."`.
  * `StemApp::grows` gives the kind of the shown song.  The hover texts of "Open song…", "Demo song", "Separate 6 stems" and the save read `grows().off_hover()`.  `Allowed::mix_follower` left; `load_song_with` makes no follower for a growing song.
* [x] Step 5: the state, the lanes view and the snapshot.  Done 2026-12-12.
  * `listen::tests::the_stem_lanes_of_a_file_and_each_lane_of_a_capture_have_a_span` failed first, with a `growing_lane_span` that gave none: `left: None`, `right: Some(LaneSpan { filled: 400, band: Some(400..1000) })`.
  * The readers of `StemApp::growing` in `app/src/lib.rs`, after the change:
    * `core()`: `growing_wave_of` (the `stem_wave`), and the `cancel_start` of the transport.
    * `grows()`: `StemApp::grows`, which `StemApp::allowed`, `play_off_text`, the four hover texts and the lanes view read.
    * `capture()`, through the private `StemApp::capture_link`: `stored_stems_arrived` (the `of_growing` arm, `is_none`), `capture_live`, `growing_wave_of` (the wave of the original), `play_enabled`, `separation_stored` (the link of the session), `listening_row` (`no_sink`, `is_none`), `growing_row`, `go_live`, the end of a capture in `listen_dialog`, `start_listening` and `start_input` (the monitor), `follow_growing` (two reads), `take_growing_end`, the end's open in `apply_inbox`, and the failed pick in `apply_inbox`.
    * `is_some()` of the value: `growing_now`.
    * The writes: `begin_capture_separation` sets `LiveSong::Capture`; five places set `None`, as before.
  * The wasm tests of `app/src/listen/web/tests/separating_file.rs`, in Chrome (`web-test --browser chrome separating_file`):
    * `the_song_of_a_file_that_separates_keeps_the_opens_and_has_no_mix_follower` failed first, while `StemApp::grows` gave `Capture` for each growing song: `left: Allowed { open: false, ... }`, `right: Allowed { open: true, classic_drums: false, save: false, spectrograms: false, separate: false }`.
    * `the_lanes_of_a_separating_file_draw_the_stems_to_the_edge_and_the_rest_whole` failed first, with the lanes view of before: "each stem draws to the playable edge (spectrograms false)", `left: [0, 0, 0, 0, 0, 0]`, `right: [445, 445, 445, 445, 445, 445]`.
    * `a_click_on_a_lane_of_a_separating_file_seeks_and_clamps_at_the_edge` passed at once.  It is the pin of D7: no code changes for the seek and the playhead.
  * The UI test `separating_file_half` of `app/tests/listen.rs` failed first on its assert of the spans, with `growing_lane_span` put back to its empty body in the working tree: "bass grows", `left: None`, `right: Some(LaneSpan { filled: 4410000, band: Some(4410000..8820000) })`.  Then it failed with "Missing snapshot".  The new PNG is `app/tests/snapshots/separating_file_half.png`.  `git status` showed no other PNG.
* [x] Step 6: the engine pin.  Done 2026-12-12.  `player::tests::a_growing_song_of_known_frames_holds_at_the_edge_then_plays_to_its_end` passes with the code as it is, so no code of `engine` changes.
  * The song has 4 blocks, with a ready count of 2 blocks and 1,000 frames.  The player plays 62,464 frames, and holds 3 callbacks of 1,024 frames before the edge of 65,536.
  * A seek past the edge jumps at once (`take_seeks`), and the player holds there with silence.  After the growth ends, it plays the 32,768 frames from the seek to the song's end, and stops.
  * The proof that the pin can fail: with the term `(growing && to > edge) ||` out of `Player::at_edge` in the working tree, the pin failed with "the head 98304 is at the edge 65536".  The file was restored.
* [x] Step 7: the docs.  Done 2026-12-12, in the commits of the steps that made them wrong.  `docs/ARCHITECTURE.md` ("A growing song") names the builder and the paths (step 2), `listen::Grows` and the controls (step 4), and `separating_shown`, `LiveSong` and the lanes view of a file (step 5).  The module doc of `app/src/listen/growing.rs` names `LiveSong` (step 5).
* [x] Step 8: the checks.  Done 2026-12-12, on the M2 Pro, at `d8f7898`.
  * `cargo run -p xtask -- check --tier push`: 12 passed in 521.9 s.  It skipped the GPU test line and the perf gate, since the paths change no code of `roformer/`, `roformer-gpu/` or `worker/`.
  * `cargo run -p xtask -- web-test --browser chrome` (Chrome 158): each crate passed.  `app` had 431 tests, with the 3 tests of `separating_file`.
  * `cargo run -p xtask -- web-test --browser safari` (Safari 27.2): each crate passed, with the same 431 tests of `app`.  The run had no `--nocapture`, so it printed no skip line.  The tests of "Known local failures" of `docs/references/local-browser-testing.md` that skip on a suspended audio context are not evidence in Safari.
  * `cargo run -p xtask -- e2e capture-separate --browser chrome`, with the f16 model file: passed.
  * `cargo run -p xtask -- e2e capture-play --browser chrome`, with the f16 model file: passed.
  * The acceptance commands: the diff of `protocol`, `worker`, `decoder`, `writer`, `xtask/e2e` and `xtask/src/e2e` from `e490ed5` is empty.  The grep of the `.part` text finds only `store_meta.rs`.  The grep of the old names finds nothing.  `app/tests/snapshots` has one new PNG and no changed PNG.  The diff of `engine/src` is one hunk in the test module of `player.rs`.
* [x] The review rounds.  Done 2026-12-12, in 4 rounds.  The log is `docs/reviews/play-while-stemming-files-m2.md`.
  * 2026-12-12, round 1 at `cca5327`: 25 findings.  They are 4 confirmed should-fix, 1 pre-existing should-fix, 9 nits, and 11 missed mutants refuted as wasm32-only code.  Mutants: full, tested 44, caught 22, missed 11, unviable 11.
  * 1-1: `StemApp::separate_off_text` and `StemApp::save_off_text` give the off text of "Separate 6 stems" and of the save.  The wasm test `the_off_text_of_separate_and_of_the_save_names_what_makes_the_stems` reads them for the song of a file and of a capture.  With the two places put back to the capture's text, it failed with `left: "Wait for the end of listening."`, `right: "Wait for the end of the separation."`.  With only the save put back, it failed with `left: Some("Wait for the end of listening.")`, `right: Some("Wait for the end of the separation.")`.
  * 1-2: `listen::GROWING_HOVER` is `LISTENING_HOVER`.  The text stays.
  * 1-3: the doc of `separating_shown` and D4 state the new mix of a source of several lanes in memory.  The native test `a_separating_song_of_several_lanes_in_memory_mixes_them_and_draws_the_mix` passed at once.  With the `or_else` branch of the mix overview out in the working tree, it failed with `left: None`, `right: Some(Overview { columns: [(-0.75, 0.75), (-0.75, 0.75), (-0.75, 0.75), (-0.75, 0.75)], scale: 1.3333334 })`.
  * 1-4: `engine/tests/realtime.rs` has the case `Lanes::StoredWithMemory`: 5 stored lanes and one lane in memory.  It runs each phase, with the phases of stored lanes and "growing".  It counted no allocation.  It changes test code only, so no TD entry was needed.  `docs/invariants.md` (RT-1) names the case.
  * 1-5, 1-8, 1-10: `docs/ARCHITECTURE.md` gives the mix overview of a source with none, names the controls of the hover text, and has no new sentence of more than 25 words.  The new line of `docs/README.md` and the named sentences of this plan are split.
  * 1-6: the doc of `separating_shown` gives the limit of the equal columns: no sample passes the range of -1 to 1.
  * 1-7: the docs of `listen::play_off_text` and of `StemApp::growing_live` name the growing song of a capture.  The parameter of `play_off_text` is `capture_grows`.
  * 1-9: this plan names `store::keep_stored_now`, and "the four places".
  * 1-11: `StemApp::growing_now` gives `self.grows() != listen::Grows::No`.
  * 1-14: `separating_app` makes one `Samples`, and clones it for the second channel.
  * `StemApp::capture_link`, `separate_off_text` and `save_off_text` have `#[cfg_attr(mutants, mutants::skip)]`, as `.cargo/mutants.toml` asks for wasm32-only functions.
  * 2026-12-12, round 2 at `2272686`: 12 findings.  They are 1 confirmed should-fix, 1 pre-existing should-fix, 7 nits, and 3 missed mutants of `growing_now`.  The mutants are refuted: the native value is constant, and each caller is wasm32 only.  Mutants: full, tested 7, caught 4, missed 3, unviable 0.
  * 2-1: the confirmed should-fix is on the plan text of the parent's M3, and the orchestrator fixes it.  The M3 section counts only the read-ahead buffer for MEM-4.  It does not say that the live song of a source of several lanes in memory holds one new mix beside the song of before.  It does not say that the end and the restore must make no second mix.
  * 2-2: `docs/ARCHITECTURE.md` names the four controls with a hover text: "Open song…", "Demo song", "Separate 6 stems" and the save.
  * 2-3: `store::keep_stored_now` has one closure, `part_path`, for its three places of the `.part` path.
  * 2-4: the line "True while a separation starts or runs, or its stems are read." is the doc of `StemApp::separation_running`.
  * 2-5: the doc of `separating_shown` and D4 say that the mix of `show_separated` is an equal mix, not the same buffer.
  * 2-6: RT-1 of `docs/invariants.md` has one sentence for the lane sets and one for the phases.
  * 2-7: the three comment sentences of more than 25 words are split.
  * 2-8: TD-122 of `docs/tech-debt.md` also covers the calls of the off texts of a growing song.
  * 2-9: `StemApp::growing_live` is `capture_live`, with each user.  D7 says why.
  * 2026-12-12, round 3 at `d053208`: 6 findings.  They are 1 pre-existing should-fix on VERIFY-1 (3-1), and 5 nits.  Finding 3-4 is on the sentence lengths of the parent plan, which the orchestrator fixes.  Mutants: full, tested 2, caught 2, missed 0.  A usage limit stopped the round one time.
  * 3-1: the wasm test `a_loop_of_a_separating_file_ends_one_crossfade_before_the_edge` drags over the loop bar of the song of a file.  It passed at once.  With `params.set_loop(a.min(b), a.max(b))` in the place of the clamped call in the working tree, it failed in Chrome: "the loop ends one crossfade before the edge", `left: 98304`, `right: 65280`.  The file was restored.
  * 3-2: D6 and the list of the readers after the change name `capture_live`.
  * 3-3: the comment of the length in `transport` names the song of a capture.
  * 3-6: the doc of the click test says that the count of `lane_rects` is the pin of the playhead.
  * 2026-12-12, before round 3, at `d053208`, on the M2 Pro: `web-test` passed in Chrome 158 and in Safari 27.2, with 432 tests of the `app` lib in each.  `e2e capture-separate` and `e2e capture-play` passed in Chrome with the f16 model file.  `check --tier push`: 12 passed.
  * 2026-12-12, round 4 at `8d8cd3c`, with the late rule: 2 findings, each a nit on sentence lengths (4-1, 4-2), each `reported, not fixed`.  No blocker and no should-fix.  `memory-reviewer` had no finding.  Mutants: full, tested 3, caught 3, missed 0.  No fix commit.  Round 4 meets the stop rule of decision 0024.
  * 2026-12-12, at `8d8cd3c`: `web-test --browser safari separating_file` and the same in Chrome: 5 passed in each, with the loop test of round 3.

## Surprises and discoveries

* 2026-12-12: `app/src/listen/growing.rs` compiles for wasm32 only, and the parent asks for native tests of the shown song.  So the builder and the shown song of a file are in `app/src/listen.rs`, and the paths in `app/src/store_meta.rs`.
* 2026-12-12: the lanes view and `StemApp::allowed` cannot tell a file from a capture without a state of `StemApp`.  So M2 makes the one value that the parent's M3 names (D6).
* 2026-12-12 (step 3): for a source of one lane in memory, the mix overview of `separating_shown` is the columns of that lane's samples as they are.  The mix lane of the source draws `mix_of_sources`, which goes through `dsp::mix`.  The two are equal while the samples stay in the range of -1 to 1.

## Decision log

* 2026-12-12, agent (the team leader): no change for finding 3-5 of review round 3: `growing_source`, `growing_row` and `follow_growing` keep their names.  Reason: M3 decides the status row of a file's growing song, since the parent says that the row says so while the player holds at the edge.  So M3 either makes these parts general or gives them a capture's name, and a rename in M2 could be reversed there.
* 2026-12-12, agent (the team leader): no change for finding 1-12 of review round 1 (`CAPTURE_LANES` beside `capture_shown`).  Reason: M4 replaces the compare of `take_growing_end` with the names of the live song, so the list leaves there.
* 2026-12-12, agent (the team leader): no change for finding 1-13 of review round 1 (the two scans of the "original").  Reason: it is a note for M3.
* 2026-12-12, agent (the implementer): finding 1-1 is fixed with two functions of `StemApp` that give the off text, and a wasm test that reads them.  Reason: the wasm tests of the hover of Play read `StemApp::play_off_text` in the same way, and the two controls read state of `StemApp`.
* 2026-12-12, agent (the implementer): finding 1-4 is fixed in the rig of `engine/tests/realtime.rs`, with no TD entry.  Reason: the player of stored lanes beside a lane in memory needed about 25 lines of test code.
* 2026-12-12, agent (the implementer): `lanes_view` gives `growing_lane_span` the frame where the view ends before the floor of 1 frame: the live edge of a capture, else the song's frames (step 5, D7).  Reason: with the frames of the view (at least 1), each stem lane of a capture with a live edge of 0 gets a band over its whole width, which changes a capture.  `listen::view_frames` then gives the frames of the view from that end, for each song.
* 2026-12-12, agent (the implementer): `draw_wave` is public, and the snapshot harness makes an `app::Lane` for the mix lane and the "original" lane (step 5, D7).  Reason: the harness calls the painter of a kept lane, and holds no copy of its code.
* 2026-12-12, agent (the implementer): the wasm tests of the song of a file are in a new file, `app/src/listen/web/tests/separating_file.rs`, as three tests (step 5).  Reason: `growing.rs` of that folder holds the tests of a capture, and one test for each behaviour names its failure.  The third test also sets the spectrograms on, to pin that a whole lane then draws its waveform.
* 2026-12-12, agent (the implementer): `play_off_text` reads `grows() == Grows::Capture` (step 5, D6).  Reason: the text is for a capture's growing song, and the function compiles for each target.
* 2026-12-12, agent (the implementer): `Grows::off_hover` gives an empty text for `Grows::No` (step 4).  Reason: D5 gives the function the type `&'static str`, and a song that does not grow turns no control off, so no control shows that text.
* 2026-12-12, agent (the implementer): `StemApp::grows` is the one place that gives the kind of the shown song (step 4).  Reason: `StemApp::allowed` and the four hover texts need it, and step 5 makes it read `LiveSong::grows`.
* 2026-12-12, agent (the implementer): `listen::growing_lane` makes one stored lane of a growing song, with an empty path and an empty overview (step 2).  Reason: the stem lanes and the lane of the capture file differ only in the name, the format and the offset, so one function holds the shared part.
* 2026-12-12, agent (the team leader): M2 makes `growing::LiveSong`, the growing state of `StemApp` that the parent's M3 names (D6).  Reason: the lanes view and the controls of M2 need the kind and the core.  M3 adds the song of before to its `File` case.
* 2026-12-12, agent (the team leader): the stem lanes of the builder keep an empty path (D2).  Reason: a capture has no session at the click, and the reader takes each path from the `Growth`.
* 2026-12-12, agent (the team leader): `Allowed::mix_follower` leaves (D5).  Reason: its one reader is `load_song_with`, which has the core and not the kind; each growing song has the mix follower off.
* 2026-12-12, agent (the team leader): the "original" lane and the mix lane of a file draw with the painter of a kept lane (D7).  Reason: the parent says "as in a kept song", and it adds no painter.
* 2026-12-12, agent (the team leader): the plan review ran 1 round (a `Plan` agent): no blocker, 5 should-fix and 5 nits, each one fixed in this text.  The fixes:
  * The mix overview of a source in memory (D4).
  * `growing_live` keeps its name (D7).
  * The fourth place of the `.part` path (D1).
  * The readers of `StemApp::growing` (D6), and `File { core }`.
  * The place of the engine's tests (D8).
* 2026-12-12, agent (the team leader): the worker's own text of the `.part` name stays (D1).  Reason: M2 changes no file of `protocol` or `worker`.

## Outcomes and retrospective

Written on 2026-12-12.

Achieved:

* One builder, `listen::growing_stem_lanes`, makes the stem lanes of each growing song.  `store_meta::stem_part_path` and `stem_part_paths` give the `.part` paths.  A capture and a file use both.
* The parts of a capture have names that say so: `growing::capture_shown`, `CAPTURE_LANES`, `capture_lane_paths`, `StemApp::capture_live` and `listen::LISTENING_HOVER`.
* `listen::separating_shown` makes the shown song of a file's separation: the stem lanes, the "original" of `with_original_files`, and a mix overview.
* `listen::Grows` is the kind of growth, and `listen::allowed` is one rule of it.  A file keeps its opens.  The off texts of "Separate 6 stems" and of the save name the separation.
* `growing::LiveSong` is the one growing state of `StemApp`: a capture's link, or the core of a file.  Production code makes only the capture's case; M3 makes the other.
* The lanes view of a file's song spans the song.  Each stem lane draws to the playable edge, then the band.  The "original" lane and the mix lane draw whole.  A seek and a loop clamp, and tests pin both.
* The engine did not change.  A pin shows that a growing song of known frames holds at the edge, and plays to its end after the growth.  The RT-1 test also plays stored lanes beside one lane in memory.
* No message changed, and no behaviour of a capture changed.  One new snapshot, and no changed one.
* The checks at `d053208`: `web-test` passed in Chrome and in Safari, and `e2e capture-separate` and `capture-play` passed in Chrome.

Not achieved, and left for later milestones:

* No production code opens the song of a file.  M3 does the open, the status text and the drop of the live state at a change of the song.
* `growing_source`, `growing_row` and `follow_growing` keep general names (finding 3-5).  M3 decides the status row of a file, and their names with it.
* `CAPTURE_LANES` is a second list of the lane names of a capture (finding 1-12).  M4 replaces its one compare.
* The parent's M3 section has the memory rules of the live song of a source of several lanes in memory (finding 2-1).  M3 must pin them with tests.
* No test reads the off texts at the controls themselves (TD-122).

The review: 4 rounds, 22 agents, 1,234,488 tokens without one validator that a usage limit stopped, 1 intervention.  45 findings: 5 confirmed and 3 pre-existing should-fix, 23 nits, and 14 missed mutants, each refuted as code for wasm32 only.  One finding was significant: 2-1, on the plan text of M3.  Round 4 fixed nothing.

To do differently:

* The plan named the behaviours that needed no code change ("a seek and a loop clamp"), and asked for a pin of the seek only.  Round 3 found the loop with no test.  A plan that states a behaviour names its test, also when the code does not change.
* D5 kept the name `GROWING_HOVER`, and D7 kept `growing_live`, for parts that became a capture's.  Rounds 1 and 2 renamed them.  When a design makes a general part a capture's, list each name that it leaves behind.
* The plan did not ask what the new shown song costs in memory before M3 uses it.  The orchestrator asked in round 2, and the answer became plan text of M3.  Ask the memory question of a new song-sized value in the milestone that makes it.
* A wait loop of the team leader matched its own command line, and did not end.  Wait on a fact of the repo, such as the commit subject, not on a process pattern that the loop's own text holds.

# Play the stems of a file while it separates, M5: the end on the same player, the browser check and the docs

## Purpose

This is the milestone plan for M5 of `plans/completed/play-while-stemming-files.md` (the parent plan).  The parent's M5 section and its DRY rules stay the criteria.  This plan gives the design and the steps.

After M5, the sound of a file's live song does not stop at the end of its separation.  The lanes of the separated song go on the player, the `SharedParams` and the reader of the live song.  Mute, solo, tempo, the loop and the playhead stay.  A capture and a file end through one move of the stems and one function that keeps the player.  A browser scenario with the real model checks the blocks that play before the end.  No message changes (PROTO-1).  No code of `engine/src` changes.  The memory path keeps its preview lanes (decision 3), with an entry in `docs/tech-debt.md`.

## Context and orientation

The state at the start, on 2026-12-13, at commit `e6e88aa` on the branch `play-while-stemming-files`.  The parent plan's terms apply.  `plans/completed/play-while-stemming-files-m4.md` tells what M4 gives.  All code below is in `app/src/lib.rs`, unless a file is named.

* `separation_stored` ends each job of the storage path.  For a capture's job whose link has the session of the job, it calls `keep_growing_stems` and returns.  For each other job, its own task moves the stems.  With a `LiveSong::File`, that task calls `store::keep_stored_stems_paused` with the `Growth` of the live core and no cut.  Else it calls `store::keep_stored_stems`.
* `keep_growing_stems` is the end of a capture's job.  It differs from the task of `separation_stored` in these parts: the cut of the trim (`link.limit()`, `store::StemCut`); it reads no stem lanes, and only makes the overviews; `link.set_kept()`; `end_growing_if_due`; `of_growing: true` in the `StoredSeparation`.
* `stored_stems_arrived` reads `of_growing` in one arm: with no stems to show and no capture link, the end's open gave the status already.
* A capture ends in the open of the inbox (`apply_inbox`): `take_growing_end(&song)`, then `keep_growing(song)` or `open_song(song)`.  `take_growing_end` reads `capture_link()`, compares `link.session()` with `self.session`, reads `link.core.failed()`, and compares the lane names with `listen::growing::CAPTURE_LANES`.
* `keep_growing` puts the lanes of the kept song on the same player.  It sets the store of the song, makes the lanes (`make_lanes`), makes a `MixFollower`, sets the status to `song_text`, and logs "listen: the capture is kept with the same player, N lanes".
* A file ends in `show_separated`: `take_live_end` drops the `LiveSong::File` and gives the carry, then `carry_across(carry, load_song)` makes a new player.  So the sound stops for a moment.  `show_separated` logs "separator: N stems in" at its start and "with the stems shown" at its end.
* `core.done` ends the growth in the separator's `onmessage`: `params.growing()` is false, and the ready count is the song's frames.  After the paused move, the reader has the `.wav` paths (`playback::Growth::paths`).
* `StemGrowth::new` (`app/src/listen/growing.rs`) turns on the log of `?checkreads=1` for each core.  So the reader of a file's live song logs its blocks already.
* `xtask/src/e2e/capture.rs` has the parts of `e2e capture-play` that read those lines: `BlockRead`, `block_read`, `past_the_edge`, `blocks_that_differ`, `SLICE_HASHES` and `kept_file`.  `ends_the_keep` and `shows_six_stems` match the log line of `keep_growing`.
* `e2e separate` (`xtask/src/e2e.rs`) separates a clip of 2 s, paused, at a chunk of 16,384 samples.  `long_song` makes a song of some minutes.
* TD-122 (`docs/tech-debt.md`) says that no test reads the off texts at the controls.  The highest number of an entry there is TD-129.

## Plan of work

### How the team works

The team leader wrote this plan, has it reviewed, and runs the review rounds.  One implementer (a `general-purpose` subagent) does the steps and the review fixes.  It starts no other agent.  Before each commit it runs `cargo run -p xtask -- check --tier commit` (GIT-2).  It commits signed (`git commit -S`), with the attribution lines that the team leader gives.  It never pushes.

Each new test fails first, on an assert.  For a test of a function that does not exist yet, first add the function with a body that gives an empty or default value.  A pin is a test of a behaviour that M5 keeps: it passes before and after.  For each pin, change the code in the working tree to show that the pin can fail.  Record the failure text in Progress.  Then restore the file.

No expected value of an existing assert changes, but for these: the text of the log line of the same player, and each assert of M4 that reads the new player at the end of a file's live song.  Progress names each.

The DRY rules of the parent plan apply ("Plan of work").  For M5:

* One end of a job of the storage path: `keep_growing_stems` leaves, and no second task moves stems.
* One function decides whether the same player stays, with one condition for a capture and a file.
* One function puts the lanes of the kept song on the same player.  It has two callers.
* `take_live_end` leaves: the one function of the end gives what M4 took from it.
* No guard has no real path.  When the plan names a branch, the implementer asks first which input reaches it.  With no real input, a test pins the fact and no branch is written.
* A name that serves a capture and a file does not name a capture.  A part that only a capture uses says so.
* The e2e helpers that a file's scenario shares with `capture-play` are called, not copied.

After a removal, search each doc and comment for the names and the words of the removed path, in the same commit.

A doc that a step makes wrong changes in that step's commit (DOC-1).  The implementer does not edit `CLAUDE.md`, `.claude/**` or the parent plan.  It gives each such change to the team leader as text.

No existing PNG of `app/tests/snapshots/`, no `threshold` and no `kittest.toml` changes.  No file of `engine/src` changes.  No message changes.  If a step seems to need one of these, the implementer stops and reports.

Each new function that compiles for wasm32 only gets `#[cfg_attr(mutants, mutants::skip)]`, as `.cargo/mutants.toml` asks.

### The design

* D1, one end of each job of the storage path.  `separation_stored` has one task for each job.  `keep_growing_stems` leaves.
  * One private helper gives the growing reader of the job that ends: the core whose reader pauses for the moves, the cut, and the link of a capture.  For a capture's job whose link has the session of the job, it gives `link.core`, the cut of the trim and the link.  For a job that ends while `self.growing` is a `LiveSong::File`, it gives that core, no cut and no link.  Else it gives none, and the move is `store::keep_stored_stems`.
  * The parts of a capture that stay in the task, each behind the link: the frames of the overviews are the frames of the cut; the task reads no stem lanes (the end's open reads the session); `link.set_kept()`; `end_growing_if_due`.
  * The order of a capture's parts stays: the move; the overviews, if the stems are kept; `set_kept`; the write of the inbox; `end_growing_if_due`.  Reason: `follow_capture` calls `end_growing_if_due` in each frame, and `Link::end_due` reads `kept`.  A `set_kept` before the overviews lets the end's open start with no overviews.
  * `reading_stems`, `placing_graphs` and the guard follow from "the task reads the stems", which is false for a capture.  A capture's job has no stem graphs (`job_for_graphs`).
  * `of_growing` leaves, and its one reader asks `job.is_capture()`.  Reason: the plan review found no real path where the two differ.  A capture's link drops only after the core failed, after `set_kept`, or with a job that ends with no stems.  The opens are off while a capture grows.  So `separation_stored` runs for a capture's job only with its link.  The implementer checks this first.  If a real input gives a capture's job with no link there, the field stays, with a capture's name, and a test pins that input.
* D2, one decision of the end.  One function of `StemApp` ends the growing song for its kept song, and says how (this plan calls it `take_growing_end`, with a result of three cases).
  * The cases: the song is not the end of the growing song; the same player stays; a new player is made.  The result is a `pub` type of `app/src/listen.rs`, as `Grows` and `Carried` are, and the pure condition below gives its last two cases.  So each case is made on each target, and the native build has no unused case.
  * The function gives "not the end" when `self.grows()` is not the kind of the caller.  So `Grows::No` needs no arm, and no caller gives it.
  * The caller names the kind of the end that it is, as a `listen::Grows`, with no new type: the open of the inbox is the end of a capture, and `show_separated` is the end of a file.  Reason: an open of another session can come while a file's live song shows.  That song can have the names of the live song, and each lane stored.  It is not the end.
  * A capture's end also needs `link.session() == self.session`, as today.  A file's end needs only that `self.growing` is a `LiveSong::File` (the parent, M4).
  * The function drops the growing state in the last two cases, as `take_growing_end` and `take_live_end` do today.
  * The same player stays on one condition, for each kind: the core did not fail, the lane names of the kept song equal those of the shown song, and each stem lane of the kept song is a stored lane.  The stem lanes are the lanes whose names are in `stem_protocol::STEMS`.  The condition is a pure function of `app/src/listen.rs` for each target, if the types allow it.
  * For a capture, the stored part is new.  The end's open reads each stem as a stored lane of its `.wav` file (`store::stem_paths`).  A stem comes in memory there only when its file is damaged (`store_meta::stem_lane_file`).  So the capture tests are the pins, and no new test of a capture is needed for this part.
  * `growing::CAPTURE_LANES` leaves production code.  If only tests use it, it moves to the tests.
  * `end_growing_if_due` serves only a capture: it takes a `Link`, and opens the capture.  It gets a capture's name in the commit of step 2.
  * `show_separated` compiles for each target, and the growing state is for wasm32 only.  On native, the answer is always "no growing song".  The `cfg` sits in one place, as in `take_live_end` today.
* D3, one function for the same player.  `keep_growing` gets a general name (this plan calls it `keep_on_player`) and two callers.
  * It does what it does today, but for the mix follower.  It makes no player and no `SharedParams`.  So mute, solo, the tempo, the loop, the playhead and the play state stay.
  * The mix follower.  Today `keep_growing` makes it with `MixRecipe::as_heard` of the kept controls.  That says that the mix lane shows the mix as heard.  But the mix lane shows the mix overview of the song: each lane at full volume, and each `DERIVED` lane off.  After a mute or a solo while the song grew, the follower then finds no difference, and the mix lane stays wrong until the next change of a control.  In `load_song_with` the same call is right, since the controls are new.  So on the same player, the follower starts with the recipe that the mix overview shows.  The follower then makes the mix as heard.  A capture has this fault today, and the one function repairs it for both.
  * One function of `app` gives that recipe: `MixRecipe::new` with 1.0 for each lane and 0.0 for each `DERIVED` lane.  `load_song_with` and `keep_on_player` both call it, so one source says what `make_lanes` drew.  `separation_input` and `classic_read_first` write the same rule inline today.  The implementer checks that each is the same rule; each that is calls the function, in the commit of step 2.  The native test: after `load_song` of a song with a `DERIVED` lane, the recipe that the follower shows equals `MixRecipe::as_heard` of the controls of the app.  The test makes no controls of its own.  `MixRecipe` is a type of `engine`, which does not change.
  * When `make_lanes` shows no mix, the follower is `MixFollower::unshown()`, as today, and makes the lane.  `store::stem_lanes` gives no mix overview when the overviews cannot be made, also with each stem stored.
  * Its log line names no capture: "song: kept with the same player, N lanes".  The same commit changes `ends_the_keep`, the text of its check and the lines of its tests in `xtask/src/e2e/capture.rs`.  `shows_six_stems` matches "kept with the same player, ", which the new line holds, so it does not change.
  * Its status is `song_text`, as today.  The caller of a file then puts "Separated into N stems in S s." before it, with the notes, as `show_separated` does after `load_song`.  No UI text is new.  After a load, the status also names the output device; after the same player it does not, as for a capture today.  A test reads the whole text.
* D4, the end of a file in `show_separated`.
  * After `with_original_files`, `show_separated` asks the function of D2.  For the same player, it calls `keep_on_player(separated)`.  `keep_on_player` stays for wasm32 only, as `keep_growing` is today, and that arm of `show_separated` has the `cfg`.  For a new player, it calls `carry_across` with the whole carry and `load_song`, as in M4.  For no growing song, it calls `carry_across` with `Carried::head_only`, as today.
  * The two log lines stay at their places: "separator: N stems in" and "with the stems shown".
  * The growth ended at `done`, and the ready count is the song's frames (`StemGrowth::done`).  The end sets no ready count (no new call of `set_ready`).
  * MEM-1.  The kept song takes the "original" of the live song (`with_original_files`).  `make_lanes` makes no mix for a song with a stored lane that is not derived (`sources_in_memory`).  Each stem of the kept song is stored, so the end on the same player makes no mix.  A test pins it for a source of several lanes in memory.
  * The reader of the kept song stays a reader of a growing song for the life of the song, as for a capture today.  It gets each lane's `File` again before each block, and logs the `?checkreads=1` lines after the end.  That is correct.  `docs/ARCHITECTURE.md` says so.
  * MEM-4.  The same reader stays, so no second read-ahead buffer exists at the end.  The test of M4 reads the high water at the end already.
  * A failed move.  `store::stem_lanes` reads a stem that did not move into memory, when the song is within the memory limit.  Then one stem lane is not stored, and the song opens with `load_song` and the whole carry.  With a song above the limit, the stems cannot be opened, and the restore of M4 runs.
* D5, the browser check: a new scenario, `e2e separate-play`.
  * Reason for a new scenario.  `e2e separate` has a clip of 2 s, a paused player and a chunk of 16,384 samples.  Its checks of the preview lines and of the memory read that run.  M5 needs a song longer than the run, that plays, at the default chunk, with `?checkreads=1`.  One scenario with both would have two clips and two runs of the model.
  * The song is `long_song` of 2 minutes.  The length is a constant, and its doc gives the reason of the next bullet.  The query is `checkreads=1`.  Chrome gets the arguments of `separate`.
  * A slow run.  The page logs "audio stats" only while it plays, and logs "playback: playing stopped" at the song's end.  If the separation runs at or under the speed of the song, the playhead is at the edge at `done`, and the play ends soon after.  So the scenario reads the playhead of the last "audio stats" line before the end line, of those from the open of the live song.  If it is within 15 s of the song's end, the run was too slow for the check of the end.  The scenario then fails with that reason in one line, not with "playing stopped".  On the M2 Pro the separation runs at about 2 times the speed of the song.
  * The clicks.  "Separate 6 stems" is before Play in the top bar (`StemApp::transport`), so `--separate-x` holds while the song plays; the implementer checks it on a screenshot.  `--play-x` was measured with no model loaded, and the model's controls move Play.  So the scenario clicks Play at `--play-x` before the drop of the model, and the song plays while the model loads.  The drop of the model changes no song and no player (`handle_drops`).  If a run of the implementer shows that the model load is near the length of the song, the order becomes model, Play, Separate.  The implementer then measures the x of Play with the model loaded, as a constant with its date, as `MODEL_LISTEN_X` of `xtask/src/e2e/capture.rs` is.
  * The run: drop the song, wait for "song kept in browser storage as session" (60 s), and take the session.  Click Play, and wait for a line that `played_a_second` takes (60 s), as `smoke` does.  Load the model with `drop_model`, `ends_the_model_load` and `model_loaded` (1,200 s, as in `separate`).  No seek is needed: the open of the live song puts a playhead past the edge at 0:00.  Click "Separate 6 stems".  Wait for "song: 7 lanes shown", the open of the live song.  Wait for "separator: 6 stems in", the end line.  Wait for "with the stems shown", which comes on each path of the end.  Wait for an "audio stats" line after it.
  * Each wait ends on a failure too, and has its seconds.  The waits for the open and for the end line also end on a page error (`is_page_error`) and on a line of `FALLBACK_LINES`; the end line has `MODEL_RUN_SECS`, as in `separate`.  The wait for "with the stems shown" ends on a page error (`holds_or_error`).  The wait for the last "audio stats" line also ends on "playback: playing stopped" (`stopped_at`).
  * The checks, each a pure function with a native test in `xtask`:
    * The job ran on the storage path, with no fallback (`no_fallback_check`).
    * From the click of Separate, the log has one "lanes shown" line (`one_open`).
    * From the click of Play to the "audio stats" line after the end line, the log has no "playback: playing stopped".  A stop before the open of the live song fails with its own reason in one line: the song ended before the stems could play.
    * The rule of a slow run and the check of the play through the end read only the "audio stats" lines from the open of the live song.
    * The rule of a slow run is judged first.  Then: the playhead of the first "audio stats" line after the end line is above that of the last one before it.  The note gives both values.
    * The line of the same player lies between the end line and "with the stems shown".
    * The reads to compare: each `checkreads:` line before the end line, with `growing true`, of a stem lane.  There is at least one for each stem.
    * None of them is past its playable edge (`past_the_edge`).
    * The SHA-256 of each equals that of the same bytes of `sessions/<session>/stems/<lane>.wav` after the end (`SLICE_HASHES`, `blocks_that_differ`).
    * The line of the same player names 7 lanes.
    * The checks that exist are called, not written again: `one_open`, `no_fallback_check` and `past_the_edge`.  New functions, each with a native test, are only these: the reads to compare, no stop in the window, the play through the end, the rule of a slow run, and the stem part of `kept_file`.
    * No page error.
  * The shared helpers stay in `xtask/src/e2e/capture.rs`, and the new scenario calls them.  `SLICE_HASHES` becomes `pub(super)` for that.  `kept_file` maps "original" to a capture's file, so its stem part becomes one function that both use.  The scenario is one new file, `xtask/src/e2e/separate_play.rs`, as the other scenarios with their own file.
  * The arms: `SCENARIOS`, `scenario_limit_secs` (the GPU limit), the dispatch, the module doc of `xtask/src/e2e.rs`, the usage text, `README.md` and `docs/references/local-browser-testing.md` ("The model").  Also a test of `xtask/tests/e2e_cli.rs` that the scenario fails before a browser starts, as for `capture-play`, with its name in the sentence of `docs/tech-debt.md` that lists those tests.  CI does not run it: it needs a GPU and the model.
  * Safari: one run with `--browser safari`.  If it cannot run, the reason goes to "Not verified".
* D6, the off texts at the controls (TD-122).  The parent asks for the test "if it is a small change".
  * The rule of "small": a wasm test that draws the top bar in at most two egui passes with one pointer event, and reads the hover text of the controls, with no new production code but a change of visibility, and no new harness.  The implementer gives it at most 60 minutes.
  * If it is small, the test lands, and TD-122 loses that part.  If it is not, no code lands, and TD-122 gets one sentence that says what the try found.
* D7, the debt of decision 3.  `docs/tech-debt.md` gets a new entry, with the first number above the highest one: the stems of the memory path do not play while the separation runs.  It names the parent's decision 3, what guards the path (the tests of the preview lanes), and the fix (a source type of the player for samples that grow).
* D8, the docs (DOC-1).  `docs/ARCHITECTURE.md`, "A growing song": the paragraph of the end of a file (the sentence "M5 of that plan removes the stop") and the paragraph of the end of a capture (`keep_growing`, the log line).  Also the sentence on MEM-4 of the paragraph of the restore ("each end replaces it again"): the end on the same player keeps the one buffer.  `README.md`: the scenario, and each sentence on the end of a separation that is now wrong.  The doc of `StemGrowth::new` names both scenarios.  The module docs of `app/src/listen/growing.rs` and `app/src/listen/web/tests/separating_file.rs`.
* D9, what M5 does not do.
  * No change of `engine/src`, `worker/`, `decoder/`, `writer/`, `protocol/` or a message.
  * No play of the stems on the memory path (decision 3).
  * No status text for an open that went stale at the start of a capture (the notes of M4): it is a product change, and no line of the M5 section asks for it.
  * The engine's read bound stays a number in an app test (finding 2-7 of M4): `engine/src` does not change in M5.

Each simpler form that this design does not take, with the proof:

* A general condition with no stored part, as a capture has today.  It fails for a file: a stem that did not move comes in memory, while the reader keeps its `.part` path (the parent, M5).
* The function of D2 with no kind from its caller.  See D2: an open of another session while a file's live song shows would keep the player.
* The check with the real model inside `e2e separate`.  See D5.

### Steps

Each step is one signed commit, or more.  Each leaves `cargo test -p app` and the wasm32 clippy line of `CLAUDE.md` green.  The wasm tests run with `cargo run -p xtask -- web-test --browser chrome <filter>` (`docs/references/local-browser-testing.md`).  The tests of a file's live song are in `app/src/listen/web/tests/separating_file.rs`, with the fake separation worker.

1. One end of a job of the storage path (D1).
   * Pins first: the tests of the end of a capture's job (`app/src/listen/web/tests/growing.rs`, `app/src/store.rs`) and `done_moves_the_stems_with_the_reader_paused_and_keeps_the_player_state`.  Name the test that covers each part of a capture: the cut, the overviews with the cut frames, `set_kept` and the end's open.  Show that each fails with the joined task less that part.  If a part has no test, write the pin first.
   * `of_growing` leaves, by D1.  The pin is the test of the end's open that comes first, as in a hidden tab (finding 2-1 of M3 of listen-along).  Name it, and show that it fails with the arm removed.
   * Then `keep_growing_stems` leaves.  `grep -c "fn keep_growing_stems" app/src/lib.rs` gives 0, and `grep -c "keep_stored_stems_paused(" app/src/lib.rs` gives 1.
2. The decision of the end and the same player, for a capture (D2, D3).  No behaviour of a file changes in this step.
   * Native tests first of the pure condition: equal names with each stem stored; other names; a stem in memory; a failed core.
   * In this step, the function of D2 serves only the open of the inbox.  It reads the capture's link, as today, and uses the pure condition with the names of the shown song.  It takes no kind yet: a parameter with one value is not written.  `keep_growing` gets its general name and its log line.  The matchers of `xtask/src/e2e/capture.rs` and their tests change in this commit.
   * Pins: the capture tests of the same player and of the fallback pass.  Their asserts of the log line change only in the text.  Show that one fails with a condition that is always false.
   * A native test first of the recipe function of D3.  `load_song_with` calls it in this step.
   * A wasm test first, of the mix follower: mute a stem of a growing capture before the end (the `between` hook of `end_around`).  After the end with the same player and the frames of the follower, the mix lane has the columns of the mix as heard.  It fails first with today's recipe.  It has control asserts, so it cannot pass with no run: the run reached the end with no early return of the harness, and the mix lane shows a mix before the follower runs.  If the harness of a capture gives the kept song no mix overview, the follower is `unshown` and the test cannot fail.  Then this test of a capture is not written, the test of step 3 covers the one function, and Progress says so.
   * A wasm pin: an open of another session whose song has the 7 names, each lane stored, while a file's live song shows.  The live state drops, and a new player is made.  Step 3 shows that it fails with a function that takes no kind.
   * `grep -rn "CAPTURE_LANES" app/src` finds no line outside test code.
3. The end of a file on the same player (D4).  The function of D2 gets the kind and its second caller here.  Show that the pin of step 2 fails with a function that takes no kind.  Wasm tests first, each through frames of the app:
   * After `done`: the `SharedParams` are those of before `done` (`Arc::ptr_eq`), the reader is the same.  `growing` is off, and `params.growing()` is false.  Each stem lane has the columns of its final overview.  A seek past the old edge fills a block with the bytes of the `.wav` file.
   * Mute, solo, the tempo, the loop, the playhead and the play state of before `done` stay.  The "original" stays muted.
   * With a stem muted before `done`: after `done` and the frames of the follower, the mix lane has the columns of the mix as heard.
   * The status is "Separated into 6 stems in S s." and the song text, with the notes.
   * A failed move, with a song within the memory limit.  The spy of the moves (`sf_spy_moves`) gets a way to reject one `move` or each `move`, so the `.part` file stays.  A removed `.part` file is the wrong case: the stems then cannot be opened, and the restore runs.  The stem comes in memory, the song opens with `load_song`, and the play state, the playhead and the loop are carried.  The test is written before the production change of this step, and passes there, so it is a pin: show that it fails with a condition that does not read the stored lanes.
   * With no mix overview of the kept song: the follower is `unshown`, and makes the mix lane.
   * `the_live_song_holds_one_read_ahead_buffer_at_a_time` asserts that the buffer of the live song is gone at the end.  On the same player that buffer stays, and the high water stays 1.  That assert and the doc of the test change here.
   * The asserts of M4 that read a new player at the end change to the same player.  Progress names each.
   * `take_live_end` leaves: `grep -c "fn take_live_end" app/src/lib.rs` gives 0.
   * The docs of the end (D8) are in this commit: `docs/ARCHITECTURE.md` and `README.md`.
4. Memory at the end on the same player (D4).
   * For a source of several lanes in memory, on the end with the same player: the columns of the mix lane are those of the mix overview of the kept song, so `make_lanes` made no mix.  `the_separated_song_shares_the_mix_of_the_live_song` still passes.
   * A pin of the condition as the guard of MEM-1 and MEM-4.  The input: the same source, each of the 6 moves rejected, the song within the memory limit.  Each stem then comes in memory, and `make_lanes` mixes them.  The end opens with `load_song`, which drops the live player and the reader first.  The "original" of the kept song is the mix of the live song (D4), and `show_separated` holds the old song across the load.  So inside `make_lanes` (`probe_lanes_for_test`), each channel of that mix has those holders and the test, and the live player holds it no more.  The probe reads the count (`Samples::handles`), as in `a_restore_drops_the_mix_of_the_live_song`.  The implementer records the number of the right path.  Show that it fails with the condition of D2 forced true: the count is then higher by the source of the live player.  One stem in memory does not show it: `sources_in_memory` gives none when a lane that is not derived is stored.
5. `e2e separate-play` (D5).
   * Native tests first of each new pure function, in `xtask`: the reads to compare, no stop in the window, the play through the end, the rule of a slow run, and the stem part of `kept_file`.  Each fails first with a stub.  `one_open`, `no_fallback_check` and `past_the_edge` exist, and are called.
   * The scenario and its arms.  The tests of `xtask` that list the scenarios pass.
   * Run it in Chrome with `--weights third_party/models/bs_roformer_sw.f16.safetensors`.  Record the counts of the reads, the times and the notes in Progress.
6. The off texts (D6) and the debt (D7).  Record the time that the try of D6 took.
7. The docs (D8) changed in the steps that made them wrong.  Here: `cargo run -p xtask -- docs-check` passes, and a search finds no doc and no comment that names a removed item.
8. The checks.  Record each result in Progress.
   * `cargo run -p xtask -- check --tier push`, and `cargo build -p xtask`.
   * `cargo run -p xtask -- web-test` in Chrome and in Safari.
   * `cargo run -p xtask -- e2e separate-play`, `separate`, `capture-separate`, `capture-play` and `capture-input` in Chrome, with the model file where the scenario takes it.
   * `cargo run -p xtask -- e2e memory-budget` one time in Chrome, with its numbers in Progress: it measures the page's growth to show the stems, through the changed end.
   * `cargo run -p xtask -- e2e separate-play --browser safari` one time.
   * The steps for the maintainer's check by hand, as text for the team leader.
9. `e2e memory-budget` follows the live song (option A of the orchestrator), and the scenarios that did not run.
   * First, account for each MB of the page's growth, from the code and from byte lines of a build that is not committed.  Stop if a part of more than 1 MB has no cause, or grows with the song.
   * `memory-budget` judges the page's growth in one window: from "as the separation starts" to "with the stems shown".  The 4-minute song grows at most `MAX_GROWTH_MB` more than the 1-minute song.  Each song has a fixed bound, with its proof from 3 whole runs.
   * Native tests first of each changed function, each failing with a stub.  No product file changes.
   * Run each scenario of `SCENARIOS` that did not run since M3, one time in Chrome.
10. The page's memory line gives the bytes, and `e2e memory-budget` reads them for the page's growth (the orchestrator, after review round 1).
   * One function of `app/src/lib.rs` writes each memory line of the page: whole MB, then the exact bytes in brackets.  No other product code changes.
   * One function of `xtask/src/e2e.rs` reads the bytes, and only `page_growth` calls it.  Each other reader of the line keeps the MB.
   * Set the fixed bound and the rule of the song length again, in bytes, from at least 3 whole runs.  Each has a proof and about 1.51 MB of headroom.
   * A faulty page with a second read-ahead buffer fails the fixed bound two times.
   * Native tests first, each failing with a stub: the line, its parser, each bound at its limit and the fault case.
   * The 3 mutants of `reads_that_differ` of review round 1 get their entries of `KNOWN_MISSED`.

### Acceptance

* `cargo test -p app` and `cargo test -p xtask` pass, with the native tests of steps 2 and 5, and with no changed PNG.
* `cargo run -p xtask -- web-test` passes in Chrome and in Safari, with the wasm tests of steps 1 to 4.  They cover the two wasm tests of "Acceptance" of the parent's M5 section.
* `e2e separate-play` passes in Chrome on this Mac's GPU.  The Safari run passes, or "Not verified" has its reason.
* `e2e separate`, `capture-separate`, `capture-play` and `capture-input` pass in Chrome.
* `e2e memory-budget` passes in Chrome with the model (step 9).  The page grows by at most 23,265,280 bytes to the stems shown, and by at most 1,769,472 bytes more for the 4-minute song (step 10).
* Each new test failed first on an assert, or is a pin that was shown to fail.  Progress names the failure text of each.
* No message and no engine change: `git diff e6e88aa --stat -- worker decoder writer protocol engine` is empty.
* One end: `grep -c "fn keep_growing_stems\|fn take_live_end" app/src/lib.rs` gives 0.
* No new flag: `StemApp` and `SeparationJob` have no new `bool` field.
* No new call of `set_ready`: `git diff e6e88aa -- app/src | grep '^+' | grep set_ready` finds nothing outside test code and comments.
* `git diff e6e88aa --stat -- app/tests/snapshots` shows no changed file.
* `cargo run -p xtask -- docs-check` and `cargo run -p xtask -- check --tier push` pass.

## Validation and acceptance

The commands of "Acceptance" above.  The review rounds follow decision 0024, through `/review-rounds e6e88aa <round> "<criteria>"`.  The criteria are the M5 section and the DRY rules of the parent plan, and this plan.

## Idempotence and recovery

Each step is a signed commit on `play-while-stemming-files`.  A session that resumes reads Progress below, then `git log e6e88aa..HEAD`.  M5 changes no message and no stored file.  A revert of its commits gives the tree of `e6e88aa`.

## Progress

* [x] Step 1: one end of a job of the storage path.  Done 2026-12-13.
  * `separation_stored` has one task for each job.  `StemApp::ending_reader` gives the growing reader of the job that ends, as an `EndingReader`: the core, the cut and the link of a capture.  `keep_growing_stems` and `of_growing` left.  The arm of `stored_stems_arrived` asks `job.is_capture()`.
  * `grep -c "fn keep_growing_stems" app/src/lib.rs` gives 0.  `grep -c "keep_stored_stems_paused(" app/src/lib.rs` gives 1.
  * The claim of D1 holds: `separation_stored` runs for a capture's job only with its link (Surprises).
  * Pins of the parts of a capture, each shown to fail with the joined task less that part.  Each ran in Chrome through `xtask web-test`.
    * The cut: `the_trim_cuts_the_stems_in_each_order` (`app/src/listen/web/tests/growing.rs`).  With `cut: None` for the paused move: "assertion `left == right` failed: StopThenDone: the header of bass", left `Some(310471)`, right `Some(88200)`.  `the_cut_writes_each_stem_header_whole_while_the_reader_pauses` (`app/src/store.rs`) covers the cut in `store`.
    * The overviews with the cut frames: no test covered this part.  With the frames of `done` for the overviews, `the_trim_cuts_the_stems_in_each_order` passed, since the end's open makes the overviews again.  The new pin is `done_of_a_trimmed_capture_makes_the_overviews_of_the_kept_frames` (`growing.rs`).  It reads `meta` after the task of `done`, with no stop and no end's open.  With the frames of `done`, it fails with "the overviews of the kept frames: None", from its `assert!`.
    * `set_kept`: `the_end_keeps_the_same_player_in_each_order`.  With no `set_kept`, it fails with "the end came: Separated "Tab capture 2026-11-29 10-00" into 6 stems in 2 s and kept them in this browser; open it from Storage to play them.", from the `assert!` of its harness.
    * The end's open from the task: `a_failed_open_at_the_end_says_why_also_with_no_frame_before_it` and `separate_stays_off_until_the_end_of_a_growing_song`.  With no `end_growing_if_due` in the task, each fails with "the end's open came", from the `assert!` of its harness.
    * The task reads no stem lanes of a capture: `the_end_keeps_the_same_player_in_each_order` and `the_trim_cuts_the_stems_in_each_order`.  With a `read` that does not ask for the link, each fails with "StopThenDone: the same SharedParams", from its `assert!`.  Three more tests of the end fail then.
  * The pin of the arm of `stored_stems_arrived`: `a_failed_cut_says_so_also_after_the_end`.  With the arm removed (`None if false`), it fails with "the status keeps the end's text "1 stems, 2.0 s at 44100 Hz" first: Stems not kept in browser storage: browser storage could not cut bass.wav to the kept song", from its `assert!`.
  * The pin of the paused move of a file: `done_moves_the_stems_with_the_reader_paused_and_keeps_the_player_state`.  With an `ending_reader` that gives none for a file: "assertion `left == right` failed: the reader pauses for each move", left 6 times `Some(false)`, right 6 times `Some(true)`.
  * With the code of the commit, in Chrome: the 167 wasm tests of `listen::` passed, the 52 tests of `separation_tests` passed, and the 40 tests of `store::tests` passed.
* [x] Step 2: the decision of the end and the same player, for a capture.  Done 2026-12-13.
  * `listen::GrowingEnd` is the result of three cases, for each target.  `GrowingEnd::of(failed, shown, kept)` is the pure condition, and gives the last two cases.  `StemApp::take_growing_end(kept)` serves the open of the inbox, reads the link of the capture, and takes no kind yet.  `keep_growing` is `StemApp::keep_on_player`, and logs "song: kept with the same player, N lanes".  `end_growing_if_due` is `open_capture_if_due`.
  * Native tests of the condition (`app/src/listen.rs`).  Each failed first with a stub body of `GrowingEnd::of`.
    * `the_same_player_stays_for_equal_names_with_each_stem_stored`, with a stub that gives `NewPlayer`: "assertion `left == right` failed", left `NewPlayer`, right `SamePlayer`.
    * With a stub that gives `SamePlayer`, each of the next three: "assertion `left == right` failed", left `SamePlayer`, right `NewPlayer`.  `other_lane_names_give_a_new_player` adds ": the kept song has one lane more".  `a_stem_in_memory_gives_a_new_player` adds ": bass in memory".  `a_failed_core_gives_a_new_player` adds no text.
    * Each term of the real condition was removed in turn.  With no failed term, `a_failed_core_gives_a_new_player` fails.  With no names term, `other_lane_names_give_a_new_player` fails.  With no stored term, `a_stem_in_memory_gives_a_new_player` fails.  Each text is that of the stub `SamePlayer`.
  * The recipe function is `sources_recipe(song)` (`app/src/lib.rs`).  `load_song_with` and `keep_on_player` call it.  `separation_input` and `classic_read_first` had the same rule inline, and each calls it now.
    * `the_follower_of_a_loaded_song_shows_the_mix_as_heard` (`app/src/lib.rs`, native) failed first with a stub that gives 1.0 for each lane: "assertion `left == right` failed", left `Some(MixRecipe { gains: [1.0, 1.0, 1.0] })`, right `Some(MixRecipe { gains: [1.0, 0.0, 0.0] })`.
  * `the_mix_lane_follows_a_mute_of_before_the_end` (`app/src/listen/web/tests/growing.rs`, wasm).  The `between` hook mutes the piano.  The harness of a capture gives the kept song a mix overview, so the test is written.  Its controls: the same `SharedParams`, the mute stays, the mix lane has columns before the follower runs, and the columns change.  It failed first with the recipe of before (`MixRecipe::as_heard` of the kept controls): "assertion `left == right` failed: the follower starts with the mix of the sources", left `Some([1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0])`, right `Some([1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0])`.  With the code of the commit, the mix lane has the exact columns of the mix of the 5 other stems.
  * Pins:
    * The capture tests of the same player and of the fallback pass with no change of an assert: no wasm test of `app` reads the log line.  `the_end_keeps_the_same_player_in_each_order` was shown to fail with a condition that is always false: "assertion `left == right` failed: StopThenDone: no open after the click", left 2, right 1.
    * `an_open_of_another_session_is_not_the_end_of_the_live_song` (`app/src/listen/web/tests/separating_file.rs`): new, and passes.  Step 3 shows that it fails with a function that takes no kind.
  * `xtask/src/e2e/capture.rs`: `ends_the_keep` matches "song: kept with the same player".  The text of its check is "the song is kept with the same player".  The lines of the tests have the new text.  With the new lines and the matcher of before, `the_checks_of_capture_play_pass_only_a_clean_run` failed with "assertion failed: ends_the_keep("song: kept with the same player, 7 lanes")".
  * `growing::CAPTURE_LANES` is a constant of `app/src/listen/web/tests/growing.rs`.  `grep -rn "CAPTURE_LANES" app/src` finds only lines of `app/src/listen/web/tests/`.
  * `docs/ARCHITECTURE.md`, "A growing song": the paragraph of the end of a capture has the one condition, `keep_on_player`, the recipe of the follower and the new log line.
  * With the code of the commit: `cargo test -p app --lib` passed, 310 tests.  In Chrome, the 169 wasm tests of `listen::` passed, the 52 tests of `separation_tests`, the 7 tests whose name holds "classic", and the 30 tests of `playback_tests`.
* [x] Step 3: the end of a file on the same player.  Done 2026-12-13.
  * `StemApp::take_growing_end(kind, kept)` takes the kind of the end from its caller, and compiles for each target.  `show_separated` asks it with `listen::Grows::File`, and the open of the inbox with `listen::Grows::Capture`.  For the same player, `show_separated` calls `keep_on_player`.  For a new player, it carries the whole state across `load_song`.  With no growing song, it carries only the playhead.  `take_live_end` left: `grep -c "fn take_live_end" app/src/lib.rs` gives 0.
  * The pin of step 2, `an_open_of_another_session_is_not_the_end_of_the_live_song`, was shown to fail with a function that does not read the kind: "the song has a new player", from its `assert!`.
  * New wasm tests (`app/src/listen/web/tests/separating_file.rs`), each through frames of the app.  Each ran first on the code of step 2, with the tests in place.
    * `done_keeps_the_player_and_the_reader_of_the_live_song` failed first with "the SharedParams of before done", from its `assert!`.  It reads the same `SharedParams` and the same reader, `growing` off, the ready count, mute, solo, the tempo, the loop, the playhead, the play state, and the muted "original".  It reads the columns of each stem lane against its final overview.  After a seek past the old edge, it reads a block of each stem against the bytes of its `.wav` file.
    * `the_mix_lane_follows_a_mute_of_before_done` failed first with "assertion `left == right` failed: the follower shows the mix as heard", left `Some([1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0])`, right `Some([1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0])`.
    * `the_status_of_the_end_on_the_same_player_names_the_stems_and_the_song` failed first with "OneInMemory: the control: the same player", from its `assert!`.  It reads the whole status for a song with an "original" and for a song with none, which has the note of that.
    * `the_follower_makes_the_mix_lane_when_the_kept_song_has_no_mix_overview` failed first with "the control: the same player", from its `assert!`.  With a `keep_on_player` that always makes a follower that shows a mix, it fails with "assertion `left == right` failed: the mix lane starts empty and unshown", left `(Some([1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0]), 0)`, right `(None, 0)`.
  * The pin of a failed move: `a_failed_move_opens_the_separated_song_with_a_new_player`.  `sf_spy_moves` takes the names of the files whose move it rejects.  The move of the piano is rejected, so its `.part` file stays and the piano comes in memory.  It passed on the code of step 2.  With a condition that does not read the stored lanes, it fails with "the song has a new player", from its `assert!`.
  * The asserts of M4 that changed, each in `separating_file.rs`:
    * `done_moves_the_stems_with_the_reader_paused_and_keeps_the_player_state`: "the separated song has a new player" is now "the separated song has the player of the live song".  Its assert of the carried state left: the new test of `done` reads the state on the same player.
    * `the_live_song_holds_one_read_ahead_buffer_at_a_time`: "the buffer of the live song is gone" at the end is now "the end keeps the buffer of the live song".  The high water at the end stays that of one buffer.  Its doc says so.
  * The docs of D8: `docs/ARCHITECTURE.md` ("A growing song": the end of a file, the sentence on MEM-4, the kind of the end) and `README.md`.  The module docs of `growing.rs` and `separating_file.rs` name M5.
  * With the code of the commit: `cargo test -p app` passed, with 310 tests of the lib.  The wasm32 clippy line of `app` passed.  In Chrome, the 174 wasm tests of `listen::` passed, and the 52 tests of `separation_tests`.
* [x] Step 4: memory at the end on the same player.  Done 2026-12-13.  Test code only (`app/src/listen/web/tests/separating_file.rs`).
  * `the_end_on_the_same_player_makes_no_mix`: a pin, for a source of two lanes in memory.  The mix lane has the columns of the mix overview of the separated song, which is the mix of the 6 stems.  Shown to fail with a `sources_in_memory` that gives the lanes in memory beside stored lanes: "the mix lane has the columns of the mix overview", from its `assert!`.  `the_separated_song_shares_the_mix_of_the_live_song` still passes.
  * `an_end_with_each_stem_in_memory_drops_the_live_player_before_the_mix`: a pin of the condition as the guard of MEM-1 and MEM-4.  The source has two lanes in memory, the spy rejects each of the 6 moves, and each stem comes in memory.  The probe of `make_lanes` reads `Samples::handles` of each channel of the mix of the live song.
    * The number of the right path is 3 for each channel: the live song that `show_separated` holds, the separated song and the test.  While the live song plays, it is 3 too: the song, its player and the test.
    * Shown to fail with the condition of D2 forced true.  The text is "assertion `left == right` failed: the holders of each channel of the mix, live and while the lanes are made", left `((3, 3), Some((4, 4)))`, right `((3, 3), Some((3, 3)))`.  The count is higher by the source of the live player.
  * With the code of the commit, the 34 tests of `separating_file` passed in Chrome.
* [x] Step 5: `e2e separate-play`.  Done 2026-12-13.
  * The scenario is `xtask/src/e2e/separate_play.rs`.  Its arms: `SCENARIOS`, `scenario_limit_secs` (the GPU limit), the dispatch, the module doc of `xtask/src/e2e.rs`, `README.md`, `docs/references/local-browser-testing.md` and `docs/tech-debt.md`.  `docs/ARCHITECTURE.md` ("A growing song") and the docs of `StemGrowth::new` and `check_read_line` name it.
  * It calls the helpers that exist: `open_song`, `drop_model`, `long_song`, `no_fallback_check`, `played_a_second`, `audio_stats`, `holds_or_error`, `one_open`, `past_the_edge`, `block_read`, `stopped_at`, `session_of`, `ends_the_model_load` and `model_loaded`.
  * Shared parts of `xtask/src/e2e/capture.rs`: `stem_file` (the stem part of `kept_file`), `reads_that_differ` (the hashes of the kept bytes and `blocks_that_differ`), `SAME_PLAYER_LINE` and `CHECK_READS_QUERY` (it was `PLAY_QUERY`).  `run_play` calls `reads_that_differ` too.  `GPU_AUDIO_ARGS` of `xtask/src/e2e.rs` holds Chrome's two flags of `separate`, `memory-budget` and `perf`.
  * Native tests of `xtask`, each failed first with a stub body.
    * `the_reads_to_compare_are_of_each_stem_while_the_song_grew`: "assertion `left == right` failed: no original, and no read after done", left `[]`, right the 6 stems.
    * `the_play_goes_through_the_end_only_with_a_higher_playhead_and_no_stop`: "assertion `left == right` failed", left `Ok("")`, right `Ok("the play goes on through the end of the separation: the playhead goes from 2000000 to 2090000")`.
    * `a_stop_in_the_window_fails_with_the_reason_of_its_place`: "assertion `left == right` failed", left `Ok("")`, right `Err("the song ended before the stems could play: playback stopped at frame 5292000 before the open of the live song")`.
    * `a_slow_run_fails_with_its_own_reason`: "assertion `left == right` failed", left `Ok("")`, right `Err("the run was too slow for the check of the end: at the end of the separation, the playhead was at frame 5000000 of 5292000, within 15 s of the song's end")`.
    * `a_run_is_slow_with_the_playhead_within_15_s_of_the_songs_end`: "assertion failed: slow_run(4_630_500.0)".
    * `the_first_stop_gives_its_frame`: "assertion `left == right` failed: the first of two", left `None`, right `Some(7.0)`.
    * `a_wait_of_the_storage_path_ends_on_its_line_an_error_or_a_fallback`: "assertion failed: holds_or_fails("x: song: 7 lanes shown", OPEN_LINE)".
    * `the_place_of_a_line_is_its_first_at_or_after_the_start`: "assertion `left == right` failed", left `None`, right `Some(1)`.
    * `only_an_audio_stats_line_has_a_playhead`: "assertion failed: has_a_playhead(&stats(44_100))".
    * `the_reads_of_capture_play_are_read_and_checked` (the stem part of `kept_file`), with a stub `stem_file`: "assertion `left == right` failed", left `""`, right `"sessions/17/stems/bass.wav"`.
    * `separate_play_has_the_model_limit_its_query_and_its_song`, before the arms: "assertion failed: SCENARIOS.contains(&"separate-play")".
    * `separate_play_with_no_driver_fails_before_a_browser_starts` (`xtask/tests/e2e_cli.rs`), before the arms: "separate-play fails on the driver: Error: unknown scenario separate-play".
  * `cargo test -p xtask` passed with the code of the commit: 882 tests of the lib, and 24 of `e2e_cli`.
  * Three runs in Chrome 158 on the M2 Pro, with the f16 model file.  Each passed, with each check.  The model loaded in 34 s in each new profile, with its calibration.  The song played from 0:01 to about 0:44 before the live song opened.

    | Run | Reads compared | Reads that differ | Separation | Playhead before the end line | Playhead after it |
    | - | - | - | - | - | - |
    | 1 | 600 | 0 | 70.0 s | 2,782,447 | 2,871,535 |
    | 2 | 600 | 0 | 69.9 s | 2,702,575 | 2,791,663 |
    | 3 | 600 | 0 | 70.0 s | 2,788,847 | 2,874,863 |

  * The 600 reads are 100 blocks of each of the 6 stems.  No read was past its playable edge.  Each run had one "lanes shown" line from the click, no fallback line and no page error.  The line of the same player named 7 lanes, between the end line and "with the stems shown".
  * The rule of a slow run: the playhead was near 1:03 of 2:00 at the end of the separation, about 57 s before the song's end.  The rule starts at frame 4,630,500 (1:45).  The model ran at 1.7 times the speed of the song.
  * The compare can fail.  With each read compared with the file of the bass, in the working tree only, a run failed: "each block of a stem that was read before the end equals the stem file at its place: 500 of 600 differ".
  * The click of "Separate 6 stems" at `--separate-x` holds while the song plays (the screenshots `separate_play_model` and `separate_play_live`).  The order stays Play, model, Separate.
* [x] Step 6: the off texts and the debt.  Done 2026-12-13.
  * D6: the test landed.  It is `the_controls_that_a_growing_song_turns_off_show_its_off_text` (`app/src/listen/web/tests/separating_file.rs`), with two test helpers, `texts_of` and `hover_text`.  The try took about 10 minutes, with the runs that show the failures.
  * The measure against the rule of "small": one pointer event for each control, no production code, no change of visibility, and no new harness.  It takes three egui passes for each control, not two (Decision log).
  * It reads "Separate 6 stems" and the save of the mix lane for a file.  It reads "Open song…", "Demo song" and the save of the mix lane for a capture.  The top bar of a capture shows the progress of the separation, so it has no "Separate 6 stems" to read.
  * It is a pin, shown to fail with each call removed, in Chrome.
    * With no `on_disabled_hover_text` in `separator_controls`: "assertion `left == right` failed: Separate 6 stems of a file", left `[]`, right `["Wait for the end of the separation."]`.
    * With none in `save_menu`: "assertion `left == right` failed: Save of a file", with the same values.
    * With none at "Open song…" in `transport`: "assertion `left == right` failed: Open song… of a capture", left `[]`, right `["Wait for the end of listening."]`.
    * With none at "Demo song": "assertion `left == right` failed: Demo song of a capture", with the same values.
  * TD-122 lost the part of the off texts.  It keeps the call of the Play gate: Play is off only for a capture with no live stems, which needs the setup of the input tests.
  * D7: TD-130 is the debt of decision 3, under "Known breaches".  It names the tests of the preview lanes of the memory path, and the fix.
* [x] Step 7: the docs.  Done 2026-12-13.
  * Each doc of D8 changed in the step that made it wrong.  Steps 2 and 3: `docs/ARCHITECTURE.md` ("A growing song": the end of a capture, the end of a file, the sentence on MEM-4), `README.md`, and the module docs of `growing.rs` and `separating_file.rs`.  Step 5: the scenario in `README.md`, `docs/references/local-browser-testing.md`, `docs/ARCHITECTURE.md` and `docs/tech-debt.md`, and the docs of `StemGrowth::new` and `check_read_line`.  Step 6: TD-122 and TD-130.
  * `cargo run -p xtask -- docs-check` passed at `9e5d332`.
  * A search of the code, the docs and the comments found no name of a removed item, outside the plans and the review logs.  The names: `keep_growing_stems`, `keep_growing`, `take_live_end`, `of_growing`, `end_growing_if_due`, `PLAY_QUERY`, "the capture is kept with the same player", "removes the stop" and "each end replaces it again".  `CAPTURE_LANES` is only in `app/src/listen/web/tests/`.
  * `CLAUDE.md` and `.claude/rules/` need no change: neither lists the scenarios of `e2e` by name, but for those that write messages by hand, and `separate-play` writes none.
* [x] Step 8: the checks.  Done 2026-12-13, but for `e2e memory-budget`, which failed (below).
  * Each check ran on the code of `9e5d332`, the last commit that changes code.  The commits after it change only this plan.  The page was built first with `(cd app && trunk build --release)`.
  * `cargo run -p xtask -- check --tier push`: passed, 12 lines in 557 s.  It ran with no `STEMYLA_PERF_WEIGHTS`, so the perf gate did not run.  It also skipped the GPU test line, since the paths change no GPU code.  `cargo build -p xtask`: passed.
  * `cargo run -p xtask -- web-test --browser chrome` (Chrome 158): passed, each of the 6 crates.  `app` had 471 tests in its lib, and `stem-worker` 135.
  * `cargo run -p xtask -- web-test --browser safari` (Safari 27.2): passed, each of the 6 crates, with the same counts.  In Safari, the tests that need a running audio context skip (`docs/references/local-browser-testing.md`, "Known local failures").
  * The e2e scenarios in Chrome 158 on the M2 Pro, with the f16 model file:
    * `separate-play`: passed, 11 checks.  600 reads compared, 0 differ.  The separation took 70.1 s.  The playhead went from 2,788,847 to 2,877,935 across the end.
    * `separate`: passed, 10 checks.  Its clip of 2 s also ends on the same player: the log has "song: kept with the same player, 7 lanes".
    * `capture-separate`: passed, 19 checks.
    * `capture-play`: passed, 18 checks.  The stems started 21.0 s after the first sound.  "Go live" left a lag of 18.8 s.  742 reads compared, 0 differ.
    * `capture-input`: passed, 10 checks.
    * `memory-budget`: FAILED on the song of 1 minute, so the song of 4 minutes did not run.  The text: "memory-budget-1 FAILED: the page grew by Some(22.0) MB during the separation, at most 4 MB".  Each other check of that song passed.  Its numbers: page wasm 15 MB at the start of the separation, 37 MB at its end, and 37 MB with the stems shown.  The page grew by 0 MB to show the stems.  The worker grew by 55 MB.  The peaks: page wasm 37 MB, worker wasm 86 MB, decoder wasm 6 MB, GPU live 630 MB, tab total 760 MB of at most 943 MB.
  * The cause of the failure of `memory-budget` is not a fault of M5, and no step of M5 changes it (Surprises).  The check is not changed here: it is a sensor of MEM-4, and the plan does not name it.  The team leader decides.
  * `cargo run -p xtask -- e2e separate-play --browser safari` (Safari 27.2), one time: passed, 11 checks.  912 reads compared, 0 differ.  The separation took 112.6 s.  The playhead went from 4,435,183 to 4,524,271 across the end.  The rule of a slow run starts at 4,630,500, so the margin was 4.4 s (Surprises).
  * The commands of "Acceptance": `git diff e6e88aa --stat -- worker decoder writer protocol engine` is empty.  `grep -c "fn keep_growing_stems\|fn take_live_end" app/src/lib.rs` gives 0.  The diff of `app/src` adds no line with `set_ready`, and no `bool` field.  `git diff e6e88aa --stat -- app/tests/snapshots` is empty.
  * The steps of the maintainer's check by hand went to the team leader as text.
  * Not verified: the song of 4 minutes of `e2e memory-budget`, with its check of the growth to show the stems.  The perf gate.  The sound itself: no automated check listens.
* [x] Step 9: `e2e memory-budget` follows the live song.  Done 2026-12-13.  The page's code does not change.
  * The buffers, from the code (`engine/src/readahead.rs`, `app/src/playback.rs`).  A block is 32,768 frames.  An f32 lane takes 262,144 bytes of a slot, and a 16-bit lane 131,072 bytes.  Each buffer has 24 slots: 16 ahead and 8 for the loop.
    * The song before the click has 1 f32 lane (`mix.f32`): 262,144 bytes a slot, 6,291,456 bytes in all (6.29 MB, 6 MiB).
    * The live song has 6 16-bit stems and the f32 "original": 1,048,576 bytes a slot, 25,165,824 bytes in all (25.17 MB, 24 MiB).
    * The page's "MB" is 10^6 bytes (`separator::page_wasm_mb`).  The lines show whole MB.
  * The code alone left 3 MB with no cause: 25.17 - 6.29 = 18.87 MB against the 22 MB measured.  So a build with byte lines measured each part (Chrome 158, M2 Pro, f16 weights).  The lines were in the working tree only, at HEAD and in a worktree of `4ef67de`.
  * The account at HEAD, the 1-minute song, in bytes.  The start of the separation: 15,466,496.  The end: 36,962,304.  The growth: 21,495,808 (21.50 MB), which the lines show as 22 MB.
    * The drop of the old player and of the old reader: 0.  WebAssembly memory does not shrink.
    * `make_lanes`: 0.
    * The new read-ahead buffer: 16,449,536.  That is 25,165,824 less 8,716,288 of free heap: the 6,291,456 of the old buffer, and 2,424,832 more.
    * `Player::with_sources`: 1,310,720.
    * The first frame of the 7 lanes: 1,179,648.
    * The frames from there to the end of the separation: 2,555,904, in 4 steps.
    * `keep_on_player` with its `make_lanes`, and the overviews at the end: 0.
    * The sum is 21,495,808.  Each byte has a place in the code.  Two places had no named data in step 9: the first frame of the 7 lanes, and the frames from there.  Review round 1 named the data (below).
  * The account of before M4 (`4ef67de`), the 1-minute song.  The start: 15,466,496.
    * The frames of the separation: 2,490,368.  The lines show it as 3 MB (2 MB in the run of step 8).
    * The new read-ahead buffer, after the end: 14,417,920.  That is 25,165,824 less 10,747,904 of free heap.
    * `Player::with_sources`: 1,310,720.  The line "with the stems shown" comes here, at 33,685,504 (34 MB).  So the lines gave 18 MB: 2 or 3 during the separation, and 16 to show the stems.
    * The first frame after that line: 3,473,408.  The page then holds 37,158,912 bytes.  No line of the scenario showed this part.
    * The sum is 21,692,416 (21.69 MB).
  * The 3 MB between the totals of the lines (37 MB against 34 MB) is that first frame.  Before M4 it came after the last line.  Now the live song draws its first frame inside the window.  The real totals are 36,962,304 bytes at HEAD and 37,158,912 before M4: 196,608 bytes less at HEAD.
  * The 4-minute song at HEAD, with one run for each length: from 15,269,888 to 37,027,840, a growth of 21,757,952 bytes.  The growth of the window is 262,144 bytes more than for 1 minute.  The end totals are 65,536 bytes apart.  Its frames of the separation took 2,949,120 bytes, 393,216 more than for 1 minute.  The page stayed flat for the last 14 s.  Before M4, the two end totals were equal, at 37,158,912 bytes.  Review round 1 measured the data of those frames (below).  The view's width bounds it, and its meshes at the end have the same size for both songs.
  * Not named in step 9: which data takes the frames of the separation, and the first frame.  Both parts are in the page of before M4.  The frames of the separation took 2,555,904 bytes at HEAD and 2,490,368 before M4.  The first frame took 1,179,648 bytes at HEAD and 3,473,408 before M4.  The first frame plus the new buffer is 17.63 MB at HEAD against 17.89 MB before M4.  Review round 1 named the data (below).
  * The changed check (`xtask/src/e2e.rs`).  `page_growth` gives the growth from the start of the separation to the stems shown.  `page_growth_check` holds it to `PAGE_GROWTH_MB`, 25 MB.  `page_song_growth_check` holds the 4-minute song to `MAX_GROWTH_MB` more than the 1-minute song.  `growth_check`, `shown_growth` and `shown_growth_check` left.  `MAX_GROWTH_MB`, `TAB_BUDGET_MB` and each check of the worker did not change.
  * The bound of 25 MB: the measured 22 MB, plus half of the sum of the noise (1 MB, since the lines show whole MB) and the smallest fault (6.29 MB, a buffer of one f32 lane that stays).  22 + 3.65 = 25.65, rounded down.  The doc of `PAGE_GROWTH_MB` has the proof.
  * No other scenario called `growth_check`, `page_growth`, `shown_growth` or `shown_growth_check`.  `separate` and `perf` read no growth of the page: `separate` calls `no_mix_write_check`, and `perf` waits for the line "with the stems shown".  `old-session` keeps its own check with `MAX_GROWTH_MB`.
  * Native tests of `xtask`, each failed first.
    * `the_page_growth_is_the_stems_shown_less_the_start`, with the window of before: "assertion `left == right` failed: no mix write: from the start", left `Some(2.0)`, right `Some(600.0)`.
    * `the_worker_growth_is_its_end_less_its_start`, with the window of before: "assertion `left == right` failed: from before the mix write", left `Some(12.0)`, right `Some(610.0)`.
    * `the_page_growth_to_the_stems_shown_has_a_fixed_bound`, with a stub that passes each growth: "assertion failed: !page_growth_check(Some(PAGE_GROWTH_MB + 0.1)).0".
    * `the_page_does_not_grow_with_the_song_to_the_stems_shown`, with the window of before: "assertion `left == right` failed", left `(Some(21.0), Some(25.0))`, right `(Some(22.0), Some(26.0))`.  With the new window and a stub that passes each pair: "assertion failed: !page_song_growth_check(short, read_back).0".
    * `cargo test -p xtask` passed with the code of the commit: 883 tests of the lib.
  * What each check of the page catches.  `page_song_growth_check`: a read-back of the stems, or each buffer that follows the song's length, such as a mix made at the end.  `page_growth_check`: a second read-ahead buffer, for example a new buffer at the end beside that of the live song.  That fault is the same for each song, so the first check does not see it.
  * Three whole runs of `e2e memory-budget` in Chrome 158 on the M2 Pro, with the f16 model file.  Each passed, with each check.  The page values are in MB, for the 1-minute song and then the 4-minute song.

    | Run | Start | End | Shown | Growth of the window | Peak of the page | Tab total |
    | - | - | - | - | - | - | - |
    | 1 | 15, 15 | 37, 37 | 37, 37 | 22, 22 | 37, 37 | 760, 760 |
    | 2 | 15, 15 | 37, 37 | 37, 37 | 22, 22 | 37, 37 | 760, 760 |
    | 3 | 16, 15 | 37, 37 | 37, 37 | 21, 22 | 37, 37 | 760, 760 |

  * In each run, for each song: the worker grew by 55 MB, with a peak of 86 MB.  The decoder's peak was 6 MB, and the GPU held 630 MB.  The tab total had a margin of 183 MB under 943 MB.  The page and the decode worker grew by 0 MB during the open.
  * The runs used the functions of the commit.  The doc comments changed after them.
  * `docs/invariants.md` (MEM-4, "Enforced by") and the module doc of `xtask/src/e2e.rs` state the new window and the bound.  No other doc stated the old check.  `CLAUDE.md` and `.claude/` do not state it.
  * The code of step 9 is commit `218557d`.  The checks below ran on it.
  * The scenarios that did not run since M3, each one time in Chrome 158 on the M2 Pro, with the page of `218557d`.  Each passed at its first run, with no failed check.  The seconds are those of the whole command.

    | Scenario | Options | Result | Seconds |
    | - | - | - | - |
    | `smoke` | none | passed | 12 |
    | `decode` | none | passed | 11 |
    | `playback` | none | passed | 24 |
    | `old-session` | none | passed | 18 |
    | `audio-resume` | none | passed | 10 |
    | `capture` | none | passed | 26 |
    | `storage` | `--weights` | passed | 214 |
    | `flac` | none | passed | 15 |
    | `touch` | none | passed | 8 |
    | `save` | none | passed | 230 |
    | `bench` | none | passed | 53 |
    | `selftest` | `--weights`, the default `--selftest-dir` | passed | 38 |
    | `worker-check` | `--weights`, `--reference third_party/roformer/web` | passed | 37 |
    | `stored-stems` | `--weights` | passed | 11 |
    | `weights` | `--weights` | passed | 476 |
    | `perf` | `--weights`, one run | passed | 78 |

  * Notes of those runs.  `worker-check`: the worst stem was 114.6 dB against the mix.  `weights`: the f32 stems had the six hashes of the set "Apple M2 Pro".  `perf`: the chunk lower quartile was 3.44 s against a baseline of 3.43 s, with a bound of 3.77 s.  Its baseline is of Chrome 157.
  * Not checked in those runs: `stored-stems` ran with no `--hashes`, so it compared its two paths but no known hashes.  No file of this Mac holds hashes for it.  `selftest` ran its default, the stages with `mm=s64`, not the full chunk.
  * `cargo run -p xtask -- check --tier push` on `218557d`: passed, 12 lines in 540 s.  It ran with no `STEMYLA_PERF_WEIGHTS`, so its perf gate did not run.  `cargo build -p xtask`: passed.
  * Not verified in step 9: `e2e memory-budget` in Safari.  The bound of 25 MB has its proof from Chrome only.
* [x] Review round 1.  Done 2026-12-13.  One commit, "review round 1 fixes", holds each fix.  Under `app/src`, only one comment changed.
  * 1-1 (significant), the data of the two parts of step 9 that had a place and no named data.  Both parts have a named data now, with a measure.
    * The measure.  A page with a counting wrapper around its global allocator ran in Chrome 158 on the M2 Pro, with the f16 weights.  The wrapper counted the live bytes of the heap.  It took the call stack of each block of 16 KiB or more, and of each allocation that grew the WebAssembly memory.  At each high water of the live bytes, it kept the live bytes of each kind of block.  The page was built in a worktree, with no `wasm-opt`, so the stacks had names.  No measure code is committed.
    * The runs: `e2e separate` (the clip of 2 s) two times, and `e2e memory-budget` one time, with both songs.  The page with the measure had the bytes of step 9 for the 1-minute song.  They are 15,466,496 at the start of the separation, and 36,962,304 at its end.
    * The data of both parts is the paint data that egui makes for each frame.  It has two kinds.
      * The meshes: the vertex and index vectors that `epaint::tessellator::stroke_and_fill_path` fills, from `Tessellator::tessellate_line_segment`.  The line segments are those of the waveforms (`draw_wave` and `listen::paint_growing_lane`).  egui frees the meshes after each frame.
      * The shape lists: the vector of the shapes of a layer, which `Painter::add` fills from `paint_lane_wave`.  `GraphicLayers::drain` copies it for the frame in `Context::end_pass`.
    * The 1-minute song.  The table gives the live bytes at the high water of the heap, at the start of the separation and at its end.

      | Kind of block | Start | End | More |
      | - | - | - | - |
      | The read-ahead buffer (`ReadAhead::with_slots`) | 6,291,456 | 25,165,824 | 18,874,368 |
      | The meshes | 1,702,400 | 3,138,560 | 1,436,160 |
      | The shape lists | 277,272 | 1,103,400 | 826,128 |
      | The stretcher of the player | 830,280 | 830,280 | 0 |
      | The font atlas of egui | 2,097,152 | 2,097,152 | 0 |
      | The columns of the lanes (`make_lanes`) | 65,536 | 65,536 | 0 |
      | Other blocks of 16 KiB or more | 295,432 | 537,624 | 242,192 |
      | Blocks under 16 KiB | 390,524 | 511,911 | 121,387 |
      | The sum | 11,950,052 | 33,450,287 | 21,500,235 |

    * The WebAssembly memory grew by 21,495,808 bytes between the same two lines.  So the growth of the page is the growth of the high water of the live heap, to 4,427 bytes.
    * The places of step 9 and the data.  The first frame, the frames from there and `Player::with_sources` took 5,046,272 bytes of new memory.  The new buffer took 2,424,832 bytes of free heap.  That heap was free at the open because the open runs before the paint of its frame.  Between two frames, the live bytes were 1,935,599 under the high water at the start.  So the next frames needed new memory for their paint data.  The player's stretcher has the same size before and after.  The difference, 2,621,440 bytes, is the meshes, the shape lists and the two last kinds of the table (2,625,867 bytes).
    * The steps.  The waveform of a growing lane has one line segment for each pixel column of its separated part (`wave_pixels`).  So the meshes grow while the separation runs, and a vector doubles its capacity when it is full.  The meshes at the high water went through 1,366,016, 1,510,400, 2,094,080, 2,585,600 and 3,138,560 bytes.
    * The bound is the view's width.  `draw_wave` and `paint_growing_lane` paint at most one segment for each pixel column of a lane, and the scenarios have a view of 1,100 pixels.  The measure shows the bound.  At the end of the separation, the meshes took 3,138,560 bytes for the 1-minute song and for the 4-minute song.  For the clip of 2 s, they took 3,170,560 bytes.  The largest vector of a mesh had 204,800 bytes in each run.  The largest shape list had 589,824 bytes in each run, and its copy 512,208 to 515,736 bytes.
    * The 4-minute song: from 15,466,496 to 37,027,840 bytes, 65,536 more than the 1-minute song at the end.  The high water of the live heap went from 11,950,495 to 33,480,098 bytes.  At the end, the meshes and the other blocks of 16 KiB or more equal those of the 1-minute song.  The shape lists took 1,097,352 bytes, 6,048 less.  The blocks under 16 KiB took 547,770 bytes, 35,859 more.
    * Not named: those 35,859 bytes of small blocks, and the 242,192 bytes of other blocks of 16 KiB or more.  The tables of the measure itself are small blocks.  The stacks of the other blocks name the overviews of the growing stems, tables of the player and tables of egui.  The measure did not sum them one by one.
    * Not measured: the page of before M4.  No measure names the data of its two parts (2,490,368 and 3,473,408 bytes).  Its frame code of the lanes is the same.
    * With the measure, `keep_on_player` grew the page by 262,144 bytes, the size of the final columns of the lanes.  Without it, step 9 measured 0 there.  The tables of the measure took the free heap.
    * The patch of the measure is not in the repo.  The team leader has its path.
  * 1-2 and 1-3: the sentences of step 9 above say what the data shows.  "Nothing grows with the song" and "almost the same sizes" left.
  * 1-4 (significant): no text says that the check stays as strict.  The doc of `PAGE_GROWTH_MB`, MEM-4's "Enforced by" and a Decision log line state the loss.  The line of the orchestrator in the Decision log points to it.  The parent plan has the same claim: the team leader has a diff for it.  Step 10 closed the band, so those texts now state the bounds in bytes.
  * 1-5: the doc of `PAGE_GROWTH_MB` says that the proof is of Chrome on the M2 Pro only.  It states the 2.03 MB of free heap that the noise term does not count, and what follows for the fault case.  MEM-4 says that the bound is measured in Chrome only.  Step 10 removed the limit of the free heap: the fault fails also with 2.03 MB more of free heap.  The limit of Chrome on the M2 Pro stays.
  * 1-6: a faulty page ran two times.  In a worktree, `load_song_with` kept the read-ahead buffer of the old reader when a growing song loads (`std::mem::forget` of a clone of `old.ahead`).  `e2e memory-budget` of this commit ran against that page in Chrome 158, with the f16 weights.  Each run failed on the 1-minute song, so the 4-minute song did not run.

    | Run | Start | End | Shown | Growth of the window | Tab total | The failure |
    | - | - | - | - | - | - | - |
    | 1 | 16 | 43 | 43 | 27 | 766 | "memory-budget-1 FAILED: the page grew by Some(27.0) MB from the separation's start to the stems shown, at most 25 MB" |
    | 2 | 15 | 43 | 43 | 28 | 766 | "memory-budget-1 FAILED: the page grew by Some(28.0) MB from the separation's start to the stems shown, at most 25 MB" |

    * The doc of `PAGE_GROWTH_MB` and MEM-4's "Enforced by" recorded the two runs.  Step 10 ran the faulty page again, and they record the runs of step 10 now.
  * 1-7: `docs/ARCHITECTURE.md` lists `separate-play` and `perf` with the scenarios that need a GPU and the model.  `perf` has the limit of a model run in `scenario_limit_secs`, and takes `--weights`.
  * 1-8: the two bullets of the worker in the doc of `memory_budget` name `MAX_GROWTH_MB`.
  * 1-9: the comment at the log line of `keep_on_player` names the three scenarios and `SAME_PLAYER_LINE`.
  * 1-10: the fix of TD-130 is two sentences.  The sentence of MEM-4 on `e2e memory-budget` is two sentences.  The two sentences of the parent plan are in the diff for the team leader.
  * 1-11: the two joined doc comment lines of `xtask/src/e2e.rs` are wrapped.
  * 1-12: "Acceptance" lists `e2e memory-budget`.
  * 1-13: the doc of `PAGE_GROWTH_MB` and MEM-4 say "a second read-ahead buffer at the open of the live song".
  * 1-14: the doc of `SONG_MINUTES` says "about 1.7 times".
  * 1-15: `WEBGPU_ARG` of `xtask/src/e2e.rs` holds the flag.  `GPU_AUDIO_ARGS`, `SWIFTSHADER`, `run_play`, `run_separate` and each other scenario use it.
  * 1-17, 1-18, 1-21, 1-23, 1-24, 1-25, 1-26, 1-30 and 1-32: `run` of `xtask/src/e2e/separate_play.rs` holds no arithmetic on places in the log.  The new pure functions are `plays_or_stops`, `place_after`, `End::find` and `End::play`.  The wait and the window both call `plays_or_stops`.  Each new native test failed first on an assert, with a stub body.
    * `a_stats_line_or_a_stop_line_plays_or_stops`, with a stub that gives false: "assertion failed: plays_or_stops(&stats(44_100))".
    * `the_place_after_a_line_is_one_past_its_first_from_the_start`, with a stub that gives 0: "assertion `left == right` failed", left `0`, right `2`.
    * `the_places_of_the_end_are_the_first_from_the_click`, with a stub that gives an empty error: "assertion `left == right` failed", left `Err("")`, right `Ok(End { open: 6, end: 9, shown: 12 })`.
    * `the_verdict_on_the_play_reads_the_window_from_play_to_the_line_after_the_stems_shown`, with a stub of `End::play` that gives an empty note: "assertion `left == right` failed", left `Ok("")`, right `Ok("the play goes on through the end of the separation: the playhead goes from 2000000 to 2050000")`.
    * `the_verdict_on_the_play_puts_a_stop_before_or_after_the_open`, with the same stub: "assertion `left == right` failed", left `Ok("")`, right `Err("the song ended before the stems could play: playback stopped at frame 5292000 before the open of the live song")`.
    * The log of those tests has lines before the click of Play, and lines between the parts.
    * `cargo mutants --file xtask/src/e2e/separate_play.rs` ran in a copy, with the lib tests of `xtask`: 56 mutants in 9 minutes.  53 were caught, 2 were unviable, and 1 was missed.  The file has no mutant of arithmetic in `run`.  The missed one is `replace run -> Result<()> with Ok(())`.  No lib test can catch it.  `separate_play_with_no_driver_fails_before_a_browser_starts` of `xtask/tests/e2e_cli.rs` is its test, and the whole run of the round did not list it as missed.
  * 1-16, 1-20 and 1-28: `reads_that_differ` needs a `Page`, so the mutants go to TD-39, with what guards the function.  The 3 entries of `KNOWN_MISSED` came in step 10.
  * 1-19, 1-22, 1-27, 1-29, 1-31 and 1-33: refuted in the round, and not fixed.  The lines of 1-19, 1-29 and 1-31 left `run` with the move of the arithmetic.
  * The checks, on the code of the commit.  `cargo test -p xtask` passed: 888 tests of the lib, and 24 of `e2e_cli`.  `cargo run -p xtask -- docs-check` passed.  The page was built with `(cd app && trunk build --release)`.  Each scenario ran one time in Chrome 158 on the M2 Pro, with the f16 model file.
    * `separate-play`: passed, 11 checks.  600 reads compared, 0 differ.  The separation took 70.0 s.  The playhead went from 2,782,703 to 2,871,791 across the end.
    * `capture-play`: passed, 18 checks.  The stems started 21.0 s after the first sound.  "Go live" left a lag of 18.8 s.  742 reads compared, 0 differ.
    * `capture-separate`: passed, 19 checks.
    * `memory-budget`, with both songs: passed, with each check.  For the 1-minute song, the page went from 16 MB to 37 MB, a growth of 21 MB.  For the 4-minute song, it went from 15 MB to 37 MB, a growth of 22 MB.  For each song, the worker grew by 55 MB, and the tab total was 760 MB of at most 943 MB.
  * The result of `check --tier push` and of `cargo build -p xtask` on the commit goes to the team leader.
  * Not verified in round 1: the data of the two parts in the page of before M4.  `e2e memory-budget` in Safari, with the correct page and with the faulty page.
* [x] Step 10: the page's memory line gives the bytes, and `e2e memory-budget` reads them.  Done 2026-12-13.
  * The line.  `page_memory_line(part, bytes, when)` of `app/src/lib.rs` writes each memory line of the page.  The form is `<part>: memory: page wasm <N> MB (<B> bytes) <when>`.  An example: "separator: memory: page wasm 37 MB (36962304 bytes) with the stems shown".  `log_page_memory` logs it, for the two lines of an open ("decoder") and the four lines of a separation ("separator").  `separator::page_wasm_bytes` reads the memory, and `page_wasm_mb` divides it.  No other product code changes.
  * The parser.  `page_memory_line_bytes(line)` of `xtask/src/e2e.rs` reads the bytes in the brackets.  Review round 2 gave it that name: before, it had the name of the app's `page_wasm_bytes`.  It gives none for a line with no bytes.  Only `page_growth` calls it.  `page_growth`, `page_growth_check` and `page_song_growth_check` take bytes.
  * Each other reader keeps its parser and its value.  `memory_peak` and `open_page_growth` read the MB with `number_after`, which stops at the space after the number.  `separation_shown`, `perf` and `separate-play` only look for "with the stems shown".  `old-session` and `capture` read the memory with a script, not from a line.  The test lines of `memory_peak`, `open_page_growth`, `separation_shown`, `perf` and `separate-play` have the new form, and each test passes.
  * Five whole runs of `e2e memory-budget` in Chrome 158 on the M2 Pro, with the f16 model file, and a bound of 25,000,000 bytes.  Each passed, with each check.  The values are bytes.

    | Run | 1 minute: start | Shown | Growth | 4 minutes: start | Shown | Growth | Difference |
    | - | - | - | - | - | - | - | - |
    | 1 | 15,335,424 | 36,962,304 | 21,626,880 | 15,269,888 | 36,962,304 | 21,692,416 | 65,536 |
    | 2 | 15,532,032 | 36,896,768 | 21,364,736 | 15,400,960 | 37,027,840 | 21,626,880 | 262,144 |
    | 3 | 15,532,032 | 36,962,304 | 21,430,272 | 15,400,960 | 36,831,232 | 21,430,272 | 0 |
    | 4 | 15,532,032 | 36,896,768 | 21,364,736 | 15,400,960 | 36,896,768 | 21,495,808 | 131,072 |
    | 5 | 15,466,496 | 37,027,840 | 21,561,344 | 15,466,496 | 36,896,768 | 21,430,272 | -131,072 |

  * The spread.  The 10 growths go from 21,364,736 to 21,692,416 bytes.  With the run of step 9 (21,495,808 and 21,757,952), the spread is 393,216 bytes, 6 pages of 64 KiB.  The start has 5 values, 262,144 bytes apart.  The value with the stems shown has 4 values, 196,608 bytes apart.  The growth does not follow the song: the differences have both signs.  The cause is the layout of the allocator.
  * The taken noise is each pair of a start and a value with the stems shown: a growth from 21,299,200 to 21,757,952 bytes.
  * The fixed bound.  Old: `PAGE_GROWTH_MB`, 25 MB, on whole MB.  New: `PAGE_GROWTH_BYTES`, 23,265,280 bytes.  It is the largest growth of the taken noise plus 23 pages, 1,507,328 bytes.  The headroom above the largest growth is 1.51 MB, as before M4.  Above the smallest measured growth, it is 1,900,544 bytes.  The smallest buffer that stays gives at least 27,590,656 bytes, 4,325,376 above the bound.  With 2,031,616 bytes more of free heap, it is 2,293,760 above the bound.
  * The rule of the song length.  Old: `MAX_GROWTH_MB`, 4 MB, on whole MB.  New: `PAGE_SONG_GROWTH_BYTES`, 1,769,472 bytes.  It is the largest measured difference, 262,144 bytes, plus the same 1,507,328 bytes.  The taken noise of 458,752 bytes is 1,310,720 under it.  A growth of 0.75 MB a minute or more fails it.  The layout can hide a smaller growth, down to 0.44 MB a minute.
  * `MAX_GROWTH_MB` stays 4 MB for the worker checks, the open checks and `old-session`.  No bound of another check changed.
  * The faulty page, two runs.  A worktree had the page of this step, and `load_song_with` kept the read-ahead buffer of the old reader for a growing song.  `e2e memory-budget --dist` of this step ran against it.  Each run failed on the 1-minute song.

    | Run | Start | Shown | Growth | Above the bound | The failure |
    | - | - | - | - | - | - |
    | 1 | 15,532,032 | 43,253,760 | 27,721,728 | 4,456,448 | "memory-budget-1 FAILED: the page grew by Some(27721728) bytes from the separation's start to the stems shown, at most 23265280 bytes" |
    | 2 | 15,335,424 | 43,319,296 | 27,983,872 | 4,718,592 | "memory-budget-1 FAILED: the page grew by Some(27983872) bytes from the separation's start to the stems shown, at most 23265280 bytes" |

  * Native tests, each failed first on an assert, with a stub.
    * `the_memory_line_of_the_page_gives_whole_mb_and_the_exact_bytes` (`app/src/lib.rs`), with a stub that gives an empty text: "assertion `left == right` failed", left `""`, right `"separator: memory: page wasm 37 MB (36962304 bytes) with the stems shown"`.
    * `the_bytes_of_a_page_memory_line_are_the_value_in_brackets` (`xtask/src/e2e.rs`), with a stub that gives none: "assertion `left == right` failed", left `None`, right `Some(36962304)`.  It also reads a line of the old form, which gives no bytes.
    * `the_page_growth_to_the_stems_shown_has_a_fixed_bound`, with a stub that passes each growth: "assertion failed: !page_growth_check(Some(PAGE_GROWTH_BYTES + 1)).0".  It has the limit, the taken noise, the smallest buffer that stays and the two growths of the faulty page.
    * `the_page_does_not_grow_with_the_song_to_the_stems_shown`, with a stub that passes each pair: "one byte over the limit", from its `assert!`.
    * `the_page_memory_line_is_the_text_of_the_app` is a pin: the test lines of `xtask` have the form in the source of `page_memory_line`.
  * `KNOWN_MISSED` (`xtask/src/review.rs`) has 3 new entries of TD-39, for the 3 body mutants of `reads_that_differ` of `xtask/src/e2e/capture.rs`.  Each matches the code line `let slices: Vec<Value> = reads` at offset 1.  `each_known_missed_entry_is_open_and_in_the_code` passes.
  * The docs.  MEM-4's "Enforced by" (`docs/invariants.md`), the module doc of `xtask/src/e2e.rs` and the docs of the two constants state the bounds.  The texts of the lost band and of the limit of the free heap left.  The limit of Chrome on the M2 Pro stays.  `CLAUDE.md`, `.claude/` and the parent plan state no form of the line and no bound that is now wrong.
  * The checks, on the code of the commit.
    * `cargo test -p xtask`: passed, 890 tests of the lib and 24 of `e2e_cli`.  `cargo test -p app`: passed, 311 tests of the lib.  `cargo run -p xtask -- docs-check`: passed.
    * The page was built with `(cd app && trunk build --release)`.  Each scenario ran in Chrome 158 on the M2 Pro, with the f16 model file, one at a time.
    * `memory-budget`, one whole run with the final bounds: passed, 26 checks.  The 1-minute song grew by 21,495,808 bytes (15,532,032 to 37,027,840).  The 4-minute song grew by 21,692,416 bytes (15,269,888 to 36,962,304), 196,608 more.  For each song, the worker grew by 55 MB, and the tab total was 760 MB of at most 943 MB.
    * `separate`: passed, 10 checks.  `perf`, one run with no `--gate`: passed, with a chunk lower quartile of 3.44 s against a bound of 3.77 s.  `old-session`: passed, 17 checks; the page's memory was 40.37 MB and 40.44 MB.
    * `separate-play`: passed, 11 checks.  600 reads compared, 0 differ.  The separation took 70.2 s.  The playhead went from 2,721,007 to 2,810,095 across the end.
    * `cargo run -p xtask -- web-test --browser chrome` (Chrome 158): passed, each of the 6 crates.  `app` had 471 tests in its lib, and `stem-worker` 135.
    * `cargo run -p xtask -- web-test --browser safari` (Safari 27.2): passed, each of the 6 crates, with the same counts.
    * The browser runs used the functions of the commit.  The doc comments and two wrapped lines changed after them.
    * `cargo run -p xtask -- check --tier commit`: passed, 12 lines in 600 s.  The result of `check --tier push` and of `cargo build -p xtask` on the commit goes to the team leader.
  * Not verified in step 10: `e2e memory-budget` in Safari.  Each bound has its proof from Chrome on the M2 Pro only.
* [x] Review round 2.  Done 2026-12-13.  One commit, "review round 2 fixes", holds each fix.  Under `app/src`, only one doc comment changed.  No bound changed.
  * 2-1, the form of the line in `docs/ARCHITECTURE.md`.  "Memory on phones" gives `decoder: memory: page wasm N MB (B bytes)`.  It says that each memory line of the page has the exact bytes, and which check reads them.
  * 2-2, the name of the parser.  The parser of `xtask/src/e2e.rs` is `page_memory_line_bytes`.  Before, it had the name of the app's `page_wasm_bytes`, which reads the memory.  The doc of `PAGE_GROWTH_BYTES` names the app's `page_memory_line` for the log, and the parser for the read.  The doc of `page_memory_line` and step 10 of this plan have the new name.  `docs/invariants.md` and `docs/tech-debt.md` did not name the parser.
  * 2-3, the parser refuses more lines.  It refuses an empty MB field, an empty byte field, a byte value with a sign, and a value above a `u32`.  One closure tests the digits of both fields.  The bytes parse as a `u32`, as the app writes them, then widen to `i64`.
    * `the_bytes_of_a_page_memory_line_are_the_value_in_brackets` got 5 lines, and failed first on the old parser.  The text: "assertion `left == right` failed: separator: memory: page wasm  MB (5 bytes) with the stems shown", left `Some(5)`, right `None`.
    * The loop of the test stops at its first failure.  So a copy of the old parser read each line, outside the repo.  It gave `Some(5)` for the empty MB field, `Some(-5)`, `Some(5)` for "+5", and `Some(4294967296)`.  It gave none for the empty byte field, so that line is a pin.
  * 2-4, the rate of 0.74 MB a minute.  The bound of 1,769,472 bytes plus the taken noise of 458,752 bytes is 2,228,224 bytes for 3 minutes.  That is 742,741 bytes a minute, so 0.74 MB a minute can pass.  MEM-4, the doc of `PAGE_SONG_GROWTH_BYTES` and step 10 now say "0.75 MB a minute or more".
    * 0.59 MB a minute holds: 3 minutes give 1,770,000 bytes, above the bound.
    * 0.44 MB a minute holds: 1,320,000 bytes plus the taken noise is 1,778,752 bytes, above the bound.  The exact limit is 436,907 bytes a minute.
  * 2-5, the doc of `page_memory_line` (`app/src/lib.rs`).  It says that `e2e memory-budget` reads the bytes for the growth from the start of a separation to the stems shown.
  * 2-6, the list of TD-39.  It has `perf` now, and says "and, but for `bench`, the model".  The two lists have 11 and 11 scenarios, the 22 of `SCENARIOS`.
  * 2-7, the doc paragraph of `page_growth` is wrapped at 80 columns.  No other doc comment of this round or of step 10 has a longer line.
  * 2-8, the Decision log of the parent plan.  The team leader gets a diff for its two last lines, which passes `git apply --check`.  This commit does not change the parent plan.
  * 2-9 (VERIFY-1), `worker_check` had no test.  `worker_check_with_no_driver_fails_before_a_browser_starts` (`xtask/tests/e2e_cli.rs`) runs `e2e worker-check` with `--weights`, `--reference` and no driver.  `worker_check` prints "worker-check: the reference folder is" and the folder before its driver starts.
    * With a `worker_check` that returns `Ok(())`, the test failed: "worker-check fails: ", from the `assert!` of `assert_fails_on_the_driver`.
    * With a dispatch of `worker-check` to `separate`, the test failed: "the body of worker-check runs: try 1 of 1: the session did not start".
    * `cargo mutants --file xtask/src/e2e.rs --re 'replace worker_check' --copy-vcs=true --gitignore=true --timeout 300`: 1 mutant tested, 1 caught.  A first run with no `--copy-vcs` failed its baseline: the tests of `xtask/tests/rules.rs` need a git checkout.
    * TD-39 (`docs/tech-debt.md`) names `worker-check` in its list of those tests.
  * The checks, on the code of the commit.
    * `cargo test -p xtask`: passed, 890 tests of the lib and 25 of `e2e_cli`.  `cargo test -p app --lib -- the_memory_line`: passed, 1 test.  `cargo run -p xtask -- docs-check`: passed.
    * The page was built with `(cd app && trunk build --release)`.  Each scenario ran one time in Chrome 158 on the M2 Pro, with the f16 model file.
    * `memory-budget`: passed, with each check.  The 1-minute song grew by 21,364,736 bytes (15,532,032 to 36,896,768).  The 4-minute song grew by 21,561,344 bytes (15,400,960 to 36,962,304), 196,608 more.  For each song, the worker grew by 55 MB, and the tab total was 760 MB of at most 943 MB.
    * `worker-check` with `--reference third_party/roformer/web`: passed, 4 checks.  Its first line was "worker-check: the reference folder is Some(\"third_party/roformer/web\")".
    * `cargo run -p xtask -- check --tier commit`: passed, 12 lines in 601 s.  The plan text of this entry changed after it.  The result of `check --tier push` and of `cargo build -p xtask` on the commit goes to the team leader.
  * Not verified in round 2: `e2e memory-budget` and `e2e worker-check` in Safari.
* [x] Review round 3.  Done 2026-12-13.  One commit, "review round 3 fixes", holds each fix.  Under `app/src`, only test code changed.  No bound changed.
  * 3-1 (VERIFY-1), the order of D1 had no test.  `the_end_of_a_capture_is_not_due_before_the_stem_overviews_are_made` (`app/src/listen/web/tests/growing.rs`) pins it.
    * The link has the stop and the end of the stop's decode before `done` comes.  The fake decode worker holds its reply to the overviews request.
    * While the reply is held, a frame runs `follow_capture`.  The count of the opens stays, the link has no end token, and the inbox has no song.
    * After the reply, `meta` has the stem overviews, the link has the end token, and the inbox has the song of the end's open.
    * The control asserts: `done` came with the stems kept, and `meta` has 6 stems.  The worker got 1 overviews request, and `meta` had no stem overviews during the hold.
    * The test uses no audio, so it has no skip.  It ran its asserts in Chrome and in Safari.
    * `decode_responder_holding` is `decode_responder` with an `OverviewsHold`.  `decode_responder` calls it with a hold that is never held, so the fake worker has one body.
    * The test failed first, with `link.set_kept()` also right after `let kept = stored.kept.is_ok();` in the task of `separation_stored`.  The text: "assertion `left == right` failed: no open started while the reply was held", left `2`, right `1`.  `app/src/lib.rs` was then restored.
    * The doc of `done_of_a_trimmed_capture_makes_the_overviews_of_the_kept_frames` no longer says "before the end's open can start".  The new test owns that claim.
  * 3-2, the readers of the kept line.  `same_player_lanes` of `xtask/src/e2e/capture.rs` reads the count of the lanes after `SAME_PLAYER_LINE`.  `shows_six_stems`, `e2e capture-play` and `e2e separate-play` call it.
    * No reader has its own copy of the text now, so the comment in `keep_on_player` is true.  No expected value of a test changed.
    * `e2e capture-play` and `e2e separate-play` now compare the count with 7.  Before, they looked for the text "7 lanes".
  * The checks, on the code of the commit.
    * `cargo test -p xtask`: passed, 890 tests of the lib and 25 of `e2e_cli`.  `cargo test -p app`: passed, 311 tests of the lib.  `cargo run -p xtask -- docs-check`: passed.  The wasm32 clippy line of `CLAUDE.md`: passed.
    * `cargo run -p xtask -- web-test --browser chrome` (Chrome 158): passed, each of the 6 crates.  `app` had 472 tests in its lib, 1 more than before.
    * `cargo run -p xtask -- web-test --browser safari` (Safari 27.2): passed, each of the 6 crates, with 472 tests in the lib of `app`.
    * The page was built with `(cd app && trunk build --release)`.  Each scenario ran one time on the M2 Pro, with the f16 model file.
    * `e2e capture-separate` in Chrome: passed, 19 checks.
    * `e2e capture-play` in Chrome: passed, 18 checks.  The stems started 21.0 s after the first sound.  "Go live" left a lag of 18.8 s.  742 reads compared, 0 differ.
    * `e2e separate-play` in Chrome: passed, 11 checks.  600 reads compared, 0 differ.  The separation took 70.0 s.  The playhead went from 2,785,519 to 2,871,535 across the end.
    * `e2e separate-play --browser safari`: passed, 11 checks.  912 reads compared, 0 differ.  The separation took 112.6 s.  The playhead went from 4,429,039 to 4,518,127 across the end.
    * The rule of a slow run starts at 4,630,500.  So the margin of the Safari run was 201,461 frames, which is 4.6 s.
    * `cargo run -p xtask -- check --tier commit`: passed, 12 lines in 598 s.  The plan text of this entry changed after it.  The result of `check --tier push` and of `cargo build -p xtask` on the commit goes to the team leader.
  * Not verified in round 3: `e2e capture-separate` and `e2e capture-play` in Safari.
* [x] The checks of round 3 again, by a new team leader.  Done 2026-12-13.  The maintainer stopped the first team leader by accident before its hand-back.
  * Each check of the round 3 entry ran again on the commit "review round 3 fixes", in Chrome 158 and Safari 27.2 on the M2 Pro.
  * `check --tier push`: 12 passed.  `web-test` in Chrome and in Safari: each of the 6 crates passed, with 472 tests in the lib of `app`.
  * `e2e separate-play` in Chrome (11 checks), `capture-separate` (19) and `memory-budget` (26) passed.  `e2e separate-play` in Safari passed, 4.08 s before the rule of a slow run.
  * `e2e capture-play` in Chrome ran 4 times.  Run 1 failed its check "no held frame", with 6,144 frames held after "Go live".  Runs 2 to 4 passed, 18 checks each.
  * The cause is a late `stored`, the class of TD-114, which has the data.  The parent plan's Decision log has the choice: no change of the guard in this plan.
  * Not verified: `e2e capture-play` with no hold in each run.  The cause of the two slow chunks of the failed run.
* [x] Review round 4, a late round.  Done 2026-12-13.  One commit, "review round 4 fixes", holds each fix.  No product code changed.  No bound changed.
  * 4-8 and 4-9 (VERIFY-1, cargo-mutants): no test failed with `!=` in the count check of the kept line, in `e2e capture-play` and in `e2e separate-play`.
    * `keeps_seven_lanes` of `xtask/src/e2e/capture.rs` holds the comparison.  The two scenarios call it, and `same_player_lanes` is private.
    * Its test cases are in `the_checks_of_capture_play_pass_only_a_clean_run`: 7 lanes pass; 1 lane, 17 lanes, a "lanes shown" line and a page error fail.
    * The test failed first with `!=` in the function: "assertion failed: keeps_seven_lanes(...7 lanes\")".
  * Reported, not fixed (the late rule of decision 0024): 4-1 to 4-7.  The entry above this one gives the runs that 4-1 names.
  * The checks, on the code of the commit, one run each on the M2 Pro.
    * `web-test` in Chrome and in Safari: each of the 6 crates passed, with 472 tests in the lib of `app`.
    * `e2e separate-play` in Chrome: passed, 11 checks; 0 of 600 reads differ.  `e2e capture-separate`: passed, 19 checks.
    * `e2e capture-play` in Chrome: passed, 18 checks; 0 of 742 reads differ; no frame held.
    * `e2e memory-budget` in Chrome: passed, 26 checks.  The songs grew by 21,495,808 and 21,626,880 bytes, 131,072 more for the long song.
    * `e2e separate-play` in Safari: passed, 11 checks; 0 of 912 reads differ.  The playhead was 170,485 frames (3.87 s) before the rule of a slow run.
    * `cargo run -p xtask -- check --tier commit` passed before the commit.  The result of `check --tier push` on the commit goes to the orchestrator.
  * Not verified in round 4: `e2e capture-separate`, `capture-play` and `memory-budget` in Safari.
* [x] Review round 5, a late round and the last round.  Done 2026-12-13.  No fix and no commit.
  * Agents: `reviewer` and `wire-reviewer` on the fix commit of round 4.  The mutants run tested 5 mutants and caught 5.
  * 1 finding, a nit, reported and not fixed: 5-1.  The doc of `keeps_seven_lanes` names the original and six stems, and the function reads only the count.
  * The reviewer ran the test of `keeps_seven_lanes` with `!=` and with `>=` in the function.  Each run failed.
  * The stop rule of decision 0024 holds.  The round has no confirmed blocker, no significant should-fix and no confirmed finding on a strict rule.
  * No code changed, so no browser check ran again.  The entry of round 4 has the runs on the same code.
  * A question of the orchestrator: the Safari run of `e2e separate-play` of round 4 logged "held 3072 frames".
    * The hold is one callback at the open of the live song.  The first `playback:` line of the 7 lanes has it, 2.4 s after "song: 7 lanes shown".
    * The count stays at 3,072 in each later line, also after "song: kept with the same player, 7 lanes".  So no frame was held at the end.
* [x] Close-out.  Done 2026-12-13.  The retrospective is written, and this plan moved to `docs/plans/completed/`.  The log of the review is `docs/reviews/play-while-stemming-files-m5.md`.

## Surprises and discoveries

* 2026-12-13: `StemGrowth::new` turns on the log of `?checkreads=1` for each core.  So the hook of the e2e check needs no page code.
* 2026-12-13 (the implementer, step 1): the check of D1 found no real input that gives a capture's job to `separation_stored` with no link.  The separator gives `StemsStored` only for a `done` with each frame stored, and the core of that job did not fail.  The link then drops only at the end's open, which needs `set_kept` of the task of `separation_stored`.  A capture that keeps nothing has no session, so `separation_stored` returns before the task.  A reset takes the job.  The start of a capture is refused while a job runs, and the opens are off.
* 2026-12-13 (the implementer, step 1): no test covered the frames of the overviews of a trimmed capture.  The stem files state the kept frames after the cut.  So with the frames of `done`, the task makes no overviews, and the end's open makes them.  Step 1 adds the pin.
* 2026-12-13 (the implementer, step 3): the test page has no decode worker script.  So the page makes the overviews of the stems itself, and the separated song of a test has a mix overview.  The test of no mix overview uses a decode worker that replies `unstored`, and moves the file of the bass away while the page reads for the overviews.
* 2026-12-13 (the implementer, step 3): `player_state` of the tests takes the seek that waits.  A load asks for a seek, and the same player asks for none.  So the tests of the same player read the playhead.
* 2026-12-13 (the implementer, step 5): `e2e separate-play` passed at its first run.  The model runs at 1.7 times the speed of the song on the M2 Pro, not 2 times.  The song of 2 minutes leaves about 57 s after the end of the separation.
* 2026-12-13 (the implementer, step 5): the reader logs 700 reads with `growing true` in a run.  100 of them are of the "original" lane, which the scenario does not compare.
* 2026-12-13 (the implementer, step 8): `e2e memory-budget` fails its check "the page grew by at most 4 MB during the separation", with 22 MB.  The growth is the read-ahead buffer of the 7 lanes of the live song, which opens while the separation runs (M4).  Before M4, the same buffer came after the end, in the growth "to show the stems", which is 0 MB now.  The growth does not follow the song's length: the page went from 16 MB to 36 MB for the clip of 2 s of `e2e separate`, and from 15 MB to 37 MB for the songs of 1 minute and of 2 minutes.  The tab total stays under its budget.  The growth is there before the line "as the separation ends", so before the end that M5 changes.  No milestone of this plan ran `memory-budget` before.
* 2026-12-13 (the implementer, step 8): in Safari 27.2 the model runs at 1.07 times the speed of the song (112.6 s for 120 s).  `e2e separate-play` passed there with 4.4 s between the playhead and the start of the rule of a slow run.  So a Safari run can fail with the reason of a slow run.  In Chrome the margin is about 40 s.
* 2026-12-13 (the implementer, step 6): egui draws a new tooltip one pass after the pass that opens it.  The first pass of its area only gives its size.  So a test reads a hover text in the third pass: the place of the control, the pointer event, the tooltip.
* 2026-12-13 (the implementer, step 6): `run_ui` with a function of `StemApp` draws one part of the page in a wasm test, with no change of visibility.  The texts of the output give the place of a control and its hover text.
* 2026-12-13 (the implementer, step 1): the task sets `placing_graphs` for a capture's job too.  A capture's job has no stem graphs, so the value is none, as before.
* 2026-12-13 (the implementer, step 9): M4's acceptance did not list `e2e memory-budget`, so M4's checks did not run it.  The scenario failed from M4 to step 9.
* 2026-12-13 (the implementer, step 9): the line "with the stems shown" of before M4 came before the first frame of the 7 lanes.  That frame grew the page by 3.47 MB, which no check of the scenario read.  At HEAD, that frame is inside the window.
* 2026-12-13 (the implementer of review round 1): the open of the live song runs before the paint of its frame.  So the heap of the paint data of the frame before is free, and the new read-ahead buffer takes it.  The next frames then grow the page for their paint data.  A measure of places names that growth "a frame", and only a measure of blocks names its data.
* 2026-12-13 (the implementer of review round 1): a page with `data-keep-debug` and `data-wasm-opt="0"` in a worktree gives call stacks with Rust names in Chrome (`new Error().stack`).  With `wasm-opt`, the stacks have only function numbers.
* 2026-12-13 (the implementer of step 10): with exact bytes, the page's growth of one song has a spread of 6 pages of 64 KiB between runs.  The lines of whole MB showed it as 21 MB or 22 MB.  The start and the value with the stems shown each move by some pages, with no rule of the song.

## Decision log

* 2026-12-13, agent (M5's team leader): the browser check is a new scenario, `e2e separate-play`, not a part of `e2e separate`.  Reason: D5.
* 2026-12-13, agent (M5's team leader): the function of the end takes the kind of the end from its caller.  Reason: D2.
* 2026-12-13, agent (M5's team leader): the log line of the same player is "song: kept with the same player, N lanes".  It names no capture, and the matchers of `e2e capture-separate` and `capture-play` change with it.
* 2026-12-13, agent (M5's team leader), plan review P1-1: on the same player, the mix follower starts with the recipe that the mix overview shows.  Reason: the kept controls can have a mute or a solo, and `MixRecipe::as_heard` of them hides the difference.  It repairs the same fault of a capture.
* 2026-12-13, agent (M5's team leader), plan review P1-6: `of_growing` leaves for `job.is_capture()`, unless step 1 finds a real input where the two differ.
* 2026-12-13, agent (M5's team leader), plan review P1-4: `e2e separate-play` fails with its own reason when the separation was too slow for the check of the end.
* 2026-12-13, agent (M5's team leader), plan review P2-5: one function of `app` gives the recipe that `make_lanes` drew, for `load_song_with` and for the same player.
* 2026-12-13, agent (M5's team leader), plan review P2-1: `e2e separate-play` clicks Play before the drop of the model, where `--play-x` holds.
* 2026-12-13, agent (M5's team leader): the plan review had 4 rounds, each a new `Plan` agent.  Rounds 1 to 3 had no blocker, and 1, 2 and 2 significant should-fix.  Round 4, on the last changes only, had 1, on the measure of the pin of step 4.  The plan has each fix.  The review stops here: the last fix is the reviewer's own text, in one bullet of a test.
* 2026-12-13, agent (M5's team leader): the test of the off texts has a limit of 60 minutes and the rule of "small" of D6.
* 2026-12-13, agent (M5's implementer): `ending_reader` keeps the condition that the link of a capture has the session of the job.  Reason: D1 states it, and the code of before had it.  The implementer found no real input where the two differ.  A removal changes a guard of a capture, which is not in the plan.
* 2026-12-13, agent (M5's implementer): `end_growing_if_due` keeps its name in step 1.  D2 gives it a capture's name in the commit of step 2.
* 2026-12-13, agent (M5's implementer): in `show_separated`, the arm of the same player has the `cfg`, and the arm of a new player is the last arm, `_`.  Reason: a native build has no `keep_on_player`, and its match needs each case.  The `_` arm gives that with no arm that only a native build has.  A native build never gets `SamePlayer`: its `take_growing_end` gives only "not the end".
* 2026-12-13, agent (M5's implementer): a file's end also reads the failed flag of its core, through the one condition.  No real input gives a failed core there, since the separator gives no stems for a job that failed.  It is one condition for a capture and a file (D2), not a branch of its own.
* 2026-12-13, agent (M5's implementer): the names of D2 and D3 are `listen::GrowingEnd`, `GrowingEnd::of`, `StemApp::take_growing_end`, `StemApp::keep_on_player`, `sources_recipe` and `open_capture_if_due`.
* 2026-12-13, agent (M5's implementer): `GrowingEnd::of` takes the lane names of the shown song and the kept song as a `Shown`.  Reason: the types allow a pure function for each target, and a native test makes a kept song with stored lanes.
* 2026-12-13, agent (M5's implementer): `CAPTURE_LANES` of the tests is a list of 7 literal names.  Reason: only tests use it, and a literal list is a statement that does not follow the code.
* 2026-12-13, agent (M5's implementer): `playback_tests::follow_to_the_end` is `pub(crate)`, and the tests of the same player call it.  Reason: one helper steps the mix follower to its end.
* 2026-12-13, agent (M5's implementer): the test of the mix follower compares the exact columns of the mix lane with those of the mix of the 5 stems that are heard.  Reason: the follower gives the columns of `lane_columns` of the mix, as a native test of `app` asserts.
* 2026-12-13, agent (M5's implementer): `reads_that_differ` of `xtask/src/e2e/capture.rs` is the shared step of the compare, and `SLICE_HASHES` stays private.  Reason: D5 made the script `pub(super)`, and the two scenarios would then hold two copies of the same call.
* 2026-12-13, agent (M5's implementer): one function, `play_through_the_end`, gives the verdict on the play, with one reason.  It holds the order of D5: a stop before the open, the rule of a slow run, a stop from the open, the playheads.  `slow_run` and `first_stop` are its parts.  Reason: the order has a native test.
* 2026-12-13, agent (M5's implementer): `reads_to_compare` gives an error that names each stem with no read.  Reason: the rule "at least one for each stem" is part of the same function.
* 2026-12-13, agent (M5's implementer): three small functions are new beside the list of D5: `holds_or_fails`, `line_at` and `has_a_playhead`.  Reason: each is a rule of a wait or of a place in the log, and each has a native test.
* 2026-12-13, agent (M5's implementer): `PLAY_QUERY` is `CHECK_READS_QUERY`, and `GPU_AUDIO_ARGS` holds Chrome's flags of 4 scenarios.  Reason: the new scenario shares them, and a general part names no capture.
* 2026-12-13, agent (M5's implementer): the scenario opens its song with `open_song`, which waits 300 s, not the 60 s of D5.  Reason: one helper drops a song and waits for the kept line.
* 2026-12-13, agent (M5's implementer): the test of the off texts landed with three egui passes for each control, one more than the rule of "small" of D6.  Reason: the third pass is egui's own, the test has no production change and runs in 0.1 s, and it closes a gap of VERIFY-1.  The team leader can remove the test and the change of TD-122 if the rule is strict.
* 2026-12-13, agent (M5's implementer): the test of the off texts does not read Play.  Reason: its off state needs an input capture with a fake device, which is not small.  TD-122 keeps that part.
* 2026-12-13, agent (M5's implementer): `e2e memory-budget` stays as it is, and fails.  Reason: its bound of 4 MB is a sensor of MEM-4 (strict), and a change of it is not in the plan.  A fix that the data supports: judge the sum of the growth during the separation and the growth to show the stems, the song of 4 minutes against the song of 1 minute, as `shown_growth_check` does.
* 2026-12-13, the orchestrator: option A for `e2e memory-budget`.  The scenario judges the page's growth in one window, from the start of the separation to the stems shown.  Reason: the check guards that the page does not grow with the song (MEM-4).  The live song moves a buffer of fixed size from "show" into the separation, by the design of M4.  The check follows the product.  This line first said that the strictness stays.  Finding 1-4 of review round 1 showed a loss, which a line below states.
* 2026-12-13, agent (the implementer of step 9): the fixed bound is 25 MB, by the rule of `WORKER_HEADROOM_MB`: midway between the taken noise and the smallest fault.  Reason: a bound at the measured value plus the noise alone can fail for a change of the allocator's layout, and the next fault is 6.29 MB away.
* 2026-12-13, agent (the implementer of step 9): the window starts at the line before a write of the mix, if there is one, as before.  Reason: `page_growth` had that start, and `no_mix_write_check` guards the write itself.
* 2026-12-13, agent (the implementer of step 9): the names are `page_growth`, `page_growth_check`, `page_song_growth_check` and `PAGE_GROWTH_MB`.  The two old checks took a part's name or the word "shown", which the one window does not have.
* 2026-12-13, agent (M5's team leader), review finding 1-1: step 9 went on past its own stop rule.  Two parts of more than 1 MB had a place and no named data.  The reason then: both parts are in the page of before M4, and the end totals do not follow the song.  The orchestrator accepted the bound at the "go" of round 1 (the parent's Decision log).  Round 1 named the data with a measure: the paint data of egui for a frame, which the view's width bounds (Progress, "Review round 1").
* 2026-12-13, agent (M5's team leader), review finding 1-4: the changed check is less strict on the growth during the separation, and the loss is accepted for now.  Before, that growth had a fixed bound of 4 MB against a measured 2.49 MB, so each song had 1.51 MB of headroom.  Now the fixed bound has 3.24 MB of headroom for the 4-minute song (25 less 21.76).  The rule of the song length has 3.74 MB (4 less 0.26).  So a fixed growth of about 1.6 to 3.2 MB during the separation failed before, and passes now.  So does a growth of about 0.4 to 0.8 MB a minute.  Two parts are more strict.  The part from the separation's end to the stems shown had no fixed bound.  The first frame of the 7 lanes was outside each window.  Reason: the smallest audio-sized fault still fails, since one mono 16-bit lane takes 5.3 MB a minute.  The tab total has 183 MB of margin.  Memory lines in bytes, or with a decimal, remove the 1 MB of noise, and both bounds can then drop.  That is a change of the page, so it is the maintainer's choice.  Step 10 made that change and closed the band (the line of the orchestrator below).
* 2026-12-13, agent (the implementer of review round 1): the measure of finding 1-1 is a counting wrapper around the page's global allocator, with call stacks.  Reason: it names the code of each block, and byte lines at places name only the place.
* 2026-12-13, agent (the implementer of review round 1): the places of the end are a type, `End`, with `find` and `play`.  Reason: `run` reads the end line and the line of the stems shown for three other checks.  A function that gives only a verdict does not serve them.
* 2026-12-13, agent (the implementer of review round 1): `WEBGPU_ARG` serves each scenario that has the flag, not only `GPU_AUDIO_ARGS` and `run_play`.  Reason: one constant for one flag.
* 2026-12-13, agent (the implementer of review round 1): the Decision log line of the orchestrator on option A lost its claim that the strictness stays.  Reason: finding 1-4 lets no text say it.  The line says what it first said.
* 2026-12-13, the orchestrator: the page's memory line gives the bytes, and the two checks of the page's growth read them.  Reason: this PR made the sensor of MEM-4 weaker (finding 1-4), so this PR closes the band, in the smallest form.  The text in MB stays, so no other reader of the line changes.
* 2026-12-13, agent (M5's implementer), step 10: the bytes come in brackets after the MB, "37 MB (36962304 bytes)".  Reason: `number_after` stops at the space after the MB, and each wait looks for the text at the end of the line.  So no other parser changes.
* 2026-12-13, agent (M5's implementer), step 10: `page_memory_line` takes the part ("separator" or "decoder").  Reason: one function gives each line of the page one form, and the two parts keep their prefix.
* 2026-12-13, agent (M5's implementer), step 10: the bounds come from 5 whole runs, not 3.  Reason: after 3 runs, the start and the end still showed new values.
* 2026-12-13, agent (M5's implementer), step 10: each bound is the largest value plus 23 pages (1,507,328 bytes), not midway to the smallest fault.  Reason: the team leader asked for the 1.51 MB of headroom of before M4.  A bound midway (3.3 MB) keeps the band of finding 1-4 open.
* 2026-12-13, agent (M5's implementer), step 10: the fixed bound starts at the largest growth that the seen starts and ends can give, 21,757,952 bytes.  Reason: the run of step 9 gave that value, and the allocator's layout is the cause.
* 2026-12-13, agent (M5's implementer), step 10: the rule of the song length has its own constant, `PAGE_SONG_GROWTH_BYTES`.  Reason: its bound differs from `MAX_GROWTH_MB`, which stays for its other users.
* 2026-12-13, agent (M5's implementer), step 10: `separator::page_wasm_mb` stays.  Reason: three wasm tests of `app` read it against bounds in MB.  It is `page_wasm_bytes` divided, so one function reads the memory.
* 2026-12-13, agent (M5's implementer), step 10: the faulty page ran before the commit, in a worktree with the same diff of `app/`.  Reason: the doc of the constant in that commit states its numbers.
* 2026-12-13, agent (M5's first team leader), review round 3: finding 3-1 is not significant.  It recorded no reason.  The second team leader agrees: the code keeps the order of D1, and only its test was absent.
* 2026-12-13, agent (M5's first team leader), review round 3: the nit 3-2 got one function, `same_player_lanes`, not a change of the comment.  Reason: the DRY rules of the parent plan.
* 2026-12-13, agent (M5's second team leader): each check of round 3 ran again, and no log of the first team leader counts as evidence.  Reason: the first team leader gave no hand-back, so no record says which of its runs ended.
* 2026-12-13, agent (M5's second team leader): the failed run of `e2e capture-play` got no fix and 3 more runs.  Reason: a larger guard of "Go live" changes the product, and a change of the check changes a bound.  The runs tell a flake from a fault.
* 2026-12-13, the orchestrator: no change of the guard of "Go live" in this plan.  TD-114 has the data of the failed run.  The parent's Decision log has the choice.
* 2026-12-13, agent (M5's second team leader), review round 4: finding 4-1 is not significant.  Reason: the parent plan and TD-114 record the hold, and no agent acts on the entry of round 3.
* 2026-12-13, agent (M5's second team leader), review round 4: findings 4-8 and 4-9 are not significant.  Reason: the gap is a unit test of a check of a scenario, the class of TD-39.
* 2026-12-13, agent (M5's second team leader), review round 4: the two missed mutants got one tested predicate, `keeps_seven_lanes`, with the exact count of 7.  Reason: `shows_six_stems` takes 7 or more, so its use makes the two checks wider.  A `KNOWN_MISSED` entry leaves a gap that one small function closes.
* 2026-12-13, agent (M5's second team leader), review round 4: finding 4-7 stays apart from the two mutants.  Reason: its place is another function, and its first claim (the word "lanes") is not theirs.
* 2026-12-13, agent (M5's second team leader), review round 4: the entry of the checks of round 3 by the new team leader is Progress, not a fix of 4-1.  Reason: the late rule reports 4-1, and the Progress must still record each run.
* 2026-12-13, agent (M5's second team leader), review round 4: the browser checks ran on the tree before the fix commit.  Reason: the commit holds the same diff of `xtask`, and its Progress entry needs the results.
* 2026-12-13, agent (M5's second team leader), review round 5: no fix and no commit.  Reason: the one finding is a nit, and the late rule reports it.
* 2026-12-13, agent (M5's second team leader), close-out: the comment of the `KNOWN_MISSED` entry of `reads_that_differ` names this plan under `docs/plans/completed/`.  Reason: DOC-1.  Only the comment changed in `xtask/src/review.rs`.

## Outcomes and retrospective

Written on 2026-12-13.

Achieved:

* Each job of the storage path has one end.  `separation_stored` has one task for a capture and a file, with `StemApp::ending_reader`.  `keep_growing_stems` and `of_growing` left.
* One pure function decides the end, `listen::GrowingEnd::of`.  `StemApp::take_growing_end` calls it with the kind of the end from its caller.
* One function, `StemApp::keep_on_player`, puts the lanes of the kept song on the same player, for a capture and a file.  So the sound does not stop at the end of a separation.
* Mute, solo, tempo, the loop and the playhead stay across the end.  The mix follower starts with the recipe that the mix overview shows (`sources_recipe`), which also repairs a capture.
* The new scenario `e2e separate-play` plays a song of 2 minutes through the end of its separation, with the real model.  It compares each block of a stem that the reader filled with the stem files.
* A browser test reads the off texts at the controls of a growing song.  TD-122 is narrower: only the gate of Play has no check.
* `e2e memory-budget` passes again.  It failed from M4, whose acceptance did not list it.  The page's memory line gives bytes, and the scenario judges one window to the stems shown.
* A browser test pins the order of D1: the end's open of a capture starts only after the stem overviews are made.
* No message changed (PROTO-1).  No snapshot and no threshold changed.  No UI text is new.
* The checks on the last code: `web-test` passed in Chrome and in Safari.  `e2e separate-play`, `capture-separate`, `capture-play` and `memory-budget` passed in Chrome, and `e2e separate-play` in Safari.

Not achieved, or left as debt:

* TD-130: the stems of the memory path do not play while the separation runs (decision 3 of the parent plan).
* TD-114: 1 run of 4 of `e2e capture-play` held 6,144 frames after "Go live".  The guard did not change in this plan.
* TD-39: 3 mutants of `reads_that_differ` are in `KNOWN_MISSED`.  The function reads the page of a live WebDriver session.
* The findings 4-1 to 4-7 and 5-1 are reported and not fixed.  The log has each.
* Not verified: `e2e capture-separate`, `capture-play` and `memory-budget` in Safari; the perf gate; the sound by ear; MEM-4 on an iPhone; the bounds on another machine.

The review: 5 rounds, 33 agents, 2,288,154 tokens, 82.5 wall minutes, 1 intervention.  33 findings of reviewers and 21 missed mutants.  No blocker.  Three findings were significant (1-1, 1-2, 1-4), all on the changed check of `e2e memory-budget` and its account.  6 missed mutants were refuted.  Rounds 4 and 5 were late rounds: round 4 fixed 2 missed mutants, and round 5 fixed nothing.  The log is `docs/reviews/play-while-stemming-files-m5.md`.

What the first team leader left with no record:

* The maintainer stopped the first team leader by accident, after the fix commit of round 3 and before its hand-back.  A second team leader took over with none of its context.
* The fix commit, the findings, the log rows and the Progress entry of round 3 were complete.  The logs of its checks in the scratch folder each ended with an exit code.
* No record said that `check --tier push` and `cargo build -p xtask` passed on the fix commit.  The Progress entry sent those two results "to the team leader".
* No record gave the reason for the `no` of finding 3-1, and no checkpoint of round 3 was written.
* The second team leader ran each check again.  One of 4 runs of `e2e capture-play` then failed; the first team leader's one run had passed.

To do differently:

* Write each result to a file when its command ends, with the commit and the exit code, before the next command starts.  The first team leader did this, so the second one lost only two results.
* Write the reason of each `significant` value in the findings file, not only in the checkpoint.  A new leader cannot ask the old one.
* Run a scenario with a timing margin more than one time before its result goes in a plan.  `e2e capture-play` passed in 7 runs and failed in the 8th.
* When a round's fix adds a comparison to a scenario body, put it in a tested predicate at once.  The fix of 3-2 added `== Some(7.0)` in two bodies, and round 4 found both as missed mutants.
* List each GPU scenario that a milestone's change can reach in its acceptance.  M4 did not list `e2e memory-budget`, and the scenario failed from M4 to step 9 of M5.
* When a changed check replaces two windows with one, compare the headroom of each old bound with the new one before the commit.  Finding 1-4 found the lost band only in review.
* When a later commit records more runs of a check, update the Progress entry that gave the first run in the same commit (finding 4-1).

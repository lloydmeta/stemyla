# Play the stems of a file while it separates, M4: the stems of an open song play while its separation runs

## Purpose

This is the milestone plan for M4 of `plans/completed/play-while-stemming-files.md` (the parent plan).  The parent's M4 section and its DRY rules stay the criteria.  This plan gives the design and the steps.

After M4, the user presses "Separate 6 stems" on an open song with a session, and hears the stems some seconds later.  At the first `stored` reply, the page opens the live song: the 6 stems as lanes that grow, then the "original", muted.  Mute, solo, tempo, loop and the master work on the live lanes.  The player holds at the playable edge, and the status row says so.  At `done`, the separated song shows with the play state and the playhead of before; the sound stops for a moment (M5 removes the stop).  A failure of the job shows the song of before again, paused.  No message changes (PROTO-1).  No code of `engine/src` changes but for a test (decision 1).  The memory path keeps its preview lanes (decision 3).

## Context and orientation

The state at the start, on 2026-12-12, at commit `4ef67de` on the branch `play-while-stemming-files`.  The parent plan's terms apply.  `plans/completed/play-while-stemming-files-m1.md`, `-m2.md` and `-m3.md` tell what M1 to M3 give.

* `app/src/listen/growing.rs` and `app/src/playback.rs` compile for wasm32 only.  `app/src/listen.rs`, `app/src/store_meta.rs` and most of `app/src/lib.rs` also compile for the native target.
* `StemApp::ui` (`app/src/lib.rs`) calls `poll_separator`, then `apply_inbox`, in each frame.
* `poll_separator` runs the event loop of the separator's replies.  Then it calls `apply_separated` (the memory path), `separation_stored` and `separation_unstored`, in that order.  The arm of an `error` of `separate` and the arm of the worker's stop each set `self.separating = None` and the failure text in the event loop.
* `StemApp::job_core()` gives the core of the job that runs, from `SeparationJob::graphs` (`listen::StemGraphs::Core { core, frames }`).  It has `expect(dead_code)` outside test builds.  `StemApp::song_changes` sets `job.graphs = None`, so `job_core()` gives none after a change of the song.
* `listen::growing::LiveSong` is the growing state of the shown song (`StemApp::growing`).  Its cases are `Capture(Rc<Link>)` and `File { core }`.  Only tests make the `File` case (`app/src/listen/web/tests/separating_file.rs`).  `StemApp::grows`, `allowed`, `growing_now`, `growing_wave_of` and the lanes view read it.
* `StemApp::load_song_with(song, growing)` makes the lanes, the player and the reader.  With `Growing { core, status }`, the player and the reader take the `SharedParams` and the `Growth` of the core.  It ends a save (`self.saving = None`), carries the tempo, and drops the old player and the old reader before it makes the new ones (D9 of M6).  It adds notes after the head of the status: `PLAYS_SILENT`, the output, and the report of a save.
* `show_separated` keeps only the playhead across its `load_song` (`request_seek`).  `classic_arrived` and `poll_jobs` do the same around `add_lane` and `add_stem`.
* `separation_stored` gives a capture's job to `keep_growing_stems`.  For each other job it moves the files with `store::keep_stored_stems`, which pauses no reader, and sets `placing_graphs` from `job.graphs`.  Its task puts a `StoredSeparation` in the inbox.  `apply_inbox` then calls `stored_stems_arrived` in a later frame, which calls `show_separated`.
* `store::keep_stored_stems_paused(id, names, PausedReader { growth, others, cut })` is the paused move.  `store::keep_stored_now` gives the reader its paths after the move with `listen::kept_lane_paths(names, paths, unmoved, others)`.
* The paths of the lanes that are not stems have three makers: `growing::capture_lane_paths`, the `others` of `keep_growing_stems`, and `listen::separating_lane_paths`.  `playback::Growth::paths()` gives the paths that the reader has.
* `separation_unstored` takes the job, and starts the retry on the memory path with the shown song (`lanes_of`, the frames, `separation_job()`, `post_separation`).
* `stop_separation` calls `Separator::stop`, and drops the job.  Its one caller is `stop_workers`, which `prepare_reset` calls after it sets `ResetStage::Running`.
* `StemApp::capture_row` makes a `listen::GrowingRow` for a capture.  `listen_status` draws the status row from it.  Of its 11 fields, 7 are a capture's: the live edge, the music frames, the armed start, the step, the first part, the failed stems and the missing live stems.
* `Sink::preview_of(self.begin_stem_preview().as_ref())` is written in `begin_job_sink` and in `memory_input_read`.  `begin_job_sink(song, to_storage)` takes `song`, and `separating_mix()` in it reads `self.song`.
* "Separate 6 stems" and classic drums are each off while the other runs (`separation_running`, `classic_running`).  The shown song is an immutable `Rc<Shown>`.  So the lane count of the song of `listen::separating_shown` does not change between the post and the open.
* `listen::clamp_seek(frame, edge, growing)` gives the edge for a frame past it.  `listen::clamp_loop(start, end, edge, crossfade, growing)` clamps each end to one crossfade before the edge.

## Plan of work

### How the team works

The team leader wrote this plan, has it reviewed, and runs the review rounds.  One implementer (a `general-purpose` subagent) does the steps and the review fixes.  It starts no other agent.  Before each commit it runs `cargo run -p xtask -- check --tier commit` (GIT-2).  It commits signed (`git commit -S`), with the attribution lines that the team leader gives.  It never pushes.

Each new test fails first, on an assert.  For a test of a function that does not exist yet, first add the function with a body that gives an empty or default value.  A pin is a test of a behaviour that M4 keeps: it passes before and after.  For each pin, change the code in the working tree to show that the pin can fail.  Record the failure text in Progress.  Then restore the file.  Keep each stub as a patch file in the implementer's scratch folder from the start of a step.

No expected value of an existing assert changes.  The text of an assert can change where a name, a receiver or a parameter changed.

The DRY rules of the parent plan apply ("Plan of work").  For M4:

* The open moves the core out of the job, and no flag hides the preview lanes.
* One check in each frame is the trigger of each restore, and one restore function serves each end.
* One function carries the state of the player across a load, for the open, the restore and the end.
* One move of the stems: no copy of `keep_growing_stems`.
* One source gives the paths of the lanes that are not stems.
* No guard has no real path.  When the plan names a branch, the implementer asks first which input reaches it.  With no real input, a test pins the fact and no branch is written.
* No state has no user, unless the parent's M5 section names its user.
* A name that serves a capture and a file does not name a capture.  A part that only a capture uses says so.

After a removal, search each doc and comment for the names and the words of the removed path, in the same commit.

A doc that a step makes wrong changes in that step's commit (DOC-1).  The implementer does not edit `CLAUDE.md`, `.claude/**` or the parent plan.  It gives each such change to the team leader as text.

No existing PNG of `app/tests/snapshots/`, no `threshold` and no `kittest.toml` changes.  If an existing snapshot fails, the implementer stops and reports.

No file of `engine/src` changes but for a test.  If a step seems to need one, the implementer stops and reports.

Each new function that compiles for wasm32 only gets `#[cfg_attr(mutants, mutants::skip)]`, as `.cargo/mutants.toml` asks.

### The design

* D1, the three repairs of M3.
  * The comments.  The doc comment of `StemPreview::stored` (`app/src/listen.rs`) and the comment of `protocol/src/lib.rs` on the sinks of a `stored` each say what the code does.  A core takes a `stored` of the storage path.  A preview takes the peaks of a `segment`.  The change of `protocol/` is comment lines only, so `.claude/rules/protocol.md` asks for no GPU scenario.
  * The paths of the lanes that are not stems.  `store::PausedReader::others` leaves.  `store::keep_stored_now` reads them from the reader: the paths of `growth.paths()` after the first `stem_protocol::STEMS.len()`.  `keep_growing_stems` then names no capture file.  The makers that stay are the two that give the reader its paths at the start: `capture_lane_paths` and `listen::separating_lane_paths`, each a call of `store_meta::growing_lane_paths`.
  * No paused move of a capture runs with empty paths.  Proof: `Link::first_sound` sets the session and calls `set_paths` in one call (`app/src/listen/growing.rs`).  `separation_stored` takes the capture branch only when `link.session()` is the session of the job.  The two tests of the paused move in `app/src/store.rs` give `others` today, and call no `set_paths`; step 2 gives them the reader's paths, as production does.
  * The preview sink.  One private helper of `StemApp` makes the sink of a preview, for `begin_job_sink` and `memory_input_read`.  `begin_job_sink` takes no `song`: it reads `self.song`, as `separating_mix()` does.
* D2, the carry function.  One function carries the state of the player across a load of the same song.
  * The form: one value holds what a player has (the playhead, the play state, the loop region), read from a `SharedParams`.  One function applies it to the `SharedParams` of after the load.  Its caller says what to carry.  The team names the parts; this plan calls them `Carried` and `Carry`.
  * The choices of a caller are: the playhead (as it is, or as the open of D4 sets it); the play state (as it is, or paused); the loop region (carried or not).
  * The pure part compiles for each target, so native tests cover it.
  * Each user in M4: the open (D4), the restore (D7), the end with a live song (D6), `show_separated` with no live song, and the two places of classic drums.  The last three carry only the playhead, as today.  So no product behaviour changes there.
  * `load_song_with` carries the tempo already, and stays so.
  * The rule of the playhead at the open is a pure function with the playable edge: a playhead under the edge stays, and one at or past it goes to 0.  It is not `listen::clamp_seek`, which gives the edge.
  * The loop at the open is clamped with `listen::clamp_loop`.  A loop that is then empty is not set, so the loop is off.  The clamped loop carries to the end and to a restore, since those read the loop of the live player.
* D3, the state of a file's live song.  `LiveSong::File` gets the song of before: `File { core, before: Rc<Shown> }`.
  * It keeps no session and no name: the open changes neither.
  * `StemApp::song_changes` drops each `LiveSong`, with one rule and no branch on the case.  Each caller of a capture allows it.  `begin_capture_separation` calls `song_changes` before it sets `growing`.  `show_earlier` and `take_growing_end` clear `growing` before `open_song`.  `keep_growing` calls no `song_changes`.  The existing tests of a capture are the pins.
  * MEM-1 and MEM-4: `before` adds no copy.  The live song shares the lane of the source that holds the original.  For several lanes in memory, it holds one new mix.  For several lanes that are not all in memory, its "original" is the session's mix file, or it has none.  Its player and its reader are dropped at the open, by `load_song_with`.
* D4, what the open does.  One private function of `StemApp` (this plan calls it `open_live_song`) opens the live song of the job that runs.
  * It makes the song with `listen::separating_shown(source, self.separating_mix(), store)`.
  * It moves the core out of `job.graphs` (`take`), so `job_core()` then gives none.  No preview lane draws, and `done` sets no `placing_graphs`.  There is no flag.
  * It reads the state of the player (D2), then calls `load_song_with(song, Some(Growing { core, status }))`.
  * It gives the reader its paths: `core.growth.set_paths(listen::separating_lane_paths(folder, &song))`.
  * It sets `self.growing = Some(LiveSong::File { core, before })`, and applies the carried state: the play state as it is, the playhead by the rule of D2, the loop clamped.
  * Mute and solo start new.  The "original" lane is muted (`DERIVED`, in `load_song_with`).
  * The head of the status is one constant of `app/src/listen.rs`: "Separating; the stems play as they are made".  `load_song_with` adds its notes after it (", playing on <device>", `PLAYS_SILENT`, the report of a save).  Then the open adds the note of `separating_shown` (no "original") after those notes, as `show_separated` adds its notes.  A test reads the whole text.  The progress bar of the separation shows as today.  Reason for a new text: the text of the post ends with "…", and says nothing of the play.
  * The lane count.  No real input gives the open a song whose lane count differs from that of the core (Surprises).  So the open has no branch for it: the `debug_assert_eq!` of `load_song_with` stays, and a wasm test pins the equal counts for each kind of source that the fake worker can give.
  * The open takes `self.session` and `self.lane_store` out of an `Option` with `let … else { return }`.  That is the form of the types, not a rule: a job with a core has a session, and the page has a lane store.  No test reaches the `else`.
  * No fit check (the parent, and the native test of M3).
* D5, when the open runs.  One check is last in `poll_separator`, after `separation_unstored`.
  * The order in `poll_separator`, stated one time in its doc comment: the event loop; the check of the restore (D7); `apply_separated` and `separation_stored`; `separation_unstored`; the check of the open.
  * The open runs in the first frame in which each of these holds: `job_core()` gives a core; the playable edge of that core is above 0; no save runs (`self.saving`).
  * `self.saving` covers the queue of saves: `save_queue` holds an entry only while `saving` is set.  The open does not wait for a stored encode that the worker runs (`posted_saves`).  `load_song_with` drops its lane sources, so that encode loses its second try in memory, as at `add_lane` today.  Reason: a gate on it could hold the open for the whole separation.
  * "The song of the job is the open song" needs no condition of its own: `job_core()` gives none after a change of the song (`song_changes`), and no path changes the song or the session without it while a job has a core.  Two tests pin it: an open of another song during the job leaves that song with no live lane; an open of the same session again during the job shows no live lane, and the stems show at `done`.
  * A `done` in the same event loop takes the job before the check, so no live song opens.  The end is then today's.
  * `poll_separator` returns early with no separator.  Then no job runs, so the checks need none.
  * `job_core` loses its `expect(dead_code)`.
* D6, `done` with the live song open.
  * In `separation_stored`, the job of a file's live song is the job that ends while `self.growing` is a `LiveSong::File`.  That is one condition.  The parent names a pair, with `job.destination(..) == StemsGo::Show`.  The second part has no input of its own: a `LiveSong::File` exists only while its song shows, and no second job starts in that time (`separate_offered`).
  * For that job, the task calls `store::keep_stored_stems_paused` with the `Growth` of the live core and no cut.  For each other job that is not a capture's, it calls `store::keep_stored_stems`, as today.  The rest of the task is one code for the two: `store::stem_lanes`, `store::mix_lane_now` and the `StoredSeparation`.
  * The capture branch (`keep_growing_stems`) does not change but for D1.  M5 joins the two ends.
  * `LiveSong::File` stays until `stored_stems_arrived`.  Until then, the live player plays on from the files after the move: the reader has the new paths.
  * `stored_stems_arrived`: its arm of the stems that opened drops the live state, and `show_separated` carries the playhead, the play state and the loop of the live player (D2).  With no live song, `show_separated` carries only the playhead, as today.
  * `with_original_files` gets the live song as its source.  `original_index_of` finds its lane "original", so the separated song shares that lane's audio.  No second mix is made (MEM-1).
  * Mute and solo start new at the end, as after a separation today.  M5 keeps them.
* D7, the restore.  One private function of `StemApp` (this plan calls it `restore_before`) shows the song of before again.
  * It takes the `LiveSong::File`, reads the playhead and the loop of the live player (D2), and keeps the status that it finds.  It calls `load_song(Shown::clone(&before))`, applies the playhead and the loop with the play state paused, and sets the status again.
  * It uses `load_song`, not `open_song`: the song is the same one, with the same session and serial.
  * The one trigger is a check in each frame, in `poll_separator`, after the event loop: `self.growing` is a `LiveSong::File` whose core failed, and the reset stage is not `ResetStage::Running` or `ResetStage::Failed`.  The test of the reset stage is the one that `app/src/lib.rs` has already (`handle_drops`); one helper gives it to both.
  * The separator calls `fail` on the core for an `error`, for `unstored` and for the worker's `onerror`.  `fail` pauses the player at once, in `onmessage`.  The implementer checks each of the three in `app/src/separator.rs` before the tests.
  * `stop_separation` fails the core of a `LiveSong::File` itself.  `Separator::stop` does not change.  After a reset started, no restore runs, also after the reset failed: the live song stays, paused.
  * `stored_stems_arrived` with an error is such an end too.  Its arm fails the core of the `LiveSong::File` (`core.fail()`), as `stop_separation` does, and sets its text.  The one check restores in the next frame, and keeps that text.  So `restore_before` has one caller, and the rule of the reset has one place.  The arm requests a repaint, since `fail` pauses the player and the page then asks for no next frame by itself.  The orchestrator took this form on 2026-12-12 (the parent, `8d805bc`).
  * For the worker's `onerror`, `fail` runs in the `onerror` closure of `app/src/separator.rs`, not in `onmessage`.
  * `prepare_reset` drops the output before `stop_workers`.  So the test of a reset reads the pause as `params.playing == false`.
  * After `unstored`, the check of the restore runs before `separation_unstored`.  So the retry on the memory path reads the song of before.  The live song and its player are dropped before the input of the memory path is made.
  * A `done` with fewer frames than the song makes `StemGrowth::done` call `fail`, and gives an error of the job.  So it is a restore too, with today's text.
* D8, the status row.  `listen::GrowingRow` becomes `listen::CaptureRow`.  A file has its own text.
  * Reason: a file shares 4 of the 11 fields (the edge, the head, the play state, the growth), and no line of `GrowingRow::line`.  A general row would be one type with two sets of fields and a flag.
  * The hold.  `Player::at_edge` (`engine/src/player.rs`) holds while a run that the next `process` reads passes the edge.  So a player that plays into the edge holds with its playhead under the edge, by at most the bound of one read (`Player::read_bound`).
  * The rule of the page: the player of a file's live song waits when `params.growing()` is true, it plays, and the playhead is within a bound of the playable edge.  The bound is `listen::HOLD_BOUND_SECS` (0.3 s).  The first text named `listen::START_BOUND_SECS` (0.25 s), which does not cover the hold at 44,100 Hz (Progress, step 6).  One pure function of `app/src/listen.rs`, for each target, gives the fact.  It has no state.
  * A player that loops under the edge does not wait (review finding 1-2).  The rule is false when the loop and its crossfade end at or under the edge, and the playhead is before the end of the loop.  Reason: `Player::reach` ends each read along such a loop at that point.  The page states no rule of a loop in force, and calls none (review finding 3-1).  `SharedParams::set_loop` stores only a loop with its start before its end.  A loop that ends past the song's frames cannot end at or under the edge less one crossfade.
  * The implementer proves that the bound covers `read_bound` for the buffer of the web output (`engine::slot::WEB_BUFFER_FRAMES`) at the highest tempo and at 48 kHz, and records the numbers.  If it does not, the function takes the larger bound, with its own constant and that proof.
  * Two simpler or nearer forms fail.  "The playhead at or past the edge" is false during a hold (plan review, round 1).  "`SharedParams::held_frames` rose since the frame before" flickers: the web output calls the player one time for each 3,072 frames, about 70 ms, and a page frame is about 16 ms.  It also rises for a reader that is late, far from the edge (plan review, round 2).  A latch over the count and the playhead repairs both, but it is state and more code than the bound.
  * The cost of the bound: the sentence can show for at most 0.3 s before the hold starts.  That is accepted.
  * The status row of a file's live song shows for the life of the `LiveSong::File`, so the lanes do not move at each hold.  Its text is "Stems ready to <time>.", with the time of the playable edge, as the row of a capture says it.  While the player waits, the text is "Stems ready to <time>.  Waiting for the next stems."  The part "Stems ready to <time>." is one function for a capture and a file.
  * The form: `listen::status` and `listen::status_line` take the row of a growing song as one value with two cases, the `CaptureRow` of a capture or the row of a file.  `listen_status` makes that value, and no longer returns early for a file.  Its doc and the doc of `listen::status` name a growing song, not only a capture.  There is no second row function and no `ui.label` outside `listen::status`.
  * No capture listens while a file's live song shows: "Listen…" is off while a separation runs and while a song grows.  So the arm of `status_line` for a capture that waits for sound needs no test with a file's row.
  * `StemApp::ui` requests a repaint while the player plays, and a hold keeps `playing`.  So the row follows the player.
* D9, memory (MEM-1, MEM-4).
  * One read-ahead buffer.  `load_song_with` drops the old player and reader before it makes the new ones.  A test pins it for the open, for the restore and for the end, with the means of the existing tests of D9 of M6, if one exists.  Else the implementer picks the smallest means, and records it.
  * A source of several lanes in memory.  The "original" of the live song is one new mix.  `before` shares each other buffer.  Tests with `Samples::shares`: after `done`, the "original" of the separated song shares the samples of the "original" of the live song; after a restore, no lane of the shown song is that mix.
  * The frame of the open for such a source runs `dsp::mix` and `lane_columns` over the song.  The implementer measures that frame in Chrome for a song at the limit of the open (`lanes_of`, decision 0020), and records the time in Progress.  It is a measure, not an assert.
  * The two scans of the "original" of a source of one lane in memory stay, unless the measure shows a frame of more than 100 ms for them.  Reason: proportion; `show_separated` does the same today.
* D10, what M4 does not do.
  * No new caller of `Separator::separate`, so no test of finding 5-1 of M3.
  * No same player at the end, and no change of `take_growing_end`, `keep_growing` or `CAPTURE_LANES` (M5).
  * No test of the off texts (TD-122, M5).
  * No change of `xtask/`, `worker/`, `decoder/`, `writer/` or a message.

Each simpler form that this design does not take, with the proof:

* A flag `live` on the job in the place of the move of the core.  It fails the DRY rule of the parent: each reader of the preview lanes then gets a branch.
* A restore in each failure arm of the event loop.  It fails for `unstored` and for the worker's `onerror`.  Their `fail` comes in `onmessage` or in the `onerror` closure, not in the event loop.  It also makes four callers of one rule.  One check of the failed core serves each.
* `clamp_seek` for the playhead at the open.  It fails by decision 2: a playhead past the edge goes to 0:00, not to the edge.
* A general `GrowingRow`.  See D8.

### Steps

Each step is one signed commit, or more.  Each leaves `cargo test -p app` and the wasm32 clippy line of `CLAUDE.md` green.  The wasm tests run with `cargo run -p xtask -- web-test --browser chrome <filter>` (`docs/references/local-browser-testing.md`).  The tests of the separation worker use the fake worker of `app/src/lib.rs` (the module `separation_tests`) and `app/src/listen/web/tests/`.

Until step 8, no production path makes a `LiveSong::File`.  So each commit before it changes nothing for the user.  A function that only step 8 calls gets `expect(dead_code)` outside test builds until then, with that reason.

1. The comments (D1).  No test: two comments.  `git diff 4ef67de -- protocol` shows only comment lines.
2. The paths of the lanes that are not stems (D1).
   * A pin first: the two tests of `store::keep_stored_stems_paused` (`app/src/store.rs`) set the reader's paths with `set_paths`, as production does, and pass with no change of an expected value.  Show that one fails with a `keep_stored_now` that gives the reader no other path.
   * Then `PausedReader::others` leaves.  `grep -n "others" app/src/store.rs` finds no field of `PausedReader`.
3. The preview sink and the song of `begin_job_sink` (D1).  A pin: the tests of the memory path and of the stored input pass.  `grep -c "Sink::preview_of" app/src/lib.rs` gives 1.
4. The carry function (D2).
   * Native tests first, of the pure part: each choice of the playhead, of the play state and of the loop; the playhead rule of the open at, under and past the edge, and with an edge of 0; a loop wholly past the edge is not set.
   * Pins: `show_separated` and classic drums keep the playhead, and keep neither the play state nor the loop.  Name an existing test where it covers one.  Show that each fails.
   * Then `show_separated`, `classic_arrived` and `poll_jobs` call the function.
5. The state and the open function (D3, D4).
   * `LiveSong::File` gets `before`.  The helper of `separating_file.rs` gives it.
   * Wasm tests first, with the fake worker, through a test helper that posts a job, gives one `stored` with the `.part` files written, and calls `open_live_song`:
     * The shown song has the stem lanes and the "original".  The ready count equals the stored frames.  The reader holds the first block of each stem with the bytes of its `.part` file.  `preview_rects` is empty, and `job_core()` gives none.
     * The open keeps the play state (playing, and paused) and a loop region, clamped.  A playhead under the edge stays; one past it goes to 0.
     * A pin, since `load_song_with` carries the tempo already: the open keeps the tempo.  Show that it fails with a `load_song_with` that sets no tempo.
     * The status starts with the head of a file.
     * The lane count of the song equals that of the core, for each kind of source of the helper.
     * A change of the song drops the live state: after `open_song` of another song, `growing` is off and no live lane draws.  A late `done` keeps the stems (the status of today for a song that is not shown).
   * `song_changes` (D3), with the capture tests as pins.
6. The status row and the controls (D8).
   * The rename to `CaptureRow`.  `grep -rn "GrowingRow" app docs/ARCHITECTURE.md` finds nothing.
   * Native tests first of the pure function of the wait: under the bound, at the bound, past it; paused; after the growth ended.  A native test of the text of the row of a file, with and with no wait.
   * Wasm tests first.  A seek past the edge clamps.  The player plays into the edge (the test pumps the silent output, `pump_silent`), and holds with its playhead under the edge: `held_frames` rose.  The row then has the sentence.  After the next `stored` the player plays on, and the row has only "Stems ready to <time>."  The row shows from the open to the drop of the live state.
   * A pin: mute, solo and the master reach the `SharedParams` of the core.  Show that it fails with a `load_song_with` that makes new `SharedParams` for a growing song.
7. The ends (D6, D7).  Wasm tests first, with the helper of step 5.
   * `done`: the reader pauses for the move (the means of the tests of `keep_stored_stems_paused`); the separated song shows with the play state, the playhead and the loop of before; `growing` is off.
   * For each of an `error`, `unstored` and the worker's `onerror`: the live player pauses with no frame; after one frame the song of before shows, paused, at the playhead of the live song, with the failure text; `growing` is off.  After `unstored`, the retry on the memory path starts with the song of before, with preview lanes.
   * A reset: `playing` of the live song is false, and no restore runs, also after a failed reset.  With `ResetStage::Asking`, a failed core is restored.  A pin: a capture in a reset is as today.
   * `done` whose stems cannot be opened: the arm requests a repaint (the test counts it), and after the next frame, the song of before shows, with the text of that failure.
   * A source of several lanes in memory, after a restore: no lane of the shown song is the mix of the live song.
   * A pin, for such a source: after `done`, the "original" of the separated song shares the samples of the "original" of the live song (`Samples::shares`).  `show_separated` takes the shown song as its source already.  Show that it fails with `before` as the source.
   * A pin: the end of a separation with no live song keeps only the playhead.
8. The check of the open (D5).  Wasm tests first, each through frames of the app and no direct call of `open_live_song`:
   * After a `stored` and one frame, the live song is open.
   * The open waits for a save that runs, and comes in the frame after the save ends.
   * A `stored` and a `done` that wait in the queue of one frame open no live song; the end is today's.
   * A job of the memory path opens no live song, and shows preview lanes.
   * An open of another song during the job leaves that song with no live lane, and the stems are kept at `done`.
   * An open of the same session again during the job shows no live lane, and the stems show at `done`.
   * The helper of step 5 can then go through frames; each `expect(dead_code)` of this plan leaves.
9. Memory (D9): the test of the one read-ahead buffer, for the open, the restore and the end, and the measure of the frame of the open.  If the test passes with no new code, it is a pin: show that it fails with a `load_song_with` that keeps the old reader until the new one is made.
10. The docs (DOC-1), in the step that makes them wrong, or here.
    * `docs/ARCHITECTURE.md`: "The waveforms of the stems while a separation runs" and "A growing song".
    * `README.md`, where it says when the stems play.
    * The module docs of `app/src/listen/growing.rs` and of `separating_file.rs`, and the doc of `listen::separating_shown` ("which one stays").
11. The checks.  Record each result in Progress.
    * `cargo run -p xtask -- check --tier push`.
    * `cargo run -p xtask -- web-test` in Chrome and in Safari.
    * `(cd app && trunk build --release)`.
    * `cargo run -p xtask -- e2e separate`, `capture-separate` and `capture-play` in Chrome, with `--weights third_party/models/bs_roformer_sw.f16.safetensors`.
    * `cargo run -p xtask -- e2e separate --browser safari` one time, with the same model file.  If it cannot run, record the reason for the PR's "Not verified".
    * The steps for the maintainer's check by hand, as text for the team leader: the commands, the song length, what to press, what to hear, and what the status row says.

### Acceptance

* `cargo test -p app` passes, with the native tests of steps 4 and 6, and with no changed PNG.
* `cargo run -p xtask -- web-test` passes in Chrome and in Safari, with the wasm tests of steps 2 and 5 to 9.  They cover each line of "Acceptance" of the parent's M4 section.
* `e2e separate`, `capture-separate` and `capture-play` pass in Chrome on this Mac's GPU.
* Each new test failed first on an assert, or is a pin that was shown to fail.  Progress names the failure text of each.
* No message changes: `git diff 4ef67de --stat -- worker decoder writer xtask` is empty, and `git diff 4ef67de -- protocol` shows only comment lines.
* No engine change: `git diff 4ef67de --stat -- engine/src` shows only test code, or nothing.
* No copy of the move: `grep -c "fn keep_growing_stems" app/src/lib.rs` gives 1, and `app/src/store.rs` has no new function that moves a stem.
* No flag for the preview lanes: `SeparationJob` and `StemApp` have no new `bool` field.
* No old name: `grep -rn "GrowingRow" app docs/ARCHITECTURE.md` finds nothing.
* No new call of `set_ready`: `git diff 4ef67de -- app/src | grep '^+' | grep set_ready` finds nothing outside test code and comments.
* `git diff 4ef67de --stat -- app/tests/snapshots` shows no changed file; a new PNG is named in Progress.
* `cargo run -p xtask -- check --tier push` passes.

## Validation and acceptance

The commands of "Acceptance" above.  The review rounds follow decision 0024, through `/review-rounds 4ef67de <round> "<criteria>"`.  The criteria are the M4 section and the DRY rules of the parent plan, and this plan.

## Idempotence and recovery

Each step is a signed commit on `play-while-stemming-files`.  A session that resumes reads Progress below, then `git log 4ef67de..HEAD`.  M4 changes no message and no stored file.  A revert of its commits gives the tree of `4ef67de`.

## Progress

* [x] Step 1: the comments.  Done 2026-12-12.  The doc of `StemPreview::stored` says that a preview takes a `segment`, and that the core takes a `stored`.  The comment of `protocol/src/lib.rs` names the growing sink.  `git diff 4ef67de -- protocol` shows only comment lines.
* [x] Step 2: the paths of the lanes that are not stems.  Done 2026-12-12.
  * `the_paused_keep_gives_the_reader_each_stem_by_its_name` and `the_cut_writes_each_stem_header_whole_while_the_reader_pauses` (`app/src/store.rs`): pins.  Each gives the reader its paths with `set_paths(capture_lane_paths(id))`, as the first sound does.  No expected value changed.  The first passed in Chrome before the change of `keep_stored_now`.
  * The first pin, shown to fail.  The change: `keep_stored_now` skips each path of the reader (`.skip(usize::MAX)`), so the reader gets no other path.  The text is "assertion `left == right` failed: the reader's paths".  Left is the 6 `.wav` paths.  Right is the 6 `.wav` paths, then "sessions/1792640000002/src/0.wav".
  * `PausedReader::others` left.  `keep_stored_now` takes the other paths from `growth.paths()`, after the first `stem_protocol::STEMS.len()`.  `keep_growing_stems` names no capture file.  `grep -n "others" app/src/store.rs` finds no field of `PausedReader`.
  * With the code of the commit, each wasm test of `app` whose name holds "growing" passed in Chrome: 67 passed.  The two pins passed.
* [x] Step 3: the preview sink and the song of `begin_job_sink`.  Done 2026-12-12.
  * `StemApp::begin_preview_sink` makes the sink of a preview, for `begin_job_sink` and `memory_input_read`.  `begin_job_sink(to_storage)` reads `self.song`.  `grep -c "Sink::preview_of" app/src/lib.rs` gives 1.
  * `a_segment_fills_the_preview_on_the_memory_path` and `a_stored_input_on_the_memory_path_gets_a_preview` (`app/src/lib.rs`, `separation_tests`): pins, shown to fail.  The change: `begin_preview_sink` makes the preview, and gives `Sink::None`.  Each then fails with "assertion `left == right` failed: the columns of the wire".  Left is 6 empty lists.  Right has the 3 columns of the bass.
  * With the code of the commit, the 51 tests of `separation_tests` passed in Chrome.
* [x] Step 4: the carry function.  Done 2026-12-12.
  * `listen::Carried` is the pure part, for each target.  `Carried::of` reads the playhead, the play state and the loop of a `SharedParams`.  `head_only`, `paused` and `at_open` are the choices of a caller.  `Carried::apply` gives the state to the controls of after the load.  `StemApp::carry_across(carry, load)` is the one function across a load.
  * Native tests of `app/src/listen.rs`, each failed first with stub bodies: `of` gave the default value, each choice gave `self`, and `apply` did nothing.
    * `the_state_of_a_player_carries_to_new_controls`: "assertion `left == right` failed: what the player has", left `Carried { head: 0, playing: false, looping: None }`, right `Carried { head: 500, playing: true, looping: Some((100, 400)) }`.
    * `the_caller_chooses_the_play_state_and_the_loop`: "assertion `left == right` failed", left `(None, false, None)`, right `(Some(500), false, None)`.
    * `the_open_keeps_a_playhead_under_the_edge_and_clamps_the_loop`: "assertion `left == right` failed: under, at and past the edge, edge 0", left `[0, 0, 0, 0]`, right `[500, 0, 0, 0]`.
  * Pins, each new, since no existing test read the playhead after these loads.  Each passed before `carry_across`.  Each was shown to fail with a whole carry (`|carried| carried`) in the place of `Carried::head_only` at its caller.  Each failure text is "assertion `left == right` failed", left `(Some(12345), true, Some((1000, 2000)))`, right `(Some(12345), false, None)`.
    * `the_end_of_a_separation_keeps_only_the_playhead` (`app/src/lib.rs`, native): `show_separated`.
    * `classic_drums_on_a_thread_keep_only_the_playhead` (`app/src/lib.rs`, native): `poll_jobs`.
    * `classic_drums_of_a_stored_song_keep_only_the_playhead` (`app/src/lib.rs`, `separation_tests`, wasm): `classic_arrived`.
  * `show_separated`, `classic_arrived` and `poll_jobs` call `carry_across` with `Carried::head_only`.  `cargo test -p app --lib` passed: 301 tests.  The 7 wasm tests whose name holds "classic" passed in Chrome.
* [x] Step 5: the state and the open function.  Done 2026-12-12.
  * `LiveSong::File` has `before`.  `StemApp::open_live_song(core)` opens the live song, and only tests call it before step 8.  `listen::FILE_GROWING_STATUS` is the head of the status.  `StemApp::song_changes` drops the growing state.
  * The tests are in `app/src/listen/web/tests/separating_file.rs`.  The helper `job_with_stems(source)` posts a job on the storage path, writes the `.part` files, and gives one `stored` of 40,000 frames.  The helper `open` calls `open_live_song` with the core of the job.  The kinds of source are one lane in memory, one stored lane, two lanes in memory, and two stored lanes with no mix overview.
  * New tests, each failed first with an `open_live_song` that did nothing:
    * `the_open_shows_the_stems_as_live_lanes_that_the_reader_reads`: "assertion `left == right` failed: the stems, then the original", left `["acme"]`, right the 6 stems and "original".
    * `the_open_keeps_the_play_state_the_tempo_and_a_clamped_loop`: "assertion `left == right` failed: a playhead at 20000, playing true", left `Some((None, false, None))`, right `Some((Some(20000), true, Some((1000, 32512))))`.
    * `the_status_of_a_live_song_starts_with_the_head_of_a_file`: "assertion `left == right` failed", left "Separating; the stems go to browser storage as they are made…", right "Separating; the stems play as they are made".
    * `the_live_song_has_the_lane_count_of_its_core_for_each_source`: "assertion `left == right` failed: OneInMemory: the live song", left `(false, 1)`, right `(true, 7)`.
    * `a_new_song_drops_the_live_state_and_done_keeps_the_stems`: with the stub, it failed on its control, "the control: the live song was open".  With the real open and a `song_changes` that keeps the growing state, it fails with "assertion `left == right` failed: the new song does not grow, and the job goes on".  Left is `(File, ["beachape"], true)`, and right is `(No, ["beachape"], true)`.
  * Pins:
    * The tempo, in `the_open_keeps_the_play_state_the_tempo_and_a_clamped_loop`.  Shown to fail with a `load_song_with` that sets no tempo: "assertion `left == right` failed: the tempo stays", left `Some(1.0)`, right `Some(1.2)`.
    * `song_changes` and a capture: the 150 wasm tests of `listen::` passed in Chrome with the new `song_changes`.  One was shown to fail, with a `begin_capture_separation` that calls `song_changes` after it sets `growing`.  `the_off_text_of_separate_and_of_the_save_names_what_makes_the_stems` then fails with "assertion `left == right` failed", left "Starting the separation…", right "Wait for the end of listening.".
  * With the code of the commit, the 10 tests of `separating_file` passed in Chrome.
* [x] Step 6: the status row and the controls.  Done 2026-12-12.
  * `listen::GrowingRow` is `listen::CaptureRow`.  `listen::FileRow` is the row of a file: the playable edge, and whether the player waits.  `listen::LiveRow` is the one value with two cases that `listen::status` and `listen::status_line` take.  `StemApp::live_row` makes it.  `grep -rn "GrowingRow" app docs/ARCHITECTURE.md` finds nothing.
  * The bound.  `Player::read_bound(3,072)` at the highest tempo is 2 x 3,072 x 1.5 + 2 x 256 + 256 + 570 = 10,554 frames.  The playhead is the read position less the latency at the tempo, at most 570 x 1.5 = 855 frames.  So a player that holds has its playhead less than 11,409 frames under the edge.  `START_BOUND_SECS` is 11,025 frames at 44,100 Hz, so it does not cover the hold.  The function takes `listen::HOLD_BOUND_SECS`, 0.3 s: 13,230 frames at 44,100 Hz, and 14,400 at 48,000 Hz.  The latency of the stretcher is in frames, and does not follow the rate.
  * Native tests of `app/src/listen.rs`, each failed first with a `waits_at_edge` that gave `false` and a `FileRow::line` that gave an empty text:
    * `the_row_of_a_file_says_how_far_the_stems_are_ready_and_when_it_waits`: "assertion `left == right` failed", left "", right "Stems ready to 2:27.".
    * `a_player_waits_within_the_bound_of_the_playable_edge`: "at the bound", from its `assert!`.
  * `the_hold_bound_covers_one_read_of_the_web_output` (`app/src/listen.rs`): a pin of the constant.  Shown to fail with `HOLD_BOUND_SECS = START_BOUND_SECS`: "44100 Hz", from its `assert!`.
  * `the_player_holds_at_the_edge_and_the_row_says_so_then_plays_on` (`separating_file.rs`): failed first with the same stubs.  The text is "assertion `left == right` failed: the row at the hold".  Left is `Some(File(FileRow { edge: 32768, waits: false }))`, and right has `waits: true`.  It plays through `pump_silent`, reads that `held_frames` rose, and reads the two texts of the row.
  * Pins:
    * A seek past the edge clamps: the existing `a_click_on_a_lane_of_a_separating_file_seeks_and_clamps_at_the_edge`.  Shown to fail with a seek of the lanes view that has no `clamp_seek`: "assertion `left == right` failed: a stem lane", left `Some(98304)`, right `Some(65536)`.
    * `mute_solo_and_the_master_reach_the_controls_of_the_core` (`separating_file.rs`).  Shown to fail with a `growing_parts` that makes new `SharedParams`: "assertion `left == right` failed", left `(false, false, 1.0)`, right `(true, true, 0.5)`.
  * With the code of the commit, the 12 tests of `separating_file` passed in Chrome, and `cargo test -p app --test listen` passed with no changed PNG.
* [x] Step 7: the ends.  Done 2026-12-12.
  * The separator calls `fail` on the sink for an `error` and for `unstored` in `onmessage`, and in the `onerror` closure (`app/src/separator.rs`).  The implementer read each of the three before the tests.
  * `separation_stored` gives the `Growth` of the live core to `store::keep_stored_stems_paused`, with no cut.  `show_separated` asks `StemApp::take_live_end` what to carry: the end of a live song drops the live state, and carries the whole state.  `StemApp::restore_before` is the one check and the one restore.  `StemApp::fail_live_file` fails the core of a file's live song, for `stop_separation` and for the arm of the stems that cannot be opened.  `StemApp::reset_started` is the test of the reset stage, for `handle_drops` and the restore.
  * The tests are in `app/src/listen/web/tests/separating_file.rs`.  Each new test failed first on the code of before this step, with the tests in place.
    * `done_moves_the_stems_with_the_reader_paused_and_keeps_the_player_state`: "assertion `left == right` failed: the reader pauses for each move", left 6 times `Some(false)`, right 6 times `Some(true)`.  A spy on `FileSystemFileHandle.move` reads `Growth::reads_held` at each move.
    * `each_failure_of_the_job_shows_the_song_of_before_paused`: "assertion `left == right` failed: an error: the song of before shows", left `(File, [the 6 stems and "original"])`, right `(No, ["acme"])`.  It runs an `error`, `unstored` and the worker's `onerror`.  After `unstored`, it reads the stage `Memory`, a preview and 6 preview lanes.
    * `a_reset_pauses_the_live_song_and_no_restore_runs`: "assertion `left == right` failed: the reset pauses the live player", left `(false, true)`, right `(true, false)`.  It also runs a failed reset, and a failed core with `ResetStage::Asking`.
    * `done_with_stems_that_do_not_open_shows_the_song_of_before`: "assertion `left == right` failed: the arm fails the core, and requests one repaint", left `(false, true, true, 0)`, right `(true, false, true, 1)`.  The piano's file is short, and the memory limit is 1 s, so `store::stem_lanes` gives an error.
    * `a_restore_drops_the_mix_of_the_live_song`: "assertion `left == right` failed: the song of before shows", left the 6 stems and "original", right `["acme", "lloyd"]`.  It also reads `Samples::shares` for each lane, and `Samples::handles` of the mix, which is 1.
  * Pins, each shown to fail:
    * `the_separated_song_shares_the_mix_of_the_live_song`: with `before` as the source of `with_original_files` in `show_separated`, it fails with "the original of the separated song is the mix of the live song", from its `assert!`.
    * `the_end_with_no_live_song_keeps_only_the_playhead`: with a `take_live_end` that carries the whole state for each end, it fails with "assertion `left == right` failed: only the playhead", left `(Some(12345), true, Some((1000, 2000)))`, right `(Some(12345), false, None)`.
    * `a_reset_does_not_fail_the_core_of_a_capture`: with a `fail_live_file` that fails the core of each growing song, it fails with "the core of the capture did not fail", from its `assert!`.
  * With the code of the commit, the 131 wasm tests of `app` whose name holds "separat" passed in Chrome.
* [x] Step 8: the check of the open.  Done 2026-12-12.  From this commit, the page opens the live song.
  * The check is last in `poll_separator`: the job has a core whose playable edge is above 0, and no save runs.  `job_core` and `open_live_song` have no `expect(dead_code)`.  The doc comment of `poll_separator` states the order one time.
  * The helper `open` of `separating_file.rs` runs one frame (`poll_separator`, then `apply_inbox`), and calls no `open_live_song`.  So each test of steps 5 to 7 goes through the check.
  * With the helper through a frame and no check of the open, 14 tests of `separating_file` failed, each on an assert or on an `expect` of its setup.  `the_open_shows_the_stems_as_live_lanes_that_the_reader_reads` is the test "after a `stored` and one frame, the live song is open".  It failed with "assertion `left == right` failed: the stems, then the original", left `["acme"]`, right the 6 stems and "original".
  * `the_open_waits_for_a_save_that_runs`: failed first, with no check, with "assertion `left == right` failed: the open after the save ended", left `(false, ["acme"])`, right `(true, [the 6 stems and "original"])`.  With a check that does not read `saving`, it fails with "assertion `left == right` failed: no open while the save runs, and the save goes on", left `(File, false, false)`, right `(No, true, true)`.
  * Pins, each shown to fail:
    * A `stored` and a `done` in the queue of one frame open no live song: `the_end_with_no_live_song_keeps_only_the_playhead`.  With the check before the event loop, it fails with "no live song opened", from its `assert!`.
    * `a_song_opened_during_the_job_gets_no_live_lane`, for another song and for the same session again.  With a `song_changes` that keeps the stem graphs of the job, it fails with "assertion `left == right` failed: another song: no preview lane", left 6, right 0.
    * `a_job_of_the_memory_path_opens_no_live_song`.  The mutation gives each job a core in `begin_job_sink`, with the `debug_assert!` of `Separator::separate` made neutral.  It then fails with "assertion `left == right` failed: the preview lanes of the job", left `(false, 6)`, right `(true, 6)`.  No mutation of the check can open a live song for that job, since the open needs a core.
  * `cargo run -p xtask -- web-test --browser chrome`, the whole run, with the code of the commit: each crate passed, and `app` had 457 passed.
  * The docs of step 10 are in this commit, since this step makes them wrong: `README.md`, `docs/ARCHITECTURE.md`, the module docs of `growing.rs` and `separating_file.rs`, and the doc of `listen::separating_shown`.
* [x] Step 9: memory.  Done 2026-12-12.
  * `the_live_song_holds_one_read_ahead_buffer_at_a_time` (`separating_file.rs`): a pin, since it passed with no new code.  Its means are those of `a_new_song_frees_the_old_read_ahead`: `ReadAhead::live`, `ReadAhead::take_high_water` and `Playback::watch`.  The source is one stored lane, so the song of before has a buffer too.  It reads the high water at the open, at the end and at a restore.
  * Shown to fail with a `load_song_with` that keeps the old player and the old reader until the new ones are made.  The text is "assertion `left == right` failed: the open: one read-ahead buffer at a time", left 2, right 1.  The end and the restore go through the same `load_song_with`; the test stops at its first assert.
  * The sharing tests of D9 are in step 7: `the_separated_song_shares_the_mix_of_the_live_song` and `a_restore_drops_the_mix_of_the_live_song`.
  * The measure of the frame of the open.  The method: a wasm test that is not kept, in Chrome 158 on the M2 Pro, through `xtask web-test` with `CARGO_PROFILE_TEST_OPT_LEVEL=3`.  The song has N equal lanes in memory, and `memory_path_frames(MEMORY_PATH_MAX_FRAMES, lanes_of(song))` frames, the limit of the open.  The job runs on the storage path, with one `stored` of 40,000 frames.  The test reads `performance.now()` before and after the one frame (`poll_separator`, then `apply_inbox`) that opens the live song.  Two runs:
    * 1 lane in memory, 4,410,000 frames (100 s): 25.9 ms and 26.2 ms.
    * 2 lanes in memory, 3,430,000 frames (77.8 s): 34.5 ms and 34.0 ms.
    * 8 lanes in memory, 2,058,000 frames (46.7 s): 34.5 ms and 34.8 ms.
  * Each time is under 100 ms.  So the two scans of the "original" of a source of one lane in memory stay (D9).
* [x] Step 10: the docs.  Done 2026-12-12, in the commits of the steps that made them wrong.
  * Step 2: `docs/ARCHITECTURE.md`, the paths of the paused move.  Step 5: the growing state and `song_changes`.  Step 6: the name `CaptureRow`.
  * Step 8: `README.md` says when the stems play.  `docs/ARCHITECTURE.md` has the open, the carry function, the status row, the end and the restore, in "The waveforms of the stems while a separation runs" and "A growing song".  The module docs of `growing.rs` and of `separating_file.rs` name M4.  The doc of `listen::separating_shown` says which mix stays.
  * `cargo run -p xtask -- docs-check` passes.
* [x] Step 11: the checks.  Done 2026-12-12, on the M2 Pro.  Each check ran at `2364dc0`; the commit after it changes one test and this plan.
  * `cargo run -p xtask -- check --tier push`: 12 passed, with `(cd app && trunk build --release)`.  `STEMYLA_PERF_WEIGHTS` was not set, so the perf gate did not run.
  * `cargo run -p xtask -- web-test --browser chrome`: each crate passed.  `app`: 458 passed.
  * `cargo run -p xtask -- web-test --browser safari`: each crate passed.  `app`: 458 passed.
  * `e2e separate`, `e2e capture-separate` and `e2e capture-play` in Chrome, with `--weights third_party/models/bs_roformer_sw.f16.safetensors`: each passed.  The adapter is "apple metal-3, fallback adapter no".  In `e2e separate`, the page logged "song: 7 lanes shown" at the `stored` of 32,768 frames, 0.6 s before the end: the live song opened with the real model.
  * `e2e separate --browser safari`, with the same model file: passed.  The live song opened 4.4 s before the end.
  * The acceptance greps pass.  `git diff 4ef67de --stat -- worker decoder writer xtask` is empty.  `git diff 4ef67de -- protocol` shows 5 comment lines.  `git diff 4ef67de --stat -- engine/src` is empty.  `grep -c "fn keep_growing_stems" app/src/lib.rs` gives 1, and `app/src/store.rs` has no new function.  `SeparationJob` and `StemApp` have no new `bool` field.  No `GrowingRow` stays in `app` or `docs/ARCHITECTURE.md`.  No call of `set_ready` is new.  `app/tests/snapshots` did not change, and no PNG is new.
  * After the checks: `done_with_stems_that_do_not_open_shows_the_song_of_before` also sets the play state after the failure, as a press of Play in that frame does.  It is a pin of `Carried::paused` at the restore.  Shown to fail with a whole carry in `restore_before`.  The text is "assertion `left == right` failed: paused, at the playhead and with the loop of the live song".  Left is `(Some(10000), true, Some((2000, 20000)))`, and right has `false`.  With the code of the commit, the 24 tests of `separating_file` passed in Chrome.
  * The steps of the maintainer's check by hand went to the team leader as text.
  * Not verified:
    * The sound itself: no person heard the stems, the hold or the end.  The tests read the controls, the reader's blocks and the silent output.
    * A song of some minutes with the real model.  The clip of `e2e separate` has 2 s, so its live song lasts under 5 s.
    * The sentence of the wait on a page with no audio device and slow frames (Surprises).
    * The memory of the tab on an iPhone (MEM-4).  The measure of the open ran only in Chrome on the M2 Pro.
    * The capture scenarios in Safari, and the perf gate.
* [x] The review rounds.  Done 2026-12-13, in 4 rounds.  The log is `docs/reviews/play-while-stemming-files-m4.md`.
  * 2026-12-12, round 1 at `ac8d955`: 14 findings.  3 are confirmed should-fix (1-1, 1-2, 1-3); 1-1 and 1-2 are significant.  9 are nits.  2 are missed mutants, refuted as code for wasm32 only.  Mutants: full, tested 41, caught 38, missed 2, unviable 1.
  * 1-1: `load_song_with` sets `self.song = None` after the old player and the old reader go, before it makes the new lanes.  So a restore drops the live song, with its mix, before `make_lanes` makes the mix of the song of before.  No code reads `self.song` between that point and the new song.  `a_restore_drops_the_mix_of_the_live_song` reads `Samples::handles` of each channel of the live mix at the start of `make_lanes`, through `probe_lanes_for_test`, a probe for wasm tests only.  It failed first with "assertion `left == right` failed: only the test holds the mix while the lanes of the song of before are made", left `Some((2, 2))`, right `Some((1, 1))`.
  * 1-2: `listen::waits_at_edge` takes the loop region and the crossfade.  It is false when a loop in force and its crossfade end at or under the edge, and the playhead is before the end of the loop.  A playhead at or past the end of the loop keeps the rule with no loop, since the player then reads a crossfade from its place.  The native test `a_player_that_loops_under_the_playable_edge_does_not_wait` failed first with "in a loop under the edge", from its `assert!`.  The loop case of `the_player_holds_at_the_edge_and_the_row_says_so_then_plays_on` failed first with "the row of a player that loops under the edge has no sentence".  Its controls passed: the player wraps in the loop, and `held_frames` does not rise.
  * 1-3: `the_read_of_the_web_output_is_what_the_hold_bound_of_the_page_covers` (`engine/src/player.rs`, test code only) asserts a latency of 570 and a read bound of 10,554 for the WSOLA stretcher at the highest tempo.  A pin, shown to fail with 3 hops in `read_bound`: "assertion `left == right` failed: one read", left 10810, right 10554.  The test of `app` asserts 10,554 too, and names the engine test.
  * 1-4: D8 names `listen::HOLD_BOUND_SECS` (0.3 s), and the rule of the loop.
  * 1-5: `each_failure_of_the_job_shows_the_song_of_before_paused` has a fourth case, a `stored` of 50,000 frames and `done`.  A pin, shown to fail with a `StemGrowth::done` that does not fail a short `done`.  The text is "assertion `left == right` failed: a done with fewer frames than the song: the live player pauses with no frame", left `(false, true, true)`, right `(true, false, true)`.
  * 1-6: `original_samples` gives the two channels, and the two sharing tests assert each.  No mutation ran for the right channel alone.
  * 1-7: no change.  One `load_song_with` serves the open, the end and the restore.  So the assert of the open covers the mutation for each.
  * 1-8, 1-9: the two lines of this plan say what the code does.
  * 1-10: `docs/ARCHITECTURE.md` and the doc of `LiveSong::File` say that the song of before adds no copy.
  * 1-11: the doc of `restore_before` names a `done` with fewer frames than the song.
  * 1-12: the two long sentences of `docs/ARCHITECTURE.md` are split.
  * The open in flight at the click of a capture (Surprises): `begin_capture_separation` takes a new open token before it opens the growing song.  `an_open_in_flight_at_the_click_of_a_capture_does_not_show` (`separating_file.rs`) failed first with "the link of the capture stays", from its `assert!`.  With the fix, the 165 wasm tests of `listen::` passed in Chrome.  They hold the tests of the end's open of a capture and of a pick that fails.
  * After the fixes: `cargo test -p app --lib` passed, 305 tests.  `cargo run -p xtask -- web-test --browser chrome` passed in each crate, with 458 tests of `app`.  The check of the commit ran each line of tier `push`: 12 passed.  The Safari run and the three scenarios did not run at `acbb4d9`: the implementer stopped at the capture question (Surprises).
  * 2026-12-12, the whole checks at `466f472`, on the M2 Pro.  `check --tier push`: 12 passed; the perf gate did not run.  `web-test --browser chrome` and `web-test --browser safari`: each crate passed, and `app` had 459 passed in each.  `e2e separate`, `e2e capture-separate` and `e2e capture-play` in Chrome, with the f16 model file: each passed.
  * 2026-12-12, round 2 at `a0a979a`: 9 findings.  2 are confirmed should-fix (2-1, 2-2), none significant.  2-2 is on VERIFY-1, with its missed mutant merged.  6 are nits.  1 is a missed mutant, refuted as test code for wasm32 only (2-9).  Mutants: full, tested 24, caught 22, missed 2, unviable 0.
  * 2-1: `docs/ARCHITECTURE.md`, the doc of `LiveSong::File` and D3 of this plan say the cases of `original_of` in the same words.  The live song shares the lane of the source that holds the original.  For several lanes in memory, it holds one new mix.  For several stored lanes, its "original" is the session's mix file, or it has none.
  * 2-2 and 2-8: `listen::waits_at_edge` takes the loop in force.  `StemApp::live_row` gives it `engine::source::loop_in_force(params.loop_region(), frames)`.  The term `start < end` left the function, and the assert "an empty loop is not in force" left with it.  The engine pins which loop is in force: `the_next_run_follows_the_loop` (`engine/src/source.rs`) and `the_reach_follows_the_bound_and_wraps_along_a_loop` (`engine/src/player.rs`).  The function keeps two comparisons of the loop.  A mutation of each fails `a_player_that_loops_under_the_playable_edge_does_not_wait`.  With `end + crossfade < edge`: "in a loop under the edge".  With `end + crossfade <= edge + 1`: "the crossfade of the loop passes the edge".  With `head <= end`: "the playhead is at the end of the loop".
  * 2-3: "The controls stay off after the stop and `done`, until the end."
  * 2-4: the long sentence of `docs/ARCHITECTURE.md` and the long comment of the engine test are split.  The three lines of the parent plan went to the orchestrator.
  * 2-5: `separating_file.rs` uses `sep::song_names`, and `lane_names` left.  `a_restore_drops_the_mix_of_the_live_song` uses `sep::deliver_unstored`.  One `Reply::Unstored` by hand stays, in `each_failure_of_the_job_shows_the_song_of_before_paused`.  Reason: `deliver_unstored` also runs a frame, and that test reads the player before the frame.  Both helpers have a user outside their module, so they stay `pub(super)`.
  * 2-6: the doc of `stop_output` says that the old song goes after the player, before the new lanes are made.
  * 2-7: no change of code (Decision log).
  * 2-9: refuted, no change.
  * The production code changed only in `waits_at_edge` and its caller.  So the three e2e scenarios did not run again; their runs at `466f472` stand.
  * 2026-12-12, the checks of round 2, on the M2 Pro.  The check of the commit ran each line of tier `push` on the tree of `7e2b77d`: 12 passed; the perf gate did not run.  At `7e2b77d`, `web-test --browser chrome` and `web-test --browser safari`: each crate passed, and `app` had 459 passed in each.
  * 2026-12-13, round 3 at `f05631d`: 5 findings.  2 are confirmed should-fix on VERIFY-1 (3-1, 3-2), none significant.  3 are nits.  Mutants: full, tested 11, caught 11, missed 0.
  * 3-1: `StemApp::live_row` gives `waits_at_edge` the loop region of the controls again, and the call of `engine::source::loop_in_force` left.  This replaces the line of 2-2 and 2-8 above on that call.  The doc of `waits_at_edge` says why the function needs no rule of a loop in force.  The three mutations of the line of 2-2 still apply: the function did not change.
  * 3-2: `the_live_song_opens_only_when_its_stems_can_play` (`separating_file.rs`), through frames of the app.  After a frame with no `stored`, and after a `stored` of 600 frames and a frame, the song does not grow, the job has its core, and 6 preview lanes draw.  A `stored` of 40,000 frames and a frame open the live song.  A pin, shown to fail with a check of the open that does not read the playable edge.  The text is "assertion `left == right` failed: before a stored: no live song, the core in the job, 6 preview lanes", left `(File, false, 0)`, right `(No, true, 6)`.
  * 3-3: no change of code.  Before M4, a failure of the job also left only its failure text in the status, with no note of the song.  At `4ef67de`, the arm of an `error` sets `self.status = format!("{what} failed: {text}")`, and the arm of the worker's stop sets its whole text.  So the restore, which keeps the failure text, drops no note that the user had before M4.
  * 3-4: the three places say "For several lanes that are not all in memory, its "original" is the session's mix file, or it has none."
  * 3-5: the parent plan; the team leader gave the split to the orchestrator.
  * 2026-12-13, the checks of round 3 at `04802ee`, on the M2 Pro.  `check --tier push`: 12 passed; the perf gate did not run.  `web-test --browser chrome` and `web-test --browser safari`: each crate passed, and `app` had 460 passed in each.  `e2e separate`, `e2e capture-separate` and `e2e capture-play` in Chrome, with the f16 model file: each passed.  `e2e separate --browser safari`: passed.
  * 2026-12-13, round 4 at `9634dc1`, a late round: 1 finding, a nit, reported and not fixed (4-1).  The reviewer and the memory reviewer had no finding.  Mutants: none, since the diff has no mutant.  No fix commit.  Round 4 meets the stop rule of decision 0024.
  * 4-1: one sentence of D8 of this plan has 26 words.
  * The browser checks of `04802ee` stand: after it, only plan text changed.

## Surprises and discoveries

* 2026-12-12 (the team leader, and the plan review): no real input gives the open a song whose lane count differs from that of the core.  Each writer of `self.song` or `self.session` calls `song_changes`, or cannot run while a job of a file is in the slot.  `open_song`, `close_song` and the demo song call it.  `begin_capture_separation` is refused while a job runs.  Classic drums and a separation are each off while the other runs.  `keep_growing` and `follow_capture` need the link of a capture.  "Forget" is off for the session of a job of the storage path.  A rename changes neither.  The parent asks for a check of the count at the open.
* 2026-12-12 (the plan review): the player holds with its playhead under the playable edge, by up to the bound of one read (`Player::read_bound`).  `SharedParams::held_frames` rises one time for each buffer of the output, and also for a reader that is late.  So the page reads the wait from a bound under the edge (D8).
* 2026-12-12 (the plan review): each other claim of the parent's M4 section that the review checked is true in the code at `4ef67de`.  The separator calls `fail` for an `error`, for `unstored` and in `onerror`, and `Separator::stop` fails no sink.  `StemGrowth::fail` pauses and sets the ready count to 0.  Between `done` and `stored_stems_arrived`, the player plays on, and the user can start no separation, save or capture.
* 2026-12-12 (the implementer): `listen::START_BOUND_SECS` does not cover the hold of a player at 44,100 Hz.  The read bound of the web output is 10,554 frames, and the playhead is up to 855 frames behind the read position.  The sum, 11,409 frames, is more than the 11,025 frames of 0.25 s.  D8 named 48 kHz, where 0.25 s is 12,000 frames; a song that separates is at 44,100 Hz.
* 2026-12-12 (the implementer): the silent output of a page with no audio device can call the player with up to 8,192 frames, in a frame of more than 70 ms.  Its read bound is then more than `HOLD_BOUND_SECS`.  So the sentence of the wait can be absent there during a hold.  Such a page plays no sound.
* 2026-12-12 (the implementer): with a `song_changes` that keeps the stem graphs of the job, a song with no session reaches the `let … else` of `open_live_song`, and the open returns.  No input of the real code reaches it (D4).
* 2026-12-12 (the implementer, review round 1): an open that was in flight before the click of "Listen…" can land while a capture grows.  A drop and "Open song…" take a token, and set no `StemApp::opening`.  So `listen::listen_waits` does not hold "Listen…" for them, and the click of a capture takes no new token.  A probe that is not kept ran it in Chrome: a token, then `begin_capture_separation`, then the song of that token in the inbox.  Before `apply_inbox`, the link showed.  After it, `capture_link()` gave none, `grows()` gave `No`, the song of the open showed, and the job of the capture was still in the slot.  Before M4, the same open replaced the song too, and the link stayed in `StemApp::growing` beside a song that does not grow.  With M4, `song_changes` drops the link.  The implementer did not fix it; it went to the team leader.
* 2026-12-12 (the implementer, review round 1): the team leader chose the fix of the open in flight.  The start of a capture takes a new open token, so the older open is stale.  The page logs "open: an older open ended; its song is not shown" when that open ends, as for each older open.  The status line does not change then: it is that of the capture.  The song of that open stays in the Storage menu when browser storage keeps it.  After a pick that fails or is cancelled, the song of before shows, and the older open stays stale.
* 2026-12-12 (the team leader): `job_core()` gives none after each change of the song, since `song_changes` drops the stem graphs of the job.  So the condition "the song of the job is the open song" of the parent needs no code of its own (D5).

## Decision log

* 2026-12-12, agent (the team leader): the order of the steps puts the open function before its trigger (steps 5 and 8).  Reason: each commit before step 8 changes nothing for the user, so no commit has a live song with an end that is not made yet (GIT-2).
* 2026-12-12, agent (the team leader): `listen::GrowingRow` becomes `listen::CaptureRow`, and a file has its own text (D8).  Reason: a file shares 4 of its 11 fields and no line of its text.
* 2026-12-12, agent (the team leader): the two places of classic drums use the carry function too (D2).  Reason: they hold the same code as `show_separated`, and one function serves each place at no cost.
* 2026-12-12, agent (the team leader): the two scans of the "original" of a source of one lane in memory stay, unless the measure of step 9 shows more than 100 ms (D9).  Reason: proportion.

* 2026-12-12, agent (the team leader): the plan review ran round 1 (a `Plan` agent): 1 blocker, 6 should-fix and 5 nits, each one fixed in this text.  The blocker: the hold is not "the playhead at or past the edge" (D8).  Five points differ from the words of the parent's M4 section, and went to the orchestrator as two forms each: no check of the lane count (D4); no condition "the song of the job is the open song" (D5); one condition for the job of a live song at `done` (D6); the arm of the stems that cannot be opened fails the core, and the one check restores (D7); a new text for the head of the status (D4).
* 2026-12-12, agent (the team leader): the open does not wait for a stored encode that the worker runs (D5).  Reason: a gate on it could hold the open for the whole separation, and `add_lane` drops the same sources today.

* 2026-12-12, agent (the team leader): the plan review ran round 2, a narrow round (a new `Plan` agent): 1 blocker, 2 should-fix and 2 nits, each one fixed in this text.  The blocker: a hold read from a rise of `held_frames` flickers with a real output.  Each other checked point held.
* 2026-12-12, agent (the team leader): the page reads the wait from a bound under the playable edge, `listen::START_BOUND_SECS`, not from `SharedParams::held_frames` (D8).  The orchestrator had accepted the form with the counter after round 1.  Reason: the counter needs a latch and a term of the playhead to be right, and the bound is one pure function with no state.
* 2026-12-12, agent (the team leader): the status row of a file's live song shows for the life of the live state, with "Stems ready to <time>." (D8).  Reason: a row that comes and goes moves the lanes at each hold.  The text is the part that the row of a capture has already.

* 2026-12-12, agent (the implementer): the carry function has two parts (D2).  `listen::Carried` holds the state and the choices of a caller, as methods that give a new value.  `StemApp::carry_across(carry, load)` reads the state, runs the load and applies the choice.  Reason: a method for each choice needs no enum of flags, and native tests cover each choice.
* 2026-12-12, agent (the implementer): `Carried::apply` never pauses, and never clears a loop.  Reason: new controls are paused with no loop, so "not carried" needs no write.  `add_lane` can refuse a lane with no load.  The controls are then the old ones, and they keep their play state and their loop, as before M4.

* 2026-12-12, agent (the implementer): `open_live_song` takes the core as a parameter (D4).  The check of the open gives it the core of `job_core()`, and the open clears `job.graphs`.  Reason: the check reads the playable edge of the same core, so the open needs no second match on the stem graphs.
* 2026-12-12, agent (the implementer): the tests of M4 are in `separating_file.rs`, and use the helpers of `separation_tests` (`app/src/lib.rs`) as `pub(super)`.  Reason: that file is the file of the growing song of a file, and a new test file needs a new line in `.cargo/mutants.toml`.
* 2026-12-12, agent (the implementer): the test of the lane count has a fourth kind of source, two stored lanes with no mix overview.  Reason: it is the one kind that the fake worker can give with no "original", so it also gives the status note of that song.

* 2026-12-12, agent (the implementer): the wait reads `listen::HOLD_BOUND_SECS`, 0.3 s, not `START_BOUND_SECS` (D8).  Reason: 0.25 s is 11,025 frames at 44,100 Hz, and a player that holds can have its playhead 11,409 frames under the edge (Progress, step 6).  D8 allows the larger bound with its own constant.  The sentence can show for at most 0.3 s before the hold starts.
* 2026-12-12, agent (the implementer): the names of D8 are `listen::FileRow`, `listen::LiveRow` and `listen::waits_at_edge(growing, playing, head, edge, rate)`.  `StemApp::capture_row` stays, since the tests of a capture read it, and `StemApp::live_row` wraps it.
* 2026-12-12, agent (the implementer): no new snapshot.  Reason: the row of a file is one label of `listen::status`, which the snapshots of a capture cover, and native tests read its two texts.

* 2026-12-12, agent (the implementer): the restore carries with `Carried::paused` (D7).  The failure pauses the player, so the state that the restore reads is paused in almost each case.  One input is not: a press of Play in the frame of the arm of the stems that cannot be opened, after the arm and before the check of the next frame.  So the choice has a real path.
* 2026-12-12, agent (the implementer): the end of a live song drops the live state in `StemApp::take_live_end`, which `show_separated` calls, not in the arm of `stored_stems_arrived` (D6).  Reason: `show_separated` must read the kind of growth before the drop, and one more parameter passes the argument limit of clippy.  The drop runs only where the stems show, which is each case of a live song (D6).
* 2026-12-12, agent (the implementer): `restore_before` holds the check and the restore in one function, with one call in `poll_separator` (D7).  Reason: a restore function with its own `let … else` on the live state has a branch with no input.
* 2026-12-12, agent (the implementer): the test of `done` reads the pause at each move with a spy on `FileSystemFileHandle.move`.  The tests of `keep_stored_stems_paused` read it at each header write, and a move with no cut writes no header.

* 2026-12-12, agent (the implementer): the check of the open asks `playable_edge(u64::MAX)` of the core, as `Link::stored` does.  Reason: while the song grows, the edge is the ready count rounded down to a block, so the song's frames change no result of "above 0".
* 2026-12-12, agent (the implementer): the test of the save ends the save with `app.saving = None`, as `prepare_reset` does.  Reason: the check reads only `saving`, and the real end of a save clicks a download link.

* 2026-12-12, agent (the implementer): the measure of step 9 uses a test build with `opt-level` 3, and the test is not kept.  Reason: `xtask web-test` has no release build, and a test build with no optimisation says nothing of the page.  The test build keeps its debug assertions, so the page is not slower.

* 2026-12-12, agent (the implementer), finding 1-1: the drop of the old song is in `load_song_with`, for each load, not in `restore_before`.  Reason: one line with no branch, and each load then frees the old song before it makes new lanes.  A caller that holds the old song keeps it, as `show_separated` does for the shared "original".
* 2026-12-12, agent (the implementer), finding 1-1: the test means is `probe_lanes_for_test`, a thread-local probe that compiles only for wasm tests.  `make_lanes` calls it at its start.  Reason: `Samples` gives no weak handle, so only a read at that point sees the transient.
* 2026-12-12, agent (the implementer), finding 1-2: the loop cases are in their own native test.  Reason: the name says the rule, and the test of the bound keeps its form.

* 2026-12-12, agent (the team leader): the click of a capture takes a new open token, so an open in flight goes stale and its song does not show.  Reason: the opens are off while the song of a capture grows, and an open in flight is the one way past that rule.  The token is taken in `begin_capture_separation`, where the growing song opens.  That is before the pick of the source: the growing song shows from the click, so an open that lands during the pick replaces it too.  A cancelled pick then leaves the older open stale; its files are kept.

* 2026-12-12, agent (the team leader), finding 2-7: the test of the hold bound in `app` keeps its sum of the read.  Reason: decision 1 allows no change of `engine/src` but a test, so `Player::read_bound` cannot be public in M4.  The engine test pins the number 10,554, and each of the two tests names the other.  A later change of `engine` can give the bound to the page.
* 2026-12-12, agent (the implementer), findings 2-2 and 2-8: the caller gives `waits_at_edge` the result of `loop_in_force`, and the function keeps its `Option<(u64, u64)>`.  Reason: the function stays pure with no song frames, and the engine's one rule says which loop is in force.

* 2026-12-13, agent (the team leader), finding 3-1: `live_row` passes the loop region of the controls, and the page has no call of `engine::source::loop_in_force`.  Round 2 asked for the engine's rule at the caller.  Round 3 proved that the call has no real path: for each loop that `set_loop` can store and a crossfade above 0, the result is the same.  So the page keeps no copy of the rule and no call of it.

## Outcomes and retrospective

Written on 2026-12-13.

Achieved:

* The page opens the live song of a file when the playable edge of the job's core is above 0 and no save runs (`StemApp::open_live_song`, from the last check of `poll_separator`).  The stems play while the separation runs, with mute, solo, tempo, loop and the master.
* The open moves the core out of the job into `StemApp::growing`, as `LiveSong::File { core, before }`.  No flag hides the preview lanes.
* One function carries the state of the player across a load: `listen::Carried` with `StemApp::carry_across`.  The open, the restore, the end and classic drums use it.
* The status row of a file's live song says "Stems ready to <time>.", and "Waiting for the next stems." while the player waits (`listen::FileRow`, `listen::waits_at_edge`, `listen::HOLD_BOUND_SECS`).  `listen::GrowingRow` is `listen::CaptureRow`.
* At `done`, the stems move with the reader paused, through the one paused move.  The separated song then opens with `load_song`, with the play state, the playhead and the loop carried.  The sound stops for a moment; M5 removes the stop.
* One check in each frame restores the song of before after each failure of the job (`StemApp::restore_before`).  A reset fails the core, and no restore runs after a reset started.
* `load_song_with` drops the shown song before it makes the lanes of the next one, so a restore holds no second mix.
* The start of a capture takes a new open token, so an open in flight cannot replace the growing song of a capture.
* The repairs of M3: two comments, one source of the paths of the lanes that are not stems (`Growth::paths`), and one helper for the preview sink.
* No message changed (PROTO-1), and `engine/src` got one test only.  No snapshot changed.
* The checks at `04802ee`: `web-test` passed in Chrome and in Safari.  `e2e separate`, `capture-separate` and `capture-play` passed in Chrome, and `e2e separate` in Safari.  The maintainer did a check by hand in Safari on the build of `ac8d955`.

Not achieved, and left for M5:

* The end on the same player: the sound stops for a moment at `done`, and mute and solo start new there.
* The two ends of a growing song stay apart: `keep_growing_stems` for a capture, and `separation_stored` for a file.  `take_growing_end`, `keep_growing` and `CAPTURE_LANES` did not change.
* No e2e scenario checks a block of a stem that plays before the end of the separation.
* No test reads the off texts at the controls (TD-122).
* The page copies the engine's read bound as a number in a test: the engine cannot give it to the page while `engine/src` takes only test code (finding 2-7).
* Finding 4-1, a sentence of 26 words in D8, is reported and not fixed.

The review: 4 rounds, 22 agents, 1,658,161 tokens, 46.8 wall minutes, 0 interventions.  29 findings.  7 were confirmed should-fix, and 2 of them were significant (1-1 and 1-2).  3 were refuted: missed mutants in code for wasm32 only.  19 were nits.  Round 4 was a late round with one nit and no fix.

To do differently:

* The hold took three forms before the code: the playhead at the edge, a rise of `held_frames`, and a bound under the edge.  Each failed for a fact of the engine that one read of `Player::at_edge` and of the output's buffer size gives.  Before a plan names how the page reads a state of the engine, read the engine code that makes that state.
* Round 2 moved a guard with no real path from a function to its caller, and round 3 removed it.  When a finding asks for a term or a call, first ask which input the page can give it.  With no such input, remove the term and say why in the doc.
* The parent's M4 section had five places that the code or the DRY rules did not support.  The plan review found each before the code, and the owner answered in one checkpoint.  Keep that step: tell the plan reviewer to check each claim of the parent section against the code.
* A reviewer's "not checked" note named the open in flight at the click of a capture, and it was a real fault of the change.  Read the "not checked" notes of each reviewer as candidates, and prove or refute each one.
* `song_changes` got a wider rule (it drops each `LiveSong`) on the strength of four callers read by hand.  A wider rule needs a search for each input that reaches it, not only its direct callers.

# Unfinished work, as an extension sees it

An extension of the app (`app::extension`) can ask which work a reload of the page loses now.  Also, the review agents build with `--features` apart.  Branch: `unfinished-work`, one PR.

## Purpose

An extension can send the tab to another address.  The page then reloads, and the work that runs is lost.  `Host` gives an extension the shown song and the encodes that it started itself.  It does not tell of the work of the app.  So an extension cannot hold its button back, name the work, or wait for its end.

After this change, `Host::unfinished` gives the kinds of work that run now.  A person sees no change in the app, but the repair of two faults (M1).

## Context and orientation

The app calls the extension one time in each frame (`StemApp::extension_ui`), after it applied the results of its tasks and its workers.  Tasks write their results to `StemApp::pending` between frames.

The work of the app, from the code.  "Field" is the state that tells of it today.

| Work | Starts | Safe in browser storage | Ends | Field | What a reload does today |
| - | - | - | - | - | - |
| Capture of "Listen…" | the choice of a source | each block as it comes, and the `meta` at the first sound | `Running::finished`, a start that fails, a reset | `listen`: `Starting`, `Running` | stops the recording, and keeps the blocks that were written |
| Open of chosen files | a drop or a pick | when `store::save_sources` ends, and as the current song after `make_current` | `Inbox::song`, also for an error | none | before the save, loses the files; then, keeps a song that does not show |
| Open of a stored song, a copy or a capture | the Storage menu, `Host::open_kept`, `Host::open_copy`, the stop of a capture | it is there, but not current | `Inbox::open_done` | `opening`, but none for the song of a capture that plays while it grows | shows the song of before |
| Restore at the start | the start of the page | it is there, and current | the end of its task | none | does it again, so it loses nothing.  The write of the current song after it still counts as an open, for a moment |
| Separation | "Separate", or a capture | never before its end: no code reads a `.part` file again | `done`, an error, a stop of the worker, a reset | `separating` | loses all of it |
| Store of the stems | the end of a separation | when `meta` names them | the end of its task | `reading_stems`, but only for a shown song on the storage path | loses the stems |
| Save of the Save menu | the menu | never: a reload does not offer a save file | the download, or a failure | `saving`, the saves of the encode worker, `save_queue`; none while the page makes the download | loses the save |
| Classic drums | the button | never: `meta` does not name the file | `classic_arrived`, also for an error | `classic_request` | loses the lane |
| New model | "Download model", a pick or a drop | when the worker has checked it | `Event::Model`, a stop of the worker, a reset | `download` and `model_loading`; `model_loading` is also on for a stored model | loses the download, since no code goes on with a part |
| New name of a kept song | "Rename" | when `meta` has it | `Inbox::renamed` | none | can lose the new name |

Work that a reload does not lose, so the method does not give it:

* The load of a stored model, the read of the song at the start, the spectrograms, and the lists of the Storage menu: the page does them again.
* "Forget" and "Remove the model": the song or the model can stay, and the person can remove it again.
* The mix, the loop and the tempo: they are settings, and no job.
* The encodes and the stems of an extension (`Host::encode`, `Host::give_stem`, `Host::trim_copies`): the extension has their futures.
* The test modes (`?bench`, `?selftest`, `?streamtest`).
* A reset: the page reloads by itself at its end.  A reset stops all other work first.

Three states are not work, since they do not end by themselves.  A "busy" for them would hold a button for ever.  The docs of the method name them:

* A song that is only in memory.  `SongView::id` is `None` for it.
* Stems that only memory has, on a song that is in browser storage: browser storage refused them, or had no room for them.  `SongView` does not tell of them.
* The lane of classic drums, after it is made.

The review agents (`.claude/agents/*.md`) share one target folder.  A build with `--features` there replaces the binary of a build without it.

## Plan of work

### M1: `Host::unfinished`

`pub fn unfinished(&self) -> Vec<Unfinished>`, web only.  `Unfinished` is an enum with one kind for each row of the table: `Capture`, `Opening`, `Separation`, `StoringStems`, `Save`, `ClassicDrums`, `NewModel`, `Rename`.  The list has each kind at most one time, in that order.  An empty `Vec` allocates nothing, so a call in each frame costs some reads of fields.

The method reads the fields that exist, where they are exact.  For the work with no field, a new small module, `app/src/unfinished.rs`, holds `Tasks`: the kinds of the tasks that run, with one entry for each task.  The caller starts the work before it spawns the task (`Tasks::start`), and the task holds the `Work`.  Its drop takes the entry out, so no path of a task can leave it there.  The drop also asks for a frame, so an extension sees the end with no input of the person.  A count of `Rc` is no option, because the file picker keeps a clone for as long as it likes.

* `Capture`: `ListenStage::capture_source`.
* `Opening`: `opening`, a capture that stopped while its song grows (`CaptureLink::stopped`), and a `Work` in `open_files`, `open_picked` and the task of `make_current`.
* `Separation`: `separating`.
* `StoringStems`: a `Work` in the tasks of `apply_separated` and `separation_stored`.
* `Save`: `saving`, `Encodes::has_saves` (new, from `Encoder::has_saves`), and a `Work` in `offer_save_file`.  `save_queue` waits only while `saving` is set.
* `ClassicDrums`: `classic_request`.
* `NewModel`: a new field of `Separator`.  It is on for a download and for a file that the person chose.  It is off for the load of the stored model.  The method reads it only while the worker runs.
* `Rename`: a `Work` in `rename_song`.

After the start of a reset, the list is empty.  The reset stopped all work, and its dialog stays until the page reloads, also after a failure.

Two faults of today leave a field set for ever, so the change repairs them:

* `Inbox::open_done` holds one token.  Two opens of stored songs that end with no frame between them, as in a hidden tab, lose the first one.  `opening` then stays set, and the Storage menu opens no song.  It now holds each token.
* `memory_input_read` drops an input of a song that does not show any more, but keeps the separation.  Separate then stays off.  It now ends the separation, as `separation_ready` and `mix_written` do.

After the stop of a capture that grows, an extension could open another song, as no control of the app can.  The end of the capture could then be lost, and `Opening` would stay.  So `Host::open_kept` and `Host::open_copy` now give `Err` until the song of the capture shows.

Acceptance: `cargo run -p xtask -- web-test --browser chrome` passes the new tests of `app/src/unfinished_tests.rs`.  For each kind, one test sees it while the work runs, and sees it gone after a good end and after a failure or a stop.  Other tests check each change of kind: a capture to its open, a separation to the store of its stems, an export to its encode to its download, and no kind after a reset that failed.  Each test fails first on an assert.

### M2: the review agents build features apart

Each file of `.claude/agents/` says that a build with other features goes only into the target folder of a worktree of the agent's own.  The frozen `baseline.md` does not.  `xtask review clean` removes that folder with the worktree.  A test in `xtask/tests/rules.rs` keeps the line.

Acceptance: `cargo run -p xtask -- docs-check` passes, and the 7 files have the rule.

## Validation and acceptance

* `cargo run -p xtask -- check --tier push`.
* `cargo run -p xtask -- web-test --browser chrome`, headless.
* A wrong change of each line of the method and of each guard makes a test fail.

## Idempotence and recovery

Each milestone is one commit, and `git revert` takes it back.  The change writes nothing new to browser storage.

## Progress

* [x] 2027-01-02: the Plan agent reviewed this plan.
* [x] 2027-01-02, M1: `Host::unfinished`.
* [x] 2027-01-02, M2: the review agents build features apart.
* [x] 2027-01-02: review round 1, with fixes.
* [x] 2027-01-02: review round 2, with fixes of five nits.
* [x] 2027-01-02: review round 3, with fixes of two weak tests.  The tests now look for the result in the first frame with no work.
* [x] 2027-01-02: review round 4, with a test of the time between a download and its answer.
* [x] 2027-01-02: review round 5, with no finding.  It was the last round.

## Surprises and discoveries

* 2027-01-02: the Plan agent found that the end of a task asks for no frame, and that `opening` can stay set.  It also found a frame with no work between a separation of a capture that fails and the open of its song.  The tests `the_list_has_each_kind_one_time`, `two_opens_that_end_in_one_frame_are_no_work` and `the_song_of_a_stopped_capture_is_work_until_it_opens` cover them.
* 2027-01-02: `a_song_change_during_the_read_of_the_input_ends_the_separation` showed a separation that never ended, before its repair.

## Decision log

* 2027-01-02, agent: the method gives a list, not one kind, since a capture and its separation run at the same time.
* 2027-01-02, agent: it does not give a song in memory, stems that only memory has, or the lane of classic drums.  They are states that do not end.
* 2027-01-02, agent: a review agent builds features in the target folder of a worktree of its own, which the agent files had already.  A new folder name could meet that of another agent with the same name.  No other doc describes what the shared folder holds, so none changes.
* 2027-01-02, agent: `baseline.md` stays as it is.  `BASELINE_HASH` in `xtask/tests/rules.rs` freezes it, so that each comparison has one prompt.  The agent runs only with `--baseline`.  The maintainer can lift the freeze.

## Outcomes and retrospective

* `Host::unfinished` gives the eight kinds.  The repair of two faults of the app came with it.
* Checks: `web-test` passed in headless Chrome at c7277aa, with 808 tests.  It passed in Safari at f58ec60, with 808 tests.  The tests that changed after that passed in Safari too.
* Wrong changes: about 45 changes by hand of the method, its guards and its tasks.  The first tests let some of them pass, so those tests now check more, and each change now fails a test.
* Not checked: the file picker needs a click of a person.  No test uses a real hidden tab, an iPhone or a page with an extension that leaves the tab.
* Three nits stay open (4-2, 4-3 and 4-4 of `docs/reviews/unfinished-work.md`).
* The lesson: a test that work ends must read the result in the same frame, with no wait.  Else work that ends too early passes it.

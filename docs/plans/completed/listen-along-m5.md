# Listen-along, M5: rename a kept song

## Purpose

This is the milestone plan for M5 of `plans/completed/listen-along.md`.  The parent's M5 section stays the criteria.  A capture gets a name from its route and its time, such as "Input capture 2026-12-06 16-51".  After M5, the user can rename each kept song from the Storage menu.  After the stop of a capture, the status line offers to name it.  The new name is the `name` line of the song's `meta`, so the Storage list, a reload and the file names of "Save" use it.

Readers: the implementer, the review agents of M5's rounds, the orchestrator, and the person who reads the PR.

## Context and orientation

The state at the start, on 2026-12-07, at commit `41c63f3` on branch `listen-along/capture-2026-11-28`.  The review base of M5 is `41c63f3`.  `plans/completed/listen-along-m1.md` to `plans/completed/listen-along-m4.md` give what M1 to M4 built.  This section adds only what M5 needs.

### The decisions that M5 follows

* The maintainer's answers 1 to 8, 10 and 11 in the parent's "Decisions for the maintainer".  Decision 9 is open, with the default: `app/src/listen/holding.rs` does not change (TD-111).
* Decision 0035 (accepted): a capture is kept as a song, with the rights notice.
* The agent decisions of M1 to M4 in the parent's Decision log.  A growing capture gets no rename control (the parent's M5 section).
* Wording, in each text that M5 writes (code, UI, docs, commits, the PR): for the source of the music, write "a streaming source", "a web player" or "the app that plays the music".  The UI says "any app".  Name no music app, music site or music service.  BlackHole and VB-CABLE may be named.  Say nothing about how a source handles or guards its audio.

### The code that M5 uses

Each fact below was read at `41c63f3`.

* `meta` (`app/src/store_meta.rs`).  `Meta::name` is the `name` line.  `Meta::to_text` writes it through `clean`, which turns each tab, newline and carriage return into a space.  `Meta::parse` reads it back.  `store::save_sources` sets it from the first file's title (`store_meta::file_title`).  `store::capture_open` sets it to the capture's name, with the `file` line `<name>.wav`.
* The `file` line keeps the original file name.  `store_meta::planned_sources` takes each lane's name from it, through `engine::song::stem_name`.  So a file named `drums.wav` is the drums lane.  `take_growing_end` (`app/src/lib.rs`) compares the lane names with `listen::growing::LANES`.
* The `meta` writers.  Only the page writes `meta`.  Each read-modify-write holds `store::lock_meta(id)` and reads `meta` again under it (`meta_now`): for example `keep_stored_now`, `keep_decoded`, `write_mix_now`, `keep_stem_overviews` and `clear_decoded`.  The lock is `META_HELD`, a `thread_local` set, so it holds for this page only.  `write_bytes(&session_folder(id), "meta", …)` writes only into a folder that exists ("gone" otherwise), so a write never makes a forgotten session again.  `saving(id, …)` marks a save, and `store::forget` waits for it (`settled`).  `meta` is a small file on a write stream, which a `close()` replaces in one step (`docs/ARCHITECTURE.md`, browser storage).
* Readers of the name.  `store::list` reads each `meta`.  `restore_stored` (`app/src/lib.rs`) gives `Opened::name` from `meta.name`, and the `meta` that it read.  From that `meta`, `open_from_storage` makes the status text "Opened \"…\" from this browser." (near line 3625), and `StemApp::new` makes "Restored \"…\"…" (near line 2513).  `apply_inbox` sets `StemApp::song_name` from `Opened::name` (near line 5453).  The start-up of the page restores `store::current()` through `restore_stored` (`StemApp::new`).
* `StemApp::song_name` is the base of the file names of "Save" (`start_save`, near line 5921): "<base> - <stem>" and `export::mix_file_name`.  The save file in browser storage has its own path (`store::new_save_path`), so the name goes only into the download's name.
* The Storage menu.  `StemApp::storage_menu` (`app/src/lib.rs`, near line 4542, wasm only) draws each entry of `listen::listed(&self.sessions, capturing)`: the name, ", separated", "Open" and "Forget".  `self.sessions` changes only through `refresh_storage`, after this page's own events.  A forget clears `self.session` and the job's `session` when they name the forgotten id.
* The end texts of a separation.  At `done` of a storage-path separation, `separation_stored` takes the job out of `self.separating` (near line 4391) and moves it into a task.  `stored_stems_arrived` makes the end text later, with `kept_text(&job, …)`, after `keep_stored_now` and the stem overviews.  `apply_inbox` applies `stored` last.  On the memory path, `apply_separated` makes the kept text before `store::save_stems` runs, and a task shows it after the save (near line 2600).
* The jobs.  `SeparationJob::name` is the name of its click (`separation_job` takes `self.song_name`; `SeparationJob::capture(name, cell)` takes the capture's name).  `song_name(&job)` and `kept_text(&job, …)` put it in the status line.  A capture's job gets its session from `take_capture_session`.
* A capture's click.  `begin_capture_separation` (near line 5083) sets `self.session` to `None`, opens the growing song, and keeps the earlier song and session in the `Link` (`earlier`, `earlier_session`).  It does not change `song_name`.  `show_earlier` sets `self.session` back, and opens the earlier song.  `follow_growing` sets `self.session` to the capture's id at the first sound.  After a failed end's open, the growing song stays, and `song_name` is still the earlier song's.
* The end of a capture.  `open_finished_capture` (near line 612) opens a capture with no separation through `open_capture`, which is `restore_stored`.  A growing song ends through `decode_at_the_stop`, then `keep_growing_stems` at `done`, then `end_growing_if_due`, which opens it through `open_capture`.  Each open reads `meta` with no lock.  `listen::listed` hides the capture only while its writes run.
* The status line.  `ui.label(&self.status)` under the transport (near line 3819), or `ui.heading(&self.status)` with no song (`lanes_view`).  The page shows no other title of the open song.
* Dialogs.  `listen::dialog`, `listen::setup` and `reset::dialog` are `egui::Modal`s in pure functions, which the native snapshot tests draw (`app/tests/listen.rs`, `app/tests/reset.rs`).  Only `app/tests/listen.rs` takes a render lock (`one_render_at_a_time`, TD-110).
* Browser test harnesses: `separation_tests` in `app/src/lib.rs` (a `Separator` whose posts are kept, with replies delivered by hand), `app/src/listen/web/tests/separate.rs` (`deliver`, `deliver_stored_and_done`, and `frame`, which runs only `poll_separator`, `apply_inbox` and `listen_dialog`), `app/src/save_tests.rs` (`page`, `FakeWorker`), and `app/src/decode_tests.rs` (the fake decode client, and each test that calls `restore_stored`).  `storage_menu` runs only in a real egui pass, which no browser test runs.

### Terms

* Rename: a change of the `name` line of a kept song's `meta`, and of each place on the page that shows it.
* The name rule: `store_meta::new_name(text)`.  It cleans the text as `Meta::to_text` does, and trims the spaces at each end.  An empty result is refused.

### The design, simplest first

#### The name and `meta`

* `store_meta::new_name(text: &str) -> Option<String>`: `clean`, then `trim`.  `None` when the result is empty.  So an empty name, a name of only spaces, and a name of only tabs or newlines are refused.  No length limit: names of dropped files have none today.
* `store::rename(id, name) -> Result<()>`, inside `saving(id, …)` and under `lock_meta(id)`: `meta_now(id)`, set `name`, then `write_bytes(&session_folder(id), "meta", …)`.  So a rename keeps each other line, and never makes a forgotten session again.  A forget of the same page waits for it.
* A rename does not change the `file` line.  Reason: the lanes take their names from it (`planned_sources`), and the `file` line names the original file, as for a dropped file.  Renaming a capture to "drums" must not make its lane a drums stem.

#### The page

* `StemApp::rename_song(id, text)` takes `new_name(text)`.  It does nothing for `None`: the old name stays.  Else it spawns `store::rename`.  Its result goes to the inbox, in a `Vec` of `(id, Result<name, error>)`, so two results between frames both apply.  Then `refresh_storage` runs.
* `apply_inbox`, on each rename that succeeded:
  * `song_name` becomes the new name when `self.session` is the id.
  * The running job's `name` becomes the new name when its `session` is the id (after `take_capture_session`).
  * `StemApp::renamed`, a map of id to `(name, token)`, keeps it.  `token` is `opens.get()` when the result applies.
  * The status line says `renamed_text(old, new)`: "Renamed \"<old>\" to \"<new>\"."  `apply_inbox` sets it after it joins the status of an open, so the open's text does not replace it.  Earlier status lines are not changed.  A job of another session keeps its name.
* An open that lands: when `renamed` has its session, with a token not less than the open's token, the open's name is the map's name, not `Opened::name`.  Reason: an open reads `meta` with no lock, so it can read the old name, then land after the rename.  An open with a later token read `meta` after the rename, so it takes `Opened::name`, which can hold a rename of another tab.  It also writes `(Opened::name, its token)` into the entry, so `job_name` never gives an older name than the open song's.
* The end texts of a separation take the name through one function, `StemApp::job_name(&job)`: the name of `renamed` for `job.session`, else `job.name`.  This covers `stored_stems_arrived`, `show_separated` and the kept text of the memory path.  The memory path's task gives its outcome to the inbox, and `apply_inbox` makes the text.  Reason: the job leaves `self.separating` at `done`, before its end text shows.
* On a failure, the status line says "Not renamed: <error>.", and nothing else changes.
* The rename is on for each entry of the Storage list, also while a separation writes that song's stems.  It is off only while the reset dialog shows or a reset runs (each `ResetStage` but `Closed`).  The capture whose writes run is not listed (`listen::listed`), so a growing capture gets no rename control until its writes end.

#### The capture's click

* `begin_capture_separation` sets `song_name` to the capture's name when it opens the growing song.  The `Link` keeps the earlier song's name with its session (`earlier_name`).  `show_earlier` sets `song_name` back to it.  So after a failed end's open, "Save" gives the capture's name, never the earlier song's.
* A capture with no separation does not open a song at the click (`begin_capture_separation` gives `None`).  The earlier song stays open with its name, so `song_name` stays.  The end's open sets the capture's name.  This is the "or clears it" reading of the parent's test case: `song_name` always names the song that shows.

#### The second tab

* `StemApp::storage_shown(open_now: bool)` keeps whether the Storage menu showed in the last frame.  When it shows now and did not before, it spawns `refresh_storage`.  `storage_menu` calls it with whether `menu_button` drew the menu.  The browser test calls the same function.  So a rename in another tab shows when the user opens the list again.  The first frame shows the old list, and the next frame the new one.
* A rename in a second tab can race a read-modify-write of `meta` in the first tab, since `lock_meta` holds for one page only.  The loser's write wins: the rename is lost, or the other tab's line goes back to its old value, which the next open or separation writes again.  The window is the time between one read of `meta` and its write.  M5 takes no cross-tab lock.  A new TD entry records it, with the fix and its cost: `lock_meta` also takes a Web Lock (`navigator.locks.request`) named for the session, as the stem worker's `storage_lock` does (`worker/src/web.rs`).  That changes the lock of each `meta` writer, so it needs its own tests in each browser.

#### The controls

* A new module, `app/src/rename.rs`, with pure UI functions that a native snapshot can draw, as `listen::dialog` does:
  * `Rename { id, old, text }`, the state of the dialog.  `text` starts as the old name.
  * `dialog(ctx, &mut Rename) -> Option<RenameOutcome>`: a modal with the title `RENAME_TITLE` ("Rename the song"), a one-line text field, `RENAME_BUTTON` ("Rename") and "Cancel".  Enter in the field is the same as the button.  Escape is "Cancel".  While `new_name(text)` is `None`, the button is off, its hover says `EMPTY_NAME_TEXT` ("A name needs at least one character that is not a space."), and Enter does nothing.
  * `storage_row(ui, &Row) -> Option<RowPress>`: one entry of the Storage list, moved out of `storage_menu`: the name, ", separated", "Open", `RENAME_ENTRY` ("Rename…") and "Forget", with today's enabled rules and hover texts.
  * `status_row(ui, status, offer) -> bool`: the status label, and `NAME_IT_BUTTON` ("Name it…") when `offer` is true.  It gives true at the click.
* `StemApp::name_offer: Option<String>`: the session of a capture after its stop.  It is set when the app takes the stop of a capture that kept a session, of each route, with or without a separation.  The button shows while `name_offer` is `self.session` and no capture starts or runs.  It opens the dialog for that session.  A rename of it, or a forget of it, clears `name_offer`.  When another song opens, `self.session` changes, and the button goes.
* The name from the route and the time stays the default: the user need not press "Name it…".
* The status row with the button can be taller than a label.  It is under the transport, not in the top bar.  Step 4 runs the e2e scenarios that click by position.

## Plan of work

Each step is one signed commit, after `cargo run -p xtask -- check --tier commit` (GIT-2).  Each new test fails first on an assert, then passes.  A stub that gives a wrong value makes the first run fail on an assert, not on `todo!()`.  Record each first failure in the Progress line of its step.  Stage each new file by name with `git add <path>`.  Never run `git add -A`.

The implementer does not edit `CLAUDE.md`, `.claude/**` or `plans/completed/listen-along.md`.  It gives each change there to the team leader as text.

Run one browser at a time across all agents (TD-105), and filter each `web-test` run (TD-104).  Never quit Safari, close a person's window, or delete Safari's swap files (TD-103).  Never run `Safari --version`.  Run one cargo build or test at a time in the main tree.  For each e2e and web-test run, set `STEMYLA_PERF_WEIGHTS` to `third_party/models/bs_roformer_sw.f16.safetensors` and `CHROMEDRIVER` to the driver of Chrome for Testing 158.  Check the exit code of each run.  `xtask e2e` serves `app/dist` and does not build it: run `(cd app && trunk build --release)` before each e2e run that must see a change.  A polling loop must not match its own command line, and each wait has a timeout.  Run each new or changed browser test in Chrome and in Safari before the commit, one browser run at a time.  A browser test must not depend on the browser that runs it, and never skips to get past a browser (TD-96).

### Step 1: the name rule and `store::rename`

`app/src/store_meta.rs`, `app/src/store.rs`.

* `store_meta::new_name` and `store::rename`, as "The name and `meta`" says.
* Unit tests of `new_name` (native): "  lloyd  " gives "lloyd"; "" , "   ", "\t\n" and "\r" give `None`; "beachape\tacme" gives "beachape acme"; a name with inner spaces keeps them.  A round trip through `Meta::to_text` and `Meta::parse` keeps the name.
* Browser tests in the tests of `app/src/store.rs` (filter `store::`):
  * A rename of a session with `file`, `stem`, `mix`, `decoded`, `stems-generation` and `stem-overviews` lines keeps each of them, and changes only the name.
  * After a rename, `store::list` gives the new name.
  * A rename of a forgotten session fails, and makes no folder.
  * A rename waits while this page holds `lock_meta` of the session, and the holder's write does not lose it: the holder writes a `stem` line, then the rename runs, and `meta` has both.
* A browser test in `app/src/decode_tests.rs` (filter `decode_tests`): after a rename, `restore_stored` gives the new name in `Opened::name` and its `meta`.  `store::list` and `restore_stored` are the reads of the page's start-up, so the rename stays after a reload.
* Acceptance: `cargo test -p app --lib store_meta`, `cargo run -p xtask -- web-test --browser chrome store::` and `cargo run -p xtask -- web-test --browser chrome decode_tests` pass, with the new tests, which failed first on an assert.  Stubs: a `new_name` that gives `Some` of the text as it is; a `rename` that writes a `Meta` with only the name; a `rename` with no `lock_meta`, with a sleep between its read and its write.  The same filters pass in Safari.

### Step 2: the rename on the page

`app/src/lib.rs`.

* `StemApp::rename_song`, the inbox's `renamed`, `StemApp::renamed`, and the changes of `apply_inbox` and of the forget, as "The page" says.  `renamed_text` is a pure function.
* Browser tests in a new file, `app/src/rename_tests.rs`, declared in `app/src/lib.rs` as `#[cfg(all(test, target_arch = "wasm32"))] mod rename_tests;` (filter `rename_tests`):
  * A rename of the open song: the Storage list's entry has the new name, `song_name` is the new name, and the file name of a save that starts after it starts with the new name.  The status line says `renamed_text`.
  * `rename_song` with "" and with "   ": `meta` keeps the old name, `song_name` and the job do not change, and no write runs.
  * A rename of a song whose storage-path separation runs (replies delivered by hand): at `done`, `meta` has the new name and the stems.  The end status names the new name.  Also with the rename delivered after `Done` and before the stems arrive.  A rename of another session leaves the job's name.
  * The same on the memory path, with the rename delivered while `save_stems` runs.
  * An open of the session that read `meta` before the rename and lands after it: `song_name` is the new name.  An open that starts after the rename and reads a later name in `meta` (as from another tab): `song_name` is that later name.
  * A failed rename (the session forgotten first): the status line says "Not renamed: …", and `song_name` does not change.
  * This page renames a song to "lloyd", then `meta` gets "acme" (as from another tab), then the page opens the song and separates it: `song_name` and the end text name "acme".
  * Two rename results in one inbox both apply.
* The memory path's task gives the session, the name, the count of stems and the seconds to the inbox, not the job: `SeparationJob` is not `Clone`.
* Browser tests in a new file, `app/src/listen/web/tests/rename.rs` (filter `listen::web::tests::rename`), with the helpers of `separate.rs` and `growing.rs`:
  * A rename between the stop and `done` of a growing capture: `keep_growing_stems` keeps the new name in `meta`, the Storage list shows it, and the end's `song_name` is the new name.  Run it in both orders of the stop's decode and `done`, as M4's trim test does.
  * The end's status of that separation names the new name, or names no song.
* Acceptance: `cargo run -p xtask -- web-test --browser chrome rename_tests` and `cargo run -p xtask -- web-test --browser chrome listen::web::tests::rename` pass, with the new tests, which failed first on an assert.  Stubs: an `apply_inbox` that ignores the renames; a `rename_song` that skips `new_name`; a job's name that does not change; a `job_name` that gives `job.name`; an open that takes `Opened::name`; an open that leaves the entry; an inbox that keeps one result.  The same filters pass in Safari, or each skip is named in Progress with its TD (TD-96, TD-116).

### Step 3: the name of a capture's click

`app/src/lib.rs`, `app/src/listen/growing.rs`.

* `song_name` at the click and `Link::earlier_name`, as "The capture's click" says.
* Browser tests in `app/src/listen/web/tests/rename.rs` (filter `listen::web::tests::rename`):
  * With the model ready, the click of a capture sets `song_name` to the capture's name.  A cancelled pick (`listen_started` with an error, which calls `show_earlier`, as `a_cancelled_pick_shows_the_earlier_song_again_or_none` in `growing.rs` does) gives the earlier song's name back.
  * After a failed end's open, `song_name` is the capture's name, not the earlier song's.
  * With no model, the click leaves the earlier song and its `song_name`.  After the end's open, `song_name` is the capture's name.
* Acceptance: `cargo run -p xtask -- web-test --browser chrome listen::web::tests` passes, with the new tests, which failed first on an assert.  Stubs: no change of `song_name` at the click; a `show_earlier` that keeps the capture's name.  The new tests pass in Safari, or each skip is named in Progress with its TD (TD-96, TD-116).

### Step 4: the controls

`app/src/rename.rs` (new), `app/src/lib.rs`, `app/tests/rename.rs` (new), `app/tests/snapshots/`.

* The dialog, the Storage row and the status row, as "The controls" says.  `storage_menu` draws each row through `rename::storage_row`, and opens the dialog at "Rename…".  The status label goes through `rename::status_row`.  `name_offer`, set at the stop of a capture that kept a session.
* `StemApp::storage_shown`, called from `storage_menu` ("The second tab").
* UI snapshot tests (native, `app/tests/rename.rs`, with a copy of the render lock of `app/tests/listen.rs`):
  * The dialog with the old name, and with an empty field.  With an empty field, "Rename" is off, and Enter gives no outcome.
  * "Rename" and Enter give the outcome with the text.  "Cancel" and Escape give `Cancelled`.
  * A Storage row of a song that is not open, of the open song, and of a song whose stems a separation writes.  Each press gives its `RowPress`.
  * The status row with and without "Name it…".
* Browser tests:
  * The second tab, in `app/src/rename_tests.rs`: `store::rename` of a listed session (as another tab writes it), then `storage_shown(true)` after `storage_shown(false)`: `self.sessions` has the new name after the inbox applies.  A second `storage_shown(true)` asks for no refresh.
  * In `app/src/listen/web/tests/rename.rs`: after the stop of a capture with no separation, and after the stop of a growing capture, `name_offer` is the capture's session.  A rename through the offer clears it.  An open of another song hides the button.
* Acceptance: `cargo test -p app --test rename` passes, with snapshots that a person can read in the PR.  `cargo test -p app --lib` passes.  `web-test --browser chrome rename_tests` and `web-test --browser chrome listen::web::tests::rename` pass, and the same in Safari.  Each new test failed first on an assert.  Stubs: a dialog whose button is always on; a menu that never asks for the refresh; a `name_offer` that is never set.  Then, after `(cd app && trunk build --release)`: `e2e playback --browser chrome`, `e2e capture --browser chrome`, `e2e capture-input --browser chrome` and `e2e capture-play --browser chrome --weights $STEMYLA_PERF_WEIGHTS` pass, each with exit code 0.

### Step 5: the docs and the debt

* `README.md`: the Storage menu renames a song, and the status line offers to name a capture after its stop.  The wording rule applies.
* `docs/ARCHITECTURE.md`, browser storage: a rename changes only the `name` line of `meta`, under `lock_meta`.  The `file` line keeps the original name, since the lanes take their names from it.
* `docs/tech-debt.md`: a new TD entry under "Known breaches" for the race of a rename in a second tab, with the fix of "The second tab" and its cost.  It breaks no rule.
* `docs/invariants.md`: no rule changes.  If a new test enforces a rule, name it in the rule's "Enforced by".
* The doc changes go in the commit of the step that makes the old text wrong (DOC-1).  Step 5 holds only what no earlier step held.
* Acceptance: `cargo run -p xtask -- docs-check` passes.

## Validation and acceptance

* `cargo run -p xtask -- check --tier push` passes.
* `cargo test -p app --lib`, `cargo test -p app --test rename` and `cargo test -p app --test listen` pass.
* `cargo run -p xtask -- web-test --browser chrome <filter>` runs each new browser test, and each passes.  The same runs pass in Safari, or each skip is named with its TD.
* `e2e playback`, `e2e capture`, `e2e capture-input` and `e2e capture-play` (the last with `--weights $STEMYLA_PERF_WEIGHTS`) pass in Chrome.
* By hand, once, in the PR: rename a kept song in Chrome and in Safari, reload, and see the new name in the Storage list.  If no person did it, the PR lists it under "Not verified".

## Idempotence and recovery

Each step is one commit on the branch.  A step can stop after any commit, and the next session reads Progress.  A rename writes `meta` in one step (a write stream's `close()`), so a stop of the page keeps the old name or the new one.  Nothing in M5 changes the layout of a session, so a revert of M5 keeps each kept song.

## Progress

* [x] 2026-12-07: the plan written (team leader), and reviewed in 2 rounds by Plan agents: round 1 gave 4 should-fix findings and 6 nits, round 2 gave 3 should-fix findings.  Each one is fixed in this text.
* [x] Step 1: the name rule and `store::rename` (2026-12-07).  First failures, each on an assert:
  * `new_name` that gives `Some` of the text: `a_new_name_is_cleaned_and_trimmed` (`Some("  lloyd  ")` against `Some("lloyd")`), `an_empty_new_name_is_refused` (`Some("")` against `None`) and `a_new_name_stays_through_meta` (the round trip gave " beachape acme ").
  * `rename` that writes a `Meta` with only the name: `a_rename_keeps_each_other_line_of_meta` ("only the name changes") and `a_rename_waits_for_the_lock_of_meta_and_keeps_the_holders_line` ("the holder's line stays").
  * `rename` with no `lock_meta`, a sleep between its read and its write, and a write through `write` (which makes the folder): `a_rename_waits_for_the_lock_of_meta_and_keeps_the_holders_line` ("the rename waits for the lock") and `a_rename_of_a_forgotten_session_fails_and_makes_no_folder` ("the rename fails").
  * `rename` that writes nothing: `the_list_gives_the_new_name_after_a_rename` (the list gave "acme").
  * `a_renamed_song_opens_and_lists_with_its_new_name` failed first on an `expect` with the first stub (the `meta` lost its `file` line), and then had an assert put before it.  It failed on that assert ("the renamed song opens") with the same stub; it passed with the second stub.
  * Then `cargo test -p app --lib store_meta`, and `web-test` with `store::` and with `decode_tests`, pass in Chrome and in Safari.
* [x] Step 2: the rename on the page (2026-12-07).  First failures, each on an assert:
  * `apply_inbox` that ignores the renames: six of the eight tests of `rename_tests` (for example `a_rename_of_the_open_song_names_its_entry_and_a_later_save`, "song_name" gave `Some("acme")`, and `a_failed_rename_says_why_and_keeps_the_name`, the status was the song's text).
  * `rename_song` that skips `new_name`: `an_empty_name_is_refused_and_writes_nothing` ("no write" gave "whole whole").
  * An open that leaves the entry: `a_rename_of_another_tab_wins_after_an_open` (the end text named "lloyd") and `an_open_takes_the_newest_name` ("job_name gives the open song's name").
  * `store::rename` that writes nothing: `listen::web::tests::rename::a_rename_between_the_stop_and_done_stays_through_the_end` ("StopThenDone: the name in meta").
  * The other stubs of the plan, each in its own run, fail the tests that they aim at: a `job_name` that gives `job.name` (three tests), an open that takes `Opened::name` (two), a job's name that does not change (`BeforeDone: the job's name`), and an inbox that keeps one result (`two_rename_results_in_one_inbox_both_apply`).
  * Then `web-test` with `rename_tests` and with `listen::web::tests::rename` passes in Chrome and in Safari.  In Safari, the capture test skips, as each capture test does there: the browser holds the audio context back (TD-96).
* [x] Step 3: the name of a capture's click (2026-12-07).  First failures, each on an assert:
  * No change of `song_name` at the click: `the_click_names_the_capture_and_a_cancelled_pick_names_the_earlier_song` ("the capture's name" gave `Some("acme")`) and `a_failed_end_keeps_the_name_of_the_capture` (`None`).
  * A `show_earlier` that keeps the capture's name: `the_click_names_the_capture_and_a_cancelled_pick_names_the_earlier_song` ("the earlier song's name").
  * A click that sets `song_name` before it checks the model: `with_no_model_the_earlier_name_stays_until_the_end_opens_the_capture` ("the earlier song shows").
  * Then `web-test --browser chrome listen::web::tests` passes (102 tests), and `listen::web::tests::rename` passes in Safari.  In Safari, the three tests that capture skip (TD-96); the test of the click runs.
* [x] Step 4: the controls (2026-12-07).  First failures, each on an assert:
  * Native (`cargo test -p app --test rename`), with a dialog whose button is always on, a Storage row that gives no press, and a status row with no button: `an_empty_name_turns_rename_off_and_enter_does_nothing` ("Rename is off"), `each_button_of_an_entry_gives_its_press` ("Open"), `the_open_song_has_no_open_and_a_separating_song_cannot_be_forgotten` ("a rename is on while a separation writes the stems") and `name_it_shows_only_with_the_offer_and_gives_its_click`.  `enter_in_the_field_gives_the_text_of_the_field` failed too, on a real fault (see Surprises).  `snapshots` failed with no PNG.
  * Native, with a dialog whose field starts empty, which gives the old name, and which ignores "Cancel" and Escape: `the_dialog_starts_with_the_old_name`, `rename_gives_the_text_of_the_field` and `cancel_and_escape_close_the_dialog`.
  * Browser, with a menu that never asks for the refresh: `a_rename_in_another_tab_shows_when_the_list_opens_again` ("the open of the list asks for the sessions").  With a `name_offer` that is never set: `the_stop_of_a_capture_offers_to_name_it_until_another_song_opens` and `a_rename_through_the_offer_ends_it` ("the offer").
  * Then `cargo test -p app --test rename` passes with 5 snapshots (`rename_dialog`, `rename_dialog_empty`, `rename_storage_rows`, `rename_status`, `rename_status_name_it`).  `web-test` with `rename_tests` and with `listen::web::tests::rename` passes in Chrome and in Safari; in Safari the capture tests skip (TD-96).  After `trunk build --release`, `e2e playback`, `e2e capture`, `e2e capture-input` and `e2e capture-play --weights` pass in Chrome, each with exit code 0.  No click position missed, so the layout and the scenarios do not change.
  * The command and the list of snapshot tests now name `app/tests/rename.rs`: VERIFY-1 in `docs/invariants.md`, `docs/working-with-agents.md`, and the hint of `no_build_file_updates_snapshots` (`xtask/src/rules.rs`).
* [x] Step 5: the docs and the debt (2026-12-07).  `README.md` says that the Storage menu renames a song, and that "Name it…" names a capture after its stop.  `docs/ARCHITECTURE.md` (browser storage) says what a rename writes, and why the `file` line stays.  TD-123 records the race of a rename in another tab, with its fix and its cost.  `a_rename_keeps_each_other_line_of_meta` now also spies on `write`: a rename makes one write of `meta`, as a whole array (MEM-5).  It failed first with a stub that writes `meta` twice ("whole whole").  A stub that writes a view does not fail it: `st_write` makes each view whole, which `a_view_is_written_whole` checks.  MEM-5 names the test.  `docs-check` passes, and the test passes in Chrome and in Safari.
* [x] Review round 1 fixes (2026-12-07).  First failures, each on an assert:
  * Finding 1-1: `a_cancelled_pick_gives_back_the_new_name_of_a_renamed_earlier_song` at the code of Step 4 ("the new name" gave `Some("acme")`).  Now `show_earlier` takes the name of `StemApp::renamed` for the earlier session first.
  * Finding 1-7: `rename::rename_enabled` that gives `resetting`: `rename_is_off_only_while_a_reset_runs` ("on, also while a song separates").  A Storage row whose "Rename…" is always on: `rename_is_off_in_an_entry_that_cannot_rename` ("Rename… is off").  A `StemApp::rename_on` that gives true: `rename_is_on_while_a_song_separates_and_off_during_a_reset` ("off while a reset runs").  No snapshot changed.
  * Nit 1-2: `store::rename` with no `saving`: `a_forget_waits_for_a_rename_in_flight` ("the forget waits while the rename runs").
  * Findings 1-4, 1-5 and 1-6 and nits 1-3 and 1-9 change docs and the harness: `docs/ARCHITECTURE.md`, `README.md`, TD-123, and MEM-5 in `docs/invariants.md`.  `app/src/rename_tests.rs` goes in `exclude_globs` of `.cargo/mutants.toml`, and `renamed_text` gets `mutants::skip`.
  * Then `web-test rename` passes in Chrome and in Safari (23 tests), and `cargo test -p app --test rename` and `rename::tests` pass.  In Safari, 5 of the 7 tests of `listen::web::tests::rename` skip, since they run a capture and Safari holds the audio context back (TD-96).  Those 5 run in Chrome only.
* [x] Review round 2 fixes (2026-12-07).  First failures, each on an assert, in one run with the stubs:
  * Nit 2-2: `StemApp::storage_row_of` builds each Storage entry, and `storage_menu` calls it.  With a row of `can_rename: true`: `the_storage_entry_follows_the_separation_the_reset_and_the_open_song` ("Rename is off during a reset").
  * Nit 2-6: `held_stems_of_a_failed_open_name_the_new_name` at the code of round 1 (the status named "acme").  Now `HeldStems` keeps the name of the click and the seconds, and `StemApp::held_text` makes the text when the open fails, through `name_for`.
  * Nit 2-7: with a `name_offered` that reads only `name_offer`: `the_offer_needs_the_capture_to_be_the_open_song` ("no offer with another song") and `the_offer_waits_while_a_capture_starts` ("no offer while a capture starts").  Both run with no capture, so they run in Safari too.
  * Finding 2-1: `rename_on`, `storage_row_of` and `held_text` have `mutants::skip`.  The other wasm32-only functions that M5 added to `app/src/lib.rs` had it already.  `name_offered`, `job_name` and `name_for` have a native variant, so they stay in.
  * Nit 2-3: the texts say that "Rename…" is off while the reset dialog shows or a reset runs.  Nit 2-8: the unit tests of `app/src/rename.rs` are at its end.
  * Then `web-test rename` passes in Chrome and in Safari (27 tests; in Safari the 5 capture tests of `listen::web::tests::rename` skip, TD-96).  `separation_tests` passes in Chrome.  `stems_not_kept_for_a_song_being_opened_say_so` passes in Safari, and `a_restored_session_plays_its_lanes_from_storage` passes in both browsers.  `cargo test -p app --test rename` and `rename::tests` pass.
* [x] Review rounds (2026-12-07), base `41c63f3`, review log `reviews/listen-along-capture-2026-11-28-m5.md`:
  * Round 1 (at `75d476a`): 10 agents.  Mutants: tested 61, caught 16, missed 44; each missed mutant refuted (wasm32-only code).  2 significant should-fix findings (1-1, a stale name after `show_earlier`; 1-7, no test of the rule of "Rename…"), 3 doc should-fix findings and 4 nits.  All fixed in `cd39949`, but nit 1-8, which the orchestrator fixed in the parent plan (`5dec42d`).
  * Round 2 (at `5dec42d`): 6 agents.  Mutants: tested 6, caught 3, missed 3, merged into 2-1.  One should-fix finding (2-1, `rename_on` with no `mutants::skip`) and 7 nits.  All fixed in `a6d311f`, but nit 2-5, which the orchestrator fixed in the parent plan (`4c490ff`).
  * Round 3 (at `4c490ff`): 2 agents.  Mutants: tested 1, caught 1.  No findings, so it is the last round (decision 0024).
* [x] Intent review fix I1 (2026-12-07).  The rename dialog selects the whole text of its field when the field first has the focus, so typing replaces the old name.  `typing_replaces_the_old_name_then_adds_to_the_new_one` failed first on its assert: the outcome was "Input capture 2026-12-06 16-51lloyd acme", not "lloyd acme".  It also checks that a later frame does not select again, and that an arrow key ends the selection.  The snapshot `rename_dialog.png` changed: it shows the selection.  `cargo test -p app --test rename` and `cargo test -p app --lib` pass.
* [x] Review round 4 fixes (2026-12-07).  Finding 4-1: a dialog opened from the keyboard (Tab, then Enter on the button) did not select the old name, since the button kept the focus at the dialog's first frame.  `a_dialog_opened_from_the_keyboard_selects_the_old_name` failed first on its assert: the outcome was "Input capture 2026-12-06 16-51lloyd", not "lloyd".  Now the dialog selects once the field has the focus.  No snapshot changed.  `cargo test -p app --test rename` (12 tests) and `cargo test -p app --lib` pass.
* [x] Intent review fix I2-1 (2026-12-07).  Each Storage entry shows its name and ", separated" on a line of their own, which wraps, and its buttons on the line under it.  `an_entry_with_a_long_name_fits_a_phone` failed first on its assert: in a harness 390 points wide, with a separated entry of a 60-character name, "Open" ended at 460.3.  The snapshot `rename_storage_rows.png` changed: each entry now takes two lines.  `cargo test -p app --test rename`, `cargo test -p app --test ui` and `cargo test -p app --lib` pass.  Only `e2e capture` clicks a Storage entry ("Open", in its part of a reload).  After `trunk build --release`, it failed in Chrome with exit code 1: the click at (676, 82) missed "Open".  `OPEN_X` and `OPEN_Y` in `xtask/src/e2e.rs` move to (496, 100), from its screenshot.  Then `e2e capture --browser chrome` passes, with exit code 0.  No message written by hand changed, so PROTO-1 is not touched.
* [x] Review round 6 fixes (2026-12-07).  Finding 6-1: `an_entry_with_a_long_name_fits_a_phone` now also checks that the name ends at or before 390 points, and that it takes more than one line (more than 1.5 times the height of "Forget").  With a stub that does not wrap the name (`Label::extend`), it failed first on its assert: "the name ends at 412.1875, past 390".  With the code of I2-1 it passes.  No product code changed.  `cargo test -p app --test rename` passes (13 tests).
* [x] Intent review fixes I3-1 and I3-2 (2026-12-07).  `rename::storage_list` draws the entries of the Storage list in a vertical scroll area, with 4 points between two entries, and `storage_menu` calls it.  The text above the list, "Remove the model from this browser" and "Reset…" stay outside the scroll area.  `a_long_list_scrolls_on_a_short_screen` failed first on its assert, with a `storage_list` that has no scroll area: "the list ends at 861, past 500".  The snapshot `rename_storage_rows.png` changed: it shows the space between entries, and its harness is 20 points higher, so the frame shows whole.  `cargo test -p app --test rename`, `cargo test -p app --test ui` and `cargo test -p app --lib` pass.  After `trunk build --release`, `e2e capture --browser chrome` passes, with exit code 0, and "Open" stays at (496, 100).
* [x] Review round 8 fixes (2026-12-07).  Finding 8-1: `a_long_list_scrolls_on_a_short_screen` now asserts that the list is no higher than its `max_height`.  With a `storage_list` that ignores `max_height`, it failed first on its assert: "the list is 484 high, more than its max_height of 384".  The room of the list is now `rename::list_room`, a native function that `storage_menu` calls, with `rename::STORAGE_MENU_ROOM`.  `the_list_takes_the_screen_less_the_room_of_the_menu` tests it.  With a `list_room` that has no floor, it failed first on its assert ("a floor of 80 points": 10.0, not 80.0).  `cargo test -p app --test rename` (15 tests) and `cargo test -p app --lib` pass.
* [x] Outside review fixes O1 to O3 (2026-12-07).  First failures, each on an assert, at the code before each fix:
  * O1: `Script::PartAt(n)` of the fake writer writes half of block `n`, then fails it.  A new case of `a_silent_capture_cancels_and_a_failed_write_ends_with_its_frames` failed: the last `capture_grow` ended the separation with 11,150 frames, not a cancel.  Now a `write-end` that fails after `Stop::WriteFailed` cancels the capture's separation.
  * O2: `a_capture_shorter_than_one_block_starts_after_its_end` (`app/src/playback_tests/growing.rs`) failed with "no start within 3 s".  Now `start_if_due` needs an edge above 0, not one block.
  * O3: the cases `session: 5` and `session: null` of `a_capture_message_with_a_missing_or_wrong_field_is_refused` failed: `session: 5` decoded.  Now a capture refuses a `session` of any type.
  * Then each changed test passes in Chrome and in Safari, and the `growing` filter (41 tests of `app`) passes in both.  In Safari, the O1 test, `a_failed_block_ends_the_capture_and_keeps_its_session` and the capture tests of the `growing` filter skip, since Safari holds the audio context back (TD-96).  The O2 and O3 tests run in Safari.
* [x] Review rounds after the intent review (2026-12-07), in the same run:
  * Round 4 (at `1125650`, since `4c490ff`): 4 agents.  Mutants: tested 1, caught 1.  One significant should-fix finding (4-1, the selection of a dialog opened from the keyboard), fixed in `f72577f`.  Three doc nits (4-2 to 4-4) are reported, not fixed.
  * Round 5 (at `f72577f`, since `1125650`): 2 agents.  No mutants in the diff.  One doc nit (5-1) is reported, not fixed.  It was the last round before the second intent review.
  * Round 6 (at `9a58112`, since `f72577f`): 4 agents.  No mutants in the diff.  One should-fix finding on VERIFY-1 (6-1, no test that the Storage name wraps), fixed in `1205f30`.  Two nits (6-2, 6-3) are reported, not fixed.
  * Round 7 (at `1205f30`, since `9a58112`): 1 agent.  No mutants in the diff.  No findings.  It was the last round before the third intent review.
  * Round 8 (at `3559efb`, since `1205f30`): 3 agents.  No mutants in the diff.  One should-fix finding on VERIFY-1 (8-1, no test of the max height of the Storage list), fixed in `0f9cd8d`.  One doc nit (8-2) is reported, not fixed.
  * Round 9 (at `0f9cd8d`, since `3559efb`): 2 agents.  Mutants: tested 5, caught 5.  One nit (9-1) is reported, not fixed.  It is the last round (decision 0024).
* [x] Review round 10 fixes (2026-12-07).  Finding 10-1: the docs of the cancel of a capture's separation now give its third cause, a block written in part.  Finding 10-4: `a_failure_before_the_start_time_gives_no_start` (`app/src/playback_tests/growing.rs`) checks that a failure before the start's time gives no start.  With no edge term in `start_if_due`, it failed first on its assert ("a start after the failure").  Finding 10-7: `a_part_written_block_of_a_growing_song_opens_it_with_no_stems` checks the cancel of a growing song and the failure of its link.  It failed first on its asserts with two stubs: no cancel of a part-written block, and no `link.fail()` at the cancel's error.  Both tests pass in Chrome and in Safari.
* [x] Review round 11 fixes (2026-12-07).  Finding 11-1: the test of 10-7 now checks that the stop takes M2's path.  After the stop's frame, the growing song has ended and the open has started.  After the open, the status line says why the capture stopped.  With no `!link.failed()` guard on M3's stop path, it failed first on its assert ("M2's path ends the growing song").  It passes in Chrome and in Safari.
* [x] Review rounds after the outside review (2026-12-07), in the same run:
  * Round 10 (at `013ad6c`, since `0f9cd8d`): 10 agents.  Mutants: tested 3, missed 2, unviable 1.  Both missed mutants are refuted: the code runs on wasm32 only, and browser tests catch them.  One significant should-fix (10-1) and two findings on VERIFY-1 (10-4, pre-existing, and 10-7) are fixed in `8a681b1`.  Four nits (10-2, 10-3, 10-5, 10-6) are reported, not fixed.
  * Round 11 (at `8a681b1`, since `013ad6c`): 5 agents.  No mutants in the diff.  One finding on VERIFY-1 (11-1) is fixed in `9ad81ae`.  Two nits (11-2, 11-3) are reported, not fixed.
  * Round 12 (at `9ad81ae`, since `8a681b1`): 2 agents.  No mutants in the diff.  No findings.  It is the last round (decision 0024).
  * Rounds 10 to 12: 17 agents, 1,182,827 tokens, 26.9 wall minutes, 0 interventions.

## Surprises and discoveries

* 2026-12-07 (Step 4): the first dialog asked for the focus of its field after the field, whenever no widget had it.  Enter in a one-line field gives up the focus inside the field, so the dialog took it back in the same frame, and `lost_focus` stayed false.  So Enter did nothing.  `enter_in_the_field_gives_the_text_of_the_field` found it.  Now the dialog reads the focus before it draws the field.
* 2026-12-07 (Step 2): in Safari, `web-test` holds back each audio context, so each test that runs a capture skips there (TD-96).  The rename tests of a capture run in Chrome only.  The tests of the click and of the page run in both browsers.

## Decision log

* 2026-12-07, agent: a rename does not change the `file` line.  Reason: the lanes take their names from it, so a capture renamed to "drums" would become a drums stem.
* 2026-12-07, agent: M5 takes no cross-tab lock of `meta`, and a TD entry records the race with its fix.  Reason: the parent's test case needs only a refresh of the list when it opens.  A Web Lock in `lock_meta` changes each writer of `meta`.
* 2026-12-07, agent: the page applies a rename to `song_name` and to the job only after the write succeeds.  An open that started before the result applied takes the renamed name.  The end texts of a separation take the name through `job_name`.  Reason: an open reads `meta` with no lock, and a job leaves `self.separating` at `done`, before its end text shows (plan review round 1).
* 2026-12-07, agent (plan review round 2): an open that lands after the rename's entry writes its own name into the entry.  A forget does not touch `renamed`.  Reason: `job_name` must not give an older name than the open song's; and no reader uses the entry of a forgotten id, since ids are never used again (`store::new_id`).
* 2026-12-07, agent: a capture with no separation leaves the earlier song and its `song_name` at the click.  Reason: `song_name` names the song that shows, and the earlier song shows until the end's open (plan review round 1).
* 2026-12-07, agent (Step 2): a rename's result in the inbox holds the old name too, as `rename_song` read it.  Reason: `renamed_text` needs it, and the list that the inbox applies first can already hold the new name.
* 2026-12-07, agent (Step 2): the memory path's text and `job_name` use one lookup, `StemApp::name_for`.  Reason: one stub then covers both, and the two cannot drift.
* 2026-12-07, agent (Step 2): the capture test of a rename between the stop and `done` runs through `end_around` in `growing.rs`, which is `end_with` with a hook after the capture's stop.  The hook waits for the saves into the session (`store::test_settled`).  Reason: the end of a growing song has one harness, and the hook keeps it.
* 2026-12-07, agent (review round 1, finding 1-7): the rule of "Rename…" is `rename::rename_enabled(resetting)`, a pure function with a native test.  `StemApp::rename_on` gives it the app's state, and a browser test checks it with a separation and with a reset.  Reason: the rule has one input, and the native test runs in CI's `test` job.
* 2026-12-07, agent (review round 2, nit 2-6): held stems keep the parts of their text, not the text, and the page makes it when the open fails.  Reason: one place makes the text, through `name_for`, so a rename at any time before it shows.  A rebuild in `rename_arrived` would be a second place.
* 2026-12-07, agent (intent review of M5, round 1): finding I1.  When its field first has the focus, the rename dialog selects the whole text of the field, through the field's `TextEditState`.  `Rename::selected` records that it did, so a later frame keeps the cursor of the user.  Reason: a person nearly always replaces the name from the route and the time, and on a phone a delete of about 30 characters is slow.  An arrow key still ends the selection, so the old name stays easy to edit.
* 2026-12-07, agent (intent review of M5, round 2): finding I2-1.  Each Storage entry shows its name on a line of its own, which wraps, and its buttons on the line under it.  Reason: egui does not wrap a label in a horizontal row, so on a phone a long name pushed "Rename…" and "Forget" off the screen.  Then a person could not rename a song back.  Two lines need no new module.
* 2026-12-07, agent (intent review of M5, round 3): findings I3-1 and I3-2.  Only the entries of the Storage list scroll, in a scroll area of the screen's height less `rename::STORAGE_MENU_ROOM` (190 points), at least 80 points (`rename::list_room`).  A space of 4 points separates two entries.  Reason: an egui menu does not scroll, so on a short screen the entries below the edge, "Remove the model" and "Reset…" were out of reach.  The space makes clear where an entry ends, since each entry has two lines.
* 2026-12-07, agent (outside review of the PR): O1, O2 and O3.  O1: after a failed write, the page cancels the capture's separation when `write-end` fails, since then the failed block was written in part, and the open decodes more frames than the stems hold.  A write that wrote nothing keeps its stems.  A cut of the file to the whole blocks would keep the stems, but needs a new truncate message of the write worker, so the simplest fix is the cancel.  O2: the automatic start needs an edge above 0.  While the song grows, the edge is a whole number of blocks, so nothing changes there.  The start delay of the first `stored` still applies after the end, as for a capture of 1 s: it is bounded, and is 0 when chunk 0 has no time.  So the fix needs no more.  O3: a capture refuses a present `session` of any type, as `capture_grow` and `mix` check it.  No message written by hand in `xtask/e2e/worker.js` sends `capture` with `session`, so PROTO-1 needs no change there.
* 2026-12-07, agent: the controls are a modal dialog, opened from a "Rename…" button in each Storage row and from "Name it…" in the status row.  Reason: the other dialogs of the page are modals in pure functions, which the native snapshots draw.

## Outcomes and retrospective

Achieved, by the parent's M5 goals and acceptance:

* The user can rename each kept song from the Storage list.  The new name is the `name` line of `meta`, so the list, a reload and the file names of "Save" use it.  The `file` line stays, since the lanes take their names from it.
* An empty name, or a name of only spaces, is refused, and the old name stays.
* A rename while the song separates keeps the stems and the separation, and the end text names the new name, on the storage path and the memory path.  A rename between the stop of a capture and `done` stays through the end.
* The click of a capture names the open song with the capture's name.  A cancelled pick, or a capture that keeps nothing, gives back the earlier song's name, or its new name after a rename.
* After the stop of a capture, the status row offers "Name it…" while the capture is the open song.
* The Storage list reads the sessions again each time it opens, so a rename in another tab shows.
* Each test case of the parent's M5 section has a browser test that failed first on an assert, and the controls have native snapshots.  Three review rounds: the last one had no findings.

Not achieved:

* A rename in a second tab can race a write of `meta` in this tab, since `lock_meta` holds for one page only (TD-123).
* No person renamed a song by hand in Chrome and in Safari, then reloaded.  The PR lists it under "Not verified".
* In Safari, each new test that runs a capture skips, as each capture test does there (TD-96, TD-116).  Those tests run in Chrome only.

To do differently:

* Check each wasm32-only function that a step adds to a shared file for `mutants::skip` before the commit.  Rounds 1 and 2 each found such a function by its missed mutants.
* List each doc that names a set of files, such as the snapshot tests, when a step adds one.  Round 1 found a README row that the step missed.
* Make a text from its parts where it shows, not where its event comes.  Rounds 1 and 2 each found a text that kept a name from before a rename.

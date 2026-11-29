# Listen-along, M2: separate while the capture continues

## Purpose

This is the milestone plan for M2 of `plans/active/listen-along.md`.  The parent's M2 section stays the criteria.  After M2, a capture with the model loaded separates while it grows.  The worker writes the stems into the capture's own session.  When the user stops, the last chunks finish, and the capture opens with its stems.  The stems are the same as a separation of the whole capture file.

M2 does not play the stems while the capture grows (M3).  The capture is still not the open song while it grows (M3).  M2 does not trim the zeros at the end of a capture (M4).

Readers: the implementer, the review agents of M2's rounds, the orchestrator, and the team leaders of M3 and M4.

## Context and orientation

The state at the start, on 2026-11-29, at commit `b401588` on branch `listen-along/capture-2026-11-28`.  The review base of M2 is `b401588`.  The parent's "Context and orientation" gives the open path, the separation, the demixer and playback.  `plans/completed/listen-along-m1.md` gives what M1 built.  This section adds only what M2 needs.

### The decisions that M2 follows

* The maintainer's answers 1 to 8 in the parent's "Decisions for the maintainer".  Decision 9 is open.  Until the maintainer answers, `app/src/listen/holding.rs` stays as it is (TD-111).
* M1 keeps the capture as a 32-bit float WAV, `sessions/<id>/src/0.wav`, in its own session.  The file has 44 header bytes, with a streaming header until the stop.  The capture is not the open song in M2.
* The parent's M2 goals and test cases (intent review of M1).
* `capture_put` drops the block that the write worker gives back.  M2 makes it give the block back only if the fallback of Step 1 needs it.
* The capture file's `lastModified` changes at each write.  So the growing source does not use `StoredMix::unchanged`.
* The UI text never names a music app or a streaming source.  Plans, docs, commit messages and the PR say "streaming source", and name no service.

### The code that M2 uses

* `roformer::demix::Demixer` (`roformer/src/demix.rs`): `new` reads `source.frames()` once.  `padded` is `frames > 2 * border && border > 0`.  `total`, `frame`, `span`, `whole`, `length`, `weight` and `take_ready` use `frames`.  The tests `streamed_segments_match_the_whole_song_result_exactly` and `finish_alone_matches_the_whole_song_result_exactly` compare the output bit for bit with `reference`, over `STREAM_CASES`.
* The default chunk is `roformer::CHUNK` (588,800 frames, 13.35 s), and `roformer::OVERLAP` is 2.  So `step` is 294,400 frames (6.68 s), and `border` is `chunk - step`, also 294,400.  The page query can set `chunk` and `overlap` (`stem_protocol::Settings::from_query`).
* The worker (`worker/src/web.rs`): `handle` runs each message as its own task.  `init`, `model`, `download`, `forget_model`, `separate`, `selftest` and `bench` wait for their turn (`Held::turn`), in the order sent.  Other messages run at once.  `separate_mix` makes a `Demixer` over `StoredMix` (`worker/src/web/mix.rs`), and `separate_song` writes the stems through `StemWriter` (`worker/src/web/stems.rs`).
* `StoredMix` gets the file once with `getFile()`, and reads each span with `FileReaderSync` (`blob_range`).  Each span is at most one chunk (MEM-1).
* `StemWriter::open(len)` refuses a segment past `len`.  `finish` needs `frames == len`.
* `Reply::Stored { frames, len }` after each segment.  `stored_at_done` (`app/src/separator.rs`) needs the last `stored` to have `frames == len` at `done`.
* The page (`app/src/lib.rs`): `self.separating` is the one job slot.  `separate_enabled`, `forget_enabled` and `SeparationJob::destination` (`StemsGo::Show`, `Kept`, `Discarded`) decide what a job does.  `separation_stored` calls `store::keep_stored_stems`, which holds `lock_meta` for the session.
* The capture glue (`app/src/listen/web.rs`): the worklet port's `onmessage` runs `on_block`, then `write_chain` calls `store::capture_put`.  `finish` ends the file.  These run while the app's tab is hidden.  egui frames do not run then: a hidden tab gets no animation frames, and its timers are slow (M1's design).
* The write worker (`writer/src/web.rs`): `write_block` opens a sync access handle for each block, writes, flushes and closes it.  So the capture file has no open handle between writes.
* `docs/references/browser-quirks.md`, "Safari reads a stored file as it is when read": Chrome refuses a read of a `File` after a later write (NotReadableError).  Safari reads the bytes on disk now.  No source settles whether `getFile()` fails while another worker holds a sync access handle.  MDN and a web-platform test show only that a second handle and a writable stream are refused ([createSyncAccessHandle](https://developer.mozilla.org/en-US/docs/Web/API/FileSystemFileHandle/createSyncAccessHandle), [WPT lock test](https://chromium.googlesource.com/external/w3c/web-platform-tests/+/refs/tags/merge_pr_40590/fs/FileSystemFileHandle-sync-access-handle-writable-lock.https.tentative.worker.js), read on 2026-11-29).  So Step 1 measures it.
* Tests: the worker's browser tests (`worker/src/web/tests.rs`) run in a dedicated worker, with fake networks (`FakeNetwork`).  The app's browser tests use the fake writer and a fake separation worker (`deliver`, `spy_on_post` in `app/src/separator.rs`).  `xtask e2e capture` uses Chrome's fake input device on macOS (TD-109).

### Terms

* Growing separation: a separation whose input is a capture file that grows.
* Known frames: the frames of the capture file that the page told the worker it wrote.
* The end: the page's message that the capture stopped, with its final frames.
* Whole path: `Demixer::new` over a source whose frames are known at the start.

### The design, simplest first

* The job slot.  When the user presses "A browser tab", the model is ready, and browser storage has room, the page posts the capture's separation at once.  The click runs in an egui frame, while the app's tab is still in front.  The capture's job takes the one job slot from that click to its `done`, `error` or `unstored`.  So "Separate 6 stems" is off while the page listens.  "Listen…" is off while a separation runs, so every capture with the model ready separates while it grows.  With no model ready at the click, or no room, the capture separates only when the user presses "Separate 6 stems" after the stop, as in M1.
* The bookkeeping at the click.  `Separator::separate_capture` records `Posted::Storage(None)`, so `done` goes to the storage path, not to the memory path's assembly.  It sets `running`, so "Remove the model from this browser" is off during the capture (`app/src/lib.rs`, the model menu).
* Room in browser storage.  At the click, the page reads the cached `self.usage`, from the last `refresh_storage`, in the frame.  `store::usage()` is async, so the click does not call it.  The page posts the capture's separation only if `quota - used` holds 10 minutes of capture, its stems and the `mix.f32` of the stop's open: `capture_room_needs(26_460_000)` (review round 3).  A longer capture can still fill browser storage (a TD entry).  Then the first write that fails decides.  A stem write gives `unstored`, and the worker removes its `.part` files, so the capture goes on.  A capture write stops listening, as in M1.
* `unstored` of the capture's job.  The page does not call `forget_mix`: the capture's session has no `mix.f32` while it grows, and after the stop the open writes one that the song plays from.  It does not separate again on the memory path.  While the page listens, the status row says: "Browser storage failed (<the worker's reason>), so the stems of this capture are not kept.  Listening goes on."  After the stop, the status line says the same, with no last sentence (`listen::unstored_text`, review round 3).  Then the user can press "Separate 6 stems".
* The session of the job, outside egui frames.  The capture's job and the `Feed` share one `Rc<RefCell<Option<String>>>`, in a second field of the job, `capture_session`.  `write_chain` sets the cell when `capture_open` succeeds, before it posts the first `capture_grow`.  At the top of `poll_separator`, before `take_events`, the page copies the cell into `job.session` while `session` is `None`.  So each reader of `session` works with no change: `destination`, `forget_enabled`, `show_separated`, `separation_unstored`, `separation_stored`, the forget handler and `publish_separating`.  Reason: the user can stop the sharing from the captured tab while the app's tab is hidden.  Then the end, the last chunks and `done` all come before the next egui frame.  `poll_separator` runs before `apply_inbox` in that frame, and `listen_started` reaches `self.listen` only in `apply_inbox`.
* The messages.  The request `{type: "separate", capture: n}` names a capture by a number `n` from the page.  The new message `{type: "capture_grow", capture: n, session?, frames, end}` gives the known frames.  It has no reply, and it does not wait for a turn.  `session` is the session folder, `store::session_folder(id)` (`"sessions/<id>"`).  The worker reads `<session>/src/0.wav` from byte 44, and writes the stems into `<session>/stems/`.  The rule:
  * Each `capture_grow` after `capture_open` names the session.
  * An end that names no session is a cancel, whatever the earlier ones named: the capture kept nothing, or its session is gone.
  * An end of 0 frames, or with fewer frames than the last grow, is a cancel too (review rounds 1 and 2).
  * A grow (not an end) with no session leaves the stored session as it is.
  * The stems' limit at the open is `MAX_WAV_FRAMES` (`worker/src/web/stems.rs`), since the worker cannot take the page's `LIMIT_FRAMES`.
* The page posts `capture_grow` from the capture glue, not from egui frames: after each block that `capture_put` wrote, and once at the end from `finish`.  The frames are `CaptureFile::frames()`, the frames that the file holds.  After a failed write, the end gives the frames that the file holds before the failure.
* The worker keeps an entry for each capture in a thread-local: the session of the first `capture_grow` that names one, the frames of the last one, and the end.  Each `capture_grow` updates it, and resolves a promise that the separation waits on.  It uses no timer, since a hidden tab can slow timers.  Only the separation task of that capture removes the entry, at its end.  So an end that comes before the separation gets its turn is not lost.
* No end is lost on the page.  `Feed` has a `Drop` that posts an end with no session if no end was posted.  Reason: the capture's `separate` holds the worker's turn until its end.  Without an end, each later `init`, `model`, `forget_model`, `selftest`, `bench` and `separate` would wait for ever.
* The start.  The worker waits until the known frames are more than `2 * border`, or the end comes.  Chunk 0 could run at 6.68 s, but it runs only after 13.35 s.  So the first segment comes about one chunk time later than in the parent's "The delay": about 20 s, not 17 s, at 3.43 s for each chunk.  Then the separation catches up within one chunk.  M3 sizes its margin with this.  If the end comes first, or `border` is 0 (overlap 1), the worker separates on the whole path after the end, as `Demixer::new` decides today.  Else it makes a growing demixer.  So the growing demixer always reflect-pads, and `Demixer::new` would reflect-pad the same song too.
* The growing demixer runs chunk `k` only when the known frames reach `(k + 1) * step`, and the frames of its left reflection (`border + 1`).  At the end, it learns the frames, and runs the last chunks as `Demixer::new` does.  Proof that the stems are equal: a chunk at padded position `p` runs only when `p + chunk <= border + known`.  Its input then has no frame of the right reflection.  The final total is `frames + 2 * border > p + chunk`, so it is not the last chunk, its length is `chunk`, and its weights are those of `Demixer::new`.  Since `chunk - border = step`, the run condition is `known >= (k + 1) * step`.  The chunk positions and the order of the sums are those of `Demixer::new`, so the stems are equal bit for bit.  Three more points hold.  `whole` widens each of the first chunks to the frames `0..chunk`, so they need `known >= chunk`; this holds, since `2 * border >= chunk` at overlap 2 or more.  `span` turns at `border + frames` only after `end`.  `take_ready` stops at `pos <= border + known`, inside the song.
* The source.  `CaptureMix` in `worker/src/web/mix.rs` reads frames from byte 44 of the capture file.  `MixSource::frames()` gives the known frames, and `read` is synchronous.  So the chunk loop awaits a new `File` from `getFile()` before each `next_input`.  After a failed `next_input`, the loop gets a new `File` and tries again, at most 3 times (Step 1 measures the count).  This is safe: `next_input` fails before it changes `pos`.  Then the separation stops with `unstored`.  It never reads past the known frames.
* The stems.  `StemWriter` takes a limit at the open (the capture's limit of frames), and the length at the end.  `stored` gives `len` as the known frames while the capture grows, and the final frames after the end.  `done` comes only after the end.
* Speed.  The worker logs each chunk's time, as today.  `progress` gets a field `behind`: true when the chunk took longer than `step / 44,100` s.  The worker knows the chunk and the overlap in force, so it decides.  The status row then says that the separation falls behind, and the capture continues.
* The open with the stems.  The capture's job has the capture's session, and a serial that no song has.  So `destination` gives `Kept` while the capture is not open, and `Show` once the stop opened it (`reopened`).
* The stop's open.  Today `open_finished_capture` calls `open_capture`, then `open_saved`, which makes the song from the decode only and ignores `meta.stems`.  Only `restore_stored` reads `meta.stems` and makes stem lanes.  So in M2, `listen_dialog` opens a stopped capture through `restore_stored`, as `open_from_storage` does.  It sets `self.opening = Some((token, id))`, and the task sets `inbox.open_done = Some(token)` at its end, so `opening` is cleared and the Storage menu's "Open" buttons come back.  The result has `new_session = true`, so a reload restores the capture, and `e2e capture` still finds "song kept in browser storage as session".  M1's text for a capture that kept nothing stays.  A `done` during the open reads the stems (`being_opened`, `stems_for_opening`).
* A `done` before the open writes the stems into `meta` first.  The order: `poll_separator` starts the task of `keep_stored_stems` before `listen_dialog` starts the open in the same frame.  `keep_stored_stems` registers its `SaveHeld` at its first poll, and `open_stored` waits in `settled(id)` for it.  A later change must keep that order.  The Storage menu lists the capture after the stop, and its Forget stays off until the job ends (`forget_enabled`).
* A forget or a reset in another tab of the app.  In M1, a forget removed the session folder, and the capture stopped with `Gone`.  In M2, the stem worker holds sync access handles in `stems/`.  So a recursive removal can fail, or remove only some files.  Step 4 measures it.  The rule of M1 stays: if the capture file goes, the capture stops with `Gone`.
* The fallback, only if Step 1 shows that the reads fail.  The page also posts each written block to the worker, transferred, with its `capture_grow` (MEM-2).  `capture_put` gives the block back from the write worker's reply, with no copy (MEM-1).  The worker keeps at most two chunks of input, and `CaptureMix` reads from them.  The parent's "Extra stop conditions" let the team take this route and record it.

## Plan of work

Each step is one signed commit, after `cargo run -p xtask -- check --tier commit` (GIT-2).  Each new test fails first on an assert, then passes.  A stub that gives a wrong value makes the first run fail on an assert, not on `todo!()`.  Record each first failure in the Progress line of its step.  Stage each new file by name with `git add <path>`.  Never run `git add -A`.

The implementer does not edit `CLAUDE.md`, `.claude/**` or `plans/active/listen-along.md`.  It gives each change there to the team leader as text.

Run one browser at a time (TD-105), and filter each `web-test` run (TD-104).  Never quit Safari (TD-103).  Run one cargo build or test at a time in the main tree.

### Step 0: a bounded wait in the test of the first sound

`the_capture_starts_at_the_first_sound` (`app/src/listen/web/tests.rs`) failed once in Safari on CI run 46180452504, attempt 1.  At line 509, `before` was `Listening { frames: 0, waiting: true, silent: false }` after a fixed `lt_sleep(800)`.  So the capture had not yet taken 0.5 s of zeros.

* Add a helper `wait_until(condition, bound_ms) -> bool`.  It polls `condition` every 20 ms, and gives false after `bound_ms`.
* The test waits at most 5 s until `listening()` shows the silence flag, or shows sound.  Then it reads `before`.  The asserts stay as they are.
* A test of the helper: a condition that holds after 100 ms gives true before the bound.  A condition that never holds gives false, within the bound plus 200 ms.
* Acceptance: `cargo run -p xtask -- web-test --browser chrome listen::web::tests` passes.  The helper's test failed first, with a stub that gives true at once.  The failure was in Safari, so a run of `--browser safari listen::web::tests` on this Mac also passes.  If `safaridriver` cannot start a session here, CI's Safari job is the check: record the number of its run in Progress.

### Step 1: measure reads of a file that another worker writes

A browser test in `worker/src/web/tests.rs` (a dedicated worker).

* A second worker, from a Blob URL of plain JavaScript in an `inline_js` block (BUILD-1), writes the capture file as the write worker does.  For each block, it opens a sync access handle, writes 352,800 bytes after the bytes so far, flushes and closes it.  It writes 100 blocks, one every 20 ms, after a 44-byte header.  It posts each block's end to the test.
* The test reads the file as `CaptureMix` will: after each post, a new `getFile()`, then a read of the new span with `FileReaderSync`.
* It counts the writes that fail, and the reads that fail, by error name.  It checks the bytes of each read against the bytes written.
* A second case: the second worker holds one sync access handle open for all 100 blocks, writes to it for each block, and closes it only at the end.  This is how `StemWriter` writes the `.part` files, which Step 6 and M3 read.  The test counts the failures of `getFile()` and of the reads in the same way.  This case is a measure for Step 6 and M3, and does not choose M2's route.
* Run it in Chrome and in Safari, 3 times each.  If `safaridriver` cannot start a session on this Mac, CI's Safari job runs it: record the number of its run.  Record the counts in Surprises, and the facts in `docs/references/browser-quirks.md`, with the browser versions.
* The decision:
  * Each run gives 0 failed writes, and each read succeeds within 3 tries: M2 reads the file.  The retry bound is the most tries that a run needed, plus 1.  The test stays, and asserts 0 failed writes and the bytes.
  * A write fails, or a read fails 3 times: M2 takes the fallback of "The design".  Record it in the Decision log.  A failed write of the capture would stop listening, so a read must never cause one.
* If a dedicated worker cannot start a second worker in a browser, the test runs in the `app` crate's `--lib` tests, with two workers from Blob URLs.  Record it in Surprises.
* Acceptance: `cargo run -p xtask -- web-test --browser chrome <filter>` and `--browser safari <filter>` run the test.  It failed first with a stub reader that gives no bytes.

### Step 2: the growing demixer

`roformer/src/demix.rs`.

* `Demixer::growing(source, chunk, overlap, stems)`: `padded` is true.  The frames are not known until `end`.
* `needs(&self) -> Option<usize>`: the known frames that the next chunk needs, or `None` after `end`.
* `end(&mut self, frames)`: the frames of the song.  It panics if `frames` is less than the frames that the chunks so far read.  It panics if `frames <= 2 * border`; the worker never calls it so.
* `Demixer::can_grow(frames, chunk, overlap) -> bool`: `border > 0 && frames > 2 * border`.  The worker uses it to choose the growing path.
* Before `end`: `frame` does no right reflection, `whole` does not widen past the known frames, no chunk is the last, and `take_ready` has no right edge.  After `end`, each of them is as in `new`.
* `next_input` reads at most the frames that `needs` gave.
* `Demixer::new` and its results do not change.  The existing tests pass with no change.
* Native tests:
  * For each case of `STREAM_CASES` with `can_grow`, the growing demixer gives each stem bit for bit as `reference` and as `Demixer::new`.  The frames grow in blocks of 1 frame, of 4,410 frames, of `step` frames, and in blocks of three sizes in turn.  After each block, the test runs each chunk that `needs` allows, and takes each ready segment.  Then `end`, the last chunks and `finish`.
  * In each case of more than 3 chunks, a segment comes before `end`.
  * The test source counts each read past the known frames, and gives zeros for it.  The test asserts that the count is 0, so a chunk that reads too far fails on an assert, not on a panic.
  * The demixer keeps at most a chunk of running sums, as in `streamed_segments_match_the_whole_song_result_exactly`.
  * `can_grow` is false for overlap 1 and for `frames <= 2 * border`.
  * The growing tests also use `(5000, 1000, 3)`, a chunk with a remainder after the division by the overlap.
* Acceptance: `cargo test -p roformer --lib demix` passes.  Each new test failed first on an assert, each with a stub that fails it:
  * the equality test: a `weight` that gives no fade-out to a chunk before `end`, and a `frame` that does no right reflection after `end`;
  * the segment before `end`: a `growing` that runs no chunk before `end`;
  * the read past the known frames: a `needs` that is one `step` too small;
  * the bound of the running sums: a `take_ready` that drains nothing before `end`;
  * `can_grow`: a stub that always gives true.

### Step 3: the messages

`protocol/src/lib.rs`, with one encoder and one decoder for both sides (PROTO-1).

* `Mix::Capture { capture: u32 }` in `Request::Separate`: `{type: "separate", capture: n}`.  `session` is absent: the first `capture_grow` gives it.  A request with `capture` and `mix`, or with `capture` and `left`, is refused.
* `Request::CaptureGrow { capture: u32, session: Option<String>, frames: usize, end: bool }`: `{type: "capture_grow", capture, session?, frames, end}`.  `kind::CAPTURE_GROW`.
* `Reply::Progress` gets `behind: bool`.  A missing `behind` decodes as false (TD-16).
* The header doc of `protocol/src/lib.rs` names each new field, and what `stored`'s `len` means while a capture grows.
* `protocol/tests/web.rs`: a round trip of each new form through a structured clone, and each refusal.
* `xtask/e2e/worker.js` sends no new message, and `ask` counts replies, so it does not change.  `e2e_messages_use_protocol_types` still passes.
* `stored-stems` reads `progress`, so Step 6 runs it on this Mac with the model (`.claude/rules/protocol.md`).
* Acceptance: `cargo run -p xtask -- web-test --browser chrome <filter>` runs the round trips, which failed first.

### Step 4: the worker

`worker/src/web.rs`, `worker/src/web/mix.rs`, `worker/src/web/stems.rs`.

* `capture_grow` is not in the `queued` list of `handle`.  It updates the thread-local of its capture, and resolves the waiting promise.  A grow (not an end) with fewer frames than the last one is refused with a log line.  An end with fewer frames than the last grow cancels.
* `separate` with `Mix::Capture`: wait for the first `capture_grow` with a session, or a cancel.  Then choose the path, as "The design" says.
* `CaptureMix`: as "The design" says, with the retry bound of Step 1.
* `StemWriter`: `open` with a limit (`MAX_WAV_FRAMES` for a capture), and `finish(len)` with the length at the end.
* Each `progress` of a growing separation gives `done`, a `total` for the known frames, and `behind`.
* A cancel stops the separation, removes its stem files, and gives `error` of `separate` with the text "the capture kept nothing".
* Only the separation task of a capture removes its thread-local entry, at its end or its cancel.
* Browser tests, with a fake network:
  * An end that comes before the capture's `separate` gets its turn (a queued `init` holds the turn first): the separation still ends, with its stems.
  * A grow with no session keeps the stored session.  An end with no session after 2 chunks cancels.
  * A capture file that the test grows in blocks, with `capture_grow` after each block: each stem file equals, byte for byte, the stem file of a `separate` on the stored path over the same samples.  The sizes: 3 chunks or less (the whole path after the end), and more than 6 chunks.
  * `stored` comes before the end for the long file.  `done` comes after the end, and not before.
  * A cancel before the first sound, and a cancel after 2 chunks: no stem file stays, and the reply is `error`.
  * `behind` is true when the fake network takes 2 x the step, and false when it takes no time.  The step is at least 0.2 s (8,820 frames), so the jitter of a timer on CI does not change the result.
  * A storage failure of a stem write gives `unstored`, and the worker removes its `.part` files.
  * A measure, recorded in Surprises and in `docs/references/browser-quirks.md`: a recursive `removeEntry` of the session folder while `StemWriter` holds its handles, in Chrome and Safari.  It is a measure, since the result is the browser's.  If the removal is partial and the capture file can go while the folder stays, stop before Step 5.  Record it in the Decision log, with a fix that keeps the rule of M1: the capture stops with `Gone`.  `write_block` makes a missing file again (`file_of`, `create: true`), so the fix must not leave a hole in a new file.
  * A read that fails once (a fake source) is tried again.  A read that fails each time gives `unstored`.
  * The worker reads no frame past the known frames: a test file holds random bytes past them, and the stems still equal.
* Acceptance: `cargo run -p xtask -- web-test --browser chrome <filter>` runs the new tests, which failed first on an assert.

### Step 5: the page

`app/src/lib.rs`, `app/src/listen.rs`, `app/src/listen/web.rs`, `app/src/separator.rs`, `app/src/store.rs`.

* `Separator::separate_capture() -> Option<Feed>`: it posts `separate` with a new capture number, records `Posted::Storage(None)`, sets `running`, and gives a `Feed`.  The `Feed` holds a clone of the worker handle, the number, the settings and the shared session cell.  `Feed::grow(frames)` and `Feed::end(frames)` post `capture_grow`, with `store::session_folder` of the id in the cell.  `Feed::cancel()` posts an end with no session.  Its `Drop` cancels if no end was posted.
* At the click, the page checks the room in browser storage, as "The design" says, before it posts.
* `Feed` is not `Clone`: a clone that drops would cancel the live capture.  So remove `#[derive(Clone)]` from `listen::web::Options`, which no caller clones, or move the `Feed` into `State` at `start`.
* `listen::web::Options` gets `feed: Option<Feed>`.  `write_chain` sets the session cell when `capture_open` succeeds, then calls `grow` after each block that `capture_put` wrote.  `finish` calls `end` with the frames, or `cancel` when the capture kept nothing or its session is gone.  A capture that does not start (a cancelled pick, no audio, a failed start) drops its feed, which cancels.
* `SeparationJob::capture(name, cell)`: a job with a serial that no song has, `session` `None`, and the shared cell in `capture_session`.  `poll_separator` copies the cell into `session`, as "The design" says.  A unit test: after the cell is set and the copy runs, `destination` gives `Kept` while the shown session is another one, and `Show` when the shown session is the capture's.  `forget_enabled` gives false for the capture's session.
* The stop's open goes through `restore_stored`, with `self.opening` and `open_done`, as "The design" says.
* `separation_unstored` of a capture's job: no `forget_mix`, no memory path, and the text of "The design".
* `separate_enabled` gets `listening`.  `listen_enabled` gets `separating`.  Each change has unit tests.
* The texts, in `app/src/listen.rs`, each with a test:
  * The hover of a disabled "Listen…" while a separation runs: "A separation runs.  Listen after it ends."
  * The hover of a disabled "Separate 6 stems" while the page listens: "Stop listening first."
  * The status row, when the last `progress` of the capture's job had `behind`: "The separation falls behind the music on this device.  Listening goes on, and the stems end after the stop."
  * The status row, after `unstored` of the capture's job while the page listens: "Browser storage failed (<the worker's reason>), so the stems of this capture are not kept.  Listening goes on."  After the stop, the same with no last sentence (review round 3).
* `app/tests/listen.rs`: the status row shows the text of `behind`.
* A capture's error of "the capture kept nothing" sets no status text: M1's text stays.
* Browser tests, with the fake writer and the fake separation worker:
  * With the model ready, "A browser tab" posts `separate` with `capture`.  The job slot is taken, "Separate 6 stems" is off, the posted separation is on the storage path, and `running` is true.  With no model, or with a cached usage that leaves less room than 10 minutes need, no `separate` is posted.  The test sets the cached usage.
  * After the stop and the open, the Storage menu's "Open" buttons are on again (`opening` is cleared), and a reload restores the capture (`new_session`).
  * The stop while the app's tab is hidden: the start of the capture, its end and the capture's `done` are all delivered before the first egui frame after the stop.  Then the capture's `meta` lists the stems.
  * A cancelled pick, and a dropped `Feed` with no end, each post one end with no session.
  * `unstored` of the capture's job leaves the capture listening, keeps its `mix.f32` after the stop, and shows its text.
  * Each written block posts one `capture_grow`, with the frames that the file holds.  The first one names the session.  The stop posts one end with the final frames.
  * A capture of silence posts an end with no session.  A failed write posts an end with the frames before the failure.
  * `done` of the capture's job writes the stems into the capture's `meta` (`keep_stored_stems`), while another song is open.
  * After the stop, the capture opens with its stems: `done` before the open, while it decodes, and after it.  The `meta` then lists the stems and the `decoded` line.
  * After the stop, Forget of the capture is off until its job ends.
  * The block loop of the capture does not wait for the worker: each `capture_grow` is a post, with no reply.
* If Step 1 chose the fallback: `capture_put` gives back the block of the write worker's reply.  `Feed::grow` transfers it, and a test shows its buffer detached after the post (MEM-2).
* Acceptance: the native tests and `cargo test -p app --test listen` pass.  `cargo run -p xtask -- web-test --browser chrome <filter>` runs the new browser tests, which failed first.

### Step 6: the e2e scenario `capture-separate`

In `xtask/src/e2e/capture.rs`, with `capture-separate` in `SCENARIOS`, its usage text and the model group of `scenario_limit_secs`.

* The page loads the model from `--weights`, as `e2e separate` does.  Its query sets `chunk=16384&overlap=2&mm=s64&attn=split`, so a chunk is short and the kernels are the same in each run.  `e2e stored-stems` already shows that two GPU separations of one input give the same bytes (`xtask/src/e2e.rs`, its doc).
* The clicks: M1 measured `LISTEN_X`, `STOP_X`, `STORAGE_X` and the dialog's positions with no model loaded.  With the model ready, the model buttons go, and a progress bar shows while the capture's job runs.  So measure "Listen…", "A browser tab", "Stop listening", the Storage menu and "Separate 6 stems" with the model loaded, as M1's Step 4 did.  Record them in `Opts`, and say whether the top bar wraps.
* The capture runs on the fake route of `e2e capture`, with the blank second tab in front.  The blank tab is of the same site, so it can read browser storage.
* While the app's tab is hidden, the stems must grow.  The blank tab reads the sizes of `sessions/<id>/stems/*.part`, and at least one grows before the stop.  If the second case of Step 1 shows that such reads fail while a handle is held, the scenario uses another sign: the separator's `onmessage` logs each `stored` reply as it comes, and the scenario finds one before the stop.
* The scenario stops the capture after about 8 s, while the source still plays.  So the capture has no zeros at its end, and the compare holds after M4.
* It waits for the capture's `done`, then reads each stem file of the capture's session, and keeps its SHA-256.
* Then it presses "Separate 6 stems" on the opened capture.  That separation reads the session's `mix.f32`, which the open decoded from the stopped capture file, bit for bit (M1, Step 1).  It writes new stems into the same session.  The scenario checks that each new stem file has the SHA-256 of the growing separation's stem file.  So the compare is against the stopped capture file, never the source song.
* It also checks that the capture's `meta` lists the stems, and that the capture opened with 6 stem lanes.
* It logs the worker's memory lines at the separation's start and end, as a measure only.
* A unit test of the scenario's option, its limit and its query, in the form of the existing ones.
* Run `cargo run -p xtask -- e2e capture-separate --browser chrome --weights $STEMYLA_PERF_WEIGHTS` on this Mac, 3 times.  CI does not run it, since it needs a GPU and the weights.  The commit adds that to the TD entry that lists the model scenarios that CI does not run.
* Run `e2e stored-stems` with `--weights` on this Mac, since `progress` changed.  Run `e2e capture` again.  Name the runs in Progress.
* Acceptance: the three runs of `capture-separate` pass.  `stored-stems` and `capture` pass.  The unit test failed first.

### Step 7: the docs

* `docs/ARCHITECTURE.md`: the growing separation: the capture's job, `capture_grow`, the growing demixer and its start, and the open with the stems.
* `docs/references/browser-quirks.md`: the facts of Step 1, with the browser versions.
* `README.md`: with the model loaded, "Listen…" makes the stems while it listens.
* `docs/tech-debt.md`: each gap that M2 leaves, in the same commit as its cause.  One is known now: a capture longer than 10 minutes can fill browser storage (Step 5's commit).
* `docs/invariants.md`: each new test that enforces a rule, in the rule's "Enforced by" (MEM-1, MEM-2 or PROTO-1).
* The doc changes go in the commit of the step that makes the old text wrong (DOC-1).  Step 7 holds only what no earlier step held.
* Acceptance: `cargo run -p xtask -- docs-check` passes.

## Validation and acceptance

* `cargo run -p xtask -- check --tier push` passes.
* `cargo test -p roformer --lib demix` passes, with the growing demixer's equality test.
* `cargo run -p xtask -- web-test --browser chrome <filter>` runs each new browser test, and each passes.  The test of Step 1 also runs in Safari.
* `cargo run -p xtask -- e2e capture-separate --browser chrome --weights $STEMYLA_PERF_WEIGHTS` passes 3 times on this Mac.  `e2e stored-stems` and `e2e capture` pass.
* By hand, once, in the PR: a tab of a web player in Chrome, with the model loaded, from "Listen…" to "Stop listening".  The capture opens with its stems.  If no person did it, the PR lists it under "Not verified".

## Idempotence and recovery

Each step is a commit.  A session that picks the work up reads Progress, then `git log` from `b401588`.  A reset during a capture stops the worker (`stop_workers`), as for any separation.  Its `.part` files stay in the capture's session, as for a song.  A closed tab during a capture keeps the capture as a kept song, as in M1, with no stems.  To undo M2, revert its commits; no stored format changes.

## Progress

* [x] 2026-11-29: Step 0: a bounded wait in the test of the first sound.  `wait_until` and `a_bounded_wait_ends_when_its_condition_holds_or_at_its_bound` in `app/src/listen/web/tests.rs`.  First failure, with a stub that gives true at once: the helper's test failed on its assert "it ended when the condition held" (0 ms).  `web-test --browser chrome listen::web::tests` passed 24 of 24 in Chrome 158.  `web-test --browser safari listen::web::tests` passed 24 of 24 in Safari 27.2 on this Mac.  The run prints no skip lines, and Safari on this Mac can hold the audio back (TD-96), so CI's Safari job stays the check of the capture tests.
* [x] 2026-11-29: Step 1: measure reads of a file that another worker writes.  `worker/src/web/tests/growing.rs` has 2 tests in the `stem-worker` browser tests: a dedicated worker can start the second worker.  First failure, with a stub reader that gives no bytes: `a_file_that_another_worker_writes_block_by_block_reads_as_it_grows` failed on its assert "each span reads" (`unread: 101`, 1,010 short reads).  Then `web-test --browser chrome web::tests::growing` and `--browser safari web::tests::growing` passed 3 times each.  The counts are in Surprises.  The route: M2 reads the capture file, with at most 2 tries for each span (Decision log).
* [x] 2026-11-29: Step 2: the growing demixer.  `Demixer::growing`, `needs`, `end` and `can_grow` in `roformer/src/demix.rs`, with 7 new tests.  `cargo test -p roformer --lib demix` passes 20 tests, and the 13 earlier ones pass with no change.  First failures, each with its stub of the plan: a `weight` with no fade-out before `end` failed the equality test on `assert_eq!` "as Demixer::new" (n=2001).  A `frame` with no right reflection after `end` failed it on "the first chunk whose input is not the padded song" (n=15), after the change of Surprises.  A `growing` that runs no chunk before `end` (`needs` gives `usize::MAX`) failed "no segment before the end".  A `needs` one `step` too small failed "frames read past the known frames".  A `take_ready` that drains nothing before `end` failed "kept 25 running sums, over a chunk".  A `can_grow` that always gives true failed `!can_grow(100_000, 1000, 1)`.
* [x] 2026-11-29: Step 3: the messages.  `Mix::Capture`, `Request::CaptureGrow` (`kind::CAPTURE_GROW`) and `Reply::Progress`'s `behind` in `protocol/src/lib.rs`, with the header doc.  3 new browser tests in `protocol/tests/web.rs`, and `replies_arrive_intact` checks `behind` both ways.  First failures, with a stub decoder that reads each capture field as it is, reads `end` as false, and reads a missing `behind` as true: `a_capture_separation_and_its_growth_arrive_intact` failed on `assert_eq!` (`end` false for true).  `a_capture_message_with_a_missing_or_wrong_field_is_refused` failed on `assert_eq!` (no error for "one only").  `a_progress_with_no_behind_is_not_behind` failed on `assert_eq!` (true for false), and `replies_arrive_intact` failed on `assert_eq!` (false for true).  Then `web-test --browser chrome` passed with the filters `capture_`, `replies_arrive_intact`, `a_progress_with_no_behind` and `separator::`.  Until Step 4, the worker refuses `capture_grow` and a capture's `separate` with an error.  `xtask/e2e/worker.js` does not change (Decision log).
* [x] 2026-11-29: Step 4: the worker.  `worker/src/web/capture.rs` holds the state of each capture, `capture_grow`, and the separation of a capture (`separate_capture`).  `CaptureMix` and the trait `Growing` are in `worker/src/web/mix.rs`.  `StemWriter::open` takes a limit, and `finish` the length.  `Demixer::source_mut` lets the worker grow the source.  9 new browser tests in `worker/src/web/tests/capture.rs` pass in Chrome 158 (`web-test --browser chrome web::tests::capture`, 4.8 s).  First failure, with a stub `separate_capture_from` that gives `Ok(())` at once and a stub `capture_grow` that keeps nothing: each of the 8 tests that assert the behaviour failed on an assert.  The asserts were "capture_grow waits for no turn" (`None`), the entry of a grow (`None`), "it waits for the session" (`Some(Ok(()))`), "a write was refused", the stems of the stored path (twice), `sent("done").len()` (0 for 1), and "progress before the end" in the test of `behind`.  The ninth test is the measure of a removal (Surprises); it asserts only that the handles were held.
* [x] 2026-11-29: Step 5: the page.  `Separator::separate_capture` and `Feed` (`app/src/separator.rs`); `StemApp::begin_capture_separation`, `SeparationJob::capture` and `take_capture_session`, and the stop's open through `restore_stored` (`open_capture`, `app/src/lib.rs`); the feed in `listen::web::Options` and `State`; the texts and `CAPTURE_ROOM_FRAMES` in `app/src/listen.rs`.  `stem_protocol::CAPTURE_KEPT_NOTHING` is the one text of a cancel, for both sides.  New native tests: `a_capture_job_takes_its_session_from_its_cell`, `separate_waits_for_a_start_for_stored_stems_and_for_the_end_of_listening`, the texts, `the_app_choices` and the warnings in `app/src/listen.rs`, and `the_status_says_when_the_separation_falls_behind_or_is_not_kept` in `app/tests/listen.rs`.  9 new browser tests in `app/src/listen/web/tests/separate.rs` pass in Chrome 158 (17.8 s), and the 24 capture tests of M1 pass with the new open.  First failure of the browser tests, with stubs: a feed that posts nothing, no copy of the session in `poll_separator`, no `opening` at the stop, the song's path for `unstored` of a capture, a status for the error of a cancel, and no room check.  Each of the 9 failed on an assert, one on an `expect`, which now has an assert before it.  First failure of the native tests, with stubs: a `listen_enabled` and a `separate_enabled` that ignore their new input, warnings with no new rows, an empty `SEPARATE_LISTENING_HOVER`, and a `take_capture_session` that copies nothing.  `the_app_choices`, `separate_waits_for_a_start_for_stored_stems_and_for_the_end_of_listening`, `the_status_line_and_its_warnings`, `the_texts` (`""` for "Stop listening first."), `a_capture_job_takes_its_session_from_its_cell` (`Discarded` for `Kept`) and `the_status_says_when_the_separation_falls_behind_or_is_not_kept` each failed on an assert.
* [x] 2026-11-29: Step 6: the e2e scenario `capture-separate`.  `run_separate` in `xtask/src/e2e/capture.rs`, in `SCENARIOS`, its usage text and the GPU group of `scenario_limit_secs`.  The page logs "song: N lanes shown" in `load_song`, so the scenario reads the lanes of the opened capture.  `cargo run -p xtask -- e2e capture-separate --browser chrome --weights $STEMYLA_PERF_WEIGHTS` passed 3 times in a row on this Mac (Chrome 158, Apple M2 Pro), in about 25 s each.  In each run, the worker took the growing path from 43,659 frames, a `.part` file grew while the app's tab was hidden (655,404 bytes, then 1,015,852 or 1,048,620), the capture opened with 7 lanes, and the six stem files of "Separate 6 stems" of the opened capture had the SHA-256s of the growing separation's files.  The worker's memory lines: 31 MB at the separation's start and at its end.  `e2e stored-stems --weights` and `e2e capture` passed on this Mac after the change.  First failures: `capture_separate_has_the_model_limit_its_query_and_its_clicks` failed on `assert_eq!` (`None` for `Some(3600)`) with no limit for the scenario.  `the_checks_of_capture_separate` failed on `!a_part_grew(..)` with a stub that always grows.  `capture_separate_with_no_driver_fails_before_a_browser_starts` failed on its assert with a body that gives `Ok(())`.
* [x] 2026-11-29: Step 7: the docs.  `docs/ARCHITECTURE.md` has "A capture that grows": the capture's job, `capture_grow`, the growing demixer and its start, and the open with the stems.  The earlier steps held the rest, in the commit of each change (DOC-1): the facts of Steps 1 and 4 in `docs/references/browser-quirks.md`, the README's "Listen…" and the capture's open in `docs/ARCHITECTURE.md` (Step 5), TD-112 (Step 4), TD-113 (Step 5) and TD-39 (Step 6), and PROTO-1's new tests in `docs/invariants.md` (Step 3).  `cargo run -p xtask -- docs-check` passes.
* [x] 2026-11-29: review round 1 fixes.  First failures, each on an assert: 1-5, `the_capture_file_is_src_0_wav_after_a_wav_header` with a stub `CAPTURE_HEAD_BYTES` of 0 (0 for 44).  1-20, the refusal test with the refusal taken out (no error for "names no session").  1-3, the removal test with a removal of a folder that holds no handle ("the removal fails").  1-6, the grown-in-blocks test with `let len = usize::MAX` (a stored len past the known frames).  The mutant `emit(seg, d.output_len() + 1, ..)` passed: that `emit` after the loop cannot run, so it is gone (Decision log).  1-7, `an_end_of_no_frames_cancels` (`Some(Ok(()))` for the error of a cancel) and `a_capture_that_wrote_no_frame_cancels` (an end that names the session for a cancel).  1-10, "a later grow makes no entry".  1-11, "separating 0 chunks".  1-15, the held-handle test with Step 1's stub reader (`unread: 101`).  1-2, the click test (the welcome text for `NO_ROOM_TEXT`).  1-8, `stopped.begin_capture_separation(NAME).is_none()`.  1-9, `unstored_after_the_stop_keeps_the_mix_and_says_so` with a stub that sends it down the song's path ("Separating in memory: …" for `UNSTORED_TEXT`).  1-14, `the_queue_keeps_one_progress_and_no_log_line` (50 progress events for 1).  1-4, `the_checks_of_capture_separate` with no sort ("in name order").  1-13, the CLI test with no query line ("the body of capture-separate runs").  `cargo mutants -p xtask -f xtask/src/e2e/capture.rs` on the functions of the scenario, with `--lib --test e2e_cli`: 60 mutants, 57 caught, 2 unviable, 1 missed.  The missed one is `stems_kept` giving `Ok(Default::default())`, in a body that only a browser reaches (TD-39).  Each of the 25 other confirmed mutants of round 1 is caught.  The `rules` tests cannot run in the copy of `cargo mutants`, which is not a git repository.  Then `web-test --browser chrome` passed: `web::tests::capture` (12), `web::tests::growing` (2), `listen::web::tests` (36), `separator::` (17), `a_capture_` (protocol and capture tests).  `cargo run -p xtask -- e2e capture-separate --browser chrome --weights $STEMYLA_PERF_WEIGHTS` passed once on this Mac after the fixes, on the growing path.
* [x] 2026-11-29: review round 2 fixes.  First failures, each on an assert, before each fix or with a stub: 2-1, `the_texts` and the click test with the old `NO_ROOM_TEXT` ("…, so the capture separates after the stop." for "…  Press Separate 6 stems after the stop.").  2-2, `the_status_row_shows_the_capture_job_behind_and_unstored` with a stub `status_row` that gives its input (`behind: false` for `true`).  `a_progress_carries_behind_to_the_capture_job` with no copy of `behind` into the job (`Some(false)` for `Some(true)`).  2-6, `the_queue_keeps_one_progress_and_no_log_line` with `queue.clear()` ("the other event stays first").  2-8, `a_capture_separation_is_encoded_with_no_session` with the old encoder (the decoder refused its `session`).  2-9, the new case of `a_grow_keeps_its_session_and_an_end_with_none_cancels` ("an end with fewer frames cancels": no end, no cancel).  Then `web-test --browser chrome` passed: `listen::web::tests` (37), `separator::` (17), `a_capture_` (10, 5 and 3), `web::tests::capture` (12) and `web::tests::growing` (2).  `e2e capture-separate --weights $STEMYLA_PERF_WEIGHTS` passed once on this Mac, on the growing path.
* [x] 2026-11-29: review round 3 fixes.  First failures, each on an assert: 3-1, the new case of `a_grow_keeps_its_session_and_an_end_with_none_cancels` with the wake skipped (`None` for the error of a cancel).  At first it passed with that stub, since the separation did not yet wait.  So the case now lets the separation reach its wait first.  3-2, `the_texts` and `unstored_of_a_capture_says_the_reason_of_the_worker` with a stub `unstored_text` that gives the old fixed texts.  3-11, `the_room_of_a_capture_counts_its_file_its_stems_and_its_mix` with the old room (862,720,264 for 1,074,400,264 bytes).  Then `cargo test -p app --lib` (180) and `--test listen` (9) passed.  Then `web-test --browser chrome` passed: `listen::web::tests` (38), `separator::` (17) and `web::tests::capture` (12).

## Surprises and discoveries

* 2026-11-29 (Step 6): with the model loaded and no song shown, "Listen…" is at x 322, not 611: the model buttons go, and the top bar does not wrap.  "Stop listening" is at (249, 36), not M1's (249, 76), since M1 measured it with a song shown.  "A browser tab" stays at (374, 362).  The first run with M1's positions missed both clicks.  While the capture's job runs, the top bar shows its progress bar, such as "Separating: 44/51 chunks, 10 s".
* 2026-11-29 (Step 6): the reads of the sizes of the `.part` files from the blank tab worked while `StemWriter` held its handles, with no flush after each segment: the sizes grew between two reads 2 s apart.  So the scenario uses the sizes, not the other sign of the plan.
* 2026-11-29 (Step 4): a recursive `removeEntry` of the session folder while `StemWriter` held a sync access handle on each `.part` file failed with NoModificationAllowedError, in Chrome 158 and Safari 27.2.  It removed nothing: the folder, `src/0.wav` and the six `.part` files stayed, and a later write through each handle succeeded.  So the removal is not partial, and the stop before Step 5 does not apply.  The measure ran with a temporary failing assert that printed the result, as in Step 1.
* 2026-11-29 (Step 4): the loop of the capture got the file once more than it read, before it learned that no chunk was left (`a_failed_read_of_a_capture_is_tried_again_then_unstored`, 14 for 13).  The loop now stops before that read.
* 2026-11-29 (Step 2): the stub of `frame` with no right reflection after `end` did not fail the stems.  `fake` gives each output sample from its input sample alone, so an input frame of the right padding changes only output frames in the padding, which the trim removes.  The stub changes `Demixer::new` too, so a compare with it cannot see it either.  So the equality test also compares each chunk's input with the padded song, worked out again from `reflect_both`.  Then the stub failed it.
* 2026-11-29 (Step 1): in Chrome 158.0.8127.88 and Safari 27.2, in 3 runs each, both cases gave 0 failed writes, 0 failed `getFile()` calls and 0 failed reads.  Each of the 101 spans read on its first try, with the bytes written.  In the second case, one sync access handle stayed open for all the blocks, and `getFile()` and the reads still gave the bytes flushed so far.  So Step 6 can read the sizes of the `.part` files while `StemWriter` holds them.  The runner prints a passing test's console only on a failure, and `web-test` refuses `--nocapture` (TD-96).  So the measure runs had a temporary failing assert at the end of each test, which prints the counts.  It is not in the commit.  The reads in these runs seldom met a write in flight, since the second worker waits 20 ms after each block.
* 2026-11-29 (plan): in Safari on CI run 46180452504, attempt 1, `the_capture_starts_at_the_first_sound` failed at line 509 with `Listening { frames: 0, waiting: true, silent: false, .. }`.  The rerun passed.  So 800 ms was not always enough for 0.5 s of zeros to reach the capture (Step 0).

## Decision log

* 2026-11-29, agent (review round 3): the text of `unstored` of a capture keeps the worker's reason, as the song's path does: "Browser storage failed (<reason>), so the stems of this capture are not kept."  While the page listens, "Listening goes on." follows.  `listen::unstored_text` makes it, and `Listening.unstored` holds the reason.  Reason: a read that fails is not a full storage (finding 3-2).  This replaces the texts of "The design" and Step 5.
* 2026-11-29, agent (review round 3): the room of a capture counts the `mix.f32` of the stop's open too: about 1.1 GB, not 0.9 GB (`capture_room_needs`, finding 3-11).
* 2026-11-29, agent (review round 2): the status row of a capture comes from `status_row`, a pure function with a unit test.  So the copy of `behind` and of the refusal of the stems has a test (finding 2-2).
* 2026-11-29, agent (review round 2): the encoder writes no `session` for a capture's `separate`, which the decoder refuses.  The capture keeps its slot of `session` in `Request::Separate`, which the page leaves `None` (finding 2-8).
* 2026-11-29, agent (review round 2): an end with fewer frames than the last grow cancels, and wakes the waiting separation.  A capture cannot shrink, so such an end has no other meaning (finding 2-9).
* 2026-11-29, agent (review round 1): the layout of the capture file is in `stem-protocol` (`CAPTURE_FILE`, `CAPTURE_HEAD_BYTES`, `capture_path`), as `stem_file` is.  The page's `store::CAPTURE_FILE` and the worker's `CaptureMix` use it.  A browser test ties it to `engine::wav::HEADER_BYTES`, since `stem-protocol` is a web-only dependency of the app.  The rate stays `CAPTURE_RATE` and `roformer::SAMPLE_RATE`: no crate takes both natively, so no test ties them (finding 1-5).
* 2026-11-29, agent (review round 1): the `emit` after the chunk loop of a capture is gone.  Reason: after the last chunk, `pos` is past the padded song, so its `take_ready` already gave every frame.  So that `emit` could not run, and its mutant could not fail a test (finding 1-6).
* 2026-11-29, agent (review round 1): an end of 0 frames is a cancel on both sides.  The page posts a cancel for a capture that wrote no frame, and the worker treats an end of 0 frames as one (finding 1-7).
* 2026-11-29, agent (review round 1): the worker keeps the number of each capture whose task ended, and drops a later `capture_grow` of it.  The set grows by one number for each capture.  The worker tests now use a number for each capture, also in a loop (finding 1-10).
* 2026-11-29, agent (review round 1): a worker's log line goes to the console from the separator's `onmessage`, with no event, and the queue keeps the last `progress` only.  `Event::Log` is gone (finding 1-14).
* 2026-11-29, agent (review round 1): the predicates and waits of `run_separate` and `stems_kept` are pure functions with a unit test, as M1 did for `capture`.  `run_separate` says its page query before its driver starts, so the CLI test fails a dispatch to `capture::run` (findings 1-13 and 1-21 to 1-70).
* 2026-11-29, agent (review round 1): the two sentences of more than 25 words in the M3 section of `plans/active/listen-along.md` go to the team leader as a diff (finding 1-19).
* 2026-11-29, agent (Step 6): the click positions with the model loaded are constants of `capture.rs` (`MODEL_LISTEN_X`, `MODEL_STOP_X`, `MODEL_STOP_Y`), not new fields of `Opts`.  Reason: only this scenario uses them, and fields would add options to the usage text with no use.  A unit test pins them.
* 2026-11-29, agent (Step 6): the page logs "song: N lanes shown" in `load_song`.  Reason: no log line gave the lanes of a shown song, and the plan's check "the capture opened with 6 stem lanes" needs one.
* 2026-11-29, agent (Step 6): the scenario checks that the worker took the growing path ("it separates while the capture grows").  Reason: on the whole path after the end, the compare with a second separation of the same file would pass with no growth.
* 2026-11-29, agent (Step 5): `open_capture` stays the one open of a stopped capture, and now goes through `restore_stored`.  Reason: the tests of M1 that open a capture then test the path that the app runs, and `open_saved` has no second caller.
* 2026-11-29, agent (Step 5): the page posts the end of a capture after `capture_close`, so the worker's last reads meet no write of the final header.  A failed write posts the end with the frames that the file holds, and a lost session or a capture with no sound posts a cancel.
* 2026-11-29, agent (Step 5): after `unstored` of a capture's job while the page listens, the stop's open says "Browser storage is full, so the stems of this capture are not kept." as its note.  Reason: the plan gives the text for the status line after the stop, and the open's text would hide a status set before it.
* 2026-11-29, agent (Step 5): the docs that this step makes wrong change in its commit (DOC-1): the open in `docs/ARCHITECTURE.md`, and "Listen…" in `README.md`.  TD-113 holds the gap of a capture longer than 10 minutes.
* 2026-11-29, agent (Step 4): a forget or a reset in another tab fails while a capture separates, since the removal of a folder with an open handle removes nothing.  The capture file stays, so the capture goes on, and M1's rule holds: a capture stops with `Gone` only when its file goes.  TD-112 holds the gap.  Reason: the measure shows no partial removal, so no fix is needed for M1's rule.
* 2026-11-29, agent (Step 4): the capture's separation is in a new module, `worker/src/web/capture.rs`, with its own chunk loop, `capture_chunks`.  It shares `emit`, `Stop` and the stem writer with `separate_song`.  Reason: `worker/src/web.rs` has more than 2,000 lines (TD-18).  The capture's loop waits for the known frames and gets the file again before each read, which the loop of a song does not do.
* 2026-11-29, agent (Step 4): a cancel ends with the error "the capture kept nothing" also when it comes before the first sound, as the plan says.  An end with no session is a cancel whatever its frames, so the page may post 0 frames with it.  A grow with fewer frames than the last is refused only when it is not a cancel.
* 2026-11-29, agent (Step 4): the test of an end before the turn holds a turn with `Held::turn`, as a queued `init` does, and starts the separation in a task that waits for its turn.  Reason: a `separate` through `handle` needs a loaded model, which the browser tests have not.
* 2026-11-29, agent (Step 2): `needs` gives the end of the span that the next chunk reads, after `whole`, before the end.  So `next_input` reads exactly to `needs`, and the plan's rule `known >= (k + 1) * step` follows for each chunk after the first, with `chunk` for the first.  Before the end, `total` has no end (`usize::MAX`), so no chunk is the last, and `take_ready` has no right edge.  Reason: one rule for each method that `frames` set, with no second path.
* 2026-11-29, agent (Step 1): M2 reads the growing capture file, not the fallback.  `CaptureMix` tries each span at most 2 times, each time with a new `File`.  Reason: each run of Step 1 gave 0 failed writes, and each read succeeded on its first try; the plan's bound is the most tries plus 1.  So `capture_put` does not give the block back.
* 2026-11-29, agent: the page posts the capture's separation at the click of "A browser tab", if the model is ready.  "Listen…" is off while a separation runs, and "Separate 6 stems" is off while the page listens.  Reason: the click runs in an egui frame while the app's tab is in front.  Later, the tab is hidden, and egui frames do not run.
* 2026-11-29, agent: the worker chooses the growing path only when the known frames pass `2 * border` and `border > 0`.  Else it separates on the whole path after the end.  Reason: then the growing demixer pads as `Demixer::new` does, and the equality holds with no second path in the page.
* 2026-11-29, agent: one new message, `capture_grow`, with an end flag and no reply.  Reason: one message for the growth and the end, and no turn, so it reaches a running separation.
* 2026-11-29, agent: `progress` gets `behind`, which the worker decides.  Reason: only the worker knows the chunk and the overlap in force.  The worker's log line already gives each chunk's time.
* 2026-11-29, agent: the page posts `separate` at the click, not at the first sound from the write chain.  The other option posts it with the session, and needs no cancel for a cancelled pick or a silent capture.  But it must record the posted separation and set `running` outside an egui frame, in the write chain.  Posting at the click keeps that bookkeeping in a frame.  The cost: the worker's turn is held while the picker is open, so a model request then waits for the capture's end.  "Remove the model from this browser" is off while `running`.
* 2026-11-29, agent: `xtask/e2e/worker.js` does not change, although the parent's M2 says "the same change in `xtask/e2e/worker.js`".  Reason: no scenario sends `capture_grow` by hand, and `ask` counts replies, which `capture_grow` does not have.
* 2026-11-29, agent: `capture_put` gives the block back only if Step 1 chooses the fallback, although the parent's M2 says that M2 makes it return the block.  Reason: only the fallback uses the block, and a block kept for nothing holds 352,800 bytes.
* 2026-11-29, agent: the capture's separation starts only if browser storage holds 10 minutes of capture and stems.  Reason: a full storage can stop the capture with a failed write, and the parent says that the capture continues.  A longer capture can still fill storage (a TD entry).
* 2026-11-29, agent: plan review round 1 (a new Plan agent) gave 1 blocker, 7 should-fix and 7 nits; each one changed this plan.  The main ones: the job's session is set outside egui frames; the stop's open sets `self.opening`; the room check and the text of `unstored`; no end is lost; the second case of Step 1; the click positions with the model loaded; a stub for each new test of Step 2; a measure of a forget during a separation.
* 2026-11-29, agent: plan review round 2 (a new Plan agent) gave 1 blocker, 4 should-fix and 5 nits; each one changed this plan.  The room check reads the cached usage in the click's frame; one rule for the session and the cancel of `capture_grow`; the stop's open goes through `restore_stored`, with `opening` and `open_done`; a stub that fails the equality test; the job keeps its `session` field, and `poll_separator` copies the shared cell into it.
* 2026-11-29, agent: the stop's open of a capture goes through `restore_stored`, not `open_saved`.  Reason: only `restore_stored` reads the stems that `meta` lists.  This changes M1's open of a capture (`open_finished_capture`), which ignored them.
* 2026-11-29, agent: `capture-separate` compares with a second separation of the opened capture through "Separate 6 stems", not with a request by hand.  Reason: it then writes no message by hand, so it adds nothing to TD-16.

## Outcomes and retrospective

Achieved:

* With the model loaded, a capture separates while it grows, and its stems go to its own session.  When the user stops, the last chunks finish, and the capture opens with its stems.  `e2e capture-separate` shows, 3 times on this Mac, that the stems equal those of a separation of the stopped capture file, byte for byte.
* `Demixer::growing` gives the stems of `Demixer::new` bit for bit, for each case of the native tests and four patterns of growth.
* The worker reads the capture file as it grows: Step 1 measured 0 failed writes and reads in Chrome 158 and Safari 27.2, so M2 needs no fallback.
* 14 new worker browser tests (12 in `worker/src/web/tests/capture.rs`, 2 in `growing.rs`), 15 new page browser tests (13 in `app/src/listen/web/tests/separate.rs`, 1 in `app/src/listen/web/tests.rs` and 1 in `app/src/separator.rs`), and the round trips of the new messages.

Not achieved:

* By hand, in the PR: a tab of a web player in Chrome, with the model loaded, from "Listen…" to "Stop listening".  No person did it yet.
* CI does not run `capture-separate` (TD-39), and Safari runs none of the new page tests on this Mac (TD-96).
* A forget in another tab fails while a capture separates (TD-112).  A capture longer than 10 minutes can fill browser storage (TD-113).

To do differently:

* Check that a stub of a pure model can show a wrong input before trusting an equality test of stems: the fake network of the demixer tests hides the right padding (Surprises, Step 2).
* Measure each click position in the state of the scenario, a song shown or not, before the first run.

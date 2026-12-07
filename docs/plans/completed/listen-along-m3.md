# Listen-along, M3: play the stems while the song grows

## Purpose

This is the milestone plan for M3 of `plans/completed/listen-along.md`.  The parent's M3 section stays the criteria.  After M3, a capture that separates while it grows is the open song from the click of "A browser tab".  Its stems start to play by themselves about 21 s after the first sound, also while the app's tab is hidden.  They play with no gaps while the capture and the separation continue.  "Go live" brings the lag to about 19 s.  The user does not hear the song twice.  At the end, the song is a normal kept song, and the same player plays on.

M3 does not add the loopback input, the setup steps or the zero trim (M4).

Readers: the implementer, the review agents of M3's rounds, the orchestrator, and the team leader of M4.

## Context and orientation

The state at the start, on 2026-11-29, at commit `50231ae` on branch `listen-along/capture-2026-11-28`.  The review base of M3 is `50231ae`.  The parent's "Context and orientation" and "The delay" give the open path, the separation, the demixer and playback.  `plans/completed/listen-along-m1.md` and `plans/completed/listen-along-m2.md` give what M1 and M2 built.  This section adds only what M3 needs.

### The decisions that M3 follows

* The maintainer's answers 1 to 8 in the parent's "Decisions for the maintainer".  Decision 9 is open.  `app/src/listen/holding.rs` does not change (TD-111).
* Decision 0035 (accepted): a capture is kept as a song.
* The agent decisions of the intent reviews of M1 and M2 in the parent's Decision log.  M3 mutes the monitor with a gain node.  The ready count goes into `SharedParams` from the separator's `onmessage`.  A short read fails, and a second short read fails the lane for good.
* The UI text never names a music app or a streaming source.  Docs, plans, commit messages and the PR say "streaming source" or "a web player", and name no service.

### The code that M3 uses

Each fact below was read at `50231ae`.

* The capture (`app/src/listen/web.rs`).  The click's frame makes the capture's `AudioContext` at 44,100 Hz (`app/src/lib.rs`, near line 4387).  The worklet `StemylaCapture` copies its input to its output.  `lc_start` connects the worklet node to `monitor || ctx.destination`, and `Options::page` gives `monitor: None`.  So today the user hears the capture through the capture's context.
* The first sound.  `write_chain` calls `store::capture_open` at its first write, then `feed.set_session(file.id())`.  `capture_open` makes the session id, writes `meta` and the streaming header of `src/0.wav`.  So the session exists only from the first sound.  These run outside egui frames.
* The stop.  `finish` writes the final header with `capture_close`, then `feed.end(frames)`.  Then `listen_dialog`, in an egui frame, calls `open_finished_capture`, then `open_capture`, then `restore_stored`.  A capture has no `decoded` line, so `decode_session` runs.  It writes `mix.f32` and the overviews, then `load_song` makes a new player.  A one-source song has no `decoded/<i>.f32`: its `mix.f32` is the source (`app/src/store.rs`, the layout at the top).
* The separator (`app/src/separator.rs`).  The worker's `onmessage` runs outside egui frames.  For `stored { frames, len, stems }` it only records the last one.  `frames` is the stem frames written so far, from 0.  `done` gives `StemsStored` only if the last `frames == len` (`stored_at_done`).  The closure reaches only `asm`, `posted`, the event queue, the worker, `init_settings` and `ctx`.  It has no route to `StemApp` or to `SharedParams`.
* The worker.  `capture_chunks` (`worker/src/web/capture.rs`) sends `stored` after each segment (`emit` in `worker/src/web.rs`).  `StemWriter::put` (`worker/src/web/stems.rs`) writes with no flush.  Only `stems_finish` flushes, at the end.  Each chunk's time is only in the log line `chunk {done}/{total}: {secs} s`.
* The stem files.  They grow as `<session>/stems/<file>.part`, 16-bit stereo, after a 44-byte header whose sizes stay 0 until `done`.  `keep_stored_stems` (`app/src/store.rs`) moves each to its `.wav` name at `done`.  `stem_lane_file` (`app/src/store_meta.rs`) refuses a `.part` path.
* The song's length.  `load_song` makes a new `SharedParams`, a new `Player` (`Player::with_sources(rate, song.frames, ..)`) and a new `Playback` (`Playback::start(.., song.frames, ..)`).  The player keeps `frames` in a plain field.  `ReadAhead` keeps `frames` too.  The player stops at `head >= frames`, and `jump_to` clamps to it.  `wanted_blocks` never wants a block past `frames`.
* The reader (`app/src/playback.rs`).  It gets each lane's `File` once, and again only after a failed read.  A `File` is a snapshot: its size does not change after `getFile()`.  A read shorter than its range fails.  A second failure fails the lane for good.  A range past `LaneFile::data_frames` is empty, and the block fills with zeros.  With no block to read, the reader waits 10 ms with `setTimeout` (`pb_sleep`).
* The output.  `PlayerSlot` (`engine/src/slot.rs`) holds the player behind a `try_lock`.  `LiveOutput::play` checks the output's health and swaps a player in.  `stop_output` empties the slot.  A live output stays open between songs.  `StemApp.output` owns it.
* The lanes view (`lanes_view`, `app/src/lib.rs`) draws each lane over the whole `song.frames`.  The "mix" lane is UI only.  The "original" lane plays, muted by default.  `MixFollower`, the spectrograms, the save, classic drums and `add_lane` read the lane files up to `song.frames`.
* The counters.  `ReadAhead::underruns`, `ReadAhead::failed_lanes` and `SharedParams::held_frames` are cumulative.  The page logs them in the `playback:` line every 2 s while it plays, but only in egui frames.  So a hidden tab logs no such line.
* Hidden tabs.  Chrome limits the timers of a hidden page that plays no audible sound, and exempts a page that plays audible sound ([timer throttling in Chrome 88](https://developer.chrome.com/blog/timer-throttling-in-chrome-88), [background tabs in Chrome 57](https://developer.chrome.com/blog/background_tabs), read on 2026-11-29).  Before the stems play, the app's tab is silent.  So a timer of the reader can be slow at the start.
* The e2e scenarios (`xtask/src/e2e/capture.rs`).  `capture-separate` runs `chunk=16384` for 8 s.  On macOS it uses Chrome's fake input device with `--use-file-for-fake-audio-capture=<the synth mix>`, 30 s long.  Its flags also have `--autoplay-policy=no-user-gesture-required`.  `long_song` (`xtask/src/e2e.rs`) writes a longer WAV that repeats the synth mix.  `listen_behind_another_tab` hides the app's tab behind the blank tab.  A scenario reads the console only while the app's tab is in front (`Page::poll`).  No scenario reads the frames that the player plays.

### Terms

* Growing song: the open song of a capture that separates while it grows.
* Live edge: the frames that the capture accepted from the worklet (`Running::listening().frames`).  Review round 1 changed it from the frames of the capture file.
* Ready count: the `frames` of the last `stored` of the capture's job.
* Playable edge: the ready count rounded down to a whole block (`BLOCK_FRAMES`, 32,768 frames), while the song grows.  After `done`, it is the song's final frames.
* Step: `chunk / overlap` frames, as `roformer/src/demix.rs` has it: 294,400 at the default chunk (6.68 s).  The plan first said `chunk - chunk / overlap`, which is the same only at overlap 2.  `S` is the step in seconds.
* The link: the shared state of one growing song, which the click makes (see "The design").

### The design, simplest first

#### Which captures grow as the open song

* Only a capture whose separation starts at the click, as in M2 (model ready, room in browser storage), is a growing song.
* A capture with no separation keeps M2's path: the earlier song stays open, the monitor plays, and the stop opens the capture with a decode.  Reason: such a capture has no stems to play, and a player of the original would let the user hear the song twice.

#### The playable edge in the engine

* `SharedParams` gets two atomics: `ready` (frames, `u64::MAX` by default) and `growing` (false by default).  A song that does not grow does not change.
* One function in `engine::source` gives the playable edge: while `growing`, `ready` rounded down to `BLOCK_FRAMES`; else `min(frames, ready)`.  Reason for the rounding: the reader then never reads a part of a block.  The cost is at most one block (0.74 s) of lag, which the parent's "The delay" already counts.
* `ReadAhead` wants no block at or past the playable edge.  While the song grows, `ready()` of a frame at or past the edge is false, by a check of the edge.  Reason: after a failure sets `ready` to 0, or after M4 lowers it, the slots still hold older blocks.  After `growing` goes false, `read` and `ready` clip at the edge, not at `frames`.  So the stretcher's reads past the final frames count no underrun.
* `Player`: while the song grows, its runs use the capture's limit (`LIMIT_FRAMES`) as `frames`, so a run past the edge is not ready.  It never stops at the end while the song grows.  After `growing` goes false, the end is the playable edge, and the stop at the end, `jump_to` and `loop_in_force` use it.  The player then holds until the runs that it can read, clipped to the end, are ready (review round 1).
* The hold at the edge.  Before each `process` reads, the player finds the last frame that the `process` can read, the limit.
  * The bound is `2 * out.len() * MAX_TEMPO + 2 * hop + crossfade + latency`.  `latency` is the stretcher's `latency()`, rounded up.  The factor 2 covers the chipmunk mode, which reads two frames for each output frame.
  * The limit is `pos + bound`.  While a loop is in force and `pos < e`, the limit is `min(pos + bound, e + crossfade)`, since the reads wrap there (`next_run`).
  * The player holds while the limit passes the playable edge, or while the run from `pos` is not ready.  One predicate decides the hold and the end of the hold, so the player cannot hold and play in turn.
  * A hold is as after a jump: silence, and `held_frames` grows.
  * Why not a hold on `!run_ready(pos)` alone: `ReadAhead::ready` can need 2 blocks, so the hold could start up to 1.49 s early.  At a callback of 3,072 frames, the bound is about 10,000 frames (0.23 s).  WSOLA's latency is about 529 frames (`engine/src/stretch/wsola_adapter.rs`).  So the margin of the start (below) loses at most 0.25 s.
* RT-1: the callback reads two atomics more, and checks the readiness of up to three runs.  It allocates nothing new.

#### The stem files

* The parent gives two options: a flush after each segment, or a measure of reads with no flush.  M2 measured only the sizes of the `.part` files with no flush, not their bytes.
* So Step 2 first measures the bytes with no flush, in Chrome and in Safari.  If each read gives the bytes, `StemWriter` stays as it is.  Else `StemWriter::put` flushes each handle after each segment, before `emit` sends `stored`.

#### The link

The click of "A browser tab" makes the link, in the frame that posts the capture's separation (`begin_capture_separation`).  The link is one `Rc` that the capture glue, the separator's `onmessage` and `StemApp` share.  It holds:

* the growing song's `Arc<SharedParams>`, with `growing` true and `ready` 0;
* the path list of its lanes, empty until the first sound;
* the session id, from the first sound;
* the earlier song's `Shown`, to show it again if the capture keeps nothing;
* the monitor's gain node;
* the time of the first sound and of the last `stored` (`performance.now()`);
* a flag for the automatic start, and a waker for the reader.

The separator keeps a clone of the link with the capture's posted job.  So `onmessage` reaches the growing song's `SharedParams` with no route to `StemApp`.

#### What the user hears before the stems are ready

* For a growing song, the monitor plays to a `GainNode` in the capture's context, with gain 0 from the start.  `Options::monitor` takes that node.  So the user hears silence from the click until the stems start.  The stems then start at the first sound of the song, 0:00.
* Reason: the stems lag the music by about 21 s (`e2e capture-play`, review round 1).  A monitor that plays until the stems start makes the user hear those 21 s twice.
* The status row says what happens: "Separating the first part.  The stems start in about 21 s."
* If the capture's job ends with `unstored` or an error while the page listens, the gain goes back to 1, and the stems pause (see "A failure of the stems").
* For a capture with no separation, the monitor plays as in M1.

#### The open at the click

* The growing song opens in the click's frame, through `load_song`, as any song opens.  So the swap of the player uses `play_on_output`, with the output's health check and the click's user activation.  No new engine API is needed, and the old song's `Playback` goes at once (D9 of M6: one read-ahead buffer alive).
* The click's `Shown` has 7 lanes, in the order of `with_original_files` (`app/src/lib.rs`): the six stems in the order of `stem_protocol::STEMS`, then "original".  Each stem is its `stems/<file>.part` (`LaneFormat::Pcm16`, data offset `stem_protocol::STEM_HEAD_BYTES`, 44).  The original is `src/0.wav` (`LaneFormat::F32`, data offset 44).  Each lane's `data_frames` is `LIMIT_FRAMES`, and so is the `Shown`'s `frames`.  The `SharedParams` has `growing` true and `ready` 0, and the player is paused.
* `load_song` gets the growing state from a field of `Shown`.  With it, `load_song` sets `growing` and `ready` in its new `SharedParams`, and starts `Playback` in the growing mode.
* While the song grows, the status line shows the text of "The UI", not the song's length.  `LIMIT_FRAMES` would show about 3,043 s.
* The click sets `self.session` to `None`.  Reason: `lane_sources` calls `store::set_playing` with `self.session`, which still names the earlier song.
* Until the first sound, the session id is not known.  So the reader's path list is empty, and the reader reads nothing.  The lanes view shows "Waiting for sound".
* At the first sound, `write_chain` gets the session id from `capture_open`.  It puts the id in the link and sets the reader's path list.  This runs outside egui frames.  The next egui frame copies the id into `self.session` and calls `store::set_playing` with it, so Forget is off for it (`store::protected`).
* If the capture keeps nothing, the page shows the earlier song again with `load_song` of the link's earlier `Shown`.  The cases: a cancelled pick, no audio track, a failed start, a capture of silence, and `Gone`.  With no earlier song, no song is shown.  The earlier song starts again at 0:00, paused.
* While the song grows, each other open is off: a dropped file, the file picker, the Storage menu's "Open" and the demo song.  Reason: an open replaces the growing song, and the capture would go on with no player.  "Listen…" with the model ready is also off while an open or a save runs, since `load_song` ends them.
* While the song grows, these are off too: "Separate 6 stems" (as in M2), classic drums, the save, the export, a new lane, the spectrograms and `MixFollower`.  Reason: each reads the lane files up to `song.frames`.
* The logs.  `load_song` keeps its line "song: N lanes shown", also at the click.  The end of "The end" logs "listen: the capture is kept with the same player, N lanes".  So a scenario can tell a new player from the same one.
* The cost: from the click to the first sound, the earlier song is gone from the view and from the output.

#### The ready count and the start

* At each `stored` of the capture's job, `onmessage` stores `frames` in the link's `ready`, keeps the time, and wakes the reader.
* At `done`, `onmessage` stores the final frames in `ready` and sets `growing` to false.  `done` carries no frames, so the final frames are the `frames` of the last `stored`, only if they equal its `len` (`stored_at_done`).  Else it is a failure (see "A failure of the stems").
* The automatic start: after the first `stored`, the reader sets `playing` when the read-ahead buffer holds the run from frame 0.  So the player never holds at the start, and `held_frames` stays 0.  The start happens once.  A press of Play or Pause before it cancels it.  The page logs "listen: the stems start N s after the first sound".
* The margin of this start, at 100 % tempo.  The names:
  * `S` is the step in seconds.
  * `b` is the wait of the page's post of a block, at most 1 s.
  * `c_k` is the time of chunk `k`.
  * `r` is the cut of the rounding, at most 0.74 s.
* The proof.  Chunks 0 and 1 both wait for more than `2 * border` frames, so the first `stored` comes at `2S + b + c_0 + c_1`.  Chunk `k + 1` gives its `stored` at about `(k + 2)S + b_{k+1} + c_{k+1}`.  At that time the head is at `kS + (b_{k+1} - b) + c_{k+1} - c_0 - c_1`, and the edge is at least `kS - r`.  So the head stays behind the edge while `c_{k+1} + (b_{k+1} - b) + r < c_0 + c_1`.  At 3.43 s for each chunk, the worst case is `3.43 + 1 + 0.74 = 5.17 < 6.86`: a margin of at least 1.69 s.  The hold's bound takes at most 0.25 s of it, so about 1.4 s stays.  A chunk slower by more than that makes the player hold at the edge, then play on.
* A limit of the proof, found in Step 7 (Surprises).  The proof takes the GPU as free when the input of each chunk arrives, so it holds while `2c < S`.  With slower chunks, they run back to back.  Then the head reaches the edge when a chunk takes more than about 5.7 s.  Safari's chunk on this Mac is 5.40 s (the perf gate).
* Hidden tabs.  The tab is silent until the stems start, so a timer can be slow.  The reader waits for the earlier of its 10 ms timer and the waker.  So each `stored` starts the reads at once.

#### The reader of a growing song

* Before each block, it gets each lane's `File` again from the path list.  Reason: a `File` keeps the size that it had at `getFile()`.
* It clamps each range at the playable edge, as well as at `data_frames`.  So it never asks for a frame past the written end.  A short read then is a real failure, and the rule of two tries stays.
* Chrome refuses a read of a `File` after a later write (NotReadableError, `docs/references/browser-quirks.md`).  The write worker writes `src/0.wav` about once a second.  So a read of the original lane can meet a write.  In the growing mode, the reader waits 50 ms before the second try, with a new `File`.  M2's measure read just after each write, so it does not cover this case.
* A pause for the move of the stem files (see "The end").
  * `keep_stored_stems` gets a hook around its loop of moves.  The hook sets a pause flag and waits until no read is in flight.  After the moves, it sets the new paths and clears the flag.
  * The new paths come from `StoredStems::paths`, since a move that failed keeps its `.part` path.
  * So the pause holds only the moves, not the wait for the `meta` lock.  Reason: a long pause can empty the 16 slots ahead.
* The idle wait is a setting of the reader, 10 ms by default, so a test can make it long.
* M2 measured reads of a file that another worker writes, in Chrome 158 and Safari 27.2: 0 failed reads (M2's Surprises, Step 1).

#### Go live

* A "Go live" button in the status row, on while the song grows and the stems play.
* The target, in frames: `edge - (S - since) * 44,100 - guard * 44,100`.  `S` is the step in seconds, `since` is the seconds since the last `stored`, clamped to `0..S`, and `guard` is in seconds.  Reason: the next `stored` comes about `S` after the last one, and the head must stay behind the edge until then.
* If the target is not past the head, the button does nothing.  Else it seeks there, as a seek while playing: the old position plays until the run is ready.
* The guard starts at 1 s.  Step 7 measures how late each `stored` comes, and sets the guard to the larger of 1 s and twice the latest one.  Then the lag after "Go live" is about `2S + b + c + guard`: about 18 s to 19 s.

#### Seek, loop, pause and tempo

* While the song grows, a seek clamps to the playable edge.  So a seek holds at most until the next `stored`.
* While the song grows, a loop's end clamps to `edge - crossfade`.  Reason: at each wrap, the loop's crossfade reads `crossfade` frames after the loop's end (`next_run`, `read_mixed`).
* Pause sets only `playing`.  The capture and the separation go on.
* A tempo below 100 % makes the lag grow.  A tempo above 100 % reaches the edge, where the player holds, then plays on.

#### The UI

* While the song grows, the lanes view spans the live edge.  The original lane fills to the live edge.  The stem lanes fill to the playable edge.  A hatched band, "separating", fills each stem lane from the playable edge to the live edge.  The lanes have no waveform until the end.
* The status line: "Captured 2:41.  Stems ready to 2:27.  Playing 2:23, 18 s behind the music."  The lag is `(music - head) / 44,100` s, rounded.  `music` is the count of frames since the first sound, at 44,100 frames a second (`listen::music_frames`), as the start counts (review round 2).  After the stop, `music` stays at its value at the stop, and at most the live edge (review round 3).  Before the first `stored`: "Captured 0:12.  Separating the first part.  The stems start in about 9 s."  The estimate is `2S + 2c + block - captured`, with `c` = 3.43 s and `block` = 1 s (`listen::BLOCK_FRAMES`), and not less than 1 s.

#### The end

The capture's stop and the job's `done` can come in either order of egui frames, also both before the next frame of a hidden tab.

* At the stop, the page runs the decode of M2's stop: `decode_session` writes `mix.f32`, its overviews and the `decoded` line.  It does not open the song again: no `load_song`, no new player.  The growing song's original lane goes on reading `src/0.wav`.  The two files hold the same samples bit for bit (M1, Step 1).
* At `done`, `separation_stored` of the growing song's job runs `keep_stored_stems` with the reader's pause hook.  Then it makes the stem overviews, as today.  It does not call `show_separated` or `load_song`.
* When both have ended, the page makes the kept song's `Shown` as `restore_stored` makes it, from `meta`.  It puts that `Shown` in `self.song` with the same player, `SharedParams` and reader.
* The lanes part of `load_song` becomes its own function: `self.lanes` with their columns, `MixFollower`, `set_store` and the status line.  `load_song` calls it, and the end calls only it.  So the lanes get their waveforms at the end.
* At the end, the page calls `store::make_current` with the capture's id, and logs "song kept in browser storage as session <id>", as the `Opened` path of `apply_inbox` does.  Then the controls that were off come on.  The Storage menu lists the capture from the stop, as in M2.
* If the kept `Shown`'s lane names differ from those of the click's `Shown`, the page opens it with `load_song`.  An example: a move that failed, so `meta` has no `stem` lines.
* Reason, and a change of the parent's text.  The parent's test case says "The stop does not decode the song again while playback runs".  Three options:
  * No decode at the stop.  The session stays `NeedsDecode`, as a capture of M1 is before its open.  This only moves the decode.  `meta` has no `decoded` line, so the next open decodes the whole capture.  "Separate 6 stems" of the kept song first writes `mix.f32` (`write_mix_first`, `app/src/lib.rs`): a read and a write of the whole song, while it plays.  The original lane has no overview until then.  `e2e capture-separate` asserts the `decoded` line after the stop.
  * A second write of each block to `mix.f32` during the capture, and an `overviews` request at the stop.  That request reads the whole song too, and the second write needs new code in the write chain.
  * The decode of M2's stop, with no open.  It reads the song once, in its own worker, and the code exists.
  * So M3 takes the third option.  The e2e scenario checks that the reads during the decode give no underrun.  The parent's test case changes to "The stop does not open the song again, and the same player plays on", with a Decision log line (a diff for the orchestrator).

#### A failure of the stems

* A failure is one of these, after the click:
  * `unstored` of the capture's job;
  * an error of the job;
  * a `done` whose last `stored` falls short (`stored_at_done`);
  * the worker's `onerror`, which clears `posted`.
* At a failure, `onmessage` or `onerror` sets `playing` to false and `ready` to 0, and the monitor's gain to 1.  So the reader reads no more, and the user hears the capture again.  M2's status text of `unstored` stays.
* A failure before the stop: at the stop, the page opens the capture by M2's path, `restore_stored` with a decode and `load_song`.  Reason: the stems are gone, and the player has a source for each stem.
* A failure after the stop: the page waits for the end of the stop's decode.  Then `restore_stored` finds the session `Complete`, and opens it with `load_song`, with no stem lanes.  Reason: an open while the decode runs finds `NeedsDecode`, and posts a second decode.  The worker removes the `.part` files before it sends `unstored` (`worker/src/web/capture.rs`).  So a read can fail a lane first, with its status line.  Then the open replaces the song.
* A move that failed at `done`: see "The end".
* A reset (`stop_separation`, `stop_workers`) closes the song, as for any song.

#### What M4 needs to know

* M4's zero trim cuts the song's frames after `done`.  The same player's end is then `ready`, so M4 lowers `ready` to the trimmed frames.  The decode of the stop decodes the untrimmed capture, so M4 also cuts `mix.f32`'s `decoded` frames.
* M4's `setSinkId` applies to the output that the click opens or reuses.
* No automated run checks a growing song in Safari: Safari gives no tab audio, and its fake device is not set up (a TD entry).

## Plan of work

Each step is one signed commit, after `cargo run -p xtask -- check --tier commit` (GIT-2).  Each new test fails first on an assert, then passes.  A stub that gives a wrong value makes the first run fail on an assert, not on `todo!()`.  Record each first failure in the Progress line of its step.  Stage each new file by name with `git add <path>`.  Never run `git add -A`.

The implementer does not edit `CLAUDE.md`, `.claude/**` or `plans/completed/listen-along.md`.  It gives each change there to the team leader as text.

Run one browser at a time (TD-105), and filter each `web-test` run (TD-104).  Never quit Safari (TD-103).  Run one cargo build or test at a time in the main tree.  For each e2e and web-test run, set `STEMYLA_PERF_WEIGHTS=third_party/models/bs_roformer_sw.f16.safetensors` and `CHROMEDRIVER` to the driver of Chrome for Testing 158.

### Step 1: the playable edge in the engine

`engine/src/params.rs`, `engine/src/source.rs`, `engine/src/readahead.rs`, `engine/src/player.rs`.

* `SharedParams::ready` and `growing`, the edge function, the hold at the edge with its bound, and the clips after `done`, as "The design" says.
* Native tests (`engine/src/readahead/tests.rs`, the player's tests or `engine/tests/`).  The player tests use a spy source that counts each read past the edge, and assert that the count is 0.  They run with each stretcher that the app ships (`StretcherKind`), and in the chipmunk mode.
  * The edge: `ready` 300,000 while growing gives 294,912 (9 blocks).  A song that does not grow gives `frames`.  After `growing` goes false, the edge is `min(frames, ready)`.
  * `wanted_blocks` and `next_read` never give a block at or past the edge.
  * `ready()` is false at the edge after `ready` falls to 0, while the slots still hold older blocks.
  * A test reader fills a `ReadAhead` up to the edge.  The player of the growing song plays to the edge, then holds, and `held_frames` grows.  When `ready` grows, it plays on.  It never sets `playing` to false while growing.  The spy counts no read past the edge.
  * With `ready` ahead of the read position by more than one block at each callback, a growing song never holds: `held_frames` 0 and `underruns` 0.
  * After `done` (`growing` false, `ready` the final frames), the player stops at the final frames, with `underruns` 0.  A seek past them clamps to them.
  * A loop whose end is `edge - crossfade` loops while `ready` grows.  It has no hold, `underruns` 0 and no read past the edge, over 10 laps.
  * At tempo 0.75 the head falls behind; at tempo 1.25 it reaches the edge and holds, then plays on.
  * `engine/tests/realtime.rs`: the allocation count stays 0 for a growing song, through a hold at the edge and a growth.
* Acceptance: `cargo test -p engine` passes.  Each new test failed first on an assert.  The stubs: an edge function that does not round; a `wanted_blocks` that ignores the edge; a player with no hold at the edge (it reads past the edge and counts underruns); a player that stops at the edge; a `ReadAhead` that clips at `frames` after `done`; a bound with no factor 2.  It fails the chipmunk case at a callback of 3,072 frames, as the web output uses (`WEB_BUFFER_FRAMES`).

### Step 2: the bytes of a `.part` file while it grows

`worker/src/web/stems.rs`, `worker/src/web/tests/`.

* A worker browser test.  After each `stored` of a growing separation, a second context reads each `.part` file.  It reads as the page does: a new `File`, then `Blob.slice().arrayBuffer()`.  The test compares the bytes with those that the writer put.  The second context is a second worker, as in `worker/src/web/tests/growing.rs` of M2.
* Run it with no change of `StemWriter`, 3 times in Chrome and 3 times in Safari (`web-test --browser safari <filter>`).  Record the results in Surprises and in `docs/references/browser-quirks.md`, with the browser versions.
* If each run passes, `StemWriter` does not change, and the test stays.  If a run fails, the failure is the test's first failure.  Then `put` flushes each handle after it writes the segment, and the test passes.  Record the route in the Decision log.
* If the test passes in each run with no change, it has no first failure from the code.  Then make it fail first with a stub writer that writes no bytes, and record that.
* Acceptance: `cargo run -p xtask -- web-test --browser chrome <filter>` and `--browser safari <filter>` run the test, and it passes.

### Step 3: the reader of a growing song

`app/src/playback.rs`, `app/src/playback_tests.rs`.

* `Playback::start` gets a growing mode, as "The design" says.  It has a shared path list, the waker, the pause flag, the idle wait setting and the automatic start.  A song that does not grow keeps today's reader.
* A counter of the first reads that fail, for tests.  The `playback:` line does not change.
* Browser tests, with stored files that the test grows:
  * The reader never reads past the playable edge.  The test spies on the ranges that it reads (`pb_read`).
  * A lane file grows after the reader's first `getFile()`.  Each block up to the edge reads with its bytes.  No lane fails, and no first read fails.
  * A spy fails one first read with NotReadableError.  The second try comes after the wait, with a new `File`, and no lane fails.
  * The waker starts a read at once.  The test sets the idle wait to 10 s, sets `ready`, and wakes the reader.  It asserts that the block is held within 2 s, with a bounded wait for the state.
  * The automatic start sets `playing` once, after the run from 0 is held.  A Pause before it cancels it.
  * The move: the test pauses the reader, moves each `.part` file to its `.wav` name, sets the paths and clears the pause.  Reads go on, no lane fails, and a block read after the move has the bytes of the `.wav` file.
  * A path list that is empty reads nothing, and fails no lane.
* Acceptance: `cargo run -p xtask -- web-test --browser chrome playback` runs the new tests, which failed first on an assert.  The stubs: a range with no clamp at the edge; a reader that keeps its first `File` (it fails the count of first reads); a waker that does nothing; a start that sets `playing` at once.

### Step 4: the link, the monitor and the open at the click

`app/src/listen.rs`, `app/src/listen/web.rs`, `app/src/separator.rs`, `app/src/lib.rs`, and a new module for the link if the implementer chooses (for example `app/src/listen/growing.rs`).

* The link, as "The design" says.  `begin_capture_separation` makes it, and opens the growing song with `load_song` in the click's frame.
* The monitor's `GainNode`, with gain 0 for a growing song.
* `Separator::separate_capture` keeps the link with the posted job.  `onmessage` stores `ready` at each `stored`, and the final frames and `growing` false at `done`.  `onmessage` and `onerror` do what "A failure of the stems" says.
* `write_chain` puts the session id in the link and sets the paths.  The next frame copies the id into `self.session` and calls `store::set_playing`.
* A capture that keeps nothing shows the earlier song again.
* Each open and each control of "The open at the click" is off while the song grows.  A pure function decides each one, with a unit test.
* Browser tests, with the fake writer and the fake separation worker (`app/src/listen/web/tests/`):
  * After the click, the song has 7 lanes, with the names of `with_original_files` in its order, and `growing` is true.  The live output plays its player.  `self.session` is `None` until the frame after the first sound.
  * At the first sound, the link has the session id before any egui frame runs.  After the next frame, `self.session` is the capture's, and `store::protected` holds it.
  * The Storage menu does not list the capture while it grows (`listen::listed`).  This test passes on today's code: it is a kept regression test.
  * A `stored` delivered while no egui frame runs sets `ready`.  `done` sets the final frames and `growing` false.
  * Pause, then more capture blocks and more `stored`: the capture's frames and `ready` still grow.
  * The monitor: while a growing song captures, an `AnalyserNode` after the gain node reads only zeros, and capture blocks still come.  For a capture with no separation, it reads the source's sound; this case is a kept regression test.  After `unstored` of the job, it reads the sound again, and `playing` is false.  These tests skip outside Chrome where the source's clock is held back, as M2's `no_session` rule does (TD-96).
  * Each failure cause before the stop sets `playing` false, `ready` 0 and the gain 1.  The causes are `unstored`, an error, a short `done` and `onerror`.
  * A cancelled pick and a capture of silence show the earlier song again, with its lanes.  With no earlier song, no song is shown.
  * Each open and each control of the list is off while the song grows.
  * "Listen…" with the model ready is off while an open or a save runs.
* The browser tests of M2 whose behaviour M3 changes get the new behaviour, in this step or Step 5.  An example: in `app/src/listen/web/tests/separate.rs`, a capture with the model ready is now the open song from the click.  Do not keep old behaviour to keep a test as it is.  List each changed test in Progress.
* Acceptance: `cargo test -p app --lib` passes, with the new unit tests.  `cargo run -p xtask -- web-test --browser chrome listen::web::tests` runs the new browser tests, which failed first on an assert.

### Step 5: the end, with the same player

`app/src/lib.rs`, `app/src/store.rs`.

* The stop of a growing song runs `decode_session` and opens nothing.  `done` of its job moves the stems with the reader paused.  When both have ended, the kept song's `Shown` goes in `self.song`, as "The end" says.
* The failures after the stop, as "A failure of the stems" says.
* Browser tests:
  * The stop, then `done`; `done`, then the stop; and both before the next frame.  In each, `load_song` does not run after the click, `self.params` is the same `Arc`, and the reader runs.  The decode worker gets one decode request.  At the end, `meta` has the `decoded` and `mix` lines and the 6 stem lines.  `store::open_stored` gives `StoredSong::Complete` for the session.
  * The kept `Shown` has the lane names of the click's `Shown`, in the same order.  So each lane keeps its source in the player.
  * After the end, each lane has its overview columns, `sessions/current` names the capture, and the page logs the kept line.
  * A move that failed at `done`: the kept `Shown` has other lane names, and the page opens it with `load_song`.
  * Through the end, the reader fails no lane, and a block read after the move has the `.wav` bytes.
  * After the end, the opens, the save and "Separate 6 stems" are on, and the song's `frames` is the capture's frames.
  * A failure before the stop: the stop opens the capture with M2's path, with no stem lanes.
  * A failure after the stop, while its decode runs: the open waits for the decode, and the decode worker gets one decode request.  The session opens `Complete`, with no stem lanes.
* Acceptance: `cargo run -p xtask -- web-test --browser chrome <filter>` runs the new tests, which failed first on an assert.  The 38 capture tests of M1 and M2 pass, as Step 4 changed them.

### Step 6: the UI and "Go live"

`app/src/lib.rs`, `app/src/listen.rs`, `app/tests/listen.rs`, `app/tests/ui.rs`.

* The lanes view and the status line of "The UI".  The texts are constants in `app/src/listen.rs`, each with a test.
* "Go live", with the target of "Go live" as a pure function, `go_live_target`.
* Unit tests of `go_live_target`: right after a `stored`, the target is `edge - S - guard` (in frames); `S` seconds after it, `edge - guard`; a target not past the head gives `None`; `since` past `S` clamps.
* Unit tests of the clamps: while the song grows, a seek past the edge clamps to it, and a loop's end past `edge - crossfade` clamps to that.  After the end, neither clamps.
* A unit test of the drawn edges: the view's length and the original lane's end follow the capture's frames, and the stem lanes' end follows the playable edge.
* UI snapshots (`app/tests/listen.rs` or `app/tests/ui.rs`): the growing song before the first `stored`, and while the stems play, with the hatched band and "Go live".
* Acceptance: `cargo test -p app --test listen` and `--test ui` pass.  Each new test failed first on an assert.  A snapshot is new, so its first run fails on the missing snapshot; record it.

### Step 7: the e2e scenario `capture-play`

In `xtask/src/e2e/capture.rs`, with `capture-play` in `SCENARIOS`, its usage text and the GPU group of `scenario_limit_secs`.

* The page loads the model from `--weights`, with the default chunk: the query has no `chunk` or `overlap` key.  It adds `checkreads=1` (see below).
* The fake input device plays a 2-minute WAV of `long_song`.  So the capture is longer than the 30 s synth mix with no loop, and it stops before the file ends.  `capture.rs` reaches it as `super::long_song`.
* The query key `checkreads=1` makes the reader log one line for each lane of each block that it fills.  The line gives the block, the lane, the playable edge, the count of failed first reads, and the SHA-256 of the bytes.  The SHA-256 comes from `crypto.subtle.digest` in an `inline_js` block.  The page also logs each `stored` with its time after the first sound.  Without the key, the reader logs nothing new.
* The clicks.  Measure "Listen…", "A browser tab", "Go live" and "Stop listening" before the first run (M2's retrospective).  Measure them with the model loaded and the growing song shown.  Record them as constants with a unit test.
* The flow:
  1. Press "Listen…" and "A browser tab".  Hide the app's tab behind the blank tab at once, for 50 s.  The scenario cannot see the first sound while the tab is hidden, so it counts from the click.
  2. Bring the app's tab to the front.  Read the start line: the stems started within 25 s of the first sound.  Read the `playback:` line.
  3. Press "Go live".  Read its line, with the target and the lag.
  4. After 25 s more, press "Stop listening".  Wait for `done`, for the end of the decode, and for the end of playback at the song's end.
* The checks:
  * The start came within 25 s of the first sound.
  * Each `playback:` line, to the last one: underruns 0, failed lanes 0, and held 0.  The page also logs a `playback:` line when `playing` goes false, so the last seconds of play are in a line.
  * Each logged block's SHA-256 equals that of the same bytes of the kept file.  For a stem, the file is `stems/<file>.wav`; for the original, `src/0.wav`.  Each is read from byte 44.  The logged blocks of each lane cover each block from 0 to the last block that played.  So the frames that played equal the kept stems at the same positions.
  * The edge of each logged block was at or past the block's end, while the song grew.
  * After the click's `song: 7 lanes shown`, no other `song: N lanes shown` line comes: no new player.  The line "listen: the capture is kept with the same player, 7 lanes" comes.
  * The kept song opens `Complete` after a reload, with 7 lanes.
* The guard of "Go live": from the logged times of `stored`, find how late each one came after the last one plus `S`.  Set the guard to the larger of 1 s and twice the latest.  Record the numbers in Surprises and the guard in the Decision log.
* Pure checks of the scenario are functions with unit tests, as M2 did for `capture-separate`.  A CLI test runs `capture-play` with no driver, as `capture_separate_with_no_driver_fails_before_a_browser_starts` does.
* Run `cargo run -p xtask -- e2e capture-play --browser chrome --weights $STEMYLA_PERF_WEIGHTS` on this Mac, 3 times.  CI does not run it, since it needs a GPU and the weights.  The commit adds it to TD-39.
* `capture-separate` captures with the model ready, so in M3 it is a growing song.  Measure its "Stop listening" click again, since a song is now shown (`MODEL_STOP_X`, `MODEL_STOP_Y`).  Its wait for `song: N lanes shown` (`shows_six_stems`) also takes the line "listen: the capture is kept with the same player, N lanes".  Update its unit tests in the same commit.
* Run `e2e capture-separate` and `e2e capture` again, since the page changed.  Name the runs in Progress.
* Acceptance: the three runs of `capture-play` pass, and so do `capture-separate` and `capture`.  The unit tests failed first on an assert.

### Step 8: the docs

* `docs/ARCHITECTURE.md`: the growing song: the link, the playable edge, the start, "Go live" and the end with the same player.
* `README.md`: with the model loaded, the stems play while the page listens, about 21 s behind.
* `docs/tech-debt.md`: each gap that M3 leaves, in the same commit as its cause.  Known now:
  * The guard of "Go live" is measured on this Mac only.
  * The e2e flags have `--autoplay-policy=no-user-gesture-required`, so no e2e run checks the output's start at the click with a real user activation.
* `docs/invariants.md`: each new test that enforces a rule, in the rule's "Enforced by" (RT-1, MEM-1).
* The doc changes go in the commit of the step that makes the old text wrong (DOC-1).  Step 8 holds only what no earlier step held.
* Acceptance: `cargo run -p xtask -- docs-check` passes.

## Validation and acceptance

* `cargo run -p xtask -- check --tier push` passes.
* `cargo test -p engine` passes, with the tests of the playable edge and the allocation test.
* `cargo run -p xtask -- web-test --browser chrome <filter>` runs each new browser test, and each passes.
* `cargo run -p xtask -- e2e capture-play --browser chrome --weights $STEMYLA_PERF_WEIGHTS` passes 3 times on this Mac.  `e2e capture-separate` and `e2e capture` pass.
* By hand, once, in the PR: a tab of a web player in Chrome, with the model loaded, from "Listen…" to "Stop listening", with the drums muted.  If no person did it, the PR lists it under "Not verified".

## Idempotence and recovery

Each step is a commit.  A session that picks the work up reads Progress, then `git log` from `50231ae`.  A closed tab during a growing song keeps the capture as M1 does: its file with a streaming header, and its `.part` files with no `stem` lines.  So it opens as a capture with no stems.  No stored format changes.  To undo M3, revert its commits.

## Progress

* [x] 2026-11-29: Step 1: the playable edge in the engine.  `SharedParams::ready`, `growing` and `playable_edge`, `source::playable_edge`, `ReadAhead::edge`, and the hold at the edge (`Player::read_bound`, `reach` and `at_edge`).  9 new tests in `engine/src/readahead/tests/growing.rs`, and the phase "growing" in `engine/tests/realtime.rs`.  `cargo test -p engine` passes.  First failures, with the plan's stubs together (an edge with no rounding, a `wanted` with no edge, no hold, a stop at the edge): the edge test (300,000 for 294,912), the test of `wanted` (an edge of 98,404 for 98,304), the test of a fallen ready count ("past the edge"), the hold test ("no hold at the edge"), the test of the end ("no hold") and the tempo test ("no hold at 1.25").  Then one stub at a time, with the rest real: a `wanted` that ignores the edge (blocks 0 to 15 for 0 to 2), a `ReadAhead` that clips at `frames` after `done` (1 underrun), and a bound with no factor 2 (the chipmunk case at 3,072 frames from frame 344 "read to 98648, past the edge").  A hold on the run's readiness alone failed `a_growing_song_whose_ready_count_stays_ahead_never_holds` ("did not play").  A reach that ignores the loop failed the loop test (0 laps for 10).  With no hold, the phase "growing" failed on "held at no edge".  With no jump in a hold at the edge, the seek test failed on "read at 89344 after a seek to 32768".  The stub of a stop at the edge failed nothing alone (Decision log).
* [x] 2026-11-29: Step 2: the bytes of a `.part` file while it grows.  `a_part_file_reads_with_its_bytes_after_each_segment_with_no_flush` in `worker/src/web/tests/growing.rs`: `StemWriter` writes 20 segments of 29,440 frames to six `.part` files, and after each segment a second worker reads each file as the page does.  With no change of `StemWriter`, `web-test --browser chrome a_part_file_reads` passed 3 times (Chrome 158), and `--browser safari a_part_file_reads` passed 3 times (Safari 27.2): 120 reads of 120 gave the bytes written in each run.  So `StemWriter` does not change (Decision log).  First failure, with a stub `put` that writes no bytes: the assert "no read fails" (`failed: {"short": 120}`).
* [x] 2026-11-29: Step 3: the reader of a growing song.  `playback::Growth` (the path list, the waker, the pause for the move, the idle wait, the automatic start and the count of failed first reads) and the growing mode of `Playback::start` (`app/src/playback.rs`).  `store::test_move` for tests.  8 new browser tests in `app/src/playback_tests/growing.rs`.  `web-test --browser chrome playback` passed 25 of 25 in Chrome 158.  First failures, with the plan's stubs together (a range with no clamp at the edge, a reader that keeps its first `File`, a waker that does nothing, a start that sets `playing` at once), and a second try with no wait and a reader that reads the lane files' own paths with no path list: the range test (a read past the final frames), the test of a growing file ("first reads that failed", 2 for 0), the retry test ("the second try came" too soon), the waker test ("not read within 2 s of the wake"), the start test ("playing before the first stored") and the test of an empty path list ("a block was read with no path").  Then, alone: a `set_paths` that keeps an old list failed the move test ("stem block 1": zeros for tone 1), and a `cancel_start` that does nothing failed "a start after a press".

* [x] 2026-11-29: Step 4: the link, the monitor and the open at the click.  `app/src/listen/growing.rs` holds `Link`, `shown` (7 stored lanes of `LIMIT_FRAMES`) and `lane_paths`.  `begin_capture_separation` opens the growing song through `load_song_with` and makes the link.  `start_listening` gives the capture the link and the link's gain node as its monitor (gain 0).  `Separator::separate_capture` keeps the link with the posted job: `stored`, `done`, `unstored`, an error and `onerror` reach it at once.  `write_chain` gives it the session at the first sound, and `follow_growing` names the session in the next frame.  `listen::allowed` and `listen::listen_waits` decide the controls.  New unit tests in `app/src/listen.rs`: `a_growing_song_turns_off_each_open_and_each_reader_of_its_files` and `listen_waits_for_an_open_or_a_save_only_with_the_model`.  First failure, with stubs that ignore their input: each failed on its assert.  9 new browser tests in `app/src/listen/web/tests/growing.rs`.  `web-test --browser chrome listen::web::tests` passed 47 of 47 in Chrome 158.  First failure, with stubs together (a `Link` whose `first_sound`, `stored`, `done` and `fail` do nothing, and that sets no `growing`; a `show_earlier` that shows nothing; a `StemApp::allowed` of a song that does not grow): each of the 9 failed on an assert.  The silence test first failed in the `finished` helper, since silence does not stop a capture.  It now uses `play_through`, and with the `show_earlier` stub it failed on "the earlier song" (`[]` for `["lloyd"]`).  Changed M2 test: `a_stop_in_a_hidden_tab_keeps_the_stems_with_the_capture`, since the growing song, not the demo song, is shown from the click.  Until Step 5, the stop opens the capture by M2's path, which replaces the growing song.

* [x] 2026-11-29: Step 5: the end, with the same player.  The stop of a growing song runs `decode_capture` (M2's decode, no open).  `done` of its job runs `keep_growing_stems`: `store::keep_stored_stems_paused` pauses the reader for the moves only, then sets the new paths.  `end_growing_if_due` opens the session through `open_capture` once the decode has ended and the stems moved or failed.  In the open, `take_growing_end` and `keep_growing` keep the same player when the lane names are those of the click.  `make_lanes` is the lanes part of `load_song`.  "Listen…" is off until the end.  `decoder::test_decodes` counts the decodes for tests.  4 new browser tests in `app/src/listen/web/tests/growing.rs`, with the fake decode worker of `decode_tests` through `decode_responder`.  `web-test --browser chrome listen::web::tests` passed 51 of 51 in Chrome 158, and `stem` passed.  First failures, with stubs: a `take_growing_end` that always opens with `load_song` failed the order test ("StopThenDone: no open after the click", 2 for 1).  A stop that does nothing after a failure failed the test of a failure before the stop ("the end came").  An end that waits for the stems after a failure failed the test of a failure after the stop ("the end came").  A `take_growing_end` that ignores the lane names failed the test of a move that failed ("a new open", 1 for 1).  Changed M2 tests: `capture_with_feed` and `unstored_of_the_capture_leaves_it_listening_and_says_so` give the capture its link, as the page does.  `a_stop_in_a_hidden_tab_keeps_the_stems_with_the_capture`, `the_capture_opens_with_its_stems_whenever_done_comes` and `unstored_after_the_stop_keeps_the_mix_and_says_so` assert that the stop opens nothing and the same player plays on.  No test reads the log line "listen: the capture is kept with the same player, N lanes": the test page installs no logger.  Step 7 reads it.

* [x] 2026-12-05: Step 6: the UI and "Go live".  In `app/src/listen.rs`: `step_frames`, `go_live_target`, `clamp_seek`, `clamp_loop`, `view_frames`, `lane_span`, `paint_growing_lane`, `GrowingRow` with its line, `first_part_secs`, `status_line`, and `status`, which gives a `Press` and takes an optional capture and an optional growing song.  The texts `GO_LIVE_BUTTON`, `SEPARATING_LABEL` and `STEMS_FAILED_TEXT`.  `Link::grow` and `Link::live` hold the live edge, from `write_chain`.  `Separator::step_frames`.  In `app/src/lib.rs`: `growing_row`, `go_live`, `growing_live`, the status row while the song grows, the lanes view, the clamps of the lane click and the loop drag, and the time label.  12 new unit tests in `app/src/listen.rs`.  `cargo test -p app --test listen` passes with 3 new tests and 2 new snapshots (`growing_first_part`, `growing_playing`); `--test ui` passes with no change.  The snapshot `listening` changes, since the buttons of the status row now come before its line.  `e2e capture --browser chrome` passed after the move of its click (Surprises).  3 new browser tests in `app/src/listen/web/tests/growing.rs`; `web-test --browser chrome listen::web::tests` passed 54 of 54 in Chrome 158.  First failures, with stubs that the tests see: a `step_frames` that ignores the overlap (588,800 for 294,400); a `go_live_target` that ignores the clamp and the head (`None` for `Some(938940)`), and then one with no guard (688,640 for 644,540); a `clamp_seek` and a `clamp_loop` that do not clamp (500,000 for 294,912); a `lane_span` that fills each lane to the live edge; a `first_part_secs` of 0 (0 for 20); a `GrowingRow::line` that is empty; a `status_line` that ignores the growing song.  A `go_live_on` that is always false failed both new tests of the status row: "Go live" was not found, and the assert "Go live" after the stop.  The snapshot test first failed on the 2 missing snapshots.  With a `growing_row` whose live edge is 0, a `go_live` that does nothing and a `Link::grow` that does nothing, the 3 browser tests failed: "left: 0, right: 441000", "the head at 0 for 1660348" and "the live edge" (0 for 4,110).

* [x] 2026-12-05: a fix after Step 6, from the first run of `capture-play`.  Its screenshot showed the status line ", playing on DeviceId(...)": Step 6 set an empty status, and the output adds its name after it.  The status is now `GROWING_STATUS`.  The original lane, muted and so grey, filled with a colour near the background; the fill is now brighter, and the snapshots paint the original grey, as the app does.  First failures: `the_status_row_of_a_growing_song_follows_its_edges` ("" for "Stems of the captured tab"), and `growing_snapshots` on both images.
* [x] 2026-12-05: Step 7: the e2e scenario `capture-play`.  The page: `listen::stored_line` logs each `stored` of a growing song with its time after the first sound.  With `?checkreads=1`, `Growth::set_check_reads` makes the reader log each lane of each block that it fills (`listen::check_read_line`), with the SHA-256 of its bytes from `crypto.subtle.digest`.  The page logs "playback: playing stopped at frame N" and a `playback:` line when `playing` goes false (`StemApp::stop_lines`).  The scenario: `run_play` in `xtask/src/e2e/capture.rs`, with its pure checks and `SourceWav::long`, which writes the 2-minute WAV of `long_song` in the temporary folder.  The scenario clicks "Go live" at (126, 103) and "Stop listening" at (52, 103), measured from the screenshot of a first run.  `capture-separate` clicks "Stop listening" there too, and `shows_six_stems` takes the kept line.  New tests: `the_log_lines_of_capture_play` and `a_stop_logs_where_playback_stopped` (native), `the_check_of_reads_logs_the_hash_of_each_lane_of_each_block` (Chrome), 3 unit tests of the scenario's checks, `capture_play_has_the_model_limit_its_query_and_its_clicks`, and `capture_play_with_no_driver_fails_before_a_browser_starts`.  First failures, with stubs: an empty `stored_line` and `check_read_line` ("" for the line), a `stop_lines` that gives no line (`[]`), a `log_reads` that logs nothing ("2 blocks of 2 lanes: []"), pure checks that give `None`, `true` or nothing (each of the 3 tests failed on an assert), a `capture-play` with the limit 0 (`Some(0)` for `Some(3600)`), a `capture-play` that does nothing (the CLI test), and the old `shows_six_stems` (the kept line).  Runs of `e2e capture-play --browser chrome --weights $STEMYLA_PERF_WEIGHTS`, Chrome 158 on the M2 Pro: 3 passed in a row.  The stems started 20.0 s, 19.9 s and 20.0 s after the first sound.  "Go live" left 18.4 s, 18.4 s and 18.5 s of lag.  Each run had 25 `playback:` lines with underruns 0, held 0 and failed lanes 0, and 742 reads that cover blocks 0 to 105 of each of the 7 lanes, each equal to the kept file.  `e2e capture-separate --browser chrome --weights $STEMYLA_PERF_WEIGHTS` and `e2e capture --browser chrome` passed after them.  An earlier run failed, with the Chrome of a stopped run still separating beside it (Surprises).

* [x] 2026-12-05: Step 8: the docs.  `docs/ARCHITECTURE.md` gets the playable edge in the engine, the reader of a growing song, the start and the measured lag; Steps 6 and 7 gave it the view, "Go live" and `capture-play`.  `README.md` says that the stems start about 20 s after the first sound, and that "Go live" brings them to about 18 s behind.  `docs/invariants.md` names the phase "growing" of `the_callback_does_not_allocate_after_warm_up` under RT-1.  No new test enforces MEM-1, so its text does not change.  Step 7 added TD-114, TD-115 and TD-116, and named them under VERIFY-1.  `cargo run -p xtask -- docs-check` passes.

* [x] 2026-12-05: review round 1 fixes.  1-1: `Link` keeps the earlier song's session, and `show_earlier` names it again before the open.  First failure of `a_cancelled_pick_names_the_session_of_a_stored_earlier_song_again`: "named false: its session" (`None` for the earlier id).  1-2: a failed or stale end's open ends the growth (`Link::ends_with`).  First failure of `a_failed_open_at_the_end_ends_the_growth_and_says_why`: "the end came" (the growth stayed).  1-3: `listen::Allowed::separate`, which `StemApp::separate_offered` reads.  First failures: `a_growing_song_turns_off_each_open_and_each_reader_of_its_files` (`separate: true` for `false`), and `separate_stays_off_until_the_end_of_a_growing_song` ("Separate is offered before the end").  1-4: after `done`, `Player::at_edge` holds until the runs that the player can read, clipped to the end, are ready.  First failure of `after_the_end_a_hold_at_the_rounded_edge_waits_for_the_last_block`: "underruns before the read" (4 for 0).  1-15: `a_reader_that_lags_inside_the_edge_makes_the_player_hold` passes on the code.  With `||` changed to `&&` in `at_edge`, it failed on "no hold".  1-5 and 1-14: `stem_protocol::DEFAULT_CHUNK` and `DEFAULT_OVERLAP`, and `PLAY_STEP_SECS` from `roformer`.  First failure of `the_page_takes_the_chunk_and_the_overlap_of_the_model`, with a protocol chunk of 588,801: 588,801 for 588,800.  1-6: `stem_protocol::capture_path` and `CAPTURE_HEAD_BYTES`.  1-7: `guard_measure` fails a run with fewer than 2 `stored` times; with a stub that gives `Ok`, its test failed on "came 0.40 s late".  1-9: `listen::first_sound_ms`, and the live edge counts the frames that the capture accepted.  First failure of `the_first_sound_is_the_arrival_of_its_block_less_its_kept_frames`: 10,000 for 9,000.  New tests for the missed mutants in `engine/src/player.rs`: `the_read_bound_counts_the_tempo_the_hops_the_crossfade_and_the_latency`, `the_reach_follows_the_bound_and_wraps_along_a_loop` and `a_long_loop_loops_while_the_song_grows`.  For `StemApp::transport`: `the_classic_drums_button_is_off_while_it_runs` in `app/tests/ui.rs`.  Each of the mutants 3712:29 and 3713:29 failed it on "the button is off while it runs".  For `run_play`: `the_checks_of_capture_play_pass_only_a_clean_run`.  `cargo mutants -p engine -f engine/src/player.rs --re 'read_bound|reach|at_edge'`: 57 tested, 54 caught, 3 missed.  Two missed mutants of `reach` (324:14 `<=`, 329:33 `>=`) then failed two new cases of the reach test, applied by hand.  The third, `<=` in the guard of `at_edge`, was equal to the code, so the guard is gone (Decision log).  `cargo mutants -p xtask -f xtask/src/e2e/capture.rs` over the new check functions and `PLAY_STEP_SECS`: 44 tested, 44 caught.  Browser runs, Chrome 158: `web-test --browser chrome listen::web::tests` passed 57 of 57, and `playback` passed 26 of 26.  `e2e capture-play --browser chrome --weights $STEMYLA_PERF_WEIGHTS` passed once, Chrome 158 on the M2 Pro.  The stems started 21.0 s after the first sound, and "Go live" left 18.5 s of lag.  The 25 `playback:` lines had underruns 0, held 0 and failed lanes 0.  The 742 reads cover blocks 0 to 105 of each lane, each equal to the kept file.  The latest `stored` came 0.34 s late, so the guard stays 1 s.  Docs: 1-8, 1-10 to 1-13 and 1-16.  `.cargo/mutants.toml` and TD-33 leave out `app/src/listen/growing.rs` and `app/src/playback_tests/growing.rs`.

* [x] 2026-12-05: review round 2 fixes.  2-1: `the_pause_waits_for_a_read_in_flight_and_starts_no_read` holds the stem's read under `pb_read` with a spy of `Blob.arrayBuffer`.  First failures: a `pause_reads` with no wait failed on "the pause ended with a read in flight".  A reader that ignores `paused` failed on "reads in the pause" (4 for 0).  2-2: `a_read_past_the_edge_while_the_song_grows_counts_an_underrun` and `a_seek_past_the_edge_while_the_song_grows_waits_as_a_held_seek`.  First failures: a `ReadAhead::end` that is always the edge failed on "a read past the edge" (0 for 1).  A `Player::end` that is always the playable edge failed on "held seeks" (0 for 1).  2-3: `stem_protocol::STEMS` and `STEM_HEAD_BYTES`.  `growing::LANES`, the worker's header, the test copy in `separate.rs` and `PLAY_LANES` take them.  `listen::kept_lane_paths` gives the reader each stem's path by name.  First failures: `the_reader_takes_each_kept_stem_by_its_name`, with a stub by position: the paths in the names' order.  `the_page_takes_the_stem_order_of_the_model`, with "drums" and "bass" swapped in the protocol: the swapped order for `roformer::STEMS`.  With `STEM_HEAD_BYTES` 46: `a_stem_file_starts_after_the_header_of_engine_wav` (44 for 46) and the worker's `stems_are_written_as_16_bit_wavs` ("the header that the page skips", 44 for 46).  2-4: the phase "held after the end" of `engine/tests/realtime.rs`.  First failure, with an allocation under `!growing` after the early return of `at_edge`: "RT-1: the audio callback allocated", in that phase only.  2-5: `the_link_follows_the_frames_that_the_capture_accepts` asserts while the fake writer holds the first block.  First failure, with `link.grow(file.frames())` in `write_chain` and none in `on_block`: "the live edge while blocks wait" (0 for 15,943).  2-6: `the_link_takes_the_first_sound_before_the_arrival_of_its_block`.  First failure, with `link.first_sound(file.id(), None)`: "the first sound 9 ms before the session".  2-7: `listen::music_frames` and `listen::lag_secs`.  The status line and the log line of "Go live" count the lag from the first sound.  First failures: `the_lag_counts_the_time_since_the_first_sound`, with a `music_frames` of 0 (0 for 44,100), and `the_line_of_a_growing_song_says_what_plays` ("18 s" for "19 s").  2-8: `first_part_secs` adds one block.  First failure: 20 for 21.  The snapshot `growing_first_part` changes, since the estimate is now 9 s.  2-10, 2-11 (first failure, with `<` for `!=`: `[]` for "3 hashes for 2 reads") and 2-12.  2-9 is refuted, so nothing changes.  Runs, Chrome 158: `web-test --browser chrome playback` passed 27 of 27, `listen::web::tests` passed 58 of 58, and `stems_are_written` passed.  `cargo test -p engine` and `cargo test -p app --test listen` pass.  `e2e capture-play --browser chrome --weights $STEMYLA_PERF_WEIGHTS` passed once on the M2 Pro.  The stems started 21.0 s after the first sound, and "Go live" left 18.8 s of lag.  The 25 `playback:` lines had underruns 0, held 0 and failed lanes 0.  The 742 reads cover blocks 0 to 105 of each lane, each equal to the kept file.  The latest `stored` came 0.36 s late, so the guard stays 1 s.

* [x] 2026-12-05: review round 3 fixes.  3-1: a diff of "The delay" in the parent, for the orchestrator.  The ready edge lags the live edge by at most about 18 s, and "Go live" brings the lag to about 19 s.  3-2: `the_status_row_counts_the_music_from_the_first_sound`.  First failures: a `Link::music_frames` that gives `live`, and a `growing_row` with `music: link.live()`.  Each failed on "the music: 441000 frames for 882015 to 882015".  `capture-play` asserts a lag of "Go live" from 15 s to 22 s (`lag_in_band`).  First failure, with a stub that gives `lag.is_some()`: the assert of a lag 0.1 s below the band.  3-3: after the stop, `Link::music_frames` stays at its value at the stop, and at most the live edge.  First failure of `the_music_stops_at_the_stop_of_the_capture`: "the music after a late stop" (882,002 for 441,000).  With a cap at the live edge and no freeze, it failed on "the music 50 ms after the stop" (223,366 for 220,501).  3-4: this plan and `docs/ARCHITECTURE.md` call `music` a count of frames.  3-5: `the_paused_keep_gives_the_reader_each_stem_by_its_name`.  First failure, with the old call site (the paths by position, then the capture): the paths in the reversed order of the names.  3-6: PROTO-1 names the 3 tests of the stem layout.  3-7 is refuted, so nothing changes.  Runs, Chrome 158: `web-test --browser chrome music` passed 2 of 2, and `the_paused_keep_gives` passed.  `e2e capture-play --browser chrome --weights $STEMYLA_PERF_WEIGHTS` passed once on the M2 Pro.  The stems started 21.0 s after the first sound, and "Go live" left 18.8 s of lag, in the band.  The 25 `playback:` lines had underruns 0, held 0 and failed lanes 0.  The 742 reads cover blocks 0 to 105 of each lane, each equal to the kept file.  The latest `stored` came 0.34 s late, so the guard stays 1 s.

* [x] 2026-12-05: review round 4: 6 nits, each reported, not fixed under the late rule.  No blocker, no confirmed should-fix and no finding on a strict rule, so the stop rule of decision 0024 holds.
* [x] 2026-12-05: review rounds: 4 rounds, 38 agents, 3,050,564 tokens, 147.3 wall minutes, 0 interventions.  Rounds 1 to 3 fixed each confirmed finding (23299e3, e7d9986, 04376a5), and the orchestrator applied three diffs of the parent plan.  Round 4 reported 6 nits as not fixed.  The log is `reviews/listen-along-capture-2026-11-28-m3.md`.

## Surprises and discoveries

* 2026-11-29, Step 1: from frame 0, the chipmunk reads of a 3,072-frame callback are 6,144 frames.  Each block edge is 0, 2,048 or 4,096 frames past a multiple of 6,144.  So from frame 0, no read lands 5,376 to 6,144 frames before the edge, and a bound with no factor 2 passes.  The hold test also starts from frame 344, where the last read before the edge starts 5,800 frames before it.
* 2026-11-29, Step 2: a write through a sync access handle shows in a new `File` before a flush, in Chrome 158 and Safari 27.2.  So the stem files need no flush for the page to read them as they grow.
* 2026-12-05, Step 6: in `e2e capture`, the status row is at y 103, not at M1's y 76.  The top bar wraps into two rows, and the status line "Opened ..." comes before the status row, and Step 6 does not change the height of the rows.  With the buttons first, `e2e capture` clicks (52, 103), and it passed in Chrome 158.
* 2026-12-05, Step 7: in each run of `capture-play`, the first `stored` came about 19.95 s after the first sound, and the second only 3.48 s later.  Chunk 2 needs 3 steps of capture, which come at 20.0 s, so its `stored` comes at about 23.4 s.  Until the stop, each later `stored` came 5.98 s to 7.04 s after the one before it, since the page posts the capture in blocks of about 1 s.  The latest came 0.33 s, 0.34 s and 0.36 s after the last one plus one step.  Each chunk took 3.42 s to 3.51 s.
* 2026-12-05, Step 7: a stopped run of `capture-play` left its Chrome running, and it went on separating.  The next run shared the GPU with it.  Its chunks took 5.6 s to 6.4 s, the stems started 25.2 s after the first sound, and the player held 24,576 frames.  At the first `stored`, the edge is 262,144 frames (5.94 s), so a chunk of more than about 5.7 s makes the head reach the edge.  The player then held and played on, as the design says.  So the margin of the start holds only while a chunk takes less than about 5.7 s.
* 2026-12-05, Step 7: ChromeDriver starts Chrome with `--disable-background-timer-throttling` and `--disable-backgrounding-occluded-windows`.  So the hidden app's tab of `capture-play` does not slow its timers (TD-115).
* 2026-12-05, review round 1: with the first sound timed from the arrival of its block, the start measures 21.0 s, not 20.0 s.  The first `stored` came 20.95 s after the first sound, not 19.95 s.  So the true first sound came about 1 s before the first write, one block of the worklet.

## Decision log

* 2026-11-29, agent: only a capture whose separation starts at the click grows as the open song.  Reason: a capture with no stems has nothing to play that the monitor does not give, and a player of the original would let the user hear the song twice.
* 2026-11-29, agent: the monitor is silent from the click of a growing song, not only while the stems play.  Reason: the stems start at the song's 0:00, so a monitor until then makes the user hear about 21 s twice.
* 2026-11-29, agent: the playable edge is the ready count rounded down to a whole block.  Reason: the reader then never reads a part of a block, and the cost (at most 0.74 s) is in the parent's delay already.
* 2026-11-29, agent: Step 2 measures the bytes of a `.part` file with no flush first, and adds a flush only if a read fails.  Reason: the parent gives both options, and a flush with no failing read has no test that can fail first (plan review round 1).
* 2026-11-29, agent: the stems start at the first `stored`, when the reader holds the run from 0, with no other margin.  Reason: the proof in "The ready count and the start" gives at least 1.7 s at 3.43 s for each chunk.
* 2026-11-29, agent: "Go live" uses the time of the last `stored` and a measured guard, with no new field in `progress`.  Reason: the next `stored` comes one step after the last one, and the page knows the step from its settings (PROTO-1 has no new message).
* 2026-11-29, agent: the stop of a growing song runs M2's decode, and opens no song again.  The parent's test case "The stop does not decode the song again while playback runs" changes by a diff for the orchestrator.  Reason: see "The end".
* 2026-11-29, agent (plan review round 1): the growing song opens in the click's frame through `load_song`, not at the first sound from the write chain.  Reason: the swap then uses `play_on_output` with its health check and the click's user activation, needs no new engine API, and keeps one read-ahead buffer alive.  The parent asks for the capture to be the open song at its first sound; it is open from before then.  A capture that keeps nothing shows the earlier song again.
* 2026-11-29, agent (plan review round 1): every other open is off while the song grows.  Reason: an open would replace the growing song while the capture goes on.
* 2026-11-29, agent (plan review round 1): a failure of the stems has four causes and two cases, before and after the stop, each with a test.  The no-decode option at the stop was weighed (round 2 corrected its reason: it only moves the decode).
* 2026-11-29, agent (plan review round 2): the hold and its end use one predicate, with the loop's wrap in the limit.  The reader waits 50 ms before its second try of a growing lane.  The end runs the lanes part of `load_song`, makes the session current, and logs the kept line.  A failure after the stop waits for the decode.  A move that failed opens the song with `load_song`.  Reason: each was a case that the round found in the code.
* 2026-11-29, agent: the e2e scenario plays a 2-minute WAV of `long_song`, not a loop of the fake device.  Reason: it needs no check of the device's loop, and the capture stops before the file ends.
* 2026-11-29, agent (Step 1): the hold checks the parts of the reach, each at most the bound long: from the position, and along a loop in force to its end and crossfade, then from its start.  Reason: one test then starts and ends the hold, and it reads the same parts that the `process` reads.
* 2026-11-29, agent (Step 1): a seek while the player holds at the edge jumps at once, with no fade-out.  Reason: a hold reads nothing, so a fade-out would wait for the next `stored`.
* 2026-11-29, agent (Step 1): the plan's stub "a player that stops at the edge" fails no test alone.  Reason: the hold comes before the stop check in `process`, so the head never reaches the edge while the song grows.  Each test asserts that `playing` stays true, and the stubs together failed on it first.
* 2026-11-29, agent (Step 2): `StemWriter` keeps its one flush at the end.  Reason: 6 runs, 3 in Chrome 158 and 3 in Safari 27.2, read each segment with its bytes after each `put`, with no flush.
* 2026-11-29, agent (Step 2): the test drives `StemWriter::put` directly, not the separation that sends `stored`.  Reason: `emit` sends `stored` after `put` ends, so a read after `put` is a read after `stored`, with no model.
* 2026-11-29, agent (Step 3): the reader of a growing song reads nothing until the path list has one path for each stored lane.  `LaneFile::path` of a growing lane is empty.  Reason: the session id comes only at the first sound, and the lane formats must be known at the click.
* 2026-11-29, agent (Step 3): `Growth::pause_reads` waits at most 5 s for a read in flight.  Reason: a read that never ends must not hold the move of the stems for good.
* 2026-11-29, agent (Step 4): `load_song` takes the growing state from an argument of `load_song_with`, not from a field of `Shown`.  Reason: `Shown` has 12 struct literals, and the growth is web only.
* 2026-11-29, agent (Step 4): `Link::monitor` makes the gain node in `start_listening`, after `begin_capture_separation`.  Reason: the capture context exists there, and the tests of M2 call `begin_capture_separation(NAME)` with no context.
* 2026-11-29, agent (Step 4): if the post of the capture's separation fails after the open, the earlier song shows again.  Reason: the open comes first, since the link needs the new `SharedParams`.
* 2026-11-29, agent (Step 4): the unit test of `listen_waits` checks that "Listen…" waits for an open or a save with the model ready.  No browser test checks the button.  Reason: the button needs an egui frame of the top bar, and the rule is the pure function.
* 2026-11-29, agent (Step 5): the end opens the session through `open_capture` and the inbox, as the Storage menu does.  The open keeps the same player when the lane names match.  Reason: `restore_stored` makes the `Shown` from `meta`, and the inbox path makes the session current and logs the kept line.
* 2026-11-29, agent (Step 5): the end is checked after the stop's decode, after the move of the stems, and in each frame.  Reason: a failure comes from `onmessage`, which reaches no decoder.
* 2026-11-29, agent (Step 5): the link keeps the reason of `unstored`, and the end's open shows M2's text of it.  Reason: M2's open carried it, and the open now comes after `unstored`.
* 2026-11-29, agent (Step 5): "Listen…" is off until the growing song ends.  Reason: a click before the end would replace the song while its stems move.
* 2026-12-05, agent (Step 6): `app/src/listen.rs` holds the worker's default chunk (588,800) and overlap (2), and `Separator::step_frames` takes the values of the page's query, as the worker does.  Reason: `app` cannot take `roformer` (LAYER-1).  A unit test pins the step at 294,400.
* 2026-12-05, agent (Step 6): the app clamps a seek and a loop's end of a growing song, in the lane click and the loop drag, with pure functions.  The engine does not change.  Reason: the engine's end is `LIMIT_FRAMES` while the song grows, and the clamps need only the playable edge.
* 2026-12-05, agent (Step 6): `Link` holds the live edge, which `write_chain` sets after each write, next to `feed.grow`.  Reason: it runs outside egui frames, as the ready count does.
* 2026-12-05, agent (Step 6): the snapshots show the status row and 7 lanes that `listen::paint_growing_lane` paints, in `app/tests/listen.rs`.  Reason: a native `StemApp` has no growing song.  Browser tests cover `growing_row` and `go_live` of `StemApp`.
* 2026-12-05, agent (Step 6): `listen::status` gives an `Option<Press>` (`Stop` or `GoLive`), and takes an optional capture and an optional growing song.  Reason: one row holds both buttons.
* 2026-12-05, agent (Step 6): the buttons of the status row come before its line, for each capture.  Reason: the line of a growing song changes its length, so a button after it moves under the pointer.  `e2e capture` clicks "Stop listening" at (52, 103), measured from its screenshot, and `MODEL_STOP_X` of `e2e capture-separate` moves to 52.  The snapshot `listening` changes.
* 2026-12-05, agent (Step 6): the status row shows while a capture runs or a song grows.  After the stop, it keeps the growing line and "Go live", with no "Stop listening", until the end.  Before the first sound, it says "waiting for sound".  Reason: the song grows after the stop until `done`.
* 2026-12-05, agent (Step 6): while the song grows, the time label shows the live edge as the length.  The transport's status line says `GROWING_STATUS`, "Stems of the captured tab", then the output.  Reason: the status row says the state, and the length of `LIMIT_FRAMES` (about 3,043 s) is wrong.  An empty status line first gave ", playing on ..." (see the fix after Step 6).
* 2026-12-05, agent (Step 6): a paused growing song says "Captured 2:41.  Stems ready to 2:27.  Paused at 2:23."  After a failure, the line says `STEMS_FAILED_TEXT`, "The separation stopped, so this capture keeps no stems."  From the first `stored` to the automatic start, the line keeps the estimate, at least 1 s.  Reason: each state needs a true line, with no new text where a format of the plan's texts fits.
* 2026-12-05, agent (Step 6): "Go live" is on while the song grows, its stems play and they did not fail.  The page logs each press with the target, the edge and the lag, for `e2e capture-play`.
* 2026-12-05, agent (Step 7): the guard of "Go live" stays 1 s.  Reason: in 3 runs of `capture-play` on the M2 Pro, the latest `stored` came at most 0.36 s late, and twice that is less than 1 s (TD-114).
* 2026-12-05, agent (Step 7): the page logs each `stored` of a growing song always, and the reader logs its blocks only with `?checkreads=1`.  Reason: a `stored` comes once a step, and a block of 7 lanes about each 0.74 s.
* 2026-12-05, agent (Step 7): the page logs where playback stopped, and a `playback:` line, when `playing` goes false, for any song.  Reason: the last seconds of play are then in a line, and the scenario sees the end of playback.
* 2026-12-05, agent (Step 7): `capture-play` writes its 2-minute WAV in the temporary folder, as `SourceWav` does, not in `target/e2e`.  Reason: Chrome's fake device reads no file in a folder that macOS guards, and the repo is in Documents.
* 2026-12-05, agent (Step 7): the checks of the hashes cover each block from 0 to the block of the end of playback, of each of the 7 lanes.  "Go live" skips no block, since the reader reads ahead to the edge before the seek.
* 2026-12-05, agent (Step 7): TD-114, TD-115 and TD-116 come with this step, since its scenario makes each gap known.  TD-115 also names the timer flags of ChromeDriver.
* 2026-12-05, agent (review round 1, finding 1-4): after `done`, `Player::at_edge` holds until the runs that it can read, to the end, are ready.  It applies to a song whose ready count is set.  Reason: the simpler of the two options.  It changes the engine only, and an engine test covers it.  The other option, a reader that ends the growth after the last block, needs the page.
* 2026-12-05, agent (review round 1, findings 1-5 and 1-14): `stem-protocol` holds the default chunk and overlap.  `app` takes `stem-protocol` on each target, since native code reads the step.  `xtask` takes `stem-protocol` as a dev-dependency, and a test ties both to `roformer` (LAYER-1).  This replaces the Step 6 line on `app/src/listen.rs`.
* 2026-12-05, agent (review round 1, finding 1-9): the live edge counts the frames that the capture accepted, not only the written ones.  The lag of "Go live" still leaves out the block in the worklet, up to about 1 s.  Reason: a small change in `on_block`.
* 2026-12-05, agent (review round 1, finding 1-9): the first sound is the arrival of its block, less its frames from the first sound on.  The function is `listen::first_sound_ms`.  The start and the stored times count from it.
* 2026-12-05, agent (review round 1, finding 1-2): a failed or stale end's open ends the growth, and the page shows the open's error.  The song stays on the click's player, and the opens come on.
* 2026-12-05, agent (review round 1): for a run past the end, `Player::at_edge` asks for 0 frames, with no guard.  Reason: the guard `from < to` had an equal mutant, `<=`, and a ready state of 0 frames is true.
* 2026-12-05, agent (review round 2, finding 2-3): `stem_protocol` holds the stem order (`STEMS`) and the stem file's header size (`STEM_HEAD_BYTES`).  The worker names its stems from `roformer::STEMS`, and a test of `xtask` ties the two.  Reason: the protocol crate already holds the defaults that both sides use, and it cannot take `roformer` (LAYER-1).
* 2026-12-05, agent (review round 2, finding 2-3): after the move, the reader takes each stem's path by its name, in its own lane order (`listen::kept_lane_paths`).  A stem that the worker did not name keeps its `.part` path.
* 2026-12-05, agent (review round 2, finding 2-1): the test holds the read under `pb_read` with a spy of `Blob.arrayBuffer`.  Reason: `pb_read` is an export of an `inline_js` module, and a test cannot replace it.
* 2026-12-05, agent (review round 2, finding 2-4): the phase "held after the end" plays until the hold starts, for at most 5 s, then 0.5 s more.  Reason: the read-ahead buffer holds blocks ahead of the head, so the hold starts only after they play.
* 2026-12-05, agent (review round 2, finding 2-6): the test plays the source before the capture starts, with blocks of 1 s.  Reason: the first block then holds sound throughout, so the first sound comes about 1 s before the session.
* 2026-12-05, agent (review round 2, finding 2-7): the lag of "Go live" and of the status line counts from the first sound: the time since then, at 44,100 frames a second, less the target or the head.  This replaces the line of review round 1 on the block in the worklet.  The docs say about 19 s: `e2e capture-play` measured 18.8 s.
* 2026-12-05, agent (review round 2, finding 2-8): the estimate of the first stems adds one block (1 s), the wait of the page's post of a block.  Reason: the measured start is 21.0 s, and the estimate at 0 s of capture was 20 s.
* 2026-12-05, agent (review round 2, finding 2-12): `app` keeps `stem-protocol` on each target, and only its comment changes.  Reason: the team leader's brief.
* 2026-12-05, agent (review round 3, finding 3-3): at the stop, `music` stays at the smaller of its frames then and the live edge.  Reason: the stop comes in an egui frame, which a hidden tab can give late.  The live edge then holds each captured frame.
* 2026-12-05, agent (review round 3, finding 3-2): `capture-play` asserts a lag of "Go live" from 15 s to 22 s.  Reason: the runs measured 18.4 s to 18.8 s.  A loose band fails a wrong count of the lag, and not the noise of one run.
* 2026-12-05, agent (review round 3, finding 3-1): the parent's line on the lag after "Go live" changes by a diff for the orchestrator.  Reason: agents of a milestone do not edit the parent plan.

## Outcomes and retrospective

Achieved, by the parent's M3 goals and acceptance:

* A capture that separates while it grows is the open song from the click of "A browser tab".  Its stems start by themselves, also with the app's tab hidden.  `e2e capture-play` measured the start at 21.0 s after the first sound, on this Mac.
* The stems play with no gaps while the capture and the separation go on.  Each run of `capture-play` had 0 underruns, 0 held frames and 0 failed lanes.  All 742 block reads equal the kept files, so the frames that played are the kept stems.
* "Go live" brings the lag, counted from the first sound, to about 19 s (18.8 s measured).  Seek, loop, pause and tempo work on the ready part.
* The user does not hear the song twice: the monitor of a growing song is silent from the click, and comes back only at a failure of the stems.
* At the end, the song is a normal kept song on the same player.  The stop decodes the capture in its own worker and opens nothing.  The parent's test case changed to match (the orchestrator's diff).
* The engine holds at the playable edge, and after `done` until the last part block is read.  The allocation test covers both holds (RT-1).
* The stem order and the stem header size are in `stem-protocol`, tied by tests to the worker and to `roformer`.

Not achieved:

* By hand, in the PR: a tab of a web player in Chrome, from "Listen…" to "Stop listening", with the drums muted.  No person did it yet.
* The guard of "Go live" is measured on this Mac only (TD-114).  The e2e flags hide the user activation at the click and the slow timers of a hidden tab (TD-115).  No automated run checks a growing song in Safari (TD-116).
* The margin of the start holds only while a chunk takes less than about 5.7 s.  Safari's chunk on this Mac is 5.40 s (Surprises, Step 7).
* `capture-play` needs a GPU and the weights, so CI does not run it (TD-39).
* Round 4 reported 6 doc nits as not fixed (4-1 to 4-6).

To do differently:

* Name what each measure counts from before a number goes in a doc.  Rounds 1 to 3 each corrected the start or the lag, because the clock of the first sound and the reference of the lag changed.
* Give each wiring of a pure function a test, not only the function.  Rounds 2 and 3 found tests that could not tell the new wiring from the old (the live edge, the music count, the reader's pause).
* Write each polling loop so that it cannot match itself, and end it before the final report.  Three loops of round 1 ran for hours.
* Split a step that holds a design and its UI.  An implementer ran out of context after Step 5, and a second one after reading Step 6.

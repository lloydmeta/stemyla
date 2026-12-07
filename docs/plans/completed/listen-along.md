# Listen-along: separate the audio of another app while it plays

## Purpose

A musician wants to practise a part of a song that they have only from a streaming source, with no file.  Today Stemyla separates only a file.  This plan lets the page capture the audio of a browser tab, or of a loopback input device.  The page keeps the capture as a song in browser storage.  It separates the song while the capture continues.  In Chrome on this Mac, the stems start about 21 s after the first sound.  "Go live" brings them to about 19 s behind.  When the user stops, the capture is a normal kept song, with loop, tempo and saves.

The delay comes from the model's window, not from the GPU, so a faster GPU does not remove it (see "The delay").  The user does not hear the original, so a fixed delay is acceptable for practice.

## Context and orientation

The state on 2026-11-28, at `b2a7718` on `main`.  The machine is the maintainer's Apple M2 Pro (arm64), macOS 27.2, Chrome 158.0.8127.88, Safari 27.2.

### How a song opens today

* `open_picked` (`app/src/lib.rs`) and `open_chosen_now` take a dropped or picked file.  `store::save_sources` (`app/src/store.rs`) writes the original file to `sessions/<id>/src/<i>.<ext>` through the write worker, then writes `meta`.
* `open_saved` gets `StoredSong::NeedsDecode`, and `decode_session` posts a `DecodeRequest` (`protocol/src/decode.rs`) to the decode worker.  `decoder/src/pass.rs` writes `mix.f32` and `decoded/<i>.f32` (raw `f32` little-endian, interleaved stereo, 44.1 kHz, no header) and the overviews.
* `store::keep_decoded` moves the files into place.  `store::stored_sources` makes `lanes::Shown`, whose lanes read their audio from storage (`LaneAudio::Stored`).
* A session's id is its creation time in milliseconds.  `store::list` lists the kept songs, newest first.  The layout of a session is at the top of `app/src/store.rs`.

### How a separation runs today

* `start_separation` (`app/src/lib.rs`) posts `Request::Separate { mix, session }` (`protocol/src/lib.rs`).  On the storage path, `Mix::Stored { path, frames }` sends no samples.
* `separate_mix` (`worker/src/web.rs`) makes a `roformer::demix::Demixer` over `StoredMix` (`worker/src/web/mix.rs`).  `StoredMix::open` requires a file of exactly `8 * frames` bytes.  After the last chunk, `unchanged()` fails if the file's size or `lastModified` changed.
* `separate_chunks` runs one chunk at a time and gives each finished span to `StemWriter::put` (`worker/src/web/stems.rs`).  `StemWriter::open(len)` needs the length.  `finish` needs `frames == len` before it writes the WAV header.
* The page shows the stems only after `Done` (`keep_stored_stems`, `app/src/store.rs`).  No code plays a `.part` file while it is written.

### The demixer

`Demixer::new` (`roformer/src/demix.rs`) reads `source.frames()` once.  These depend on it: the choice to reflect-pad (`padded`), the right-hand reflect pad, the last chunk's window (no fade-out), `total()`, `num_chunks()`, `output_len()` and the trim in `take_ready`.  `take_ready` already gives the finished samples after each chunk.  The tests `streamed_segments_match_the_whole_song_result_exactly` and `finish_alone_matches_the_whole_song_result_exactly` show that the incremental output equals the whole-song output.

### Playback

* `engine::player::Player` gets a fixed `frames` in `with_sources`.  `next_run`, `loop_in_force`, the stop at the end and `jump_to` use it.
* On the storage path, `engine::readahead::ReadAhead` (decision 0017) reads blocks of `BLOCK_FRAMES` (32,768) from the lane files, up to a fixed `frames`.  `StemSource::ready` tells the player whether a block is in memory.
* The output is cpal 0.18.2's Web Audio host (`engine/src/live.rs`).  `LiveOutput` keeps the stream private; `live.rs` reaches its `AudioContext` through `audio_context()`.  The app has no accessor to it today.
* Tempo is 0.5 to 1.5 (`engine/src/params.rs`).

### Samples above full scale

The 16-bit writers clamp: `engine::wav::write_pcm16` and the worker's `pcm16` (stems, FLAC, ALAC).  The player clamps its output.  A one-source `mix.f32` keeps the decoded samples as they are.  So a capture with peaks above 1.0 keeps them in `f32`, and only a 16-bit save of the original clamps them, as for a decoded MP3 today.

### Browser glue

No crate uses `getUserMedia`, `getDisplayMedia`, `MediaStream`, `AudioWorklet` or `MediaStreamTrackProcessor`.  The app has no hand-written `.js` file.  Its JavaScript is in `wasm_bindgen(inline_js)` blocks, for example in `app/src/store.rs`.

### Tests

* UI snapshots: `app/tests/ui.rs`.  Browser tests: `xtask web-test`.  Scenarios: `xtask e2e` (`xtask/src/e2e.rs`), through WebDriver (`xtask/src/webdriver.rs`), with Chrome flags in `Session::new`.  No scenario uses a fake media device today.
* `e2e` writes some protocol messages by hand (`xtask/e2e/worker.js`, PROTO-1).
* `synth` writes the demo song's stems as WAV files for `e2e` at run time, so no audio is committed (ASSET-1).

### The delay

A chunk is 13.35 s (588,800 frames), and a new chunk starts every 6.68 s (`docs/ARCHITECTURE.md`).  With the left reflect pad, chunk k needs the input up to (k + 1) x 6.68 s.  Chunk 0 is the exception: it reads a whole chunk (13.35 s), because `Demixer::whole` widens each read to a chunk.  So the first stems come later than the steady lag (the M3 section).  When chunk k ends, the stems are final up to k x 6.68 s.  A block is about 1 s.  So a sample after the first 6.68 s is final at most 13.35 s after it arrives.  Add one block and one chunk's time.  At 3.43 s for each chunk (Chrome on this Mac, `plans/completed/gpu-speed.md`), playback can start about 21 s after the first sound.  At 100 % tempo it then stays 21 s behind.  `e2e capture-play` of M3 measured a start 21.0 s after the first sound, timed from the arrival of its block.  The ready edge lags the live edge by at most about 18 s.  "Go live" brings the lag to about 19 s (the M3 section).  The lag counts from the first sound, as the start does.  M3 measured a lag of 18.8 s after "Go live".  Separation keeps up while one chunk takes less than 6.68 s.  Since M4, the start waits a delay from the time of chunk 0.  So the stems play with no hold while one later chunk takes up to about 25 % more than chunk 0 (TD-114).  A test with chunks of 5.4 s and one of 6.2 s holds no frame.  For an input capture in a browser with no `setSinkId`, such as Safari 27.2 on this Mac, the stems play only after the stop (decision 10).

### M0: what the probe found (2026-11-28)

A probe page (not committed) captured a tab with `getDisplayMedia` in Chrome 158 on this Mac.  The maintainer ran it on a web music player.

* The track gives real stereo sound, not silence: 16.6 s of sound in 16.6 s; the two channels differ.  The maintainer heard the song through the probe page.
* `getSettings()`: `sampleRate` 44100, `channelCount` 2, `echoCancellation`, `autoGainControl` and `noiseSuppression` false, `suppressLocalAudioPlayback` true.  The captured tab went quiet.
* Peaks reach +1.5 dBFS.
* Before the song starts, the track gives exact zeros (2.3 s in one run).
* Chrome has `AudioContext.setSinkId` and `restrictOwnAudio`.
* Safari 27.2 gives no tab audio, as WebKit bug 186294 says.

`docs/references/browser-quirks.md` holds these facts (M0's commit).

## Plan of work

Four milestones after M0, in order.  Each one ships a working step.  The user interface text never names a music app or a streaming source.  The page finds what a browser can do by feature detection and by checks of the stream.  It never reads the user agent to decide (maintainer, 2026-11-28).

### M0: the probe's findings (done in the plan's commit)

The findings above go into `docs/references/browser-quirks.md`.  No code.  No review rounds: it only records a measurement.

### M1: capture a tab, keep it as a song, then separate

The user presses "Listen…", picks a tab, and plays a song.  The page captures it until the user presses "Stop listening", or the tab's sharing stops.  The capture becomes a kept song, which opens as a dropped file does.  The user then presses "Separate 6 stems" as today.

* Simplest first: the capture is written as a 32-bit float WAV file (`WAVE_FORMAT_IEEE_FLOAT`) in the session's `src/`.  At the stop, the page writes the header and runs the existing open path, decode included.  So M1 adds no new kind of stored song.  First, a test shows that `engine::decode` reads such a file bit for bit.  If it does not, M1 adds that reader.
* The capture keeps `f32`, so peaks above 1.0 stay (Context, "Samples above full scale").
* The page gets the samples from the `MediaStream` with an `AudioWorklet` in an `AudioContext` at 44,100 Hz.  The worklet's module is a JavaScript string in Rust, loaded through a Blob URL, as the other `inline_js` code is.  So the build stays Rust only (BUILD-1).  The worklet posts blocks of about 1 s, transferred (MEM-2).  Each write to browser storage passes a whole array (MEM-5).
* Capability checks: offer "A browser tab" only when `getDisplayMedia` exists.  After the pick, check for an audio track and `suppressLocalAudioPlayback`.  Without an audio track, tell the user, and keep that result for the browser in `localStorage`.  Without suppression, ask the user to mute the source.
* Capture starts at the first sample that is not zero.  The page warns after 10 s of exact zeros ("This tab shares only silence").
* A capture stops at the decode limit (decision 0013, 1 GiB of `f32`, about 50 minutes).
* A notice in the source dialog: capture only what you have the right to record; the capture stays in this browser.  A proposed decision record says that a capture is kept as a song, with this notice.  The maintainer's answer of 2026-11-28 accepts it.
* Automated checks (VERIFY-1):
  * A browser test feeds a `MediaStreamAudioDestinationNode` that plays the `synth` demo song into the capture code.  The kept song's samples equal the source's.
  * A browser test of the silence check and the start at the first sound.
  * An `e2e` scenario `capture` tries `--auto-select-tab-capture-source-by-title` with a page that plays the demo song.  Community reports say that this flag cannot tick "Share tab audio".  If no flag gives tab audio, the scenario uses Chrome's fake input device with a `synth` WAV (`--use-file-for-fake-audio-capture`) through the same capture code.  The `getDisplayMedia` call itself then gets a TD entry and a hand check in the PR.
  * UI snapshots of the source dialog and the "Listening" status.
* Acceptance: `xtask web-test` runs the new tests, which fail before the change.  `xtask e2e capture` passes in Chrome.

### M2: separate while the capture continues

The separation starts when the capture has enough input for the first chunk, and goes on while it grows.  When the capture stops, the last chunks finish.  The stems are the same as a separation of the whole capture.  This holds for a capture with no exact zeros at its end.  After M4 trims those zeros, the stems are the untrimmed separation, cut to the trimmed length.

* `Demixer` gets a source whose length is known only at its end.  It always reflect-pads.  It runs a chunk only when the input for that chunk is there.  At the end, it makes the right-hand pad and the last window as today.  A capture of 13.35 s or less separates after the stop with the whole-song path, as `Demixer::new` decides today.
* A native test: for songs of several lengths, the growing source's stems equal `Demixer::new`'s stems exactly, as the existing streaming tests do.
* The worker reads the growing capture.  Simplest first: the worker reads the capture file in spans, as `StoredMix` does, with a new `getFile()` for each span.  Chrome refuses a read of a `File` after a write (`browser-quirks.md`, "Safari reads a stored file as it is when read").  A sync access handle can also lock the file.  So a browser test measures this first.  If the reads fail, the page also posts each block to the worker, transferred.  The worker then keeps at most two chunks of input (MEM-1).
* The capture file (M1) is `src/0.wav` of a session that is not the open song: 44 header bytes, then the samples.  `StoredMix` reads a file of exactly `8 * frames` bytes with no header, so the growing source reads from byte 44.  The write worker opens and closes the file for each block, so the file is free between writes.  Its reply gives each block back; the fallback posts that block to the worker with no copy (MEM-1, MEM-2).  Today `capture_put` drops that block (`app/src/store.rs`), so M2 makes it return the block.  The file's `lastModified` changes at each write, so the growing source does not use `StoredMix::unchanged`.
* Goal: in M2 the capture is not the open song, and its separation keeps its stems with the capture.  M2's plan designs how.  Test cases:
  * The capture's separation takes the one job slot, so "Separate 6 stems" is off while listening (`start_separation` in `app/src/lib.rs` allows one job).
  * The worker writes the stems into the capture's own session.  At Done, the capture's `meta` lists them (`keep_stored_stems` in `app/src/store.rs`).
  * After the stop, the capture opens with its stems.
* New messages for the input that grows and for its end, with one encoder and one decoder (PROTO-1), and the same change in `xtask/e2e/worker.js`.  `StemWriter` gets a length only at the end.
* GPU speed: the worker reports each chunk's time.  If a chunk takes longer than 6.68 s, the page says that separation falls behind, and the capture continues.
* Acceptance: the native equality test; a browser test of the growing source; `xtask e2e` with the model (`stored-stems` or a new `capture-separate`) shows the stems of a growing capture equal those of the stopped capture file, separated whole.  The scenario stops the capture before the source goes silent, so the compare still holds after M4.  The browser's track changes some samples (`app/src/listen/holding.rs`), so the compare is never against the source song.

### M3: play the stems while the song grows

In Chrome on this Mac, the stems start about 21 s after the first sound.  "Go live" brings them to about 19 s behind.  They play with no gaps while the capture and the separation continue.

* The player gets the length of the capture's limit and a "ready" frame count that grows.  A block past the ready count is not ready, so the player must not play past it.  Today the player holds only after a jump.  In play, a frame that no slot holds plays as silence and counts an underrun (`engine/src/readahead.rs`).  `ReadAhead` and `Playback` read the stem files up to the ready count.  Today a read that gives fewer bytes than its range fails (`Reader::read` in `app/src/playback.rs`).  The reader gets the file again and reads once more.  If that read is short too, the lane fails for good and plays silence from then on.  `ReadAhead::failed_lanes` counts it, and the page shows a status line.  So a read past the written end of a `.part` file loses the whole lane, not one block.  A step is not a whole number of blocks, so the ready edge usually cuts a block.  The page reads a file that grows with a new `getFile()` for each block.  M2 measured it in Chrome 158 and Safari 27.2: 0 failed reads (the Surprises of M2's milestone plan, Step 1).  The stems grow in `<session>/stems/<name>.part`: 16-bit stereo, after a 44-byte header whose sizes stay 0 until `done`.  At `done`, the page moves each file to its `.wav` name (`keep_stored_stems`).  So a `File` or a handle of a `.part` file goes away while playback runs.  M2 measured reads of a file whose writer holds one sync access handle and flushes after each block.  `StemWriter` flushes only at the end (`stems_finish`).  So M3 first adds a flush after each segment, or measures reads with no flush in Chrome and Safari.
* Goal: playback starts by itself, then plays with no gaps.  M3's plan designs the start rule, the margin and "Go live".  Facts from M2:
  * Chunk 0 reads a whole chunk (13.35 s), because `Demixer::whole` widens a read to a chunk.  M2's worker waits for more than `2 * border` frames (`Demixer::can_grow`), one frame more than chunk 0 needs.
  * The page posts the frames after each block of about 1 s.  So chunks 0 and 1 both run after about 14 s.  Chunk 0 gives no stems.
  * The ready count grows by one step (294,400 frames, 6.68 s) at each chunk's `stored`, not smoothly.
  * The first `stored` comes about 21 s after the first sound, at 3.43 s for each chunk (20.95 s and 20.97 s in M3's `e2e capture-play`).  After that, the ready edge lags the live edge by at most 2 x step, plus one block, plus one chunk time: about 18 s.  After "Go live", M3 measured a lag of 18.8 s from the first sound.
  * The page gets no chunk time today.  `progress.secs` is the time since the separation started.  The time of each chunk is only in the worker's log line.  A new field of `progress` needs one encoder and one decoder (PROTO-1).
  * `e2e perf` gates the lower quartile of the chunk times: 3.43 s, with a bound of 3.77 s.  So many chunks, not only the first, can take longer than 3.43 s.  `e2e perf` runs the default chunk, and its log gives the time of each chunk.
  * `e2e capture-separate` runs `chunk=16384` (`SEPARATE_QUERY` in `xtask/src/e2e/capture.rs`) for 8 s.  So its chunk times and its start say nothing of the default chunk.
  * M2's start rule is not the only cause of the delay.  If chunk 0 read only its span, and the worker started after one step, the first stems would come about 3.4 s sooner.  The stems would stay equal bit for bit for a capture longer than `2 * border` frames.  A shorter capture would need the whole-song path again, since `Demixer::end` refuses it and `Demixer::new` does not pad it.  `whole` reads one size of span, so the worker's heap gains no new holes (M1 of `plans/completed/gpu-speed.md`).
  Test cases:
  * In an `e2e` scenario with the model and the default chunk, playback starts within 25 s of the first sound.  Then the frames that play equal the kept stems at the same positions, with no zeros inside the song.  `ReadAhead::underruns` and `ReadAhead::failed_lanes` stay 0, and `SharedParams::held_frames` does not grow.  The query of `capture-separate` cannot check this.  A capture longer than the 30 s `synth` mix needs a fake input that loops its file, which M3 checks first.
  * After "Go live", playback plays to the stop, and the same checks hold.
  * Pause leaves the capture running.  A tempo below 100 % works, and the lag grows.  The loop works on the ready part.
* Goal: the user does not hear the song twice.  The monitor of M1 (the page plays the capture to its output) is silent while the stems play.  The worklet does the capture and the monitor, and `Options::monitor` (`app/src/listen/web.rs`) already takes the node that it plays to.  M3's plan designs the rest.  Test cases:
  * While the stems play, the capture context's output is silent.
  * Capture blocks still come while it is silent.
  * M3's plan says what the user hears before the stems are ready, and a test checks it.
* Goal: the capture is the open song while it grows.  Today the earlier song stays open, and `listen::listed` hides the capture's session.  The stop opens the capture again with a full decode.  It does so through `open_finished_capture` and `open_capture` in `app/src/lib.rs`, which use `restore_stored` since M2.  M3's plan designs the change.  Test cases:
  * At its first sound, the capture is the open song, and its lanes grow.
  * The Storage menu does not list the capture until the stop, so the user cannot forget a file being written.
  * The stop does not open the song again, and the same player plays on.  The decode of the stop runs in its own worker.
* RT-1: the callback never waits and never allocates.  The ready count is an atomic in `SharedParams`.  The allocation test covers a growing song.
* Fact from M1 and M2: the app's tab can be hidden for the whole capture.  Then egui frames do not run, and timers are slow.  So the ready count goes into `SharedParams` from the separator's `onmessage`, at each `stored`, not from `poll_separator`.  `Playback`'s reader also runs on the page's main thread.  When no block is due, it waits with `setTimeout` (`pb_sleep` in `app/src/playback.rs`).  A hidden tab can slow that wait, so M3 measures the reads with the app's tab hidden, or wakes the reader at each `stored`.  A test of M3 runs with the app's tab hidden, as `e2e capture-separate` does.  ChromeDriver turns off the slow timers of a hidden tab (TD-115).  So the waker's browser test, not the e2e run, checks this.
* The UI: the original lane grows to a "live" edge; the stems grow to the "ready" edge; a hatched band shows "separating" between them.  The status line says: "Captured 2:41.  Stems ready to 2:27.  Playing 2:23, 18 s behind the music."
* At the stop, the song becomes a normal kept song, as at the end of M1 and M2.
* Acceptance: a native test of the player with a growing ready count (it waits, then plays on, with no allocation); `xtask e2e` with the model and the default chunk shows playback that starts within 25 s of the first sound and never runs out of ready frames on this Mac; UI snapshots of the listening view.

### M4: a loopback input, setup steps and polish

The user can capture any app through a loopback input device: BlackHole on macOS, VB-CABLE on Windows.

* `getUserMedia` with `echoCancellation`, `autoGainControl` and `noiseSuppression` false and `channelCount` 2.  The page checks `getSettings()`, and warns about a mono device (L and R stay equal).  The device list needs the permission first.  The page selects a device whose label names a known loopback driver.
* The stems' output: `engine::live` gets an accessor to cpal's `AudioContext`, and the page calls `setSinkId` when the browser has it.  Without `setSinkId`, a loopback input never makes the page refuse to start.  The stems of that capture do not play live: no automatic start, and no "Go live".  The status row of the growing song says why, and names no browser.  The separation still runs while the capture grows.  At the stop, the song opens with its stems, paused.  The setup steps say: set the system output to the loopback device, and set it back after the stop (maintainer, 2026-12-06).  The page plays nothing while such a capture runs.  The click pauses an earlier song, and Play stays off until the end, also with no separation (intent review of M4, round 1).  The sink applies to the output that the click of a growing song opens or reuses (`plans/completed/listen-along-m3.md`, "What M4 needs to know").
* Goal: the stems never play into the loopback input.  M4's plan designs the check.  An output that includes the loopback device also feeds it.  Some browsers may not give the output's name.  Test cases:
  * A loopback input, and an output to the same loopback device, make the page refuse to start.  On Windows, the input and output labels of one VB-CABLE device are different.
  * An output of a different loopback device does not make the page refuse.
  * Where the page cannot get the output's name, the setup steps tell the user to pick an output that is not the loopback device.
* The setup steps for macOS and for Windows, from the mocks of 2026-11-28 (the canvas "Stemyla listen-along mocks").  The page shows the steps for the platform first, from `navigator.userAgentData` or `navigator.platform`.  This picks text only; it gates no feature.
* Goal: the kept song has no exact zeros at its end.  M4's plan designs how.  Facts: `Capture` writes each zero at once today, so M2 and M3 never wait in a quiet part.  The decode reads the smaller of the header's data size and the file's bytes (`engine/src/decode.rs`), so a final header with fewer frames may be enough.  The end of a capture (`Feed::end`) must give the untrimmed frames.  An end with fewer frames than the last `capture_grow` cancels the separation, and the worker removes its stems.  So M4 cuts the stems after `done`, for example with WAV headers of the trimmed length.  Test cases:
  * A capture with 5 s of zeros at its end is kept 5 s shorter.  With the model ready, the same player then stops at the trimmed end.  So M4 lowers `ready` to the trimmed frames.  Today `Link::stored` and `Link::done` set `ready` from the worker's frames, also after the stop.  So M4 keeps the trimmed limit through each later `stored` and `done`.  The test has two orders: the stop's egui frame before `done`, and `done` before the stop's egui frame.  M4 also cuts the `decoded` frames of `mix.f32` (`plans/completed/listen-along-m3.md`, "What M4 needs to know").
  * A lost last block still fails `write-end` (`writer/src/web.rs`).
  * The stems of the kept song have the length of the trimmed song.  They are the untrimmed separation, cut to that length, as M2 says.  M2's scenario stops before the source goes silent, so it still passes.
* The loopback route posts the capture's separation in its click's frame, through `begin_capture_separation`, as the tab route does.  Test case: with the model ready, a capture from the loopback input is the open song from the click.  Its stems play while it grows, and the same player plays on after the stop.
* The status line of a growing song names its source.  Today `listen::GROWING_STATUS` says "the captured tab".  Test case: a growing song from the loopback input shows a text that does not name a tab.
* Goal: the start, its estimate and the guard of "Go live" hold in a browser with slower chunks.  The estimate uses a fixed chunk time today (`listen::CHUNK_SECS`).  M4's plan designs how, from the code, not from this text.  Facts: the worker sends a `progress` with `done` 0 and `secs` 0 before chunk 0.  Its `secs` counts from the click, not from a chunk.  The page keeps only the last `progress`, for the next egui frame (`app/src/separator.rs`).  Test cases:
  * The chunks take 5.4 s.  From the `progress` after chunk 0, the estimate is within 2 s of the start, also in a hidden tab.  This fails first against today's `CHUNK_SECS`.
  * The chunks take 5.4 s, and chunk 2 takes 6.2 s.  `held_frames` stays 0 to the stop, also after "Go live".  Or the status line names each hold.  M4's plan picks one, and the test fails first against today's start rule.
* With a loopback input, the monitor stays off, or plays only to an output that is not the loopback device.  The monitor plays in the capture's own audio context, so that context also calls `setSinkId`.  M3 turns the monitor on at a failure of the stems (`Link::fail` in `app/src/listen/growing.rs`).  Test case: after a failure of the stems of a loopback capture, the monitor's gain stays 0, or its output is not the loopback device.  The test fails first against M3's `fail`.
* The text for a tab with no sound also covers a browser whose picker cannot share a tab's sound.  It names no browser.
* The page offers "A browser tab" only where a probe says that the browser can share a tab's sound: `getDisplayMedia` and the supported constraint `suppressLocalAudioPlayback`.  No check of the browser's name (decision 6; maintainer, 2026-12-06).
* Acceptance: `xtask e2e` with Chrome's fake input device and a `synth` WAV; a browser test of the sink choice and the refusal; UI snapshots of the setup steps.

### M5: rename a kept song

A capture gets a name from its route and its time, such as "Input capture 2026-12-06 16-51".  The user cannot change it, so a list of kept songs says little.  M5 lets the user rename a kept song (maintainer, 2026-12-06).

* Goal: the user can rename each kept song.  The new name is the song's `meta` name in browser storage.  M5's plan designs the controls.  Test cases:
  * A rename in the Storage list stays after a reload.
  * A rename of the open song shows in the Storage list's entry for it, and in the names of the files that "Save" gives after it.  Status lines from before the rename keep the name of their click.
  * An empty name, or a name of only spaces, is refused, and the old name stays.
  * A rename while the song separates keeps the stems and the separation.  The end status of that separation names the new name, or names no song.
  * A rename in a second tab of the same browser shows in the first tab's Storage list when the user opens that list again.
  * A rename between the stop and `done` stays through `keep_growing_stems` and the end's open, and the end's `song_name` is the new name.
  * The click of a capture sets `song_name` to the capture's name, or clears it.  After a failed end's open, "Save" never gives the earlier song's name.
* A growing capture gets no rename control.  The rename comes after the stop (orchestrator, intent review of M4, round 1).
* After the stop of a capture, the status line offers to name it.  The name from the route and the time stays the default.
* Facts for M5's plan (intent review of M4, round 1):
  * The page shows no title of the open song.  The status line is the heading (`app/src/lib.rs`, the central panel).  The name is `StemApp::song_name`, which is the base of the "Save" file names, and the `meta` name, which only the Storage list shows.
  * A growing capture keeps the earlier song's `song_name` until the end's open sets it from `meta`.  After a failed end's open, it keeps that name, and Save is on (a gap from M3).  (Fixed in M5, Step 3: the click sets `song_name` to the capture's name.)
  * `listen::listed` hides the capture from Storage only until its writes end.  From then to the end's open, the capture is listed in Storage and is still the growing song.  At `done`, `keep_growing_stems` rewrites `meta`, and the end's open reads the name from it.
  * A separation keeps the name of its click (`SeparationJob::capture(name)`, and `SeparationJob` for a song).  (Changed in M5, Step 2: a rename of its song changes the job's name, and the end texts take the name through `StemApp::job_name`.)
  * `lock_meta` (`app/src/store.rs`) holds a lock for this page only (`META_HELD` is `thread_local`).  A rename in a second tab can race a read-modify-write of `meta` in the first tab (`keep_growing_stems`, `keep_decoded`).  TD-112 is a near case.
  * `refresh_storage` fills the Storage list only after this page's own events, not when the menu opens.  (Changed in M5, Step 4: `StemApp::storage_shown` refreshes the list when the menu opens.)
  * The `file` line of a capture's `meta` keeps `<name>.wav`.  M5's plan decides whether a rename changes it.  `Meta::to_text` escapes tabs already.  (Decided in M5: a rename keeps the `file` line, since the lanes take their names from it.)
* Acceptance: browser tests of the rename and its refusal; UI snapshots of the controls.

## Validation and acceptance

* `cargo run -p xtask -- check --tier push` passes at the end of each milestone.
* `xtask web-test` and `xtask e2e capture` pass in Chrome on this Mac.  The GPU scenarios of M2 and M3 pass with the local model file.
* `xtask e2e capture-input` passes in Chrome on this Mac and in CI.
* By hand, once, in the PR: a tab of a web music player in Chrome, listen-along from the start to "Stop listening", with the drums muted.  (2026-12-07: the maintainer ran a tab capture in Chrome from "Listen…" to "Stop listening".)
* By hand, once, in the PR: Chrome with BlackHole 2ch as the input, from the start to the stop, with live stems on the headphones.  The page refuses the output "Default - BlackHole 2ch".  (Done by the maintainer on 2026-12-07.)
* By hand, once, in the PR: Safari with BlackHole 2ch as the input, from the start to the kept and separated song (done by the maintainer on 2026-12-06).
* By hand, once, in the PR: VB-CABLE on Windows.  (Not done: the maintainer has no Windows machine, TD-118.)
* By hand, once, in the PR: rename a kept song in Chrome and in Safari, then reload.  The Storage list and "Save" give the new name.  (Done by the maintainer on 2026-12-07, with reloads.)
* By hand, once, in the PR: on a phone, rename a kept song.  Typing replaces the old name, and the Storage list shows each button.  (2026-12-07, iPhone: the keyboard shows only after a second tap on the field, TD-124.)
* Each hand check that no person did goes under "Not verified".

## Idempotence and recovery

Each milestone is commits on one branch.  A milestone can stop after any commit, and the next session reads Progress.  A capture in progress when the tab closes keeps its written blocks.  M1 starts each capture file with a streaming header, whose sizes mean "unknown".  The open path decodes such a file as it is, so a capture that stops with no final header opens (Decision log of `plans/completed/listen-along-m1.md`).

### How the work runs

#### Mode

Orchestrated mode (decision 0023), with the `orchestrate` skill: a plan of 5 milestones after M0, with decision points in more than one.  The maintainer added M5 on 2026-12-06.  One team leader for each milestone.  The maintainer chose the mode on 2026-11-28.

#### Branch and PR

The branch is `listen-along/capture-2026-11-28`, from `main` at `b2a7718`.  The maintainer allowed a push of the branch and a draft PR into `main` on 2026-11-28.  The orchestrator pushes between milestones and review rounds, as the skill says.  It never pushes `main` or `gh-pages`, and never merges (GIT-1).

#### Maintainer steps

None before the start.  The weights are in `third_party/models/`, which git ignores (ASSET-1).  The chromedriver of Chrome 158 is outside the repo; the kick-off prompt names it.  The hand check of a real tab (Validation) is after the PR.

#### Preflight

The skill's preflight, and:

* `caffeinate -dimsu` runs for the length of the run.
* `cargo run -p xtask -- setup --check` passes.
* The weights file and the chromedriver of the kick-off prompt exist, and the chromedriver's major version is Chrome's.
* Browser runs: one browser run at a time, across all agents (TD-105).  Run each browser test through `xtask web-test` with a filter (TD-104).  No agent quits Safari or deletes its swap files (TD-103).

#### Decision points

See "Decisions for the maintainer".

#### Review rule

Decision 0024, through the `review-rounds` skill.  M0 has no review rounds.

#### Kick-off prompt

```text
/orchestrate docs/plans/completed/listen-along.md.  Weights: third_party/models/bs_roformer_sw.f16.safetensors.  CHROMEDRIVER: $CHROMEDRIVER, the driver of Chrome for Testing 158 (mac-arm64).
```

#### Extra stop conditions

None beyond the skill's.  The orchestrator decides these cases, records them in the Decision log, and goes on:

* No Chrome flag gives tab audio under WebDriver: M1 uses the fake input device, adds a TD entry, and lists the hand check in the PR.
* The worker cannot read a file that grows (M2): the page posts the blocks to the worker too.

### Decisions for the maintainer

1. The first route.  Options: a browser tab; a loopback input device.  Recommendation: the tab, if M0 finds sound.  Answer (2026-11-28): the tab first; M0 found sound.
2. Keep the capture?  Options: keep it as a song with a rights notice; keep it for the session only; keep only the stems.  Recommendation: keep it, with the notice, because loop and tempo need it.  Answer (2026-11-28): keep it, with the notice.
3. The delay of about 17 s.  Recommendation: accept it; a shorter window is research with a quality cost.  Answer (2026-11-28): accepted.  Since then: about 21 s at the start, and about 19 s after "Go live" (Decision log, intent review of M2, round 1, and the measure of M3).
4. A native app with Core Audio taps.  Answer (2026-11-28): no native app.
5. The mode.  Answer (2026-11-28): orchestrated.
6. Which browsers.  Options: Chrome and Edge only; the input route in other browsers too.  Answer (2026-11-28): find what each browser can do by probes, never by the browser's name.
7. The loopback input in this plan?  Recommendation: yes, as the last milestone.  Answer (2026-11-28): yes, last.
8. May the run push the branch and keep a draft PR into `main`?  Recommendation: yes, as in earlier plans.  Answer (2026-11-28): yes, the branch and a draft PR into `main`.
9. Keep `app/src/listen/holding.rs`, the compare of the demo test?  It is a module that M1 added to make a test pass, and CLAUDE.md ("Proportion") asks for the maintainer's choice first.  Option 1: keep it.  Its rule held from round 9 to round 13, and CI passed in Chrome and Safari.  Option 2: use a smaller check.  The longest run of equal frames at one shift covers most of the source, and the length holds.  This check lets more of a broken capture pass.  Option 3: keep it until a browser breaks it again, then use the smaller check.  Recommendation and default: option 1, with TD-111.  Answer (2026-12-07): option 1, keep it.
10. A browser with no `setSinkId` and a loopback input.  Answer (2026-12-06): never refuse; the stems play only after the stop (M4).
11. Rename a kept song.  Answer (2026-12-06): yes, as M5 after M4.

## Progress

* [x] 2026-11-28: M0: the probe's findings; the maintainer's decisions 1 to 8; the plan written.
* [x] 2026-11-29: M1: capture a tab, keep the capture as a song (decision 0035), then separate it.  16 review rounds: 1 to 13 on M1, and 14 to 16 on its close-out.  126 agents, 7,255,134 tokens, 205.9 wall minutes in the rounds, 0 interventions in the rounds.  The late rounds of M1 (4 to 12) fixed 31 confirmed findings.  Most of them were in the check of the end of the source in the demo test.  From round 7, that check compares bit for bit up to the last 2,205 frames and checks only the length after them.  New debt: TD-109, TD-110 and TD-111.  TD-109: no automated run of the real tab route on macOS.  TD-110: a SIGSEGV at times in `roformer-gpu --lib` on CI.  TD-111: `holding`, the module of the demo test.  TD-96 and TD-39 have new lines.  CI run 46165210082 passed every job, Safari included.  Review log: `reviews/listen-along-capture-2026-11-28-m1.md`.
* [x] 2026-11-29: M2: separate while the capture continues.  With the model ready at the click of "A browser tab", a capture separates while it grows, the worker writes its stems into the capture's own session, and the capture opens with them after the stop.  The stems equal those of the stopped capture file: the native tests of the growing demixer bit for bit, and `e2e capture-separate` the same SHA-256s in each run on this Mac.  8 review rounds: 1 to 5 on M2, and 6 to 8 after its intent review.  54 agents, 3,523,647 tokens, 85.3 wall minutes in the rounds, 0 interventions in the rounds.  The late rounds (4 to 8) fixed 4 confirmed findings (4-1, 6-1, 6-2 and 7-1) and reported 16 as not fixed.  Rounds 6 and 7 steadied two Safari tests that a held-back clock failed on CI (TD-96).  CI run 46222767996 on 0148efc passed every job, Safari included; a skip in Safari also shows as a pass (TD-96).  New debt: TD-112 (a forget in another tab fails while a capture separates) and TD-113 (a capture longer than 10 minutes can fill browser storage); TD-39 lists `capture-separate`, and KNOWN_MISSED has its `stems_kept` mutant.  Review log: `reviews/listen-along-capture-2026-11-28-m2.md`.
* [x] 2026-12-05: M3: play the stems while the song grows.  The capture is the open song from its first sound, and its stems play by themselves when the first chunk is stored.  "Go live" brings them close to the live edge, and the stop keeps the same player.  `e2e capture-play` on this Mac measured a start 21.0 s after the first sound and a lag of 18.8 s after "Go live".  Underruns, held frames and failed lanes were 0, and all 742 block reads equal the kept files.  4 review rounds: 38 agents, 3,050,564 tokens, 147.3 wall minutes in the rounds, 0 interventions in the rounds.  Rounds 1 to 3 fixed every confirmed finding (23299e3, e7d9986, 04376a5), with the plan's delay in 6932102, fe42b7f and d4e6f40.  The late round 4 fixed nothing and reported 6 doc nits as not fixed.  New debt: TD-114 (the "Go live" guard is measured on one Mac), TD-115 (the e2e flags hide the user activation and the timers of a hidden tab) and TD-116 (no automated run of a growing song in Safari).  Review log: `reviews/listen-along-capture-2026-11-28-m3.md`.
* [x] 2026-12-06: M4: a loopback input, setup steps and polish.  "Listen…" offers "An input device" where the browser has `getUserMedia`, with setup steps for BlackHole on macOS and VB-CABLE on Windows.  With `setSinkId`, the stems play on a chosen concrete output, and an output on the same loopback device refuses.  With no `setSinkId`, the page never refuses, and the stems play after the capture ends (the maintainer's decision).  The kept song has no exact zeros at its end, up to the open's size bound (TD-120).  The start waits from the time of chunk 0, so chunks of 5.4 s and one of 6.2 s hold no frame.  The tab route shows only where the probe says the browser shares a tab's sound, so Safari offers only the input route, with its audio session at "play-and-record".  `e2e capture-input` runs in CI's Chrome job.  The maintainer ran the input route in Safari with BlackHole 2ch by hand, from the start to the kept and separated song.  13 review rounds: 85 agents, 4,606,130 tokens, 100.4 wall minutes, 7 interventions (the maintainer's hand checks, in rounds 1 and 3).  Rounds 1 to 3 fixed each confirmed and pre-existing finding (22bf9a6, 5a52632, f6c08d4).  The late rounds 4 to 6 fixed a blocker and 3 should-fix findings (c568361), sent one gap to TD-122 (0c79c79), and reported 7 nits as not fixed.  Rounds 7 to 13 followed the intent review.  Its round 1 added a Play gate for an input capture with no `setSinkId` (8ca992e), and rounds 7 to 9 fixed it (037b337, 55cbcea, 0d22d8d).  Its rounds 2 and 3 added lines to TD-117 (605b1bc, 83e9312), and round 12 corrected one (089cb3d).  Rounds 7 to 13 reported 17 findings as not fixed, and 83e9312 later fixed one of them (11-1).  New debt: TD-117 (the sink applies only to the output of the click), TD-118 (no automated run meets a real loopback driver), TD-119 (an output that includes the loopback device passes the check), TD-120 (a very long silence stays), TD-121 (a fall back of the audio session during a capture) and TD-122 (no test reaches the call of the Play gate in `transport`).  TD-39 names `stop_after_8_s`, with a `KNOWN_MISSED` entry.  Review log: `reviews/listen-along-capture-2026-11-28-m4.md`.
* [x] 2026-12-07: M5: rename a kept song.  The Storage list offers "Rename…" for each kept song, and the status row offers "Name it…" after the stop of a capture.  The new name is the `name` line of `meta`, so the list, a reload and the file names of "Save" use it; the `file` line stays, since the lanes take their names from it.  An empty name is refused.  A rename during a separation, or between the stop of a capture and `done`, keeps the stems and gives the end text the new name.  The click of a capture names the open song, and a capture that keeps nothing gives back the earlier name.  The Storage list reads the sessions again each time it opens, so a rename in another tab shows.  12 review rounds: 51 agents, 3,053,391 tokens, 88.5 wall minutes, 0 interventions.  Rounds 1 and 2 fixed each confirmed finding and each agreed nit (cd39949, a6d311f), with the parent plan's notes in 5dec42d and 4c490ff; round 3 found nothing.  The intent review's round 1 asked that the rename field select the old name when it opens (1125650).  Rounds 4 and 5 reviewed it.  Round 4 fixed one significant should-fix, a dialog opened from the keyboard (4-1, f72577f).  Rounds 4 and 5 reported 4 nits as not fixed (4-2, 4-3, 4-4, 5-1).  The intent review's round 2 asked that each Storage entry fit a phone's screen (9a58112, which also moves the Open click of `e2e capture`).  Rounds 6 and 7 reviewed it.  Round 6 fixed a test that did not check the name's width (6-1, VERIFY-1, 1205f30), and reported 2 nits as not fixed (6-2, 6-3).  Round 7 found nothing.  The intent review's round 3 asked that the Storage list scroll, with a space between entries (3559efb).  Rounds 8 and 9 reviewed it.  Round 8 fixed a test that did not check the list's height limit (8-1, VERIFY-1, 0f9cd8d), and reported 1 nit as not fixed (8-2).  Round 9 reported 1 nit as not fixed (9-1).  After the close-out, an outside review of the PR found three bugs of M1 to M3, fixed in 013ad6c: a block written in part cancels the separation, a capture under one block starts by itself, and a capture refuses any `session`.  Rounds 10 to 12 reviewed them.  Round 10 fixed the docs of the cancel and two missing tests (8a681b1), and round 11 one more test (9ad81ae).  They reported 6 nits as not fixed.  Round 12 found nothing.  New debt: TD-123 (a rename in another tab can race a write of `meta` in this tab).  Review log: `reviews/listen-along-capture-2026-11-28-m5.md`.

## Surprises and discoveries

* 2026-11-28: the session runs on Claude Opus 5.5 (the system prompt; `~/.claude/settings.json` has `"model": "opus"`).  `~/.claude/settings.json` has `effortLevel` `xhigh` and `modelSettings.effortLevel` `high`; it does not show which one this session uses.
* 2026-11-28: Chrome on this Mac is 158, and the chromedriver of 157 refuses it.  The orchestrator installed the chromedriver of Chrome for Testing 158.0.8127.88 (mac-arm64) outside the repo, as `README.md` says.

## Decision log

* 2026-11-28, maintainer: the answers in "Decisions for the maintainer".
* 2026-11-28, agent: M0 has no review rounds, since it only records a measurement.  The maintainer said on 2026-10-25 that a step that only measures can skip them.
* 2026-11-28, agent: M1 keeps the capture as a float WAV source and reuses the open path, the simplest form that keeps samples above 1.0.
* 2026-11-29, agent (intent review of M1, round 1): M3 stops the monitor of M1 when the stems play, and M4 keeps it off the loopback device.  Reason: the Purpose says that the user does not hear the original, and the monitor was only in the M1 plan.
* 2026-11-29, agent (intent review of M1, round 1): M2 and M4 name the form of the capture file and the zero trim, so that no later team must find them again.
* 2026-11-29, agent (intent review of M1, round 1): `holding` stays, with TD-111 and decision 9 for the maintainer.  Reason: it passed CI in each browser, and its replacement is weaker.
* 2026-11-29, agent (intent review of M1, round 2): M3 mutes the monitor with a gain node, and makes the capture the open song with no second open at the stop.  M2 writes the stems into the capture's session, and compares against the stopped capture file.  The zero trim happens at the stop, so a quiet part never stalls M2 or M3.  Reason: each line of round 1 left M2 to M4 a step that the code does not allow, or a test that cannot pass.
* 2026-11-29, agent (intent review of M1, round 3): the hand-over lines of M2, M3 and M4 are now goals with test cases, and each milestone's plan designs the rest.  Reason: each round found a new case in the same lines (the orchestrate skill, "The intent review").
* 2026-11-29, agent (intent review of M1, round 4): M2's equality holds for a capture with no zeros at its end.  After M4's trim, the stems are cut to the trimmed length.  Reason: the growing separation has already used the zeros as input, so a trimmed song separated whole differs at its end.
* 2026-11-29, agent (intent review of M2, round 1): M3's text gives the measured start delay (about 21 s) and the steady lag (about 18 s), and its scenario asserts a start within 25 s.  Reason: chunk 0 reads a whole chunk, so an earlier start rule gains nothing while `whole` widens chunk 0's read.
* 2026-11-29, agent (intent review of M2, round 1): M3 adds the chunk time to `progress` or uses a fixed margin, and flushes or measures the `.part` files first.  Reason: the page gets no chunk time today, and `StemWriter` flushes only at the end.
* 2026-11-29, agent (intent review of M2, round 1): M3 sets the ready count from the separator's `onmessage` and tests with the app's tab hidden.  M4 ends a capture with its untrimmed frames, and posts the loopback separation in the click's frame.  Reason: each is a fact of M2 that the later sections did not state.
* 2026-11-29, agent (intent review of M2, round 2): M3's start and margin line is now a goal with test cases, and M3's plan designs the rest.  Reason: rounds 1 and 2 each found a new case in it (the orchestrate skill, "The intent review").
* 2026-11-29, agent (intent review of M2, round 2): the green CI run of the two Safari fixes is named in M2's Progress line here, not in M2's completed plan.  Reason: that plan's "Not achieved" already names the failed run and the fixes, and a pass in Safari can come from a skip (TD-96).
* 2026-11-29, agent (intent review of M2, round 3): M3's start test runs the default chunk and checks underruns and held frames, since the player never waits in play.  Reason: `capture-separate` runs a small chunk, and a missing block plays as silence.
* 2026-11-29, agent (intent review of M2, round 4): M3's start test compares the played frames with the kept stems.  Reason: no counter checks the sound itself.  A read past the ready edge fails the lane for good (intent review of M2, round 5).
* 2026-11-29, agent (M3's plan review): the test case "The stop does not decode the song again while playback runs" becomes "The stop does not open the song again, and the same player plays on".  Reason: a stop with no decode only moves the decode.  The next open decodes the whole capture, and "Separate 6 stems" first writes `mix.f32` while the song plays (`write_mix_first`).  The original lane has no overview until then (`plans/completed/listen-along-m3.md`, "The end").
* 2026-12-05, agent (M3, Step 7): the delay is about 20 s at the start, not 21 s, and about 18 s after "Go live".  Reason: `e2e capture-play` measured 19.9 s to 20.0 s, and 18.4 s to 18.5 s, in 3 runs on this Mac.
* 2026-12-05, agent (M3, review round 1): the delay is about 21 s at the start, and about 18.5 s after "Go live".  Reason: the page now times the first sound from the arrival of its block, and counts each frame that the capture accepted.  `e2e capture-play` measured 21.0 s and 18.5 s.
* 2026-12-05, agent (M3, review round 2): the delay is about 19 s after "Go live", not 18.5 s.  Reason: the lag now counts from the first sound, as the start does.  `e2e capture-play` measured 21.0 s and 18.8 s.
* 2026-12-05, agent (M3, review round 3): "The delay" says that the ready edge lags the live edge by at most about 18 s, and that "Go live" brings the lag to about 19 s.  Reason: the bound is of the live edge, and the lag counts from the first sound.  `e2e capture-play` measured 18.8 s.
* 2026-12-05, agent (intent review of M3, round 1): M4's trim and loopback test cases keep the same player, and M4 lowers `ready` and cuts `mix.f32` at a trim.  Reason: after M3 the stop of a growing song opens nothing.
* 2026-12-05, agent (intent review of M3, round 1): the delay figures name Chrome on this Mac, and M4 gets a goal for slower chunks.  Reason: Safari's chunk of 5.40 s gives a start of about 25 s, and the estimate uses a fixed 3.43 s.
* 2026-12-05, agent (intent review of M3, round 1): M4 gets a test case for the status line of a growing song.  Reason: `listen::GROWING_STATUS` names a tab, which is false for a loopback input.
* 2026-12-05, agent (intent review of M3, round 2): the Safari delay uses the lower quartile of 5.40 s, and the start comes after more than 25 s.  Reason: 75 % of the chunks take longer, and many take over 5.7 s.
* 2026-12-05, agent (intent review of M3, round 2): M4's goal for slower chunks gets two test cases that can fail first.  A hold may stay if the status line names it.  Reason: chunks of 5.4 s never hold today, and the page has no chunk time before the first `progress`.
* 2026-12-05, agent (intent review of M3, round 2): M4 gets a test case for the monitor after a failure of the stems.  Reason: M3 turns the monitor on at a failure, which can feed the loopback input.
* 2026-12-05, agent (intent review of M3, round 3): the facts of the goal for slower chunks are corrected, and M4's plan designs from the code.  Reason: rounds 1 to 3 each found a new case in this bullet.
* 2026-12-05, agent (intent review of M3, round 3): the trimmed limit stays through each later `stored` and `done`.  Reason: `Link::stored` and `Link::done` set `ready` again after the stop.
* 2026-12-05, agent (intent review of M3, round 3): the refusal of a loopback output gets a fallback in the setup steps and a test case.  Reason: a browser may not give the output's name.
* 2026-12-05, agent (intent review of M3, round 4): the trim test has two orders of the stop and `done`, and the refusal test uses the same device as input and output.  Reason: one order misses the risk, and a label check alone refuses too much.
* 2026-12-05, agent (intent review of M3, round 5): the refusal of a loopback output is now a goal with three test cases, and M4's plan designs the check.  Reason: rounds 3 to 5 each found a new case in it.
* 2026-12-05, agent (intent review of M3, round 6): the first refusal test case says "the same loopback device", not "the same label".  Reason: one VB-CABLE device has different input and output labels.

* 2026-12-06, maintainer (hand check of M4): in a browser with no `setSinkId`, a loopback input never refuses.  The stems of that capture play only after the stop.  Reason: the usual setup there puts the system output on the loopback device, and the system output can change during a capture.
* 2026-12-06, maintainer (hand check of M4): the tab route shows only where a probe finds tab sound; Safari offered a route that can only fail.  Reason: decision 6.
* 2026-12-06, maintainer: M5, the rename of a kept song, joins this plan.  Reason: a capture's name from its route and time says little.  The orchestrator put it after M4, so that M5 gets its own review rounds.
* 2026-12-06, agent: the maintainer's Safari run with BlackHole 2ch opened the input after the audio-session fix of M4, and the capture opened as a kept song.

* 2026-12-06, agent (intent review of M4, round 1): "The delay" states the start rule of M4, and Validation lists the hand checks of the input route.  Reason: the old text described Safari's live start and holds, which M4 removed.
* 2026-12-06, agent (intent review of M4, round 1): M5 gets the facts of the code that its test cases meet, and a growing capture gets no rename control.  Reason: the page has no title of the open song, a growing capture has no name in the app, and the `meta` lock holds for one page only.

* 2026-12-06, agent (intent review of M4, round 1): with no `setSinkId`, the page plays nothing during an input capture, with or without a separation (8ca992e).  Reason: decision 10 keeps sound out of the capture, and Play of an earlier song would also feed it.
* 2026-12-06, agent (intent review of M4, round 2): "The delay" ties the stems after the stop to an input capture with no `setSinkId`, and M5's test case names the places that show the name.  Reason: `live_stems` is false only for an input capture with no `setSinkId`, and the page has no title of the open song.

* 2026-12-06, agent (intent review of M4, round 3): M5 gets the window from the stop to the end's open, and the old `song_name` of a growing capture, as facts and test cases.  Reason: a rename in that window races `keep_growing_stems`, and Save after a failed end's open uses the earlier song's name.
* 2026-12-07, agent (intent review of M5, round 1): Validation lists the hand check of a rename, and the rename field selects the whole default name when it opens.  Reason: the PR's "Not verified" list comes from Validation, and "Name it…" exists because a person replaces the default name.
* 2026-12-07, agent (intent review of M5, round 2): each Storage entry puts its buttons on a line under the name, and Validation adds a rename on a phone.  Reason: on a phone the row was wider than the screen, and a tap can clear the selection of the old name.
* 2026-12-07, agent (intent review of M5, round 3): the entries of the Storage menu scroll, and a small space separates two entries.  Reason: two-line entries halve the number that fit, and the menu clipped the entries below the screen.
* 2026-12-07, maintainer: accepts the default of each review comment on the PR, among them decision 9 (keep `holding`), the delay, the bound of `e2e save` and the layout of the Storage list.

## Outcomes and retrospective

* 2026-12-07: M0 to M5 are done.  "Listen…" captures a browser tab where the browser shares a tab's sound, or any app through a loopback input.  The page keeps the capture as a song and separates it while it grows.
* The stems play while the capture grows.  In Chrome on this Mac, `e2e capture-play` measured a start 21.0 s after the first sound, and a lag of 18.8 s after "Go live".
* After the stop, the capture is a normal kept song, with loop, tempo and saves.  M5 lets a person rename it, from the Storage list or from "Name it…" after the stop.
* The review rounds of M1 to M5: 53 rounds, 354 agents, 21,488,866 tokens, 627.4 wall minutes and 7 interventions.  The 7 interventions were the maintainer's hand checks of M4.
* Done by hand on 2026-12-07, by the maintainer: a tab capture in Chrome, Chrome with BlackHole as the input, and a rename in Chrome and Safari with reloads.
* Not done: VB-CABLE on Windows (TD-118).  On an iPhone, the rename field needs a second tap before the keyboard shows (TD-124).
* Decision 9: the maintainer kept `holding` (TD-111) on 2026-12-07.
* Open debt from this plan: TD-109 to TD-123.  TD-110 (a SIGSEGV on lavapipe in CI) has a probe: the GPU tests run one at a time.
* What went well: each intent review found a gap that the code review rounds did not look for.  Examples are the Play gate with no `setSinkId` (M4) and the phone width of the Storage list (M5).
* What went well: a browser test that stubs a browser feature (for example `setSinkId`) runs the same path in Chrome and in Safari.
* To do differently: run each new browser test in Safari before the first push.  In M4, CI's Safari found tests that assumed `setSinkId`, and a slow clock.
* To do differently: test the layout of a new control at a phone's width from the start.  The intent review of M5 found two phone gaps late, after the code review rounds ended.
* To do differently: read the PR's outside review comments after each push.  Three comments of 2026-12-05 named real bugs, and the work found them only at the close-out.
* To do differently: watch CI job by job and act on the first failed job.  The orchestrator first waited for whole runs, so failures came later than they could.

# Listen-along, M1: capture a tab, keep it as a song, then separate

## Purpose

This is the milestone plan for M1 of `plans/active/listen-along.md`.  The parent's M1 section stays the criteria.  After M1, the user presses "Listen…", picks a browser tab, and plays a song in it.  The page captures the tab's sound until the user presses "Stop listening", or until the tab's sharing stops.  The capture becomes a kept song, which opens as a dropped file does.  The user then presses "Separate 6 stems" as today.

M1 adds no separation while the capture runs (M2), and no playback of stems behind the music (M3).

Readers: the implementer, the review agents of M1's rounds, the orchestrator, and the team leaders of M2 to M4.

## Context and orientation

The state at the start, on 2026-11-28, at commit `7fcf3e1` on branch `listen-along/capture-2026-11-28`.  The review base of M1 is `7fcf3e1`.  The parent's "Context and orientation" describes the open path, the separation, the demixer and playback.  This section adds only what M1 needs.

### The decisions that M1 follows

All are in the parent's "Decisions for the maintainer" and Decision log.

* The tab route first.  Keep the capture as a song, with a rights notice (decision 2).
* Find what a browser can do by feature detection and by checks of the stream, never by the user agent (decision 6).
* M1 keeps the capture as a 32-bit float WAV source in the session's `src/`, and reuses the open path (agent decision of the parent).
* The UI text never names a music app or a streaming source.  Plans, docs, commit messages and the PR say "streaming source" and name no service.
* The source dialog of the maintainer's mocks has "A browser tab" and "An input device".  M1 shows only "A browser tab".  The input device is M4.

### The facts of M0

`docs/references/browser-quirks.md`, "Chrome captures a tab's audio, and mutes the tab; Safari gives no tab audio":

* Chrome 158 gives a stereo audio track at 44,100 Hz, with `suppressLocalAudioPlayback` true.  The captured tab goes quiet.
* Peaks reach +1.5 dBFS.  Before the song starts, the track gives exact zeros.
* Safari 27.2 has `getDisplayMedia`, but gives no tab audio (WebKit bug 186294).

### The code that M1 uses

* `engine::wav` (`engine/src/wav.rs`): `header(frames, rate)` writes a 44-byte header of 16-bit PCM.  M1 adds a float header next to it.
* `engine::decode` (`engine/src/decode.rs`): Symphonia 0.6.1 with the `wav` and `pcm` features.  `head_length` gives `HeadLength::UnstatedPcm` for a streaming WAV, whose RIFF and data sizes are `u32::MAX`.  The tests `a_song_at_the_limit_opens` and `a_wav_past_the_limit_is_refused` show that such a WAV decodes.  `MAX_DECODED_BYTES` is 1 GiB of `f32` over two channels (decision 0013): 134,217,728 frames, 50.7 minutes at 44.1 kHz.
* `store::save_sources` (`app/src/store.rs`) writes each file of a drop to `sessions/<id>/src/<i>.<ext>`, then writes `meta`.  `store::list` lists only a session that has `meta`.
* The write worker (`writer/`, `stem_protocol::write`): `write-block` writes `bytes` at byte `at`.  With `at` 0, the worker first cuts the file to 0 bytes.  `write-end` with a size checks that the file holds that size.  `store::save_open`, `save_put` and `save_close` use these for a save file, and count in `WRITES`, which `store::close` (the reset) waits for.
* `open_chosen_now` and `open_saved` (`app/src/lib.rs`): the open path after the save.  `open_saved` takes the chosen `File`s only for the fallback that decodes on the page.  `next_token` and `Inbox::put_song` let the newest open win.
* `reset::dialog` (`app/src/reset.rs`) is a dialog that compiles natively, so `app/tests/reset.rs` tests it with `egui_kittest`.  The web glue calls it from `reset_dialog`.  M1's dialog and status use the same form.
* `app/tests/ui.rs` makes the snapshot PNGs in `app/tests/snapshots/`, natively.
* `xtask web-test` runs the `app` browser tests of `--lib`, `--test web`, `--test web_close` and `--test web_output`, with the `fake-writer` feature, in headless Chrome with `--autoplay-policy=no-user-gesture-required`.
* `xtask e2e` (`xtask/src/e2e.rs`) clicks the egui canvas at fixed positions of the top bar (`Opts::play_x`, `tempo_x`, `download_x`, `separate_x`), and at fixed lane positions.  `start_server` can inject helper scripts from `xtask/e2e/` into the page.  CI's `browser-tests` job runs `web-test` and the scenarios that need no model.

### Terms

* Capture: the samples that the page takes from a `MediaStream`, from its first sample that is not zero to the stop.
* Capture file: `sessions/<id>/src/0.wav`, the capture as a 32-bit float stereo WAV.
* Streaming header: a WAV header whose RIFF size and data size are `u32::MAX`, which means "unknown".
* Final header: a header whose sizes give the capture's frames.
* Monitor: the capture played to the page's output while the page listens.
* Silence: exact zeros in both channels.  `-0.0` is a zero.

### The design, simplest first

* The capture context: an `AudioContext` at 44,100 Hz.  A `MediaStreamAudioSourceNode` of the stream feeds an `AudioWorkletNode` with `channelCount` 2 and `channelCountMode` `"explicit"`, so Web Audio up-mixes a mono track to two equal channels.  The worklet's output goes to the context's destination, so the graph pulls it, and the user hears the monitor.  With `suppressLocalAudioPlayback`, the tab is quiet, so without the monitor the user hears nothing.  M3 turns the monitor off when the stems play.
* The worklet: its module is a JavaScript string in Rust, loaded through a Blob URL, as the other `inline_js` code is (BUILD-1).  It copies its input to its output, for the monitor.  It copies each render quantum into an interleaved `Float32Array` of `BLOCK_FRAMES` frames, about 1 s.  It posts each full block through its port, transferred (MEM-2).  On a "flush" message, it posts the part block, then a message that says it is empty.
* The page, for each block: the worklet port's `onmessage` handler runs the block loop, not egui's frames.  After the pick, Chrome shows the captured tab, and a hidden tab gets no animation frames and slow timers.  The capture core (`app/src/listen.rs`, below) drops the frames before the first sound, counts the frames, and gives the bytes to write.  The page writes them through the write worker as one whole `Uint8Array` (MEM-5).
* The writes in flight: the write worker has one queue for all requests (`writer/src/web.rs`, `app/src/writer/client.rs`), so a capture block can wait behind a source save of 8 MiB slices.  The page has at most one capture write in flight.  It gives each block its offset only when it posts it, after the reply of the block before, so a failure leaves no hole.  The other blocks wait on the page.
* The backlog: at most `MAX_WAITING_BLOCKS` blocks wait on the page: 30, about 30 s and 10.6 MB (one block is 352,800 bytes).  One more stops the capture with "Browser storage could not keep up, so listening stopped.", and the capture so far opens (MEM-4).  At the first failed write, the page drops the waiting blocks.  The implementer measures, once, how long a save of a 100 MB drop holds the queue on this Mac, and records it in Surprises.  If it is longer than 30 s, raise the bound with that proof.
* The capture file: at the first block with sound, the page writes a streaming header at byte 0.  Each block follows it.  Each write of the capture gives `within` as the session folder, so a forget or a reset in a second tab of the app gives `Gone`, and the capture stops.  It does not make the folder again.  At the stop, the page writes the 40 bytes from byte 4 to byte 44 of the final header, at byte 4.  A write at byte 4 does not cut the file, so M1 changes no message of the write worker (PROTO-1).  Then `write-end` checks the size.
* `meta` at the first sound: the page makes the session, and writes `meta` (the song's name, the rate, one `file` line), at the first block with sound, before that block.  A capture with no sound stores nothing.  A capture that a closed tab or a reload stops after the first sound is a kept song with a streaming header, which the open path decodes as it is.  That is the recovery of the parent's "Idempotence and recovery".  No sweep of the sessions is needed.
* A failed write or a failed end: the page stops the capture, keeps the session with its streaming header, and opens what the file holds.  It does not remove the file, as `save_close` does.  Only "Delete stored data, refresh and reload", or a forget from the Storage menu, removes the session.  A capture with no sound stores nothing.
* The open at the stop: the page gets the capture file as a `File` from browser storage, and runs `open_saved` with it.  It reuses the end of `open_chosen_now` after `save_sources`, so the open sets `new_session`, and a reload restores the song.  A failed open of a capture keeps the session, unlike a failed open of a drop (`open_chosen_now` forgets it).  The capture is the user's only copy, and the user can open it again from the Storage menu.
* The song's name: "Tab capture" and the local date and time, such as "Tab capture 2026-11-28 14-05".  The name has no dot, since `file_title` and `stem_name` cut at the last dot.  The `file` line of `meta` holds the name with `.wav`.  The tab's title is never in the name, since it can name the site or the song.
* The capture context is made, or resumed, in the click handler of "A browser tab", before the page awaits `getDisplayMedia`.  After the await, a click no longer counts as a user gesture.  The page checks that its `state` is `"running"`.

## Plan of work

Each step is one signed commit, after `cargo run -p xtask -- check --tier commit` (GIT-2).  Each new test fails first on an assert, then passes.  A stub that gives a wrong value, such as an empty `Vec`, makes the first run fail on an assert, not on `todo!()`.  Record each first failure in the Progress line of its step.  Stage each new file by name with `git add <path>`.  Never run `git add -A`.

The implementer does not edit `CLAUDE.md`, `.claude/**` or `plans/active/listen-along.md`.  It gives each change there to the team leader as text.

### Step 1: the float WAV header, and a decode bit for bit

* `engine/src/wav.rs`: `pub fn header_f32(frames: Option<usize>, sample_rate: u32) -> [u8; HEADER_BYTES]`.  It writes a 44-byte header with format tag 3 (`WAVE_FORMAT_IEEE_FLOAT`), 2 channels, 32 bits, a block of 8 bytes.  `None` gives the streaming header.  A `frames` whose data size does not fit a `u32` below `u32::MAX` panics; the capture core stops long before that.
* `pub const F32_FRAME_BYTES: usize = 8`.
* A native test in `engine/src/decode.rs` (or `engine/tests/`): a float WAV of the final header and of the streaming header, with these samples in both channels: 0.0, -0.0, 1.5, -1.5, 1e-30, a subnormal (`f32::from_bits(1)`), `f32::MAX`, 0.25, and 10,000 frames of a sine.  `decode_bytes(.., Some("wav"))` gives the same bits for each sample (`to_bits`), at 44,100 Hz, with no frame more or less.
* `head_length` gives `Frames(n)` for the final header and `UnstatedPcm` for the streaming header.
* The decode worker reads a source with `engine::song::decode_into` (`engine/src/song.rs`, public).  The test also runs `decode_into` on the same bytes, and checks the same bits.
* If a decode does not give the same bits, M1 adds that reader in `engine` before Step 2 (the parent's M1 section).  Record the cause in Surprises.
* Acceptance: `cargo test -p engine` passes; each new test failed first on an assert, with a stub `header_f32` that gives zeros.

### Step 2: the capture core and its UI, native

A new module `app/src/listen.rs`, which compiles natively.  The browser glue of Step 3 is in `app/src/listen/web.rs`, web only.

* `Capture`: the state of one capture, with no browser type.
  * `Capture::new(limit_frames, silence_frames)`.  The page gives `MAX_DECODED_BYTES / 8` and `10 * 44_100`.  A test gives small values.
  * `push(&mut self, block: &[f32]) -> Pushed`: `block` is interleaved stereo.  `Pushed` gives the range of `block` to write (from the first sound on), and whether the limit stopped the capture.  Before the first sound, it writes nothing.
  * `frames()`: the frames kept.  `waiting()`: no sound yet.  `silent()`: the last `silence_frames` frames were all silence, before or after the first sound.  Sound clears it.
  * At the limit, `push` gives only the frames up to the limit, and the capture is over.
* `TabCheck::of(has_audio: bool, suppressed: Option<bool>) -> TabCheck`: `NoAudio`, `NotMuted` (suppression false or unstated), or `Ready`.
* The texts, as constants or functions, each with a test:
  * The button: "Listen…".  Its hover text: "Capture the sound of another browser tab".
  * The dialog: a title "Listen along", the option "A browser tab", and the notice "Capture only what you have the right to record.  The capture stays in this browser."
  * With `NoAudio` kept for this browser: "Last time, this browser shared no sound of a tab."
  * The status while waiting: "Listening to a tab: waiting for sound…"
  * The status with sound: "Listening to a tab: 1:23 captured."  Minutes and seconds of the kept frames.
  * With `silent()`: "This tab shares only silence.  Play the song in the tab, or stop listening."
  * With `NotMuted`: "The tab still plays its sound.  Mute the tab, so the sound plays only once."
  * `NoAudio`: "The tab shared no sound.  When you pick the tab, also share its sound."
  * The stop at the limit: "Listening stopped at 50 minutes, the longest song that opens."
  * The backlog stop: "Browser storage could not keep up, so listening stopped."
  * A write that failed: "Browser storage refused the capture, so listening stopped."
  * With voice processing on (`echoCancellation`, `autoGainControl` or `noiseSuppression` true in `getSettings()`): "This browser changes the tab's sound, so the capture is not exact."
  * A stop with no sound: "Nothing was captured: the tab shared only silence."
  * The song's name: `capture_name(year, month, day, hour, minute)`, with no dot.
* `Backlog`: counts the blocks that wait for the write worker, and says when one more passes `MAX_WAITING_BLOCKS`.
* Small functions for the app's choices, each with unit tests: `listen_offered(has_display_media)` (the button shows only when a route exists), `listen_enabled(capturing, resetting)`, and `listed(sessions, capturing_id)` (the Storage menu leaves out the session that a capture writes now).
* `listen::dialog(ctx, state) -> DialogOutcome` (`Open`, `Cancelled`, `Tab`), and `listen::status(ui, state) -> bool` (true when "Stop listening" is pressed), in the form of `reset::dialog`.
* Tests:
  * Unit tests of `Capture`: a block of zeros then sound starts at the first frame with a sample that is not zero, in either channel; `-0.0` counts as silence; a block boundary in the middle of the silence; the silence flag after `silence_frames` of zeros, before and after the first sound, and its clear; the limit in the middle of a block, and no frame after it.
  * Unit tests of `TabCheck::of`, of `Backlog`, of the functions for the app's choices, and of each text.  `file_title` of the `file` line's name gives the name.
  * A new `app/tests/listen.rs`, natively, with `egui_kittest`: the dialog shows the option and the notice, and each button gives its outcome.  The status shows each text, and its button gives true.  Two snapshots: `listen_dialog` and `listening` in `app/tests/snapshots/`.
* Acceptance: `cargo test -p app --lib listen` and `cargo test -p app --test listen` pass; each test failed first on an assert.

### Step 3: the browser glue and the capture file

`app/src/listen/web.rs`, web only, and the store functions it needs.

* `start(stream: MediaStream, options) -> Running`: the capture context, the worklet and the monitor of "The design".  It takes any `MediaStream` with an audio track, so the browser tests and M4 use it too.  `options` holds the limit and the silence frames of `Capture`.
* The store side, in `app/src/store.rs`, next to `save_open`:
  * `capture_open(name, rate) -> Result<CaptureFile>`: at the first sound, a new session id, `meta`, and the streaming header at byte 0 of `src/0.wav`.  It counts in `WRITES`, as `save_open` does.
  * `capture_put(&CaptureFile, bytes)`: one block after the bytes so far, a whole array (MEM-5), with `within` the session folder.
  * `capture_close(&CaptureFile, frames)`: the 40 bytes of the final header at byte 4, then `write-end` with the size.  A failure keeps the file and the session ("The design").
  * `capture_abort(&CaptureFile)`: ends the write and forgets the session, for a reset.
* The stop: "Stop listening", the end of the track (`ended`), the limit, the backlog, or a failed write.  The page sends "flush" to the worklet, writes the last block, stops each track, and closes the capture context.  Then `capture_close`, then the open.  A capture with no sound stored nothing, so it opens nothing.
* The tab route: `getDisplayMedia({ video: true, audio: { suppressLocalAudioPlayback: true, echoCancellation: false, autoGainControl: false, noiseSuppression: false }, systemAudio: "exclude", selfBrowserSurface: "exclude" })`, the settings of the M0 probe.  `selfBrowserSurface` keeps the app's own tab out of the picker, since the monitor would feed back into the capture.  The page reads the three settings from `getSettings()`, and shows the voice-processing text of Step 2 if one is true.  The page stops each video track after the pick.  First, a browser check or the e2e scenario shows that the audio track goes on after that.  If it ends, the page keeps the video track until the stop, and Surprises records it.
* Feature detection: the dialog offers "A browser tab" only when `navigator.mediaDevices.getDisplayMedia` exists.  After the pick, `TabCheck::of` decides from the audio tracks and `getSettings().suppressLocalAudioPlayback`.  `NoAudio` stops the tracks, and keeps `"none"` under the `localStorage` key `stemyla.listen.tab-audio`, in a try/catch.  An audio track removes the key.
* Browser tests, in `app/tests/web.rs` or a `listen` module of `--lib`, each run with a filter (TD-104).  `web-test` runs `app` with the `fake-writer` feature and a fake decode worker.  The fake writer keeps a file's blocks in one write stream until `write-end`, and the fake decode worker writes no `mix.f32`.  So each test reads the stored `src/0.wav` after `capture_close`, and decodes it with `engine::decode_bytes`.
  * The demo song: 3 s of the `synth` mix, from frame 0, in an `AudioBufferSourceNode` of a second `AudioContext` at 44,100 Hz, into a `MediaStreamAudioDestinationNode`, then into `start`.  After the source ends, the test stops the capture.  The decoded capture file equals the source from its first frame that is not zero, for the frames captured.  The capture can end early or late by at most one block.  The test compares bit for bit first.  If Chrome changes the samples on the way, measure the largest difference over 5 runs, set a tolerance with a proof, and record it in Surprises ("Measure, then tolerate").
  * Peaks: a source with samples of 1.5 keeps them in the capture file.
  * Silence, then sound: 1 s of zeros, then a tone.  The capture starts at the tone's first frame.  With `silence_frames` of 0.5 s, the silence flag is up before the tone, and down after.
  * No sound: zeros only, then the stop.  No session is made.
  * The failure paths use `writer::port_with` (`app/src/writer/fake.rs`) with a test `serve` that records each request, and answers `Failed` or `Gone` at block N.  The fake writer's own stream cannot show them: a failed block aborts its stream, and a forget fails while a stream is open.  The bytes on disk after a failure are left to the e2e, which has the real worker.
  * A failed block: the page sends no request after it but the end, sends no `write-end` with no size, removes nothing, and `meta` stays.  The page opens the session.
  * `Gone` at block N: the page sends no write after it, and the capture stops.
  * The backlog: a `serve` that holds its replies makes the waiting blocks pass `MAX_WAITING_BLOCKS`, and the capture stops with the backlog text.  Each request has its own offset, with no hole.
  * A failed open of a capture (a fake decode worker that fails, and a fallback that refuses): the session stays listed.
  * The end of the track: the test dispatches an `ended` event on the stream's audio track.  The capture stops, and the song opens.
  * The limit: `options` with a limit of 1 s.  The capture stops at 44,100 frames, writes the final header, opens, and shows the limit text.
  * `NoAudio`: a stream of video only (`canvas.captureStream()`) through the check after the pick sets the `localStorage` key; a stream with audio removes it.
  * The monitor: in the demo test, an `AnalyserNode` on the worklet's output sees sound that is not zero.
  * MEM-2: the buffer of each block that the worklet posts is detached after the post (`byteLength` 0).
  * MEM-5: a spy on `write`, as `stem_writes_pass_whole_arrays` does, shows that each capture write gets a whole array.  The commit lists this test in MEM-5's "Enforced by" in `docs/invariants.md` (DOC-1).
  * The recovery after a closed tab needs the real workers, so Step 5 checks it.
  * `xtask web-test` in Safari is not required in M1.  If a test fails only there, record it in Surprises.
* Acceptance: `cargo run -p xtask -- web-test --browser chrome <filter>` runs each new test, which failed first on an assert.

### Step 4: the app

* The "Listen…" button: web only, and only when `listen_offered` is true.  It goes after `streamtest_controls` and before the line that returns when no song is open (`let Some(params) = self.params.clone() else { return; };` in `transport`).  So it shows with and without a song, at one position for each state of the model buttons.  "Open song…", the model buttons and the Storage menu stay where they are, so `download_x` and `separate_x` do not move.  Play and the tempo slider move right by the button's width.  So `play_x` and `tempo_x` in `Opts` change, once, by the measured width.
* The scenarios that click Play or the tempo slider (`playback`, `old-session`, `audio-resume`, `save`) pass on this Mac after that change, one at a time (TD-105).  CI runs them too.  They click the lanes, so they also show that the bar does not wrap to a second row at 1,100 pixels.  If it wraps, record it, and move the button into the welcome text's row.
* The button opens the dialog.  It is disabled while a capture runs or a reset runs.
* While a capture runs, the status row of Step 2 shows under the top bar, also with no song open.
* At the stop, the open runs with a token from `next_token`, as `open_picked` does, so a newer open still wins.
* The Storage menu does not list the session that a capture writes now, so it cannot be opened or forgotten while it grows.
* The reset stops a running capture first, then runs, so `store::close` does not wait for the capture.  "Delete stored data" aborts it and forgets its session (`capture_abort`).  "Refresh app files and reload" keeps the kept songs (review round 2).  So it stops the capture as "Stop listening" does, and keeps it with its final header.
* The app uses `listen_enabled` and `listed` of Step 2, so their unit tests cover the button and the Storage menu.
* Browser tests with the fake writer show that "Delete stored data" during a capture ends it and leaves no session, and that "Refresh app files" keeps the capture as a kept song with its final header.
* A browser test shows that an open that starts after a capture's stop wins over the capture's open, through the tokens of `next_token`.
* Acceptance: the native tests and the snapshots of Step 2 still pass; `cargo run -p xtask -- web-test --browser chrome <filter>` runs the new tests, which failed first.  `cargo run -p xtask -- e2e playback --browser chrome`, and `old-session`, `audio-resume` and `save`, pass with the new `play_x` and `tempo_x`.

### Step 5: the e2e scenario `capture`

* `xtask/src/e2e/capture.rs`, and `capture` in `SCENARIOS`, its usage text and `scenario_limit_secs` (the no-model limit).
* The source: a page from `xtask/e2e/` that plays a `synth` WAV, which the scenario writes at run time under `<out>` (ASSET-1).  The title of the page is fixed, such as "stemyla-capture-source".
* The clicks: `Opts` gets measured fields and flags for "Listen…", "A browser tab", "Stop listening", the Storage menu and its first "Open" button (such as `listen_x`, `tab_x` and `tab_y`, `stop_x` and `stop_y`, `storage_x`, `open_x` and `open_y`), in the form of `play_x`.  The scenario has no model, so each position is for the page with no model.
* The try: Chrome flags `--auto-select-tab-capture-source-by-title=stemyla-capture-source` and `--autoplay-policy=no-user-gesture-required`.  The scenario opens the source page in a second tab, then the app, clicks "Listen…" and "A browser tab".  It switches to the source tab for 8 s, so the app's tab is hidden, as after a real pick.  Then it switches back and clicks "Stop listening".  No try captures the app's own tab, since the monitor would feed back into the capture.
* Fallback, if the try gives no audio track (community reports say that no flag ticks "Share tab audio": [chromium-discuss](https://groups.google.com/a/chromium.org/g/chromium-discuss/c/1fKEjnLvzEI/m/5RSZKnXlBgAJ)): Chrome's fake input device with the `synth` WAV (`--use-fake-device-for-media-stream`, `--use-fake-ui-for-media-stream`, `--use-file-for-fake-audio-capture=<wav>`).  An injected helper script in `xtask/e2e/` replaces `getDisplayMedia` with a function that gives that device's audio track.  So the page's capture code runs, from the dialog to the open.  The `getDisplayMedia` call itself then gets a new TD entry, and the PR lists the hand check.
* The checks of the scenario: the page logs the kept song's frames, and the song is not silent.  The frames are those of the time between the first sound and the stop, within a tolerance that the implementer measures over 3 runs (WebDriver and the start of the context add a delay), and records in Surprises.  The song opens as lanes (the `song: opened` log line), and the Storage menu lists it.
* The recovery runs first, on a fresh page: the scenario starts a capture, reloads the app's page after 3 s of sound, and opens the session from the Storage menu.  After the reload, no song shows, since the capture's session is not current.  The song opens with the frames written before the reload, within one block.
* The end of sharing: a last part closes the source tab during a capture.  The capture stops by itself, and the song opens.
* CI: add `e2e capture --browser chrome` to the `browser-tests` job of `.github/workflows/ci.yml`, after `audio-resume`, with the job's time comment.  If CI's Chrome on Linux cannot run it, the orchestrator records it, and a TD entry holds the gap.
* Acceptance: `cargo run -p xtask -- e2e capture --browser chrome` passes on this Mac, with `CHROMEDRIVER=$CHROMEDRIVER`.  A unit test of the scenario's option and limit, in the form of the existing ones, fails first.

### Step 6: the docs

* `docs/decisions/0035-a-capture-is-kept-as-a-song.md`: a capture is kept as a song in browser storage, with the notice.  Status: accepted (2026-11-28, by the maintainer), since the answer to decision 2 of the parent accepts it.  Its line in `docs/README.md`.
* `README.md`: "Listen…" in the use of the app, and that it works in Chrome and Edge today.
* `docs/ARCHITECTURE.md`: the capture's data flow: stream, worklet, page, write worker, capture file, open path.
* `docs/references/browser-quirks.md`: each new fact of Steps 3 and 5, with the browser version.
* `docs/tech-debt.md`: each gap that M1 leaves, in the same commit as its cause.
* The parent's "Idempotence and recovery" says that M1 writes the header from the file's size, or removes the session.  M1 leaves the streaming header instead ("The design").  Commit 41d1558 replaced that text in the parent with the recovery of "The design".
* The doc changes go in the commit of the step that makes the old text wrong (DOC-1).  Step 6 holds only what no earlier step held.
* Acceptance: `cargo run -p xtask -- docs-check` passes.

## Validation and acceptance

* `cargo run -p xtask -- check --tier push` passes.
* `cargo test -p engine`, `cargo test -p app --lib listen` and `cargo test -p app --test listen` pass.
* `cargo run -p xtask -- web-test --browser chrome <filter>` runs each new browser test, and each passes.
* `cargo run -p xtask -- e2e capture --browser chrome` passes on this Mac.
* By hand, once, in the PR: a tab of a web player in Chrome, from "Listen…" to "Stop listening", then "Separate 6 stems".  The check also sees that the capture goes on after the page stops the video track of the pick (TD-109).  If no person did it, the PR lists it under "Not verified".

## Idempotence and recovery

Each step is a commit.  A session that picks the work up reads Progress, then `git log` from `7fcf3e1`.  A capture that a closed tab or a reload stops leaves a kept song with a streaming header, which opens (Step 3).  To undo M1, revert its commits; no stored format of an earlier song changes.

## Progress

* [x] 2026-11-28: the milestone plan, with 2 rounds of plan review.
* [x] 2026-11-28: Step 1: the float WAV header, and a decode bit for bit.  `engine/tests/float_wav.rs` has 6 tests.  First failure, with a stub `header_f32` that gives zeros: each of the 6 failed on an assert.  The two decode tests gave "no known format at the start of the file", `head_length` gave `Unstated` for `Frames(10008)`, the field test read `[0, 0, 0, 0]` for `RIFF`, the limit test read a data size of 0, and the panic test did not panic.  Symphonia 0.6.1 decodes the float WAV bit for bit, with both headers and in both decodes, so M1 adds no reader.
* [x] 2026-11-28: Step 2: the capture core and its UI, native.  `app/src/listen.rs` has 20 unit tests, and `app/tests/listen.rs` has 8 tests with the snapshots `listen_dialog` and `listening`.  First failure, with a stub module: every text `""`, `BLOCK_FRAMES` and `MAX_WAITING_BLOCKS` 0, and each function a wrong value (`push` writes nothing, `TabCheck::of` gives `Ready`, `Backlog::push` gives `Ok(None)`, `listed` keeps all, `line` empty).  Each of the 20 unit tests failed on an assert.  In `app/tests/listen.rs`, 6 failed on a missing label (kittest's `get_by_label` or a `query_by_label` assert) and the snapshots were missing.  `cancel_and_escape_close_the_dialog` passed with the stub texts, so a second stub gave `Open` from `dialog`, and it failed on `assert_eq!` (`Open` for `Cancelled`).
* [x] 2026-11-28: Step 3: the browser glue and the capture file.  `app/src/listen/web.rs`, the store's `capture_open`, `capture_put`, `capture_close`, `capture_gone`, `capture_abort` and `capture_source`, and `open_capture` in `app/src/lib.rs`.  12 browser tests in `app/src/listen/web/tests.rs` pass in Chrome 158 (`web-test --browser chrome listen::web::tests`, 16.7 s).  First failure, in two stub runs.  Stub A (the page writes no block): 10 tests failed on an assert, such as "no session" or `assert_eq!` of the stop.  The NoAudio and silence tests passed.  Stub B (a capture keeps silence, the worklet posts with no transfer, the streaming header is a view, the check keeps no key): the silence, first-sound, NoAudio, MEM-5 ("whole view whole ...") and MEM-2 ("each posted block's buffer moved") tests failed on an assert.  The check of the video track is left to Step 5.
* [x] 2026-11-28: Step 4: the app.  "Listen…" goes after `streamtest_controls` and before Play; it measured 54 pixels wide, so `play_x` moves from 600 to 662 and `tempo_x` from 737 to 799.  The mix lane's Save stays at y 111, so the lanes do not move; "Spectrograms" now goes to the second row of the bar, where "Classic drums" already was.  `e2e playback`, `old-session`, `audio-resume` and `save` pass in Chrome on this Mac with the new positions.  2 new browser tests pass with the 12 of Step 3 (14 in 18.0 s).  First failure, with a stub run: `end_capture_for_reset` that ends nothing failed `a_reset_during_a_capture_leaves_no_session` on `assert_eq!` ("no session is left": one session).  A token taken at the end of the capture's open failed `a_newer_open_wins_over_the_open_of_a_capture` on `assert_eq!` (`Some((2, false))` for `Some((1, true))`).
* [x] 2026-11-28: Step 5: the e2e scenario `capture`.  It uses the plan's fallback, Chrome's fake input device with `getDisplayMedia` replaced in `xtask/e2e/capture_fake.js`, since a tab capture under WebDriver on macOS raised the system's recording prompt (TD-109).  `cargo run -p xtask -- e2e capture --browser chrome` passed 3 times in a row on this Mac, in about 25 s.  CI's `browser-tests` job runs it after `audio-resume`.  First failure, with stubs: `capture_has_the_no_model_limit_and_its_clicks` failed on `assert_eq!` (`None` for `Some(900)`), the two tests of `e2e/capture.rs` failed on asserts (the frames bound, the stop line), and `capture_with_no_driver_fails_before_a_browser_starts` failed on its assert ("unknown scenario capture").
* [x] 2026-11-28: Step 6: the docs.  Decision 0035 (accepted) and its line in `docs/README.md`; "Listen…" in `README.md`; the capture's data flow in `docs/ARCHITECTURE.md` (browser storage); the facts of Steps 3 and 5 in `docs/references/browser-quirks.md`.  TD-109 came with Step 5.  `cargo run -p xtask -- docs-check` passes.
* [x] 2026-11-28: review round 1 fixes.  First failures: `a_backlog_refuses_every_block_after_its_first_refusal` failed on `assert!(b.refused())` with a stub that never refuses.  `a_block_after_a_full_backlog_is_never_written` failed on the live count (20,480 for 12,288) with the latch alone, and on the count of blocks (a block after the gap) with the latch off.  The new tests of `xtask/src/e2e/capture.rs` failed on asserts with stubs (the frames of a file, the memory bound, the pick line, the route flags, the drop of `SourceWav`).  `a_session_opens_switches_and_closes_tabs` failed on `assert_eq!` with `close_window` sending a GET.  `e2e capture` passed 3 times on this Mac, on the fake route, with the visibility and memory checks.  The Safari run of `listen::web::tests` could not start (Surprises).
* [x] 2026-11-28: review round 2 fixes.  First failures: `a_refresh_during_a_capture_keeps_its_session` failed on "the session stays" while both reset modes aborted.  `a_capture_keeps_the_demo_song_bit_for_bit` failed on "the monitor plays the capture" while the monitor ignored its destination.  `tab_capture_is_the_need_of_the_tab_route` failed on `assert_eq!` while `NEEDS` lacked the word.  `the_need_the_visibility_and_the_replies` failed on `requires_tab_capture(Some("gpu, tab-capture ,aac"))` with a stub.  The demo test's new compare passed 5 runs of 5 in Chrome alone.  `e2e capture` passed on this Mac on the fake route.
* [x] 2026-11-28: review round 3 fixes.  First failures: the native `a_lost_tail_of_the_most_frames_holds_and_one_more_does_not` failed with the old window rule, which matched silence past the end of the source.  `the_words_of_the_need_agree_with_test_support`, `the_choice_of_route_and_the_end_of_a_pick` and `the_need_the_visibility_and_the_replies` failed against stubs.  With the old behaviour, `a_pick_with_no_audio_is_kept_for_the_browser` failed on "None removes the key" (`Some("undefined")`).  `the_end_of_the_track_stops_the_capture` failed on "the monitor plays to the page's output by default".  The 16 capture tests pass in Chrome.  The Safari run here could not start (Surprises).
* [x] 2026-11-28: review round 4 fixes.  First failures: `a_spoiled_span_near_the_end_of_the_source_holds_up_to_the_most_frames` and `a_short_capture_with_a_silent_end_fails` failed on their asserts before the end rule.  `a_second_alignment_too_far_from_the_first_sound_fails` failed with the start filter deleted.  `a_glitch_of_the_most_frames_holds_and_one_more_does_not` failed with a glitch window one frame shorter.  With the context close taken away, two asserts failed (`Some("running")` for `Some("closed")`): after the capture ended, and after the abort.  `the_cleanup_skips_a_capture_whose_state_is_borrowed` panicked ("RefCell already borrowed") without the borrow check.  With `if (monitor) node.connect(monitor)`, the end-of-track test failed on "the monitor plays to the page's output by default".  The 17 capture tests pass in Chrome.
* [x] 2026-11-28: review round 5 fixes.  First failures: `a_dropped_or_repeated_chunk_near_the_end_moves_the_alignment` failed on its assert of the shifts before the new alignment in the end window.  `sound_after_the_end_of_the_source_fails` failed on its clean-path assert with the silence check after the source taken away.  With the cleanup of round 4, `the_cleanup_skips_a_capture_whose_state_is_borrowed` failed on "the cleanup waits for the close".  Without the end of the file, it failed on its count of writes (1 for 0).  With the close not awaited, `the_cleanup_waits_for_the_close_of_a_capture_borrowed_for_a_change` failed on its assert.  Without its end of the spy of `connect`, `the_end_of_the_track_stops_the_capture` failed on "the spy ends with the test".  Without the cleanup's end of the spy, `the_cleanup_ends_a_connect_spy_that_a_failed_test_left` failed on "the cleanup ends the spy".  The 13 native tests of `holding` and the 19 capture tests pass in Chrome.
* [ ] Review rounds.

## Surprises and discoveries

* 2026-11-28 (Step 1): Symphonia 0.6.1 reads a 32-bit float WAV (format tag 3, a `fmt ` chunk of 16 bytes, no `fact` chunk) bit for bit, with the final header and with the streaming header, in `decode_bytes` and in `decode_into`.  So M1 adds no reader.
* 2026-11-28 (Step 2): the new snapshots `listen_dialog` and `listening` were made with Metal on the M2 Pro.  The snapshots of `app/tests/ui.rs` pass on this Mac too, so they are expected to match lavapipe on CI.  CI is the check.
* 2026-11-28 (Step 3): Chrome 158's audio track from a `MediaStreamAudioDestinationNode` to a `MediaStreamAudioSourceNode` of another context gives the samples bit for bit, but not at once.  In 5 runs of `a_capture_keeps_the_demo_song_bit_for_bit`, the track repeated or dropped part of a chunk of 10 ms (441 frames) in its first 2,646 frames, then kept one alignment to the end.  The shift was 185 frames in 2 runs and -256 frames in 3 runs.  In each run, the last 256 frames of the source did not arrive (silence).  So the test checks bit for bit from frame 4,410 (100 ms) on, at one shift within 3 chunks of the first sound, and lets each frame of the last chunk of the source be silence.  The page's capture code changes no sample: a constant source of 1.5 stays 1.5.
* 2026-11-28 (Step 3): the fake write port sends `write-ready` from a `setTimeout`.  A test port must be made in the client's start closure, which listens at once; a port made earlier loses `write-ready`, and each write waits for ever.
* 2026-11-28 (Step 3): a wasm test whose callback panics never ends: the runner waits for its time limit of 600 s.  A `web-test` run also hung once for minutes after its test passed, until the driver was stopped.
* 2026-11-28 (Step 5): the tab route under WebDriver works in headless Chrome.  With `--auto-select-tab-capture-source-by-title`, a second tab that played the `synth` mix gave an audio track with `suppressLocalAudioPlayback` true, and sound.  The page stopped the video track after the pick, and the audio track went on: the capture kept sound for 3 s and for 8 s.
* 2026-11-28 (Step 5): those tab captures under WebDriver on macOS raised the system's prompt to allow Chrome "Screen & System Audio Recording".  The app that ran was "Google Chrome" (`com.google.Chrome`) 158.0.8127.88 in `/Applications`, which the chromedriver of Chrome for Testing 158 starts when the session names no binary.  macOS keeps that permission for each app.  An automated check must never need a person to answer such a prompt.  So `e2e capture` uses the plan's fallback, and runs no tab capture (TD-109).
* 2026-11-28 (Step 5): whether a real user's tab share in Chrome on macOS raises the same prompt is not settled by the sources.  Chromium's access check for `getDisplayMedia` asks for the system permission only for a screen, or a window with no window id: `NeedsSystemScreenCapturePermission` in [system_media_capture_permissions_mac.mm](https://chromium.googlesource.com/chromium/src/+/main/chrome/browser/media/webrtc/system_media_capture_permissions_mac.mm), called from `OnDisplaySurfaceSelected` in [display_media_access_handler.cc](https://chromium.googlesource.com/chromium/src/+/main/chrome/browser/media/webrtc/display_media_access_handler.cc) (both read on 2026-11-28 at `main`).  A tab (`TYPE_WEB_CONTENTS`) is not in that list.  So the prompt in the runs above did not come from that check; it can come from the picker's lists of windows and screens, which the sources read here do not show.  The M0 probe ran in the maintainer's own Chrome, which may already hold the permission.  So M1 adds no UI text for it.  The hand check in the PR shows it.
* 2026-11-28 (Step 5): Chrome's fake input device gave silence for a WAV file, in the folder of the scenario and in the temporary folder, and a beep with no file.  With `--disable-features=AudioServiceOutOfProcess`, it played the file (peak 0.68).  So the sandboxed audio service cannot read the file.  The scenario writes the mix as a 16-bit PCM WAV in the temporary folder, so the browser reads no file in a folder that macOS guards, and removes it at the end.
* 2026-11-28 (Step 5): in `e2e capture`, the capture held 1.01 to 1.02 s more than the time from the log of its first sound to the stop, in 5 runs.  The page logs the first sound when the worklet posts its first block of about 1 s.  With that block counted, 3 runs gave +0.01 to +0.02 s; the check allows 0.5 s.
* 2026-11-28 (Step 5): an open from the Storage menu showed its song only at the next input event: `open_from_storage` asked for no repaint.  A user saw the song only after a move of the pointer.  It now asks for one.
* 2026-11-28 (Step 5): a save of a dropped WAV of 100 MB held the write queue for less than 0.5 s on this Mac, in 2 runs (from "as the open starts" to "at the start of the decode request", read every 250 ms).  So a backlog of 30 blocks (30 s) is ample.
* 2026-11-28 (Step 5): with the fake input device, the check of the stream gives `NotMuted`: a microphone track states no `suppressLocalAudioPlayback`.  So the scenario accepts `Ready` or `NotMuted`.
* 2026-11-28 (review round 1): headless Chrome 158 hides the app's tab while another tab of the session is in front: the page logs `visibilitychange` to `hidden`, and back to `visible`.  So `e2e capture` checks it.
* 2026-11-28 (review round 1): in 3 runs of `e2e capture`, the page's WebAssembly memory grew by 0 bytes from the first sound of an 8 s capture to its stop (15.6 MB).  With the two reads of the memory, the capture held 0.24 to 0.25 s more than the measured time, within the bound of 0.5 s.
* 2026-11-28 (review round 2): a run of `e2e capture` with a page that kept each block grew the page's WebAssembly memory from 15,466,496 to 24,051,712 bytes, and failed the check of MEM-4, twice.  So the check sees a page that keeps the capture's samples.
* 2026-11-28 (review round 1): `web-test --browser safari listen::web::tests` could not start: `safaridriver` refused the session twice with HTTP 500, with the screen unlocked.  The tests have the guard of TD-96 for a suspended audio context.  On this Mac, Safari holds back the audio of the test page in `web-test` (TD-96), so they skip.  CI's Safari runs them: its audio contexts run (CI runs 46109890366 and 46124534141).
* 2026-11-28 (review round 2): CI run 46118854843 ran `e2e capture` in CI's Chrome on Linux on the tab route.  The pick gave `tab: Ready` with sound; the recovery, the Storage open, the frames (+0.01 s) and the memory check passed.  Three checks failed.  The pick itself hides the app's tab, before the listen window starts, so the visibility check saw only "visible".  The third pick logged nothing for 30 s.  The page logged no failed pick then, so its cause is not in the log.  The most likely causes are a source tab whose state changed after two captures, or a pick that the browser refused.  The fixes: the visibility check uses the state at the start of the window, and the source tab loads again before each pick.  The page also logs a failed pick and a failed start.  The next CI run must show the third pick's line: its stream, or why it failed.
* 2026-11-28 (review round 2): the demo test's compare failed twice in runs that review round 2 names.  In Safari on CI run 46109890366, the last 1,584 frames of the source were silence.  In Chrome on this Mac, while another browser run ran, a glitch at frame 7,938 moved the alignment from shift 370.  So the compare now allows one new alignment after a glitch of at most 2 chunks (882 frames).  It also allows a lost tail of at most 4 chunks (1,764 frames).  Each frame outside those spans is bit for bit.  It passed 5 runs of 5 in Chrome alone.
* 2026-11-28 (review round 2): CI's Safari run of `app --lib` failed in `playback_tests::the_page_reads_a_lane_one_block_at_a_time`, then hung.  CI's Safari ran the capture tests, which were not shown to cause that failure.  The NoAudio test left its source stream's tracks live; it now stops them.
* 2026-11-28 (review round 3): CI run 46124534141 passed the whole tab route in CI's Chrome on Linux.  In its Safari job, the first six capture tests passed.  Then the refresh test got no first sound in 5 s, and each later test that plays a source failed: the source never ended.  Two tests met "RefCell already borrowed" in `on_block` of a capture that an earlier test left.  The tests that need no running source passed.  The likely cause: audio contexts that were not released between tests, since each test made up to three and closed them with no wait.  A failed test also left its capture running and counted in the writes that a reset waits for, which explains the failure of `a_reset_waits_for_a_routed_write_and_refuses_a_later_one`.  The fixes: a capture ends only once its context closed, the tests wait for each close, and the guard needs the clock of a new context to move.  Each source must run, and each test first ends what a failed test left.  The next CI run must show the capture tests and the routing test passing in Safari.
* 2026-11-28 (review round 3): `web-test --browser safari listen::web::tests` could not start here again: `safaridriver` refused the session with HTTP 500.
* 2026-11-28 (review round 3): a source whose context ran for a while before the capture started lost the start of its sound in Chrome: the peaks test kept only the last 5,733 of 17,640 frames.  So a source checks only that its context runs, and the guard checks a clock.
* 2026-11-28 (review round 4): in Safari on CI runs 46109890366 and 46130399204, the demo capture held the source at shift 0.  Then 1,584 frames differed, from 2,025 frames before the end of the source; the last 441 matched again.  So it was a spoiled span near the end, not a lost tail.  `holding` now allows at most 1,764 differing frames in the last 2,205 frames of the source, and checks that the capture reaches the end on that path too.
* 2026-11-28 (review round 5): the SIGSEGV of the `test` job in `roformer-gpu --lib` (CI run 46130399204) did not come back in CI run 46134788670.
* 2026-11-28 (review round 5): in CI's Safari on 25a5708 (CI run 46134788670, attempt 1 and its rerun), the 2 s source of `the_capture_starts_at_the_first_sound` did not end within 10 s.  The other capture tests passed.  On 1c70837 (CI run 46130399204), the test passed.  Two changes of round 4 ran before it.  `the_end_of_the_track_stops_the_capture` left a spy on `AudioNode.prototype.connect` that kept each connected node.  The new cleanup test did not wait for the close of its capture context: its abort met a context that was already "closed", whose `close()` rejects at once.  Safari on this Mac cannot run these tests (TD-96), so the cause is not settled.  Now the spy ends after the capture starts and in each cleanup, and the cleanup waits for each close.  The next CI run must show Safari.
* 2026-11-28 (review round 5): an audio context's `state` is "closed" as soon as `close()` returns, before its promise resolves (step 4 of `close()` in the [Web Audio API](https://webaudio.github.io/web-audio-api/), read on 2026-11-28).  So a test that the cleanup waits for the close spies on the close promise, not on the state.

## Decision log

* 2026-11-28, agent: the capture file starts with a streaming header, and the stop writes the final header at byte 4.  Reason: a write at byte 0 cuts the file (`stem_protocol::write`), and a write at byte 4 does not, so no message changes (PROTO-1).
* 2026-11-28, agent: the session and its `meta` are made at the first sound of a capture.  Reason: a capture that a closed tab stops is then a kept song that opens, with no sweep of the sessions; a capture with no sound stores nothing (plan review round 1).
* 2026-11-28, agent: a capture stopped with no final header keeps its streaming header, and opens as it is.  This changes the parent's "Idempotence and recovery", which said that M1 writes the header from the file's size, or removes the session.  Reason: the decode reads a streaming WAV today, so no new code is needed.
* 2026-11-28, agent: the page plays the capture to its output while it listens (the monitor).  Reason: Chrome mutes the tab, so without it the user hears nothing.  M3 turns it off when the stems play.
* 2026-11-28, agent: the worklet's messages stay in `app/src/listen/web.rs`, not in `stem-protocol`.  Reason: PROTO-1 covers the page and its three workers, and the worklet is part of the page's capture code.
* 2026-11-28, agent: "Listen…" goes before Play in the top bar.  Reason: the end of the row moves with the song's state, and it does not exist with no song (plan review round 2).  Only `play_x` and `tempo_x` move, and the scenarios that CI runs check them.
* 2026-11-28, agent: the e2e fallback replaces `getDisplayMedia` in an injected helper script, not in the app.  Reason: the app gets no test switch in its URL.
* 2026-11-28, agent: plan review round 1 (a new Plan agent) gave 15 findings; each one changed this plan.  The main ones: the browser tests decode the capture file, since `web-test` has fake workers; the backlog bound; writes within the session folder; failures keep the capture.
* 2026-11-28, agent (Step 3): `start` takes the capture context as an argument, `start(ctx, stream, options)`, not `start(stream, options)`.  Reason: the context is made in the click handler of "A browser tab", before the await of the pick.  `Options` also holds the block size and the bound of the backlog, so a browser test runs with small blocks.  `Options::page` gives the page's values.
* 2026-11-28, agent (Step 3): after a failed write, the page ends the file with `write-end` and the size written, and keeps the streaming header.  Reason: a failed block can be part written, so a final header could state frames that the file does not hold; the decode reads a streaming header to the end of the file.
* 2026-11-28, agent (Step 3): the browser test of the demo song checks bit for bit after Chrome's track settles, with a measured bound ("Measure, then tolerate"; Surprises).
* 2026-11-28, agent (Step 4): a pick that the user cancels, or a capture that cannot start, gives the status "Listening did not start: <the browser's error>" or "Listening could not start: <why>".  Reason: the plan gives no text for these, and the user needs to know why nothing listens.
* 2026-11-28, agent (Step 4): the reset test calls `end_capture_for_reset`, which `start_reset` calls before `reset::run`, and the token test calls `open_finished_capture`, which the app calls at the stop.  Reason: a browser test cannot build the whole app; these are the functions that the app runs.
* 2026-11-28, agent (Step 5): `e2e capture` takes the plan's fallback, and a blank second tab hides the app's tab while it listens, in place of a source tab.  Reason: an automated check must never need a person to answer a prompt of the system (Surprises).
* 2026-11-28, agent (Step 5): the recovery checks the frames of the opened capture from the `decoded` line of its `meta`.  Reason: the Storage menu's open logs no frames.
* 2026-11-28, agent (review round 2): "Refresh app files and reload" keeps a running capture: it stops as "Stop listening" does, with its final header.  "Delete stored data" aborts it and forgets its session.  Reason: the dialog says that a refresh keeps the kept songs.  This changes "The design" and Step 4, which said that a reset removes the session.
* 2026-11-28, agent (review round 2): part 2 of `e2e capture` checks only that the session has `meta`.  Part 1 opens a capture from the Storage menu.  Reason: the Storage menu lists each session with `meta` (`store::list`), and part 1 covers its list.
* 2026-11-28, agent (review round 2): `tab-capture` is a word of `test_support`'s needs, and `xtask` keeps the same words.  Reason: the scenarios of `xtask` are not tests, and `test-support` is a dev-dependency only (LAYER-1).  So a test of `xtask` checks its words against `test_support::words` (review round 3).
* 2026-11-28, agent: plan review round 2 (a new Plan agent) gave 2 blockers and 4 should-fix; each one changed this plan.  "Listen…" goes before the early return of `transport`, and `play_x` and `tempo_x` move once; the failure tests use `writer::port_with`; one capture write in flight, and a backlog of 30 blocks; a failed open keeps a capture; tests of `ended`, the limit, `NoAudio` and the monitor.

## Outcomes and retrospective

Not started.

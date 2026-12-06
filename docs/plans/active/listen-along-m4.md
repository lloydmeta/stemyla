# Listen-along, M4: a loopback input, setup steps and polish

## Purpose

This is the milestone plan for M4 of `plans/active/listen-along.md`.  The parent's M4 section stays the criteria.  After M4, the user can capture any app through a loopback input device: BlackHole on macOS, VB-CABLE on Windows.  The page shows setup steps for the platform.  It plays the stems on an output that is not the loopback device, and it refuses to start when the stems would play into the loopback input.  A capture keeps no exact zeros at its end.  The start of the stems and "Go live" hold when each chunk takes about 5.4 s.

Readers: the implementer, the review agents of M4's rounds, the orchestrator, and the person who reads the PR.

## Context and orientation

The state at the start, on 2026-12-06, at commit `ba5aa50` on branch `listen-along/capture-2026-11-28`.  The review base of M4 is `ba5aa50`.  The parent's "Context and orientation" and "The delay" give the open path, the separation and playback.  `plans/completed/listen-along-m1.md` to `plans/completed/listen-along-m3.md` give what M1 to M3 built.  This section adds only what M4 needs.

### The decisions that M4 follows

* The maintainer's answers 1 to 8 in the parent's "Decisions for the maintainer".  Decision 9 is open, with the default: `app/src/listen/holding.rs` does not change (TD-111).
* Decision 0035 (accepted): a capture is kept as a song, with the rights notice.
* The agent decisions of M1 to M3 in the parent's Decision log.  The page finds what a browser can do by feature detection, never by its name (decision 6).
* Wording, in each text that M4 writes (code, UI, docs, commits, the PR): for the source of the music, write "a streaming source", "a web player" or "the app that plays the music".  The UI says "any app".  Name no music app, music site or music service.  BlackHole and VB-CABLE may be named.  Say nothing about how a source handles or guards its audio.  The maintainer's mocks have such lines.  Do not copy them.

### The code that M4 uses

Each fact below was read at `ba5aa50`.

* The routes.  `listen::listen_offered(has_display_media)` (`app/src/listen.rs`) shows "Listen…" only with `getDisplayMedia`.  `listen::dialog` has one option, `TAB_OPTION`, then "Cancel".  `StemApp::listen_dialog` (`app/src/lib.rs`, near line 4689) calls `start_listening` for `DialogOutcome::Tab`.  `start_listening` makes the capture context in the click's frame, calls `begin_capture_separation`, makes the monitor's gain node from the link, and then awaits `listen::web::pick_tab`.  `listen::web::start` takes any `MediaStream` (`app/src/listen/web.rs`).  No code calls `getUserMedia`, `enumerateDevices`, `setSinkId` or `sinkId`.  Only `xtask/e2e/capture_fake.js` calls `getUserMedia`: it replaces `getDisplayMedia` with the fake input device for `e2e capture`.
* The texts that name a tab: `LISTEN_HOVER`, `WAITING_TEXT`, `captured_text` ("Listening to a tab: …"), `SILENT_TEXT`, `NOT_MUTED_TEXT`, `NO_AUDIO_TEXT`, `NO_TAB_AUDIO_BEFORE`, `VOICE_PROCESSING_TEXT`, `NOTHING_CAPTURED_TEXT`, `capture_name` ("Tab capture …") and `GROWING_STATUS` ("Stems of the captured tab").
* The monitor.  `lc_start` connects the worklet to `monitor || ctx.destination`.  A growing song gives `Link::monitor`, a gain node at 0.  `Link::fail` (`app/src/listen/growing.rs`) sets the gain to 1.  A capture with no separation plays its monitor to `ctx.destination`.
* The output.  `engine::live::LiveOutput` opens cpal's default output (`open`, `engine/src/live.rs`), and the app keeps it while songs come and go (`Output::Live`, `app/src/lib.rs`).  `play_on_output` reuses it, else `open_output` opens a new one.  The private `base_latency` reaches cpal's `AudioContext` through `StreamInner::WebAudio(web)` and `web.audio_context()`.  `engine` has `js-sys` on wasm32, as an optional dependency.  The status line says ", playing on DeviceId(...)" from `device_label`.
* The capture file.  `CaptureFile::frames()` (`app/src/store.rs`, near line 2138) counts the bytes written.  `capture_close_now` writes the final header as 40 bytes at byte 4, then `write_end` with the size of the bytes written.  `write_end` in `writer/src/web.rs` fails when the file holds other than that size ("a lost last block").
* The decode reads the smaller of the header's data size and the file's bytes (`wav_length`, `engine/src/decode.rs`; Symphonia stops at the data size too).  So a final header with fewer frames gives `mix.f32`, its overviews and the `decoded` line at that length.  `Shown.frames` of the kept song is `decoded.frames` (`stored_sources`, `app/src/store.rs`).
* The stems.  `StemWriter::finish(len)` writes each 16-bit header with the untrimmed `len`.  `stem_lane_file` (`app/src/store_meta.rs`) reads the smaller of the header's frames and the file's bytes.  `keep_growing_stems` (`app/src/lib.rs`, near line 4386) writes the `stem-overviews` line with the untrimmed `len`, and `stem_overviews_for(frames)` checks it against the song's frames.
* The trailing zeros.  `Capture::silent_run` (`app/src/listen.rs`) counts the exact zero frames since the last sound.  It is private.  `on_block` pushes a block to `Capture` before the backlog takes it, so after a refused block, `Capture::frames()` can be more than `CaptureFile::frames()`.  `finish` (`app/src/listen/web.rs`) reads `file.frames()`, closes the file, then calls `feed.end(frames)`.  An end with fewer frames than the last grow cancels the separation, and the worker removes its stems (`worker/src/web/capture.rs`, near line 120).
* The ready count.  `Link::stored` and `Link::done` set `ready` from the worker's frames, also after the stop.  `Link::fail` sets it to 0.  After `done`, `growing` is false, and the player's end is `min(frames, ready)` (`engine::source::playable_edge`).
* The chunk times.  The worker sends one `progress` with `done` 0 and `secs` 0 just before chunk 0 runs (`capture_chunks`, `worker/src/web/capture.rs`, near line 330).  After each chunk it sends `stored` (if a segment is ready), then `progress` with `done` + 1.  `secs` counts from the start of the job, not from a chunk.  The separator's queue keeps only the last `progress` for the next egui frame (`app/src/separator.rs`, near line 453).  The link sees no `progress` today.  `Link::stored` keeps only the time of the last `stored`.
* The start.  `Reader::start_if_due` (`app/src/playback.rs`) sets `playing` when the start is armed, the edge holds one block, and the read-ahead buffer holds block 0.  It has no other margin.  `first_part_secs` (`app/src/listen.rs`) estimates the start with `CHUNK_SECS` (3.43 s).  `GO_LIVE_GUARD_SECS` is 1 s.
* The browser tests of a growing song deliver worker replies through the real `onmessage` (`deliver`, `app/src/listen/web/tests/separate.rs`).  The time between messages is real time.
* The e2e scenarios.  `fake_device_args` (`xtask/src/e2e/capture.rs`) gives Chrome `--use-fake-device-for-media-stream`, `--use-fake-ui-for-media-stream`, `--use-file-for-fake-audio-capture=<wav>`, `--disable-features=AudioServiceOutOfProcess` and `--autoplay-policy=no-user-gesture-required`.  `e2e capture`, `capture-separate` and `capture-play` click by position.  CI runs `e2e capture` in its Chrome job (`.github/workflows/ci.yml`).

### Facts of the browsers, with sources

* `AudioContext.setSinkId` is in Chrome 110 and later ([Chrome blog](https://developer.chrome.com/blog/audiocontext-setsinkid)), detected with `"setSinkId" in AudioContext.prototype`.  A device other than the default needs the permission of `getUserMedia` first ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/AudioContext/setSinkId)).  Can I use lists no support in Safari ([caniuse](https://caniuse.com/mdn-api_audiocontext_setsinkid)).
* `enumerateDevices` gives labels only after a permission ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/MediaDevices/enumerateDevices)).  Two devices with the same `groupId` belong to the same physical device ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/MediaDeviceInfo/groupId)).
* VB-CABLE has two endpoints: the output "CABLE Input (VB-Audio Virtual Cable)" and the input "CABLE Output (VB-Audio Virtual Cable)" ([VB-Audio](https://vb-audio.com/Cable/)).  BlackHole names its devices "BlackHole 2ch", "BlackHole 16ch" and "BlackHole 64ch", each with an input and an output ([BlackHole](https://github.com/ExistentialAudio/BlackHole)).
* `navigator.userAgentData.platform` gives a platform brand such as "Windows" ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/NavigatorUAData/platform)).  Browsers without it have `navigator.platform`.
* Chrome's fake devices are "Fake Default Audio Input", "Fake Audio Input 1" and 2, and "Fake Default Audio Output", "Fake Audio Output 1" and 2 ([Chromium source](https://chromium.googlesource.com/chromium/src/+/711ab9bc/content/browser/renderer_host/media/media_devices_manager.cc)).  Step 6 measures the labels in Chrome 158.
* No loopback driver is installed on this Mac (`/Library/Audio/Plug-Ins/HAL` holds none).  An install needs a person.  So no automated run of M4 meets a real BlackHole or VB-CABLE device (a TD entry, Step 7).

### Terms

* Tab route: the capture of a browser tab, through `getDisplayMedia` (M1).
* Input route: the capture of an input device, through `getUserMedia` (M4).
* Loopback device: a device of a known loopback driver.  Its output feeds its own input.
* Core name: a device label with "Default - " or "Communications - " at its start, " (Virtual)" at its end, and each word "Input" or "Output" removed, in lower case, with single spaces.
* The trimmed frames: the frames of a capture without its exact zeros at the end.
* `c`: the time of chunk 0, as the page measures it (see "The start with slower chunks").

### The design, simplest first

#### The input route

* "Listen…" shows when the browser has `getDisplayMedia` or `getUserMedia` (`listen_offered` takes both).  `LISTEN_HOVER` becomes "Capture the sound of any app".
* The source dialog shows "A browser tab" when the browser has `getDisplayMedia`, then "An input device" when it has `getUserMedia`.  The tab option stays first.  Its new outcome is `DialogOutcome::Input`.  egui centres the modal, so the second option moves the tab option up, and the e2e click of the tab route (`TAB_Y`) changes (Step 4).
* "An input device" asks for the permission with `getUserMedia({ audio: { echoCancellation: false, autoGainControl: false, noiseSuppression: false, channelCount: 2 } })`.  Then it reads `enumerateDevices`, and stops the tracks of that first stream.  A refusal shows the browser's error in the setup steps, and "Start listening" stays off.
* The setup steps (below) choose the input and the output.  "Start listening" is the click of the route.  In its frame, the page makes the capture context, calls `begin_capture_separation`, and sets the sink of the output.  Then it opens the chosen input with `deviceId: { exact: id }` and the constraints above, and calls `listen::web::start`.
* After the open, the page checks `getSettings()`.  A `channelCount` of 1 adds the warning `MONO_TEXT`: "This input gives one channel, so the left and right of each stem are the same."  The voice processing check of M1 stays for both routes: one function reads it from the track's settings, and `check` and the input route call it.  The input route does not use `TabCheck` or `check`: it sets no `not_muted`, and it does not read or write `TAB_AUDIO_KEY`.
* The page remembers the chosen input and output by `deviceId` in `localStorage`, as it keeps `TAB_AUDIO_KEY`.  The keys are `stemyla.listen.input` and `stemyla.listen.output`.
* The page selects the input in this order: the remembered one, if listed; else the first input whose label names a known loopback driver; else the browser's default input.
* Known loopback drivers: a label that holds "BlackHole", or that holds "CABLE" and "VB-Audio".  One pure function decides it.

#### The output of the stems and the refusal

* `engine::live::LiveOutput` gets a wasm-only accessor that gives cpal's `AudioContext` as a `JsValue`, as `base_latency` reaches it.  The engine does nothing more.
* The app calls `setSinkId(id)` on that context, in an `inline_js` block, when the browser has it.  `id` is a concrete `deviceId`, never `"default"`.  For the choice "Default", `id` is the device of the default entry's `groupId`, so a later change of the system output to the loopback device does not move the stems.  With no such device, `id` is `""`, the default.  The page calls `setSinkId` whenever the context's `sinkId` differs from `id`, so a reused output with the sink of an earlier capture changes too.
* The call is in the frame of "Start listening", after the open or reuse of the output by `load_song_with`.  So it applies to the output that the click opens or reuses (`plans/completed/listen-along-m3.md`, "What M4 needs to know").
* `setSinkId` gives a promise, and the click's frame has already opened the growing song and posted the job.  So the page opens the input only after the promise resolves.  A rejection undoes the start as a failed pick does (`start_listening`): the feed drops, which cancels the job, the capture context closes, the earlier song shows again, and the status says the error.
* After the sink changes, the status line names the chosen output's label, not the default `DeviceId(...)`.  The app keeps that label in its own state.  `LiveOutput::device_name` does not change, since the health check of `LiveOutput::play` compares it with the default device's label (`engine/src/live.rs`, near line 236).  So the next song reuses the output.
* Limits, in Docs and a TD entry: a reused output keeps the capture's sink for each later song.  An output that opens later (for example after `Unusable::Behind`) plays on the default, with no notice.  If the input's open fails after `setSinkId` resolves, the earlier song comes back on the new sink.  A capture with no separation may have no live output, so no sink is set, and the kept capture opens on the default.
* Without `setSinkId`, the setup steps show no output choice, and say `NO_SINK_TEXT`.  The stems then play on the system output.  So, on macOS, step 2 does not send the system output to the loopback device.  It says: "This browser plays the stems on the system output.  Keep the system output on your headphones.  Choose the loopback device as the output of the app that plays the music."  On Windows, the Volume mixer sends only that app to the cable, as with `setSinkId`.  If the browser lists the default output, `output_check` still refuses a default output that is the loopback device.
* The check is a pure function, `listen::output_check(input, output)`.  Each side is a device with its label and `groupId`, or `None` when not known.  It gives one of:
  * `Refuse`: the input is a loopback device, and the output is the same device.  The same device: equal core names, or an equal `groupId` that is not empty.
  * `Unknown`: the page cannot get the output's label.  The setup steps say `PICK_OUTPUT_TEXT`: "Play the stems on an output that is not the loopback device."
  * `Fine`: else.
* The output of the check is the chosen output.  With no choice, it is the browser's `default` output entry, whose label names the real device in Chrome ("Default - …").  With no output entry, it is `None`.
* `Refuse` turns "Start listening" off, with `SAME_DEVICE_TEXT`: "The stems would play into the loopback device, and the page would hear them.  Choose another output."
* An output that includes the loopback device, such as a macOS Multi-Output Device, has a label that does not name the driver.  The check cannot see it.  The setup steps say so (`MULTI_OUTPUT_TEXT`), and a TD entry records it (Step 7).
* The simplest form is a label check alone.  Plan review and the parent's Decision log (intent review of M3, round 4) say that it refuses too much: a different loopback device has a similar label.  So the check compares core names, not "both labels name a driver".

#### The monitor of the input route

* The input route never plays the capture to an output.  Its monitor is a gain node at 0 in the capture context, for each input capture, with or without a separation.  The node keeps the worklet in the graph, as M3's gain node does.
* `Link::fail` does not raise the gain of an input capture.  So the capture context needs no `setSinkId`.
* Reason: the system output on macOS is the loopback device in the setup steps, so any monitor would feed the capture.  The user does not need the monitor: the stems play, or the app that plays the music plays.

#### The setup steps

* The steps follow the mocks of 2026-11-28 (the canvas "Stemyla listen-along mocks", boards "SetupMac" and "SetupWindows"), with the wording rule above.
* A modal with the title "Set up an input device", the platform's name, three steps, a note, "Back" and "Start listening":
  1. Install the loopback driver: "BlackHole 2ch" on macOS, "VB-CABLE" on Windows.  Its status: "Found <label>" when an input names a known loopback driver, else "No loopback device found".
  2. Send the sound to the loopback device: on macOS, System Settings > Sound > Output; on Windows, the Volume mixer, for the app that plays the music only.  A choice "Stemyla listens to" lists the inputs.
  3. Play the stems on your headphones.  A choice "Stemyla plays on" lists the outputs, when the browser has `setSinkId`.  Its status is the result of `output_check`.
* The mocks' level meter is not in M4.  The status row of a capture already says "waiting for sound" and warns after 10 s of silence.  Cost of a meter: a second capture graph before the start.  The Decision log records it.
* The platform picks the text only, never a feature.  `listen::platform(ua_platform, platform)` gives `Mac`, `Windows` or `Other`.  It reads `navigator.userAgentData.platform`, else `navigator.platform`.  `Other` shows the macOS steps first.  A choice of "macOS" and "Windows" at the top switches the text.
* The steps are a pure UI function, `listen::setup(ctx, &Setup) -> SetupOutcome`, so a native snapshot can draw them, as `listen::dialog` does.

#### The texts of each route

* `Source` (`Tab` or `Input`) goes into `Listening` and the growing row.  Each text that names a tab gets an input form: for example `WAITING_TEXT` becomes "Listening to the input: waiting for sound…", and the growing status becomes "Stems of the captured input".  A song name from the input route is "Input capture <date> <time>".  The tab route's texts stay as they are, but `NO_AUDIO_TEXT` and `NO_TAB_AUDIO_BEFORE`.
* `NO_AUDIO_TEXT` covers a browser whose picker cannot share a tab's sound: "The tab shared no sound.  If the picker offers it, also share the tab's sound.  Else use an input device."  `NO_TAB_AUDIO_BEFORE` says the same in its own words.  Neither names a browser.

#### The zero trim

* `Capture` counts the trailing zeros, `z`, only over the frames that it keeps.  Today `silent_run` also counts the frames of a block past the limit, and the blocks after the limit and before the flush (`push`, `app/src/listen.rs`).  So `silent_run` stays for the silence warning, and a new count, read by `Capture::trailing_zeros`, gets only the kept frames.
* At the stop, `finish` reads `z`.  It trims only when `Capture::frames() == file.frames()`, so a refused block never trims sound.  The trimmed frames are `file.frames() - z`.  `z` is less than the frames, since the first frame is sound.  `Finished.frames` becomes the trimmed frames: the frames of the kept song.  `feed.end` takes `file.frames()`.
* The M1 demo test (`a_capture_keeps_the_demo_song_bit_for_bit`, `app/src/listen/web/tests.rs`) asserts that the kept song has `Finished.frames` frames.  Today its source ends with 200 ms of zeros, which the capture keeps.  After the trim, the capture ends at the last sound, so the lost tail of `holding` (`MOST_LOST_TAIL`, 2,025 frames, `app/src/listen/holding.rs`) can apply.  Decision 9 keeps `holding.rs` as it is.  So Step 1 runs the demo test in Chrome and in Safari.  If its bound fails, the implementer stops and reports it for the maintainer (decision 9).
* `capture_close` writes the final header with the trimmed frames.  The file keeps its bytes, so `write_end` still checks the size of the bytes written, and a lost last block still fails it.  The decode then gives `mix.f32`, its overviews and the `decoded` line at the trimmed frames.  So the stop needs no cut of `mix.f32`: the decode of M3's stop makes it at the trimmed length.
* `feed.end` keeps the untrimmed frames, so the separation is not cancelled, and the stems are the untrimmed separation (parent M2).
* `finish` gives the trimmed frames to the link of a growing song, before `feed.end`, outside egui frames: `Link::trim(frames)`.  It keeps the limit in a cell, and lowers `ready` to it.  `Link::stored` and `Link::done` then set `ready` to the smaller of the worker's frames and the limit.  So the order of the stop's egui frame and `done` does not matter, and the same player stops at the trimmed end.
* At `done` of a trimmed capture, `keep_growing_stems` rewrites each stem's header with the trimmed frames, as `capture_close` writes a header: 40 bytes at byte 4, as a whole array (MEM-5), then `write_end` with the file's size.  The writes run inside the reader's pause, with the moves (`keep_stored_stems_paused`), since Chrome refuses a read of a `File` after a later write.  It writes the `stem-overviews` line with the trimmed frames.  So each kept stem has the length of the kept song.
* The simplest cut is a header.  A truncate of each file needs a new write message, and the header already bounds each reader (`wav_length`, `stem_lane_file`).  The bytes after the data chunk stay in the files.

#### The start with slower chunks

* The separator's `onmessage` gives each `progress` of the capture's job to the link at once, with `performance.now()`: `Link::progress(done, at)`.  The link keeps the time of `done` 0 and of `done` 1.  Their difference is `c`, the time of chunk 0.  `progress` of `done` 0 comes just before chunk 0 runs, and `done` 1 just after it ends, so the difference is the chunk's time.  No message of the protocol changes (PROTO-1).
* Option with a cost: a new field of `progress` with each chunk's time, from the worker.  It needs one encoder and one decoder, the protocol tests, `xtask/e2e/worker.js`, and runs of the GPU scenarios (`.claude/rules/protocol.md`).  The two times of chunk 0 suffice for the two test cases, so M4 does not take it.
* The estimate.  Until `done` 1, `first_part_secs` keeps `CHUNK_SECS`.  After `done` 1, the estimate is `c - (now - t1) + d`, where `t1` is the time of `done` 1 and `d` is the start delay below.  Chunk 1 runs right after chunk 0, as M3 measured.  The estimate takes chunk 1 to be as long as chunk 0.  The estimate is at least 1 s.
* The start delay.  At the first `stored`, at time `T1`, the playable edge is `E1` seconds.  The next `stored` comes by `T1 + max(1.25 c, S - 0.75 c)`: chunk 2 runs right after chunk 1, or when its input arrives, and it may take up to 25 % more than `c`.  The head must stay `B` = 0.25 s (the hold's bound, M3) behind `E1` until then.  So `d = max(0, max(1.25 c, S - 0.75 c) - E1 + B)`.  The automatic start waits until `T1 + d`.  At `c` = 3.43 s, `d` is 0, so Chrome on this Mac starts as in M3.  At `c` = 5.4 s, `d` is about 1.06 s.
* The reader checks the start also while it idles.  Today `start_if_due` runs only after a block fill (`app/src/playback.rs`, near line 520).  At the first `stored`, the reader reads each ready block at once, then idles until the next `stored`.  So with `d` > 0, a check after fills only would start about one chunk late.  In a hidden tab, the idle wait can be slow (up to about 1 s), and the start then comes that much later, never earlier.
* The guard of "Go live" stays 1 s (`GO_LIVE_GUARD_SECS`).  Plan review round 1 modelled the test case below: with `d` = 1.06 s and the guard of 1 s, the head holds 0 frames, with a smallest margin of 0.55 s.  In the phase where chunks run back to back, each `stored` comes early, not late.
* Limits, stated in Docs and TD-114: `d` covers one chunk up to 25 % slower than chunk 0.  The model of review round 1 gave a hold of 0.06 s with chunks 2 and 3 both 25 % slower.  A chunk 0 slower than chunk 1 makes the estimate late by the difference, and the start safer.  Step 2 measures chunk 0 against chunk 1 in the per-chunk log of `e2e perf`.
* A chunk that takes more than the step keeps M2's text `BEHIND_TEXT`, and the player holds and plays on, as in M3.  The parent's second test case allows a hold if the status line names it.  M4 takes the other option: `held_frames` stays 0 in the case of the test.
* The proof is a model, not the player.  A function of the tests gives the times of each `stored` from the chunk times, as `capture_chunks` runs them: chunks 0 and 1 wait for `2S + b`, and chunk `k` waits for its input `(k + 1)S + b` and for chunk `k - 1`.  The test plays the head from the start, and checks that `head + B` never passes the edge before the next `stored`.  The model is in the `#[cfg(test)]` module, not in product code.  It calls the product's functions and constants, not copies: `start_delay_secs`, `go_live_target`, `GO_LIVE_GUARD_SECS` and `engine::source::playable_edge`.

## Plan of work

Each step is one signed commit, after `cargo run -p xtask -- check --tier commit` (GIT-2).  Each new test fails first on an assert, then passes.  A stub that gives a wrong value makes the first run fail on an assert, not on `todo!()`.  Record each first failure in the Progress line of its step.  Stage each new file by name with `git add <path>`.  Never run `git add -A`.

The implementer does not edit `CLAUDE.md`, `.claude/**` or `plans/active/listen-along.md`.  It gives each change there to the team leader as text.

Run one browser at a time across all agents (TD-105), and filter each `web-test` run (TD-104).  Never quit Safari, close a person's window, or delete Safari's swap files (TD-103).  Run one cargo build or test at a time in the main tree.  For each e2e and web-test run, set `STEMYLA_PERF_WEIGHTS` to `third_party/models/bs_roformer_sw.f16.safetensors` and `CHROMEDRIVER` to the driver of Chrome for Testing 158.  `xtask e2e` serves `app/dist` and does not build it: run `(cd app && trunk build --release)` before each e2e run that must see a change.  A polling loop must not match its own command line, and each wait has a timeout.

### Step 1: the zero trim

`app/src/listen.rs`, `app/src/listen/web.rs`, `app/src/listen/growing.rs`, `app/src/store.rs`, `app/src/lib.rs`.

* `Capture::trailing_zeros`, the trim in `finish`, the trimmed header, `Link::trim` and its limit in `stored` and `done`, and the stem headers and `stem-overviews` at `done`, as "The zero trim" says.
* Unit tests of `Capture::trailing_zeros`: zeros after sound, sound after zeros, a block of `-0.0`, a capture whose last block the backlog refused, and zeros after the limit, which do not trim.
* Browser tests (`app/src/listen/web/tests/`), with a source that plays sound, then 5 s of exact zeros, then stops:
  * With no model: the kept song is 5 s shorter than the frames written, within one render quantum.  Its samples equal the source's up to the trimmed end.  The capture file still holds the bytes written, and its header states the trimmed frames.
  * With the model ready and the fake separation worker: the stop's egui frame, then `done`; and `done`, then the stop's egui frame.  In each order, the playable edge after `done` is the trimmed frames, the same player stops there, and `self.params` is the same `Arc`.  `meta`'s `decoded` and `mix` lines hold the trimmed frames.  Each kept stem's header and lane have the trimmed frames, and `stem-overviews` names them.
  * A `stored` after the trim with more frames than the limit does not raise `ready` past the limit.
  * A lost last block still fails `write-end`.  This test may pass on today's code: then it is a kept regression test, and the Progress line says so.
  * The header writes of the stems pass whole arrays: a spy of `write`, as `a_view_is_written_whole` does (MEM-5).
  * Through the header writes at `done`, the reader of the growing song fails no lane, and makes no read while they run.
* Acceptance: `cargo test -p app --lib` and `cargo run -p xtask -- web-test --browser chrome listen::web::tests` pass, with the new tests, which failed first on an assert.  Stubs: a `trailing_zeros` of 0; a count that takes the frames past the limit; a `Link::trim` that does nothing; stem headers left at `len`; header writes outside the pause.  `cargo run -p xtask -- web-test --browser safari listen::web::tests::a_capture_keeps_the_demo_song_bit_for_bit` passes, or its skip is named in Progress (TD-96).  Then, after `(cd app && trunk build --release)`: `e2e capture --browser chrome`, `e2e capture-separate --browser chrome --weights $STEMYLA_PERF_WEIGHTS` and `e2e capture-play --browser chrome --weights $STEMYLA_PERF_WEIGHTS` pass, each with exit code 0.  `capture-separate` stops before the source goes silent, so its compare still holds.

### Step 2: the start and "Go live" with slower chunks

`app/src/listen.rs`, `app/src/listen/growing.rs`, `app/src/separator.rs`, `app/src/playback.rs`, `app/src/lib.rs`.

* `Link::progress`, called from `onmessage` for each `progress` of the capture's job.  `listen::chunk_secs(t0, t1)`, `listen::start_delay_secs(c, step, edge, bound)` and the new estimate, as pure functions.  `Growth` gets a time before which the automatic start does not set `playing`.  The link sets it at the first `stored`.  The reader checks the start after each fill and in each idle wait.
* In the `#[cfg(test)]` module: a function that gives the time of each `stored`, as "The start with slower chunks" says, and a function that plays the head at 100 % tempo from the start, with "Go live" at given times, and gives the frames that it holds, with the bound `B`.
* Unit tests:
  * The chunks take 5.4 s.  From the `progress` of `done` 1, the estimate is within 2 s of the start.  It fails first against today's `CHUNK_SECS` estimate.
  * The chunks take 5.4 s, and chunk 2 takes 6.2 s.  The model holds 0 frames to the stop, also after a "Go live" at each `stored` from the third on.  It fails first against today's start rule (`d` = 0).
  * At 3.43 s for each chunk, `d` is 0, and the model holds 0 frames.
  * Chunk 0 takes 7 s and the others 5.4 s: the estimate is within 2 s of the start, and the model holds 0 frames.
  * `chunk_secs` with `done` 1 before `done` 0, or with one of them missing, gives `None`, and the estimate and the start keep their M3 rules.
* Browser tests (`app/src/listen/web/tests/growing.rs`):
  * Two `progress` replies delivered with no egui frame between them reach the link, with their times.  This covers a hidden tab, where no egui frame runs.
  * The automatic start with a delay of 1 s: the reader holds each ready block before the delay ends, and no `stored` comes after the first.  `playing` is false before the delay, and true within 1 s after it.  It fails first with a check after fills only.
* Measure: `cargo run -p xtask -- e2e perf --browser chrome --weights $STEMYLA_PERF_WEIGHTS`, once.  Record the times of chunk 0 and chunk 1 from its log in Surprises.  If `e2e perf --browser safari` runs on this Mac, record its chunk 0 and chunk 1 too, else say why not.
* Acceptance: `cargo test -p app --lib` passes with the new unit tests.  `cargo run -p xtask -- web-test --browser chrome listen::web::tests` and `--browser chrome playback` pass.  Each new test failed first on an assert.  Stubs: an estimate that ignores `c`; a delay of 0; a `Link::progress` that does nothing; a start check after fills only.  Then, after `(cd app && trunk build --release)`: `e2e capture-play --browser chrome --weights $STEMYLA_PERF_WEIGHTS` passes, with exit code 0.  Its start stays within 25 s, as `d` is 0 at its chunk times.

### Step 3: the devices and the checks

`app/src/listen.rs`, a new web module for the device glue (for example `app/src/listen/devices.rs`), `app/src/listen/web.rs`.

* Pure functions in `app/src/listen.rs`: `core_name`, `is_loopback`, `output_check`, `pick_input`, `platform`, and the mono check.
* The device glue: `getUserMedia` with the constraints of "The input route", `enumerateDevices`, `getSettings`, the platform's strings, the feature checks of `getUserMedia` and `setSinkId`, and the `localStorage` keys.
* Unit tests of `output_check`, with the labels of "Facts of the browsers":
  * Input "BlackHole 2ch (Virtual)", output "Default - BlackHole 2ch (Virtual)": `Refuse`.
  * Input "CABLE Output (VB-Audio Virtual Cable)", output "CABLE Input (VB-Audio Virtual Cable)": `Refuse`.
  * The same input with an output of the same `groupId` and another label: `Refuse`.
  * Input "BlackHole 2ch", output "BlackHole 16ch": `Fine`.  Input "CABLE Output (VB-Audio Virtual Cable)", output "CABLE-A Input (VB-Audio Cable A)": `Fine`.
  * An input that is not a loopback device, with an output of its `groupId`: `Fine`.
  * No output label: `Unknown`.  An empty `groupId` on both sides, with different core names: `Fine`.
* Unit tests of `pick_input` (remembered, loopback, default), `platform` ("macOS", "Windows", "MacIntel", "Win32", none), and the mono check.
* Browser tests in a new file `app/src/listen/web/tests/devices.rs`, with a spy of `navigator.mediaDevices` (a fake `enumerateDevices` and `getUserMedia` that gives a stream of a `MediaStreamAudioDestinationNode`):
  * The device list reaches Rust with labels and `groupId`s.  The open asks for `deviceId: { exact: id }` and the constraints.  A refused permission gives its error.
  * The resolve of the choice "Default": the default entry's `groupId` gives the concrete `deviceId`.
* If a new browser test skips on a suspended audio context, add its file to the skip allowlist in `xtask/src/rules.rs` (VERIFY-1).
* Acceptance: `cargo test -p app --lib` passes, with the new unit tests.  `cargo run -p xtask -- web-test --browser chrome listen::web::tests::devices` runs the new browser tests.  Each failed first on an assert.  Stubs: an `output_check` that compares whole labels; a `core_name` that keeps "Default - "; an open with no `exact`; a resolve that gives `"default"`.

### Step 4: the input route, its monitor and its texts

`app/src/listen.rs`, `app/src/listen/web.rs`, `app/src/listen/growing.rs`, `app/src/lib.rs`.

* `listen_offered` with both routes, the dialog's second option, `Source`, the texts of "The texts of each route", the monitor of "The monitor of the input route", and the route of "Start listening" through `begin_capture_separation`.  `StemApp` keeps the setup state: the devices, the choices, the platform, the permission's error and the check.  The setup modal is a placeholder with "Start listening" in this step, on only when the check is not `Refuse`.  Step 6 draws the steps.
* Unit tests: `listen_offered` for each pair of routes; each text of the input route names no tab; `NO_AUDIO_TEXT` and `NO_TAB_AUDIO_BEFORE` name no browser.
* Browser tests, with the spy of Step 3 and the fake separation worker:
  * With the model ready, a capture from the input route is the open song from the click.  The song has 7 lanes, `growing` is true, and the live output plays its player.  Its stems play while it grows, and after the stop the same player plays on (the kept line, the same `Arc`).
  * The growing song's status text names no tab.
  * After a failure of the stems of an input capture, the monitor's gain stays 0.  It fails first against M3's `Link::fail`.
  * An input capture with no separation plays its monitor to a gain node at 0, never to `ctx.destination`.
  * An input stream with no `suppressLocalAudioPlayback` shows no `not_muted` warning, and leaves `TAB_AUDIO_KEY` as it was.
  * An input track whose `getSettings()` gives `channelCount` 1 puts `MONO_TEXT` in the status row's warnings (`Running::listening`).
  * The refusal through the page: the spied `enumerateDevices` lists the input "BlackHole 2ch (Virtual)" and the default output "Default - BlackHole 2ch (Virtual)".  After the setup's egui frames, the setup state's check is `Refuse`, "Start listening" is off, and no capture starts.  The same list with the output "MacBook Pro Speakers" gives `Fine`.
  * An input track with voice processing on shows `VOICE_PROCESSING_TEXT`.
  * The tab route's tests of M1 to M3 pass as they are.
* `app/tests/listen.rs`: the dialog's snapshot `listen_dialog` changes, since it has two options.  Its tests assert the input option and its outcome.
* The dialog is an `egui::Modal`, which egui centres.  So a second option moves "A browser tab" up.  Measure the tab option again from a screenshot, and change `TAB_Y` (`xtask/src/e2e.rs`) and its unit test in this step's commit.
* Acceptance: `cargo test -p app --lib` and `cargo test -p app --test listen` pass.  `cargo run -p xtask -- web-test --browser chrome listen::web::tests` passes.  Each new test failed first on an assert.  Stubs: a `Link::fail` that raises the gain for each route; a `Source` that the growing status ignores; an input route through `check`; no `MONO_TEXT` in `listening`; a start that ignores the check.  Then, after `(cd app && trunk build --release)`: `e2e capture --browser chrome`, `e2e capture-separate --browser chrome --weights $STEMYLA_PERF_WEIGHTS` and `e2e capture-play --browser chrome --weights $STEMYLA_PERF_WEIGHTS` pass, each with exit code 0.

### Step 5: the output of the stems

`engine/src/live.rs`, `app/src/lib.rs`, the device glue of Step 3.

* The accessor of `LiveOutput`, and the app's `setSinkId` call in the frame of "Start listening", as "The output of the stems and the refusal" says.
* Browser tests in `app/src/listen/web/tests/devices.rs`, with a spy of `AudioContext.prototype.setSinkId`:
  * With an output chosen, the live output's context gets `setSinkId` with that `deviceId`, once, in the click's frame, after the output opens or is reused.  The input opens only after the promise resolves.
  * With "Default" chosen, the call names the concrete `deviceId` of the default entry's `groupId`.
  * A reused output whose `sinkId` is that of an earlier capture gets `setSinkId` with the new choice.  An output whose `sinkId` is already the choice gets no call.
  * Without `setSinkId` in the browser (the spy removes it), no call, and the setup state has `NO_SINK_TEXT`.
  * A `setSinkId` that rejects: the input does not open, no job runs (the feed is cancelled), the capture context closes, the earlier song shows again, and the status says the error.
  * After the sink changes, the status line names the chosen output's label.  The next song reuses the same output (no new `LiveOutput`).
* Acceptance: `cargo test -p engine` passes.  `cargo run -p xtask -- web-test --browser chrome listen::web::tests::devices` runs the new tests, which failed first on an assert.  Stubs: a sink call that does nothing; a call on a new context, not the live output's; a sink of `"default"`; a call only when the choice is not "Default"; an input that opens before the promise resolves.

### Step 6: the setup steps and the e2e scenario `capture-input`

`app/src/listen.rs`, `app/src/lib.rs`, `app/tests/listen.rs`, `xtask/src/e2e/capture.rs`, `xtask/src/e2e.rs`, `.github/workflows/ci.yml`.

* `listen::setup` and `SetupOutcome`, as "The setup steps" says, with the macOS and Windows texts.  It replaces the placeholder of Step 4, and draws Step 4's setup state.
* UI tests in `app/tests/listen.rs`:
  * Snapshots: the macOS steps with BlackHole found and a fine output; the Windows steps with VB-CABLE; the refusal; the macOS steps of a browser with no `setSinkId`.
  * "Start listening" is off at `Refuse`, with `SAME_DEVICE_TEXT`, and on at `Fine`.  At `Unknown`, it is on, and the steps show `PICK_OUTPUT_TEXT`.  With no `setSinkId`, the macOS step 2 shows `NO_SINK_TEXT` and does not send the system output to the loopback device.  `MULTI_OUTPUT_TEXT` shows in step 3.  "Back" gives its outcome.
* Measure the labels of Chrome's fake devices first, with a logged `enumerateDevices` in a run of the new scenario.  Record them in Surprises and in `docs/references/browser-quirks.md`.
* The scenario `capture-input`, with `fake_device_args` and no `capture_fake.js`: "Listen…", "An input device", the setup steps, "Start listening", about 8 s of capture, "Stop listening", and the kept song.  The checks of `e2e capture` part 2: the frames of the time from the first sound to the stop, not silent, and the WebAssembly memory flat (MEM-4).  The page logs the route, the chosen input and the output's check.
* Measure each new click from a screenshot, and record it as a constant with a unit test.  The top bar is `horizontal_wrapped`: a widget in a child `Ui` there gets only the rest of the row, and its label can wrap.  So after a change of the top bar or the dialog, run `e2e capture`, `e2e capture-separate`, `e2e capture-play`, `e2e playback` and `capture-input` in Chrome.
* A CLI test runs `capture-input` with no driver, as `capture_separate_with_no_driver_fails_before_a_browser_starts` does.
* CI: `e2e capture-input --browser chrome` after `e2e capture` in the Chrome job.
* Acceptance: `cargo test -p app --test listen` and `cargo test -p xtask` pass.  `cargo run -p xtask -- e2e capture-input --browser chrome` passes 3 times on this Mac.  `e2e capture`, `capture-separate --weights $STEMYLA_PERF_WEIGHTS`, `capture-play --weights $STEMYLA_PERF_WEIGHTS` and `playback` pass after it.  Each run's exit code is 0.

### Step 7: the docs

* `README.md`: the input route, the setup steps for BlackHole and VB-CABLE, and the output of the stems.  The wording rule applies.
* `docs/ARCHITECTURE.md`: the input route, the sink of the live output, the check of the output, the trim, and the start delay.
* `docs/references/browser-quirks.md`: `setSinkId`, the labels of the default output and of Chrome's fake devices.
* `docs/tech-debt.md`, in the commit of the step that makes each gap known:
  * No automated run meets a real loopback driver (no driver on this Mac).
  * An output that includes the loopback device (a Multi-Output Device) passes the check.
  * The sink applies only to the output of the capture's click: the limits of "The output of the stems and the refusal".
  * The start delay comes from a model of the schedule, with `c` from chunk 0 only, and covers one chunk up to 25 % slower.  TD-114 gets a line.
* `docs/invariants.md`: each new test that enforces a rule, in the rule's "Enforced by".
* The doc changes go in the commit of the step that makes the old text wrong (DOC-1).  Step 7 holds only what no earlier step held.
* Acceptance: `cargo run -p xtask -- docs-check` passes.

## Validation and acceptance

* `cargo run -p xtask -- check --tier push` passes.
* `cargo test -p app --lib`, `cargo test -p app --test listen` and `cargo test -p engine` pass.
* `cargo run -p xtask -- web-test --browser chrome <filter>` runs each new browser test, and each passes.
* `cargo run -p xtask -- e2e capture-input --browser chrome` passes 3 times on this Mac.  `e2e capture`, `e2e playback`, `e2e capture-separate` and `e2e capture-play` (the last two with `--weights $STEMYLA_PERF_WEIGHTS`) pass.
* By hand, once, in the PR: a loopback input with BlackHole on macOS, or VB-CABLE on Windows, with a web player, from "Listen…" to "Stop listening".  If no person did it, the PR lists it under "Not verified".

## Idempotence and recovery

Each step is a commit.  A session that picks the work up reads Progress, then `git log` from `ba5aa50`.  M4 changes no stored format: a trimmed capture is a float WAV whose header states fewer frames than its bytes hold, which each reader already takes.  A capture that stops with no final header opens untrimmed, as in M1.  To undo M4, revert its commits.

## Progress

* [x] 2026-12-06: the plan written.
* [x] 2026-12-06: Step 1, the zero trim.  `Capture::trailing_zeros`, `listen::trimmed_frames`, `Finished::written`, `capture_close` with the header's frames, `Link::trim` and its limit, and `store::StemCut` in the pause of the moves.  First failures, with a `trailing_zeros` of 0: `the_trailing_zeros_follow_the_last_sound` (0 for 1), `minus_zero_trails_as_zero` (0 for 4), `zeros_after_the_limit_do_not_trim` (0 for 1), `a_capture_whose_last_block_was_refused_does_not_trim` (0 for 6), and `the_kept_song_ends_at_its_last_sound` ("272910 frames written, 272910 kept").  With a count of `silent_run`, which takes the frames past the limit: `zeros_after_the_limit_do_not_trim` (3 for 1) and `the_trailing_zeros_follow_the_last_sound` (5 for 0).  With the header writes after the reads resume: `the_cut_writes_each_stem_header_whole_while_the_reader_pauses` (`[false; 6]` for `[true; 6]`).  With a `Link::trim` that does nothing: `a_stored_after_the_trim_stays_at_the_limit` (300,000 for 250,000).  With the stem headers left at `len`: `the_trim_cuts_the_stems_in_each_order` ("StopThenDone: the header of bass", 308,807 for 88,200).  `lost_last_blocks_still_fail_the_end` passed at its first run: it is a kept regression test.  It needs `Finished::written`, so it did not run on the code before the trim.  `a_failed_open_at_the_end_says_why_also_with_no_frame_before_it` failed twice before its fix, on "the status: Separated \"Tab capture 2026-11-29 10-00\" into 6 stems in 2 s and kept them in this browser; open it from Storage to play them." (Surprises).  Runs, Chrome 158 on the M2 Pro: `cargo test -p app --lib` passed 204 of 204.  `web-test --browser chrome listen::web::tests` passed 65 of 65, exit 0.  `web-test --browser chrome store::tests` passed 28 of 28, exit 0.  `a_failed_open_at_the_end` (2 tests) passed 3 runs of 3.  Safari: `web-test --browser safari listen::web::tests::a_capture_keeps_the_demo_song_bit_for_bit` passed in 1.00 s, exit 0: the skip of TD-96, as Safari held the audio back.  The same test through TD-96's `--nocapture` command failed on "the source's audio context runs": Safari held the source back after the guard (TD-96).  So no Safari run checked the bound of `holding` after the trim.  After `trunk build --release`: `e2e capture --browser chrome` exit 0, `e2e capture-separate --browser chrome --weights $STEMYLA_PERF_WEIGHTS` exit 0, and `e2e capture-play --browser chrome --weights $STEMYLA_PERF_WEIGHTS` exit 0 (start 21.0 s, "Go live" 18.8 s).
* [x] 2026-12-06: Step 2, the start and "Go live" with slower chunks.  `listen::chunk_secs`, `start_delay_secs`, `start_delay`, `first_edge`, `first_part_estimate`, `starts_in_secs` and `start_delay_line`; `GrowingRow::first_part`; `Link::progress` from the separator's `onmessage`; `Growth::set_start_at`, which the link sets at the first `stored`; the start check in the reader's idle wait.  The model is `start_model` in the tests of `app/src/listen.rs`.  First failures, with an estimate that ignores `c` (`starts_in` with M3's rule only): `the_estimate_after_chunk_0_is_within_2_s_of_the_start` ("the row says 1 s, the start comes in 6.46 s") and `a_slow_chunk_0_keeps_the_estimate_and_holds_no_frame` ("the row says 1 s, the start comes in 8.46 s").  With a delay of 0: `a_slower_chunk_2_makes_no_hold` (22,301 held frames for 0) and `the_start_delay_at_known_chunk_times` (0 for 1.06).  With a `Link::progress` that does nothing: `two_progress_replies_with_no_frame_reach_the_link_with_their_times` (`None`).  With a start check after fills only: `the_automatic_start_waits_for_its_time_while_the_reader_idles` ("no start within 1 s after its time").  `at_the_chunks_of_the_m2_pro_the_start_does_not_wait` and `with_no_time_of_chunk_0_the_m3_rules_stay` pass on the stubs too: they guard M3's start and estimate.  Runs, Chrome 158 on the M2 Pro: `cargo test -p app --lib` passed 210 of 210.  `web-test --browser chrome listen::web::tests` passed 66 of 66, exit 0.  `web-test --browser chrome playback` passed 28 of 28, exit 0.  After `trunk build --release`: `e2e capture-play --browser chrome --weights $STEMYLA_PERF_WEIGHTS` exit 0.  It logged "chunk 0 took 3.52 s, so the stems start 0.00 s after the first stored"; the stems started 21.0 s after the first sound, and "Go live" left 18.8 s of lag.  `e2e perf` ran once in Chrome and once in Safari, each exit 0 (Surprises).
* [x] 2026-12-06: Step 3, the devices and the checks.  In `app/src/listen.rs`: `Device`, `core_name`, `is_loopback`, `OutputCheck` and `output_check`, `pick_input`, `sink_id`, `Platform` and `platform`, `is_mono`, `INPUT_KEY` and `OUTPUT_KEY`.  The glue is `app/src/listen/devices.rs`: `has_user_media`, `has_sink_id`, `list`, `open`, `settings`, `platform` and the `localStorage` keys.  First failures of the unit tests, with stubs: `the_core_name_of_a_label`, with a `core_name` that keeps "Default - " ("default - blackhole 2ch").  `the_output_check_refuses_only_the_same_loopback_device`, with an `output_check` that compares whole labels (`Fine` for `Refuse`).  `a_loopback_label_names_blackhole_or_vb_cable`, with an `is_loopback` that gives false.  `the_input_is_the_remembered_one_then_a_loopback_then_the_default`, with no remembered input ("default" for "mic").  `the_sink_of_default_is_the_device_of_its_group`, with "default" for the choice "Default".  `the_platform_picks_the_text_of_the_steps`, with no Mac (`Other`).  `one_channel_is_mono`, with no mono.  First failures of the browser tests in `app/src/listen/web/tests/devices.rs`: `the_device_list_reaches_rust_with_labels_and_groups`, with the labels dropped (empty labels).  `a_refused_permission_gives_its_error`, with an empty list for a refusal (no error).  `the_open_asks_for_the_exact_device_and_the_constraints`, with an open with no `exact` (`"deviceId":"bh"`).  `the_default_output_resolves_to_its_device`, with a resolve that gives "default".  Runs: `cargo test -p app --lib` passed 217 of 217.  `web-test --browser chrome listen::web::tests::devices` passed 4 of 4, exit 0.  No new test skips, so the skip allowlist does not change.
* [x] 2026-12-06: the fix after Step 3, a trim that the open takes.  `listen::fewest_stated_frames` gives the fewest frames whose largest file holds the bytes written.  `trimmed_frames` never states fewer.  First failures: `a_trimmed_capture_with_long_zeros_still_opens`, on today's trim, gave `Oversized` (21,520,844 bytes for a cap of 19,849,216) from `refusal_of_heads` and `refusal_of_sizes`, for `[None, None]`.  `the_fewest_stated_frames_hold_the_bytes_written`, with a stub of 0, failed on "0 of 2690100".  Runs: `cargo test -p app --lib` passed 219 of 219.  `web-test --browser chrome listen::web::tests` passed 70 of 70, exit 0.  `check --tier commit` exit 0.
* [x] 2026-12-06: Step 4, the input route, its monitor and its texts.  `Source` and the texts of the input route, `INPUT_OPTION` and `DialogOutcome::Input`, `listen_offered` with both routes, `Setup` and the placeholder `listen::setup`, `StemApp::open_setup`, `take_devices` and `start_input`, `listen::web::monitor` and `growing::silent_gain`, and `Link::fail` that keeps the gain of an input capture at 0.  The browser tests are in `app/src/listen/web/tests/input.rs`.  First failures of the unit tests, with stubs: `the_app_choices`, with a `listen_offered` of the tab route only ("an input only").  `each_text_of_the_input_route_names_no_tab`, with the tab's growing status for an input ("Stems of the captured tab").  `the_texts_of_no_tab_sound_name_no_browser`, with a `NO_AUDIO_TEXT` that names a browser ("names safari").  `the_status_row_of_an_input_says_the_input_and_warns_of_mono`, with no `MONO_TEXT` in `warnings` (2 warnings for 3).  `the_setup_checks_the_chosen_input_against_the_output`, with a `can_start` that ignores the check.  `the_setup_takes_the_remembered_output_only_with_set_sink_id`, with no check of `setSinkId` (`Some("spk")` for `None`).  In `app/tests/listen.rs`, with "An input device" that gives `Tab` and shows with the tab route: `an_input_device_gives_its_outcome` (`Tab` for `Input`) and `the_dialog_shows_each_route_that_the_browser_has`.  First failures of the browser tests: `a_failure_of_an_input_capture_keeps_the_monitor_at_0`, with a `Link::fail` that raises the gain for each route (`Some(1.0)` for `Some(0.0)`).  `the_status_of_a_growing_input_capture_names_no_tab` and `an_input_capture_is_the_open_song_of_the_click_and_plays_on`, with a growing status that ignores `Source` ("Stems of the captured tab").  `an_input_capture_sets_no_not_muted_and_keeps_the_tab_audio_key`, with the input route through `check` (`not_muted: true`).  `an_input_of_one_channel_warns_of_mono`, with no `MONO_TEXT` in `listening`.  `an_input_with_voice_processing_says_so`, with a `set_input` that drops the voice processing (no warning).  `the_page_refuses_an_output_that_is_the_loopback_input`, with a start that ignores the check ("the setup steps stay open").  `an_input_capture_with_no_separation_plays_its_monitor_to_a_gain_at_0`, with no monitor node for an input with no separation ("the monitor never plays to the output").  The snapshot `listen_dialog` changed: it shows two options.  Runs, Chrome 158 on the M2 Pro: `cargo test -p app --lib` passed 224 of 224.  `cargo test -p app --test listen` passed 14 of 14.  `web-test --browser chrome listen::web::tests` passed 78 of 78, exit 0.  After `trunk build --release`: `e2e capture --browser chrome` exit 0, `e2e capture-separate --browser chrome --weights $STEMYLA_PERF_WEIGHTS` exit 0, `e2e capture-play --browser chrome --weights $STEMYLA_PERF_WEIGHTS` exit 0 (start 20.9 s, "Go live" 18.7 s), and `e2e playback --browser chrome` exit 0.

## Surprises and discoveries

* 2026-12-06, Step 1: the trim changed the timing of the end, and `a_failed_open_at_the_end_ends_the_growth_and_says_why` failed in 2 of 4 runs.  On `ba5aa50` it passed 6 of 6.  Cause, in M3's code: `keep_growing_stems` puts the kept stems in the inbox, then starts the end's open.  When both reach the inbox before one frame, `apply_inbox` applies the song first, then the kept stems' text replaces the error of the failed open.  A hidden tab runs no frame, so there the error is always lost.  The fix: `StoredSeparation::of_growing`, and the kept stems of a growing song keep the status when the end came first.  `a_failed_open_at_the_end_says_why_also_with_no_frame_before_it` holds both in the inbox before one frame, so it fails with no race.
* 2026-12-06, Step 1: the capture lags the source by a few ms.  A wait of 5 s after the source's `ended` gave 4.99 s of zeros (220,095 frames), so the trim test of a growing song waits 5.5 s.
* 2026-12-06, Step 1: a trimmed capture file holds more bytes than its header states.  On the page decode path, `refusal_of_heads` refuses a file larger than `largest_file` of its stated frames, which allows 384 kHz 32-bit samples: about 8.7 times a capture's bytes for each frame.  So the page decode refuses a capture whose zeros at the end pass about 7.7 times the kept song.  The decode worker path has no such check.  The fix after Step 3 removes this limit.
* 2026-12-06, Step 2: `e2e perf --browser chrome --weights $STEMYLA_PERF_WEIGHTS` (Chrome 158, M2 Pro): chunk 0 took 3.49 s and chunk 1 3.43 s.  `e2e perf --browser safari` ran on this Mac: chunk 0 took 5.57 s and chunk 1 5.43 s.  So in both browsers chunk 0 is a little slower than chunk 1, and the estimate and the start come a little late, never early.  The worker's log names chunk 0 "chunk 1/11", since it counts the chunks done.
* 2026-12-06, the fix after Step 3: the checks of a file's size against its stated length.  `refusal_of_heads` runs in `open_on_the_page` and in `store::rebuild` with no `decoded` line.  `refusal_of_sizes` runs in `store::rebuild` with the `decoded` frames, which are the trimmed frames.  The test checks both.  The decode worker (`decoder/`) and the stem worker have no such check.  The stems pass no size check: `rebuild` reads only the sources of `meta`, and `stem_lane_file` reads the smaller of the header and the bytes.  A stem holds 4 bytes for each frame, and the capture holds 8.  So the floor of the capture also holds a stem's bytes, if a later check reads the stems.

* 2026-12-06, Step 4: egui panics when the setup modal draws in a `Context` with no pass.  The `frame` of the tests of M1 to M3 never drew a modal.  So `input.rs` draws each frame of the open setup steps between `begin_pass` and `end_pass`.
* 2026-12-06, Step 4: in Chrome 158, "A browser tab" of the new dialog spans rows 349 to 366 of the 1100 by 700 viewport.  The old `TAB_Y` of 362 still hit it, 4 px from its edge.  `TAB_Y` is now 358, its middle.
* 2026-12-06, Step 4: with the stub of an input route through `check`, `an_input_with_voice_processing_says_so` passed, since `check` reads the same settings.  Its first failure used a stub of `set_input` alone.

## Decision log

* 2026-12-06, agent: the trim writes a header of the trimmed frames, and cuts no file.  Reason: each reader takes the smaller of the header and the bytes, and a truncate needs a new write message.
* 2026-12-06, agent: the page times chunk 0 from two `progress` replies, with no new field of the protocol.  Reason: the two test cases need only `c`, and a field needs PROTO-1 work and GPU runs.
* 2026-12-06, agent: M4 keeps `held_frames` at 0 in the case of the parent's test, with a start delay from `c`.  Reason: the hold is silent today, and a delay of about 1 s at 5.4 s chunks costs little.
* 2026-12-06, agent (plan review round 1): the guard of "Go live" stays 1 s.  Reason: the review's model of the test case holds 0 frames with the delay and the guard of 1 s, so a new guard has no test that can fail first.
* 2026-12-06, agent (plan review round 1): the reader checks the automatic start in its idle wait too.  Reason: after the first `stored`, the reader reads each ready block at once and then idles, so a check after fills only starts one chunk late.
* 2026-12-06, agent (plan review round 1): the sink is a concrete `deviceId`, set whenever the context's `sinkId` differs, and the input opens after `setSinkId` resolves.  A rejection undoes the start as a failed pick does.  Reason: a reused output keeps an earlier sink, and "default" follows a later change of the system output.
* 2026-12-06, agent (plan review round 1): without `setSinkId`, the macOS steps keep the system output on the headphones, and send the app that plays the music to the loopback device by its own output setting.  Reason: the stems play on the system output in such a browser.
* 2026-12-06, agent (plan review round 2): the input route comes before the output of the stems (Steps 4 and 5).  Reason: the sink's tests need the route's click and its setup state.
* 2026-12-06, agent (plan review round 2): the app keeps the chosen output's label for the status line, and `LiveOutput::device_name` does not change.  Reason: the health check compares that name with the default device, and a change would open a new output for each song.
* 2026-12-06, agent (plan review round 2): `Finished.frames` is the trimmed frames, and Step 1 runs the M1 demo test in Safari too.  Reason: the trim removes the zeros at the end of the demo test's source, so the lost tail of `holding` can apply (decision 9).
* 2026-12-06, agent (plan review round 1): the trailing zeros count only the kept frames, and the stem header writes run inside the reader's pause.  Reason: frames past the limit are counted but not written, and Chrome refuses a read of a `File` after a later write.
* 2026-12-06, agent: the input route's monitor is always a gain node at 0, also after a failure.  Reason: the system output can be the loopback device, so the capture context needs no `setSinkId`.
* 2026-12-06, agent: the setup steps have no level meter.  Reason: the status row already says "waiting for sound" and warns after 10 s of silence, and a meter needs a second graph before the start.
* 2026-12-06, agent (Step 1): `Finished::frames` is the kept song, and the new `Finished::written` is the frames of the file.  Reason: the end of the job takes the frames written, and the open and the tests take the kept song.
* 2026-12-06, agent (Step 1): the trim applies only when `capture_close` with the final header ends well.  Else the kept song and the link's limit are the frames written.  Reason: a failed close can keep the streaming header, and the decode then reads each byte.
* 2026-12-06, agent (Step 1): the test with no model checks the exact trim from the file's bytes: the last kept frame is sound, and each later frame is zero.  It does not check "5 s within one render quantum".  Reason: the zeros also hold the time from the source's end to the stop, and Chrome can drop the last 256 frames of a source (`listen/holding.rs`).
* 2026-12-06, agent (Step 1): a stem whose header write fails keeps `meta` with no stems, as a stem that does not move does.  Reason: its header would state more frames than the kept song.
* 2026-12-06, agent (Step 1): the kept stems of a growing song do not replace the status when the end came first (`StoredSeparation::of_growing`).  Reason: in a hidden tab, the error of a failed end was lost (Surprises).  The simplest fix keeps the order of `apply_inbox`.
* 2026-12-06, agent (Step 2): the browser test of the delayed start is in `app/src/playback_tests/growing.rs`, under the filter `playback`, not in `listen/web/tests/growing.rs`.  Reason: its harness (`Grown`) runs the reader on planted files, so the test sets the start time and watches each block.
* 2026-12-06, agent (Step 2): before the first `stored`, the estimate takes the edge of one step rounded down to whole blocks (`listen::first_edge`).  At the first `stored`, the link takes the edge of its frames.  Reason: the first `stored` holds one step of stems.
* 2026-12-06, agent (Step 2): `GrowingRow::first_part` holds whole seconds (`listen::starts_in_secs`).  Reason: the row is `Eq`, and the line shows whole seconds.
* 2026-12-06, agent (Step 2): `Link::new` takes the step in frames.  Reason: the link sets the start time in `onmessage`, outside egui frames, where `StemApp` is not at hand.
* 2026-12-06, agent (Step 3): the resolve of the choice "Default" is a pure function, `listen::sink_id`.  Reason: its unit test and its browser test then check the same code, and Step 5 calls it.
* 2026-12-06, agent (Step 3): `is_loopback` and `core_name` ignore case.  Reason: the check then holds if a browser changes the case of a label.
* 2026-12-06, agent (Step 3): `output_check` also refuses an output with no label when its `groupId` is the loopback input's.  It gives `Unknown` for an output with no label otherwise.  Reason: an equal `groupId` that is not empty is the same device, with or without a label.
* 2026-12-06, agent (Step 3): `platform` takes `navigator.userAgentData.platform` when it is not empty.  A name that starts with "mac" is macOS, and one that starts with "win" is Windows.  No browser test reads the platform.  Reason: CI's Chrome runs on Linux, and the pure function has the cases.
* 2026-12-06, agent (Step 3): `devices::settings` gives the voice processing too.  Step 4 makes one function of it for both routes.
* 2026-12-06, agent (team leader, after Step 3): the trim never states fewer frames than the smallest length whose largest file holds the bytes written.  Reason: the page's open refused a capture whose zeros at the end passed about 7.7 times its sound.  The simplest fix trims less, and cuts no file.
* 2026-12-06, agent (fix after Step 3): `fewest_stated_frames` searches with `engine::decode::largest_file` and `song_frames`, and copies no constant.  Reason: the floor then follows any change of the cap.
* 2026-12-06, agent (Step 4): the texts of each route are methods of `Source`, and the tab's constants stay.  The input form of `VOICE_PROCESSING_TEXT` is `INPUT_VOICE_PROCESSING_TEXT`.  Reason: `VOICE_PROCESSING_TEXT` names the tab.
* 2026-12-06, agent (Step 4): the dialog shows each option only when the browser has its route, and `NO_TAB_AUDIO_BEFORE` only with the tab option.  Reason: a browser with one route then shows no option that cannot start.
* 2026-12-06, agent (Step 4): `start_input` checks `Setup::can_start` too, not only the drawn button.  Reason: the refusal then holds for each caller, and the browser test calls the page's start.
* 2026-12-06, agent (Step 4): the browser tests of the input route are in a new file, `app/src/listen/web/tests/input.rs`, under the filter `listen::web::tests::input`.  Reason: they use the spy of `devices.rs` and the helpers of `growing.rs`, which became `pub(super)`.

## Outcomes and retrospective

Not started.

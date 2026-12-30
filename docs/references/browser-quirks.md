# Browser quirks

Behaviour of browsers and libraries that the code works around.  Each entry says where it was seen, when, and what in the code depends on it.

## Safari writes a view's whole buffer to browser storage

Safari 27.0 on macOS 26.7.1 (checked 2026-10-19): `FileSystemWritableFileStream.write(new Uint8Array(16).subarray(4, 8))` writes 16 bytes, not 4; Chrome writes 4.  No matching WebKit bug was found.  A sliced model write once grew a 9 MB write to 18 MB, silently corrupting the file.

* The code: the JavaScript `whole()` helpers in `worker/src/web.rs`, and the one that `st_write` calls in `app/src/store.rs`, copy a partial view before writing; a `Uint8Array::from` made in Rust is already whole.  The tests spy on `write`, since Chrome writes a view correctly.
* A `&[u8]` that Rust gives to JavaScript is a view into the wasm memory.  On 2026-11-11, in Safari 27.2, the test helper `plant_at` of `decoder/src/web/tests.rs` wrote such a view.  Each planted file then held the whole wasm memory, and 6 tests decoded nothing.  A test helper that plants a file writes a copy too.
* Rule: MEM-5.

## Safari does not count WebGPU memory when collecting garbage

Safari's garbage collector is not told how much memory WebGPU objects hold ([WebKit bug 283321](https://bugs.webkit.org/show_bug.cgi?id=283321)), and wgpu's web backend does nothing when a buffer is dropped, so a dropped buffer can stay allocated long enough to push the tab over its memory limit.

* wgpu 30.0.1's web backend does nothing when a buffer, a query set or a texture is dropped ([source](https://docs.rs/crate/wgpu/30.0.1/source/src/backend/webgpu.rs), checked 2026-10-21).
* The code: `GpuBuffer` in `roformer-gpu/src/lib.rs` calls `destroy()` when dropped.
* Rule: MEM-3.

## cpal's Web Audio host never frees a stream's callback

cpal 0.18's Web Audio host keeps a stream's callback in a reference cycle, so anything the callback holds lives as long as the page.

* The code: the output is opened once and keeps only the player slot (`engine/src/slot.rs`); the slot is emptied before a stream is dropped.
* Rule: RT-1.

## Safari reads a stored file as it is when read

Safari reads an OPFS file's contents at the time of each read, not as it was when the file was opened, so a file replaced while being read gives mixed contents.

* The code: the model is built from the bytes that were hashed (`docs/ARCHITECTURE.md`, memory on phones).
* Seen in Safari 27 on 2026-10-26 (review round 3 of M4): a `File` from `getFile()` keeps its old `size`, but reads the bytes on disk now.  A file written again shorter in the same second reads past its new end as zeros, with no error.  Its `lastModified` gives the value on disk now, in whole seconds.  A read after a write in a later second fails with NotFoundError.  Chrome 155 refuses any read after a write (NotReadableError), and gives `lastModified` in milliseconds.
* The code: the worker keeps the size and `lastModified` of the mix file at the open, and compares them with a new `getFile()` after the last chunk (`worker/src/web/mix.rs`).  A write of the same size in the same second stays unseen in Safari (TD-55).

## Safari keeps audio suspended while macOS reports the user idle

Safari leaves every `AudioContext` suspended (time 0) while macOS reports the user idle (`pmset -g assertions` shows `UserIsActive 0`), so audio checks fail on any commit, `main` included (checked 2026-10-19).  See `local-browser-testing.md`.

## Safari's AAC encoder loses the start and gives a whole `ES_Descriptor`

Seen in Safari 27.2 on macOS, on an Apple M2 Pro, on 2026-11-10, with WebCodecs `AudioEncoder` (`mp4a.40.2`, 44,100 Hz, 2 channels, 256,000 bit/s).  The spike is in `plans/completed/m4a-m4.md` ("Facts").  Chrome 157 on the same Mac shows none of the three.

* Safari encodes the first 1024 input frames as silence.  Mediabunny reports the same bug, and pads the input by 1024 frames ([Mediabunny, "Project sync"](https://mediabunny.dev/blog/project-sync)).  The code: the worker puts 2048 frames of silence before the source (`aac::LEAD_IN` in `encoder/src/web/aac.rs`).  The `elst` entry and `iTunSMPB` skip them with the encoder's delay.
* The `decoderConfig.description` of Safari's first output is a whole `ES_Descriptor` with 4-byte descriptor sizes, not the bare AudioSpecificConfig that Chrome gives.  Safari's own `AudioDecoder` refuses that description, and takes the bare config.  The code: `m4a::audio_specific_config` takes the config out of either form.  The worker's probe decodes with the bare config, and the file's `esds` holds it.
* With the default `bitrateMode` (`variable`), Safari gave 72 kbit/s for a target of 256 kbit/s.  With `constant`, it gave 259 kbit/s.  The code: `stem_protocol::encode::AAC_ENCODER` asks for `constant`, so the label "256 kbps" holds.
* Rule: none.  `a_real_aac_decodes_to_the_source` checks the start, the lag and the error in each browser on a Mac.

## Safari gives no `GPUAdapterInfo.subgroupMinSize`

Seen in Safari 27.2 on macOS, on an Apple M2 Pro, on 2026-11-11.  `GPUAdapterInfo.subgroupMinSize` is `undefined`, and wgpu reads it as a number.

* The code: the debug glue of `wasm-bindgen-test-runner` asserts the number, so two GPU tests fail in Safari.  So `web-test` sets `WASM_BINDGEN_NO_DEBUG=1` for the crate run of `stem-worker` in Safari (TD-93), and both pass.  The f16 test then needs the text of the next entry.  The release build has no such assert: `e2e selftest --browser safari` passed on 2026-11-11.
* Rule: VERIFY-1.

## WebKit words a WGSL compile error in its own way

Seen in Safari 27.2 on macOS, on an Apple M2 Pro, on 2026-11-11.  A planted WGSL error gives "Expected a Identifier, but got a {".  Chrome's Tint names a parse error.

* The code: `an_f16_variant_the_browser_rejects_keeps_f32_weights` takes the text of each browser, and still checks that the text names the compile failure (TD-93).
* Rule: VERIFY-1.

## Safari rejects an aborted fetch with its own error

Seen in Safari 27.2 on macOS, on an Apple M2 Pro, on 2026-11-11.  `AbortController.abort(reason)` rejects the `fetch` and the reads of its body with "AbortError: Fetch is aborted", not with `reason`.  Chrome gives `reason`.  This is [WebKit bug 246069](https://bugs.webkit.org/show_bug.cgi?id=246069) (NEW).

* The code: `download_to_opfs` in `worker/src/web.rs` gives the signal's reason when the signal is aborted.  So a stalled download says "no data from the server for 60 s" in each browser (TD-96).
* Rule: none.  `e2e storage` checks the text in each browser.

## Safari gives the size of a stored `File` at its first read

Seen in Safari 27.2 on macOS, on an Apple M2 Pro, on 2026-11-11.  A `File` from `getFile()` of an OPFS file gives its `size` at the first read of `size`, not at `getFile()`.  If the file is removed before that first read, `size` can be 0.  In 3 of 4 runs of the stem worker's tests, it was 0, and the test failed.  When the test read `size` before the removal, the test passed in 5 of 5 runs.  The read of the bytes of a removed file fails with NotFoundError.

* The code: the worker reads the size of the stored model just after `getFile()`, before any other message can remove the file (`init` in `worker/src/web.rs`).  `a_stored_file_removed_after_it_was_opened_is_a_read_error` reads it there too.
* Rule: VERIFY-1.

## Safari sets workgroup memory to zero with one thread

Seen in Safari 27.2 on macOS 27.2.1, on an Apple M2 Pro, on 2026-11-13.  The source is Steps 1, 3, 4, 4b and 5 of `plans/completed/gpu-speed-m3.md`.  WebKit's WGSL compiler sets each `var<workgroup>` to zero at the start of a kernel.  Thread 0 alone does it, byte by byte, then all threads wait at a barrier.  Chrome 157 spreads the stores over the threads of the workgroup.

* The code in WebKit (`main` at `5447ffbd5817eb8a1de9c0540bb8a6fe37db555d`, read on 2026-11-13): `RewriteGlobalVariables::initializeVariables` puts `if (local_invocation_index == 0) { ... }` at the kernel's start.  A `workgroupBarrier()` follows it ([GlobalVariableRewriter.cpp in WebKit's Source/WebGPU/WGSL, lines 2552 to 2594](https://github.com/WebKit/WebKit/blob/5447ffbd5817eb8a1de9c0540bb8a6fe37db555d/Source/WebGPU/WGSL/GlobalVariableRewriter.cpp#L2552-L2594)).  Inside it, a loop calls `__wgslZeroWorkgroupVar` on each element ([lines 2666 to 2786](https://github.com/WebKit/WebKit/blob/5447ffbd5817eb8a1de9c0540bb8a6fe37db555d/Source/WebGPU/WGSL/GlobalVariableRewriter.cpp#L2666-L2786)).  That function writes the element one byte at a time ([MetalFunctionWriter.cpp in WebKit's Source/WebGPU/WGSL/Metal, lines 1081 to 1095](https://github.com/WebKit/WebKit/blob/5447ffbd5817eb8a1de9c0540bb8a6fe37db555d/Source/WebGPU/WGSL/Metal/MetalFunctionWriter.cpp#L1081-L1095)).  No option to turn it off was found (2026-11-13).  Safari 27.2 ships from a release branch, which can differ from `main`.
* The cost: a kernel with 10 KiB of workgroup memory and almost no work took 408 us for 2,064 workgroups in Safari.  In Chrome it took 17.9 us.  Chrome's MSL for `v64`, timed through Metal with WebKit's zero-init put in, was 1.29 times slower at K 256.  With WebKit's clamps too, it was 1.49 times slower.
* The part of `v64`'s loss in Safari at K 256 that the fixed cost for each workgroup explains has four estimates:
  * 64 %: Chrome's MSL timed with WebKit's zero-init and clamps (Step 5.2).  At K 1,024 it is 30 %.
  * 55 %: Step 3's fit of the time for each workgroup.
  * about 34 %: `v64-g4` against `v64` in both browsers at K 256 (Step 4b).  `v64-g4` sets its memory to zero once for 4 tiles.  The estimate assumes that `v64-g4`'s own extra cost is the same in both browsers.  At K 1,024 it is not: Safari 1.34 to 1.35 times `v64`, Chrome 1.25 to 1.27.  At K 256, Safari's time with `v64-g4` did not go down (1.014 to 1.033 times `v64`).  The browser ratio fell because Chrome got about 1.20 times slower.
  * about 26 %: the `wg10k` control (Step 4).  It has almost no work, so it can give less than a real kernel.
* By WebKit's source, the cost grows with the bytes of workgroup memory and the number of workgroups.
* The cost is not linear in the bytes (M4 Step 4, 2026-11-13, Safari 27.2, Chrome 157).  Three controls with almost no work ran at `v64`'s grid of 2,064 workgroups.  Safari took 408 to 414 us with 10 KiB, 113 to 115 us with 6 KiB and 10.7 to 11.3 us with none.  Chrome took 17.8 to 18.2 us, 14.0 to 14.3 us and 6.3 us.  So in Safari, 6 KiB costs 0.257 of the cost of 10 KiB over none, in each of 4 readings.  A linear cost gives 0.6.  In Chrome it is 0.66 to 0.69.  The cause of the curve is not known.
* More work for each byte did not help in Safari.  `v64-g4` took 1.014 to 1.033 times `v64` at K 256, and `v128` took 1.30 to 1.59 times.
* The code here: `v64k8`, a calibration candidate in `TILES` since M4 of `plans/completed/gpu-speed.md`.  It is `v64` with BK 8: 6 KiB of workgroup memory on the same grid, not 10 KiB.  In `?bench` on the M2 Pro, Safari took 0.94 to 0.95 times `v64`'s time on the large products with it.  Chrome took 1.31 to 1.32 times, so Chrome keeps `v64`.
* `r64`, with no workgroup memory, was slower than `v64` on the large products in both browsers: 1.20 to 1.25 times in Safari, 1.93 to 2.55 in Chrome.  It did not land.
* Rule: GPU-1 (the default limits stay).  The WebKit bug text for the maintainer is [webkit-bug-workgroup-zero-init.md](webkit-bug-workgroup-zero-init.md).

## Safari 27.2 runs a kernel with workgroup memory slower than a later WebKit

Seen on 2026-11-19, on an Apple M2 Pro with macOS 27.2.1.  The browsers were Safari 27.2 (WebKit 22625.2.8.11.9), Safari Technology Preview (WebKit 22627.1.8.19.1) and Chrome 157.0.8103.79.  M3 of `plans/completed/gpu-speed.md` found a K loop about 1.35 times slower in Safari, with no cause.  The loss is in the WebKit of Safari 27.2.  The later WebKit of Safari Technology Preview does not have it.

A page compiled the WGSL of each kernel with f16 weights, and timed 100 dispatches for each submission.  The figures are GFLOP/s, the median of 7 rounds:

| Kernel, product | Chrome 157 | Safari Technology Preview | Safari 27.2 |
| - | - | - | - |
| `v64`, 5,456 x 1,536, K 256 | 2,148 | 1,759 | 1,273 |
| `v64k8`, 5,456 x 1,536, K 256 | 1,540 | 1,583 | 1,398 |
| `v64`, 5,456 x 256, K 1,024 | not run | 2,058 | 1,567 |
| `v64k8`, 5,456 x 256, K 1,024 | not run | 1,668 | 1,526 |

* Safari 27.2 takes 1.38 times the time of Safari Technology Preview with `v64` at K 256, and 1.31 times at K 1,024.  With `v64k8` it takes 1.13 and 1.09 times.
* The MSL of Safari Technology Preview has no slow loop.  Timed through Metal directly, it gives 1,710 to 1,740 GFLOP/s with `v64` at K 256.  Chrome's MSL gives 2,106 to 2,108 the same way.  So each MSL runs at its browser's rate.
* The zero-init and the clamps explain the loss of Safari Technology Preview against Chrome.  Its `v64` MSL took 2.51 ms for each dispatch at K 256.  It took 2.06 ms with no zero-init, 2.40 ms with no clamp on the workgroup reads, and 1.95 ms with neither (2,205 GFLOP/s).  With `v64k8` the zero-init costs about 1 %.
* In Safari 27.2, the time grows with the bytes of workgroup memory.  Variants of `v64` with other pads ran on the K 256 product, with 60 dispatches for each submission and 5 rounds.  With a K tile of 8 it took 2.85 ms with 4 KiB, 3.07 ms with 6 KiB and 3.53 ms with 10 KiB.  With a K tile of 16 it took 2.98 ms with 8 KiB, 3.35 ms with 10 KiB and 3.67 ms with 14 KiB.  Safari Technology Preview took 2.88, 2.72 and 3.00 ms, and 2.45, 2.45 and 2.68 ms.  Chrome took 3.06, 2.79 and 2.85 ms, and 2.04, 2.00 and 2.00 ms.
* A K tile of 8 with no pad (4 KiB) is 7 % faster than `v64k8` in Safari 27.2 on this product.  It is slower in the two other browsers.  It is not a kernel of `TILES`.
* The WebKit change that removed the loss was not found.  In [WebKit bug 325378](https://bugs.webkit.org/show_bug.cgi?id=325378), each pipeline from a used shader module gets one more clamp on each array index.  WebKit fixed it on 2026-09-27.  It is not the cause: 8 more pipelines from one module did not make Safari 27.2 slower.
* The MSL of Safari 27.2 was not read: the system Safari gives no dump (`references/local-browser-testing.md`, "The MSL that a browser makes").
* A whole separation (`e2e perf`, the 1-minute song, the same session, the page of `3d2e88d`): Safari 27.2 has a chunk lower quartile of 5.38 s, and 59.3 s for the whole.  Safari Technology Preview has 3.96 s and 3.97 s in 2 runs, and 43.7 s and 43.9 s: 26 % less for each chunk.  Chrome's baseline is 3.43 s.  The Technology Preview runs used a copy of `xtask` in a scratch worktree, which started that browser's own `safaridriver` and asked for the browser name `Safari Technology Preview`.
* Calibration in Safari Technology Preview chose `v64` for the large products (0.95 s against 1.05 s for `v64k8`) and `vfused` (2.30 s for each chunk).  In Safari 27.2 it chose `v64k8` (1.25 s against 1.33 s for `v64`) and `vfused` (3.24 s).  `s64`, with its loop-indexed array, took 1.37 s in Safari Technology Preview and 11.56 s in Safari 27.2.
* A preview is not a release, so the gain is not sure.
* The code: none works around it.  When a Safari release has the later WebKit, `v64` becomes its fastest kernel on the large products.  A stored calibration does not see the new version (TD-108).

## Safari keeps the swap file of each OPFS write stream that closes

Seen in Safari 27.2 on macOS 27.2.1, on an Apple M2 Pro, on 2026-11-14 (Step 3 of `plans/completed/gpu-speed-m51.md`).  Each `createWritable()` makes a `FileSystemWritableStream*` file in `$DARWIN_USER_TEMP_DIR/com.apple.WebKit.Networking+com.apple.Safari/`, where `DARWIN_USER_TEMP_DIR` is the folder of `getconf DARWIN_USER_TEMP_DIR`.  A `close()` keeps it, with the bytes written.  An `abort()` removes it.  The files stayed while Safari ran, and after Safari quit (35,841 files, 176 GB, on 2026-11-14).  The draft bug is `references/webkit-bug-writable-swap-file.md`.

* The code in WebKit (`c526785513`, read on 2026-11-14): `FileSystemStorageHandle::closeWritable` deletes the swap file only for the reason `Aborted`.  Else it copies the swap file onto the stored file, and keeps it ([FileSystemStorageHandle.cpp in WebKit's Source/WebKit/NetworkProcess/storage, lines 297 to 321](https://github.com/WebKit/WebKit/blob/c526785513/Source/WebKit/NetworkProcess/storage/FileSystemStorageHandle.cpp#L297-L321)).
* The cost for each use of the app before M5.1: 349.5 MB for each model save.  Each song open cost the bytes of the dropped files, and each save the bytes of the save file.  After M5.1, only the page's small files leak: 327 bytes for a song open in `e2e smoke` (M5.1, Step 5d).
* The code: the stem worker writes the model and `matmul_kernels` through a sync access handle (`write_file` in `worker/src/web.rs`), which writes in place.  The decode worker, the stem worker's stem writes and the encode worker use sync access handles too.  The page's main thread has no sync access handle.  So the page sends its song-sized files to the write worker (`writer/`, `app::writer`, decision 0032), which writes them through sync access handles.  Its small files (`meta`, `current`) stay on write streams, and still leak, about 0.3 KB for each song open (TD-103).
* Each WebDriver session also leaves one empty `BlobRegistryFiles-*` folder there.  `NetworkSessionCocoa` makes it for each network session that is not ephemeral ([NetworkSessionCocoa.mm in WebKit's Source/WebKit/NetworkProcess/cocoa, line 1163](https://github.com/WebKit/WebKit/blob/c526785513/Source/WebKit/NetworkProcess/cocoa/NetworkSessionCocoa.mm#L1163)).
* Rule: none.  Each Safari `e2e` and `web-test` run prints what it left (`references/local-browser-testing.md`).  `the_model_writes_open_no_write_stream` checks that the model writes open no write stream.

## Chrome captures a tab's audio, and mutes the tab; Safari gives no tab audio

Seen in Chrome 158.0.8127.88 on macOS 27.2, on an Apple M2 Pro, on 2026-11-28 (M0 of `plans/completed/listen-along.md`).  A probe page called `getDisplayMedia` with `suppressLocalAudioPlayback: true` and `echoCancellation`, `autoGainControl` and `noiseSuppression` false.  The maintainer picked the tab of a web music player.

* The track gives the player's sound, not silence: 16.6 s of sound in a capture of 16.6 s, and the two channels differ.  The maintainer heard the song through the probe page.
* `getSettings()` gives `sampleRate` 44100, `channelCount` 2, the three kinds of processing false and `suppressLocalAudioPlayback` true.  The captured tab went quiet.
* Peaks reach +1.5 dBFS, so the samples go above 1.0.
* Before the song starts, the track gives exact zeros (2.3 s in one run).
* `getSupportedConstraints()` names `restrictOwnAudio`, and `AudioContext` has `setSinkId`.
* `getDisplayMedia` needs a video track: a call with `video: false` fails with `TypeError` ([Screen Capture](https://www.w3.org/TR/screen-capture/)).
* Safari 27.2 shares a screen or a window, with no tab audio ([WebKit bug 186294](https://bugs.webkit.org/show_bug.cgi?id=186294)).
* So `getDisplayMedia` alone does not show that a browser shares a tab's sound.  The page offers the tab route only when `getSupportedConstraints().suppressLocalAudioPlayback` is true (`listen::web::has_tab_route`, finding 3-10 of review round 3 of M4).  The constraint is a proxy: it mutes a captured tab, so only a browser that captures a tab's sound needs it.  MDN marks it "Limited availability" ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/MediaTrackConstraints/suppressLocalAudioPlayback), read on 2026-12-06).  Chrome 158 supports it (above).  In Safari 27.2 on macOS 27.2.1, on an Apple M2 Pro (2026-12-06), the probe gave no tab route.  `getDisplayMedia` was present, and `suppressLocalAudioPlayback` was `undefined`.  `the_tab_route_needs_the_constraint_of_tab_sound` logs both parts, so a run with `--nocapture` shows them (TD-96's command).  On the same day, the maintainer saw "An input device" and no "A browser tab" in Safari by hand.  A browser that passes the probe and shares no sound still gets `NO_AUDIO_TEXT`.  The page never reads the browser's name.
* Under WebDriver, in headless Chrome 158 on macOS 27.2 (M1, 2026-11-28), `--auto-select-tab-capture-source-by-title` picked a tab with its sound.  The stream had an audio track with `suppressLocalAudioPlayback` true, and the tab's sound.  The page stopped the video track after the pick, and the audio track went on.  The capture also raised the macOS prompt to allow "Google Chrome" "Screen & System Audio Recording", which a person must answer.  So on macOS no automated check runs the tab route (TD-109).  CI's Chrome on Linux runs it with no prompt: CI run 46124534141 passed the whole tab route.
* Chromium's access check for `getDisplayMedia` on macOS asks for the system permission only for a screen, or a window with no window id.  The check is `NeedsSystemScreenCapturePermission` in [system_media_capture_permissions_mac.mm](https://chromium.googlesource.com/chromium/src/+/main/chrome/browser/media/webrtc/system_media_capture_permissions_mac.mm), called from `OnDisplaySurfaceSelected` in [display_media_access_handler.cc](https://chromium.googlesource.com/chromium/src/+/main/chrome/browser/media/webrtc/display_media_access_handler.cc) (read on 2026-11-28).  A tab is not in that list.  Whether the picker's lists of windows and screens raise the prompt for a user who shares a tab was not found.
* The code: `app/src/listen/web.rs` asks for these settings, stops the video track, and reads the audio track's settings (`check`).  `e2e capture` tries the tab route off macOS, and fails without it under `STEMYLA_REQUIRE=tab-capture`.  On macOS it replaces `getDisplayMedia` with Chrome's fake input device (`xtask/e2e/capture_fake.js`).
* Rule: none.

## Chrome's audio track between two audio contexts is bit for bit, but not at its start and end

Seen in Chrome 158.0.8127.88 on macOS 27.2, on an Apple M2 Pro, on 2026-11-28 (Step 3 of `plans/completed/listen-along-m1.md`).  A `MediaStreamAudioDestinationNode` of one `AudioContext` at 44,100 Hz fed a `MediaStreamAudioSourceNode` of another at 44,100 Hz.

* The samples arrive bit for bit.
* In its first 2,646 frames, the track repeated or dropped part of a chunk of 10 ms (441 frames), in each of 5 runs.  Then it kept one alignment to the end.
* The last 256 frames of the source did not arrive: the track gave silence there, in each of 5 runs.
* Under load, Chrome moved the alignment once more, at frame 7,938, from shift 370.  Another browser run ran on the Mac then (review round 2 of M1).  The next two bullets show that load is not needed.
* Chrome 158.0.8127.108 on the same Mac, on 2026-12-08, with no other load: a capture of a constant source held one chunk of 441 silent frames, at frame 7,938 or 8,308.  It did so in 4 of 5 runs of `peaks_above_full_scale_stay`.  Each other frame after frame 4,410 was the source.
* `a_capture_keeps_the_demo_song_bit_for_bit` in the same Chrome, with no other load, in 8 of 8 runs: a glitch spoiled 441 frames.  Then the alignment moved by 441 frames, from shift 370 to -71 in 6 runs.  So the track put in one chunk, as `holding` allows.
* Safari on CI's macOS runner, in runs 46109890366 and 46130399204, at shift 0: 1,584 frames differed, from 2,025 frames before the end of the source.  The last 441 frames of the source matched again.
* Safari on CI's macOS runner, in run 46141913726, at shift 0: the last 2,025 frames of the source differed.  So each span in Safari started 2,025 frames before the end, and 2,025 is the most frames that differed.
* The code: `a_capture_keeps_the_demo_song_bit_for_bit` checks bit for bit from frame 4,410 to the last 2,205 frames of the source, through `holding` (`app/src/listen/holding.rs`).  It allows one new alignment after a glitch of at most 882 frames.  The new alignment moves the shift, as each measured glitch did, and uses no frame of the last 2,205 frames.  In the last 2,205 frames, only the length counts: the capture can lack at most 2,025 frames of the source, the most that a run gave.  Each browser changes those frames in its own way, so no frame there or after the source is compared.
* `peaks_above_full_scale_stay` allows the same glitch.  From frame 4,410 to 8,820, each frame is the peak, but for one span of silence of at most 882 frames.
* Rule: VERIFY-1.

## Chrome's fake input device cannot read its file in the sandboxed audio service

Seen in Chrome 158.0.8127.88 on macOS 27.2, on an Apple M2 Pro, on 2026-11-28 (Step 5 of `plans/completed/listen-along-m1.md`).  With `--use-fake-device-for-media-stream` and `--use-file-for-fake-audio-capture=<wav>`, the track gave exact zeros, for a file in the repo's `target/` and in the temporary folder.  With no file, it gave Chrome's beep.  With `--disable-features=AudioServiceOutOfProcess`, it played the file.

* The code: `e2e capture` passes that flag, and writes the device's 16-bit WAV in the temporary folder, which macOS does not guard (`xtask/src/e2e/capture.rs`).
* Rule: none.

## Chrome's fake devices have their own labels, with no "Default - "

Seen in Chrome 158 on macOS 27.2, on an Apple M2 Pro, on 2026-12-06 (Step 6 of `plans/completed/listen-along-m4.md`).  With `--use-fake-device-for-media-stream` and the permission, `enumerateDevices` gave these labels in this order:

* Inputs: "Fake Default Audio Input", "Fake Audio Input 1" and "Fake Audio Input 2".
* A camera: "fake_device_0".
* Outputs: "Fake Default Audio Output", "Fake Audio Output 1" and "Fake Audio Output 2".

The label of the default entry does not start with "Default - ", as a real device's does.  No fake label names a loopback driver.  So the setup steps select the default input, and the check of the output gives `Fine`.

* The code: `e2e capture-input` logs the list, and checks that the input route starts with a fine output (`xtask/src/e2e/capture.rs`).
* Rule: none.

## Chrome chooses the output of an `AudioContext`; Safari cannot

Read on 2026-12-06, for M4 of `plans/completed/listen-along.md`.  `AudioContext.setSinkId` is in Chrome 110 and later ([Chrome blog](https://developer.chrome.com/blog/audiocontext-setsinkid)).  A device other than the default needs the permission of `getUserMedia` first ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/AudioContext/setSinkId)).  Can I use lists no support in Safari ([caniuse](https://caniuse.com/mdn-api_audiocontext_setsinkid)).  `enumerateDevices` gives labels only after a permission ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/MediaDevices/enumerateDevices)).  Two devices with the same `groupId` belong to the same physical device ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/MediaDeviceInfo/groupId)).

* The entry of the system's default output has the `deviceId` "default".  Its label names the real device, with "Default - " at its start.  No run on this Mac measured that label for a real device.  The automated runs use Chrome's fake devices (above), and no automated run meets a real loopback driver (TD-118).  So `listen::core_name` removes "Default - " and "Communications - " in any case.  The check also compares the `groupId`.
* On Windows, Chrome also lists an entry with the `deviceId` "communications" ([Chromium source](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/media/audio/audio_device_description.cc), read on 2026-12-06).  It follows the system's communications device, so it is not a concrete device.  `listen::sink_id` never takes it, and the output choice does not list it.  Chrome localises the words "Default" and "Communications" of the labels, so the `groupId` check matters.
* A sink of "default" follows a later change of the system output.  So the page sets a concrete `deviceId` (`listen::sink_id`).  First it is a device with an equal core name and an equal `groupId` that is not empty.  Then it is a device with an equal core name.  Then it is the first device of the default entry's `groupId`, for a label in another language.  A `groupId` can hold two endpoints, such as speakers and a digital output (finding 3-1 of review round 3 of M4).
* Safari 27.2 on macOS 27.2.1, on an Apple M2 Pro, lists an `audiooutput` entry "default" whose label names the system output.  On 2026-12-06 the maintainer's run logged `listen: input Some("BlackHole 2ch"), output Some("Default - BlackHole 2ch"), check Refuse`, while the system output was BlackHole 2ch.
* The code: `app/src/listen/devices.rs` checks `"setSinkId" in AudioContext.prototype`, and sets the sink of the live output (`StemApp::set_sink`).  Without it, the stems of an input capture do not play while it grows, and the page does not refuse the start (`listen::live_stems`, the maintainer's decision in review round 3 of M4).  The setup steps say `NO_SINK_TEXT`.
* Rule: none.

## Safari refuses `getUserMedia` for audio while the audio session is "playback"

Seen in Safari 27.2 on macOS 27.2.1, on an Apple M2 Pro, on 2026-12-06, by the maintainer, with BlackHole 2ch (finding 1-44 of review round 1 of M4 of `plans/completed/listen-along.md`).  `app/index.html` sets `navigator.audioSession.type` to "playback", for the Silent Mode of an iPhone.  Then "An input device" failed with "InvalidStateError: AudioSession category is not compatible with audio capture".  The W3C Audio Session draft gives the type "play-and-record" to a page that records ([Audio Session](https://w3c.github.io/audio-session/), Editor's Draft of 13 November 2024, read on 2026-12-06).  Chrome 158 on the same Mac has no `navigator.audioSession`.  A probe test of a `web-test` run on 2026-12-06 gave `"audioSession" in navigator` = `false`.

* The maintainer's runs of build 22bf9a6 in Safari 27.2 on macOS 27.2.1, on an Apple M2 Pro, on 2026-12-06, with BlackHole 2ch:
  * With the system output off BlackHole, "Start listening" opened the input, with no `InvalidStateError`.  The capture said "Listening to the input: waiting for sound…", then the silence warning.
  * A whole run: "Start listening" opened the input, and music played into BlackHole for about 15 s.  "Stop listening" ended the capture, and the capture opened as a kept song and separated.
* The code: `app/src/listen/devices.rs` sets "play-and-record" before each `getUserMedia` of the input route.  It sets "playback" again after the device list, after a failed open, and when the capture stops (`devices::release`).  While an input holds the session, the `pageshow` handler of `app/index.html` sets "play-and-record" again.  A page with no `navigator.audioSession` changes nothing.
* The hold branch of the `pageshow` handler writes "play-and-record" with no "auto" before it.  No source shows that WebKit applies a write of the same value again.  No source shows that a write of "auto" during a live capture keeps the capture.  So the handler does not risk the capture.  The gap: the real session can fall back while the attribute still reads "play-and-record", for example after a restart of the GPU process.  No check covers that case (TD-121, finding 3-5 of review round 3 of M4).
* The tests: `the_input_route_asks_for_play_and_record_then_gives_playback_back`, `a_refused_input_gives_playback_back_and_says_what_to_do`, `with_no_audio_session_the_input_route_changes_nothing` and `a_pageshow_while_an_input_is_open_keeps_play_and_record`, with a stub `navigator.audioSession`.  `the_stop_of_an_input_capture_gives_playback_back` needs a running audio context, so in Safari it skips (TD-96).
* Rule: none.

## A worker reads a file that another worker writes through sync access handles

Seen in Chrome 158.0.8127.88 and Safari 27.2 on macOS 27.2, on an Apple M2 Pro, on 2026-11-29 (Step 1 of `plans/completed/listen-along-m2.md`).  No source settles whether `getFile()` fails while another worker holds a sync access handle.  MDN and a web-platform test show only that a second handle and a writable stream are refused ([createSyncAccessHandle](https://developer.mozilla.org/en-US/docs/Web/API/FileSystemFileHandle/createSyncAccessHandle), [WPT lock test](https://chromium.googlesource.com/external/w3c/web-platform-tests/+/refs/tags/merge_pr_40590/fs/FileSystemFileHandle-sync-access-handle-writable-lock.https.tentative.worker.js), read on 2026-11-29).  So a test measured it.

* A second worker, from a Blob URL, wrote a 44-byte header and 100 blocks of 352,800 bytes, one every 20 ms.  For each block, it opened a sync access handle, wrote after the bytes so far, flushed and closed it.  After each block, the first worker got a new `File` with `getFile()`, and read the new span with `FileReaderSync`.
* In 3 runs in each browser: 0 failed writes, 0 failed `getFile()` calls and 0 failed reads.  Each span read on its first try, with the bytes written.
* A second case kept one sync access handle open for all 100 blocks, and closed it at the end.  The counts were the same in each browser: `getFile()` and the reads do not wait for the handle, and give the bytes flushed so far.
* A dedicated worker can start a second worker in both browsers.
* The reads in these runs seldom met a write in flight, since the second worker waits 20 ms after each block.  Chrome refuses a read of a `File` after a later write (NotReadableError, above).  So a reader of a growing file still tries a span again with a new `File`.
* The code: `CaptureMix` (`worker/src/web/mix.rs`) reads the capture file as it grows, with at most `CAPTURE_TRIES` (2) tries for each span, each with a new `File` (`worker/src/web/capture.rs`).  `worker/src/web/tests/growing.rs` holds the measure.
* With no flush (Step 2 of `plans/completed/listen-along-m3.md`, 2026-11-29, Chrome 158.0.8127.88 and Safari 27.2).  `StemWriter` wrote 20 segments of 29,440 frames to six `.part` files, with no flush.  After each segment, a second worker got a new `File` and read the segment's bytes with `Blob.slice().arrayBuffer()`, as the page's reader does.  In 3 runs in each browser, each of the 120 reads gave the bytes written.  So a write through a sync access handle is seen by `getFile()` before a flush.  `StemWriter` flushes only at the end.  The test is `a_part_file_reads_with_its_bytes_after_each_segment_with_no_flush`.
* Rule: none.

## A folder whose file has an open sync access handle is not removed

Seen in Chrome 158.0.8127.88 and Safari 27.2 on macOS 27.2, on an Apple M2 Pro, on 2026-11-29 (Step 4 of `plans/completed/listen-along-m2.md`).  A worker held a sync access handle on each of six files in `sessions/<id>/stems/`.  A recursive `removeEntry` of `sessions/<id>` then failed with NoModificationAllowedError in both browsers.  It removed nothing: the folder, the capture file in `src/` and the six files stayed, and a later write through each handle succeeded.

* An open write stream (`createWritable`) of a file has the same effect.  Seen in Chrome 158 and Safari 27.2 on macOS 27.2, on an Apple silicon Mac, on 2026-12-10: with a stream open on one file of a session folder, a recursive `removeEntry` of the storage root failed with NoModificationAllowedError and removed nothing.  After the stream was aborted, the removal worked.  `the_clear_ends_each_open_stream_of_the_fake_writer` in `app/src/store.rs` asserts both results.
* A file that a write makes in a folder during its recursive removal fails the removal too.  Seen in Chrome 158.0.8127.108 on macOS 27.2.1, on an Apple silicon Mac, on 2026-12-10.  A write of `sessions/current` started as the removal of `sessions` started.  The removal failed with InvalidModificationError.  It removed each session folder, and left `sessions` with the new file.  `the_clear_waits_for_the_write_of_the_current_session` in `app/src/store.rs` failed with this result when the clear did not wait for the write.
* The code: a forget or a reset in another tab of the app fails while a separation writes its stems (TD-112).  `a_removal_of_the_session_while_the_stems_are_written_removes_nothing` in `worker/src/web/tests/capture.rs` asserts this result.
* Rule: none.

## Safari drops a property on `navigator.mediaDevices` or a track when no script holds it

Seen in CI's `browser tests (macOS)` job on 2026-12-07: run 47811229538, and attempts 2 and 3 of run 47926380112.  Seen again in Safari 27.2 on macOS 27.2.1, on an Apple M2 Pro, on 2026-12-08.  A test replaced `getUserMedia` on `navigator.mediaDevices` with a spy.  Some input tests then got "OverconstrainedError: Invalid constraint" from the real `getUserMedia`, for the spy's device id.  A different test failed in each run.

* The cause: WebKit can collect the JS wrapper of `navigator.mediaDevices` while its C++ object lives on.  `MediaDevices::virtualHasPendingActivity()` is true only while the object has a `devicechange` listener ([MediaDevices.cpp](https://github.com/WebKit/WebKit/blob/main/Source/WebCore/Modules/mediastream/MediaDevices.cpp), read on 2026-12-08).  The next read of `navigator.mediaDevices` makes a new wrapper, with no property that a script added.  [WebKit bug 226898](https://bugs.webkit.org/show_bug.cgi?id=226898) shows the same for `navigator.xr`.
* A track's wrapper is the same: `MediaStreamTrack::virtualHasPendingActivity()` needs a listener or a keeper.  A script that holds the stream does not keep the wrapper of its track.  The `Navigator` wrapper stays: `Navigator.idl` has `GenerateIsReachable=ReachableFromDOMWindow`.
* The code: each spy in `app/src/listen/web/tests/devices.rs` holds the objects whose methods it replaces.  `dv_spy` holds `navigator.mediaDevices`, `dv_spy_open` holds each opened track, and `sc_spy` holds `navigator.mediaDevices`.  The app adds no property to `navigator.mediaDevices` or to a track.
* The tests: `the_device_spy_stays_through_garbage_collections` and `the_constraints_spy_stays_through_garbage_collections` make garbage until 5 collections.  Each runs one spy only, so no other hold keeps its wrapper.  Safari runs on 2026-12-08:
  * With each hold, both tests passed in 3 of 3 runs.  They passed in Chrome 158 too.
  * With no hold of `navigator.mediaDevices` in `dv_spy`, the spy of `getUserMedia` was gone in 3 of 3 runs.
  * With no hold of the track, the track's `getSettings` was the real one in 3 of 3 runs.
  * With no hold in `sc_spy`, the spy of `getSupportedConstraints` was gone in 3 of 3 runs.
* Rule: none.

## iOS Safari opens the keyboard only for a focus in a click

Seen on an iPhone, iOS Safari, 2026-12-07, by the maintainer, on the published site at 2f2ee9a.  iOS Safari opens the keyboard only for a `focus()` inside a user gesture ([WebKit bug 195884](https://bugs.webkit.org/show_bug.cgi?id=195884)).  The maintainer's console tests gave these results:

* A focus of eframe's text agent from a frame, after the tap of "Rename…", moved the focus to the agent.  No keyboard showed.
* eframe 0.36.2 calls `preventDefault` on each touch's start and end.  It focuses the agent again inside the tap on the field: in `pointerup`, and in `touchend` (blur, then focus).  No keyboard showed.
* A capture listener stopped eframe's `touchend`, so the default stayed, and focused the agent in `touchend`.  No keyboard showed.
* With eframe's `touchstart` and `touchend` stopped, iOS sent its own `click` to the canvas.  A capture `click` listener focused the agent: the keyboard showed on one tap of "Rename…".  A tap on the field showed it too.  The record does not say which element held that listener.  The app puts it on the canvas's parent, `<body>`.  On the maintainer's iPhone check of 68a1e01 (2026-12-07), one tap on "Rename…" showed the keyboard, so the click reaches it.
* At the `touchend` and the `click` of the tap of "Rename…", egui had not yet focused the field.  The dialog's `request_focus` applies in a later frame.  So the `click` listener does not read `document.activeElement`.
* A touch whose start and end keep their default also gives the browser's mouse events: `mousemove`, `mousedown`, `mouseup`, then `click`, at the tap's point.  Seen in headless Chrome with touch emulation (`Input.dispatchTouchEvent` of the DevTools protocol) on 2026-12-07, and as the [Touch Events spec](https://www.w3.org/TR/touch-events/#mouse-events) says.  A canceled start or end gives none of them.  eframe sends the `mousemove` to egui as `PointerMoved`, after the touch's `PointerGone`.
* In Chrome 158's emulation of a phone (`xtask e2e touch`, 2026-12-07), the page as on `main` at eff087e cancelled each touch's start and end, and no `click` came.  A pinch still zoomed the whole page there.  With the canvas CSS of TD-125, a pinch does not zoom it.
* At a pixel ratio of 3, that emulation gave the canvas a backing store of its CSS size (390 by 844).  egui then laid out a screen a third that size and drew it three times as large, so a touch hit the wrong widget.  `e2e touch` emulates a pixel ratio of 1.
* The code: `prevent_default_of` (`app/src/lib.rs`) keeps the default of a touch's start and end, so iOS sends its `click`.  `focus_agent_on_click` focuses the agent at each `click` while the rename dialog is open.  `drop_tap_mouse_moves` drops the `PointerMoved` of the tap's `mousemove`, so the tapped widget does not stay hovered.  The CSS of the canvas in `app/index.html` stops the page's pan, zoom, text selection, callout and tap highlight (TD-125).
* The tests: `the_page_options_keep_a_touch_default_and_the_app_flag_drives_the_click`, `the_keyboard_flag_follows_the_rename_dialog`, `a_click_focuses_the_text_agent_only_while_the_keyboard_flag_is_on`, `a_click_focuses_no_element_after_the_canvas_but_an_input` and `the_click_listener_runs_before_the_canvas_can_stop_the_click` in `app/src/rename_tests.rs`.  `the_mouse_move_of_a_tap_is_dropped`, `the_mouse_move_in_the_input_of_the_tap_end_is_dropped`, `a_touch_start_keeps_the_moves_of_its_drag` and `the_app_drops_the_mouse_move_of_a_tap` in `app/src/lib.rs`.  `xtask e2e touch` on the built page, in Chrome's emulation of a phone.  A synthetic click is not a user gesture, so only an iPhone shows the keyboard (TD-125).
* Rule: none.

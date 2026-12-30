# Faster encodes of stems

Make the encodes of an extension of the page (`app::extension::Host::encode`) faster, and the saves of the Save menu with them.  Branch: `faster-encodes`, one PR.

## Purpose

An extension of the page that encodes all six stems of a long song waits for minutes.  One measurement gave about 275 s for six FLAC stems of a 22-minute song, on an M2 Pro in Chrome 159.  That is about 46 s for each stem, or 29 times real time, with about 16 % of the CPU in use.  After this work, the same six encodes take at most half of that time, with the same samples.  One encode takes at most 1 MiB more memory than now, also on a phone.

## Context and orientation

The steps of one encode today:

1. `app/src/encodes.rs` holds a queue.  One task (`run`) takes one order at a time.
2. `write_wav` writes the lane as a 16-bit WAV to `saves/`, on the page's main thread.  It works in slices of 4 ms to 16 ms (`app/src/save_task.rs`), and the write worker writes the file.
3. The page sends `Encode::Stored` to the one stem worker, and waits for its reply.  The worker does nothing for the encodes during step 2, and the page prepares nothing during step 4.
4. `flac_into` in `worker/src/web/encode.rs` reads 4096 frames (16 KB) with `FileReaderSync`, encodes one FLAC frame, and awaits its write.  For 22 minutes, that is about 14,200 reads and as many writes.

Facts of the build, read on 2026-12-29:

* The wasm32 target of the pinned Rust does not turn on `simd128` (`rustc --print cfg`), and no file of the repo does.
* The profile `web-release` keeps `opt-level` 3.  Then `app/index.html` runs `wasm-opt` with `z`, which optimises for size, on each of the four modules.
* `flacenc` 0.5.1 has its own SIMD only on nightly Rust.  On stable, parts of it use arrays in the shape of SIMD lanes, which LLVM can turn into `simd128` code.
* The autocorrelation of the LPC step has no such arrays (`weighted_auto_correlation_nosimd`).  Its inner loop calls `mul_add` for each sample and each lag.  wasm32 has no instruction for it, so each call is probably a call of a software `fma`.  `simd128` does not change that.
* That gives about 180,000 calls for each FLAC frame (4096 samples, 11 lags at most, 4 channel forms), or 2.6 billion for each stem of 22 minutes.  So it is the first suspect.  An arm64 CPU has the instruction, so a native profile does not show the cost.
* `flac_into` uses the default configuration of `flacenc`: LPC order 10 and the fixed predictors.  It always encodes the left, right, mid and side forms.  The stereo settings filter only the last choice, so they save no time.

The stem files of a session are 16-bit WAVs too (decision 0016).  So step 2 copies data that browser storage often holds already.  The worker takes a WAV only from `saves/`, and removes it at the end.  A read of the stem file itself would change what a message may ask, so it needs the maintainer's choice.

## Decisions for the maintainer

None is open before M1.  M1 brings one of these only if the numbers support it:

* A new or changed dependency, such as another FLAC encoder, or `flacenc` with a product and a sum in place of `mul_add`.
* A change of the wire format or of its meaning, such as an encode straight from the stem file.
* A loss of old browsers.  A module with `simd128` does not start in a browser without it, such as Safari before 16.4 ([WebKit](https://webkit.org/blog/13966/webkit-features-in-safari-16-4/)).  A flag in Cargo's config reaches the app and its three workers.  M1 finds out if the flag can stay on the stem worker, and if Trunk's `wasm-opt` accepts the module.

On 2026-12-30, the maintainer chose the plain `fma`, and then a worker crate of its own for the encodes (M3).

## Plan of work

### M1: measure, then choose

The measurement code is not committed.  It is a patch in a detached worktree in a scratch folder, `<scratch>`, with its own `target/`.

The song has six stems of real music that the app separated, repeated to 22 minutes.  They are planted as a session of 16-bit WAV files, and stay out of the repo (ASSET-1).  The `synth` demo song does not fit: it has five stems, one with no side channel, and digital silence, which the encoder skips.  A song of 3 minutes checks that the time grows with the length.

1. The split.
   * A `performance.now()` around each part adds up the time of the reads, the conversion with the MD5, the encoder, the frame writer and the output writes.  The run logs the cost of the clock and its smallest step.
   * A run with no inner clocks shows that the clocks do not change the total.
   * A CPU profile in Chrome, of a build that keeps the function names, splits the encoder.  A run with `use_lpc` off checks the cost of the LPC step.
   * The page logs the time of `write_wav` and its longest slice.
2. The single encode.  Each change alone against the base, then the best ones together:
   * `wasm-opt` with `3` in place of `z`, for the stem worker;
   * `simd128`;
   * reads and writes of 4 and 16 FLAC frames.  Each write stays a whole array (MEM-5);
   * a read of the WAV through a sync access handle, in place of `FileReaderSync`;
   * `flacenc`: LPC order 8 and 6, and no fixed predictors;
   * a scratch copy of `flacenc` with a product and a sum in place of `mul_add`, to know what that is worth.
3. The queue, from the simplest change up:
   * the page writes the next WAV while the worker encodes the last one, with no more workers;
   * two encodes at once, then three, each in its own worker, on top of the best single encode.  The maintainer asked for this measurement in any case (2026-12-30).
4. For two and three encodes at once, also the memory of the tab, the peak of browser storage, and the underruns while a stored song plays.  Each encode holds its own WAV (233 MB for 22 minutes) beside its output.
5. For each case: the time of six stems, the CPU use, the size of the files, the size of the module, and the WebAssembly memory of each worker.  An AAC and an MP3 encode run once on the base and once on the choice.

Method: Chrome 159 on the M2 Pro, with no other heavy work.  The base and the head alternate (base, head, head, base), and each figure is a median with its spread.  A gain counts only when it is more than the spread.  An encoder-only module in Node, which has V8 too, sorts the cases of the encoder first.  Chrome confirms the chosen ones.

The rule of the choice: take the simplest set that gives at least a factor of 2.  A change of build settings is simpler than a change of a loop, which is simpler than a change of the queue.  More workers come last, but their figures are in the report in any case.  Leave out a change that gives less than 5 %.

The report of M1 gives the choice as a table, with one row for each of these: the single encode made faster, two encodes at once, and three at once.  Each row has the figures of steps 4 and 5.  The count stays one on a phone (MEM-4), and one with no browser storage.

The risks that the choice must answer:

* The next WAV with no more workers: a song in memory then keeps the samples of a lane while another one encodes (MEM-4).  The rule there stays one order at a time, so it needs no phone detection.
* More workers: `Encoder` keeps one waiting encode, so a second one replaces it.  The page answers `alive` with `Init`, which loads a stored model and opens the GPU, so an encode worker must not get it.  The page has no phone detection.  All WAVs go through one write worker, which the saves use too.
* A build setting: it changes the CPU part of a separation too, so the perf gate must run.

Acceptance: the tables are in "Surprises and discoveries", and the choice is in the Decision log.  The parts of the split add up to at least 90 % of the time of an encode.

### M2: the choice, in the app

Implement the choice, each part as its own commit, with a test that fails first on an assert.  Which tests apply depends on the choice:

* A build setting: a check over the built module, such as "the stem worker's module has a SIMD instruction".
* A batch of reads or writes: the present tests of whole arrays and of flat memory, with the new sizes.
* The queue: tests with a fake worker.  They show the most encodes at once, an answer for each call, and that a failed or dropped encode does not stop another one.  They also show one order at a time for a song with samples in memory.  With more workers, they show one encode at a time on a phone.

Acceptance, on the M2 Pro in Chrome, each against `main` in the same session:

| Figure | Limit |
| - | - |
| Time of six FLAC stems of 22 minutes | at most 50 % of `main` |
| Time of an MP3 and of an AAC encode | at most 105 % of `main` |
| Size of the FLAC files, in total | at most 101 % of `main` |
| Growth of WebAssembly memory in one FLAC encode of 22 minutes | at most 1 MiB more than of 1 minute, and at most 1 MiB more than on `main` |
| Memory with more than one encode, on a desktop | at most 100 MB more than `main`, for all workers |
| Encodes at once on a phone, or with samples in memory | 1 |
| Longest slice of the page's task | at most 35 ms (the present bound of `e2e save`) |
| Underruns while a stored song plays during the six encodes | 0 |

Each FLAC decodes to the same samples as its WAV, bit for bit.

### M3: a worker crate of its own for the encodes

The maintainer chose this on 2026-12-30.  The plain `fma` holds for a whole WebAssembly module.  In the stem worker, it would hold for the separation too.  In a module that only encodes, it reaches only the encodes.

The crate is `encoder/`, package `encode-worker`, built by Trunk as `decoder/` and `writer/` are.

What moves, with its tests:

* `encode.rs` and `aac.rs` go from `worker/src/web/` to `encoder/src/web/`.  So all four formats go: FLAC, ALAC, AAC and MP3.
* `flacenc`, `rusty_mp3` and `m4a` go from the dependencies of `stem-worker` to those of `encode-worker`.  No crate is new.
* `Encoder` and `EncodeWorker` go from `app/src/separator.rs` to `app/src/encode_worker.rs`.
* The stem worker keeps none of it, so its `fma` is Rust's own.

What the workers share goes to a new module of `stem-protocol`, `browser`: `js_text`, `blob_range`, the open of a file by its path and `wasm_bytes`.  `pcm16` goes to the root of the crate, so it has a native test.  `stem-protocol` is the one crate that LAYER-1 lets the two sides share, and no code is in two workers.  The copies of `js_text` in `decoder/` and `app/` go too.

Layers (LAYER-1): `encode-worker` is a shell on the page side.  It depends on `m4a` and `stem-protocol`.  `stem-worker` drops `m4a`.

Messages (PROTO-1): a new module `stem_protocol::encode` has `EncodeRequest` and `EncodeReply`.

* The four requests and their four replies keep their fields.  They leave `Request` and `Reply`, so the type system refuses an encode for the stem worker.
* The worker says `encode-alive` once it listens.  It sends `encode-log` and `encode-error`.
* No `init` and no settings go to it.

When a worker starts and ends.  `Encodes` owns the first encode worker, for the Save menu and for the queue:

* It starts when a song shows, since only then a person can save.  So its script is in memory before the first save, which must also work with no network, or after a new publish removed the files of this build.  A page with no song holds no encode worker.
* It then stays, but not after an MP3.  An MP3 leaves its memory in the worker for good (TD-59).  Until now, a later separation used that memory again, since both ran in the stem worker.  In two workers, the two would add up, which matters on a phone (MEM-4).  So the page replaces the worker once an MP3 ran in it, no encode runs in it and no order waits.  It starts the new one first, and drops the old one when the new one listens.  If the new one does not start, the old one stays, so the next save works with no network too.
* A count tells whether an encode runs in it.  The count goes up when an order starts (before its WAV) and when a save is posted.  It goes down with each reply, refusal or reply that cannot be read.
* An order takes its worker when it starts, not at the call.
* The second one is the helper of M2, with the same rules.
* A reset ends both, and no other one starts after that.

What happens when a worker does not start, or ends by itself:

* Each encode in it ends with an error.  An order gives its own answer.  A save of the Save menu gives its name in the status line.
* The page removes the WAV and the output of each stored encode, as today.
* No encode runs again by itself.  The end of the worker is not a failure of browser storage, so a short song does not save again in memory (D8 of M8).
* The next encode starts a new worker, if none is there.  Until now, a save needed a reload after that.
* The waiting encodes of the helper still go to the first worker.
* The end of the stem worker no longer ends a save, and the end of an encode worker does not end a separation.

A cancel does not change: no user can cancel an encode, and the drop of a future does not stop it.

An encode can run beside a separation, as today, also on a phone.  The memory of the two together grows by the module, and by what an encode could use again in the stem worker after a separation.  The stem worker holds 87 MB then.  So a long MP3 after a separation can hold up to about as much more than now, for the time of the encode.  Step 4 measures it.

Lists that get the crate: the workspace, `app/index.html`, `app/Trunk.toml`, `app/src/reset.rs`, `xtask` (`check` with its strict paths, `publish`, `review` with its routes, `rules`, `web_test`, and the pages of `e2e` that post an encode), `.cargo/mutants.toml`, `encoder/clippy.toml` with its canary, the CI clippy line, `THIRD-PARTY.md`, `docs/ARCHITECTURE.md`, `docs/invariants.md`, `docs/README.md`, `docs/references/browser-quirks.md` and `docs/tech-debt.md`.  `CLAUDE.md` and `.claude/rules/` get it as a diff that the orchestrator applies.

Steps:

1. The module `browser` of `stem-protocol`, used by the workers and the page.  No behaviour changes.
2. The messages, the crate with the moved code and tests, the page on it, and the removal of the old code.  They are one commit, since each part alone breaks the build or a save.  New tests, which fail first on an assert:
   * an encode after the end of the first worker starts a new one;
   * the first save works when the script is refused after a song shows;
   * after an MP3, a new worker takes the place of the first one, only when no encode runs in it and none waits;
   * a save after an MP3 works when the script is refused by then;
   * the end of the stem worker leaves a save alone, and the end of the encode worker leaves a separation alone;
   * a worker that ends names each save in the status line, and posts nothing again;
   * a script that does not load gives each encode its own error;
   * a reset with one encode that runs and two that wait starts no worker;
   * the built `encode-worker` exports `fma`, and the built `stem-worker` does not.
3. Decision 0039 and the docs.
4. The measurements again in Chrome and Safari, against `main`: the table of times, the memory of each worker and of the tab, playback, the idle memory, the peak of the whole tab with an MP3 after a separation, and the size of each module before and after, plain and with gzip.

Acceptance: the table of M2 holds.  `e2e weights` gives the stem hashes of `main`.  `web-test`, `e2e save`, `e2e flac` and `e2e memory-budget` pass.  The first encode worker holds at most 5 MB of WebAssembly memory with no encode.

A module of its own also makes `simd128` possible later for the encodes only.  It stays out of this plan.

### What a caller of `Host::encode` can show

An extension can show "stem N of 6" with the present API, also when encodes run at once and end out of order:

* Each call has its own future, which ends when its own file is complete or has failed.  The end needs no frame.  The caller asks for its own repaint.
* So a caller knows which encodes ended, and how many.  N is the count of the ended ones plus one, at most 6.
* A caller cannot tell an encode that waits from one that runs.  A count of the ended ones does not need that, so this plan adds no API.
* If a caller must show each running stem later, the smallest addition is one method, `Host::encodes_running() -> usize`.  It needs the count only, since the orders start in the order of the calls.
* The doc comment of `Host::encode` says that the encodes run one at a time.  M2 corrects it if the count changes, and says that the ends can come in any order.

## Validation and acceptance

* `cargo run -p xtask -- check --tier push`.  With a new build setting, `STEMYLA_PERF_WEIGHTS` must name the model, so that the perf gate runs.
* `cargo run -p xtask -- web-test` and `cargo run -p xtask -- e2e save`, in Chrome.  In Safari too, if the screen is unlocked.
* The table of M2, from one session.
* A run in Safari before the review rounds end, with the screen unlocked.  It takes the base and the head, two times each, with six FLAC stems of 22 minutes.
  * Time: at most 50 % of the base.
  * Memory: the WebAssembly memory of each worker, from the `memory: encode` lines, and the footprint of the page's process.  The limits are those of the table.
  * Playback: 0 underruns while the stored song plays during the six encodes.
  * The log shows two encodes at once: Safari says that the main pointer is fine.
  * The six files decode to their WAVs, bit for bit.
* A separation gives the same stems as on `main`: `e2e weights` compares the hashes of the six stems, on the M2 Pro.
* Review rounds until the stop rule of decision 0024 holds.

## Idempotence and recovery

Each step can run again.  Each part of the choice is its own commit, so `git revert` removes one part.  To remove the measurement, run `git worktree remove` on the worktree in `<scratch>`.

## Progress

* [x] 2026-12-30: M1, measured.
* [x] 2026-12-30: M2, the choice, in the app.
  * [x] 2026-12-30: reads of 8 FLAC frames, and two encodes at once.  Their native and browser tests failed first on an assert, and pass.
  * [x] 2026-12-30: the plain `fma` as a diff on the stem worker, with a check of the built module.  M3 puts it in the encode worker.
  * [x] 2026-12-30: `web-test`, `e2e save` and `e2e flac` pass in Chrome.  The tables of Chrome and Safari are below.
* [x] 2026-12-30: M3, a worker crate of its own for the encodes.
  * [x] 2026-12-30: a plan review with one blocker, nine should-fix and four nits.  The plan has the fixes.
  * [x] 2026-12-30: steps 1 to 3.  Each new test fails when the code that it covers is broken.
  * [x] 2026-12-30: step 4, the measurements.
  * [x] 2026-12-30: review round 1.  One blocker: `web-test` left out the browser tests of the encode messages.  Fixed in `3d90eba`.
  * [x] 2026-12-30: review round 2.  Three should-fix: a missing test and two wrong doc texts.  Fixed in `43958e7`.
  * [x] 2026-12-30: review round 3.  Two should-fix, in docs.  Fixed in `e8eab9f`.
  * [x] 2026-12-30: review round 4.  One should-fix: a rule was wrong about the missing fields of an encode message.  Fixed in `983d0e3`.
  * [x] 2026-12-30: review round 5, the last one.  One should-fix that is on `main` too, with no effect on later work, and three nits.  They are reported, not fixed (`docs/reviews/faster-encodes.md`).
  * [x] 2026-12-30: the checks on the final code (`983d0e3`).  Tier `push` passes.  `web-test` passes in Chrome and in Safari, 787 tests each.  Its log does not say which tests skipped.  `e2e save`, `flac`, `weights` and `memory-budget` pass in Chrome.  The 48 hashes of the stems are those of `main`.  The tab total is 761 MB of 943 MB.

## Surprises and discoveries

The measurements of M1, on 2026-12-30, on the M2 Pro in Chrome 159.  The stems are of two real songs, repeated to 22 minutes (304.6 MB of FLAC in total).  "Time" is of six FLAC stems.

| Case | Time | Browser storage, peak | WebAssembly memory of each worker | Tab, median RSS |
| - | - | - | - | - |
| `main` | 160.3 s, 158.9 s | 2,671 MB | 1.97 MB | 737 MB |
| A plain `fma`, and reads of 8 FLAC frames | 42.5 s, 42.6 s | 2,671 MB | 2.49 MB | 737 MB |
| The same, two at once | 28.4 s, 24.7 s | 2,853 MB | 2.49 MB | 743 to 816 MB |
| The same, three at once | 22.7 s | 3,060 MB | 2.49 MB | 804 MB |

* Browser storage holds the planted song too, 1,630 MB.  The page's WebAssembly memory is 41, 45 and 49 MB with one, two and three at once.  The peak RSS has much noise from garbage collection: 746 to 1,004 MB.
* The split of `main`: the encoder takes 127.4 s, the reads 18.3 s, the MD5 with the conversion 6.8 s, the WAV writes 3.8 s, the frame writer 1.7 s, and the output writes 1.4 s.  These are 99 % of the total.  So the next WAV during an encode gains almost nothing, and that case was not built.
* The cause is the software `fma`.  With a product and a sum in its place, the encoder alone is 3.6 times faster in Node.  A plain `fma` function in the stem worker and a changed `flacenc` give the same speed (6.63 s and 6.66 s for six stems of 6 minutes).
* No release of `flacenc` avoids it: 0.5.1 is the newest, and its `main` branch has the same loop.  The one compiler flag tried is `-C target-feature=+simd128`, and the calls stay.  `relaxed-simd` was not tried.  It is out in any case, since it needs newer browsers than `simd128`: Chrome 114, Firefox 145 and Safari 27.3 ([WebAssembly](https://webassembly.org/features/)).
* `simd128` with stock `flacenc` gains 7 %.  With the plain `fma`, it brings 42.5 s to 34.4 s, and two at once to 20.2 s.  Trunk's `wasm-opt` accepts the module.  `wasm-opt` 3 in place of `z` gains nothing.
* LPC order 8 and 6 make the files 2.1 % and 4.7 % larger, for 1.18 and 1.43 times the speed.  No fixed predictors: 1.2 % larger, 1.09 times.  All three are out.
* Reads of 1, 4, 8 and 16 FLAC frames take 4.8 s, 1.4 s, 0.8 s and 0.6 s for six stems of 6 minutes.  With 16, the worker's memory grows by 1 MiB, the limit.
* AAC and MP3, six stems of 6 minutes: 12.9 s and 27.0 s with one at once, also with the plain `fma`.  Two at once take 7.3 s and 14.1 s, and three take 5.9 s and 10.1 s.
* While a stored song played, there were no underruns in 163 s on `main`, and in 44.1 s, 25.5 s and 20.4 s with one, two and three at once.  The longest slice was 1.4 ms.
* The faster FLACs of six stems of 6 minutes, two at once, decode bit for bit to their WAVs with the decoder of macOS.  The total size is the same to 0.01 MB.

* The names in the stem worker's module, read on 2026-12-30 in a `web-release` build: only `flacenc` calls `fma` (its LPC step) and `fmaf` (`encode_frame_impl`).  So no part of a separation, of MP3, of AAC or of ALAC calls either.  With and without the plain `fma`, the app and the two other workers are the same files, byte for byte.
* A batch of 8 frames as floats in WebAssembly memory broke the limit of the memory tests: 558 KB and 770 KB, where 529 KB is the limit.  So the bytes of a batch stay in a JS array, and WebAssembly memory gets one frame at a time.  The peak is then the same as with reads of one frame: 287,333 bytes from storage, and 499,126 bytes from arrays.
* Two calls with one name replaced each other in turn before.  At once, both would open one file, and the second open fails.  So the queue never runs two encodes into one file at once.

The branch against `main`, on 2026-12-30, on the M2 Pro.  Each case has six stems of 22 minutes, in one session for each browser.  "With `fma`" is the branch with the plain `fma`, in a scratch worktree.

| Case | `main` | Branch | With `fma` |
| - | - | - | - |
| FLAC, Chrome 159 | 158.6 s, 159.6 s | 81.2 s, 78.8 s | 25.4 s, 25.4 s |
| FLAC while a song plays, Chrome 159 | not run again | 79.9 s | 26.3 s |
| FLAC, Safari | 243.6 s, 266.0 s | 90.4 s, 90.4 s | 38.4 s, 41.7 s |
| FLAC while a song plays, Safari | not run | 108.5 s | 56.8 s |
| AAC, Chrome 159 | 50.6 s | 27.7 s | not run |
| MP3, two at once, Chrome 159 | 100.0 s | 52.8 s | not run |

* With no plain `fma`, the branch is at 50.3 % of `main` in Chrome, so it misses the limit of 50 % by a little.  With it, the time is 16 %.  In Safari, the figures are 35 % and 16 %.
* The branch without the plain `fma` gives the same files as `main`, by their hashes, for FLAC, AAC and MP3 in Chrome, and for FLAC in Safari.  With it, two of the six FLACs differ in their bytes, and the total size is the same to 0.01 MB.
* Each worker holds at most 1.97 MB of WebAssembly memory in a FLAC encode, as on `main`.  Browser storage peaks 182 MB higher.  The page holds 45 MB in place of 41 MB in Chrome, and 47 MB in place of 43 MB in Safari.
* While a song plays, there were 0 underruns and 0 missed frames in each browser.
* Two MP3s at once broke the memory limit: the second worker grew to 136 MB, as the first one does on `main` (TD-59).
* Safari's `storage.estimate()` rises by about 114 GB in one run of six FLACs, also on `main`.  The disk does not fill, so it is a figure of Safari only.
* In Safari, the reads of one frame take 95 s of the 244 s on `main`, so the larger reads gain more there.

M3 against `main`, on 2026-12-30, on the M2 Pro.  Each case has six stems of 22 minutes.

| Case | `main` | Encode worker |
| - | - | - |
| FLAC, Chrome 159 | 158.7 s, 159.2 s | 25.2 s, 25.2 s |
| FLAC while a song plays, Chrome 159 | 163.5 s | 26.0 s |
| AAC, Chrome 159 | 50.5 s | 27.8 s |
| MP3, one at once, Chrome 159 | 100.0 s | 100.1 s |
| MP3 after a separation, Chrome 159 | 90.7 s | 90.6 s |
| FLAC, Safari 27.3.1 | 242.3 s, 262.5 s | 41.2 s, 47.8 s |
| FLAC while a song plays, Safari 27.3.1 | 322.7 s | 48.2 s |
| AAC, Safari 27.3.1 | 112.5 s, 114.2 s | 100.6 s, 100.6 s |

* The player had no underrun and no missed frame in the four cases with playback.

* The first encode worker holds 1.2 MB of WebAssembly memory with no encode, and at most 1.97 MB in a FLAC encode.
* An MP3 takes 136 MB in its worker, as on `main`.  After a separation, the stem worker holds 85 MB beside it, which `main` used again.  So the workers hold 221 MB in place of 136 MB, 85 MB more, until the MP3s end.  After them, a new encode worker holds 1.2 MB.  On `main`, the 136 MB stay until the page closes.
* The counted memory of the tab is the page (37 MB), the decode worker (6 MB), the model on the GPU (350 MB) and the workers above.  It is about 614 MB during the MP3s, and 529 MB on `main`.  The separation before them is the peak in both, about 760 MB.  An MP3 beside a separation is about 900 MB by the same sums, not measured.  All are far below the 2 GB of MEM-4.  The peak RSS of the tab was 1,334 MB, and 1,229 MB on `main`.
* The size of the modules, plain and with gzip:

| Module | `main` | Encode worker |
| - | - | - |
| `app` | 6,755,960 (2,832,373) | 6,795,606 (2,858,065) |
| `stem-worker` | 1,435,057 (517,130) | 1,017,467 (378,922) |
| `encode-worker` | none | 509,376 (172,901) |
| `decode-worker` | 1,387,682 (526,999) | 1,387,801 (526,969) |
| `write-worker` | 72,215 (31,520) | 72,241 (31,527) |
| All | 9,650,914 (3,908,022) | 9,782,491 (3,968,384) |

* With no network, in Chrome: a separation of 6 minutes, then the server stops, then six stems as FLAC, as MP3, as AAC and as FLAC again.  All 24 encodes ended well.  The second worker cannot start then, so one encode runs at once.  Six FLAC stems took 5.2 s, and 10.0 s on `main`.  After the MP3s the old worker stays, since the new one cannot start.
* After a reload that shows a kept song, an encode of an extension with no network fails, on `main` too.  It writes a WAV first, and the write worker starts only at the first write.
* After the fixes of review round 1, the Chrome runs gave the same: 25.5 s for FLAC, 26.2 s for FLAC while a song plays, and 27.7 s for AAC.  The FLACs and the AACs have the same bytes as before the fixes.  The 24 encodes with no network ended well again.  After an MP3, the next encode started in a new worker with 1.2 MB.
* AAC in Safari is only about 11 % faster.  Two AAC encodes at once take almost as long there as one after the other.  The cause is not known.
* In Safari 27.3.1 too, the 24 encodes with no network ended well: FLAC, MP3, AAC and FLAC of six stems of 6 minutes, after a separation.
* `web-test` in Chrome ran 773 tests before the fixes of review round 1, and 787 after them.  The 14 more are the 13 of `protocol/tests/encode.rs` and one new test.
* A test found no gap when the page swapped the workers after an MP3 before the new one listened.  The test now has a save in that time, and fails then.

## Decision log

* 2026-12-29, agent: normal mode, not orchestrated.  The plan had 2 milestones and one decision point.  M3 came on 2026-12-30.
* 2026-12-29, agent: the measurement code stays out of the repo.  Reason: a new `e2e` scenario for one comparison is more machinery than the question needs.
* 2026-12-29, agent: a plan review found the `mul_add` loop, a biased song, and gaps in the memory and playback limits.  The code confirmed them, and the plan has them now.
* 2026-12-30, maintainer: measure several encodes at once in any case, not only below a factor of 2.
* 2026-12-30, agent: no new API for progress.  Reason: a count of the ended encodes gives "stem N of 6".

* 2026-12-30, orchestrator: go for reads of 8 FLAC frames and for two encodes at once.  Three at once, `simd128` and the encoder settings are out.
* 2026-12-30, orchestrator: one encode at once with a coarse main pointer, in a browser that cannot tell, and with samples in memory.
* 2026-12-30, agent: each FLAC frame keeps its own write.  Reason: all the writes of six stems take 1.4 s, below the 5 % of the rule.
* 2026-12-30, agent: the first encode stays in the stem worker, as before.  The second one has a stem worker with no `init`.  It starts only when a second encode waits, and an encode goes to it only once it listens.  If it does not start, the stem worker does all of them.
* 2026-12-30, agent: the second worker ends after the last encode.  Reason: its memory is free again, about 2.5 MB of WebAssembly memory and its script.  It stays while any encode runs, so a caller that asks for the next encode at each end does not start it again.
* 2026-12-30, agent: a separation and the Save menu change nothing.  A separation goes on in the stem worker beside the first encode, as before.  A save of the Save menu always goes to the stem worker, beside the encode there.  So three encodes can run at most, on a desktop.

* 2026-12-30, maintainer: a plain `fma` for the encodes.  Reason: it gives the speed now, in a few lines, with no dependency.  A changed `flacenc` lost, since it is a fork to keep.  A wait for a fix in `flacenc` lost, since outside pull requests wait there since June.
* 2026-12-30, maintainer: the encodes get a worker crate of their own, in this branch, and the plain `fma` is in it (decision 0039).  Reason: the plain `fma` then reaches only the encodes, and never the separation.  A clippy rule against `f64::mul_add` in the stem worker lost: it does not see a call in a dependency.
* 2026-12-30, orchestrator: the first save, and a save after an MP3, must work with no network, as on `main`.  So the first encode worker starts when a song shows, and an MP3's worker goes only when the new one listens.
* 2026-12-30, orchestrator: an MP3 stays alone, and the limit of 100 MB stays.
* 2026-12-30, agent: an MP3 runs alone.  Reason: two at once hold 134 MB more than `main`, and the limit is 100 MB.  So the time of an MP3 stays as on `main`.

## Outcomes and retrospective

The aim is met.  Six FLAC stems of a 22-minute song take 25 s in place of 159 s in Chrome, and 41 to 48 s in place of 242 to 262 s in Safari.

* AAC gains 45 % in Chrome, but only about 11 % in Safari.  The cause in Safari is not known.
* An MP3 takes as long as before.  After a separation, it holds 85 MB more in the workers than on `main` (TD-59).  This was measured on a Mac, not on a phone.
* No run was on a phone.
* The cause was one software function, `fma`, and not the reads or the lack of SIMD.  The first measurement, with a split of the time, showed that.
* A move of code to a new crate also moves its tests.  The runner did not know the new test file, so 13 tests ran nowhere until review round 1.  A test now fails in that case.
* What stays open: the write worker loads at its first write (TD-134).

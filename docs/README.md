# Docs index

What each doc is for and when to read it.  `CLAUDE.md` at the root is the map loaded into every session; everything here is read on demand.  `cargo run -p xtask -- docs-check` fails when a doc under `docs/` is missing from this list.  One line, `reviews/`, lists each log in the reviews folder.  These are the branch logs, and `reviews/replay.md`, the record of harness phase 3's replay of old reviews (M5).

## Always relevant

* `invariants.md`: every rule by ID (MEM-1, GPU-1, ...), why it holds, what enforces it and its known gaps.  Read before any change.
* `tech-debt.md`: known gaps in enforcement and known breaches of the rules, by ID (`TD-n`).  Read before relying on a rule being checked, and add to it when leaving a gap.

## For people

* `user-guide.md`: how to use the page: open, separate, play and save a song, capture music with "Listen…", and manage what the browser keeps.
* `development.md`: what each task needs on a machine, the checks, the browser tests, the page's diagnostic options, and the conversion of the model.
* `publishing.md`: how `xtask publish` and the open repo's CI put the page on GitHub Pages, and what to set up one time.

## How it works

* `ARCHITECTURE.md`: the pipeline from a song to six stems, the crates and their layers, the model, memory on phones, the GPU kernels, browser storage, the tests, and a vocabulary of terms.

## How work is done

* `working-with-agents.md`: for the person who directs the agent: recipes for common tasks, what a person must still do, and the tools.  Read it first when you start to work here.
* `harness.md`: the parts of the agent harness (map, rules, checks, reviews), the failure each one addresses, and the baseline it is measured against, and the numbers of phases 2 and 3b.
* `plans/PLANS.md`: how to write and keep an execution plan.  Plans in progress are in `plans/active/`, finished ones in `plans/completed/`.
* `plans/completed/page-extension.md`: done on 2026-12-27: an extension point of the app.  A page of another crate adds its controls, encodes stems, and opens a song whose stems arrive one at a time.  Read it before work on `app::extension`.
* `plans/completed/faster-encodes.md`: done on 2026-12-30: faster encodes of stems for an extension of the page and for the Save menu, with measurements before the choice.
* `plans/active/harness-engineering.md`: the phased adoption of harness engineering in this repo.
* `plans/completed/publish-guard-content.md`: done on 2026-12-24: a publish that pushes puts on the open `gh-pages` only builds of public commits, on top of the open `gh-pages`.
* `plans/completed/fork-guards.md`: done on 2026-12-14: guards that keep a fork from publishing and let it skip the macOS job, true in the open repo.
* `plans/completed/listen-along.md`: done on 2026-12-07: capture the audio of a tab or a loopback input, separate it while it plays, and play the stems about 21 s behind, or about 19 s after "Go live".
* `plans/completed/listen-along-m5.md`: M5 of `plans/completed/listen-along.md`, done on 2026-12-07: rename a kept song from the Storage menu, and name a capture after its stop.
* `plans/completed/listen-along-m4.md`: M4 of `plans/completed/listen-along.md`, done on 2026-12-06.  It captures any app through a loopback input, with setup steps and the output of the stems.  It also trims the zeros at the end, and covers slower chunks.
* `plans/completed/listen-along-m3.md`: M3 of `plans/completed/listen-along.md`, done on 2026-12-05: play the stems while the capture grows, about 21 s behind, and keep the same player at the end.
* `plans/completed/listen-along-m2.md`: M2 of `plans/completed/listen-along.md`, done on 2026-11-29: separate a capture while it grows, and keep its stems with it.
* `plans/completed/listen-along-m1.md`: M1 of `plans/completed/listen-along.md`, done on 2026-11-29: capture a tab, keep the capture as a song, then separate it.
* `plans/completed/share-metadata.md`: done on 2026-11-17: the head tags for search and link previews, the icons that `xtask brand` draws, and the share image at the site's root.
* `plans/completed/gpu-speed.md`: done on 2026-11-15: faster separation on Apple GPUs, in Safari first, with no loss on other GPUs.  A perf gate, and `memory-budget` at the default chunk.
* `plans/completed/gpu-speed-m6.md`: M6 of `plans/completed/gpu-speed.md`, done on 2026-11-15: the worker keeps 2 GPU steps in flight, a separation 3.6 % to 4.3 % faster.  The CPU work under the GPU was measured and not built.
* `plans/completed/gpu-speed-m51.md`: M5.1 of `plans/completed/gpu-speed.md`, done on 2026-11-15: Chrome runs of `xtask` remove their profiles, and Safari's write-stream swap files are found as a WebKit defect.  The model saves and the page's song-sized writes go through sync access handles, the latter in the new write worker.
* `plans/completed/gpu-speed-m5.md`: M5 of `plans/completed/gpu-speed.md`, done on 2026-11-14: calibration times whole time-transformer steps (`FUSED_MARGIN` 1.0), and `vfused`, a fused attention with vec4 reads that both browsers choose: a separation 20 % to 22 % faster.
* `plans/completed/gpu-speed-m4.md`: M4 of `plans/completed/gpu-speed.md`, done on 2026-11-13: `v64k8`, `v64` with a K tile of 8, as a calibration candidate that Safari chooses.  Also the rule for a shown gain, the same-session comparison (`e2e perf --base-dist`) and `--raise` for each raise of a bound.
* `plans/completed/gpu-speed-m3.md`: M3 of `plans/completed/gpu-speed.md`, done on 2026-11-13: why Safari runs the same WGSL slower than Chrome, with WebKit's zero-init of workgroup memory as one cause, and the start points of M4 and M5.
* `plans/completed/gpu-speed-m2.md`: M2 of `plans/completed/gpu-speed.md`, done on 2026-11-12: the scenario `e2e perf`, its baselines on the M2 Pro, and its gate in `check --tier push`.
* `plans/completed/gpu-speed-m1.md`: M1 of `plans/completed/gpu-speed.md`, done on 2026-11-12: `memory-budget` at the default chunk, with four checks for MEM-4, and cuts of the worker's working set.
* `plans/completed/play-while-stemming-files.md`: done on 2026-12-13: the stems of an open song play while its separation runs, on the storage path, with the player and the reader of a growing song.
* `plans/completed/play-while-stemming-files-m5.md`: M5 of `plans/completed/play-while-stemming-files.md`, done on 2026-12-13.  The end of a separation keeps the player of the live song.  It adds the browser check `e2e separate-play`.
* `plans/completed/play-while-stemming-files-m4.md`: M4 of `plans/completed/play-while-stemming-files.md`, done on 2026-12-13.  The page opens the live song of a file when its stems can play, and shows the song of before again after a failure.
* `plans/completed/play-while-stemming-files-m3.md`: M3 of `plans/completed/play-while-stemming-files.md`, done on 2026-12-12.  Each job of the storage path of an open song has a core of a growing song as its sink.  No live song opens yet.
* `plans/completed/play-while-stemming-files-m2.md`: M2 of `plans/completed/play-while-stemming-files.md`, done on 2026-12-12.  It gives the shown song, the lanes view, the clamps and the controls of a file's growing song.  A capture and a file share one builder of the stem lanes.
* `plans/completed/play-while-stemming-files-m1.md`: M1 of `plans/completed/play-while-stemming-files.md`, done on 2026-12-12: one core, `listen::growing::StemGrowth`, for each growing song, and one sink of the separator for a capture and a file.
* `plans/completed/graphs-while-live.md`: done on 2026-12-10: waveforms of the original and of each stem while a capture grows, and of each stem while a separation runs.
* `plans/completed/graphs-while-live-peaks-fallback.md`: a follow-up of `plans/completed/graphs-while-live.md`, done on 2026-12-11: unusable peaks of a `stored` or a `segment` reply suspend the stem graphs and never end a separation, and `e2e weights` knows the hashes of each known GPU.
* `plans/completed/graphs-while-live-segment-peaks.md`: a follow-up of `plans/completed/graphs-while-live.md`, done on 2026-12-10: the stem worker sends the peaks of each stem with each `segment` reply, and the page reads no sample for a preview lane.
* `plans/completed/graphs-while-live-m5.md`: M5 of `plans/completed/graphs-while-live.md`, done on 2026-12-10: a normal separation shows the waveform of each stem in preview lanes while it runs (`listen::StemPreview`), each posted job carries the sink of its peaks, and three choices of M4 are repaired.
* `plans/completed/graphs-while-live-m4.md`: M4 of `plans/completed/graphs-while-live.md`, done on 2026-12-10: each stem lane of a growing song draws its waveform from the peaks of each `stored` reply, the mix lane draws the original's, and `listen::LaneOverview` and `listen::StemOverviews` hold the columns with no `Link`.
* `plans/completed/graphs-while-live-m3.md`: M3 of `plans/completed/graphs-while-live.md`, done on 2026-12-10: the stem worker sends the peaks of each stem with each `stored` reply, `PeakColumns` is in `stem-protocol`, and `engine` takes `stem-protocol` (decision 0036, proposed).
* `plans/completed/graphs-while-live-m2.md`: M2 of `plans/completed/graphs-while-live.md`, done on 2026-12-09: the original lane of a growing song draws its waveform while the capture runs, with a painter that takes the columns of any lane.
* `plans/completed/graphs-while-live-m1.md`: M1 of `plans/completed/graphs-while-live.md`, done on 2026-12-09: the overview of a lane of unknown length (`GrowingOverview`), and peak columns of 256 frames (`PeakColumns`), in `engine::overview`; `PeakColumns` moved to `stem-protocol` in M3.
* `plans/completed/save-limit-and-first-build.md`: done on 2026-12-19: the limit of the save during playback of `e2e save` from measured CI runs, and one `index.html` for each build (PTD-15 and PTD-16 of the private fork).
* `plans/completed/unfinished-work.md`: done on 2027-01-02: an extension of the app asks which work a reload of the page loses now (`Host::unfinished`).
* `plans/active/tech-debt-rungs.md`: the open entries of `tech-debt.md`, sorted by impact and effort, and closed in three PRs.
* `plans/completed/tech-debt-rungs-m2.md`: M2 of `plans/active/tech-debt-rungs.md`, rung 2, done on 2026-11-11: the dev tools at their new pins, Safari in `web-test` and CI, TD-8 (the wasm GPU tests), the resampler on wasm32, the decode worker's tests in Safari, TD-92 and TD-93.
* `plans/completed/tech-debt-rungs-m2-td97.md`: step 11 of M2 of `plans/active/tech-debt-rungs.md`, done on 2026-11-12: the page's memory check of `e2e save` in Safari, now a bound of 3 MiB from the measured spread.
* `plans/completed/m4a.md`: done on 2026-11-11 in PR #43: the app opens M4A (AAC-LC and ALAC) and AIFF songs.  It saves a stem or the mix as an ALAC M4A, or an AAC M4A where the browser can encode it at 256 kbit/s.
* `plans/completed/m4a-m4.md`: M4 of `plans/completed/m4a.md`, done on 2026-11-11: the Save menu offers an AAC M4A where the page's probe of an AAC encoder at 256 kbit/s passes.  The stem worker encodes the file through WebCodecs.
* `plans/completed/m4a-m3.md`: M3 of `plans/completed/m4a.md`, done on 2026-11-10: the Save menu offers an ALAC M4A, which the stem worker encodes in blocks on both save paths.
* `plans/completed/m4a-m2.md`: M2 of `plans/completed/m4a.md`, done on 2026-11-10: the app opens M4A, audio-only `.mp4`, raw `.aac` and AIFF, and trims the AAC encoder delay.  Its retrospective gives the cost of 19 review rounds and the lesson on scope.
* `plans/completed/m4a-m1.md`: M1 of `plans/completed/m4a.md`, done on 2026-11-08: the `m4a` crate makes an M4A file of 16-bit stereo ALAC, with a safe port of the `alac-encoder` encoder.
* `plans/completed/harness-phase-3b.md`: phase 3b of that plan, done on 2026-11-02 in PR #41: orchestrated mode by default for big tasks, a stricter fix rule, a model for each agent role, local checks by tier, cleanup, and PR bodies with attention comments.  Its retrospective gives the cost, what went well and what went wrong.
* `plans/completed/harness-phase-3b-m8.md`: M8 of that plan, done on 2026-11-02, the close-out: the parts of phase 3b in `harness.md`, the gaps that it leaves, and proposals for the later phases.
* `plans/completed/harness-phase-3b-m7.md`: M7 of that plan, done on 2026-11-02: a PR template, `xtask pr-body` checks a PR body, and `xtask attention` lists the lines for inline comments (decision 0027).
* `plans/completed/harness-phase-3b-m6.md`: M6 of that plan, done on 2026-11-01: the `orchestrate` skill holds orchestrated mode (decision 0023), a big task's decisions come up front, and `docs-check` and `review log-check` check plans and logs for it.
* `plans/completed/harness-phase-3b-m5.md`: M5 of that plan, done on 2026-11-01: a measurement on logged findings found no cheaper model or effort that passes, so each agent keeps `model: inherit` (decision 0025).
* `plans/completed/harness-phase-3b-m4.md`: M4 of that plan, done on 2026-11-01: `xtask check` runs the local checks by tier and by the changed paths (decision 0026).
* `plans/completed/harness-phase-3b-m3.md`: M3 of that plan, done on 2026-11-01: the review rounds follow the fix rule and the stop rule of decision 0024, and a check reads each log.
* `plans/completed/harness-phase-3b-m2.md`: M2 of that plan, done on 2026-10-31: `xtask review mutants` writes known missed mutants to `known.txt`, and the skill gives them no validator.
* `plans/completed/harness-phase-3b-m1.md`: M1 of that plan, done on 2026-10-31: `xtask clean` lists and removes what runs leave, `xtask review clean` removes a round's worktrees, and `xtask serve` writes a pid file.
* `plans/completed/stream-from-storage.md`: done on 2026-10-30: a song's audio moves to browser storage, so the tab's memory does not grow with the song (MEM-4, TD-54).
* `plans/completed/stream-from-storage-m3.md`: M3 of that plan: the worker writes the stems to their session files, and the page falls back to memory when storage is unavailable or full.
* `plans/completed/stream-from-storage-m4.md`: M4 of that plan: the page keeps the mix in a session file, and the worker reads it in blocks.
* `plans/completed/stream-from-storage-m5.md`: M5 of that plan: a new decode worker reads a stored song in blocks and writes its session files and overviews.
* `plans/completed/stream-from-storage-m6.md`: M6 of that plan: playback reads stored lanes through a read-ahead buffer that the main thread fills.
* `plans/completed/stream-from-storage-m7.md`: M7 of that plan: the page shows a stored song from its files and overviews, with no read-back; spectrograms, classic drums and saves read blocks.
* `plans/completed/stream-from-storage-catchup.md`: the catch-up after M7: round 4 of M3 to M6, their deferred should-fix, the page-decode limit, `mutants::skip`, the Safari worker memory, and a 3,072-frame output buffer.
* `plans/completed/stream-from-storage-m8.md`: M8 of that plan: a save writes its file to browser storage in blocks, and the worker encodes FLAC and MP3 from that file.
* `plans/completed/stream-from-storage-m9.md`: M9 of that plan: the GPU keeps the weight matrices of an f16 model as f16, and computes in f32.
* `plans/completed/mix-download.md`: done on 2026-10-25: the mix lane saves the mix as heard (WAV, FLAC, MP3), mixed on the page in blocks; its waveform and spectrogram follow the mix.
* `plans/completed/flac.md`: done on 2026-10-25: FLAC files open as songs and stems, a stem saves as a 16-bit FLAC, and a decoded file holds at most 1 GiB of samples.
* `plans/completed/48k-audio.md`: done on 2026-10-24: songs at 48 kHz and other standard rates convert to 44.1 kHz when they open, so they separate.
* `plans/completed/harness-phase-2.md`: phase 2 of that plan, done on 2026-10-22: each rule a machine can check became a test, a lint or a hook, one PR per milestone.  Its retrospective gives what phase 2 achieved and what it did not.
* `plans/completed/harness-phase-3.md`: phase 3 of that plan, done on 2026-10-24: review agents chosen by the diff, a validator for each serious finding, cargo-mutants and a findings log, in one PR.  Its gate is still open.  Its retrospective gives what phase 3 achieved and what it did not.
* `plans/completed/harness-phase-3-m1.md`: M1 of phase 3, done: `xtask review` routes a diff to reviewers, guards a round, and runs cargo-mutants.
* `plans/completed/harness-phase-3-m2.md`: M2 of phase 3, done: eight read-only review agents, and a guard on their Bash commands.
* `plans/completed/harness-phase-3-m3.md`: M3 of phase 3, done: the `review-rounds` skill, which runs one review round, and a test harness that runs it in `claude -p` on a clone.
* `plans/completed/harness-phase-3-m4.md`: M4 of phase 3, done: the findings log, one file per branch in the reviews folder, which `docs-check` accepts, and the count of the skill's late review commands apart from interventions.
* `plans/completed/harness-phase-3-m5.md`: M5 of phase 3, done: the replay of six old review rounds in the test harness, against a ground truth written before the runs.
* `plans/completed/harness-phase-3-m6.md`: M6 of phase 3, done: the commits before the review rounds of the PR: decision 0011, approvals as cost in the review log, and tech debt that names the agent that looks.
* `decisions/0001-harness-in-the-repo.md`: agent knowledge is versioned in the repo, with `CLAUDE.md` as a map; the harness is Claude Code only.
* `decisions/0002-staged-background-autonomy.md`: agents are to work in the background, up to merging their own PRs, reached in stages with gates.
* `decisions/0003-required-skips-in-a-test-support-crate.md`: `STEMYLA_REQUIRE` turns a skipped test into a failure, through one helper in the `test-support` crate.
* `decisions/0004-synth-file-writers-behind-a-feature.md`: `synth`'s file writers are behind its `files` feature, so the web app (`app` and `stem-worker`) takes only song generation.
* `decisions/0005-how-strictly-the-crate-checks-read-layer-1.md`: the layers table lists each dependency between workspace crates, and the page side and the worker side share only `stem-protocol` (LAYER-1).
* `decisions/0006-clippy-exceptions-in-dsp.md`: `dsp` keeps its beginner forms (DSP-1), and `dsp/src/lib.rs` expects each clippy lint that they trigger, by name and with a reason.
* `decisions/0007-no-allocation-in-the-audio-callback.md`: after warm-up, the audio callback never allocates or frees memory, for the stretchers the app ships (RT-1).
* `decisions/0008-mem-1-lint-in-each-crate.md`: six crates, each with its own `clippy.toml`, fail `to_vec` on a slice or a JS typed array (MEM-1).
* `decisions/0009-mem-3-lint-and-private-device.md`: clippy fails five ways to make a GPU buffer in `roformer-gpu` outside `GpuBuffer`, and `Gpu`'s device is private (MEM-3).
* `decisions/0010-git-1-deny-rules.md`: Claude Code deny rules refuse an agent's push that names `main` or `gh-pages`, `xtask publish` and `gh pr merge`; it pushes other branches when asked (GIT-1).
* `decisions/0011-review-agents.md`: review agents chosen by `xtask review` from the diff, a validator for each serious finding, cargo-mutants in the skill, and a log of each branch's rounds (harness phase 3).
* `decisions/0012-one-song-rate.md`: every song in the app is at 44.1 kHz; `Song::from_audio` converts other rates on the page thread.
* `decisions/0013-decode-limit.md`: a decoded file holds at most 1 GiB of `f32` samples, in every format, so a small FLAC cannot stop the tab.
* `decisions/0014-save-the-mix-as-heard.md`: the mix lane saves the mix as heard (Mute, Solo, volume), mixed on the page in blocks; the worker encodes as before.
* `decisions/0015-storage-holds-the-song.md`: browser storage holds a song's audio, and memory holds blocks, so a long song fits on an iPhone.
* `decisions/0016-stem-files-are-16-bit.md`: stem files in browser storage hold 16-bit PCM, and the mix and source files 32-bit float.
* `decisions/0017-the-main-thread-reads-ahead.md`: async reads on the main thread keep a read-ahead buffer in front of the play head.
* `decisions/0018-f16-weights-on-the-gpu.md`: the GPU keeps the f16 weight matrices of an f16 model file as f16, and computes in f32.
* `decisions/0019-a-decode-worker-crate.md`: a page-side worker crate that takes `engine` decodes a song in blocks into browser storage.
* `decisions/0020-memory-path-limit-shares-lanes.md`: the memory path's limit shrinks with the lanes that the page holds in memory, and an open that decodes on the page keeps it (accepted).
* `decisions/0021-saves-go-through-browser-storage.md`: every save writes a 16-bit WAV save file in browser storage, the worker encodes FLAC and MP3 from it into a save file of its own, and the page offers the file (accepted).
* `decisions/0022-a-gpu-that-changes-f16-weights-keeps-f32.md`: a GPU whose f16 weight kernels do not give the f32 kernels' output bit for bit keeps f32 weights (accepted).
* `decisions/0023-orchestrated-mode-for-big-tasks.md`: a big task runs in orchestrated mode after one message up front with the maintainer's open choices (accepted, amended on 2026-11-01).
* `decisions/0024-what-a-review-round-fixes.md`: rounds 1 to 3 fix every confirmed finding; later rounds fix only blockers, significant should-fix and strict-rule findings (accepted).
* `decisions/0025-a-model-for-each-agent-role.md`: each agent role gets a model and an effort, chosen by a measurement on logged findings (accepted).
* `decisions/0026-local-checks-by-tier.md`: local checks run by tier and by changed paths; the full set before a push (accepted).
* `decisions/0027-pr-body-and-attention-comments.md`: a PR body with a summary for people and a section for agents, and inline comments where a person must look (accepted).
* `decisions/0028-m4a-with-alac-as-the-save-format.md`: the app saves 16-bit stereo ALAC M4A, written by the Pure crate `m4a` with a safe port of `alac-encoder` 0.3.0 (accepted, amended 2026-11-08 and 2026-11-10).
* `decisions/0029-m4a-is-apache-2-only.md`: the crate `m4a` is Apache-2.0 only, since its ALAC encoder is a port of Apple's Apache-2.0 reference (accepted).
* `decisions/0030-the-save-check-counts-the-heap.md`: a count of the page's Rust heap for the memory check of `e2e save` (rejected; the check keeps the memory's growth, with a bound of 3 MiB).
* `decisions/0031-the-push-tier-runs-the-perf-gate.md`: tier `push`, when asked, runs `e2e perf --gate` in Chrome and Safari when `STEMYLA_PERF_WEIGHTS` names the model and the paths change GPU or worker code (accepted).
* `decisions/0032-a-write-worker-crate.md`: a page-side worker crate writes the page's song-sized files through sync access handles, since Safari keeps a swap file of each write stream that closes (accepted).
* `decisions/0033-share-tags-and-a-drawn-share-image.md`: the head tags for search and link previews, and the icons and share image that `xtask brand` draws (accepted).
* `decisions/0034-the-share-image-at-the-site-root.md`: `publish` copies the newest build's `og.png` to the site's root, so the share image's URL stays the same across builds (accepted).
* `decisions/0035-a-capture-is-kept-as-a-song.md`: a tab capture of "Listen…" is kept as a song in browser storage, with a rights notice in the source dialog (accepted).
* `decisions/0036-engine-takes-stem-protocol.md`: `engine` takes `stem-protocol` for the peak columns, so the page and the stem worker make them with one code (accepted).
* `decisions/0037-preload-only-the-apps-module.md`: the page preloads only `app.js` and `app_bg.wasm`, since Trunk preloads the snippets of a shared folder in the order that the builds end (accepted).
* `decisions/0038-an-extension-point-for-another-page.md`: a page of another crate extends the app through one trait and a `Host`, and a song whose stems arrive later is a session with a key file (accepted).
* `decisions/0039-an-encode-worker-crate.md`: a page-side worker crate has all the encodes, with a plain `fma` that makes a FLAC encode about three times as fast (accepted).
* `reviews/`: the log of the review rounds of each PR branch, one file for each branch, which step 11 of the `review-rounds` skill writes.  Read it to see what a review found and what it cost.  Beside the branch logs, `reviews/replay.md` records harness phase 3's replay of six old review rounds (M5), with its ground truth.

## References

Distilled facts from outside the repo, each with its source and the date it was checked.

* `references/browser-quirks.md`: Safari, Web Audio and WebGPU behaviour the code works around.
* `references/webgpu-limits.md`: the WebGPU default limits every kernel must fit (GPU-1).
* `references/webkit-bug-workgroup-zero-init.md`: a WebKit bug text for the maintainer to file: Safari sets workgroup memory to zero with one thread.
* `references/webkit-bug-writable-swap-file.md`: a WebKit bug text for the maintainer to file: Safari keeps the temporary file of each OPFS write stream that closes.
* `references/local-browser-testing.md`: running `xtask web-test` and `xtask e2e` on the maintainer's Mac: Safari, Chrome, model files and known local failures; reading an iPhone's memory kills.

## Conventions

These are what `docs-check` holds the docs to:

* Paths in code spans (`engine/src/song.rs`) exist, relative to the repo root, to the doc's own folder or, inside `docs/`, to `docs/`.  Plans, decisions and review logs are exempt: plans name files still to be made, and decisions and review logs are records of their time.  Name files, functions and types rather than linking to lines that move; `file.rs:12` is fine for evidence, and the check ignores the line.
* IDs are defined once, as a `### ID: title` heading in `invariants.md` or `tech-debt.md`, and never reused; every `###` heading there is an ID.  A mention of an ID whose prefix is in use (MEM, TD, ...) must be defined; an unknown prefix cannot be told from text such as `SHA-256`, so it is not checked.  A closed ID is a `* ID: ...` bullet under `## Closed`.  Only plans, decisions and review logs may name it, and it cannot be defined again.
* The tests an invariant names on its `* Enforced by:` line exist.
* Every workspace crate is listed in the layout of `CLAUDE.md` and `README.md` and under the crates of `ARCHITECTURE.md`.
* Decisions are numbered `0001-...` with no gaps and carry a `Status:` line.
* Plans live in `plans/active/` or `plans/completed/` and keep the living sections listed in `plans/PLANS.md`.  An active plan of more than 3 milestones also has a "How the work runs" section (decision 0023).
* Every rule in `.claude/rules/` has `paths:` frontmatter whose globs match files.
* `CLAUDE.md` stays within 100 lines, and its rules section lists exactly the current rules in `invariants.md`.
* `working-with-agents.md` names every `xtask` command and every project skill, subagent and command in `.claude/`.
* A review log in `reviews/` with a `Significant` column follows the fix rule of decision 0024.  Each row gives a fix or a reason for no fix, as its round and its finding allow.

# The save limit of `e2e save`, and one `index.html` for each build

Two faults that the private fork found (its plan P-0002, PTD-15 and PTD-16), fixed in the open repo first.  One branch, `fix/save-limit-and-first-build`, and one PR.

## Purpose

* PTD-15: the save during playback of `e2e save` failed its limit of 120 s on a fork runner (127.9 s, fork CI run 50345076529).  The limit must come from measured CI runs, with a margin and a proof.
* PTD-16: two builds of one commit gave two `index.html` files.  One build from a clean checkout must give the final `index.html`, with a test that fails first.

## Context and orientation

* `PLAYING_SAVE_MS` in `xtask/src/e2e/save.rs` is the limit of the save during playback, with animation frames of `LONG_FRAME_MS` (125 ms).  The wait for the save's offer has its own cap, `save_cap_s(600)`, 180 s.
* `app/index.html` names four Rust pipelines of Trunk: the app and three workers.  `app/Trunk.toml` holds Trunk's settings.  `xtask publish` builds the site with Trunk and checks each build with `check_build` (`xtask/src/publish.rs`).  CI's `browser-tests` job builds with Trunk, then runs `e2e smoke` and the other scenarios.

## Decisions for the maintainer

* PTD-16 fix (answered 2026-12-19: option a, decision 0037).  a) `pattern_preload` in `app/Trunk.toml`, a small change of the page's preloads.  b) A `post_build` hook with a new `xtask` command.  c) A report to Trunk and a TD.  Recommendation: a), the only option with no new tool.

## Plan of work

1. M1, measure: mine the logs of past `browser tests (Chrome)` jobs for the time of the save during playback.  Run `e2e save` 10 times on the CI runner with a temporary workflow, 5 runs with the test and Chrome held to 2 CPUs.  Acceptance: the times, in the doc comment of `PLAYING_SAVE_MS`.
2. M2, the limit: set `PLAYING_SAVE_MS` from the longest time, with a margin, below the wait cap (a `const` assert).  Acceptance: `cargo test -p xtask`.
3. M3, one `index.html`: find the cause in Trunk's source, add the checks, see them fail on a build of `main`, then set `pattern_preload`.  Acceptance: `e2e smoke` fails on a build of `main` and passes after the change.  Two builds from a clean checkout give the same `index.html`.

## Validation and acceptance

* `cargo run -p xtask -- check --tier push`.
* `cargo run -p xtask -- e2e smoke --browser chrome` after `(cd app && trunk build --release)`.
* CI green on the PR, with `e2e save` and `e2e smoke` in `browser tests (Chrome)` and `browser tests (macOS)`.

## Idempotence and recovery

Each step can run again.  The temporary workflow `.github/workflows/measure-save.yml` ran on a push to the branch only, and a later commit removed it.  To undo the PTD-16 fix, remove `pattern_preload` and the two checks together.

## Progress

* [x] 2026-12-19: M1.  270 past jobs (2026-11-11 to 2026-12-17) took 36.1 to 72.2 s.  Run 50418687038: 55.3 to 61.9 s on 4 CPUs, 57.8 to 113.2 s on 2 CPUs.
* [x] 2026-12-19: M2.  `PLAYING_SAVE_MS` is 160 s.
* [x] 2026-12-19: M3.  Cause found, maintainer chose option a, checks failed first, `pattern_preload` set.  `e2e smoke` in Chrome failed on the build of `main` (18 snippet preloads) and passed after the change.  Two `trunk build --release` in a new worktree with an empty `target/` gave byte-identical `index.html` files (`cmp`).
* [x] 2026-12-19: review round 1: 2 confirmed should-fix (the frame-time proof of the limit, and a missed mutant of the preload check of `smoke`) and 4 nits, fixed in `301a7f3`.  Mutants: 7 tested, 6 caught, 1 missed.
* [x] 2026-12-19: review round 2: 6 nits, fixed in `aaef516`.  Mutants: 6 tested, 6 caught.
* [x] 2026-12-19: review round 3: 3 nits, fixed in `3b03f0a`.  Mutants: 2 tested, 2 caught.  The last round under decision 0024.  Log: `docs/reviews/fix-save-limit-and-first-build.md`.
* [x] 2026-12-19: CI green on the PR before the close-out commit.

## Surprises and discoveries

* 2026-12-19: GitHub gives a public repo's Linux runner 4 CPUs and a private repo's 2 CPUs ([GitHub docs](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)).  The fork runs on 2 CPUs.  With the test and Chrome held to 2 CPUs, 2 of 5 runs logged mean frames of 233 and 250 ms in the frames check, and the save took 104.8 and 113.2 s.  Each save took 435 to 442 frames, so its time follows the frame time.
* 2026-12-19: PTD-16 is a race, not a first and a second build.  The four pipelines share `target/wasm-bindgen/release`, and the app's pipeline preloads each snippet that the folder holds when it copies it.  gh-pages build `ef9f62328213` preloads the snippets of two workers of three.

## Decision log

* 2026-12-19, agent: normal mode, not orchestrated.  The plan has 3 small milestones, one decision point, and one session.
* 2026-12-19, agent: the measure uses the 270 past CI jobs as well as 10 new runs.  New runs on 4 CPUs alone could not show the fork's 2-CPU runner, so 5 runs hold Chrome to 2 CPUs.
* 2026-12-19, agent: the limit is 1.25 times the longest time (127.9 s), rounded up to 160 s, below the wait cap of 180 s.  Each save took 435 to 442 frames, so 160 s holds a mean frame of up to 362 ms, 1.25 times the fork's 289 ms.  No new machinery.
* 2026-12-19, agent: the fork's 127.9 s is one sample.  A 2-CPU runner with a mean frame over 362 ms fails the check, and its log gives the frames and the time.
* 2026-12-19, maintainer: option a of the PTD-16 fix (decision 0037).

## Outcomes and retrospective

* PTD-15: `PLAYING_SAVE_MS` is 160 s, from 280 CI runs and the fork's one 2-CPU time, with a proof in frame times.  No new machinery.
* PTD-16: the cause is a race on Trunk's shared wasm-bindgen folder, not first against second build.  `pattern_preload` makes each build give the same `index.html`.  `e2e smoke` (Chrome and Safari) and `check_build` fail a page that preloads a snippet.  The page loses its 11 snippet preloads (decision 0037, TD-131).
* Not done: a report to Trunk (TD-131), which is the maintainer's choice.
* Next time: read the frame count of each save from the logs before the proof, not after a review asks for it.

# Fork guards

## Purpose

A fork of this repo must not publish, and can skip the costly macOS job.  This plan lands guards that are true in the open repo, `lloydmeta/stemyla`, so the guards change nothing for this repo's CI.  A fork with the same CI lines can then merge from this repo with no conflict.

## Context and orientation

* `.github/workflows/ci.yml`: the jobs `test`, `browser-tests`, `macos` and `publish`.
* `xtask/src/publish.rs`: `xtask publish`, which pushes `gh-pages` to a remote.  Its tests are in `xtask/tests/publish.rs`.
* `xtask/src/e2e.rs`: `Page::drop_files`, which fetches each file of a drop in the page.  Its error said only "Failed to fetch" on a private repo's runner.
* Docs that say that CI publishes, or that CI runs the macos job, the Safari tests or the real AAC encode.

## Plan of work

1. CI: the guard `github.repository == 'lloydmeta/stemyla'` on the jobs `macos` and `publish`.  `CARGO_PROFILE_DEV_DEBUG: line-tables-only` in the workflow's `env`.  A limit of 75 minutes on the job `test`.  A `df -h / /tmp` step at the end of `browser-tests`.  Acceptance: the tests that read `ci.yml` pass (`the_ci_job_limit_holds_its_save_steps`, `publish_waits_for_every_other_ci_job`), and `only_the_open_repo_runs_macos_and_publish` reads the guards, and CI passes on the PR.
2. The drop's error names the step that fails: the fetch, or the read of the body, with status and length.  The catch keeps the first error when `navigator.storage` is absent.  Acceptance: `e2e smoke` drops a URL on port 1 and checks the error text, in Chrome, and in the open repo also in Safari.  A second drop reads a body that fails, with `navigator.storage` absent.
3. `xtask publish` refuses a push remote that is not the open repo.  Acceptance: `publish_pushes_only_to_the_open_repo` and `only_a_url_of_the_open_repo_is_the_open_repo` fail before the change and pass after it.
4. Docs (DOC-1): "in the open repo" on each text that says CI publishes or runs the macos job.  `license.workspace = true` for `engine`, `app` and `xtask`.  Not for `dsp`: `DSP_MANIFEST` in `xtask/src/rules.rs` holds its manifest's text (DSP-1), so the change is more than one line.  Acceptance: `cargo run -p xtask -- docs-check` passes.

## Validation and acceptance

* `cargo run -p xtask -- check --tier push`.
* `cargo test -p xtask --test publish`.
* CI passes on the PR, the macos job included.

## Idempotence and recovery

Each step is a plain edit.  A revert of the branch's commits undoes it.

## Progress

* [x] 2026-12-14: steps 1 to 4 written (`edfaee3`).
* [x] 2026-12-14: review round 1: 4 should-fix and 1 missed mutant confirmed and fixed, 1 refuted, 8 nits fixed (`8b678a4`).
* [x] 2026-12-14: review round 2: 1 should-fix confirmed and fixed, 5 nits fixed, 1 nit on a decision record not changed (`e390b20`).
* [x] 2026-12-14: review round 3: 2 should-fix confirmed and fixed, 2 nits fixed (`f459ce1`).
* [x] 2026-12-14: review round 4: 1 should-fix confirmed and fixed, 2 nits reported (`0062761`).
* [x] 2026-12-14: review round 5: no findings.  It is the last round (decision 0024).  The log is `docs/reviews/fork-guards.md`.

## Surprises and discoveries

* 2026-12-14: in a private repo's CI, the step names of `Page::drop_files` showed the failed step of a drop.  The fetch of a 10 MB file gave status 200, and the read of its body failed.  The `df -h` step of `browser-tests` comes from this run.
* 2026-12-14: `git remote get-url` gives the URL after git's `insteadOf` rewrites.  So the guard reads the configured URLs, and the tests send the open repo's URL to a local bare remote with `insteadOf`.

## Decision log

* 2026-12-14, maintainer: not orchestrated.  The comments are in neutral text on purpose, so they can differ from the comments of a fork.  The macos job stays a required check here.
* 2026-12-14, agent: the guard of `xtask publish` runs only when the publish pushes.  Reason: `--no-push` writes only the local branch, and the offline publish (`--remote . --no-push`) must still run.
* 2026-12-14, agent: the check of the drop's error text is a step of `e2e smoke`, which CI runs in Chrome, and in the open repo also in Safari.  Reason: the fake WebDriver of the unit tests runs no JavaScript.

## Outcomes and retrospective

* The guards, the CI lines and the drop's error text are in.  `xtask publish` refuses a push remote that is not the open repo.
* Tests: `only_the_open_repo_runs_macos_and_publish` reads the guards.  `publish_pushes_only_to_the_open_repo` and `only_a_url_of_the_open_repo_is_the_open_repo` cover the remote check.  `e2e smoke` checks both stages of a failed drop, in Chrome and Safari on this Mac.
* Not done: the licence line of `dsp`, since `DSP_MANIFEST` holds its manifest's text.
* Rounds 2 to 4 each found a new form that the text check of the guards passed.  The check now guards against a mistake only.  Two forms stay open as nits (4-2, 4-3).

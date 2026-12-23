# The publish guard checks what it publishes

## Purpose

A publish that pushes must put on the open `gh-pages` only builds of public commits.  Such a build has no uncommitted change, and it goes on top of the open `gh-pages` itself.  Today `xtask publish` checks only the URL that it pushes to.  So a checkout of a fork, or a clone whose fetch URL is another repo, can publish a build that the open repo does not hold.  This plan adds the checks of the content to the guard.

## Context and orientation

* `xtask/src/publish.rs`: `publish` runs the steps of the module doc.  `refuse_foreign_push` refuses a push URL that is not the open repo (`names_open_repo`).  It reads the configured URLs, before git's `insteadOf` rewrites.  `push_urls` gives the `pushurl` values, else the `url` values, else the remote name.
* `fetch_published` reads the publish branch from `o.remote`, which is the remote's fetch URL.  It uses the local branch as it is when the remote has none.  The new commit takes that branch as its parent, and copies the kept builds from it byte for byte.
* `skip_reason` (`--skip-if-behind`, which CI uses) skips a commit that would roll the site back.  A skip publishes nothing.
* `deploy` commits the site and pushes it.  After `--no-push`, it prints "push later with: git push {remote} {branch}".
* `docs/publishing.md` (line 16) documents a publish of uncommitted changes with `--allow-dirty`.  Line 19 says that a fork's checkout does not publish.
* `xtask/tests/publish.rs` runs `publish` with a fake Trunk against local bare repos.  `remote_as` sends the open repo's URL to a bare repo with `url.<base>.insteadOf`, so no test uses the network.  `publish_refuses_uncommitted_changes_before_the_build` passes a push with `--allow-dirty` today.
* `docs/tech-debt.md` has no entry for this gap.

Terms:

* A public commit of a URL: a commit that a branch of the repo at that URL holds, as its tip or an ancestor of its tip.
* Push URLs and fetch URLs: the URLs of `push_urls`, and the remote's `url` values (else the remote name).

## Plan of work

One step, one signed commit after `cargo run -p xtask -- check --tier commit` (GIT-2).  The tests come first, and cases 4 to 10 fail on an assert before the code.

### Step 1: the rules

Each rule is for a publish that pushes.  `--no-push` skips them all.  In the order of `publish`:

1. Each URL of the remote names the open repo: each fetch URL and each push URL.  Reason: `fetch_published` reads the parent of the new commit and the kept builds from the fetch URL.  A fetch URL of another repo can bring the builds of that repo to the open `gh-pages`.
2. `--allow-dirty` is refused.  Reason: an uncommitted change is not public.
3. `fetch_published` and `skip_reason` run as now.  A skip publishes nothing, so it comes first.
4. HEAD is public at each push URL.  For each push URL, `git ls-remote --heads <url>` gives the branch tips.  `git fetch --quiet --no-tags --refmap= <url> <each branch ref>` gets their objects into `FETCH_HEAD` only.  HEAD must be one of those tips or an ancestor of one (`git merge-base --is-ancestor`).  Else the publish stops.  A failed git command stops it too.
5. When the remote has no publish branch but a local one exists, the publish stops.  The message tells the person to delete the local branch.  Reason: a local branch can hold a build of `--no-push`.  A larger option, a commit with no parent that replaces the local branch, needs a change of the `update-ref` of `commit_tree`.
6. All the checks run before the build.

With `--no-push`, the hint "push later with" comes only when HEAD and the tree pass rules 2 and 4: a clean tree, and HEAD public at each push URL.  Else the publish says that this build must not go to the open repo.

The limit: the check of the tree reads tracked files only.  An untracked file can still change a build.

The cost: a publish of uncommitted changes goes.  `--no-push` still builds them for a local look.  A preview of a pushed branch stays, since rule 4 takes any branch of the open repo.  Each such commit is public already.

Test cases, in `xtask/tests/publish.rs`.  Each refused case also checks that no build ran and that the bare repos did not change:

1. A push of the tip of the remote's `main`, clean: passes (regression guard).
2. A push of an older commit of `main`, clean: passes (regression guard).
3. A push of the tip of another branch of the remote: passes (regression guard).
4. A push of a commit on no branch of the remote: refused.
5. A push with `--allow-dirty` of a commit on `main`, also with a clean tree: refused.  This changes `publish_refuses_uncommitted_changes_before_the_build`.
6. A remote whose `url` is another repo and whose `pushurl` is the open repo: refused by rule 1.
7. A remote with two push URLs that each name the open repo, sent to two bare repos, where HEAD is on a branch of only one: refused.
8. The remote has no `gh-pages`, and a local `gh-pages` exists: refused, with the message of rule 5.
9. A local branch `main` that holds a commit that the remote lacks, with HEAD on it: refused.
10. `--no-push` with a commit on no branch: passes, with no push hint.
11. `--no-push` with a commit on `main` and a clean tree: passes, with the push hint (regression guard).
12. `--skip-if-behind main` on the tip: passes, as before (regression guard).
13. `--skip-if-behind main` with a HEAD on no remote branch: `Ok` with the skip, as `publish_skips_a_commit_that_is_not_on_the_source_branch` asserts now (regression guard of the order).

The same commit corrects step 1 of the module doc of `xtask/src/publish.rs`, the doc of `skip_reason` and `docs/publishing.md` (DOC-1).

Acceptance: `cargo test -p xtask --test publish` passes, and cases 4 to 10 fail before the change.

## Validation and acceptance

* `cargo test -p xtask --test publish`.
* `cargo run -p xtask -- check --tier push` and `cargo build -p xtask`.
* Review rounds by the stop rule of decision 0024, then CI on the PR.

## Idempotence and recovery

Each step is a plain edit of code, tests and docs.  The tests write only under the system's temporary folder.  A revert of the branch's commits undoes the change.  No step publishes or pushes (GIT-1).

## Progress

* [x] 2026-12-24: the plan.
* [ ] Step 1: the rules, the tests and the docs.
* [ ] Review rounds.

## Surprises and discoveries

* 2026-12-24: none yet.

## Decision log

* 2026-12-24, agent: rule 4 takes any branch of the open repo, not only `main`.  Reason: a preview of a pushed branch stays, and each such commit is public already.

## Outcomes and retrospective

* 2026-12-24: not done yet.

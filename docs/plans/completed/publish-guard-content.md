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
6. All the checks run before the build.  After the build, a change of HEAD, or a change in the lines of `git status --porcelain --untracked-files=no`, stops the publish (review round 3).  A change that is undone before the build ends passes this check, also for a push.  An edit that leaves those lines the same passes it too (review round 5).

With `--no-push`, the hint "push later with" comes only for a clean tree, when rules 1, 4 and 5 would pass for a push.  When no push URL names the open repo, such as with `.`, the note says that the build is local only.  Else the note says that this build must not go to the open repo.  A fetch URL of another repo gives that note too (review round 2).  A git failure in the note does not stop the build (review round 1).

The limit: the check of the tree reads git's view of tracked files.  An untracked or ignored file can still change a build.  So can a file marked skip-worktree or assume-unchanged, and config or environment outside the repo.  The check after the build compares only HEAD and the lines of `git status`, so a change that is undone before the build ends passes it.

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
* [x] 2026-12-24: step 1: the rules, the tests and the docs.  Before the code, the tests of cases 4 to 10 failed on an assert: the publish passed (cases 4 to 9), or the note held the push hint (case 10).
* [x] 2026-12-24: review round 1: 6 should-fix and 5 nits, each fixed, with tests (1-1 to 1-11).  The fixes failed first on an assert, but 1-3 and 1-5, which are regression guards.  Each guard fails with the mutant of its finding.
* [x] 2026-12-24: review round 2: 1 should-fix and 4 nits, each fixed (2-1 to 2-5).  The test of 2-1 failed first on its assert: the note was the push hint.
* [x] 2026-12-24: review round 3: 2 should-fix and 5 nits, each fixed (3-1 to 3-7).  The tests of 3-1 and 3-2 failed first on their asserts: the publish passed after an edit during the build, and the note was "local only".  The test of 3-3 is a regression guard.
* [x] 2026-12-24: review round 4: 1 should-fix fixed (4-1): the docs of the check after the build now say what it compares.  The test `a_further_edit_of_a_changed_file_gives_no_push_hint` is a regression guard.  4-2 to 4-5 are reported, not fixed (late round).
* [x] 2026-12-24: review round 5: 2 should-fix fixed (5-1, 5-2).  The docs of the check after the build say what it compares, and its gaps.  The test of 4-1 no longer pins the gap.  5-3 is reported, not fixed (late round).
* [x] 2026-12-24: review round 6: 3 agents, 0 confirmed findings, 4 nits reported, not fixed (6-1 to 6-4).  The stop rule of decision 0024 holds.  The log is `docs/reviews/fix-publish-guard-content.md`.

## Surprises and discoveries

* 2026-12-24: rule 5 also refuses the last publish of `publish_pushes_only_to_the_open_repo`.  That test makes a local `gh-pages` with `--no-push` first, so it now deletes that branch before its push.
* 2026-12-24: a local `gh-pages` with a commit of `--no-push` on top of the remote's branch is refused already.  `fetch_published` does not force its fetch, so git refuses to move the branch back.  The test of case 8 now asserts it.
* 2026-12-24: a test cannot read what `publish` prints.  So the note after `--no-push` is the value of `no_push_note`, and the tests of cases 10 and 11 assert that value.
* 2026-12-24, review round 1 (1-4): a second `--no-push` on a local `gh-pages` that the remote lacks gave the push hint, though the branch held a build of a private commit.  A push by hand then sent that build to the open repo.
* 2026-12-24, review round 1 (1-2): a push URL that git could not read stopped a clean `--no-push` before the build.  The docs said that `--no-push` takes any remote.
* 2026-12-24, review round 1 (1-2): with `pushurl = no_push`, the note now says that the build is local only, since that URL names no open repo.  So the test of the failed check uses an open repo URL that git sends to a missing folder.

## Decision log

* 2026-12-24, agent: rule 4 takes any branch of the open repo, not only `main`.  Reason: a preview of a pushed branch stays, and each such commit is public already.
* 2026-12-24, agent: rule 1 reads the push URLs first, then the fetch URLs.  Reason: the refusals of a push URL keep their text, and a fetch URL gets "fetches from".
* 2026-12-24, agent: `publish` finds the note of `--no-push` before the build, and prints it after the commit.  `deploy` prints only "not pushed (--no-push)".  Reason: all checks run before the build, and a git failure in the note stops the publish (fail closed).  Replaced in review round 1 (1-2).
* 2026-12-24, agent: the hint follows rules 2 and 4 only, as the plan says.  A hint to push to a remote that is not the open repo does not reach the open repo, and rule 1 refuses such a publish that pushes.  Replaced in review round 1 (the next lines).
* 2026-12-24, agent (review round 1, 1-1): `publish` gives the note as `Option<String>`, and `main` prints it.  The tests assert the value that `publish` gives.
* 2026-12-24, agent (review round 1, 1-4 and 1-10): the hint follows rules 1, 2, 4 and 5.  A push URL of another repo gives the note "local only".  Replaced in review round 2 (2-2).
* 2026-12-24, agent (review round 1, 1-2): a failed git command in the note gives the note "must not go to the open repo", with the reason.  It does not stop the build.
* 2026-12-24, agent (review round 2, 2-1): one helper, `foreign_url`, gives the first URL of the remote that is not the open repo, with its role.  `refuse_foreign_push` and `no_push_note` both use it.  A foreign push URL gives "local only", also when the fetch URL is foreign too, as for `--remote .`.  A foreign fetch URL alone gives "must not go to the open repo".
* 2026-12-24, agent (review round 2, 2-2): the hint uses the clean tree, not `--allow-dirty`.  The docs and the plan say "a clean tree".  Reason: a build of a clean tree is the same with or without `--allow-dirty`.
* 2026-12-24, agent (review round 3, 3-1): after the build, `publish` reads HEAD and the list of changed tracked files again.  A change of HEAD, or a change in the lines of `git status --porcelain --untracked-files=no`, stops the publish with an error, also for `--no-push`.  Reason: the build may not match the checks, and an error is the simplest fail-closed result.  This was a gap before this branch too.
* 2026-12-24, agent (review round 3, 3-2): the note is "local only" only when no push URL names the open repo.  With one open push URL and one foreign push URL, the note says that the build must not go to the open repo.
* 2026-12-24, agent (review round 4, 4-1): the docs of the check after the build are narrow, and the code does not change.  The check compares HEAD and the lines of `git status --porcelain --untracked-files=no`.  So a further edit of a file that has changes already passes it.  Replaced in review round 5 (5-1, 5-2): a change that is undone before the build ends also passes, also for a push.  The test `a_further_edit_of_a_changed_file_never_gives_the_push_hint` accepts an error of a stricter check, or a note that is not the push hint.  It does not pin the gap.
* 2026-12-24, agent: two more tests: `a_commit_is_public_only_where_a_branch_holds_it` (a URL with no branch, and a URL that git cannot read), and a second publish in case 2 on top of the remote's `gh-pages`.

## Outcomes and retrospective

* Done on 2026-12-24.  A publish that pushes now puts on the open `gh-pages` only builds of public commits, on top of the open `gh-pages`.  It refuses a fetch URL or a push URL of another repo, `--allow-dirty`, a HEAD on no branch of a push URL, and a local `gh-pages` that the remote lacks.  It checks HEAD and the changed tracked files again after the build.
* After `--no-push`, `publish` gives a note.  The note holds the push hint only for a clean tree, when the checks of the URLs, of HEAD and of the local branch would pass.  Else it says that the build is local only, or must not go to the open repo.
* Tests: the 13 cases of the plan, and more tests from the review rounds.  Cases 4 to 10 failed first on an assert.  Mutants: 55 tested in rounds 1 to 4, 53 caught, 2 unviable, none missed.
* Not done: the limits stay, as `docs/publishing.md` says.  The checks read the configured URLs, before `insteadOf`.  The check of changes reads git's view of tracked files.  A change that is undone before the build ends passes the check after the build.  The 4 nits of round 6 are reported, not fixed.
* In review round 5, one reviewer ran `sed` in the worktree of another reviewer, after its own `git worktree add` failed.  It put the line back at once.  The docs reviewer that owned that worktree read `git diff` before each run, and a validator reproduced its results.  Next time, give each reviewer the name of its own worktree.
* Six review rounds.  Most findings were in the note of `--no-push`, which the first plan gave too little thought.  Next time, list each path to the push hint in the plan as a test case, with each kind of remote and local branch.

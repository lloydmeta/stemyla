# Review log

## Findings

| Date | Round | Commit | Finding | Reviewers | Severity | Significant | Kind | Rule | Where | Claim | Verdict | Repeat of | Action |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 2026-12-09 | 1 | b7bd259 | 1-1 | reviewer, cargo-mutants | should-fix | no | weak-test | VERIFY-1 | app/src/listen.rs:1372 | no test has a pixel where only one of low and high is finite, so the mutant `&&` to `\|\|` in `wave_pixels` passes | confirmed | none | fe56367 review round 1 fixes |
| 2026-12-09 | 1 | b7bd259 | 1-2 | reviewer | nit | - | weak-test | VERIFY-1 | app/src/listen/growing.rs:298 | only `e2e capture-separate` sees that `Link::trim` logs the wave line | unvalidated | none | fe56367 review round 1 fixes |
| 2026-12-09 | 1 | b7bd259 | 1-3 | reviewer, docs-reviewer | nit | - | doc | DOC-1 | app/src/listen/growing.rs:10 | the module doc names the M2 plan's file as the plan that has M2, with a path that goes stale | unvalidated | none | fe56367 review round 1 fixes |
| 2026-12-09 | 1 | b7bd259 | 1-4 | docs-reviewer | nit | - | doc | TD-21, DOC-1 | docs/ARCHITECTURE.md:146 | two new sentences are stronger than the code: where the wave ends, and when the log line comes | unvalidated | none | fe56367 review round 1 fixes |
| 2026-12-09 | 1 | b7bd259 | 1-5 | docs-reviewer | nit | - | rule | none | docs/plans/active/graphs-while-live-m2.md:73 | added sentences of the plans and of docs/README.md pass the limit of words | unvalidated | none | fe56367 review round 1 fixes |
| 2026-12-09 | 1 | b7bd259 | 1-6 | memory-reviewer | nit | - | weak-test | VERIFY-1 | app/src/listen/growing.rs:260 | no check pins that a draw does not allocate for the scale | unvalidated | none | fe56367 review round 1 fixes |
| 2026-12-09 | 1 | b7bd259 | 1-7 | cargo-mutants | should-fix | - | weak-test | VERIFY-1 | app/src/lib.rs:6904 | no test fails with the mutant `==` to `!=` in `StemApp::lanes_view` | refuted | none | refuted |
| 2026-12-09 | 1 | b7bd259 | 1-8 | cargo-mutants | should-fix | - | weak-test | VERIFY-1 | app/src/lib.rs:3330 | no test fails with the mutant `==` to `!=` in `StemApp::growing_wave_of` | refuted | none | refuted |
| 2026-12-09 | 2 | fe56367 | 2-1 | docs-reviewer | nit | - | doc | DOC-1 | docs/plans/active/graphs-while-live-m2.md:141 | Step 5 of the plan says "to the live edge", and `docs/ARCHITECTURE.md` now says "to the last whole column before the live edge" | unvalidated | none | 42632d0 review round 2 fixes |
| 2026-12-09 | 2 | fe56367 | 2-2 | docs-reviewer | nit | - | doc | none | docs/plans/active/graphs-while-live-m2.md:223 | the two Decision log lines of review round 1 are before an older line, so the log is not in the order of time | unvalidated | none | 42632d0 review round 2 fixes |
| 2026-12-09 | 3 | 42632d0 | 3-1 | reviewer | should-fix | no | weak-test | VERIFY-1 | app/src/listen/growing.rs:296 | no test reads the line that `Link::trim` logs, so a `trim` that logs before it sets the limit passes each test | confirmed | none | 03b9553 review round 3 fixes |
| 2026-12-09 | 3 | 42632d0 | 3-2 | reviewer | nit | - | doc | none | app/src/listen.rs:1363 | after the trim, the last line of the wave reads the whole column that holds the limit, so it can hold samples after the kept song | unvalidated | none | 03b9553 review round 3 fixes |
| 2026-12-09 | 4 | 03b9553 | 4-1 | docs-reviewer | should-fix | yes | doc | DOC-1, TD-21 | docs/ARCHITECTURE.md:146 | the new sentence on the last line of the wave is false when the last kept frame is in the open column of the overview | confirmed | none | 6ba84b0 review round 4 fixes |
| 2026-12-09 | 4 | 03b9553 | 4-2 | docs-reviewer | nit | - | doc | DOC-1 | app/src/listen.rs:1342 | "the whole column that holds the end" is not exact when the end is on a column boundary | unvalidated | none | reported, not fixed |
| 2026-12-09 | 4 | 03b9553 | 4-3 | docs-reviewer | nit | - | rule | none | docs/plans/active/graphs-while-live-m2.md:238 | the first sentence of the Decision log line of finding 3-2 has 31 words | unvalidated | none | reported, not fixed |
| 2026-12-09 | 4 | 03b9553 | 4-4 | docs-reviewer | nit | - | doc | DOC-1 | app/src/listen/growing.rs:259 | two doc comments of `Link` say that the lane draws no frame after the kept song, with no word on the samples of the last column | unvalidated | none | reported, not fixed |
| 2026-12-09 | 5 | 6ba84b0 | 5-1 | reviewer, docs-reviewer | nit | - | doc | DOC-1 | docs/plans/active/graphs-while-live-m2.md:239 | the Decision log line of finding 3-2 still says "the whole column that holds the limit", the wording that round 4 corrected in `docs/ARCHITECTURE.md` | unvalidated | none | reported, not fixed |
| 2026-12-09 | 5 | 6ba84b0 | 5-2 | reviewer | nit | - | doc | DOC-1 | app/src/listen/growing.rs:294 | the doc comment of `Link::trim` says that the waveform ends at the limit, with no word on the last whole column before it | unvalidated | none | reported, not fixed |

## Rounds

| Round | Agents | Tokens | Wall minutes | Interventions | Late review commands | Approvals | Mutants | Baseline agents | Baseline tokens | Baseline wall minutes | Baseline interventions | Baseline approvals | Baseline found |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 1 | 5 | 349152 | 6.2 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 88 (caught 82, missed 3, unviable 3), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 2 | 3 | 178785 | 2.4 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 3 | 2 | 117655 | 3.7 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 4 | 4 | 148056 | 2.4 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 5 | 2 | 80519 | 1.1 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |

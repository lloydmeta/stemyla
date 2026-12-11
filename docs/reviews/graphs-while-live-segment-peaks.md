# Review log

## Findings

| Date | Round | Commit | Finding | Reviewers | Severity | Significant | Kind | Rule | Where | Claim | Verdict | Repeat of | Action |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 2026-12-10 | 1 | 23565c6 | 1-1 | reviewer | should-fix | no | weak-test | VERIFY-1 | app/src/separator.rs:430 | no test fails when the peaks of a `segment` go to the preview of a job that is not the front job | pre-existing | none | e72c5fc review round 1 fixes |
| 2026-12-10 | 1 | 23565c6 | 1-2 | reviewer, wire-reviewer, docs-reviewer | nit | - | doc | none | protocol/src/peaks.rs:4 | three changed doc comments have a line that the edit did not wrap again, and peaks.rs names only a growing lane | unvalidated | none | e72c5fc review round 1 fixes |
| 2026-12-10 | 1 | 23565c6 | 1-3 | memory-reviewer | nit | - | weak-test | VERIFY-1 | app/src/separator.rs:436 | a second `segment` with start 0 in one job gives its peaks to the preview a second time, and no test covers it | unvalidated | none | e72c5fc review round 1 fixes |
| 2026-12-10 | 1 | 23565c6 | 1-4 | docs-reviewer | nit | - | doc | TD-21, DOC-1 | docs/ARCHITECTURE.md:131 | "the page reads no sample for a waveform" is true for a preview lane only | unvalidated | none | e72c5fc review round 1 fixes |
| 2026-12-10 | 1 | 23565c6 | 1-5 | docs-reviewer | nit | - | rule | none | docs/ARCHITECTURE.md:51 | three new sentences have about 29 words each | unvalidated | none | e72c5fc review round 1 fixes |
| 2026-12-10 | 1 | 23565c6 | 1-6 | docs-reviewer | nit | - | doc | none | docs/plans/active/graphs-while-live-segment-peaks.md:195 | "93 % in each browser" gives one figure for two browsers | unvalidated | none | e72c5fc review round 1 fixes |
| 2026-12-10 | 1 | 23565c6 | 1-7 | wire-reviewer | nit | - | bug | none | xtask/src/e2e.rs:3211 | the check of the `segment` peaks says "bit for bit", but JSON drops the sign of -0.0 | unvalidated | none | e72c5fc review round 1 fixes |
| 2026-12-10 | 1 | 23565c6 | 1-8 | reviewer | nit | - | doc | VERIFY-1 | app/src/separator.rs:1838 | two asserts of `a_segment_with_malformed_peaks_fails_its_separation` cannot fail alone | unvalidated | none | e72c5fc review round 1 fixes |
| 2026-12-10 | 1 | 23565c6 | 1-9 | cargo-mutants | should-fix | - | weak-test | VERIFY-1 | protocol/src/lib.rs:886 | no test fails with the mutant: replace Reply::to_js with (Default::default(), Default::default()) | refuted | none | refuted |
| 2026-12-10 | 1 | 23565c6 | 1-10 | cargo-mutants | should-fix | - | weak-test | VERIFY-1 | protocol/src/lib.rs:1126 | no test fails with the mutant: replace put_peaks with () | refuted | none | refuted |
| 2026-12-10 | 2 | e72c5fc | 2-1 | docs-reviewer | nit | - | doc | none | app/src/separator.rs:1715 | the doc comment of test 11 keeps "the page reads no sample for a waveform" | unvalidated | none | 28a34e7 review round 2 fixes |
| 2026-12-10 | 2 | e72c5fc | 2-2 | wire-reviewer | nit | - | doc | none | xtask/src/e2e.rs:3029 | the sign of -0.0 is lost in the browser's JSON text of a number, not in JSON as a format | unvalidated | none | 28a34e7 review round 2 fixes |
| 2026-12-10 | 2 | e72c5fc | 2-3 | reviewer | nit | - | rule | TD-76 | xtask/src/e2e.rs:2966 | the helpers `joined_peaks` and `peaks_difference` have no `stored_stems` prefix, so `xtask attention` gives no hand-run line for them | unvalidated | none | 28a34e7 review round 2 fixes |
| 2026-12-10 | 2 | e72c5fc | 2-4 | reviewer | nit | - | doc | none | xtask/src/e2e.rs:3033 | the doc of the check does not say that a NaN peak crosses as `null` | unvalidated | none | 28a34e7 review round 2 fixes |
| 2026-12-10 | 3 | 28a34e7 | 3-1 | wire-reviewer, memory-reviewer | should-fix | no | rule | TD-76, PROTO-1 | xtask/src/e2e.rs:2945 | the rename of round 2 missed `stored_peaks_problem`, the helper that reads the field `peaks` of `stored` by its name | pre-existing | none | 31153a5 review round 3 fixes |
| 2026-12-10 | 3 | 28a34e7 | 3-2 | wire-reviewer | should-fix | no | weak-test | VERIFY-1 | xtask/src/e2e.rs:2981 | no test gives a value that is not a number inside an array of peaks, so the guard `v.as_f64()` can go with no test failing | pre-existing | none | 31153a5 review round 3 fixes |
| 2026-12-10 | 3 | 28a34e7 | 3-3 | wire-reviewer | nit | - | doc | none | docs/plans/active/graphs-while-live-segment-peaks.md:242 | "the line above" points at a line that is 9 lines up | unvalidated | none | 31153a5 review round 3 fixes |
| 2026-12-10 | 4 | 31153a5 | 4-1 | reviewer | nit | - | doc | DOC-1 | docs/plans/active/graphs-while-live-segment-peaks.md:84 | the plan-of-work text still names `stored_peaks_problem`, which round 3 renamed | unvalidated | none | reported, not fixed |

## Rounds

| Round | Agents | Tokens | Wall minutes | Interventions | Late review commands | Approvals | Mutants | Baseline agents | Baseline tokens | Baseline wall minutes | Baseline interventions | Baseline approvals | Baseline found |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 1 | 6 | 548334 | 23.4 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 32 (caught 29, missed 2, unviable 1), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 2 | 4 | 283869 | 6.0 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 4 (caught 4, missed 0, unviable 0), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 3 | 5 | 254867 | 10.1 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 6 (caught 6, missed 0, unviable 0), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 4 | 2 | 79937 | 2.9 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 3 (caught 3, missed 0, unviable 0), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |

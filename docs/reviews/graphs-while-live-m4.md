# Review log

## Findings

| Date | Round | Commit | Finding | Reviewers | Severity | Significant | Kind | Rule | Where | Claim | Verdict | Repeat of | Action |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 2026-12-10 | 1 | 556962f | 1-1 | reviewer | should-fix | no | weak-test | VERIFY-1 | app/src/listen.rs:1477 | No check pins the column size of the log line of the stem lanes after a join | confirmed | none | 45b536f review round 1 fixes |
| 2026-12-10 | 1 | 556962f | 1-2 | wire-reviewer, docs-reviewer, reviewer | nit | - | weak-test | VERIFY-1 | xtask/src/e2e/capture.rs:2006 | The comment of test 18 claims a tie with the app's line that the assert does not have | unvalidated | none | 45b536f review round 1 fixes |
| 2026-12-10 | 1 | 556962f | 1-3 | memory-reviewer, reviewer | nit | - | other | none | xtask/src/e2e/capture.rs:313 | The rule "each peak from 0 to 1" refuses a peak above 1, and no code on the page limits a stem's magnitude | unvalidated | none | 45b536f review round 1 fixes |
| 2026-12-10 | 1 | 556962f | 1-4 | docs-reviewer | nit | - | doc | none | docs/ARCHITECTURE.md:130 | The new sentence on the check of `e2e capture-separate` has 28 words | unvalidated | none | 45b536f review round 1 fixes |
| 2026-12-10 | 1 | 556962f | 1-5 | docs-reviewer | nit | - | doc | none | docs/ARCHITECTURE.md:146 | The sentence makes the `LaneOverview` the thing that finds its list; `StemOverviews::put` finds the lane | unvalidated | none | 45b536f review round 1 fixes |
| 2026-12-10 | 1 | 556962f | 1-6 | memory-reviewer | nit | - | other | MEM-1 | app/src/listen.rs:1456 | `StemOverviews::clear` builds six new buffers before it drops the six old ones | unvalidated | none | no change: 197 kB one time for each failed capture, and a clear in place needs a change of `engine` |
| 2026-12-10 | 1 | 556962f | 1-7 | cargo-mutants | should-fix | - | weak-test | VERIFY-1 | app/src/lib.rs:3334 | no test fails with this mutant: 3334:43: replace == with != in StemApp::growing_wave_of | refuted | none | refuted |
| 2026-12-10 | 1 | 556962f | 1-8 | cargo-mutants | should-fix | - | weak-test | VERIFY-1 | app/src/lib.rs:3334 | no test fails with this mutant: 3334:35: replace \|\| with && in StemApp::growing_wave_of | refuted | none | refuted |
| 2026-12-10 | 1 | 556962f | 1-9 | cargo-mutants | should-fix | - | weak-test | VERIFY-1 | app/src/lib.rs:3337 | no test fails with this mutant: 3337:83: replace == with != in StemApp::growing_wave_of | refuted | none | refuted |
| 2026-12-10 | 1 | 556962f | 1-10 | cargo-mutants | should-fix | - | weak-test | VERIFY-1 | app/src/lib.rs:3334 | no test fails with this mutant: 3334:21: replace == with != in StemApp::growing_wave_of | refuted | none | refuted |
| 2026-12-10 | 2 | 45b536f | 2-1 | reviewer | nit | - | doc | none | app/src/listen.rs:1476 | The log line of the stem lanes reads its one column size from lane 0 only | unvalidated | none | ab6b758 review round 2 fixes |
| 2026-12-10 | 2 | 45b536f | 2-2 | reviewer | nit | - | other | none | xtask/src/e2e/capture.rs:1139 | A first `stored` of fewer than 256 frames logs a line of 0 columns, which the e2e check refuses | unvalidated | none | no change: the scenario's `stored` has 8,192 frames, and a line of 0 columns fails the check with its text |
| 2026-12-10 | 2 | 45b536f | 2-3 | docs-reviewer | nit | - | doc | none | docs/plans/active/graphs-while-live-m4.md:244 | One sentence of the new Progress line has 29 words | unvalidated | none | ab6b758 review round 2 fixes |
| 2026-12-10 | 3 | ab6b758 | 3-1 | reviewer | nit | - | other | none | xtask/src/e2e/capture.rs:1140 | A quiet first `stored` prints "peak 0.000" for each stem, and the e2e check of the first line then fails | unvalidated | none | no change: the capture starts at the first sound, and the plan asks for the first line |
| 2026-12-10 | 3 | ab6b758 | 3-2 | memory-reviewer | nit | - | doc | none | app/src/listen.rs:1464 | The doc of `StemOverviews::line` states the equal counts for each stem, and the code keeps them only for the named stems | unvalidated | none | no change: the worker names the 6 stems of `STEMS` in each `stored`, so the sentence holds for each job |

## Rounds

| Round | Agents | Tokens | Wall minutes | Interventions | Late review commands | Approvals | Mutants | Baseline agents | Baseline tokens | Baseline wall minutes | Baseline interventions | Baseline approvals | Baseline found |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 1 | 6 | 395611 | 13.3 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 43 (caught 33, missed 4, unviable 6), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 2 | 4 | 215839 | 2.8 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 3 | 2 | 123893 | 4.1 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |

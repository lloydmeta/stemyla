# Review log

## Findings

| Date | Round | Commit | Finding | Reviewers | Severity | Significant | Kind | Rule | Where | Claim | Verdict | Repeat of | Action |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 2026-12-09 | 1 | e97d4d2 | 1-1 | reviewer, memory-reviewer | should-fix | no | weak-test | VERIFY-1 | engine/src/overview.rs:226 | No test pins the operand order of the join of the pending column with the next first column | confirmed | none | 9cdfbdd review round 1 fixes |
| 2026-12-09 | 1 | e97d4d2 | 1-2 | memory-reviewer | should-fix | no | weak-test | MEM-4, VERIFY-1 | engine/src/overview.rs:167 | No test pins the size of the reserve of a lane's columns | confirmed | none | 9cdfbdd review round 1 fixes |
| 2026-12-09 | 1 | e97d4d2 | 1-3 | reviewer | nit | - | doc | none | docs/plans/active/graphs-while-live-m1.md:109 | The NaN rule does not say that the pending path and a join of whole columns can differ for 4 or more first columns | unvalidated | none | 9cdfbdd review round 1 fixes |
| 2026-12-09 | 1 | e97d4d2 | 1-4 | memory-reviewer | nit | - | doc | none | engine/src/overview.rs:215 | The doc of GrowingOverview::scale does not name the allocation of overview_scale | unvalidated | none | 9cdfbdd review round 1 fixes |
| 2026-12-09 | 1 | e97d4d2 | 1-5 | docs-reviewer | nit | - | rule | none | docs/ARCHITECTURE.md:45 | The new sentence of the engine bullet has 29 words | unvalidated | none | 9cdfbdd review round 1 fixes |
| 2026-12-09 | 1 | e97d4d2 | 1-6 | docs-reviewer | nit | - | rule | DOC-1 | docs/plans/active/graphs-while-live.md:53 | The parent plan's NaN line was wrong for three commits, until the orchestrator's commit of the plan text | unvalidated | none | no change: the docs agree at HEAD, and a fix needs a rewrite of history |
| 2026-12-09 | 1 | e97d4d2 | 1-7 | docs-reviewer | nit | - | doc | none | engine/src/overview.rs:44 | The doc of overview_scale lists its users without GrowingOverview | unvalidated | none | 9cdfbdd review round 1 fixes |
| 2026-12-09 | 1 | e97d4d2 | 1-8 | docs-reviewer | nit | - | doc | none | docs/plans/active/graphs-while-live-m1.md:121 | Acceptance test 2 says "the same signals and blocks", but test 1 names no blocks | unvalidated | none | 9cdfbdd review round 1 fixes |
| 2026-12-09 | 1 | e97d4d2 | 1-9 | docs-reviewer | nit | - | rule | none | docs/plans/active/graphs-while-live-m1.md:122 | Item 3 says "block size" for the column size | unvalidated | none | 9cdfbdd review round 1 fixes |
| 2026-12-09 | 1 | e97d4d2 | 1-10 | docs-reviewer | nit | - | doc | none | docs/plans/active/graphs-while-live-m1.md:108 | "cannot equal ... for each signal" reads as "for no such signal" | unvalidated | none | 9cdfbdd review round 1 fixes |
| 2026-12-09 | 2 | 9cdfbdd | 2-1 | docs-reviewer | nit | - | doc | DOC-1 | docs/plans/active/graphs-while-live-m1.md:188 | The Decision log reason "needs each first column kept" is too strong | unvalidated | none | 358e92e review round 2 fixes |
| 2026-12-09 | 2 | 9cdfbdd | 2-2 | docs-reviewer | nit | - | doc | DOC-1 | docs/plans/active/graphs-while-live-m1.md:122 | The Acceptance list does not name the new test of the pending join | unvalidated | none | 358e92e review round 2 fixes |
| 2026-12-09 | 2 | 9cdfbdd | 2-3 | docs-reviewer | nit | - | rule | none | docs/plans/active/graphs-while-live-m1.md:123 | The changed sentence of acceptance item 2 has 32 words | unvalidated | none | 358e92e review round 2 fixes |
| 2026-12-09 | 3 | 358e92e | 3-1 | reviewer | should-fix | no | weak-test | VERIFY-1 | engine/src/overview.rs:234 | No test pins that the pending column keeps its earlier first columns across join 2 or a later join | confirmed | none | 99cac60 review round 3 fixes |
| 2026-12-09 | 3 | 358e92e | 3-2 | reviewer | nit | - | doc | none | docs/plans/active/graphs-while-live.md:50 | The acceptance line says "a builder with the doubled column size", but the test compares with dsp::peaks | unvalidated | none | ba732d4 Correct M1's join line in the plan of the waveforms |

## Rounds

| Round | Agents | Tokens | Wall minutes | Interventions | Late review commands | Approvals | Mutants | Baseline agents | Baseline tokens | Baseline wall minutes | Baseline interventions | Baseline approvals | Baseline found |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 1 | 5 | 261714 | 7.4 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 147 (caught 146, missed 0, unviable 1), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 2 | 3 | 145342 | 6.5 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 3 | 2 | 96190 | 4.3 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 4 | 2 | 86960 | 1.7 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |

# Review log

## Findings

| Date | Round | Commit | Finding | Reviewers | Severity | Significant | Kind | Rule | Where | Claim | Verdict | Repeat of | Action |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 2026-12-10 | 1 | 4daf49d | 1-1 | memory-reviewer | should-fix | yes | bug | VERIFY-1 | app/src/store_meta.rs:467 | The write turn is not first in, first out, so `idle` can end before a request that waited first has written | confirmed | none | b4a10be review round 1 fixes |
| 2026-12-10 | 1 | 4daf49d | 1-2 | reviewer | should-fix | no | weak-test | VERIFY-1 | app/src/store.rs:2478 | No test fails when `test_wipe` logs and does not panic | confirmed | none | b4a10be review round 1 fixes |
| 2026-12-10 | 1 | 4daf49d | 1-3 | reviewer, docs-reviewer | should-fix | no | weak-test | VERIFY-1 | app/src/store.rs:2512 | The test of the clear passes without the turn of the task queue that its doc claims | confirmed | none | b4a10be review round 1 fixes |
| 2026-12-10 | 1 | 4daf49d | 1-4 | docs-reviewer | should-fix | no | doc | TD-21, DOC-1 | docs/tech-debt.md:958 | TD-129 says that Forget is offered for the shown session, and it is off while the song plays from storage | confirmed | none | b4a10be review round 1 fixes |
| 2026-12-10 | 1 | 4daf49d | 1-5 | reviewer, memory-reviewer, docs-reviewer | nit | - | doc | DOC-1 | docs/tech-debt.md:960 | TD-129 does not name the removals of files of the folder `saves` | unvalidated | none | b4a10be review round 1 fixes |
| 2026-12-10 | 1 | 4daf49d | 1-6 | memory-reviewer | nit | - | weak-test | VERIFY-1 | app/src/store.rs:2495 | No test tells the two halves of the condition of a failed clear apart | unvalidated | none | b4a10be review round 1 fixes |
| 2026-12-10 | 1 | 4daf49d | 1-7 | docs-reviewer | nit | - | doc | DOC-1 | docs/tech-debt.md:1026 | The closed TD-127 line says that `test_wipe` logs, and it panics now | unvalidated | none | b4a10be review round 1 fixes |
| 2026-12-10 | 1 | 4daf49d | 1-8 | docs-reviewer | nit | - | rule | none | docs/tech-debt.md:1027 | A sentence of 27 words in the closed TD-128 line, and two lists of TD-129 that render as one | unvalidated | none | b4a10be review round 1 fixes |
| 2026-12-10 | 1 | 4daf49d | 1-9 | docs-reviewer | nit | - | doc | DOC-1 | docs/plans/completed/graphs-while-live.md:273 | The completed plan says that TD-128 is new debt, and this range closes it | unvalidated | none | no change: the completed plan is the orchestrator's file, and the checkpoint gives the line |
| 2026-12-10 | 2 | 4fca1f1 | 2-1 | reviewer, docs-reviewer | should-fix | yes | bug | DOC-1, VERIFY-1 | app/src/store_meta.rs:519 | A request for the forgotten session that comes while the removal of `forget` runs writes `sessions/current` again after it | confirmed | none | dae017d review round 2 fixes |
| 2026-12-10 | 2 | 4fca1f1 | 2-2 | docs-reviewer | should-fix | no | doc | none | docs/tech-debt.md:976 | The heading of TD-129 left with no line under Closed, so the ID can be used again | confirmed | none | dae017d review round 2 fixes |
| 2026-12-10 | 2 | 4fca1f1 | 2-3 | docs-reviewer | nit | - | doc | TD-21, VERIFY-1 | app/src/store.rs:1013 | Two docs state that a removal fails while a write of the file runs, which no doc or test measures for the file itself | unvalidated | none | dae017d review round 2 fixes |
| 2026-12-10 | 2 | 4fca1f1 | 2-4 | docs-reviewer | nit | - | rule | none | docs/tech-debt.md:1012 | A sentence of 29 words in the closed TD-128 line, and three tests missing from its list of guards | unvalidated | none | dae017d review round 2 fixes |
| 2026-12-10 | 3 | dae017d | 3-1 | reviewer, memory-reviewer | nit | - | weak-test | VERIFY-1 | app/src/store_meta.rs:528 | The first drop of the wanted session in `hold` has no effect, and no test fails without it | unvalidated | none | efcad23 review round 3 fixes |
| 2026-12-10 | 3 | dae017d | 3-2 | reviewer, docs-reviewer | nit | - | doc | DOC-1 | app/src/store_meta.rs:518 | Three docs say that a waiting request for the forgotten session writes nothing, and it writes when a later request asks for the session again | unvalidated | none | efcad23 review round 3 fixes |
| 2026-12-10 | 3 | dae017d | 3-3 | reviewer | nit | - | other | none | app/src/store.rs:2506 | A request that comes during the turn of the clear writes after it, and the check of the root does not wait for that write | unvalidated | none | efcad23 review round 3 fixes |
| 2026-12-10 | 3 | dae017d | 3-4 | docs-reviewer | nit | - | doc | DOC-1 | app/src/store.rs:1997 | The doc of `make_current` says that the turn covers the removal of the session, and it covers only the removal of the file | unvalidated | none | efcad23 review round 3 fixes |
| 2026-12-10 | 3 | dae017d | 3-5 | docs-reviewer | nit | - | rule | none | docs/tech-debt.md:1013 | Three new sentences of about 27 words | unvalidated | none | efcad23 review round 3 fixes |

## Rounds

| Round | Agents | Tokens | Wall minutes | Interventions | Late review commands | Approvals | Mutants | Baseline agents | Baseline tokens | Baseline wall minutes | Baseline interventions | Baseline approvals | Baseline found |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 1 | 7 | 332991 | 19.1 | 2 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 2 | 5 | 240724 | 8.5 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 16 (caught 10, missed 0, unviable 6), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 3 | 3 | 173518 | 4.9 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 4 (caught 3, missed 0, unviable 1), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |

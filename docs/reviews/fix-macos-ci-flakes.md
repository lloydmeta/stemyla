# Review log

## Findings

| Date | Round | Commit | Finding | Reviewers | Severity | Significant | Kind | Rule | Where | Claim | Verdict | Repeat of | Action |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 2026-12-08 | 1 | 7b94f4b | 1-1 | reviewer, memory-reviewer, supply-chain-reviewer, docs-reviewer | should-fix | yes | weak-test | VERIFY-1 | app/src/listen/web/tests/devices.rs:270 | The spy test runs two spies whose holds of `navigator.mediaDevices` mask each other, so the loss of one hold passes. | confirmed | none | 1341196 review round 1 fixes |
| 2026-12-08 | 1 | 7b94f4b | 1-2 | docs-reviewer | should-fix | no | weak-test | VERIFY-1 | app/src/listen/web/tests/devices.rs:58 | No evidence shows that the track hold or the `sc_spy` hold fails the test when removed. | confirmed | none | 1341196 review round 1 fixes |
| 2026-12-08 | 1 | 7b94f4b | 1-3 | supply-chain-reviewer | nit | - | doc | none | docs/tech-debt.md:978 | The closed TD-126 entry is at the top of "## Closed", not at the end. | unvalidated | none | 1341196 review round 1 fixes |
| 2026-12-08 | 1 | 7b94f4b | 1-4 | docs-reviewer | nit | - | doc | none | docs/references/browser-quirks.md:223 | The "Seen in" sentence has 27 words, the heading leaves out the track, and the `dv_collect` comment is unclear. | unvalidated | none | 1341196 review round 1 fixes |
| 2026-12-08 | 1 | 7b94f4b | 1-5 | reviewer | nit | - | doc | DOC-1 | docs/references/browser-quirks.md:230 | The doc says `dv_spy` holds each opened track; `dv_spy_open` does. | unvalidated | none | 1341196 review round 1 fixes |
| 2026-12-08 | 2 | 1341196 | 2-1 | docs-reviewer | nit | - | doc | none | app/src/listen/web/tests/devices.rs:112 | The `dv_collect` comment says it counts collections; it counts collected probes, a lower bound. | unvalidated | none | c202c52 review round 2 fixes |
| 2026-12-08 | 2 | 1341196 | 2-2 | docs-reviewer | nit | - | doc | none | app/src/listen/web/tests/devices.rs:270 | The device test's doc uses one verb for two spies and names only `dv_spy_open` as holding the wrappers. | unvalidated | none | c202c52 review round 2 fixes |

## Rounds

| Round | Agents | Tokens | Wall minutes | Interventions | Late review commands | Approvals | Mutants | Baseline agents | Baseline tokens | Baseline wall minutes | Baseline interventions | Baseline approvals | Baseline found |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 1 | 6 | 370066 | 15.9 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 2 | 3 | 214738 | 8.2 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 3 | 2 | 124655 | 7.0 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |

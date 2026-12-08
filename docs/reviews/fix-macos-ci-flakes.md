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
| 2026-12-08 | 4 | 3b43052 | 4-1 | docs-reviewer | should-fix | yes | doc | DOC-1 | app/src/listen/web/tests.rs:644 | The comments say the track glitch comes "under load"; the new measurement shows it with no other load. | confirmed | none | 7d6e9c9 review round 4 fixes |
| 2026-12-08 | 4 | 3b43052 | 4-2 | reviewer, memory-reviewer | nit | - | weak-test | VERIFY-1 | app/src/listen/web/tests.rs:685 | "As `holding` allows" overstates the match: the peaks test passes silence with no shift or at an edge of its window. | unvalidated | none | reported, not fixed |
| 2026-12-08 | 4 | 3b43052 | 4-3 | docs-reviewer | nit | - | doc | none | docs/references/browser-quirks.md:155 | "Each other frame after frame 4,410 was the source" is wider than the data. | unvalidated | none | reported, not fixed |
| 2026-12-08 | 4 | 3b43052 | 4-4 | docs-reviewer | nit | - | rule | none | docs/references/browser-quirks.md:155 | Two new descriptions have 30 words each. | unvalidated | none | reported, not fixed |
| 2026-12-08 | 4 | 3b43052 | 4-5 | docs-reviewer | nit | - | doc | none | app/src/listen/web/tests/devices.rs:116 | The `dv_collect` comment names only `deref()` as a hold, and its V8 sentences fit only a Chrome with no `gc()`. | unvalidated | none | reported, not fixed |
| 2026-12-08 | 4 | 3b43052 | 4-6 | docs-reviewer | nit | - | weak-test | VERIFY-1 | app/src/listen/web/tests.rs:689 | The clipping evidence fails on the count alone, so no run shows the other two checks work. | unvalidated | none | reported, not fixed |
| 2026-12-08 | 5 | 7d6e9c9 | 5-1 | docs-reviewer, reviewer, memory-reviewer | should-fix | yes | doc | TD-21, DOC-1 | docs/references/browser-quirks.md:154 | "The same glitch" and "drop or repeat ... with no other load" go past the no-load evidence, whose constant source cannot show the alignment. | confirmed | none | 145d623 review round 5 fixes |
| 2026-12-08 | 5 | 7d6e9c9 | 5-2 | docs-reviewer | nit | - | rule | none | app/src/listen/holding.rs:5 | The edited sentence has about 47 words, and the edit made it longer. | unvalidated | none | reported, not fixed |
| 2026-12-08 | 6 | 145d623 | 6-1 | memory-reviewer, reviewer, docs-reviewer | nit | - | doc | none | docs/references/browser-quirks.md:156 | The bullet gives the shifts of 6 of the 8 runs only. | unvalidated | none | reported, not fixed |
| 2026-12-08 | 6 | 145d623 | 6-2 | reviewer, docs-reviewer | nit | - | doc | none | docs/references/browser-quirks.md:160 | "Allows the same glitch" overstates the match of the peaks test with `holding`. | unvalidated | 4-2 | reported, not fixed |
| 2026-12-08 | 6 | 145d623 | 6-3 | reviewer | nit | - | doc | DOC-1 | app/src/listen/holding.rs:44 | The comment of `MOST_SHIFT_FRAMES` lists the measured shifts without the new -71. | unvalidated | none | reported, not fixed |
| 2026-12-08 | 6 | 145d623 | 6-4 | docs-reviewer | nit | - | rule | none | app/src/listen/holding.rs:5 | The edited sentence has 46 words. | unvalidated | 5-2 | reported, not fixed |
| 2026-12-08 | 6 | 145d623 | 6-5 | docs-reviewer | nit | - | doc | none | app/src/listen/holding.rs:5 | The comments give the glitch after the start as a property of any browser; only Chrome shows it. | unvalidated | none | reported, not fixed |
| 2026-12-08 | 6 | 145d623 | 6-6 | docs-reviewer | nit | - | doc | TD-21 | docs/references/browser-quirks.md:155 | "Each other frame after frame 4,410 was the source" has no upper bound. | unvalidated | 4-3 | reported, not fixed |
| 2026-12-08 | 7 | a8335e7 | 7-1 | reviewer, memory-reviewer | nit | - | weak-test | none | app/src/save_tests.rs:290 | The new wait gives up after 5 s with no message, so a hung write fails with "None", as the old race did. | unvalidated | none | reported, not fixed |

## Rounds

| Round | Agents | Tokens | Wall minutes | Interventions | Late review commands | Approvals | Mutants | Baseline agents | Baseline tokens | Baseline wall minutes | Baseline interventions | Baseline approvals | Baseline found |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 1 | 6 | 370066 | 15.9 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 2 | 3 | 214738 | 8.2 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 3 | 2 | 124655 | 7.0 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 4 | 4 | 207422 | 3.9 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 2 (caught 2, missed 0, unviable 0), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 5 | 4 | 157273 | 12.1 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 6 | 3 | 145788 | 5.1 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 7 | 2 | 112797 | 8.7 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |

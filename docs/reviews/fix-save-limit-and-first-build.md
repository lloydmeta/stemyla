# Review log

## Findings

| Date | Round | Commit | Finding | Reviewers | Severity | Significant | Kind | Rule | Where | Claim | Verdict | Repeat of | Action |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 2026-12-19 | 1 | 23f5af9 | 1-1 | reviewer, docs-reviewer | nit | - | doc | DOC-1 | docs/tech-debt.md:681 | The TD-131 example names inline11.js; the stale file is the last inlineN.js | unvalidated | none | 301a7f3 review round 1 fixes |
| 2026-12-19 | 1 | 23f5af9 | 1-2 | reviewer, docs-reviewer, wire-reviewer | nit | - | doc | DOC-1 | docs/decisions/0037-preload-only-the-apps-module.md:33 | Decision 0037 says smoke checks the preloads in Chrome; CI runs it in Safari too | unvalidated | none | 301a7f3 review round 1 fixes |
| 2026-12-19 | 1 | 23f5af9 | 1-3 | reviewer, docs-reviewer, supply-chain-reviewer | nit | - | doc | DOC-1 | xtask/src/e2e.rs:5 | The docs that list what smoke and check_build check leave out the preload checks | unvalidated | none | 301a7f3 review round 1 fixes |
| 2026-12-19 | 1 | 23f5af9 | 1-4 | supply-chain-reviewer, wire-reviewer, docs-reviewer | should-fix | yes | doc | none | xtask/src/e2e/save.rs:215 | The doc comment of PLAYING_SAVE_MS gives the margin but no proof in frame times | confirmed | none | 301a7f3 review round 1 fixes |
| 2026-12-19 | 1 | 23f5af9 | 1-5 | supply-chain-reviewer | nit | - | doc | none | xtask/src/e2e/save.rs:219 | The 450 frames come from the Mac's 56.25 s, so the reasoning is circular | unvalidated | none | 301a7f3 review round 1 fixes |
| 2026-12-19 | 1 | 23f5af9 | 1-6 | cargo-mutants | should-fix | yes | weak-test | VERIFY-1 | xtask/src/e2e.rs:1118 | No test fails with && replaced by \|\| in the preload check of smoke | confirmed | none | 301a7f3 review round 1 fixes |
| 2026-12-19 | 2 | 301a7f3 | 2-1 | docs-reviewer, supply-chain-reviewer, wire-reviewer | nit | - | doc | DOC-1 | xtask/src/e2e/save.rs:229 | save.rs gives derived mean frames of 256 and 289 ms; the plan gives the logged 250 ms; neither says which is derived | unvalidated | none | aaef516 review round 2 fixes |
| 2026-12-19 | 2 | 301a7f3 | 2-2 | docs-reviewer | nit | - | doc | none | xtask/src/e2e.rs:1084 | The doc comment of smoke has a line of 92 characters | unvalidated | none | aaef516 review round 2 fixes |
| 2026-12-19 | 2 | 301a7f3 | 2-3 | supply-chain-reviewer | nit | - | weak-test | VERIFY-1 | xtask/src/publish.rs:840 | The old app.js check of check_build is redundant with preloads_app, and no test fails without it | unvalidated | none | aaef516 review round 2 fixes |
| 2026-12-19 | 2 | 301a7f3 | 2-4 | supply-chain-reviewer | nit | - | doc | none | xtask/src/publish.rs:847 | The bail message names pattern_preload as unset, but the default also preloads app.js and app_bg.wasm | unvalidated | none | aaef516 review round 2 fixes |
| 2026-12-19 | 2 | 301a7f3 | 2-5 | reviewer | nit | - | other | none | xtask/src/e2e/save.rs:215 | The 1.25 margin rests on one real 2-CPU sample; the risk is only in the plan | unvalidated | none | aaef516 review round 2 fixes |
| 2026-12-19 | 2 | 301a7f3 | 2-6 | reviewer | nit | - | doc | none | docs/plans/completed/save-limit-and-first-build.md:37 | The M3 Progress line does not record the two builds from a clean checkout | unvalidated | none | aaef516 review round 2 fixes |
| 2026-12-19 | 3 | aaef516 | 3-1 | supply-chain-reviewer | nit | - | doc | DOC-1 | xtask/src/publish.rs:43 | The module doc says check_build checks both wasm modules and the worker loader; it checks four and three | unvalidated | none | 3b03f0a review round 3 fixes |
| 2026-12-19 | 3 | aaef516 | 3-2 | reviewer | nit | - | doc | DOC-1 | docs/tech-debt.md:684 | The fix of TD-131 does not say that the snippet checks change with pattern_preload | unvalidated | none | 3b03f0a review round 3 fixes |
| 2026-12-19 | 3 | aaef516 | 3-3 | reviewer | nit | - | doc | none | xtask/src/e2e/save.rs:223 | Chrome held to 2 CPUs understates the pin of the whole e2e process tree | unvalidated | none | 3b03f0a review round 3 fixes |

## Rounds

| Round | Agents | Tokens | Wall minutes | Interventions | Late review commands | Approvals | Mutants | Baseline agents | Baseline tokens | Baseline wall minutes | Baseline interventions | Baseline approvals | Baseline found |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 1 | 6 | 351026 | 8.8 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 7 (caught 6, missed 1, unviable 0), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 2 | 4 | 244977 | 12.9 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 6 (caught 6, missed 0, unviable 0), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 3 | 3 | 189736 | 6.5 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 2 (caught 2, missed 0, unviable 0), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |

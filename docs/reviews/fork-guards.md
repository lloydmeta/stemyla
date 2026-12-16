# Review log

## Findings

| Date | Round | Commit | Finding | Reviewers | Severity | Significant | Kind | Rule | Where | Claim | Verdict | Repeat of | Action |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 2026-12-14 | 1 | edfaee3 | 1-1 | docs-reviewer, supply-chain-reviewer, wire-reviewer, reviewer | should-fix | yes | weak-test | VERIFY-1 | xtask/src/e2e.rs:915 | no check runs the drop's catch with navigator.storage absent, or the body stage's text | confirmed | none | 8b678a4 review round 1 fixes |
| 2026-12-14 | 1 | edfaee3 | 1-2 | supply-chain-reviewer | should-fix | yes | weak-test | VERIFY-1 | .github/workflows/ci.yml:292 | no test reads the github.repository guards of macos and publish | confirmed | none | 8b678a4 review round 1 fixes |
| 2026-12-14 | 1 | edfaee3 | 1-3 | supply-chain-reviewer, docs-reviewer, wire-reviewer | should-fix | yes | doc | DOC-1 | docs/publishing.md:24 | "It passes --skip-if-behind main" now refers to a fork's CI | confirmed | none | 8b678a4 review round 1 fixes |
| 2026-12-14 | 1 | edfaee3 | 1-4 | docs-reviewer, reviewer, wire-reviewer | should-fix | - | doc | DOC-1 | xtask/src/e2e.rs:5 | the module doc's smoke line does not name the refused-drop check | refuted | none | refuted |
| 2026-12-14 | 1 | edfaee3 | 1-5 | docs-reviewer | nit | - | doc | none | docs/development.md:58 | "A fork skips that job." names no job | unvalidated | none | 8b678a4 review round 1 fixes |
| 2026-12-14 | 1 | edfaee3 | 1-6 | docs-reviewer, supply-chain-reviewer, reviewer | nit | - | other | none | xtask/tests/publish.rs:1055 | to_local_remote ignores its parameter | unvalidated | none | 8b678a4 review round 1 fixes |
| 2026-12-14 | 1 | edfaee3 | 1-7 | docs-reviewer | nit | - | doc | DOC-1 | docs/tech-debt.md:511 | the TD-98 heading has no "in the open repo" | unvalidated | none | 8b678a4 review round 1 fixes |
| 2026-12-14 | 1 | edfaee3 | 1-8 | supply-chain-reviewer | nit | - | doc | none | docs/plans/active/fork-guards.md:5 | "nothing changes for this repo's CI" is too broad | unvalidated | none | 8b678a4 review round 1 fixes |
| 2026-12-14 | 1 | edfaee3 | 1-9 | supply-chain-reviewer, reviewer | nit | - | doc | DOC-1 | xtask/src/publish.rs:533 | comments in publish.rs and e2e/save.rs lack "in the open repo" | unvalidated | none | 8b678a4 review round 1 fixes |
| 2026-12-14 | 1 | edfaee3 | 1-10 | reviewer | nit | - | doc | DOC-1 | docs/tech-debt.md:507 | tech-debt lines 480, 507 and 529 lack "in the open repo" | unvalidated | none | 8b678a4 review round 1 fixes |
| 2026-12-14 | 1 | edfaee3 | 1-11 | supply-chain-reviewer, reviewer, wire-reviewer | nit | - | other | none | docs/plans/active/fork-guards.md:43 | "the fork's" points to one fork; a test URL uses beachape | unvalidated | none | 8b678a4 review round 1 fixes |
| 2026-12-14 | 1 | edfaee3 | 1-12 | wire-reviewer | nit | - | doc | DOC-1 | docs/plans/active/fork-guards.md:17 | two plan lines say CI runs smoke in Safari with no "in the open repo" | unvalidated | none | 8b678a4 review round 1 fixes |
| 2026-12-14 | 1 | edfaee3 | 1-13 | cargo-mutants | should-fix | no | weak-test | VERIFY-1 | xtask/src/e2e.rs:1095 | no test fails with this mutant: replace && with \|\| in smoke | confirmed | none | 8b678a4 review round 1 fixes |
| 2026-12-14 | 2 | 8b678a4 | 2-1 | supply-chain-reviewer, wire-reviewer, reviewer | should-fix | yes | weak-test | VERIFY-1 | xtask/tests/publish.rs:1479 | open_repo_guard_problems accepts `guard && a \|\| b` | confirmed | none | e390b20 review round 2 fixes |
| 2026-12-14 | 2 | 8b678a4 | 2-2 | docs-reviewer, wire-reviewer | nit | - | doc | none | docs/plans/active/fork-guards.md:16 | the acceptance of step 1 does not name the guard test | unvalidated | none | e390b20 review round 2 fixes |
| 2026-12-14 | 2 | 8b678a4 | 2-3 | docs-reviewer | nit | - | doc | none | docs/tech-debt.md:507 | a TD-96 sentence on CI's Safari lacks "the open repo" | unvalidated | none | e390b20 review round 2 fixes |
| 2026-12-14 | 2 | 8b678a4 | 2-4 | docs-reviewer, wire-reviewer | nit | - | doc | none | xtask/src/e2e.rs:1063 | BREAK_BODY_AND_STORAGE doc says each read fails; only blob() fails | unvalidated | none | e390b20 review round 2 fixes |
| 2026-12-14 | 2 | 8b678a4 | 2-5 | docs-reviewer, supply-chain-reviewer, wire-reviewer, reviewer | nit | - | doc | none | xtask/src/publish.rs:534 | the doc of prepare_site has a short line | unvalidated | none | e390b20 review round 2 fixes |
| 2026-12-14 | 2 | 8b678a4 | 2-6 | wire-reviewer | nit | - | doc | DOC-1 | docs/decisions/0030-the-save-check-counts-the-heap.md:11 | a decision record says CI's macos job runs the check | unvalidated | none | no change: a decision record keeps the text of the day it was accepted |
| 2026-12-14 | 2 | 8b678a4 | 2-7 | reviewer | nit | - | doc | none | .github/workflows/ci.yml:263 | the df comment names the body read as the failed step | unvalidated | none | e390b20 review round 2 fixes |
| 2026-12-14 | 3 | e390b20 | 3-1 | docs-reviewer | should-fix | yes | weak-test | VERIFY-1 | xtask/tests/publish.rs:1478 | a folded continuation line `\|\| true` passes the guard check | confirmed | none | f459ce1 review round 3 fixes |
| 2026-12-14 | 3 | e390b20 | 3-2 | reviewer | should-fix | yes | weak-test | VERIFY-1 | xtask/tests/publish.rs:1213 | no test has the foreign URL first, so a check of the last URL passes | confirmed | none | f459ce1 review round 3 fixes |
| 2026-12-14 | 3 | e390b20 | 3-3 | docs-reviewer | nit | - | doc | DOC-1 | docs/tech-debt.md:507 | two TD-96 sentences on CI's Safari lack "the open repo" | unvalidated | none | f459ce1 review round 3 fixes |
| 2026-12-14 | 3 | e390b20 | 3-4 | docs-reviewer | nit | - | doc | none | .github/workflows/ci.yml:263 | the df comment's claim has no evidence in the repo | unvalidated | none | f459ce1 review round 3 fixes |
| 2026-12-14 | 4 | f459ce1 | 4-1 | supply-chain-reviewer | should-fix | yes | weak-test | VERIFY-1 | xtask/tests/publish.rs:1274 | url values are tested with the foreign URL first only | confirmed | none | 0062761 review round 4 fixes |
| 2026-12-14 | 4 | f459ce1 | 4-2 | reviewer, docs-reviewer | nit | - | weak-test | none | xtask/tests/publish.rs:1509 | the one-line check reads only the next line; a blank line then a continuation passes | unvalidated | none | reported, not fixed |
| 2026-12-14 | 4 | f459ce1 | 4-3 | reviewer | nit | - | weak-test | none | xtask/tests/publish.rs:1559 | the folded case indents by 6 spaces, so a threshold of 6 passes | unvalidated | none | reported, not fixed |

## Rounds

| Round | Agents | Tokens | Wall minutes | Interventions | Late review commands | Approvals | Mutants | Baseline agents | Baseline tokens | Baseline wall minutes | Baseline interventions | Baseline approvals | Baseline found |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 1 | 10 | 541172 | 17.1 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 19 (caught 18, missed 1, unviable 0), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 2 | 5 | 390572 | 14.1 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 5 (caught 5, missed 0, unviable 0), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 3 | 6 | 278763 | 9.4 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 4 | 4 | 213236 | 7.0 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 5 | 2 | 52848 | 3.2 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |

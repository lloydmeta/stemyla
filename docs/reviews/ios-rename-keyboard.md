# Review log

## Findings

| Date | Round | Commit | Finding | Reviewers | Severity | Significant | Kind | Rule | Where | Claim | Verdict | Repeat of | Action |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 2026-12-07 | 1 | 9332bc7 | 1-1 | reviewer, docs-reviewer, memory-reviewer | should-fix | yes | bug | none | app/src/lib.rs:7109 | a tap's compat mousemove reaches egui after PointerGone, so the tapped widget stays hovered | confirmed | none | 99daa80 review round 1 fixes |
| 2026-12-07 | 1 | 9332bc7 | 1-2 | reviewer, memory-reviewer, supply-chain-reviewer, docs-reviewer | should-fix | yes | weak-test | VERIFY-1 | app/src/lib.rs:7177-7194 | no check covers the start_web wiring of prevent_default_of, the shared flag and the click listener | confirmed | none | 99daa80 review round 1 fixes |
| 2026-12-07 | 1 | 9332bc7 | 1-3 | reviewer, docs-reviewer, memory-reviewer | should-fix | yes | doc | DOC-1 | docs/tech-debt.md:1001 | TD-124 is closed with no record of this code run on an iPhone | confirmed | none | 99daa80 review round 1 fixes |
| 2026-12-07 | 1 | 9332bc7 | 1-4 | docs-reviewer | should-fix | yes | rule | VERIFY-1 | docs/tech-debt.md:644 | TD-125 says it breaks no rule, but its keyboard behaviour has only a hand check | confirmed | none | 99daa80 review round 1 fixes |
| 2026-12-07 | 1 | 9332bc7 | 1-5 | docs-reviewer | nit | - | doc | none | app/src/lib.rs:7106-7108 | a doc-comment sentence of prevent_default_of has 27 words | unvalidated | none | 99daa80 review round 1 fixes |
| 2026-12-07 | 1 | 9332bc7 | 1-6 | supply-chain-reviewer | nit | - | other | none | app/Cargo.toml:42 | app's web-sys features leave out Node, which the new code uses | unvalidated | none | 99daa80 review round 1 fixes |
| 2026-12-07 | 1 | 9332bc7 | 1-7 | reviewer | nit | - | weak-test | none | app/src/rename_tests.rs:471 | the click test passes without the INPUT tag filter | unvalidated | none | 99daa80 review round 1 fixes |
| 2026-12-07 | 2 | 99daa80 | 2-1 | reviewer, docs-reviewer | should-fix | yes | doc | DOC-1 | docs/tech-debt.md:653 | the reopened TD-124 says in the present tense that no click comes; at HEAD a click comes | confirmed | none | 882a549 review round 2 fixes |
| 2026-12-07 | 2 | 99daa80 | 2-2 | reviewer | should-fix | yes | weak-test | VERIFY-1 | docs/tech-debt.md:647 | no check drives a real touch; TD-125's gap does not name pan, zoom, drag and the dropped mousemove | confirmed | none | 882a549 review round 2 fixes |
| 2026-12-07 | 2 | 99daa80 | 2-3 | reviewer, docs-reviewer | nit | - | doc | none | docs/tech-debt.md:646 | the test lists of TD-125 and browser-quirks leave out three new tests | unvalidated | none | 882a549 review round 2 fixes |
| 2026-12-07 | 2 | 99daa80 | 2-4 | reviewer | nit | - | weak-test | VERIFY-1 | app/src/lib.rs:7224-7228 | no test pins the capture phase of the click listener | unvalidated | none | 882a549 review round 2 fixes |
| 2026-12-07 | 2 | 99daa80 | 2-5 | docs-reviewer | nit | - | doc | none | docs/tech-debt.md:642 | TD-125 concerns VERIFY-1 but sits under Known breaches | unvalidated | none | 882a549 review round 2 fixes |
| 2026-12-07 | 2 | 99daa80 | 2-6 | docs-reviewer | nit | - | doc | none | app/src/lib.rs:7153 | the TAP_MOUSE_POINTS comment gives the wrong cause of whole pixels | unvalidated | none | 882a549 review round 2 fixes |
| 2026-12-07 | 2 | 99daa80 | 2-7 | docs-reviewer | nit | - | other | none | app/src/lib.rs:7148-7150 | the 1.0 s window has no source for iOS | unvalidated | none | 882a549 review round 2 fixes |
| 2026-12-07 | 2 | 99daa80 | 2-8 | docs-reviewer | nit | - | rule | none | app/src/lib.rs:7156-7157 | two doc sentences have more than 25 words | unvalidated | none | 882a549 review round 2 fixes |
| 2026-12-07 | 3 | 882a549 | 3-1 | docs-reviewer, reviewer | should-fix | yes | doc | DOC-1, VERIFY-1 | docs/tech-debt.md:645-650 | TD-125 says a hand check covers the touch behaviours, but none ran and TD-124 closes on the keyboard alone | confirmed | none | b0d3267 review round 3 fixes |
| 2026-12-07 | 3 | 882a549 | 3-2 | reviewer | should-fix | yes | weak-test | VERIFY-1 | app/src/lib.rs:6999 | the flag is on at the click only because rename_dialog runs after the top panel; no test or TD names it | confirmed | none | b0d3267 review round 3 fixes |
| 2026-12-07 | 3 | 882a549 | 3-3 | docs-reviewer | nit | - | doc | none | docs/tech-debt.md:651 | the eframe update line is a description, not an instruction | unvalidated | none | b0d3267 review round 3 fixes |
| 2026-12-07 | 3 | 882a549 | 3-4 | docs-reviewer | nit | - | doc | none | app/src/lib.rs:7155-7156 | the TAP_MOUSE_POINTS comment is not exact about what eframe reads | unvalidated | none | b0d3267 review round 3 fixes |
| 2026-12-07 | 3 | 882a549 | 3-5 | reviewer | nit | - | doc | none | docs/references/browser-quirks.md:229-230 | the record does not say which element held the console click listener | unvalidated | none | b0d3267 review round 3 fixes |
| 2026-12-07 | 3 | 882a549 | 3-6 | reviewer | nit | - | doc | DOC-1 | commit 9332bc7 message | the commit message says it closes TD-124, which stays open | unvalidated | none | no change: the PR description says that TD-124 stays open until an iPhone check |
| 2026-12-07 | 4 | b0d3267 | 4-1 | reviewer | should-fix | yes | doc | DOC-1 | docs/tech-debt.md:650 | TD-125 says no test runs StemApp::ui; the native UI tests run it, the gap is wasm32 | confirmed | none | eeb77df review round 4 fixes |
| 2026-12-07 | 4 | b0d3267 | 4-2 | reviewer, docs-reviewer | nit | - | doc | DOC-1 | docs/tech-debt.md:650 | TD-125 states that eframe runs no other frame before the click, which eframe does not guarantee | unvalidated | none | reported, not fixed |
| 2026-12-07 | 4 | b0d3267 | 4-3 | docs-reviewer | nit | - | rule | none | app/src/lib.rs:6998-7000 | the comment above rename_dialog in ui has about 29 words | unvalidated | none | reported, not fixed |
| 2026-12-07 | 4 | b0d3267 | 4-4 | docs-reviewer | nit | - | doc | none | app/src/lib.rs:7158-7160 | the TAP_MOUSE_POINTS comment holds only at zoom factor 1 and does not say why the limit is 2.0 | unvalidated | none | reported, not fixed |
| 2026-12-07 | 5 | eeb77df | 5-1 | docs-reviewer, reviewer | should-fix | yes | doc | DOC-1 | docs/tech-debt.md:650 | TD-125 says no test runs StemApp::ui on wasm32; the e2e scenarios run it, the gap is opening the dialog through ui | confirmed | none | 47a7855 review round 5 fixes |

## Rounds

| Round | Agents | Tokens | Wall minutes | Interventions | Late review commands | Approvals | Mutants | Baseline agents | Baseline tokens | Baseline wall minutes | Baseline interventions | Baseline approvals | Baseline found |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 1 | 8 | 418032 | 9.0 | 1 | 1 | 0 (auto mode) | mutants: full: tested 3 (caught 3, missed 0, unviable 0), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 2 | 6 | 343359 | 10.6 | 0 | 1 | 0 (auto mode) | mutants: full: tested 12 (caught 11, missed 0, unviable 1), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 3 | 5 | 274184 | 8.3 | 0 | 1 | 0 (auto mode) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 4 | 4 | 175234 | 3.7 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 1 (caught 1, missed 0, unviable 0), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 5 | 3 | 80997 | 1.7 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |
| 6 | 2 | 64656 | 1.2 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |

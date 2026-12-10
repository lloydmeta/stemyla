# Review log

## Findings

| Date | Round | Commit | Finding | Reviewers | Severity | Significant | Kind | Rule | Where | Claim | Verdict | Repeat of | Action |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 2026-12-10 | 1 | ea1bc02 | 1-1 | reviewer | should-fix | no | weak-test | VERIFY-1 | app/src/separator.rs:444 | No test checks the two new repaint requests of the `segment` arm and the `stored` arm | confirmed | none | 887d788 review round 1 fixes |
| 2026-12-10 | 1 | ea1bc02 | 1-2 | reviewer | should-fix | no | weak-test | VERIFY-1 | app/src/lib.rs:6936 | No test fails when the filter `live.is_none()` leaves `lanes_view`, and the state is not reachable | confirmed | none | 887d788 review round 1 fixes |
| 2026-12-10 | 1 | ea1bc02 | 1-3 | docs-reviewer, reviewer | should-fix | no | doc | DOC-1, TD-21 | docs/ARCHITECTURE.md:129 | "It shows whole columns of 256 frames only" is false after 4,096 columns, when the overview joins pairs | confirmed | none | 887d788 review round 1 fixes |
| 2026-12-10 | 1 | ea1bc02 | 1-4 | reviewer | nit | - | weak-test | VERIFY-1 | app/src/lib.rs:6872 | No test checks that the early return of `lanes_view` with no song clears `preview_rects` | unvalidated | none | 887d788 review round 1 fixes |
| 2026-12-10 | 1 | ea1bc02 | 1-5 | wire-reviewer | nit | - | weak-test | VERIFY-1 | xtask/src/e2e.rs:2266 | The check of `e2e separate` passes a first line that holds all frames of the clip | unvalidated | none | 887d788 review round 1 fixes |
| 2026-12-10 | 1 | ea1bc02 | 1-6 | wire-reviewer | nit | - | weak-test | none | xtask/src/e2e/capture.rs:2102 | `of_separator` changes nothing in the first bad line of test 15, so one assert checks a "listen: " line twice | unvalidated | none | 887d788 review round 1 fixes |
| 2026-12-10 | 1 | ea1bc02 | 1-7 | docs-reviewer | nit | - | doc | none | docs/ARCHITECTURE.md:129 | A sentence of 28 words, and the doc of `peaks` says that the page draws the lists of each storage-path job | unvalidated | none | 887d788 review round 1 fixes |
| 2026-12-10 | 1 | ea1bc02 | 1-8 | memory-reviewer | nit | - | other | none | app/src/separator.rs:336 | On the memory path each `segment` scans each sample of the 6 stems on the main thread, with no bound | unvalidated | none | 887d788 review round 1 fixes |
| 2026-12-10 | 1 | ea1bc02 | 1-9 | cargo-mutants | should-fix | - | weak-test | VERIFY-1 | xtask/src/e2e.rs:2273 | no test fails with this mutant: replace > with >= in stem_waves_before_the_end_check | refuted | none | refuted |
| 2026-12-10 | 2 | 887d788 | 2-1 | docs-reviewer, wire-reviewer | should-fix | no | doc | DOC-1 | docs/ARCHITECTURE.md:131 | The check of `e2e separate` has a third rule since the round 1 fix, and two docs still list two rules | confirmed | none | 72430b4 review round 2 fixes |
| 2026-12-10 | 2 | 887d788 | 2-2 | reviewer | should-fix | no | weak-test | VERIFY-1 | app/src/lib.rs:4670 | No test covers the preview of a memory-path separation whose input is read from browser storage | confirmed | none | 72430b4 review round 2 fixes |
| 2026-12-10 | 2 | 887d788 | 2-3 | docs-reviewer | nit | - | doc | TD-21 | docs/ARCHITECTURE.md:129 | The sentence on the column size is in the bullet of the memory path only, and the storage path joins its columns too | unvalidated | none | 72430b4 review round 2 fixes |
| 2026-12-10 | 2 | 887d788 | 2-4 | docs-reviewer | nit | - | rule | none | protocol/src/lib.rs:805 | Two new descriptions are longer than 25 words | unvalidated | none | 72430b4 review round 2 fixes |
| 2026-12-10 | 2 | 887d788 | 2-5 | docs-reviewer | nit | - | doc | none | app/src/lib.rs:6935 | The comment in `lanes_view` gives two of the three reasons that a growing song has no preview | unvalidated | none | 72430b4 review round 2 fixes |
| 2026-12-10 | 2 | 887d788 | 2-6 | reviewer | nit | - | weak-test | none | app/src/lib.rs:9038 | The last assert of test 21 pins a state of `begin_stem_preview` that each caller prevents | unvalidated | none | 72430b4 review round 2 fixes |
| 2026-12-10 | 2 | 887d788 | 2-7 | memory-reviewer | nit | - | weak-test | VERIFY-1 | app/src/separator.rs:447 | No test pins that the `segment` arm requests a repaint only with a live preview | unvalidated | none | 72430b4 review round 2 fixes |
| 2026-12-10 | 3 | 21fdc58 | 3-1 | docs-reviewer, reviewer | should-fix | no | doc | DOC-1 | docs/ARCHITECTURE.md:129 | "On each path, a preview lane shows whole columns only" is false for the last `stored` of the storage path | confirmed | none | d0006c2 review round 3 fixes |
| 2026-12-10 | 3 | 21fdc58 | 3-2 | docs-reviewer | nit | - | doc | none | docs/plans/active/graphs-while-live-m5.md:333 | The Surprises entry on CI gives x values of the frame as pixels of the lane | unvalidated | none | d0006c2 review round 3 fixes |
| 2026-12-10 | 3 | 21fdc58 | 3-3 | docs-reviewer | nit | - | doc | none | docs/plans/active/graphs-while-live-m5.md:333 | A sentence of 30 words, the counts 8 and 9 with no reason, and a blank line in the list | unvalidated | none | d0006c2 review round 3 fixes |
| 2026-12-10 | 3 | 21fdc58 | 3-4 | docs-reviewer | nit | - | doc | DOC-1 | docs/plans/active/graphs-while-live-m5.md:186 | The plan says that the band starts at `x_of(stored)`, and test 22 asserts one lane height less | unvalidated | none | d0006c2 review round 3 fixes |
| 2026-12-10 | 3 | 21fdc58 | 3-5 | docs-reviewer | nit | - | doc | none | app/tests/ui.rs:674 | The doc comment of `start_preview` reads as if `app/tests/listen.rs` asserts a whole pixel | unvalidated | none | d0006c2 review round 3 fixes |
| 2026-12-10 | 3 | 21fdc58 | 3-6 | reviewer | nit | - | weak-test | VERIFY-1 | app/tests/ui.rs:800 | No test fails when `Sense::hover()` of a preview lane changes | unvalidated | none | d0006c2 review round 3 fixes |
| 2026-12-10 | 3 | 21fdc58 | 3-7 | memory-reviewer | nit | - | other | none | app/src/lib.rs:10709 | The new wasm test builds the bytes of its file inline, and `song_mix_file()` gives the same bytes | unvalidated | none | d0006c2 review round 3 fixes |

## Rounds

| Round | Agents | Tokens | Wall minutes | Interventions | Late review commands | Approvals | Mutants | Baseline agents | Baseline tokens | Baseline wall minutes | Baseline interventions | Baseline approvals | Baseline found |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 1 | 8 | 508934 | 10.5 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 51 (caught 42, missed 1, unviable 8), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 2 | 6 | 380653 | 7.2 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 9 (caught 9, missed 0, unviable 0), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 3 | 5 | 333375 | 9.8 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 1 (caught 1, missed 0, unviable 0), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |

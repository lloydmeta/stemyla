# Review log

## Findings

| Date | Round | Commit | Finding | Reviewers | Severity | Significant | Kind | Rule | Where | Claim | Verdict | Repeat of | Action |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 2026-12-12 | 1 | 59cc06a | 1-1 | reviewer, memory-reviewer, wire-reviewer, docs-reviewer | should-fix | yes | other | none | app/src/listen/growing.rs:375 | `Deref` is not the clean form for `Link`: it is not a pointer, and it shadows `stored`, `done` and `fail` of the core | confirmed | none | 2a45751 review round 1 fixes |
| 2026-12-12 | 1 | 59cc06a | 1-2 | docs-reviewer | should-fix | no | doc | DOC-1 | docs/plans/active/play-while-stemming-files-m1.md:73 | the plan says about 33 test places read `link.params` or `link.growth`; 14 do | confirmed | none | 2a45751 review round 1 fixes |
| 2026-12-12 | 1 | 59cc06a | 1-3 | reviewer, memory-reviewer, wire-reviewer | nit | - | rule | none | app/src/listen/web/tests/stem_growth.rs:11 | the new test file copies the helpers `stem_names` and `growth_columns` | unvalidated | none | 2a45751 review round 1 fixes |
| 2026-12-12 | 1 | 59cc06a | 1-4 | wire-reviewer | nit | - | doc | DOC-1 | docs/plans/active/play-while-stemming-files-m1.md:72 | D2 says that `Link::trim` sets the limit after its log line; the code sets it first | unvalidated | none | 2a45751 review round 1 fixes |
| 2026-12-12 | 1 | 59cc06a | 1-5 | wire-reviewer | nit | - | other | none | app/src/listen/growing.rs:150 | `StemGrowth::new` reads the page's URL, so `listen::growing` and `separator` depend on each other | unvalidated | none | no change: one place sets the flag, by D1 of the milestone plan, and M3 can make it a parameter |
| 2026-12-12 | 1 | 59cc06a | 1-6 | reviewer | nit | - | doc | none | docs/plans/active/play-while-stemming-files-m1.md:74 | D2 says that a test pins the hazard of a removed `Link::fail`; the test goes through the sink | unvalidated | none | 2a45751 review round 1 fixes |
| 2026-12-12 | 1 | 59cc06a | 1-7 | memory-reviewer | nit | - | doc | DOC-1 | app/src/listen/growing.rs:370 | the doc of the `Deref` impl omits `limit_ready` and `ready_limit` | unvalidated | none | 2a45751 review round 1 fixes |
| 2026-12-12 | 1 | 59cc06a | 1-8 | docs-reviewer | nit | - | doc | none | app/src/listen/growing.rs:17 | "Each of them runs outside egui frames too" now reads as the parts of a capture | unvalidated | none | 2a45751 review round 1 fixes |
| 2026-12-12 | 1 | 59cc06a | 1-9 | docs-reviewer | nit | - | doc | DOC-1 | app/src/listen.rs:1445 | three comments give two sinks; a core with no capture is a third | unvalidated | none | 2a45751 review round 1 fixes |
| 2026-12-12 | 1 | 59cc06a | 1-10 | docs-reviewer | nit | - | doc | none | app/src/listen/growing.rs:460 | two docs use an old word: "the limit of the trim", and M3 of listen-along for the core | unvalidated | none | 2a45751 review round 1 fixes |
| 2026-12-12 | 1 | 59cc06a | 1-11 | docs-reviewer | nit | - | doc | none | docs/plans/active/play-while-stemming-files-m1.md:63 | four sentences of the milestone plan pass the word limit | unvalidated | none | 2a45751 review round 1 fixes |
| 2026-12-12 | 1 | 59cc06a | 1-12 | docs-reviewer | nit | - | doc | none | docs/ARCHITECTURE.md:151 | one paragraph names `load_song` and then `load_song_with` for the open of a capture | unvalidated | none | 2a45751 review round 1 fixes |
| 2026-12-12 | 1 | 59cc06a | 1-13 | cargo-mutants | should-fix | - | weak-test | VERIFY-1 | app/src/lib.rs:507 | no test fails with the mutant of `growing_params` | refuted | none | refuted |
| 2026-12-12 | 2 | 2a45751 | 2-1 | reviewer, docs-reviewer | should-fix | no | doc | DOC-1 | app/tests/listen.rs:546 | a comment names `Link::stem_wave`, which is now `StemGrowth::stem_wave` | confirmed | none | a9090b0 review round 2 fixes |
| 2026-12-12 | 2 | 2a45751 | 2-2 | memory-reviewer, docs-reviewer | nit | - | doc | DOC-1 | docs/plans/active/play-while-stemming-files-m1.md:73 | D2 says that `Deref` gave each holder `limit_ready`, but the public field gives the same reach | unvalidated | none | a9090b0 review round 2 fixes |
| 2026-12-12 | 2 | 2a45751 | 2-3 | docs-reviewer | nit | - | doc | none | docs/plans/active/play-while-stemming-files-m1.md:187 | a Decision log line says that D2 lists the costs of `Deref`, and D2 has no such bullet | unvalidated | none | a9090b0 review round 2 fixes |
| 2026-12-12 | 2 | 2a45751 | 2-4 | docs-reviewer | nit | - | doc | none | app/src/listen/growing.rs:461 | the first sentence of the doc of `Link::original_wave` has 34 words | unvalidated | none | a9090b0 review round 2 fixes |
| 2026-12-12 | 2 | 2a45751 | 2-5 | docs-reviewer | nit | - | doc | none | app/src/listen/growing.rs:17 | the module doc and `docs/ARCHITECTURE.md` say one fact in two ways | unvalidated | none | a9090b0 review round 2 fixes |
| 2026-12-12 | 2 | 2a45751 | 2-6 | reviewer | nit | - | weak-test | VERIFY-1 | app/src/listen/growing.rs:247 | no test fails with the guard on the failed flag removed from `limit_ready` | unvalidated | none | a9090b0 review round 2 fixes |
| 2026-12-12 | 3 | a9090b0 | 3-1 | memory-reviewer | nit | - | doc | none | docs/plans/active/play-while-stemming-files-m1.md:204 | an empty line splits a Decision log item from its list, and a Progress line is out of time order | unvalidated | none | f03f29b review round 3 fixes |

## Rounds

| Round | Agents | Tokens | Wall minutes | Interventions | Late review commands | Approvals | Mutants | Baseline agents | Baseline tokens | Baseline wall minutes | Baseline interventions | Baseline approvals | Baseline found |
| - | - | - | - | - | - | - | - | - | - | - | - | - | - |
| 1 | 7 | 446416 | 6.8 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 8 (caught 5, missed 1, unviable 2), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 2 | 5 | 279225 | 3.9 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: full: tested 2 (caught 1, missed 0, unviable 1), timeouts 0, not tested 0, known 0 | - | - | - | - | - | - |
| 3 | 2 | 143185 | 2.6 | 0 | 1 | 0 (auto mode; a fallback prompt is not counted) | mutants: none: tested 0 (caught 0, missed 0, unviable 0), timeouts 0, not tested 0, known 0; no mutants in the diff | - | - | - | - | - | - |

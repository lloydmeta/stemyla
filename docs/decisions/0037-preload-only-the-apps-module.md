# 0037: the page preloads only the app's module and wasm

Status: accepted (2026-12-19, by the maintainer)

The maintainer chose this option on 2026-12-19 (`plans/completed/save-limit-and-first-build.md`, "Decisions for the maintainer").  It closes PTD-16 of the private fork.

## Context

Trunk 0.22.2 builds the app and the three workers (`stem-worker`, `decode-worker`, `write-worker`) as four Rust pipelines.  Each pipeline writes its wasm-bindgen output to one shared folder, `target/wasm-bindgen/release` (`wasm_bindgen_build` in Trunk's `src/pipelines/rust/mod.rs`).  wasm-bindgen writes each crate's snippets under `snippets/<crate>-<hash>/` there and never removes old ones.  The app's pipeline copies the whole `snippets/` folder into the build, and adds a `modulepreload` link to `index.html` for each file that it copied.  The pipelines run at the same time.  So the preloads of the worker snippets depend on which worker's wasm-bindgen finished before the app's copy.  A worker pipeline adds no link (`RustAppOutput::finalize`).

Evidence:

* gh-pages build `ef9f62328213` preloads the snippets of `stem-worker` and `write-worker`, but not of `decode-worker`.  Build `d38502cfde97` preloads no worker snippet.  Each build holds every snippet file.
* In a checkout with an earlier build, the shared folder holds all four crates' snippets.  So a second build preloads them all (PTD-16 of the fork).

The page never imports a worker snippet.  Each worker imports its own snippets in its own module graph, and a preload in the page does not fill that graph.  So those links are waste, and the build gives different `index.html` files from the same commit.

Trunk has no attribute that gives a pipeline its own wasm-bindgen folder.

## Options

* a) `pattern_preload` in `app/Trunk.toml`.  It replaces Trunk's preload links with a fixed pattern: `app.js` and `app_bg.wasm`.  No new tool.  The page then fetches its 11 snippets when it reads the imports of `app.js`, about one round trip later.  The preload of the wasm module, of some MB, still starts at once.
* b) A `post_build` hook of Trunk that runs a new `xtask` command.  The command removes the worker snippets' links from the staged `index.html`.  It keeps the app's preloads.  Each `trunk build` and `trunk serve` then builds and runs `xtask`.
* c) A report to Trunk, and a TD here.  `index.html` stays different from build to build until a Trunk release fixes it.

## Decision

Option a).  It is the only option with no new tool.  A build from a clean checkout and a later build give the same preloads.

## Consequences

* `index.html` preloads `app.js` and `app_bg.wasm` only.  A stale snippet in the shared folder can still go into a build, but nothing loads it (TD-131).
* `e2e smoke` checks the page's preloads in Chrome and Safari, and `check_build` of `xtask publish` checks each published build (`preloads_app`, `snippet_preloads`).
* A Trunk release that gives each pipeline its own wasm-bindgen folder lets the app preload its own snippets again.  The snippet checks then change with `pattern_preload` (TD-131).

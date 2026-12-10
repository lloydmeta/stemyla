# 0036: `engine` takes `stem-protocol` for the peak columns

Status: proposed (2026-12-09, by an agent; only a person accepts it)

The maintainer chose on 2026-12-09 that `PeakColumns` moves to `stem-protocol` (decision 4 of `plans/completed/graphs-while-live.md`, "Decisions for the maintainer").  This record states how `engine` gets the moved code.  The agents chose option a) in `plans/completed/graphs-while-live-m3.md`.

## Context

The stem worker sends the peaks of each stem with each `stored` reply (M3 of `plans/completed/graphs-while-live.md`).  The page makes the waveform of a growing lane from peak columns of the same size (`engine::overview::GrowingOverview`).  `stem-worker` cannot take `engine`: LAYER-1 lets the page side and the worker side share only `stem-protocol`.  So the code of a peak column is in `stem_protocol::peaks`.  `engine::overview` needs that code for `GrowingOverview`.  `OverviewBuilder` needs the same comparisons for its open column.

## Options

* a) `engine` takes `stem-protocol` as a normal dependency.  `stem-protocol` is in a lower layer (Pure), so LAYER-1 allows the edge.  The open column and its comparisons then exist one time.  `stem-protocol` takes `js-sys`, `wasm-bindgen` and `web-sys` for each target.  So a native build of `engine` alone, and the native build of `xtask`, get them.  The audio crate then depends on the crate of the wire.
* b) `engine` takes no new edge.  `GrowingOverview` keeps only `put_columns`, and `app` gives each frame to a `stem_protocol::PeakColumns`.  The open column and its comparisons then exist in `engine` and in `stem-protocol`, with a test that ties the two.
* c) A new shared crate, or the code in `dsp`.  LAYER-1 refuses a second crate that the two sides share.  DSP-1 refuses a type with methods in `dsp`.

## Decision

Option a).  It is the only option with one code of the comparisons.  It is also the smaller change: the API of `GrowingOverview` stays, and no test of M1 or M2 leaves.

## Consequences

* The `engine` row of the layers table in `docs/ARCHITECTURE.md` lists `stem-protocol`.  The page side and the worker side still meet only through `stem-protocol`.
* `xtask` takes `stem-protocol` as a normal dependency, since its `e2e` checks name the column size and the peak columns.
* The web app has each crate of `stem-protocol` already, so `THIRD-PARTY.md` does not change.
* A change of `stem-protocol` now runs the tests of `engine` and of each dependent of `engine`.
* `stem_protocol::peaks` must stay pure Rust with no JS type, so `engine` uses no JS type through it.  The test `the_peak_columns_name_no_js_crate` reads the code of `protocol/src/peaks.rs` before its tests.  It fails if that code names `js_sys`, `wasm_bindgen` or `web_sys`.  It fails on a path with `crate::` or `super::`.  It fails on a line that starts with `use` or `pub use`.  The test does not read a child module, or an alias of the crate (`extern crate self as`).  It does not read a `use` with another visibility (`pub(crate) use`).  Review covers those.

# 0039: the encodes have a worker crate of their own, with a plain `fma`

Status: accepted (2026-12-30, by the maintainer)

The maintainer chose the plain `fma`, and then the crate for it, on 2026-12-30 (`plans/completed/faster-encodes.md`, "Decision log").

## Context

`flacenc` 0.5.1 calls `f64::mul_add` about 2.6 billion times for a stem of 22 minutes, in the LPC step.  wasm32 has no instruction for it.  So each call goes to `fma` of the compiler's library, a software function that rounds once.  On an M2 Pro in Chrome 159, the encoder took 127 s of the 160 s of six such stems.

A crate can define its own `fma`.  The definition then holds for the whole WebAssembly module.  The stem worker did both the encodes and the CPU part of a separation.

## Options

* a) The stem worker defines `fma` as a product and a sum.  It is a few lines, with no new dependency.  Code of a separation that calls `f64::mul_add` later would round twice too.
* b) The same function, in a new page-side worker crate that only encodes.  The page then loads one more module.
* c) A changed `flacenc`.  It has the same speed, but the project then keeps or publishes a fork.
* d) A fix in `flacenc` itself.  0.5.1 is the newest release, and its `main` branch has the same loop.  Its open pull requests from outside wait since June 2026.

## Decision

Option b): `encode-worker`, in `encoder/`, with all four encoders.  The plain `fma` then reaches only the encodes, and never the separation.  It does not stop a later fix in `flacenc`.

## Consequences

* `f64::mul_add` rounds twice in the encode worker, also in each crate that it uses.  Today only `flacenc` calls it.
* The bytes of a FLAC can differ from before, and each FLAC stays lossless.
* An MP3 after a separation no longer uses the memory of the stem worker again, so the two add up (TD-59).  For MP3s of 22 minutes, the workers held 221 MB in place of 136 MB on 2026-12-30, until the MP3s ended.  After them, a new encode worker holds 1.2 MB, where the 136 MB stayed before.
* `only_the_built_encode_worker_has_the_fast_fma` reads the built modules.  It fails when the encode worker does not export the function, or when the stem worker does.

# Development

How to set up a machine, build and serve the app, and run its checks and browser tests.  `CLAUDE.md` lists each command; `docs/publishing.md` tells how to publish.

## Setting up a machine

Everything is built and served with Rust tools.  What each task needs, beyond a clone:

| To | You need |
| - | - |
| Anything | A C compiler, since some dependencies build C code (zstd in xtask, ring in Trunk): Xcode Command Line Tools on macOS (`xcode-select --install`), `build-essential` on Debian or Ubuntu. |
| Build and serve the web app | Rust stable, 1.99 or newer (CI pins 1.99.0), with the `wasm32-unknown-unknown` target, and [Trunk](https://trunkrs.dev/).  `cargo run -p xtask -- setup` installs both at the pins of `xtask/src/setup.rs`.  On its first build Trunk downloads `wasm-bindgen` and `wasm-opt` into its own cache, so that build needs the network. |
| Separate songs in it | A browser with WebGPU (see "Using it" in `README.md`) and the model: **Download model** in the page, or a local `.safetensors` file (see "The model" in `README.md`). |
| Build the native app, `cargo test`, `cargo clippy` | git 2.42 or newer.  The `wasm32-unknown-unknown` target (`cargo run -p xtask -- setup wasm32`).  `jq` and the `rustfmt` component (`rustup component add rustfmt`), for the tests of the agent hooks; macOS 26 has `/usr/bin/jq`.  `ps`, `lsof` and `sleep`, for the tests of `xtask clean`.  On Debian or Ubuntu, `pkg-config libasound2-dev` (the audio output links ALSA) and `jq`. |
| The UI snapshot tests (`app/tests/ui.rs`, `app/tests/listen.rs`, `app/tests/rename.rs`) | A GPU, or a software Vulkan driver (`mesa-vulkan-drivers libvulkan1` on Debian or Ubuntu, with `WGPU_BACKEND=vulkan`).  The snapshot PNGs match lavapipe, which CI uses, and Metal on an Intel Mac with an AMD Radeon Pro 5500M.  The PNGs of `app/tests/listen.rs` and `app/tests/rename.rs` were made with Metal on an Apple M2 Pro, and CI's lavapipe run checks them.  Other GPUs may differ; with lavapipe installed, egui_kittest picks it.  To change a snapshot, see "Change the UI" in `docs/working-with-agents.md`. |
| The GPU kernel tests (`roformer-gpu`) | A Vulkan, Metal or DX12 GPU, or SwiftShader (see "Checks").  Kernel changes are judged on a real GPU, never SwiftShader alone. |
| The browser tests | `wasm-bindgen-cli` at the `wasm-bindgen` version in `Cargo.lock` (`xtask setup` installs it), and a browser's WebDriver (see "Browser tests").  CI runs them anyway; locally they are optional. |
| `?bench`, and the `bench` scenario | A browser with WebGPU; no model. |
| `?streamtest` | A browser with OPFS; no model.  With the defaults it writes about 2.9 GB of scratch files, and removes them at the end. |
| `?selftest`, and the `selftest`, `separate`, `separate-play`, `worker-check`, `memory-budget`, `stored-stems`, `capture-separate`, `capture-play`, `weights` and `perf` scenarios | A GPU, the model file, and for `selftest` the reference files made from it (see "Checks"). |
| The comparisons with PyTorch (`roformer`, `roformer-gpu`, `worker-check --reference`) | Fixtures from `tools/roformer_export.py`: Python 3 with `torch`, `numpy`, `pyyaml`, `ml_collections`, `safetensors` and [bs-roformer-infer](https://github.com/openmirlab/bs-roformer-infer) (module `bs_roformer`), plus the PyTorch checkpoint.  Without them those tests skip.  This is the only Python in the project, and it never builds or serves the app. |
| MP3 files from `xtask gen-song` | `ffmpeg` on `PATH` (optional; WAV files are always written). |
| `xtask publish` | Push access to the repository's `gh-pages` branch (see `docs/publishing.md`). |
| `xtask review mutants` | cargo-mutants, at its pin: `cargo run -p xtask -- setup cargo-mutants`. |
| `xtask clean` | `ps`, `lsof`, and `gh` signed in.  Without one, `xtask clean` keeps each item that needs it. |

From a fresh clone, the web app:

```bash
cargo run -p xtask -- setup                                    # each dev tool at its pin; --check only reports
(cd app && trunk build --release)                              # into app/dist
cargo run -p xtask --release -- serve app/dist --port 8080     # http://localhost:8080/
```

Model files, test fixtures, audio and stems stay outside git (ASSET-1): the weights have no stated licence and songs are copyrighted.  `.gitignore` keeps them out, and `no_audio_or_weights_are_tracked` checks the git index.  Keep a local model file in `third_party/models/`, and the PyTorch fixtures in `third_party/roformer/`.

## Checks

Before a push, run the local checks of CI:

```bash
cargo run -p xtask -- check --tier push
```

It runs the fmt, clippy, test, `docs-check` and Trunk build lines of the Commands in `CLAUDE.md`, which lists each command.  It also runs the GPU test line, which needs a GPU, when a path changes GPU code or is a workspace file.  It also runs that line when no path changed or no path is known (TD-70).  When `STEMYLA_PERF_WEIGHTS` names the model, it runs the perf gate (`e2e perf --gate`) in Chrome and Safari.  It does so only for a path in `roformer/`, `roformer-gpu/` or `worker/`, a workspace file, or no known path.  It runs no other browser test; CI runs those.  On Linux without a GPU, run the tests as CI does: `WGPU_BACKEND=vulkan cargo test --workspace --exclude roformer-gpu`.  That uses software Vulkan for the UI tests, and leaves out the GPU kernel tests, which are never judged on software alone.

The GPU kernel tests run on any Vulkan, Metal or DX12 GPU.  Without one, SwiftShader's Vulkan driver works: `STEMYLA_REQUIRE=gpu VK_ICD_FILENAMES=<path>/vk_swiftshader_icd.json WGPU_BACKEND=vulkan cargo test -p roformer-gpu --release`.  `STEMYLA_REQUIRE=gpu` makes a wrong driver path fail instead of skipping.  A pass on SwiftShader is not GPU evidence (GPU-3).

To use `?selftest`, make the reference files once and serve them too:

```bash
cargo run -p xtask --release -- roformer-selftest bs_roformer_sw.f16.safetensors third_party/roformer/selftest
cargo run -p xtask --release -- serve app/dist --port 8080 --mount /selftest=third_party/roformer/selftest
```

## Browser tests

The browser-only behaviour is tested in a real browser.  CI runs these tests in headless Chrome on Linux.  In the open repo, CI also runs them in Safari on macOS, and there it runs the real AAC encode in Chrome (TD-92).  A fork skips the job `macos`.  Locally they are optional.  They need the test runner at the `wasm-bindgen` version in `Cargo.lock`.  `xtask web-test` stops when the two differ, for example after a `wasm-bindgen` update:

```bash
cargo run -p xtask -- setup wasm-bindgen-cli
```

They also need a browser's WebDriver.  On macOS, use Safari's: turn it on once with `safaridriver --enable` and Develop > "Allow Remote Automation" in Safari.  Otherwise, or with `--browser chrome`, use a ChromeDriver of Chrome's major version ([Chrome for Testing](https://googlechromelabs.github.io/chrome-for-testing/)) in `CHROMEDRIVER` or on `PATH`.  safaridriver starts no session while the screen is locked (`docs/references/local-browser-testing.md`).

```bash
(cd app && trunk build --release)
cargo run -p xtask -- web-test                  # browser storage, audio output, the workers, the resampler (wasm-bindgen-test)
cargo run -p xtask -- e2e smoke                 # the built page over WebDriver
cargo run -p xtask -- e2e selftest --weights bs_roformer_sw.f16.safetensors
```

Some tests of `app` in `web-test` start the workers of the built page, from `app/dist`.  They fail when the page is not built.  Build the page again after a change of a worker or of a crate that it uses.

The scenarios `smoke`, `decode`, `playback`, `old-session`, `audio-resume`, `capture`, `capture-input`, `storage`, `flac`, `touch` and `save` need no model, and CI runs them.  `touch` runs in Chrome only.  `bench` needs WebGPU only.  `selftest`, `separate`, `separate-play`, `worker-check`, `memory-budget`, `stored-stems`, `capture-separate`, `capture-play`, `weights` and `perf` need a GPU and the model (`--weights`).  The module docs of `xtask/src/e2e.rs` give what each scenario checks and its options.  `scenario_limit_secs` there gives its time limit.  Those of `xtask/src/web_test.rs` do the same for `web-test`.

Logs and screenshots go to `target/e2e/<scenario>`.  `cargo run -p xtask -- clean` lists what runs leave, and `clean --yes` removes what it can prove safe.  `--swiftshader` runs WebGPU in software on a machine without a GPU: it is slow, and a compile check, not a verdict on the kernels.  `--chrome-arg <arg>` gives Chrome one more argument, in `e2e` and in `web-test`.

## Page options

Add these to the page's address to diagnose the GPU:

* `?selftest`: checks the GPU against reference results (see "Checks" for the reference files).
* `?bench`: times the GPU kernels; `?bench=i64` times only those listed.
* `?profile=1`: logs GPU time per kernel after the self-test or a separation.
* `?mm=i64`, `?attn=split` (or `fused`, `time`, `freq`, `vfused`): override this GPU's measured kernel choice.
* `?weights=f32` (or `f16`, `auto`): how the GPU holds the weight matrices.  `auto`, the default, gives f16 at half the memory where the GPU passes the f16 start-up check, else f32.
* `?gpu=integrated`: asks for the low-power GPU.
* `?streamtest`: adds a "Run storage test" button, which measures playback from browser storage (`app/src/streamtest.rs`).

## Convert the model

A PyTorch checkpoint (`BS-Rofo-SW-Fixed.ckpt`) converts to the file the app reads with:

```bash
cargo run -p xtask --release -- roformer-convert BS-Rofo-SW-Fixed.ckpt bs_roformer_sw.f16.safetensors
```

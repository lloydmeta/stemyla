# Stemyla

Stemyla splits a song into its instruments, in the browser, on your own GPU.  Drop a song, press "Separate 6 stems", and get bass, drums, other, vocals, guitar and piano as lanes that you can mute, solo, slow down (at the same pitch), loop and save.  Nothing leaves the computer.

It is written in Rust and compiled to WebAssembly, including the GPU code: the separation model runs on WebGPU through hand-written WGSL kernels.  It started as a winter-holiday project for learning to build software with AI, and to hear the guitar part of a song on its own.

![The demo song in Stemyla: a mix lane and five stem lanes](docs/screenshot.png)

## Using it

Open the published page (for example `https://beachape.com/stemyla/`) in a browser with WebGPU: Chrome or Edge on macOS, Windows or ChromeOS, Safari 26, or Firefox 141 and later on Windows ([status by platform](https://github.com/gpuweb/gpuweb/wiki/Implementation-Status)).  It has been tested in Chrome and Safari on Intel and Apple silicon Macs; other browsers should work but are untested.

1. Press **Download model (350 MB)** once.  The browser keeps it.
2. Press **Open song…** and choose an MP3, WAV, FLAC, M4A or AIFF song, drop one on the page, or press **Demo song**.
3. Press **Separate 6 stems**.  On a Mac with an M2 Pro, a 3.5-minute song takes about 2 minutes in Chrome.  A song that the browser keeps plays its stems as they are made, some seconds after the click.
4. Use **Mute** and **Solo** on each lane, the tempo slider, and drag across the bar above the lanes to loop a section.
5. Press **Save** on a lane to download it as WAV, FLAC, M4A or MP3.  **Save** on the mix lane downloads the mix that you hear: mute the vocals for a backing track.

**Listen…** separates music while it plays in another browser tab, or in any app through a loopback driver.  Capture only what you have the right to record.

Songs and their stems stay in the browser's storage, so a reload brings them back.  The **Storage** menu lists, renames and forgets them.

The [user guide](docs/user-guide.md) has the details: formats and limits, each step of **Listen…**, storage, and what to do when the page does not work.

## The model

The separation model is BS-RoFormer SW, a six-stem [BS-RoFormer](https://arxiv.org/abs/2309.02612) whose architecture is open source (MIT, [lucidrains/BS-RoFormer](https://github.com/lucidrains/BS-RoFormer)).  The trained weights are a different matter: their trainer is unknown and no licence was ever stated for them (see [this open question](https://github.com/openmirlab/bs-roformer-infer/issues/3)).  So this repository and the published page do not contain them.  "Download model" fetches a copy that already exists on Hugging Face ([lumabeat/bs-roformer-sw](https://huggingface.co/lumabeat/bs-roformer-sw)) and checks its SHA-256 before use; "Load model file…" accepts a local `.safetensors` file instead.  Whether you may use the weights is for you to judge.

## Building it

Everything is built and served with Rust tools.  From a fresh clone:

```bash
cargo run -p xtask -- setup                                    # each dev tool at its pin
(cd app && trunk build --release)                              # into app/dist
cargo run -p xtask --release -- serve app/dist --port 8080     # http://localhost:8080/
```

* [`docs/development.md`](docs/development.md): what each task needs, the checks and the browser tests.
* [`docs/publishing.md`](docs/publishing.md): how the page gets to GitHub Pages.
* [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md): how the pieces fit together.
* [`docs/working-with-agents.md`](docs/working-with-agents.md): how to get work done here with an AI coding agent.

## Layout

| Path | What |
| - | - |
| `app/` | the egui app, web and native |
| `worker/` | the Web Worker that runs separations |
| `decoder/` | the Web Worker that decodes a song into browser storage |
| `writer/` | the Web Worker that writes song-sized files into browser storage |
| `encoder/` | the Web Worker that encodes the saves |
| `roformer-gpu/` | the network on WebGPU: WGSL kernels and their driver |
| `roformer/` | STFT, chunking, weights, and the CPU reference network |
| `engine/` | decoding, playback, time-stretch, classic drum separation |
| `dsp/` | small audio functions in plain Rust |
| `synth/` | the demo song |
| `m4a/` | the bytes of an M4A file: Apple Lossless or AAC |
| `protocol/` | the messages between the page and its workers |
| `test-support/` | helpers that make a test that cannot run fail where evidence is claimed |
| `xtask/` | the static server, the browser test runners and other tools |
| `docs/` | the docs; [`docs/README.md`](docs/README.md) is their index |

## Licence

MIT or Apache-2.0, at your option (`LICENSE-MIT`, `LICENSE-APACHE`), except `m4a/`.  `m4a/` is Apache-2.0 only, because its ALAC encoder is a port of Apple's ALAC reference (decision 0029).  The web app ships `m4a/`, so the web app holds Apache-2.0-only code.  `THIRD-PARTY.md` lists the third-party crates and their licences.  The model weights are not covered; see "The model".

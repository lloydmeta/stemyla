//! `xtask e2e <scenario> [options]`: drives the built web app (`app/dist`)
//! in Safari or Chrome through WebDriver and checks what it does.
//!
//! Scenarios (CI runs those that need neither a GPU nor a model):
//! * `smoke`: drop generated stems, Play (every lane from browser storage),
//!   change the tempo; a drop that fails names its step; the page preloads
//!   `app.js` and `app_bg.wasm` and no wasm-bindgen snippet (decision 0037).
//! * `decode`: the decode worker writes the session files of a 44.1 kHz
//!   WAV, a 48 kHz WAV, an ALAC M4A with an `elst` delay and the generated
//!   stems, equal to the native decode;
//!   a reload opens a complete session as stored lanes with no decode, and decodes a
//!   session of the M4 layout (`e2e/decode.rs`).
//! * `playback`: a song restored with six stems plays every lane, "original"
//!   too, from browser storage through the read-ahead buffer, with no
//!   underrun, after a seek too (M6, `e2e/playback.rs`).
//! * `old-session`: a session of M4's layout, of 1 minute and then of 5
//!   minutes, restores through the decode worker and the stem overviews,
//!   plays its 7 lanes from storage, and the page's WebAssembly memory
//!   stays under a fixed bound and does not grow with the song (M7,
//!   `e2e/old_session.rs`).
//! * `audio-resume`: a song restored at page load plays after one click,
//!   with Web Audio behaving as in Safari; stems stored with it come back
//!   with it.
//! * `capture`: "Listen…" and "A browser tab" capture the `synth` mix: from a
//!   second tab on the tab route off macOS, else from Chrome's fake input
//!   device (TD-109).  A reload
//!   keeps what the capture wrote, and the Storage menu opens it; "Stop
//!   listening" opens the kept song with the frames of its time; the end of
//!   the track stops a capture too (M1 of listen-along, `e2e/capture.rs`).
//! * `capture-separate`: with the model loaded (`--weights`), a capture on
//!   the fake route separates while it grows, and opens with its stems.
//!   At the stop, the original lane has the waveform of the kept song.
//!   After a `stored`, each stem lane has columns for the stored frames,
//!   and they are not all zero.
//!   "Separate 6 stems" of the opened capture gives the same stem files
//!   (M2 of listen-along, `e2e/capture.rs`).  The page logs no line of
//!   suspended stem graphs in the two separations.
//! * `capture-play`: with the model loaded (`--weights`) and the default
//!   chunk, a capture on the fake route plays its stems while it grows,
//!   with the app's tab hidden at the start.  "Go live" brings the lag
//!   to 15 s to 22 s, and the frames that played equal the kept files (M3
//!   of listen-along, `e2e/capture.rs`).
//! * `capture-input`: "Listen…", "An input device", the setup steps and
//!   "Start listening" capture Chrome's fake input device, which plays the
//!   `synth` mix.  "Stop listening" after about 8 s opens the kept song,
//!   with the checks of part 2 of `capture` (M4 of listen-along,
//!   `e2e/capture.rs`).
//! * `storage`: the worker's model storage across messages and workers:
//!   queue order, the cross-tab lock, stalled downloads, `?model_url=`;
//!   with `--weights`, also the paths that load a real model (GPU).
//! * `flac`: the release encode worker encodes a 5-minute stem as a FLAC, from
//!   two arrays and from a stored 16-bit WAV in `saves/` (M8).  The stored
//!   case's file equals the arrays case's file, byte for byte, and the
//!   worker removes the WAV.  Logs the times.
//! * `touch`: WebDriver touches in Chrome's emulation of a phone (TD-125).
//!   A tap keeps the default of its start and end, and gives a `click`.  A
//!   pinch does not zoom the page.  A tap on "Rename…" focuses the text
//!   agent inside its `click`.  Chrome only.
//! * `save`: saves the mix of a stored song of 1 and of 10 minutes as WAV,
//!   FLAC, M4A (ALAC) and MP3 through the Save menu.  It also saves M4A
//!   (AAC) where the page offers it.  The page's JS heap during a save must
//!   not grow with the song, nor the worker's memory during a FLAC, an
//!   ALAC or an AAC encode, and an MP3 encode is bounded.  Each ALAC M4A
//!   decodes to the WAV's samples, and each AAC M4A to the mix's length at
//!   lag 0 (M8, M3 and M4 of `docs/plans/completed/m4a.md`, `e2e/save.rs`).
//! * `bench`: `?bench`, every matmul kernel on every model shape (WebGPU).
//! * `selftest`: `?selftest`, the GPU against the CPU reference files
//!   (`--weights`, and `xtask roformer-selftest` output).  With no
//!   `--query`, it tests `mm=s64`.  A `--query` with no `selftest` key
//!   gets `selftest=stages&` before it: `--query mm=<kernel>` tests that
//!   kernel, and `--query selftest=stages` tests the kernels that the GPU
//!   chooses.  A `--query` with no `step_limit` that has a number gets
//!   `step_limit=600` at its end.
//! * `separate`: drop a clip and the model, Separate, lanes appear
//!   (`--weights`).  The clip is kept in browser storage, so it separates
//!   on the storage path; a fallback to the memory path fails it.  The clip
//!   is a 48 kHz WAV, or with `--flac` a 96 kHz FLAC.  Before the end of
//!   the separation, the page's first line of the stem lanes names the
//!   columns of each stem, and they are not all zero (M5 of
//!   graphs-while-live).  Its stored frames are fewer than the clip's
//!   frames.  The page logs no line of suspended stem graphs: the peaks of
//!   the real worker fit the page's rule.
//! * `separate-play`: with the model loaded (`--weights`) and the default
//!   chunk, a song of 2 minutes plays while it separates.  The play goes
//!   on through the end of the separation, on the same player.  Each block
//!   of a stem that the reader filled before the end equals the stem file
//!   at the same place (M5 of play-while-stemming-files,
//!   `e2e/separate_play.rs`).
//! * `worker-check`: the worker's separation against PyTorch's
//!   (`--weights`, `--reference` from `tools/roformer_export.py`).
//! * `memory-budget`: separate songs of 1 and 4 minutes, each in a new
//!   browser, and print the peak memory of each and the difference
//!   (`--weights`).  M2 of `docs/plans/completed/stream-from-storage.md`.
//! * `memory-budget` runs at the default chunk, with no query unless
//!   `--query` gives one.  It prints how much the worker's WebAssembly
//!   memory grew during each separation.  It prints how much the page's
//!   grew from the start of each separation to the stems shown.  That
//!   window holds the open of the live song, with its read-ahead buffer
//!   (step 9 of M5 of play-while-stemming-files).  It reads the exact
//!   bytes of the page's memory lines for that growth (step 10).  It
//!   fails if the growth is more than 23,265,280 bytes, or more than
//!   1,769,472 bytes more for the 4-minute song than for the 1-minute
//!   song: the stems show as stored lanes, with no read-back (M7).  The
//!   page's growth includes a write of the mix.
//!   The worker grows by one chunk's working set, so it has four checks
//!   (M1 of `docs/plans/completed/gpu-speed.md`).  It stays flat after
//!   chunk 2.  It grows by at most 4 MB more for the 4-minute song than
//!   for the 1-minute song.  Its growth fits the working set's peak plus
//!   a measured headroom.  The tab total fits the iPhone's budget (MEM-4).
//!   A fallback to the memory path fails it.  It also checks that the
//!   page and the decode worker grow by at most 4 MB while the song opens,
//!   and that Separate writes no second mix (M5); `separate` checks that
//!   too.
//! * `stored-stems`: one worker separates 3 seconds of the synthetic mix on the
//!   memory path, then on the storage path into a session folder, from a mix
//!   file there (`--weights`).  Each stem file equals the memory path's stem as
//!   a 16-bit WAV, byte for byte.  Each `stored` reply has the peaks of its
//!   stems, and the joined peaks equal those of the stem files, bit for
//!   bit.  Each `segment` reply of the memory path has the peaks of its
//!   stems, and the joined peaks equal those of the `f32` samples, bit for
//!   bit but for the sign of a zero.  It prints the SHA-256 of each stem, and
//!   checks them against `--hashes`.  It runs `mm=s64` at a chunk of 16,384
//!   samples, with `attn=split` unless `--query` sets `attn`.  It fails
//!   when the worker does not run the asked `attn` (`auto` asks for none).
//! * `weights`: f16 weights against f32 weights, from a blank page
//!   (`--weights`; M9 of `docs/plans/completed/stream-from-storage.md`).  The
//!   stems of the two formats must be equal bit for bit, with M3's kernels
//!   and with this GPU's own; the speed is reported as a measure.
//! * `perf`: separates the 1-minute song of `memory-budget` at the default
//!   chunk, `--runs N` times (default 1), each in a new browser profile
//!   (`--weights`; M2 of `docs/plans/completed/gpu-speed.md`, `e2e/perf.rs`).
//!   Each run writes `<out>/perf-<browser>-<n>.json`: the browser and its
//!   version, the adapter and its `isFallbackAdapter`, the kernels, the
//!   time of each chunk, the median and the lower quartile of chunks 2 to
//!   N, the whole time and the matmul rate.  With `--query profile=1`, it
//!   adds the GPU time in four groups.  The key of a baseline in
//!   `xtask/perf-baselines.json` is the browser, the adapter text and the
//!   host's chip (`sysctl`).  A run fails when its chunk lower quartile is
//!   over the key's baseline by more than the tolerance.  With no baseline,
//!   it is not gated; `--gate` makes that a failure.  A profile run is
//!   never gated, also with `--gate`.  A fallback adapter value other than
//!   `no`, a software adapter (SwiftShader, llvmpipe, lavapipe, Basic
//!   Render), `--swiftshader`, `--headed` in Chrome, f32 weights, or a
//!   query that
//!   sets `chunk`, `overlap`, `max_elems`, `mm`, `attn`, `weights`, `bench`
//!   or `selftest` is
//!   never a pass: `--gate` and `--update-baselines` fail it.
//!   `--update-baselines` with `--runs 5` or more writes the key's
//!   baseline.  In an update, a run over the old bound gives a note, and
//!   `update_refusal` decides: it refuses each raise of the bound, with
//!   any browser version, unless `--raise "<reason>"` gives the reason.
//!   After a browser update, the reason names it, for example
//!   `--raise "Safari 27.2 to 27.3"`.
//!   With `--base-dist DIR`, `perf` runs the same-session comparison of
//!   the base page in `DIR` and the head page in `--dist`, with HEAD's
//!   `xtask` for both.  It runs blocks of 4 runs in the order base, head,
//!   head, base.  `--runs` is the count of each side: even, and 4 or more.
//!   It starts with `--runs` / 2 blocks, then runs one more block at a
//!   time until a verdict.  It runs 4 blocks at most, or `--runs` / 2 when
//!   that is more.  Each run writes
//!   `<out>/perf-<browser>-<base or head>-<n>.json`.  The figure of a run
//!   is its chunk lower quartile.  The change of a block is
//!   `(H1 + H2) / (B1 + B2) - 1`.  A block is a loss over `CHANGE_T`, a
//!   gain under `-CHANGE_T`, else no change.  A block is spoiled when the
//!   two runs of a side chose the same kernels and differ by more than
//!   `SPOIL_N`.  A spoiled block does not count.  When each side chose one
//!   set of kernels, the verdict is the class of 2 blocks or more
//!   (`perf::compared`).  It allows at most one block of another class,
//!   and not a loss and a gain together; else it is undecided.  When the
//!   runs of a side chose different kernels, it runs each block up to that
//!   most.  Then the verdict is the class of the mean change of the blocks
//!   that are not spoiled, and needs 2 of them (`perf::mean_verdict`).
//!   "3 % or more" then uses the size of that mean.  It prints each kernel
//!   choice with its count, under "kernels differ".  `--query` applies to
//!   both sides.  `--head-query Q` sets each key of `Q` on the head's
//!   query: a key of both takes the head's value, and a new key goes at
//!   the end (`perf::side_query`).  The output gives the query of each
//!   side before the first run.  A comparison refuses `attn=split` and
//!   `attn=time` in `--query` or `--head-query`, since both split the
//!   frequency axis.  It fails a run whose `kernels:` line does not name
//!   the `attn` that its side's query forces (`attn=auto` forces none).
//!   `perf` refuses `--head-query` without `--base-dist`.  It refuses
//!   `--gate`, `--update-baselines` and `--swiftshader`.  It refuses a run
//!   on a fallback or a software adapter (GPU-3).  It refuses a run whose
//!   chunk times have 1 decimal: the oldest base is `59da862`, the first
//!   commit that logs them with 2.
//!
//! Options: `--browser safari|chrome`, `--dist DIR` (default `app/dist`),
//! `--out DIR` (logs and screenshots; default `target/e2e/<scenario>`),
//! `--headed` (Chrome with a window), `--swiftshader` (Chrome's software
//! WebGPU, for machines without a GPU), `--chrome-arg ARG` (one more
//! argument for Chrome; give it once for each argument), `--query Q` (page URL query for
//! the GPU scenarios), `--weights FILE`, `--selftest-dir DIR`,
//! `--reference DIR`, `--download`, `--flac`, `--hashes H1,...,H6` (the
//! six SHA-256s of `stored-stems`, in the worker's stem order), `--runs N`,
//! `--gate`, `--update-baselines`, `--raise REASON`, `--base-dist DIR` and
//! `--head-query Q` (`perf`), and click
//! positions `--play-x`,
//! `--tempo-x`, `--download-x`, `--separate-x` (CSS pixels in the top bar).
//! `capture` takes `--listen-x`, `--tab-x`, `--tab-y`, `--stop-x`,
//! `--stop-y`, `--storage-x`, `--open-x` and `--open-y`.  `capture-input`
//! takes `--listen-x`, `--stop-x`, `--input-x`, `--input-y`, `--start-x`
//! and `--start-y`.  Its row of "Stop listening" is `INPUT_STOP_Y`.
//!
//! Each scenario has a time limit from its start ([`scenario_limit_secs`]).
//! Each run of `perf` has its own limit, from when the run opens its page
//! ([`Opts::deadline`]).  At the limit, a wait fails with one line
//! ([`limit_line`]).  Its error
//! drops the page, which ends the WebDriver session and stops the driver.
//!
//! Classic WebDriver has no console events and no init scripts, so the
//! server adds `xtask/e2e/*.js` to the page (`xtask serve --inject`): one
//! keeps the console in `window.__e2e_log`, which this runner reads.

use crate::drivers::Browser;
use crate::serve;
use crate::webdriver::{Driver, Session, start_session};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

mod capture;
mod decode;
mod old_session;
mod perf;
mod playback;
mod save;
mod separate_play;
mod touch;
mod weights;

/// The viewport the click positions are measured in.
const VIEWPORT: (u32, u32) = (1100, 700);
/// The top bar's buttons sit on this line.
const BAR_Y: f64 = 15.0;
/// The mix lane's Save button and its menu's items (see [`Opts`]).
const SAVE_X: f64 = 54.0;
const SAVE_Y: f64 = 111.0;
const ITEM_X: f64 = 100.0;
const ITEM_Y: f64 = 168.0;
const ITEM_DY: f64 = 21.0;
/// `capture`'s clicks, with no model loaded (see [`Opts`]).  "Listen…" and the
/// Storage menu are in the top bar; "A browser tab" is in the source
/// dialog, in the middle of the viewport; "Stop listening" is in the
/// status row under the top bar of a page with a song shown, before the
/// row's line; "Open" is the first of the Storage menu's list.  "Stop
/// listening" was measured again on 2026-12-05 (M3 of listen-along), with
/// the top bar in two rows of one line each.  "A browser tab" was measured
/// again on 2026-12-06 (M4 of listen-along): the dialog's second option
/// moves it up, and it spans rows 349 to 366.  "Open" was measured again
/// on 2026-12-07 (intent review of M5, round 2): each Storage entry shows
/// its name on one line and its buttons on the line under it, and "Open"
/// spans rows 93 to 107 and columns 480 to 512.
const LISTEN_X: f64 = 611.0;
const TAB_X: f64 = 374.0;
const TAB_Y: f64 = 358.0;
const STOP_X: f64 = 52.0;
const STOP_Y: f64 = 76.0;
const STORAGE_X: f64 = 498.0;
const OPEN_X: f64 = 496.0;
const OPEN_Y: f64 = 100.0;
/// `capture-input`'s clicks: "An input device" in the source dialog, under
/// "A browser tab", and "Start listening" of the setup steps, at the
/// bottom right of the modal.  Measured on 2026-12-06 (M4 of
/// listen-along), in Chrome 158 with its fake devices: "An input device"
/// spans rows 371 to 388 and columns 330 to 427, and "Start listening"
/// spans rows 515 to 531 and columns 762 to 849.
const INPUT_X: f64 = 378.0;
const INPUT_Y: f64 = 380.0;
const START_X: f64 = 806.0;
const START_Y: f64 = 523.0;
/// The longest wait, in seconds, for a run of the model on the GPU: 4
/// hours, for a slow GPU or SwiftShader.  The scenario's time limit
/// ([`scenario_limit_secs`]) can end a wait sooner.
const MODEL_RUN_SECS: u64 = 4 * 3600;
/// Chrome's flag for a page that uses WebGPU.
const WEBGPU_ARG: &str = "--enable-unsafe-webgpu";
/// Chrome's flags for a page that runs the model on the GPU and plays with
/// no user gesture.
const GPU_AUDIO_ARGS: [&str; 2] = [WEBGPU_ARG, "--autoplay-policy=no-user-gesture-required"];

/// The scenarios of `xtask e2e`, in the order of its usage text.
const SCENARIOS: [&str; 22] = [
    "smoke",
    "decode",
    "playback",
    "old-session",
    "audio-resume",
    "capture",
    "capture-separate",
    "capture-play",
    "capture-input",
    "storage",
    "flac",
    "touch",
    "save",
    "bench",
    "selftest",
    "separate",
    "separate-play",
    "worker-check",
    "memory-budget",
    "stored-stems",
    "weights",
    "perf",
];

/// The time limit of `smoke`, `decode`, `playback`, `old-session`,
/// `audio-resume`, `capture`, `capture-input`, `flac` and `touch`, in
/// seconds.  `touch` took about 5 s on the M2 Pro.  CI
/// run 40894815433 ran these but `capture` and `capture-input`, and
/// `storage`, in 4.0 minutes together.  `old-session` took 46 s on CI, and
/// `flac` 26 s on the maintainer's Mac.  `capture` took about 25 s on the
/// M2 Pro (M1 of listen-along), and `capture-input` about 12 s (M4 of
/// listen-along).
const NO_MODEL_LIMIT_S: u64 = 15 * 60;
/// The time limit of `storage`, in seconds.  With `--weights`, it also loads
/// a real model, and no run of that was measured.
const STORAGE_LIMIT_S: u64 = 30 * 60;
/// The time limit of one run of `perf`, in seconds, from when the run opens
/// its page.  On 2026-11-12, a run took 99 s in Safari and 70 s in Chrome
/// on the M2 Pro.
const PERF_RUN_LIMIT_S: u64 = 10 * 60;
/// The time limit of `bench`, `selftest`, `separate`, `worker-check`,
/// `stored-stems`, `memory-budget`, `capture-separate`, `capture-play` and
/// `separate-play`, in seconds.  No whole run of the first six was
/// measured, so the limit is generous.
/// `capture-separate` took about 25 s on the M2 Pro (M2 of listen-along).
const GPU_LIMIT_S: u64 = 60 * 60;
/// The time limit of `weights`, in seconds.  No whole run was measured, so
/// the limit is generous.  Its part 3 alone separates about 60 s of audio 10
/// times.  Each took 70 to 95 s on the Radeon (`stream-from-storage-m9.md`).
const WEIGHTS_LIMIT_S: u64 = 2 * 60 * 60;

/// The time limit of a scenario, in seconds, from the start of `xtask e2e`;
/// `None` for a name that is not a scenario.  `perf` has this limit for each
/// run, from when the run opens its page ([`Opts::deadline`]).  A scenario
/// that runs the model has [`MODEL_RUN_SECS`] with `swiftshader`, since no
/// such run was measured.
///
/// `save` has the limit of its CI step ([`save::STEP_LIMIT_S`]).  On CI, the
/// step's clock starts before `cargo` builds xtask, so the step limit ends
/// `save` first, with no limit line (TD-100).  The risk is low.  Each wait of
/// `save` has its own end.  CI discards a hosted runner after the job, with
/// its browser and driver.
fn scenario_limit_secs(scenario: &str, swiftshader: bool) -> Option<u64> {
    let model_run = |secs| if swiftshader { MODEL_RUN_SECS } else { secs };
    Some(match scenario {
        "smoke" | "decode" | "playback" | "old-session" | "audio-resume" | "capture"
        | "capture-input" | "flac" | "touch" => NO_MODEL_LIMIT_S,
        "storage" => STORAGE_LIMIT_S,
        "save" => save::STEP_LIMIT_S,
        "bench" | "selftest" | "separate" | "worker-check" | "stored-stems" | "memory-budget"
        | "capture-separate" | "capture-play" | "separate-play" => model_run(GPU_LIMIT_S),
        "weights" => model_run(WEIGHTS_LIMIT_S),
        "perf" => model_run(PERF_RUN_LIMIT_S),
        _ => return None,
    })
}

/// The line of a scenario that its time limit stops.
fn limit_line(scenario: &str, limit_secs: u64, what: &str) -> String {
    format!(
        "e2e {scenario} FAILED: its time limit of {limit_secs} s ended while it waited for {what}"
    )
}

/// What a wait does next.
#[derive(Debug, PartialEq, Eq)]
enum WaitState {
    /// It waits on.
    Going,
    /// It ends with no match, at its own end.
    Ended,
    /// It fails, since the scenario's time limit ended first.
    OverLimit,
}

/// The state at `now` of a wait that ends by itself at `own_end`, in a
/// scenario whose time limit ends at `deadline`.  A wait whose own end comes
/// first is never over the limit; the next wait is.
fn wait_state(now: Instant, own_end: Instant, deadline: Instant) -> WaitState {
    if own_end <= deadline {
        if now > own_end {
            WaitState::Ended
        } else {
            WaitState::Going
        }
    } else if now >= deadline {
        WaitState::OverLimit
    } else {
        WaitState::Going
    }
}

const SWIFTSHADER: [&str; 7] = [
    WEBGPU_ARG,
    "--enable-features=Vulkan",
    "--use-vulkan=swiftshader",
    "--use-webgpu-adapter=swiftshader",
    "--use-angle=swiftshader",
    "--enable-unsafe-swiftshader",
    "--ignore-gpu-blocklist",
];

pub struct Opts {
    pub scenario: String,
    pub browser: Browser,
    pub dist: PathBuf,
    pub out: PathBuf,
    pub headed: bool,
    pub swiftshader: bool,
    /// More arguments for Chrome, one for each `--chrome-arg`.
    pub chrome_args: Vec<String>,
    pub query: Option<String>,
    pub weights: Option<PathBuf>,
    pub selftest_dir: PathBuf,
    pub reference: Option<PathBuf>,
    pub download: bool,
    /// `separate` drops a 16-bit 96 kHz FLAC clip, not a 48 kHz WAV.
    pub flac: bool,
    /// `stored-stems` checks the stems' SHA-256s against these.
    pub hashes: Option<String>,
    /// `perf`: the number of runs, each in a new browser profile.
    pub runs: usize,
    /// `perf`: a run with no baseline, or that is never a pass, fails.  A
    /// profile run is not gated, also with this option.
    pub gate: bool,
    /// `perf`: the runs write the baseline of their key.
    pub update_baselines: bool,
    /// `perf`: the reason of a raise of the bound.
    pub raise: Option<String>,
    /// `perf`: the page of the base of a same-session comparison.
    pub base_dist: Option<PathBuf>,
    /// `perf --base-dist`: the keys that the head's query sets on
    /// `--query` ([`perf::side_query`]).
    pub head_query: Option<String>,
    pub play_x: f64,
    pub tempo_x: f64,
    pub download_x: f64,
    pub separate_x: f64,
    /// `capture`: "Listen…" in the top bar, "A browser tab" in its dialog,
    /// "Stop listening" in the status row, the Storage menu, and the first
    /// "Open" of its list, in CSS pixels of the viewport.
    pub listen_x: f64,
    pub tab_x: f64,
    pub tab_y: f64,
    pub stop_x: f64,
    pub stop_y: f64,
    pub storage_x: f64,
    pub open_x: f64,
    pub open_y: f64,
    /// `capture-input`: "An input device" in the source dialog, and "Start
    /// listening" of the setup steps, in CSS pixels of the viewport.
    pub input_x: f64,
    pub input_y: f64,
    pub start_x: f64,
    pub start_y: f64,
    /// The mix lane's "Save" button, and its menu's first item (`save`),
    /// in CSS pixels of the viewport.
    pub save_x: f64,
    pub save_y: f64,
    pub item_x: f64,
    pub item_y: f64,
    /// The rows of the Save menu's items, in CSS pixels.
    pub item_dy: f64,
    /// When the options were read, the start of the scenario's time limit
    /// ([`Opts::deadline`]).
    pub started: Instant,
    /// The scenario's time limit, in seconds ([`scenario_limit_secs`]).
    pub limit_secs: u64,
}

impl Opts {
    pub fn parse(args: &[String]) -> Result<Self> {
        let scenario = args
            .first()
            .filter(|s| !s.starts_with("--"))
            .with_context(|| format!("usage: xtask e2e <{}> [options]", SCENARIOS.join("|")))?
            .clone();
        let started = Instant::now();
        // Defaults are in the workspace, wherever this runs from.
        let root = crate::workspace_root();
        let mut o = Self {
            out: root.join("target/e2e").join(&scenario),
            scenario,
            browser: Browser::default_here(),
            dist: root.join("app/dist"),
            headed: false,
            swiftshader: false,
            chrome_args: Vec::new(),
            query: None,
            weights: None,
            selftest_dir: root.join("third_party/roformer/selftest"),
            reference: None,
            download: false,
            flac: false,
            hashes: None,
            runs: 1,
            gate: false,
            update_baselines: false,
            raise: None,
            base_dist: None,
            head_query: None,
            // Positions in the 1100-pixel top bar with no model loaded.
            // "Listen…" (M1 of listen-along) comes before Play, and moves
            // Play and the tempo slider 62 pixels right.
            play_x: 662.0,
            // 75% on the 50..150% tempo slider while playing ("Pause" is
            // wider than "Play" and pushes the slider right).
            tempo_x: 799.0,
            download_x: 263.0,
            // "Separate 6 stems" takes the place of the model buttons.
            separate_x: 245.0,
            listen_x: LISTEN_X,
            tab_x: TAB_X,
            tab_y: TAB_Y,
            stop_x: STOP_X,
            stop_y: STOP_Y,
            storage_x: STORAGE_X,
            open_x: OPEN_X,
            open_y: OPEN_Y,
            input_x: INPUT_X,
            input_y: INPUT_Y,
            start_x: START_X,
            start_y: START_Y,
            // The mix lane's Save button and its menu, with a song of a
            // source and two stems shown (`save`).
            save_x: SAVE_X,
            save_y: SAVE_Y,
            item_x: ITEM_X,
            item_y: ITEM_Y,
            item_dy: ITEM_DY,
            started,
            // Set from the scenario and its options after the loop.
            limit_secs: 0,
        };
        let mut i = 1;
        while i < args.len() {
            let flag = args[i].as_str();
            let mut value = || -> Result<String> {
                i += 1;
                args.get(i)
                    .cloned()
                    .with_context(|| format!("{flag} needs a value"))
            };
            match flag {
                "--browser" => o.browser = Browser::parse(&value()?)?,
                "--dist" => o.dist = value()?.into(),
                "--out" => o.out = value()?.into(),
                "--headed" => o.headed = true,
                "--swiftshader" => o.swiftshader = true,
                "--chrome-arg" => o.chrome_args.push(value()?),
                "--query" => o.query = Some(value()?),
                "--weights" => o.weights = Some(value()?.into()),
                "--selftest-dir" => o.selftest_dir = value()?.into(),
                "--reference" => o.reference = Some(value()?.into()),
                "--download" => o.download = true,
                "--flac" => o.flac = true,
                "--hashes" => o.hashes = Some(value()?),
                "--runs" => o.runs = value()?.parse()?,
                "--gate" => o.gate = true,
                "--update-baselines" => o.update_baselines = true,
                "--raise" => o.raise = Some(value()?),
                "--base-dist" => o.base_dist = Some(value()?.into()),
                "--head-query" => o.head_query = Some(value()?),
                "--play-x" => o.play_x = value()?.parse()?,
                "--tempo-x" => o.tempo_x = value()?.parse()?,
                "--download-x" => o.download_x = value()?.parse()?,
                "--separate-x" => o.separate_x = value()?.parse()?,
                "--listen-x" => o.listen_x = value()?.parse()?,
                "--tab-x" => o.tab_x = value()?.parse()?,
                "--tab-y" => o.tab_y = value()?.parse()?,
                "--stop-x" => o.stop_x = value()?.parse()?,
                "--stop-y" => o.stop_y = value()?.parse()?,
                "--storage-x" => o.storage_x = value()?.parse()?,
                "--open-x" => o.open_x = value()?.parse()?,
                "--open-y" => o.open_y = value()?.parse()?,
                "--input-x" => o.input_x = value()?.parse()?,
                "--input-y" => o.input_y = value()?.parse()?,
                "--start-x" => o.start_x = value()?.parse()?,
                "--start-y" => o.start_y = value()?.parse()?,
                "--save-x" => o.save_x = value()?.parse()?,
                "--save-y" => o.save_y = value()?.parse()?,
                "--item-x" => o.item_x = value()?.parse()?,
                "--item-y" => o.item_y = value()?.parse()?,
                "--item-dy" => o.item_dy = value()?.parse()?,
                other => bail!("unknown option {other}"),
            }
            i += 1;
        }
        o.limit_secs = scenario_limit_secs(&o.scenario, o.swiftshader)
            .with_context(|| format!("unknown scenario {}", o.scenario))?;
        touch::needs_chrome(&o.scenario, o.browser)?;
        if o.browser != Browser::Chrome && !o.chrome_args.is_empty() {
            bail!("--chrome-arg needs --browser chrome");
        }
        Ok(o)
    }

    /// The end of the time limit of a page that opens at `opened`.  The
    /// limit of `perf` starts when each run opens its page, so each run has
    /// its own.  The limit of another scenario starts at [`Opts::started`].
    fn deadline(&self, opened: Instant) -> Result<Instant> {
        let start = if self.scenario == "perf" {
            opened
        } else {
            self.started
        };
        start
            .checked_add(Duration::from_secs(self.limit_secs))
            .context("the time limit is too long")
    }

    fn weights(&self) -> Result<&Path> {
        let w = self
            .weights
            .as_deref()
            .context("this scenario needs the model: --weights <bs_roformer_sw.*.safetensors>")?;
        if !w.is_file() {
            bail!("no model file at {}", w.display());
        }
        Ok(w)
    }
}

pub fn run(args: &[String]) -> Result<()> {
    let o = Opts::parse(args)?;
    let on_macos = cfg!(target_os = "macos");
    crate::drivers::refuse_a_locked_screen(o.browser, on_macos, crate::drivers::ioreg_root)?;
    let _active = crate::drivers::keep_user_active(o.browser, on_macos, crate::drivers::caffeinate);
    // Its drop reports what Safari left, after each driver of the run ended.
    let _safari_data = crate::drivers::watch_safari_data(
        o.browser,
        on_macos,
        crate::drivers::darwin_user_temp_dir,
    );
    if !o.dist.join("index.html").is_file() {
        bail!(
            "{} has no index.html (build the app first: cd app && trunk build --release)",
            o.dist.display()
        );
    }
    std::fs::create_dir_all(&o.out)?;
    match o.scenario.as_str() {
        "smoke" => smoke(&o),
        "decode" => decode::run(&o),
        "playback" => playback::run(&o),
        "old-session" => old_session::run(&o),
        "audio-resume" => audio_resume(&o),
        "capture" => capture::run(&o),
        "capture-separate" => capture::run_separate(&o),
        "capture-play" => capture::run_play(&o),
        "capture-input" => capture::run_input(&o),
        "storage" => storage(&o),
        "flac" => flac(&o),
        "touch" => touch::run(&o),
        "save" => save::run(&o),
        "bench" => bench(&o),
        "selftest" => selftest(&o),
        "separate" => separate(&o),
        "separate-play" => separate_play::run(&o),
        "worker-check" => worker_check(&o),
        "memory-budget" => memory_budget(&o),
        "stored-stems" => stored_stems(&o),
        "weights" => weights::run(&o),
        "perf" => perf(&o),
        other => bail!("unknown scenario {other}"),
    }
}

/// The app's static files plus `mounts`, on a free port, for the rest of
/// the process; returns its base URL.
fn start_server(dist: &Path, mut mounts: serve::Mounts, inject: &[&str]) -> Result<String> {
    let helpers = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/e2e"));
    mounts.push(("/__e2e/".into(), helpers));
    mounts.push(("/".into(), dist.to_path_buf()));
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let base = format!("http://{}", listener.local_addr()?);
    let inject = inject.iter().map(|s| format!("/__e2e/{s}")).collect();
    std::thread::spawn(move || serve::serve_with(listener, mounts, inject));
    Ok(base)
}

/// Chrome's arguments for a session: those of the scenario, those of the
/// options, then each `--chrome-arg`.
fn session_args(o: &Opts, scenario: &[&str], phone: bool) -> Vec<String> {
    let mut args: Vec<String> = scenario.iter().map(|s| s.to_string()).collect();
    if o.swiftshader {
        args.extend(SWIFTSHADER.iter().map(|s| s.to_string()));
    }
    if !o.headed {
        args.push("--headless=new".into());
    }
    // Without a usable GPU (CI), Chrome refuses WebGL, which the app
    // draws with, unless it may fall back to SwiftShader.
    args.push("--enable-unsafe-swiftshader".into());
    // A phone's viewport comes from Chrome's emulation, not the window.
    if !phone {
        args.push(format!("--window-size={},{}", VIEWPORT.0, VIEWPORT.1));
    }
    args.extend(o.chrome_args.iter().cloned());
    one_switch_of_features(args)
}

/// `args` with one `--enable-features` and one `--disable-features`, each
/// with the names of all of its kind, at the place of the first.  Chrome
/// reads only the last switch of each kind.
fn one_switch_of_features(args: Vec<String>) -> Vec<String> {
    ["--enable-features=", "--disable-features="]
        .into_iter()
        .fold(args, |args, switch| {
            let names: Vec<&str> = args
                .iter()
                .filter_map(|arg| arg.strip_prefix(switch))
                .collect();
            let mut one = Some(format!("{switch}{}", names.join(",")));
            args.iter()
                .filter_map(|arg| match arg.starts_with(switch) {
                    true => one.take(),
                    false => Some(arg.clone()),
                })
                .collect()
        })
}

/// One browser on one page, with the page's console as it arrives.
/// Its log is written to `<out>/<scenario>.log` when it is dropped, so a
/// scenario that stops early still leaves one.  A drop also ends the
/// WebDriver session, then stops the driver process.  A wait past the
/// scenario's time limit gives an error, so its `?` drops the page.
struct Page {
    session: Session,
    /// `None` only for a page on a fake driver in a test.
    _driver: Option<Driver>,
    base: String,
    t0: Instant,
    log: Vec<String>,
    out: PathBuf,
    scenario: String,
    failures: Vec<String>,
    /// The end of the scenario's time limit.
    deadline: Instant,
    limit_secs: u64,
}

impl Page {
    /// Starts the browser and opens `path` (relative to the server).
    fn open(o: &Opts, base: String, chrome_args: &[&str], path: &str) -> Result<Self> {
        Self::open_as(o, base, chrome_args, path, None)
    }

    /// Starts Chrome as `phone`, with touch input, and opens `path`.
    fn open_phone(
        o: &Opts,
        base: String,
        path: &str,
        phone: crate::webdriver::Phone,
    ) -> Result<Self> {
        Self::open_as(o, base, &[], path, Some(phone))
    }

    fn open_as(
        o: &Opts,
        base: String,
        chrome_args: &[&str],
        path: &str,
        phone: Option<crate::webdriver::Phone>,
    ) -> Result<Self> {
        let args = session_args(o, chrome_args, phone.is_some());
        let deadline = o.deadline(Instant::now())?;
        let (driver, session) = start_session(o.browser, &args, phone)?;
        let tries = match phone {
            Some(phone) => vec![format!(
                "{}x{} from the phone's emulation",
                phone.width, phone.height
            )],
            None => session.set_viewport(VIEWPORT.0, VIEWPORT.1)?,
        };
        let mut page = Self {
            session,
            _driver: Some(driver),
            base,
            t0: Instant::now(),
            log: Vec::new(),
            out: o.out.clone(),
            scenario: o.scenario.clone(),
            failures: Vec::new(),
            deadline,
            limit_secs: o.limit_secs,
        };
        page.note(&format!("viewport: {}", tries.join("; ")));
        page.session.goto(&page.url(path))?;
        Ok(page)
    }

    fn url(&self, path: &str) -> String {
        format!("{}/{}", self.base, path.trim_start_matches('/'))
    }

    fn note(&mut self, text: &str) {
        let line = format!("[{:.1}s] {text}", self.t0.elapsed().as_secs_f64());
        println!("{line}");
        self.log.push(line);
    }

    /// Takes the page's new console lines into the log.
    fn poll(&mut self) -> Result<()> {
        let lines = self.session.execute(
            "return window.__e2e_log ? window.__e2e_log.splice(0) : [];",
            json!([]),
        )?;
        for l in lines.as_array().into_iter().flatten() {
            let text = l.as_str().unwrap_or_default().to_string();
            // Chromium's software GL notes, not the page's.
            if !text.contains("GL Driver") {
                self.note(&text);
            }
        }
        Ok(())
    }

    /// The position in the log from which [`wait_for`](Self::wait_for)
    /// should look.
    fn mark(&self) -> usize {
        self.log.len()
    }

    /// The first log line after `from` that `matches`, waiting up to `secs`.
    /// Past the scenario's time limit, an error that names `what`.
    fn wait_for(
        &mut self,
        from: usize,
        secs: u64,
        what: &str,
        matches: impl Fn(&str) -> bool,
    ) -> Result<Option<String>> {
        let own_end = Instant::now() + Duration::from_secs(secs);
        loop {
            self.poll()?;
            if let Some(l) = self.log[from.min(self.log.len())..]
                .iter()
                .find(|l| matches(l))
            {
                return Ok(Some(l.clone()));
            }
            match wait_state(Instant::now(), own_end, self.deadline) {
                WaitState::Going => std::thread::sleep(Duration::from_millis(250)),
                WaitState::Ended => return Ok(None),
                WaitState::OverLimit => return Err(self.over_limit(what)),
            }
        }
    }

    /// Lets the page run for `secs`, collecting its console.  Past the
    /// scenario's time limit, an error.
    fn idle(&mut self, secs: f64) -> Result<()> {
        let own_end = Instant::now() + Duration::from_secs_f64(secs);
        loop {
            match wait_state(Instant::now(), own_end, self.deadline) {
                WaitState::Going => {
                    self.poll()?;
                    std::thread::sleep(Duration::from_millis(250));
                }
                WaitState::Ended => return Ok(()),
                WaitState::OverLimit => {
                    return Err(self.over_limit(&format!("the page to run for {secs} s")));
                }
            }
        }
    }

    /// Runs `script` in the page through `execute_async`, for up to `secs`
    /// but not past the scenario's time limit.  Past the limit, an error
    /// that names `what`.
    fn run_script(&mut self, script: &str, args: Value, secs: u64, what: &str) -> Result<Value> {
        let own_end = Instant::now() + Duration::from_secs(secs);
        let over =
            |p: &Self| wait_state(Instant::now(), own_end, p.deadline) == WaitState::OverLimit;
        if over(self) {
            return Err(self.over_limit(what));
        }
        let timeout = own_end
            .min(self.deadline)
            .saturating_duration_since(Instant::now());
        match self.session.execute_async(script, args, timeout) {
            Err(_) if over(self) => Err(self.over_limit(what)),
            result => result,
        }
    }

    /// The error of a wait for `what` past the scenario's time limit.  The
    /// log gets its line too.
    fn over_limit(&mut self, what: &str) -> anyhow::Error {
        let line = limit_line(&self.scenario, self.limit_secs, what);
        self.note(&line);
        anyhow::anyhow!(line)
    }

    fn check(&mut self, ok: bool, what: &str) {
        if ok {
            self.note(&format!("ok: {what}"));
        } else {
            self.note(&format!("FAIL: {what}"));
            self.failures.push(what.to_string());
        }
    }

    fn click(&mut self, x: f64, what: &str) -> Result<()> {
        self.note(&format!("click {what} at ({x}, {BAR_Y})"));
        self.session.click(x, BAR_Y)
    }

    /// Clicks at (`x`, `y`) in CSS pixels of the viewport.
    fn click_at(&mut self, x: f64, y: f64, what: &str) -> Result<()> {
        self.note(&format!("click {what} at ({x}, {y})"));
        self.session.click(x, y)
    }

    fn reload(&mut self) -> Result<()> {
        self.poll()?;
        self.note("reload");
        self.session.refresh()
    }

    fn screenshot(&mut self, name: &str) -> Result<()> {
        let path = self.out.join(format!("{name}.png"));
        self.session.screenshot(&path)?;
        self.note(&format!("screenshot {}", path.display()));
        Ok(())
    }

    /// Drops files (URLs on the server, with names and types) on the app's
    /// canvas the way a user's drop arrives.
    fn drop_files(&mut self, files: &[(&str, &str, &str)]) -> Result<()> {
        let files: Vec<Value> = files
            .iter()
            .map(|(url, name, kind)| json!({ "url": url, "name": name, "type": kind }))
            .collect();
        let dropped = self.run_script(
            r#"const [files, done] = arguments;
            (async () => {
              // Names the step that fails: on the CI runner of a private
              // repo, a drop failed with only "Failed to fetch".
              const get = async (url) => {
                const stage = async (name, work) => {
                  try {
                    return await work();
                  } catch (e) {
                    const space = await Promise.resolve()
                      .then(() => navigator.storage.estimate())
                      .then(JSON.stringify, String);
                    throw `${name} of ${url}: ${e}; online ${navigator.onLine}; storage ${space}`;
                  }
                };
                const response = await stage("the fetch", () => fetch(url));
                const length = response.headers.get("content-length");
                return stage(`the body (status ${response.status}, ${length} bytes)`, () => response.blob());
              };
              const dt = new DataTransfer();
              for (const f of files) {
                const b = await get(f.url);
                dt.items.add(new File([b], f.name, { type: f.type }));
              }
              const c = document.querySelector("canvas");
              const r = c.getBoundingClientRect();
              const opts = { bubbles: true, cancelable: true, dataTransfer: dt, clientX: r.width / 2, clientY: r.height / 2 };
              for (const t of ["dragenter", "dragover", "drop"]) c.dispatchEvent(new DragEvent(t, opts));
              return dt.files.length;
            })().then(done, (e) => done(`error: ${e}`));"#,
            json!([files]),
            300,
            "the drop of the files",
        )?;
        self.note(&format!("dropped {dropped} files"));
        if dropped.as_u64() != Some(files.len() as u64) {
            bail!("the drop failed: {dropped}");
        }
        Ok(())
    }

    fn errors(&self) -> Vec<String> {
        page_errors(&self.log)
    }

    /// An error naming every failed check.
    fn finish(mut self) -> Result<()> {
        let _ = self.poll();
        let name = self.scenario.clone();
        if self.failures.is_empty() {
            println!("{name}: passed");
            Ok(())
        } else {
            bail!("{name} FAILED: {}", self.failures.join("; "))
        }
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        let path = self.out.join(format!("{}.log", self.scenario));
        let written = std::fs::File::create(&path)
            .and_then(|mut f| self.log.iter().try_for_each(|l| writeln!(f, "{l}")));
        match written {
            Ok(()) => println!("log: {}", path.display()),
            Err(e) => eprintln!("could not write {}: {e}", path.display()),
        }
    }
}

/// Log lines that report a page error: uncaught ones, `console.error`, and
/// the app's `log::error!`, which eframe's logger sends to `console.warn`
/// as "ERROR: ...".
fn page_errors(log: &[String]) -> Vec<String> {
    log.iter().filter(|l| is_page_error(l)).cloned().collect()
}

fn is_page_error(line: &str) -> bool {
    line.contains("PAGE ERROR")
        || line.contains("console.error:")
        || line.contains("console.warn: ERROR:")
}

/// Whether `line` ends a wait for `text`: it holds `text`, or the page
/// reports an error.
fn holds_or_error(line: &str, text: &str) -> bool {
    line.contains(text) || is_page_error(line)
}

/// The number after `key` in `line` ("playhead 1234" -> 1234).
fn number_after(line: &str, key: &str) -> Option<f64> {
    let rest = &line[line.find(key)? + key.len()..];
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// Whether `line` reports a playhead at least one second (44 100 frames)
/// into the song.
fn played_a_second(line: &str) -> bool {
    audio_stats(&[line.to_string()], 0)
        .first()
        .is_some_and(|(_, head)| *head >= 44_100.0)
}

/// (tempo, playhead) of every "audio stats" line after `from`.
fn audio_stats(log: &[String], from: usize) -> Vec<(f64, f64)> {
    log[from.min(log.len())..]
        .iter()
        .filter(|l| l.contains("audio stats: ") && l.contains(" callbacks of "))
        .filter_map(|l| Some((number_after(l, "tempo ")?, number_after(l, "playhead ")?)))
        .collect()
}

/// The frames of each callback of every "audio stats" line after `from`.
fn callback_frames(log: &[String], from: usize) -> Vec<u64> {
    log[from.min(log.len())..]
        .iter()
        .filter(|l| l.contains("audio stats: "))
        .filter_map(|l| number_after(l, " callbacks of "))
        .map(|frames| frames as u64)
        .collect()
}

/// Whether the page's output called back with buffers of
/// `engine::slot::WEB_BUFFER_FRAMES` frames: at least one "audio stats"
/// line, and no other size (D6 of the catch-up plan).
fn web_buffers_only(frames: &[u64]) -> bool {
    !frames.is_empty()
        && frames
            .iter()
            .all(|n| *n == u64::from(engine::slot::WEB_BUFFER_FRAMES))
}

/// Fails the scenario unless every "audio stats" line after `from` names
/// callbacks of `engine::slot::WEB_BUFFER_FRAMES` frames.
fn check_web_buffers(p: &mut Page, from: usize) {
    let frames = callback_frames(&p.log, from);
    p.check(
        web_buffers_only(&frames),
        &format!(
            "the output calls back with buffers of {} frames: {frames:?}",
            engine::slot::WEB_BUFFER_FRAMES
        ),
    );
}

/// Writes the synthetic song's stems (`xtask gen-song`) under `out`.
fn synth_stems(out: &Path) -> Result<PathBuf> {
    let dir = out.join("stems");
    if !dir.join("drums.wav").is_file() {
        crate::synth::write_song(&crate::synth::generate(), &dir, false)?;
    }
    Ok(dir)
}

/// A page script for `e2e smoke`: each `Response.blob()` fails with
/// "TypeError: lloyd", and `navigator.storage` is absent.
const BREAK_BODY_AND_STORAGE: &str = r#"window.__e2eBlob = Response.prototype.blob;
Response.prototype.blob = () => Promise.reject(new TypeError("lloyd"));
Object.defineProperty(navigator, "storage", { value: undefined, configurable: true });"#;

/// A page script that undoes [`BREAK_BODY_AND_STORAGE`].
const MEND_BODY_AND_STORAGE: &str = r#"Response.prototype.blob = window.__e2eBlob;
delete navigator.storage;"#;

/// The parts of `wanted` that `text` does not hold, in order.
fn missing_parts<'a>(text: &str, wanted: &[&'a str]) -> Vec<&'a str> {
    wanted
        .iter()
        .copied()
        .filter(|part| !text.contains(part))
        .collect()
}

/// The page loads with WebGL2, and preloads `app.js` and `app_bg.wasm`
/// and no wasm-bindgen snippet (decision 0037).  A drop that cannot fetch
/// its file, or read its body, names the failed step and keeps its cause.
/// A multi-file drop opens the stems, Play starts Web Audio and the
/// playhead, and the tempo slider changes the tempo; no page errors.
fn smoke(o: &Opts) -> Result<()> {
    let stems = synth_stems(&o.out)?;
    let base = start_server(
        &o.dist,
        vec![("/stems/".into(), stems)],
        &["console.js", "audio_contexts.js"],
    )?;
    let mut p = Page::open(
        o,
        base,
        &["--autoplay-policy=no-user-gesture-required"],
        "index.html",
    )?;
    let ready = p.wait_for(0, 60, "the app to start", |l| l.contains("separator: "))?;
    p.check(ready.is_some(), "the app started");
    p.screenshot("smoke_empty")?;
    let webgl2 = p.session.execute(
        "return !!document.createElement('canvas').getContext('webgl2');",
        json!([]),
    )?;
    p.check(webgl2 == json!(true), "WebGL2 is available");
    let head = p
        .session
        .execute("return document.head.outerHTML;", json!([]))?;
    let head = head.as_str().unwrap_or_default();
    let snippets = crate::publish::snippet_preloads(head);
    p.check(
        snippets.is_empty(),
        &format!("the page preloads no wasm-bindgen snippet (decision 0037): {snippets:?}"),
    );
    p.check(
        crate::publish::preloads_app(head, "/"),
        "the page preloads app.js and app_bg.wasm",
    );

    // Each browser refuses a fetch to port 1, a restricted port.
    let unreachable = "http://127.0.0.1:1/lloyd.wav";
    let refused = p.drop_files(&[(unreachable, "lloyd.wav", "audio/wav")]);
    let refusal = refused.map_or_else(|e| e.to_string(), |()| "no error".into());
    let fetch_step = format!("error: the fetch of {unreachable}: ");
    let missing = missing_parts(&refusal, &[&fetch_step, "; storage {"]);
    p.check(
        missing.is_empty(),
        &format!(
            "a failed fetch names its step and the storage estimate: {refusal}; missing {missing:?}"
        ),
    );
    // A body that the page cannot read, in a page with no
    // `navigator.storage`: the error keeps the first cause.
    p.session.execute(BREAK_BODY_AND_STORAGE, json!([]))?;
    let refused = p.drop_files(&[("/stems/drums.wav", "drums.wav", "audio/wav")]);
    p.session.execute(MEND_BODY_AND_STORAGE, json!([]))?;
    let refusal = refused.map_or_else(|e| e.to_string(), |()| "no error".into());
    let wanted = [
        "error: the body (status 200, ",
        " bytes) of /stems/drums.wav: TypeError: lloyd; online ",
        "; storage TypeError",
    ];
    let missing = missing_parts(&refusal, &wanted);
    p.check(
        missing.is_empty(),
        &format!(
            "a failed body read names its step and keeps its cause: {refusal}; missing {missing:?}"
        ),
    );

    let names = ["drums", "bass", "guitar", "keys", "lead"];
    let urls: Vec<String> = names.iter().map(|n| format!("/stems/{n}.wav")).collect();
    let files: Vec<String> = names.iter().map(|n| format!("{n}.wav")).collect();
    let drop: Vec<(&str, &str, &str)> = urls
        .iter()
        .zip(&files)
        .map(|(u, f)| (u.as_str(), f.as_str(), "audio/wav"))
        .collect();
    let from = p.mark();
    p.drop_files(&drop)?;
    let kept = p.wait_for(from, 60, "the dropped stems to be kept", |l| {
        l.contains("song kept in browser storage as session")
    })?;
    p.check(kept.is_some(), "the dropped stems open and are kept");
    p.idle(1.0)?;
    p.screenshot("smoke_loaded")?;

    let from = p.mark();
    p.click(o.play_x, "Play")?;
    let played = p.wait_for(from, 60, "the playhead to move", played_a_second)?;
    p.check(played.is_some(), "the playhead moves after Play");
    // M6: every lane of the dropped stems plays from browser storage.
    let stored = p.wait_for(from, 60, "a playback line", |l| {
        playback::playback_line(l).is_some()
    })?;
    let line = stored.as_deref().and_then(playback::playback_line);
    p.check(
        playback::all_from_storage(line.as_ref(), 5),
        &format!("every lane plays from storage, with no underrun: {line:?}"),
    );
    let contexts = p.session.execute(
        "return (window.__e2e_ctxs || []).map((c) => ({ state: c.state, time: c.currentTime }));",
        json!([]),
    )?;
    p.note(&format!("audio contexts: {contexts}"));
    let running = contexts.as_array().is_some_and(|cs| {
        cs.iter()
            .any(|c| c["state"] == "running" && c["time"].as_f64() > Some(0.5))
    });
    p.check(running, "Web Audio runs (an AudioContext is running)");

    let from = p.mark();
    p.click(o.tempo_x, "the tempo slider at 75%")?;
    // A stats line from just before the click may still be on its way.
    let near_75 = |l: &str| {
        audio_stats(&[l.to_string()], 0)
            .first()
            .is_some_and(|(t, _)| (0.70..=0.80).contains(t))
    };
    let tempo = p.wait_for(from, 60, "the tempo of about 75%", near_75)?;
    p.check(tempo.is_some(), "the tempo slider sets about 75%");
    p.idle(3.0)?;
    p.screenshot("smoke_playing")?;
    let errors = p.errors();
    p.check(
        errors.is_empty(),
        &format!("no page errors ({})", errors.len()),
    );
    p.finish()
}

/// A song stored, then restored when the page
/// loads, which creates its audio output before any user gesture; one
/// click on Play must then start playback.  Chrome is made to behave like
/// Safari (contexts start suspended; `resume()` only during a click);
/// Safari is tested as it is.  Then stems added to the stored session
/// must come back with the song at the next load.
fn audio_resume(o: &Opts) -> Result<()> {
    let stems = synth_stems(&o.out)?;
    // One file that is not called "mix" (the app skips a mix).
    let song = o.out.join("song");
    std::fs::create_dir_all(&song)?;
    std::fs::copy(stems.join("mix.wav"), song.join("song.wav"))?;
    let mut inject = vec!["console.js"];
    if o.browser == Browser::Chrome {
        inject.push("audio_like_safari.js");
    }
    let base = start_server(&o.dist, vec![("/input/".into(), song)], &inject)?;
    let mut p = Page::open(
        o,
        base,
        &["--autoplay-policy=user-gesture-required"],
        "index.html",
    )?;
    p.wait_for(0, 60, "the app to start", |l| l.contains("separator: "))?;
    let from = p.mark();
    p.drop_files(&[("/input/song.wav", "song.wav", "audio/wav")])?;
    let kept = p.wait_for(from, 60, "the song to be kept in browser storage", |l| {
        l.contains("song kept in browser storage")
    })?;
    p.check(kept.is_some(), "the song is kept in browser storage");

    p.reload()?;
    let from = p.mark();
    let restored = p.wait_for(from, 60, "the song to restore at page load", |l| {
        l.contains("Restored \"song\" from this browser")
    })?;
    p.check(restored.is_some(), "the song is restored at page load");
    p.idle(3.0)?;
    let before = audio_stats(&p.log, from);
    p.note(&format!(
        "before the click: {} audio stats lines",
        before.len()
    ));
    p.check(
        before.iter().all(|(_, head)| *head == 0.0),
        "nothing plays before the click",
    );

    let from = p.mark();
    p.click(o.play_x, "Play")?;
    // A busy machine plays slower than real time, so this waits for the
    // playhead rather than for a fixed time.
    let played = p.wait_for(from, 60, "the playhead to move", played_a_second)?;
    p.check(played.is_some(), "one click on Play starts playback");
    check_web_buffers(&mut p, from);
    p.screenshot("audio_resume")?;

    // Separated stems in the stored session (written as `store::save_stems`
    // writes them) come back with the song at the next page load.
    in_page(
        &mut p,
        "const root = await navigator.storage.getDirectory();
        const sessions = await root.getDirectoryHandle('sessions');
        const id = (await (await (await sessions.getFileHandle('current')).getFile()).text()).trim();
        const dir = await sessions.getDirectoryHandle(id);
        const metaFile = await dir.getFileHandle('meta');
        const meta = (await (await metaFile.getFile()).text()).trim();
        const rate = 44100, frames = 1000;
        const wav = (f) => {
          const b = new DataView(new ArrayBuffer(44 + frames * 4));
          const s = (o, t) => [...t].forEach((c, i) => b.setUint8(o + i, c.charCodeAt(0)));
          s(0, 'RIFF'); b.setUint32(4, 36 + frames * 4, true); s(8, 'WAVEfmt ');
          b.setUint32(16, 16, true); b.setUint16(20, 1, true); b.setUint16(22, 2, true);
          b.setUint32(24, rate, true); b.setUint32(28, rate * 4, true); b.setUint16(32, 4, true); b.setUint16(34, 16, true);
          s(36, 'data'); b.setUint32(40, frames * 4, true);
          for (let i = 0; i < frames * 2; i++) b.setInt16(44 + 2 * i, Math.round(8000 * Math.sin(i * f)), true);
          return b.buffer;
        };
        const stems = await dir.getDirectoryHandle('stems', { create: true });
        for (const [n, f] of [['guitar', 0.01], ['drums', 0.03]]) {
          const w = await (await stems.getFileHandle(`${n}.wav`, { create: true })).createWritable();
          await w.write(wav(f)); await w.close();
        }
        const w = await metaFile.createWritable();
        await w.write(meta + '\\nstem\\tguitar\\nstem\\tdrums\\n'); await w.close();",
        json!([]),
        30,
    )?;
    p.reload()?;
    let from = p.mark();
    let with_stems = p.wait_for(from, 60, "the song to restore with its stems", |l| {
        l.contains("Restored \"song\" and its separated stems from this browser")
    })?;
    p.check(
        with_stems.is_some(),
        "a stored song with stems comes back with them at page load",
    );
    p.finish()
}

/// A local server for the storage cases that need a misbehaving one:
/// `/slow` sends 1000 bytes over about 3 s; `/stall` sends 10 of 1000000
/// bytes and then nothing for 90 s.  Returns its base URL.
fn drip_server() -> Result<String> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let base = format!("http://{}", listener.local_addr()?);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let _ = drip(stream);
            });
        }
    });
    Ok(base)
}

fn drip(mut stream: TcpStream) -> Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request = String::new();
    reader.read_line(&mut request)?;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? <= 2 {
            break;
        }
    }
    let stall = request.contains("/stall");
    let length = if stall { 1_000_000 } else { 1000 };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: *\r\nContent-Type: application/octet-stream\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
    )?;
    if stall {
        stream.write_all(&[0; 10])?;
        stream.flush()?;
        std::thread::sleep(Duration::from_secs(90));
        return Ok(());
    }
    for _ in 0..10 {
        stream.write_all(&[0; 100])?;
        stream.flush()?;
        std::thread::sleep(Duration::from_millis(300));
    }
    Ok(())
}

/// Runs `script` (an async function body using the page's `e2e` helpers;
/// its result is returned) in the worker page.  Past the scenario's time
/// limit, an error that names the place of the call.
#[track_caller]
fn in_page(p: &mut Page, script: &str, args: Value, secs: u64) -> Result<Value> {
    let caller = std::panic::Location::caller();
    let wrapped = format!(
        "const done = arguments[arguments.length - 1];
        (async (...args) => {{ {script} }})(...arguments).then(
          (r) => done({{ ok: r }}),
          (e) => done({{ error: String(e && e.stack || e) }}));"
    );
    let what = format!("the page script of {}:{}", caller.file(), caller.line());
    let r = p.run_script(&wrapped, args, secs, &what)?;
    p.poll()?;
    if let Some(e) = r.get("error") {
        bail!("in the page: {}", e.as_str().unwrap_or_default());
    }
    Ok(r.get("ok").cloned().unwrap_or(Value::Null))
}

fn texts(replies: &Value) -> Vec<String> {
    replies
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            format!(
                "{}{}: {}",
                r["type"].as_str().unwrap_or(""),
                r["of"]
                    .as_str()
                    .map(|o| format!(" of {o}"))
                    .unwrap_or_default(),
                r["text"].as_str().unwrap_or("")
            )
        })
        .collect()
}

/// The worker's model storage seen from outside: the cases that need a
/// whole worker, two workers, or the app.
fn storage(o: &Opts) -> Result<()> {
    let drip = drip_server()?;
    let mut mounts = Vec::new();
    if let Some(w) = &o.weights {
        let dir = w.parent().context("model file without a folder")?;
        mounts.push(("/weights/".to_string(), dir.to_path_buf()));
    }
    let base = start_server(&o.dist, mounts, &["console.js"])?;
    let mut p = Page::open(o, base, &[], "__e2e/blank.html")?;
    let not_a_model = "the downloaded file is not a usable BS-RoFormer SW model";
    let slow = format!("{drip}/slow");

    p.note("case: messages are answered in the order sent (a removal waits for a download)");
    let r = in_page(
        &mut p,
        "await e2e.wipe(); return e2e.ask([{ type: 'download', model_url: args[0] }, { type: 'forget_model' }]);",
        json!([slow]),
        60,
    )?;
    let t = texts(&r["replies"]);
    p.note(&format!("replies: {t:?}"));
    p.check(
        t.len() == 2 && t[0].contains(not_a_model) && t[1].contains("model removed"),
        "the download is answered before the removal sent after it",
    );
    // One worker's own messages queue for their turn; they never wait for
    // the storage lock as if another tab held it.
    p.check(
        r["statuses"] == json!([]),
        "no wait for another tab is reported",
    );
    p.check(r["files"] == json!({}), "nothing is left in storage");

    p.note("case: a second download waits for the first");
    let r = in_page(
        &mut p,
        "await e2e.wipe(); const m = { type: 'download', model_url: args[0] }; return e2e.ask([m, m]);",
        json!([slow]),
        60,
    )?;
    let t = texts(&r["replies"]);
    let at: Vec<u64> = r["replies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x["at"].as_u64())
        .collect();
    p.note(&format!("replies: {t:?} at {at:?} ms"));
    p.check(
        t.len() == 2 && t.iter().all(|x| x.contains(not_a_model)),
        "both downloads finish cleanly (no shared partial file)",
    );
    p.check(
        at.len() == 2 && at[1] >= at[0] + 2_000,
        "the second download runs after the first (each takes about 3 s)",
    );
    p.check(
        r["statuses"] == json!([]),
        "no wait for another tab is reported",
    );

    p.note("case: another worker waits for the storage lock, and says so");
    let r = in_page(
        &mut p,
        "await e2e.wipe();
        const t0 = performance.now();
        const mine = e2e.ask([{ type: 'download', model_url: args[0] }]);
        await new Promise((r) => setTimeout(r, 1000));
        const other = e2e.ask([{ type: 'init' }]);
        const [m, x] = await Promise.all([mine, other]);
        const end = (a) => a.t0 + a.replies[0].at;
        return { mine: m.replies, other: x.replies, statuses: x.statuses, other_after: end(x) >= end(m) };",
        json!([slow]),
        60,
    )?;
    p.note(&format!("result: {r}"));
    let waited = r["statuses"].as_array().is_some_and(|s| {
        s.iter().any(|x| {
            x["text"]
                .as_str()
                .is_some_and(|t| t.starts_with("Waiting for another tab"))
        })
    });
    p.check(waited, "the second worker reports that it is waiting");
    let other_text = r["other"][0]["text"].as_str().unwrap_or_default();
    p.check(
        other_text == "no model cached in this browser" && r["other_after"] == json!(true),
        "the second worker answers once the first is done",
    );

    p.note("case: a stalled download gives up after 60 s and leaves nothing");
    let r = in_page(
        &mut p,
        "await e2e.wipe(); return e2e.ask([{ type: 'download', model_url: args[0] }]);",
        json!([format!("{drip}/stall")]),
        120,
    )?;
    let t = texts(&r["replies"]);
    p.note(&format!("replies: {t:?}"));
    p.check(
        t.len() == 1
            && t[0].contains("model download failed")
            && t[0].contains("no data from the server for 60 s"),
        "the stalled download times out",
    );
    p.check(r["files"] == json!({}), "nothing is left in storage");

    if let Some(w) = &o.weights {
        let name = w
            .file_name()
            .and_then(|n| n.to_str())
            .context("model file name")?;
        storage_with_model(&mut p, &format!("/weights/{name}"))?;
    } else {
        p.note("no --weights: skipping the cases that load a real model");
    }

    // `?model_url=`: the app's Download model button fetches that file.
    p.note("case: ?model_url= points Download model at another file");
    in_page(&mut p, "await e2e.wipe();", json!([]), 30)?;
    p.session
        .goto(&p.url("index.html?model_url=/__e2e/blank.html"))?;
    let from = p.mark();
    p.wait_for(from, 60, "the app to start", |l| l.contains("separator: "))?;
    p.click(o.download_x, "Download model")?;
    let got = p.wait_for(from, 60, "the refusal of a file that is not a model", |l| {
        l.contains(not_a_model)
    })?;
    p.check(
        got.is_some(),
        "the app downloads from ?model_url= and refuses a non-model",
    );
    p.finish()
}

/// Storage cases that load the real model (a GPU, and `--weights`).
fn storage_with_model(p: &mut Page, model: &str) -> Result<()> {
    let opts = json!({ "mm": "s64" });
    p.note("case: a download is committed, and the next start loads it");
    let r = in_page(
        p,
        "await e2e.wipe();
        const d = await e2e.ask([{ type: 'download', model_url: args[0], ...args[1] }]);
        const i = await e2e.ask([{ type: 'init', ...args[1] }]);
        return { download: d.replies, files: d.files, init: i.replies };",
        json!([model, opts]),
        1200,
    )?;
    p.note(&format!("result: {r}"));
    p.check(
        r["download"][0]["ok"] == json!(true) && r["download"][0]["stored"] == json!(true),
        "the download loads and is stored",
    );
    p.check(
        r["files"].as_object().is_some_and(|f| {
            f.contains_key("bs_roformer_sw.safetensors") && !f.contains_key("download.part")
        }),
        "only the committed model is left",
    );
    p.check(
        r["init"][0]["ok"] == json!(true),
        "a new worker loads the stored model",
    );

    p.note("case: a download over a stored model replaces it");
    let r = in_page(
        p,
        "return e2e.ask([{ type: 'download', model_url: args[0], ...args[1] }]);",
        json!([model, opts]),
        1200,
    )?;
    p.check(
        r["replies"][0]["ok"] == json!(true)
            && r["replies"][0]["stored"] == json!(true)
            && r["replies"][0]["text"].as_str().is_some_and(|t| {
                t.contains("saved in browser storage") && !t.contains("could not")
            })
            && r["files"]
                .as_object()
                .is_some_and(|f| f.len() <= 2 && !f.contains_key("download.part")),
        "the stored model is replaced, with no partial file left",
    );

    p.note("case: a failed load keeps the model loaded before it");
    let r = in_page(
        p,
        "await e2e.wipe();
        return e2e.ask([{ type: 'download', model_url: args[0], ...args[1] }, { type: 'model', bytes: new Uint8Array([1, 2, 3]) }]);",
        json!([model, opts]),
        1200,
    )?;
    p.note(&format!("replies: {:?}", texts(&r["replies"])));
    p.check(
        r["replies"][1]["ok"] == json!(false)
            && r["replies"][1]["loaded"] == json!(true)
            && r["replies"][1]["stored"] == json!(true),
        "the earlier model stays loaded and stored",
    );

    p.note("case: a download that is not safetensors at all keeps the model loaded");
    let r = in_page(
        p,
        "await e2e.wipe();
        return e2e.ask([{ type: 'download', model_url: args[0], ...args[1] }, { type: 'download', model_url: '/__e2e/blank.html', ...args[1] }]);",
        json!([model, opts]),
        1200,
    )?;
    p.note(&format!("replies: {:?}", texts(&r["replies"])));
    p.check(
        r["replies"][1]["ok"] == json!(false)
            && r["replies"][1]["loaded"] == json!(true)
            && r["replies"][1]["stored"] == json!(true),
        "the file is refused before the model loaded before it is freed",
    );

    p.note("case: a safetensors file that is not the model unloads the one before it");
    let r = in_page(
        p,
        "await e2e.wipe();
        const empty = new Uint8Array([2, 0, 0, 0, 0, 0, 0, 0, 123, 125]);
        return e2e.ask([{ type: 'download', model_url: args[0], ...args[1] }, { type: 'model', bytes: empty, ...args[1] }]);",
        json!([model, opts]),
        1200,
    )?;
    p.note(&format!("replies: {:?}", texts(&r["replies"])));
    p.check(
        r["replies"][1]["ok"] == json!(false)
            && r["replies"][1]["loaded"] == json!(false)
            && r["replies"][1]["stored"] == json!(true)
            && r["files"]
                .as_object()
                .is_some_and(|f| !f.contains_key("download.part")),
        "two models are never on the GPU at once, and the stored one is kept",
    );

    p.note("case: a picked file is committed, over a stored model");
    let r = in_page(
        p,
        "await e2e.plant('bs_roformer_sw.safetensors', [7]);
        const bytes = new Uint8Array(await (await fetch(args[0])).arrayBuffer());
        return e2e.ask([{ type: 'model', bytes, ...args[1] }]);",
        json!([model, opts]),
        1200,
    )?;
    p.check(
        r["replies"][0]["ok"] == json!(true)
            && r["replies"][0]["stored"] == json!(true)
            && r["replies"][0]["text"].as_str().is_some_and(|t| {
                t.contains("saved in browser storage") && !t.contains("could not")
            })
            && r["files"].as_object().is_some_and(|f| {
                !f.contains_key("download.part")
                    && f["bs_roformer_sw.safetensors"].as_u64() > Some(1)
            }),
        "the picked file loads and replaces the stored one",
    );
    Ok(())
}

/// What is wrong with a run whose query asks for `weights=f16`: the log
/// must have the worker's line of a passed f16 start-up check and no line
/// of weights kept f32, and with `memory` a `memory:` line that names f16
/// weight matrices, so a run that fell back to f32 does not pass as f16.
/// Empty for a query without `weights=f16`.
fn f16_problems(query: &str, log: &[String], memory: bool) -> Vec<&'static str> {
    if !query
        .trim_start_matches('?')
        .split('&')
        .any(|p| p == "weights=f16")
    {
        return Vec::new();
    }
    let mut out = Vec::new();
    if !log
        .iter()
        .any(|l| l.contains("f16 weights: the start-up check passed"))
    {
        out.push("no line `f16 weights: the start-up check passed`");
    }
    if log.iter().any(|l| l.contains("weights stay f32")) {
        out.push("a line says the weights stay f32");
    }
    let memory_names = |weights: &str| {
        log.iter()
            .any(|l| l.contains("memory: ") && l.contains(weights))
    };
    if memory && (!memory_names("(f16 weight matrices)") || memory_names("(f32 weights)")) {
        out.push("the memory line does not name f16 weight matrices");
    }
    out
}

/// The page URL's query for a GPU scenario.
fn query(o: &Opts, default: &str) -> String {
    o.query.clone().unwrap_or_else(|| default.to_string())
}

/// `?bench` compiles and runs every matmul kernel on every
/// model shape, with no WebGPU error.  No model needed.
fn bench(o: &Opts) -> Result<()> {
    let base = start_server(&o.dist, Vec::new(), &["console.js"])?;
    let q = query(o, "bench&bench_quick=1&mm=s64");
    let mut p = Page::open(o, base, &[WEBGPU_ARG], &format!("index.html?{q}"))?;
    // Any error ends the wait (no WebGPU adapter, say), not only the verdict.
    let verdict = p.wait_for(0, MODEL_RUN_SECS, "the end of the bench", |l| {
        l.contains("bench finished") || l.contains("WebGPU error") || is_page_error(l)
    })?;
    p.note(&format!("verdict: {verdict:?}"));
    p.check(
        verdict
            .as_deref()
            .is_some_and(|v| v.contains("bench finished")),
        "the bench finishes",
    );
    let gpu_errors = p.log.iter().filter(|l| l.contains("WebGPU error")).count();
    p.check(gpu_errors == 0, "no WebGPU errors");
    let f16 = f16_problems(&q, &p.log, false);
    p.check(
        f16.is_empty(),
        &format!("f16 weights, when asked for: {f16:?}"),
    );
    p.finish()
}

/// Mounts the model's folder at `/weights/`; returns the model's URL.
fn weights_mount(o: &Opts, mounts: &mut serve::Mounts) -> Result<String> {
    let w = o.weights()?;
    let dir = w.parent().context("model file without a folder")?;
    mounts.push(("/weights/".into(), dir.to_path_buf()));
    let name = w
        .file_name()
        .and_then(|n| n.to_str())
        .context("model file name")?;
    Ok(format!("/weights/{name}"))
}

/// Drops the model file on the app, which hands it to the worker.
fn drop_model(p: &mut Page, url: &str) -> Result<()> {
    let name = url
        .rsplit('/')
        .next()
        .unwrap_or("model.safetensors")
        .to_string();
    p.drop_files(&[(url, &name, "application/octet-stream")])
}

/// The query of `selftest`: with no `--query`, the default
/// (`selftest=stages&step_limit=600&mm=s64`).  A `--query` with no
/// `selftest` key gets `selftest=stages&` before it, so `--query
/// mm=v64k8` tests `v64k8`, and `--query selftest=stages` tests the
/// kernels that the GPU chooses.  A `--query` with no `step_limit` that
/// has a number gets `step_limit=600` too.
fn selftest_query(query: Option<&str>) -> String {
    let Some(query) = query else {
        return "selftest=stages&step_limit=600&mm=s64".to_string();
    };
    let query = query.trim_start_matches('?');
    let has = |key: &str| {
        query
            .split('&')
            .any(|pair| pair.split('=').next() == Some(key))
    };
    let step_limit = query.split('&').any(|pair| {
        pair.split_once('=')
            .is_some_and(|(key, value)| key == "step_limit" && value.parse::<f64>().is_ok())
    });
    match (has("selftest"), step_limit) {
        (true, true) => query.to_string(),
        (true, false) => format!("{query}&step_limit=600"),
        (false, true) => format!("selftest=stages&{query}"),
        (false, false) => format!("selftest=stages&{query}&step_limit=600"),
    }
}

/// The in-app GPU self-test's verdict, with the model
/// dropped on the page (the file picker cannot be driven over WebDriver).
fn selftest(o: &Opts) -> Result<()> {
    let mut mounts = vec![("/selftest/".to_string(), o.selftest_dir.clone())];
    if !o.selftest_dir.join("stages.safetensors").is_file() {
        bail!(
            "no reference files in {} (xtask roformer-selftest makes them; --selftest-dir)",
            o.selftest_dir.display()
        );
    }
    let model = weights_mount(o, &mut mounts)?;
    let base = start_server(&o.dist, mounts, &["console.js"])?;
    let q = selftest_query(o.query.as_deref());
    let mut p = Page::open(o, base, &[WEBGPU_ARG], &format!("index.html?{q}"))?;
    p.wait_for(0, 60, "the app to start", |l| l.contains("separator: "))?;
    drop_model(&mut p, &model)?;
    // A model that does not load never starts the self-test, so its
    // message ends the wait too.
    let verdict = p.wait_for(0, MODEL_RUN_SECS, "the verdict of the self-test", |l| {
        l.contains("selftest passed")
            || l.contains("selftest FAILED")
            || l.contains("could not be loaded")
            || l.contains("not a BS-RoFormer")
            || is_page_error(l)
    })?;
    p.note(&format!("verdict: {verdict:?}"));
    p.check(
        verdict
            .as_deref()
            .is_some_and(|v| v.contains("selftest passed")),
        "the GPU self-test passes",
    );
    let f16 = f16_problems(&q, &p.log, true);
    p.check(
        f16.is_empty(),
        &format!("f16 weights, when asked for: {f16:?}"),
    );
    p.finish()
}

/// The `separate` scenario's clip: its file, its media type and its rate.
/// Neither rate is the model's, so the page must convert the clip before
/// it separates (decision 0012).
struct Clip {
    file: &'static str,
    media_type: &'static str,
    rate: u32,
}

const WAV_CLIP: Clip = Clip {
    file: "clip.wav",
    media_type: "audio/wav",
    rate: 48_000,
};

const FLAC_CLIP: Clip = Clip {
    file: "clip.flac",
    media_type: "audio/flac",
    rate: 96_000,
};

/// A two-second clip of the synthetic mix, for `separate`, in the folder it
/// returns.
fn clip(out: &Path, clip: &Clip) -> Result<PathBuf> {
    let song = crate::synth::generate();
    let n = 2 * crate::synth::SAMPLE_RATE as usize;
    let dir = out.join("clip");
    std::fs::create_dir_all(&dir)?;
    let at_clip_rate =
        |x: &[f32]| engine::resample::to_rate(x.to_vec(), crate::synth::SAMPLE_RATE, clip.rate);
    let (left, right) = (
        at_clip_rate(&song.mix.left[..n])?,
        at_clip_rate(&song.mix.right[..n])?,
    );
    let bytes = if clip.file.ends_with(".flac") {
        flac_16(&left, &right, clip.rate)?
    } else {
        engine::wav::encode_pcm16(&left, &right, clip.rate)
    };
    std::fs::write(dir.join(clip.file), bytes)?;
    Ok(dir)
}

/// A 16-bit stereo FLAC, from `flacenc`.
fn flac_16(left: &[f32], right: &[f32], rate: u32) -> Result<Vec<u8>> {
    use flacenc::component::BitRepr;
    use flacenc::error::Verify;
    const BLOCK: usize = 4096;
    let q = |x: f32| (x * 32768.0).round().clamp(-32768.0, 32767.0) as i32;
    let samples: Vec<i32> = left
        .iter()
        .zip(right)
        .flat_map(|(l, r)| [q(*l), q(*r)])
        .collect();
    let source = flacenc::source::MemSource::from_samples(&samples, 2, 16, rate as usize);
    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|e| anyhow::anyhow!("FLAC config: {e:?}"))?;
    let mut stream = flacenc::encode_with_fixed_block_size(&config, source, BLOCK)
        .map_err(|e| anyhow::anyhow!("FLAC encoder: {e:?}"))?;
    // flacenc gives the short last block as the minimum, which RFC 9639
    // (8.2) excludes, and Symphonia then rejects every frame.
    stream
        .stream_info_mut()
        .set_block_sizes(BLOCK, BLOCK)
        .map_err(|e| anyhow::anyhow!("FLAC block sizes: {e:?}"))?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream
        .write(&mut sink)
        .map_err(|e| anyhow::anyhow!("FLAC file: {e:?}"))?;
    Ok(sink.into_inner())
}

/// The frames of the clip of `separate`, at 44.1 kHz: two seconds.
const CLIP_FRAMES: usize = 88_200;

/// Drop a clip (a 48 kHz WAV, or with `--flac` a 96 kHz FLAC), which opens
/// at 44.1 kHz, and the model, press Separate, and the six lanes appear;
/// screenshots along the way.  While the separation runs, the page names
/// the columns of each stem ([`stem_waves_before_the_end_check`]).
fn separate(o: &Opts) -> Result<()> {
    let c = if o.flac { FLAC_CLIP } else { WAV_CLIP };
    let mut mounts = vec![("/test/".to_string(), clip(&o.out, &c)?)];
    let model = weights_mount(o, &mut mounts)?;
    let base = start_server(&o.dist, mounts, &["console.js"])?;
    let q = query(o, "chunk=16384&overlap=1&mm=s64");
    let mut p = Page::open(o, base, &GPU_AUDIO_ARGS, &format!("index.html?{q}"))?;
    p.wait_for(0, 60, "the app to start", |l| l.contains("separator: "))?;
    p.screenshot("separate_empty")?;
    let from = p.mark();
    p.drop_files(&[(&format!("/test/{}", c.file), c.file, c.media_type)])?;
    // Two seconds at 44.1 kHz are 88,200 frames ([`CLIP_FRAMES`]).
    let opened = p.wait_for(from, 60, "the clip to open", |l| l.contains("song: opened"))?;
    p.note(&format!("opened: {opened:?}"));
    p.check(
        opened
            .as_deref()
            .is_some_and(|l| l.contains("at 44100 Hz") && l.contains("(88200 frames)")),
        &format!("the {} Hz clip opens at 44.1 kHz", c.rate),
    );
    let kept = p.wait_for(from, 60, "the clip to be kept in browser storage", |l| {
        l.contains("song kept in browser storage")
    })?;
    p.check(kept.is_some(), "the clip opens");
    p.screenshot("separate_song")?;
    let from = p.mark();
    drop_model(&mut p, &model)?;
    let loaded = p.wait_for(from, 1200, "the model to load", |l| {
        l.contains("separator: model loaded")
            || l.contains("could not be loaded")
            || l.contains("not a BS-RoFormer")
            || is_page_error(l)
    })?;
    p.note(&format!("model: {loaded:?}"));
    p.check(
        loaded
            .as_deref()
            .is_some_and(|l| l.contains("model loaded")),
        "the model loads",
    );
    p.idle(1.0)?;
    p.screenshot("separate_model")?;
    let from = p.mark();
    p.click(o.separate_x, "Separate 6 stems")?;
    let done = p.wait_for(from, MODEL_RUN_SECS, "the stems", |l| {
        (l.contains("separator: ") && l.contains(" stems in ")) || is_page_error(l)
    })?;
    p.note(&format!("separated: {done:?}"));
    p.check(
        done.as_deref()
            .is_some_and(|l| l.contains("separator: 6 stems in")),
        "six stems arrive",
    );
    p.check(
        p.log[from..]
            .iter()
            .any(|l| l.contains("separator: separating on the storage path")),
        "the stored clip separates on the storage path",
    );
    let (ok, what) = no_fallback_check(&p.log[from..]);
    p.check(ok, &what);
    let (ok, what) = no_mix_write_check(&p.log[from..]);
    p.check(ok, &what);
    let (ok, what) = stem_waves_before_the_end_check(&p.log[from..], CLIP_FRAMES);
    p.check(ok, &what);
    let (ok, what) = no_suspended_graphs_check(&p.log[from..]);
    p.check(ok, &what);
    p.idle(2.0)?;
    p.screenshot("separated")?;
    let errors: Vec<String> = p
        .errors()
        .into_iter()
        .filter(|l| !l.contains("favicon") && !l.contains("404"))
        .collect();
    p.check(
        errors.is_empty(),
        &format!("no page errors ({})", errors.len()),
    );
    p.finish()
}

/// Minutes of the songs that `memory-budget` separates.
const BUDGET_MINUTES: [u32; 2] = [1, 4];

/// The peak of each part of the tab's memory in one separation, in MB,
/// from the `memory: ...` lines that the worker and the page log.
#[derive(Debug, Clone, Copy, PartialEq)]
struct MemoryPeak {
    page_wasm: f64,
    worker_wasm: f64,
    decoder_wasm: f64,
    gpu_live: f64,
}

impl MemoryPeak {
    /// The sum of the parts' peaks, the write worker's
    /// [`WRITE_WORKER_WASM_MB`] and the encode worker's
    /// [`ENCODE_WORKER_WASM_MB`]: at least the peak of their sum, so a
    /// budget on it is safe.
    fn total(&self) -> f64 {
        let logged = self.page_wasm + self.worker_wasm + self.decoder_wasm + self.gpu_live;
        logged + WRITE_WORKER_WASM_MB + ENCODE_WORKER_WASM_MB
    }
}

/// The write worker's WebAssembly memory, in MB, which no log line gives
/// (M5.1 of `plans/completed/gpu-speed.md`).  Its module starts with 17 pages
/// of 64 KiB (1.11 MB, the memory section of `write-worker_bg.wasm` on
/// 2026-11-14).  It holds only each request's paths in Rust; the bytes
/// stay in JS.  So 2 pages more than its start bound it: 1.25 MB.
const WRITE_WORKER_WASM_MB: f64 = 1.25;

/// The WebAssembly memory of the encode worker with no encode, in MB.  The
/// page starts it when a song shows, and `memory-budget` runs no encode, so
/// no log line gives it.  Its module starts with 18 pages of 64 KiB, and
/// its first encode started from at most 21 (1,376,256 bytes) on
/// 2026-12-30.  So 21 pages: 1.38 MB.
const ENCODE_WORKER_WASM_MB: f64 = 1.38;

/// The largest value of each part in the `memory: ...` lines of `log`, or
/// `None` if a part never appears.
fn memory_peak(log: &[String]) -> Option<MemoryPeak> {
    let largest = |key: &str| {
        log.iter()
            .filter(|l| l.contains("memory: "))
            .filter_map(|l| number_after(l, key))
            .reduce(f64::max)
    };
    Some(MemoryPeak {
        page_wasm: largest("page wasm ")?,
        worker_wasm: largest("worker wasm ")?,
        decoder_wasm: largest("decoder wasm ")?,
        gpu_live: largest("GPU buffers live ")?,
    })
}

/// A song of `minutes` at 44.1 kHz: the synthetic mix, repeated, as a
/// 16-bit WAV in the folder it returns.
fn long_song(out: &Path, minutes: u32) -> Result<PathBuf> {
    let song = crate::synth::generate();
    let frames = minutes as usize * 60 * crate::synth::SAMPLE_RATE as usize;
    let repeat = |x: &[f32]| x.iter().copied().cycle().take(frames).collect::<Vec<f32>>();
    let dir = out.join(format!("song-{minutes}"));
    std::fs::create_dir_all(&dir)?;
    let bytes = engine::wav::encode_pcm16(
        &repeat(&song.mix.left),
        &repeat(&song.mix.right),
        crate::synth::SAMPLE_RATE,
    );
    std::fs::write(dir.join("song.wav"), bytes)?;
    Ok(dir)
}

/// The tolerance of M10 for memory that must not grow with the song, in
/// MB.  The checks that use it:
/// * the worker's growth after chunk 2 of a separation (M1 of the GPU
///   speed plan: [`flat_after_warm_up_check`]);
/// * the worker's growth during the separation of the 4-minute song
///   against the 1-minute song (M1: [`song_growth_check`]);
/// * the page's and the decode worker's growth during an open (D12 of M5:
///   [`open_growth_check`]);
/// * the page's memory after the restore of the 5-minute session against
///   the 1-minute session (M7: `old_session::old_session_checks`).
pub(super) const MAX_GROWTH_MB: f64 = 4.0;

/// The most that the page's WebAssembly memory grows from the start of a
/// separation to the stems shown ([`page_growth`]), in bytes, for a song
/// of each length.  It is 355 pages of 64 KiB.
///
/// The proof (step 10 of M5 of play-while-stemming-files, 2026-12-13,
/// Chrome 158 on the M2 Pro, f16 weights).  It is a proof of Chrome on
/// that Mac only: no other browser measured the growth.  The window holds
/// the open of the live song (M4).  There, the read-ahead buffer of one
/// f32 lane goes: 24 slots of 262,144 bytes, 6,291,456 bytes.  That of six
/// 16-bit stems and the f32 "original" comes: 24 slots of 1,048,576 bytes,
/// 25,165,824 bytes.  The page logs its exact bytes (`page_memory_line`
/// of `app/src/lib.rs`), and [`page_memory_line_bytes`] reads them.  So a
/// growth has no error of rounding.
///
/// The measured values.  Five whole runs gave 10 growths, 5 for each song.
/// The 1-minute song: 21,626,880, 21,364,736, 21,430,272, 21,364,736 and
/// 21,561,344 bytes.  The 4-minute song: 21,692,416, 21,626,880,
/// 21,430,272, 21,495,808 and 21,430,272 bytes.  One run of step 9 gave
/// 21,495,808 and 21,757,952 bytes.
///
/// The spread.  The 12 growths go from 21,364,736 to 21,757,952 bytes:
/// 393,216 bytes, 6 pages.  The cause is the layout of the allocator, which
/// changes from run to run.  The start went from 15,269,888 to 15,532,032
/// bytes, and the value with the stems shown from 36,831,232 to 37,027,840
/// bytes.  The taken noise is each pair of those values: a growth from
/// 21,299,200 to 21,757,952 bytes, 458,752 bytes apart.
///
/// The faults to catch.  The first is a second read-ahead buffer at the
/// open of the live song.  A buffer that is made later can go into free
/// heap, and then the page does not grow.  The smallest such fault is the
/// buffer of one f32 lane, 6,291,456 bytes, when it stays while the next
/// is made.  The second is a fixed growth of less than a buffer.  The
/// check of before M4 caught it: its bound of 4 MB was 1.51 MB above the
/// measured 2.49 MB.
///
/// The bound is the largest growth of the taken noise plus 23 pages:
/// 21,757,952 + 1,507,328 = 23,265,280 bytes.  So no growth of the taken
/// noise fails it.  It keeps the 1.51 MB of headroom of before M4.  It is
/// not midway to the first fault, as [`WORKER_HEADROOM_MB`] is, because of
/// the second fault.  A fixed growth of 1,507,329 bytes or more above the
/// largest growth fails it.  Above the smallest growth of the taken noise,
/// that is 1,966,081 bytes or more.  The smallest buffer that stays gives
/// at least 21,299,200 + 6,291,456 = 27,590,656 bytes, 4,325,376 above the
/// bound.
///
/// The free heap.  The new buffer goes into the free heap first.  The page
/// of before M4 (`4ef67de`) had 2,031,616 bytes more of free heap beside
/// the old buffer.  With that much more, the smallest buffer that stays
/// gives 25,559,040 bytes.  That is 2,293,760 above the bound, so it fails
/// then too.
///
/// A run of a faulty page (2026-12-13, Chrome 158 on the M2 Pro).  The
/// page kept the read-ahead buffer of the old reader at the open of a
/// growing song.  It ran two times against `e2e memory-budget`, with the
/// 1-minute song.  It grew from 15,532,032 to 43,253,760 bytes, by
/// 27,721,728, and from 15,335,424 to 43,319,296 bytes, by 27,983,872.
/// Each run failed this check, by 4,456,448 and by 4,718,592 bytes.
///
/// Step 9 of M5 had a bound of 25 MB, on lines of whole MB.  It had
/// 3.24 MB of headroom, and a fixed growth of about 1.6 to 3.2 MB passed
/// it (finding 1-4 of review round 1).  The bound in bytes closes that
/// band.
const PAGE_GROWTH_BYTES: i64 = 23_265_280;

/// The most that the page's growth of [`page_growth`] for the 4-minute
/// song is above that for the 1-minute song, in bytes
/// ([`page_song_growth_check`]).  It is 27 pages of 64 KiB.
///
/// The proof, from the runs of [`PAGE_GROWTH_BYTES`].  The five whole runs
/// gave these differences: 65,536, 262,144, 0, 131,072 and -131,072 bytes.
/// The run of step 9 gave 262,144 bytes.  The spread is 393,216 bytes.
/// The cause is the layout of the allocator, not the song: the
/// differences have both signs.  The taken noise is the spread of one
/// growth, 458,752 bytes in each direction.  The fault to catch is a
/// growth with the song.  The check of before M4 had 1.51 MB of headroom
/// for 3 minutes more of song, so it caught 0.5 MB a minute.
///
/// The bound is the largest measured difference plus 23 pages:
/// 262,144 + 1,507,328 = 1,769,472 bytes.  The taken noise does not fail
/// it: it is 1,310,720 bytes under the bound.  A growth of 0.59 MB a
/// minute fails it from a difference of 0.  With the taken noise, a
/// growth of 0.44 MB a minute can fail it.  A growth of 0.75 MB a minute
/// or more fails it: the bound plus the taken noise is 2,228,224 bytes,
/// 742,741 bytes a minute.  One mono 16-bit lane takes 5.3 MB a minute,
/// 15.9 MB for the 3 minutes: it fails.
///
/// Step 9 of M5 used [`MAX_GROWTH_MB`], 4 MB, on lines of whole MB.  A
/// growth of about 0.4 to 0.8 MB a minute passed it (finding 1-4 of
/// review round 1).  The bound in bytes closes that band, but for the
/// part that the layout of the allocator hides.
const PAGE_SONG_GROWTH_BYTES: i64 = 1_769_472;

/// Whether `line` ends the wait of `memory-budget` for a separation: its
/// stems are shown, or the page reports an error.
fn separation_shown(line: &str) -> bool {
    line.contains("with the stems shown") || is_page_error(line)
}

/// The check of the fixed bound on a growth of [`page_growth`]: at most
/// [`PAGE_GROWTH_BYTES`].  The worker has the checks of M1 of the GPU speed
/// plan.
fn page_growth_check(growth: Option<i64>) -> (bool, String) {
    (
        growth.is_some_and(|g| g <= PAGE_GROWTH_BYTES),
        format!(
            "the page grew by {growth:?} bytes from the separation's start to the stems shown, at most {PAGE_GROWTH_BYTES} bytes"
        ),
    )
}

/// The headroom of the worker's growth during a separation above the
/// peak of its working set (`roformer::separate::working_set`), in MB,
/// at the default chunk and overlap with f16 weights.  It is the
/// allocator's overhead, its fragmentation and the rounding to 64 KiB
/// pages, less the heap that is free at the separation's start.  So it
/// can be less than 0.
///
/// The proof (Step 7 of M6 and finding i1-2 of its intent review,
/// 2026-11-15, at the default chunk with f16 weights).  Step 7 gave 18
/// growths in Chrome 157 and Safari 27.2, each 55 MB.  The fix of i1-2
/// gave 12 more, each 55 MB.  M6's base gave 55 MB too, so the change
/// came before M6.  The peak is 80.16 MB, so each headroom is -25.16 MB,
/// with a spread of 0.  The worker logs whole MB, so a growth has an
/// error of up to 1 MB.  The taken noise stays 2.16 MB, M1's choice: that
/// error, plus the 1.16 MB margin of M1's first constant.  The smallest
/// rise of the peak from a lost cut in the GPU half is 9.44 MB (cut 3:
/// the whole normalised input, 89.60 MB against 80.16 MB).  The margin
/// above the measured headroom is midway between the taken noise and that
/// rise, so that the check is no nuisance (the maintainer, 2026-11-12):
/// -25.16 + (2.16 + 9.44) / 2 = -19.36, rounded to -19 MB.  So the budget
/// is 61.16 MB, 6.16 MB above the measured growth of 55 MB.  The taken
/// noise (55 + 2.16 MB) does not fail it.  A lost cut 3 (55 + 9.44 =
/// 64.44 MB) fails it, also less the taken noise (62.28 MB).
///
/// M1 (2026-11-12) measured 57 MB and set -17 MB by the same rule.
const WORKER_HEADROOM_MB: f64 = -19.0;

/// MEM-4's budget for the tab during a separation, in MB: page wasm,
/// worker wasm, decoder wasm, the write worker's wasm
/// ([`WRITE_WORKER_WASM_MB`]), the idle encode worker's wasm
/// ([`ENCODE_WORKER_WASM_MB`]) and GPU live bytes.  It is the 1,100 MB of
/// M10 of `plans/completed/stream-from-storage.md`, less an MP3 save's
/// frames (141 MB) and a save's page memory (16 MB), since
/// `memory-budget` runs no save.  The 1,100 MB leaves about 950 MB under
/// the iPhone's 2,048 MB for WebKit, the JS heap and WebGL, which no check
/// measures (TD-11).  It assumes f16 weights.
const TAB_BUDGET_MB: f64 = 943.0;

/// The text that the worker logs with f32 weights on the GPU.
const F32_WEIGHTS: &str = "f32 weights";

/// The chunk that a worker's line `chunk k/N: ...` reports done: k.
fn chunk_done(line: &str) -> Option<u32> {
    let rest = &line[line.find("chunk ")? + "chunk ".len()..];
    let (done, rest) = rest.split_once('/')?;
    let total = rest.split(':').next()?;
    if total.is_empty() || !total.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    done.parse().ok()
}

/// Check 1 of M1: flat after the warm-up.  The worker's WebAssembly
/// memory grows by at most [`MAX_GROWTH_MB`] from its line after chunk 2
/// to each later chunk's line and to the separation's end.  A missing
/// line of chunk 2 or of the end fails it.
fn flat_after_warm_up_check(log: &[String]) -> (bool, String) {
    let chunks: Vec<(u32, f64)> = log
        .iter()
        .filter_map(|l| Some((chunk_done(l)?, number_after(l, "worker wasm ")?)))
        .collect();
    let at_two = chunks.iter().find(|(k, _)| *k == 2).map(|(_, mb)| *mb);
    let end = log
        .iter()
        .find(|l| l.contains("at the separation's end"))
        .and_then(|l| number_after(l, "worker wasm "));
    let highest = chunks
        .iter()
        .filter(|(k, _)| *k > 2)
        .map(|(_, mb)| *mb)
        .chain(end)
        .reduce(f64::max);
    match (at_two, end, highest) {
        (Some(base), Some(_), Some(top)) => (
            top <= base + MAX_GROWTH_MB,
            format!(
                "the worker stays flat after the warm-up: {base:.0} MB after chunk 2, at most {top:.0} MB after it, at most {MAX_GROWTH_MB} MB more (margin {:.1} MB)",
                base + MAX_GROWTH_MB - top
            ),
        ),
        _ => (
            false,
            format!(
                "the worker stays flat after the warm-up: no line of chunk 2 ({at_two:?}) or of the separation's end ({end:?})"
            ),
        ),
    }
}

/// Check 2 of M1: no growth with the song.  The 4-minute song's worker
/// growth during the separation is at most [`MAX_GROWTH_MB`] above the
/// 1-minute song's.
fn song_growth_check(short: Option<f64>, long: Option<f64>) -> (bool, String) {
    let text = format!(
        "the worker grows by {long:?} MB during the separation of the long song, and by {short:?} MB for the short one: at most {MAX_GROWTH_MB} MB more"
    );
    match (short, long) {
        (Some(s), Some(l)) => (
            l <= s + MAX_GROWTH_MB,
            format!("{text} (margin {:.1} MB)", s + MAX_GROWTH_MB - l),
        ),
        _ => (false, text),
    }
}

/// The budget of check 3, in MB: the peak of the working set at the
/// default chunk and overlap, plus [`WORKER_HEADROOM_MB`].
fn working_set_budget_mb() -> f64 {
    roformer::separate::working_set(roformer::CHUNK, roformer::OVERLAP)
        .peak()
        .bytes() as f64
        / 1e6
        + WORKER_HEADROOM_MB
}

/// Whether the page query `query` sets the chunk or the overlap.
fn sets_the_chunk(query: &str) -> bool {
    query
        .split('&')
        .map(|kv| kv.split('=').next().unwrap_or(""))
        .any(|key| key == "chunk" || key == "overlap")
}

/// Check 3 of M1: a working-set budget.  The worker's growth during a
/// separation is at most [`working_set_budget_mb`].  It gives `None`, not
/// checked, for a query that sets the chunk or the overlap, or a log with
/// f32 weights: the headroom is measured only at the default chunk with
/// f16 weights.  Its text names the peak's phase, moment and parts, so a
/// failure names the buffers to look at.
fn working_set_check(growth: Option<f64>, query: &str, log: &[String]) -> (Option<bool>, String) {
    let set = roformer::separate::working_set(roformer::CHUNK, roformer::OVERLAP);
    let peak = set.peak();
    let parts: Vec<String> = peak
        .largest()
        .parts
        .iter()
        .map(|p| format!("{} {:.2}", p.name, p.bytes as f64 / 1e6))
        .collect();
    let budget = working_set_budget_mb();
    let text = format!(
        "the worker grew by {growth:?} MB during the separation, at most {budget:.2} MB: the working set's peak {:.2} MB (the {} phase, at {}: {}) plus a headroom of {WORKER_HEADROOM_MB} MB",
        peak.bytes() as f64 / 1e6,
        peak.name,
        peak.largest().at,
        parts.join(", ")
    );
    if sets_the_chunk(query) {
        return (
            None,
            format!(
                "{text}: not checked, since the query {query:?} sets the chunk or the overlap, and the headroom is measured at the default chunk"
            ),
        );
    }
    if log.iter().any(|l| l.contains(F32_WEIGHTS)) {
        return (
            None,
            format!(
                "{text}: not checked, since the worker has f32 weights, and the headroom is measured with f16 weights"
            ),
        );
    }
    match growth {
        Some(g) => (
            Some(g <= budget),
            format!("{text} (margin {:.2} MB)", budget - g),
        ),
        None => (Some(false), text),
    }
}

/// Check 4 of M1: a tab total for the iPhone (MEM-4).  The sum of the
/// four peaks and the memory of the write worker and of the idle encode
/// worker ([`MemoryPeak::total`]) is at most [`TAB_BUDGET_MB`].  It
/// gives `None`, not checked, for a log with f32 weights, since the
/// budget assumes f16 weights (TD-63).
fn tab_total_check(peak: Option<MemoryPeak>, log: &[String]) -> (Option<bool>, String) {
    if log.iter().any(|l| l.contains(F32_WEIGHTS)) {
        return (
            None,
            format!(
                "the tab total {:?} MB: not checked, since the budget assumes f16 weights (TD-63)",
                peak.map(|p| p.total())
            ),
        );
    }
    match peak {
        Some(p) => (
            Some(p.total() <= TAB_BUDGET_MB),
            format!(
                "the tab total is {:.0} MB (page wasm {:.0}, worker wasm {:.0}, decoder wasm {:.0}, write worker wasm {WRITE_WORKER_WASM_MB}, encode worker wasm {ENCODE_WORKER_WASM_MB}, GPU live {:.0}), at most {TAB_BUDGET_MB} MB (margin {:.0} MB)",
                p.total(),
                p.page_wasm,
                p.worker_wasm,
                p.decoder_wasm,
                p.gpu_live,
                TAB_BUDGET_MB - p.total()
            ),
        ),
        None => (
            Some(false),
            "the tab total: a part of the memory lines is missing".into(),
        ),
    }
}

/// How much the worker's WebAssembly memory grew from the start of a
/// separation to its end, from the worker's log lines.
fn worker_growth(log: &[String]) -> Option<f64> {
    let at = |when: &str| {
        log.iter()
            .find(|l| l.contains(&format!("at the separation's {when}")))
            .and_then(|l| number_after(l, "worker wasm "))
    };
    Some(at("end")? - at("start")?)
}

/// How much the page's WebAssembly memory grew from the start of an open
/// to the end of its decode (D12 of M5), from the page's log lines.
fn open_page_growth(log: &[String]) -> Option<f64> {
    let at = |when: &str| {
        log.iter()
            .find(|l| l.contains(when))
            .and_then(|l| number_after(l, "page wasm "))
    };
    Some(at("as the decode ends")? - at("as the open starts")?)
}

/// How much the decode worker's WebAssembly memory grew from the start of
/// a decode to its end (D12 of M5).
fn decoder_growth(log: &[String]) -> Option<f64> {
    let at = |when: &str| {
        log.iter()
            .find(|l| l.contains(&format!("at the {when} of the decode request")))
            .and_then(|l| number_after(l, "decoder wasm "))
    };
    Some(at("end")? - at("start")?)
}

/// The check of M5 on the growth of `part` (the page or the decode worker)
/// during an open.
fn open_growth_check(part: &str, growth: Option<f64>) -> (bool, String) {
    (
        growth.is_some_and(|g| g <= MAX_GROWTH_MB),
        format!(
            "the {part} grew by {growth:?} MB from the open's start to the decode's end, at most {MAX_GROWTH_MB} MB"
        ),
    )
}

/// The check of M5 that the decode worker decoded the song of an open, and
/// the page did not (D9, finding 3-12): no line of `log` says that the page
/// decodes on its main thread.
fn open_on_the_worker_check(log: &[String]) -> (bool, String) {
    (
        !log.iter()
            .any(|l| l.contains("decoder: decoding on the page")),
        "the decode worker decoded the song: no \"decoder: decoding on the page\" line".into(),
    )
}

/// The page's line before it writes a mix: a song of one source has its
/// mix from the decode (D1 of M5), so Separate writes no second mix.
const MIX_WRITE_LINE: &str = "before the mix is written";

/// The check that Separate wrote no mix: no [`MIX_WRITE_LINE`] in `log`.
fn no_mix_write_check(log: &[String]) -> (bool, String) {
    let found: Vec<&String> = log.iter().filter(|l| l.contains(MIX_WRITE_LINE)).collect();
    (
        found.is_empty(),
        format!("Separate writes no second mix (lines {MIX_WRITE_LINE:?}: {found:?})"),
    )
}

/// The page's line at the end of a separation, at `done`.
const SEPARATION_END_LINE: &str = "as the separation ends";

/// The start of the separator's line of the stem lanes of a normal
/// separation (M5 of graphs-while-live).
const STEM_LANES_LINE: &str = "separator: the stem lanes at ";

/// The check that the page names the columns of each stem before `done`,
/// for a song of `frames` frames.  The first [`STEM_LANES_LINE`] of `log`
/// comes before the [`SEPARATION_END_LINE`], and is the waveforms of its
/// stored frames ([`capture::stem_waves_ok`]).  Its stored frames are
/// fewer than `frames`: a first line of the whole song shows no waveform
/// while the separation runs.
fn stem_waves_before_the_end_check(log: &[String], frames: usize) -> (bool, String) {
    let what = "the page names the columns of each stem before done";
    let Some(end) = log.iter().position(|l| l.contains(SEPARATION_END_LINE)) else {
        return (false, format!("{what} (no end of the separation)"));
    };
    match log.iter().position(|l| l.contains(STEM_LANES_LINE)) {
        None => (false, format!("{what} (no line of the stem lanes)")),
        Some(at) if at > end => (false, format!("{what} (after the end: {})", log[at])),
        Some(at) => match capture::stem_waves_ok(&log[at]) {
            Err(why) => (false, format!("{what} ({why})")),
            Ok(()) => {
                let stored = number_after(&log[at], STEM_LANES_LINE);
                let early = stored.is_some_and(|stored| stored < frames as f64);
                let note = if early {
                    ""
                } else {
                    "not before the song's last frames: "
                };
                (early, format!("{what} ({note}{})", log[at]))
            }
        },
    }
}

/// The start of the page's line of a job whose stem lanes became suspended
/// (`app::listen::suspended_line`).  It has no prefix, so it finds the line
/// of the separator and the line of a growing song.  The test
/// `the_suspended_graphs_line_is_the_text_of_the_app` ties it to the text
/// of the app.
const SUSPENDED_GRAPHS_LINE: &str = "the stem graphs are suspended";

/// The check that the peaks of the real worker fit the page's rule: no
/// line of [`SUSPENDED_GRAPHS_LINE`] in `log`.  The page logs that line
/// when the lanes of a job get peaks that they cannot use.
fn no_suspended_graphs_check(log: &[String]) -> (bool, String) {
    let found: Vec<&String> = log
        .iter()
        .filter(|l| l.contains(SUSPENDED_GRAPHS_LINE))
        .collect();
    (
        found.is_empty(),
        format!("no stem graph is suspended (lines: {found:?})"),
    )
}

/// The page's lines that show a fallback to the memory path.
const FALLBACK_LINES: [&str; 2] = [
    "separator: separating on the memory path",
    "separator: browser storage failed",
];

/// The check that a separation stayed on the storage path: no line of
/// [`FALLBACK_LINES`] in `log`.
fn no_fallback_check(log: &[String]) -> (bool, String) {
    let found: Vec<&String> = log
        .iter()
        .filter(|l| FALLBACK_LINES.iter().any(|f| l.contains(f)))
        .collect();
    (
        found.is_empty(),
        format!("the separation stays on the storage path (fallback lines: {found:?})"),
    )
}

/// The exact bytes of the page's WebAssembly memory in a memory line of
/// the page (`page_memory_line` of `app/src/lib.rs`): the value in brackets
/// after the MB.  It gives `None` for each other line, and for a line of
/// the form of before step 10 of M5, which has no bytes.  The MB and the
/// bytes are digits only, and the bytes are a `u32`, as the app writes
/// them.
fn page_memory_line_bytes(line: &str) -> Option<i64> {
    let key = "page wasm ";
    let (mb, rest) = line[line.find(key)? + key.len()..].split_once(" MB (")?;
    let (bytes, _) = rest.split_once(" bytes)")?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(mb) || !digits(bytes) {
        return None;
    }
    bytes.parse::<u32>().ok().map(i64::from)
}

/// How much the page's WebAssembly memory grew from the start of a
/// separation to the stems shown, in bytes, from the page's log lines.
/// The start is the line before the page writes the mix (step 3 of M4),
/// if it wrote one.  The window holds the open of the live song, with its
/// read-ahead buffer of seven lanes after one, and the end on the same
/// player.
fn page_growth(log: &[String]) -> Option<i64> {
    let at = |when: &str| {
        log.iter()
            .find(|l| l.contains(when))
            .and_then(|l| page_memory_line_bytes(l))
    };
    let start = at("before the mix is written").or_else(|| at("as the separation starts"))?;
    Some(at("with the stems shown")? - start)
}

/// The check that the page does not grow with the song, on the growths
/// of [`page_growth`]: the long song's is at most
/// [`PAGE_SONG_GROWTH_BYTES`] above the short song's.  Each holds the same
/// read-ahead buffer, whatever the song's length.
fn page_song_growth_check(short: Option<i64>, long: Option<i64>) -> (bool, String) {
    (
        short
            .zip(long)
            .is_some_and(|(s, l)| l <= s + PAGE_SONG_GROWTH_BYTES),
        format!(
            "the page grows by {long:?} bytes from the separation's start to the stems shown for the long song, and by {short:?} bytes for the short one: at most {PAGE_SONG_GROWTH_BYTES} bytes more"
        ),
    )
}

/// Separates songs of 1 and 4 minutes, each in a new browser, so that each
/// starts with empty WebAssembly memory.  Prints the peak of page wasm,
/// worker wasm, decoder wasm and GPU live bytes for each, and their
/// difference.  It also prints how much the worker grew during each
/// separation, and the page from the start of each to the stems shown.  It
/// runs at the default chunk, the chunk that users run.  It fails if the
/// song does not open, the model does not load, the song does not
/// separate, or the memory lines are missing.  The growth, memory and path
/// checks fail it too:
/// * if the page grows by more than [`PAGE_GROWTH_BYTES`] from the start of
///   a separation to the stems shown ([`page_growth_check`]);
/// * if the worker grows by more than [`MAX_GROWTH_MB`] after chunk 2
///   ([`flat_after_warm_up_check`]);
/// * if the worker grows by more than [`MAX_GROWTH_MB`] more for the
///   4-minute song than for the 1-minute song ([`song_growth_check`]);
/// * if the worker grows by more than the working set's peak plus the
///   headroom ([`working_set_check`]), at the default chunk with f16
///   weights;
/// * if the sum of the four peaks and the write worker's memory is over
///   [`TAB_BUDGET_MB`]
///   ([`tab_total_check`]), with f16 weights;
/// * if the page or the decode worker grows by more than [`MAX_GROWTH_MB`]
///   during the open ([`open_growth_check`]);
/// * if the page decodes the song on the main thread
///   ([`open_on_the_worker_check`]);
/// * if Separate writes a second mix ([`no_mix_write_check`]);
/// * if the page's growth in that window is more than
///   [`PAGE_SONG_GROWTH_BYTES`] more for the 4-minute song than for the
///   1-minute song
///   ([`page_song_growth_check`]);
/// * if a separation falls back to the memory path ([`no_fallback_check`]).
fn memory_budget(o: &Opts) -> Result<()> {
    let mut mounts = Vec::new();
    for minutes in BUDGET_MINUTES {
        mounts.push((format!("/test/{minutes}/"), long_song(&o.out, minutes)?));
    }
    let model = weights_mount(o, &mut mounts)?;
    let base = start_server(&o.dist, mounts, &["console.js"])?;
    // Users run the defaults, so the scenario does too.
    let q = query(o, "");
    let mut peaks = Vec::new();
    let mut page_growths = Vec::new();
    let mut worker_growths = Vec::new();
    for minutes in BUDGET_MINUTES {
        let mut p = Page::open(o, base.clone(), &GPU_AUDIO_ARGS, &format!("index.html?{q}"))?;
        p.scenario = format!("memory-budget-{minutes}");
        p.wait_for(0, 60, "the app to start", |l| l.contains("separator: "))?;
        let from = open_song(
            &mut p,
            &format!("/test/{minutes}/song.wav"),
            &format!("the {minutes}-minute song opens"),
        )?;
        let (ok, what) = open_on_the_worker_check(&p.log[from..]);
        p.check(ok, &what);
        // D12 of M5: neither the page nor the decode worker grows with the
        // song while it opens.
        for (part, growth) in [
            ("page", open_page_growth(&p.log[from..])),
            ("decode worker", decoder_growth(&p.log[from..])),
        ] {
            let (ok, what) = open_growth_check(part, growth);
            p.check(ok, &what);
            if let Some(g) = growth {
                p.note(&format!(
                    "memory-budget: the {minutes}-minute song: {part} wasm grew by {g:.0} MB during the open"
                ));
            }
        }
        let from = load_and_separate(
            &mut p,
            o,
            &model,
            &format!("the {minutes}-minute song separates"),
        )?;
        let (ok, what) = no_fallback_check(&p.log[from..]);
        p.check(ok, &what);
        let (ok, what) = no_mix_write_check(&p.log[from..]);
        p.check(ok, &what);
        // Step 9 of M5 of play-while-stemming-files: the live song opens
        // during the separation, so one window holds its read-ahead buffer.
        let growth = page_growth(&p.log[from..]);
        let (ok, what) = page_growth_check(growth);
        p.check(ok, &what);
        if let Some(g) = growth {
            p.note(&format!(
                "memory-budget: the {minutes}-minute song: page wasm grew by {g} bytes from the separation's start to the stems shown"
            ));
        }
        page_growths.push(growth);
        // M1 of `plans/completed/gpu-speed.md`: the worker grows by one
        // chunk's working set, then stays flat.
        let growth = worker_growth(&p.log[from..]);
        if let Some(g) = growth {
            p.note(&format!(
                "memory-budget: the {minutes}-minute song: worker wasm grew by {g:.0} MB during the separation"
            ));
        }
        worker_growths.push(growth);
        let (ok, what) = flat_after_warm_up_check(&p.log[from..]);
        p.check(ok, &what);
        let (ok, what) = working_set_check(growth, &q, &p.log);
        match ok {
            Some(ok) => p.check(ok, &what),
            None => p.note(&what),
        }
        let peak = memory_peak(&p.log);
        p.check(peak.is_some(), "the memory lines");
        if let Some(peak) = peak {
            p.note(&format!(
                "memory-budget: the {minutes}-minute song: page wasm {:.0} MB, worker wasm {:.0} MB, decoder wasm {:.0} MB, GPU live {:.0} MB, peak {:.0} MB",
                peak.page_wasm,
                peak.worker_wasm,
                peak.decoder_wasm,
                peak.gpu_live,
                peak.total()
            ));
            peaks.push((minutes, peak));
        }
        let (ok, what) = tab_total_check(peak, &p.log);
        match ok {
            Some(ok) => p.check(ok, &what),
            None => p.note(&what),
        }
        p.finish()?;
    }
    if let [(short, a), (long, b)] = peaks[..] {
        println!(
            "memory-budget: the {long}-minute peak is {:.0} MB above the {short}-minute peak",
            b.total() - a.total()
        );
    }
    // M7: the stems show with no read-back, so the page does not grow with
    // the song.  M1 of the GPU speed plan: nor does the worker.
    let checks = [
        page_song_growth_check(
            page_growths.first().copied().flatten(),
            page_growths.last().copied().flatten(),
        ),
        song_growth_check(
            worker_growths.first().copied().flatten(),
            worker_growths.last().copied().flatten(),
        ),
    ];
    for (ok, what) in &checks {
        println!(
            "memory-budget: {} {what}",
            if *ok { "ok:" } else { "FAIL:" }
        );
    }
    verdict(&checks)
}

/// Drops the WAV at `url` on the page, waits until the song is kept in
/// browser storage, and checks `what` on it.  Returns the log's mark
/// before the drop.
fn open_song(p: &mut Page, url: &str, what: &str) -> Result<usize> {
    let from = p.mark();
    p.drop_files(&[(url, "song.wav", "audio/wav")])?;
    let kept = p.wait_for(from, 300, "the song to be kept in browser storage", |l| {
        l.contains("song kept in browser storage")
    })?;
    p.check(kept.is_some(), what);
    Ok(from)
}

/// Drops the model at `model`, waits until it loads, clicks Separate and
/// waits until the stems are shown; checks the load, and `what` on the
/// stems.  Returns the log's mark before the click.
fn load_and_separate(p: &mut Page, o: &Opts, model: &str, what: &str) -> Result<usize> {
    let from = p.mark();
    drop_model(p, model)?;
    let loaded = p.wait_for(from, 1200, "the model to load", |l| {
        holds_or_error(l, "separator: model loaded")
    })?;
    p.check(
        loaded
            .as_deref()
            .is_some_and(|l| l.contains("model loaded")),
        "the model loads",
    );
    let separated_from = p.mark();
    p.click(o.separate_x, "Separate 6 stems")?;
    let shown = p.wait_for(
        separated_from,
        MODEL_RUN_SECS,
        "the stems to show",
        separation_shown,
    )?;
    p.check(
        shown
            .as_deref()
            .is_some_and(|l| l.contains("with the stems shown")),
        what,
    );
    Ok(separated_from)
}

/// `e2e perf`: separates the 1-minute song of `memory-budget` at the
/// default chunk, `--runs` times, each in a new browser profile.  Each
/// run writes `<out>/perf-<browser>-<n>.json` and is gated against the
/// baseline of its key (`perf.rs`).  With `--base-dist`, it runs the
/// same-session comparison instead ([`perf_compare`]).
fn perf(o: &Opts) -> Result<()> {
    if let Some(refusal) = perf::query_refusal(
        o.base_dist.is_some(),
        o.query.as_deref(),
        o.head_query.as_deref(),
    ) {
        bail!("perf: {refusal}");
    }
    if let Some(base_dist) = &o.base_dist {
        return perf_compare(o, base_dist);
    }
    if let Some(refusal) = perf::runs_refusal(
        o.runs,
        o.update_baselines,
        o.query.as_deref().unwrap_or_default(),
    ) {
        bail!("perf: {refusal}");
    }
    let path = perf::baselines_path();
    let baselines =
        perf::read_baselines(&std::fs::read_to_string(&path)?).map_err(anyhow::Error::msg)?;
    if let Some(refusal) = perf::file_refusal(&baselines, &path) {
        bail!("perf: {refusal}");
    }
    let site = PerfSite::start(o, &o.dist)?;
    let browser = perf::browser_name(o.browser);
    let chip = perf::command_text("sysctl", &["-n", "machdep.cpu.brand_string"]);
    let mut results = Vec::new();
    for n in 1..=o.runs {
        let name = format!("perf-{browser}-{n}");
        let (mut p, result) = perf_run(o, &site, &query(o, ""), &name)?;
        if let Some(result) = result {
            let key = perf::key_of(&result, &chip);
            let never = perf::never_a_pass(&result, o);
            let baseline = perf::entry_of(&baselines, &key);
            match perf::outcome(
                &result,
                &key,
                never.as_deref(),
                baseline,
                o.gate,
                o.update_baselines,
            ) {
                perf::Outcome::Note(text) => p.note(&format!("perf: {text}")),
                perf::Outcome::Fail(text) => p.check(false, &format!("run {n}: {text}")),
            }
            results.push(result);
        }
        p.finish()?;
    }
    if o.update_baselines {
        let date = perf::command_text("date", &["+%Y-%m-%d"]);
        let commit = perf::command_text("git", &["rev-parse", "--short", "HEAD"]);
        let raise = o.raise.as_deref().unwrap_or_default();
        let entry =
            perf::new_entry(&results, &chip, &date, &commit, raise).map_err(anyhow::Error::msg)?;
        let old = perf::entry_of(&baselines, &entry.key);
        if let Some(refusal) = perf::update_refusal(old, &entry, raise) {
            bail!("perf: the update is refused: {refusal}");
        }
        println!("perf: {}", perf::update_line(old, &entry));
        std::fs::write(
            &path,
            perf::write_baselines(&perf::with_entry(baselines, entry)),
        )?;
        println!("perf: wrote {}", path.display());
    }
    Ok(())
}

/// The server of one page of `e2e perf`, with the song and the model.
struct PerfSite {
    base: String,
    model: String,
}

impl PerfSite {
    /// Serves the page in `dist`, the 1-minute song and the model.
    fn start(o: &Opts, dist: &Path) -> Result<Self> {
        let mut mounts = vec![("/test/1/".to_string(), long_song(&o.out, 1)?)];
        let model = weights_mount(o, &mut mounts)?;
        let base = start_server(dist, mounts, &["console.js"])?;
        Ok(Self { base, model })
    }
}

/// One run of `e2e perf` on the page of `site` with the query `q`, as
/// `name`: it writes
/// `<out>/<name>.json` and prints its line.  It gives the
/// page, which the caller finishes, and the result, or `None` when the
/// log gives none (a failed check of the page).
fn perf_run(
    o: &Opts,
    site: &PerfSite,
    q: &str,
    name: &str,
) -> Result<(Page, Option<perf::PerfResult>)> {
    let browser = perf::browser_name(o.browser);
    let (frames, bands) = perf::perf_axes();
    let mut p = Page::open(
        o,
        site.base.clone(),
        &GPU_AUDIO_ARGS,
        &format!("index.html?{q}"),
    )?;
    p.scenario = name.to_string();
    p.wait_for(0, 60, "the app to start", |l| l.contains("separator: "))?;
    open_song(&mut p, "/test/1/song.wav", "the 1-minute song opens")?;
    load_and_separate(&mut p, o, &site.model, "the 1-minute song separates")?;
    let version = p.session.version.clone();
    let result = match perf::perf_result(&p.log, browser, &version, frames, bands) {
        Err(e) => {
            p.check(false, &format!("the result of run {name}: {e}"));
            None
        }
        Ok(result) => {
            let file = o.out.join(format!("{name}.json"));
            std::fs::write(&file, serde_json::to_string_pretty(&result)?)?;
            p.note(&format!(
                "perf: {browser} {version}, run {name}: chunk lower quartile {:.2} s, chunk median {:.2} s, whole {:.1} s, {:.2} TFLOP/s, kernels {}, {} weights, adapter {} (fallback adapter {}); {}",
                result.chunk_lower_quartile,
                result.chunk_median,
                result.whole_secs,
                result.tflops,
                result.kernels,
                result.weights,
                result.adapter,
                result.fallback,
                file.display()
            ));
            if let Some(g) = &result.groups {
                p.note(&format!(
                    "perf: GPU time by group: time-axis attention {:.3} s, frequency-axis attention {:.3} s, linear products {:.3} s, other {:.3} s, total {:.3} s",
                    g.time_attention, g.freq_attention, g.linear, g.other, g.total
                ));
            }
            Some(result)
        }
    };
    Ok((p, result))
}

/// The sites of a same-session comparison: one for the base page in
/// `--base-dist`, one for the head page in `--dist`, each with the query
/// of its side ([`perf::side_query`]).
struct CompareSites<T> {
    base: T,
    head: T,
    base_query: String,
    head_query: String,
}

impl<T> CompareSites<T> {
    /// Starts the site of each side of `o` with `start`: the base with
    /// `--base-dist`, then the head with `--dist`.
    fn start(o: &Opts, mut start: impl FnMut(&Path) -> Result<T>) -> Result<Self> {
        let base_dist = o.base_dist.as_deref().context("no --base-dist")?;
        let base = start(base_dist)?;
        let head = start(&o.dist)?;
        let side_query = |side| perf::side_query(o.query.as_deref(), o.head_query.as_deref(), side);
        Ok(Self {
            base,
            head,
            base_query: side_query(perf::Side::Base),
            head_query: side_query(perf::Side::Head),
        })
    }

    /// The site of `side`.
    fn of(&self, side: perf::Side) -> &T {
        match side {
            perf::Side::Base => &self.base,
            perf::Side::Head => &self.head,
        }
    }

    /// The page queries of the base and the head, in that order, as
    /// `perf::run_comparison` takes them.
    fn queries(&self) -> [&str; 2] {
        [&self.base_query, &self.head_query]
    }

    /// The page query of `side`.
    fn query(&self, side: perf::Side) -> &str {
        match side {
            perf::Side::Base => &self.base_query,
            perf::Side::Head => &self.head_query,
        }
    }
}

/// `e2e perf --base-dist <dir>`: the same-session comparison of the base
/// page in `<dir>` and the head page in `--dist`.  [`perf::run_comparison`]
/// holds the schedule and the verdict; this gives it the runs of each
/// side's page and prints its lines.
fn perf_compare(o: &Opts, base_dist: &Path) -> Result<()> {
    if let Some(refusal) = perf::compare_refusal(o.runs, o.gate, o.update_baselines, o.swiftshader)
    {
        bail!("perf: {refusal}");
    }
    if !base_dist.join("index.html").is_file() {
        bail!("perf: {} has no index.html", base_dist.display());
    }
    let sites = CompareSites::start(o, |dist| PerfSite::start(o, dist))?;
    let browser = perf::browser_name(o.browser);
    for side in [perf::Side::Base, perf::Side::Head] {
        println!("perf: the {} query: \"{}\"", side.name(), sites.query(side));
    }
    perf::run_comparison(
        browser,
        o.runs,
        sites.queries(),
        |side, _n, name| {
            let (p, result) = perf_run(o, sites.of(side), sites.query(side), name)
                .map_err(|e| format!("run {name}: {e:#}"))?;
            p.finish().map_err(|e| format!("run {name}: {e:#}"))?;
            result.ok_or_else(|| format!("run {name} gave no result"))
        },
        |line| println!("{line}"),
    )
    .map_err(|e| anyhow::anyhow!("perf: {e}"))?;
    Ok(())
}

/// The verdict of `memory-budget` on its checks across the songs: an
/// error that names each failed check, or Ok when each passes.
fn verdict(checks: &[(bool, String)]) -> Result<()> {
    let failed: Vec<&str> = checks
        .iter()
        .filter(|(ok, _)| !*ok)
        .map(|(_, what)| what.as_str())
        .collect();
    if !failed.is_empty() {
        bail!("memory-budget FAILED: {}", failed.join("; "));
    }
    Ok(())
}

/// Seconds of the synthetic mix that `stored-stems` separates.
const STORED_STEMS_SECONDS: usize = 3;

/// The clip of `stored-stems` as 32-bit floats, the left channel and then
/// the right, in the folder it returns.
fn stored_stems_clip(out: &Path) -> Result<(PathBuf, usize)> {
    let song = crate::synth::generate();
    let n = STORED_STEMS_SECONDS * crate::synth::SAMPLE_RATE as usize;
    let dir = out.join("clip");
    std::fs::create_dir_all(&dir)?;
    let bytes: Vec<u8> = song.mix.left[..n]
        .iter()
        .chain(&song.mix.right[..n])
        .flat_map(|x| x.to_le_bytes())
        .collect();
    std::fs::write(dir.join("clip.f32"), bytes)?;
    Ok((dir, n))
}

/// Little-endian 32-bit floats from base64, as `e2e.base64` sends them.
fn floats_from_base64(text: &str) -> Result<Vec<f32>> {
    let bytes = crate::webdriver::base64_decode(text)?;
    if bytes.len() % 4 != 0 {
        bail!("{} bytes are not whole floats", bytes.len());
    }
    Ok(bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect())
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The SHA-256 of each stem in `stems` as a 16-bit WAV (see
/// [`stem_wavs`]), in the order of `names`.
fn stem_hashes(stems: &Value, names: &[&str]) -> Result<Vec<String>> {
    Ok(stem_wavs(stems, names)?
        .iter()
        .map(|wav| sha256_hex(wav))
        .collect())
}

/// The file name of the stem `name`, as `stem_protocol::stem_file` gives
/// it (`xtask` does not take `stem-protocol`): `bass.wav`.
fn stem_protocol_file(name: &str) -> String {
    format!("{name}.wav")
}

/// The attention policy of `stored-stems`: the value of `attn` in
/// `--query`, else `split`.  Its other settings are fixed.
fn stored_stems_attn(query: Option<&str>) -> String {
    query
        .unwrap_or_default()
        .trim_start_matches('?')
        .split('&')
        .find_map(|pair| pair.strip_prefix("attn="))
        .unwrap_or("split")
        .to_string()
}

/// Why the worker of `stored-stems` did not take the attention policy
/// `attn`, from the text of its reply to the model message (which names
/// its policy as `; attention <policy>,`), or `None`.  `auto` asks for no
/// policy, so any policy passes it, as in `perf::forced_attn_problem`.
fn stored_stems_attention_problem(model_reply: &str, attn: &str) -> Option<String> {
    if attn == "auto" {
        return None;
    }
    let ran = model_reply
        .split_once("; attention ")
        .and_then(|(_, rest)| rest.split([',', ')']).next());
    (ran != Some(attn)).then(|| {
        format!(
            "the worker runs attention {}, not the asked {attn}",
            ran.unwrap_or("(none named)")
        )
    })
}

/// The session folder that `stored-stems` plants for the storage path.
const STORED_STEMS_SESSION: &str = "sessions/1792640000000";

/// The bytes of each stem in `stems` (`{name: [left, right]}`, each
/// channel as base64 floats) as a 16-bit WAV, in the order of `names`.
fn stem_wavs(stems: &Value, names: &[&str]) -> Result<Vec<Vec<u8>>> {
    names
        .iter()
        .map(|name| {
            let channel = |c: usize| {
                let text = stems[name][c]
                    .as_str()
                    .with_context(|| format!("no stem {name}"))?;
                floats_from_base64(text)
            };
            let (left, right) = (channel(0)?, channel(1)?);
            Ok(engine::wav::encode_pcm16(
                &left,
                &right,
                crate::synth::SAMPLE_RATE,
            ))
        })
        .collect()
}

/// Checks, each with whether it passed and what it checks.
type Checks = Vec<(bool, String)>;

/// The peak columns of the stem file `wav`, a 16-bit stereo WAV: each
/// frame goes through the page's reader of a 16-bit sample to
/// `stem_protocol::PeakColumns`, and the open column is last.  The worker
/// uses the same `PeakColumns`.  So the scenario checks the worker's use
/// of it and the wire, not the columns themselves.  The checks by hand of
/// the columns are `file_peaks` in the worker's tests, and the tests of
/// `protocol/src/peaks.rs`.
fn stem_file_peaks(wav: &[u8]) -> Vec<(f32, f32)> {
    let sample = |b: &[u8]| engine::readahead::pcm16_to_f32(i16::from_le_bytes([b[0], b[1]]));
    let data = wav
        .get(stem_protocol::STEM_HEAD_BYTES..)
        .unwrap_or_default();
    let mut peaks = stem_protocol::PeakColumns::new();
    let mut columns: Vec<(f32, f32)> = data
        .chunks_exact(4)
        .filter_map(|frame| peaks.push(sample(&frame[..2]), sample(&frame[2..])))
        .collect();
    columns.extend(peaks.open());
    columns
}

/// What is wrong with the peaks of the `stored` replies of `stored-stems`,
/// or `None`.  Each reply must have one array of whole pairs for each of
/// the 6 stems.  The joined pairs of each stem must equal the peaks of its
/// stem file in `files` ([`stem_file_peaks`]), bit for bit.  It reads only
/// `peaks` of each reply.
fn stored_stems_stored_peaks_problem(stored: &[Value], files: &Value) -> Result<Option<String>> {
    let peaks: Vec<&Value> = stored.iter().map(|reply| &reply["peaks"]).collect();
    let joined = match stored_stems_joined_peaks(&peaks, "stored") {
        Ok(joined) => joined,
        Err(problem) => return Ok(Some(problem)),
    };
    for (name, got) in roformer::STEMS.iter().zip(&joined) {
        let Some(file) = files[name].as_str() else {
            return Ok(Some(format!("no stem file of {name}")));
        };
        let want = stem_file_peaks(&crate::webdriver::base64_decode(file)?);
        if let Some(problem) = stored_stems_peaks_difference(name, got, &want, "the file") {
            return Ok(Some(problem));
        }
    }
    Ok(None)
}

/// The joined pairs of each of the 6 stems, from the `peaks` fields
/// `peaks` of the replies of the type `kind`, in their order.  Each field
/// must have one array of whole pairs of numbers for each stem.  Else it
/// gives what is wrong.
fn stored_stems_joined_peaks(peaks: &[&Value], kind: &str) -> Result<Vec<Vec<(f32, f32)>>, String> {
    let stems = roformer::STEMS.len();
    let mut joined: Vec<Vec<(f32, f32)>> = vec![Vec::new(); stems];
    for (i, field) in peaks.iter().enumerate() {
        let Some(arrays) = field.as_array() else {
            return Err(format!("{kind} {i} has no peaks"));
        };
        if arrays.len() != stems {
            return Err(format!(
                "{kind} {i} has {} arrays of peaks, not {stems}",
                arrays.len()
            ));
        }
        for (all, array) in joined.iter_mut().zip(arrays) {
            let values: Option<Vec<f32>> = array.as_array().and_then(|values| {
                values
                    .iter()
                    .map(|v| v.as_f64().map(|v| v as f32))
                    .collect()
            });
            let Some(values) = values.filter(|values| values.len().is_multiple_of(2)) else {
                return Err(format!(
                    "{kind} {i} has an array of peaks that is not whole pairs of numbers"
                ));
            };
            all.extend(values.chunks_exact(2).map(|pair| (pair[0], pair[1])));
        }
    }
    Ok(joined)
}

/// What differs between the pairs `got` of the replies and the pairs
/// `want` of `source`, for the stem `name`, bit for bit, or `None`.
fn stored_stems_peaks_difference(
    name: &str,
    got: &[(f32, f32)],
    want: &[(f32, f32)],
    source: &str,
) -> Option<String> {
    let bits = |pairs: &[(f32, f32)]| -> Vec<(u32, u32)> {
        pairs
            .iter()
            .map(|(low, high)| (low.to_bits(), high.to_bits()))
            .collect()
    };
    let (got, want) = (bits(got), bits(want));
    (got != want).then(|| {
        let first = got.iter().zip(&want).position(|(a, b)| a != b);
        format!(
            "{name}: {} pairs in the replies and {} in {source}, first difference at {first:?}",
            got.len(),
            want.len()
        )
    })
}

/// What is wrong with the peaks of the `segment` replies of the memory
/// path of `stored-stems`, or `None`.  `segment_peaks` has the `peaks` of
/// each such reply, in order.  Each must have one array of whole pairs for
/// each of the 6 stems.  The joined pairs of each stem must equal
/// `stem_protocol::PeakColumns` over that stem's `f32` samples in
/// `memory`, with the open column last, bit for bit but for the sign of a
/// zero.  The peaks cross to `xtask` as the browser's JSON text of each
/// number, which can drop the sign of -0.0.  The samples cross as bytes,
/// which keep it.  So the check reads -0.0 as 0.0 on the two sides.  A
/// NaN peak crosses as `null`, and the check then reports an array that
/// is not whole pairs of numbers.  The worker uses the same
/// `PeakColumns`.  So the scenario checks the worker's use of it and the
/// wire, not the columns themselves.
fn stored_stems_segment_peaks_problem(
    segment_peaks: &Value,
    memory: &Value,
) -> Result<Option<String>> {
    let peaks: Vec<&Value> = segment_peaks
        .as_array()
        .map(|peaks| peaks.iter().collect())
        .unwrap_or_default();
    let joined = match stored_stems_joined_peaks(&peaks, "segment") {
        Ok(joined) => joined,
        Err(problem) => return Ok(Some(problem)),
    };
    let unsigned_zero = |v: f32| if v == 0.0 { 0.0 } else { v };
    let unsigned_zeros = |pairs: &[(f32, f32)]| -> Vec<(f32, f32)> {
        pairs
            .iter()
            .map(|&(low, high)| (unsigned_zero(low), unsigned_zero(high)))
            .collect()
    };
    for (name, got) in roformer::STEMS.iter().zip(&joined) {
        let side = |c: usize| -> Result<Vec<f32>> {
            let text = memory[name][c]
                .as_str()
                .with_context(|| format!("no stem {name}"))?;
            floats_from_base64(text)
        };
        let (left, right) = (side(0)?, side(1)?);
        let mut columns = stem_protocol::PeakColumns::new();
        let mut want: Vec<(f32, f32)> = left
            .iter()
            .zip(&right)
            .filter_map(|(l, r)| columns.push(*l, *r))
            .collect();
        want.extend(columns.open());
        let (got, want) = (unsigned_zeros(got), unsigned_zeros(&want));
        if let Some(problem) = stored_stems_peaks_difference(name, &got, &want, "the samples") {
            return Ok(Some(problem));
        }
    }
    Ok(None)
}

/// The checks of `stored-stems` on what its page script returns (`r`),
/// for a clip of `frames` and the asked attention policy `attn`, and the
/// memory path's SHA-256s.  The worker's reply to the model message must
/// name `attn` ([`stored_stems_attention_problem`]).  With `hashes`
/// (`--hashes`), the SHA-256s must equal them.
fn stored_stems_checks(
    r: &Value,
    frames: usize,
    hashes: Option<&str>,
    attn: &str,
) -> Result<(Checks, Vec<String>)> {
    let mut checks = vec![
        (
            r["replies"][0]["ok"] == json!(true),
            "the worker loads the model".to_string(),
        ),
        (
            r["replies"][1]["type"] == json!("done"),
            "the memory path finishes".into(),
        ),
        (
            r["len"] == json!(frames),
            format!("the song is {frames} frames"),
        ),
    ];
    let model_reply = r["replies"][0]["text"].as_str().unwrap_or_default();
    let problem = stored_stems_attention_problem(model_reply, attn);
    checks.push((
        problem.is_none(),
        problem.unwrap_or_else(|| format!("the worker runs attention {attn}")),
    ));
    let segments = r["segments"].as_u64().unwrap_or(0);
    checks.push((segments > 1, format!("several segments ({segments})")));
    checks.push((
        r["replies"][2]["type"] == json!("done"),
        format!(
            "the storage path finishes ({})",
            texts(&json!([r["replies"][2]])).join("")
        ),
    ));
    checks.push((
        r["storage_segments"] == json!(0),
        "the storage path sends no segment reply".into(),
    ));
    let stored = r["stored"].as_array().cloned().unwrap_or_default();
    checks.push((
        stored.len() > 1,
        format!("a stored reply after each segment ({})", stored.len()),
    ));
    let last = stored.last().cloned().unwrap_or(Value::Null);
    checks.push((
        last["frames"] == json!(frames) && last["len"] == json!(frames),
        // Not the whole reply: its peaks are long.
        format!(
            "the last stored reply covers the song (frames {}, len {})",
            last["frames"], last["len"]
        ),
    ));
    checks.push((
        last["stems"] == json!(roformer::STEMS),
        "the stored replies name the stems in the worker's order".into(),
    ));
    let wavs = stem_wavs(&r["memory"], &roformer::STEMS)?;
    for (name, want) in roformer::STEMS.iter().zip(&wavs) {
        let got = r["files"][name]
            .as_str()
            .map(crate::webdriver::base64_decode)
            .transpose()?;
        let first_wrong = got
            .as_deref()
            .and_then(|g| g.iter().zip(want).position(|(a, b)| a != b));
        checks.push((
            got.as_deref() == Some(want.as_slice()),
            format!(
                "the stored {name} equals the memory path's as a 16-bit WAV ({} of {} bytes, first difference at {first_wrong:?})",
                got.as_ref().map_or(0, Vec::len),
                want.len()
            ),
        ));
    }
    let problem = stored_stems_stored_peaks_problem(&stored, &r["files"])?;
    checks.push((
        problem.is_none(),
        format!(
            "each stored reply has the peaks of its stems, and the joined peaks equal those of the stem files ({})",
            problem.unwrap_or_else(|| "equal".into())
        ),
    ));
    let problem = stored_stems_segment_peaks_problem(&r["segment_peaks"], &r["memory"])?;
    checks.push((
        problem.is_none(),
        format!(
            "each segment reply of the memory path has the peaks of its stems, and the joined peaks equal those of the samples ({})",
            problem.unwrap_or_else(|| "equal".into())
        ),
    ));
    let got = stem_hashes(&r["memory"], &roformer::STEMS)?;
    if let Some(want) = hashes {
        let want: Vec<&str> = want.split(',').map(str::trim).collect();
        checks.push((
            want == got,
            "the memory path's stems equal the hashes given".into(),
        ));
    }
    Ok((checks, got))
}

/// One worker, from a blank page, separates 3 seconds of the synthetic mix with
/// `chunk: 16384, overlap: 2`, so that it sends several segments: first on the
/// memory path, from two arrays, then on the storage path into a planted
/// session folder, from the clip planted there as its mix file (`mix.f32`,
/// interleaved).  Both runs use `mm: s64`, and `attn` is `split` unless
/// `--query` sets it (`stored_stems_attn`), so the two runs do the same
/// arithmetic.  The worker must run the asked `attn`
/// (`stored_stems_attention_problem`).  Each stem file must equal
/// `engine::wav::encode_pcm16` of the memory path's stem, byte for byte.  The
/// storage path must send no `segment` reply, and its last `stored` reply must
/// cover the song.  Each `stored` reply must have the peaks of its stems, and
/// the joined peaks must equal those of the stem files, bit for bit
/// ([`stored_stems_stored_peaks_problem`]).  Each `segment` reply of the memory path
/// must have the peaks of its stems, and the joined peaks must equal those
/// of the stem's `f32` samples, bit for bit but for the sign of a zero
/// ([`stored_stems_segment_peaks_problem`]).  It prints the SHA-256 of each
/// memory-path stem as a 16-bit WAV, and checks them against `--hashes`.
fn stored_stems(o: &Opts) -> Result<()> {
    let attn = stored_stems_attn(o.query.as_deref());
    let (clip_dir, frames) = stored_stems_clip(&o.out)?;
    let mut mounts = vec![("/clip/".to_string(), clip_dir)];
    let model = weights_mount(o, &mut mounts)?;
    let base = start_server(&o.dist, mounts, &["console.js"])?;
    let mut p = Page::open(o, base, &[WEBGPU_ARG], "__e2e/blank.html")?;
    let r = in_page(
        &mut p,
        "const [model, session, names, attn] = args;
        await e2e.wipe();
        const clip = new Float32Array(await (await fetch('/clip/clip.f32')).arrayBuffer());
        const n = clip.length / 2;
        const bytes = new Uint8Array(await (await fetch(model)).arrayBuffer());
        const opts = { mm: 's64', attn, chunk: 16384, overlap: 2, step_limit: 600 };
        const stems = {};
        // Each separation starts with a progress reply of 0 chunks done.
        const out = { segments: 0, storage_segments: 0, len: 0, stored: [], separations: 0,
          segment_peaks: [] };
        const started = (d) => { if (d.done === 0) out.separations++; };
        // A `Float32Array` does not pass through JSON: each array of peaks
        // goes as a plain array of numbers.
        const plain = (peaks) => peaks && Array.from(peaks, (a) => Array.from(a));
        const place = (d) => {
          if (out.separations > 1) { out.storage_segments++; return; }
          out.segments++;
          out.len = d.len;
          // A `segment` with no `peaks` gives `null`.
          out.segment_peaks.push(plain(d.peaks) ?? null);
          for (const [name, l, r] of d.stems) {
            stems[name] ??= [new Float32Array(d.len), new Float32Array(d.len)];
            stems[name][0].set(l, d.start);
            stems[name][1].set(r, d.start);
          }
        };
        const stored = (d) => out.stored.push({ frames: d.frames, len: d.len, stems: d.stems,
          peaks: plain(d.peaks) });
        // The mix file: interleaved 32-bit little-endian floats.
        const mix = new DataView(new ArrayBuffer(8 * n));
        for (let i = 0; i < n; i++) {
          mix.setFloat32(8 * i, clip[i], true);
          mix.setFloat32(8 * i + 4, clip[n + i], true);
        }
        await e2e.plant_at(`${session}/mix.f32`, new Uint8Array(mix.buffer));
        const m = await e2e.ask([
          { type: 'model', bytes, ...opts },
          { type: 'separate', left: clip.slice(0, n), right: clip.slice(n), ...opts },
          { type: 'separate', mix: `${session}/mix.f32`, frames: n, session, ...opts },
        ], { progress: started, segment: place, stored });
        out.replies = m.replies;
        out.memory = {};
        for (const [name, [l, r]] of Object.entries(stems)) out.memory[name] = [e2e.base64(l), e2e.base64(r)];
        out.files = {};
        for (const [name, file] of names) {
          const bytes = await e2e.read(`${session}/stems/${file}.part`);
          out.files[name] = bytes && e2e.base64(bytes);
        }
        return out;",
        json!([
            model,
            STORED_STEMS_SESSION,
            roformer::STEMS
                .iter()
                .map(|n| [n.to_string(), stem_protocol_file(n)])
                .collect::<Vec<_>>(),
            attn
        ]),
        3600,
    )?;
    p.note(&format!("replies: {:?}", texts(&r["replies"])));
    p.note(&format!("stored-stems: attention {attn}"));
    let (checks, hashes) = stored_stems_checks(&r, frames, o.hashes.as_deref(), &attn)?;
    for (name, hash) in roformer::STEMS.iter().zip(&hashes) {
        p.note(&format!("stored-stems: memory path: {name} sha256 {hash}"));
    }
    p.note(&format!("stored-stems: --hashes {}", hashes.join(",")));
    if o.hashes.is_none() {
        p.note("no --hashes: the hashes are not checked");
    }
    for (ok, what) in checks {
        p.check(ok, &what);
    }
    p.finish()
}

/// Seconds of the stem that `flac` encodes.
const FLAC_SECONDS: u32 = 300;
/// The save files of the stored case of `flac`, as the page names them.
const FLAC_WAV: &str = "saves/e2e-1.wav";
const FLAC_OUT: &str = "saves/e2e-1.flac";

/// The release encode worker encodes a 5-minute stereo stem as a FLAC, from a
/// blank page that posts the requests by hand.  The arrays case sends the
/// two channels.  Its reply is a `Blob` that starts with `fLaC` and is
/// smaller than the stem's 16-bit PCM.  The stored case writes the stem
/// as a 16-bit WAV file in `saves/`, and names it (D5 of the M8 plan).
/// Its reply names the output file, which is the same, byte for byte, as
/// the arrays case's file, and the worker removed the WAV.  Logs the
/// times.
fn flac(o: &Opts) -> Result<()> {
    let base = start_server(&o.dist, Vec::new(), &["console.js"])?;
    let mut p = Page::open(o, base, &[], "__e2e/blank.html")?;
    let r = in_page(
        &mut p,
        "const [seconds, wav_path, out] = args;
        const rate = 44100, n = seconds * rate;
        const left = new Float32Array(n), right = new Float32Array(n);
        for (let i = 0; i < n; i++) {
          left[i] = 0.5 * Math.sin(2 * Math.PI * 220 * i / rate);
          right[i] = 0.5 * Math.sin(2 * Math.PI * 330 * i / rate);
        }
        // The 16-bit WAV of the same samples, rounded as the worker's
        // pcm16 rounds: half away from zero, clipped at full scale.
        const wav = new Uint8Array(44 + 4 * n);
        const v = new DataView(wav.buffer);
        const text = (at, s) => [...s].forEach((c, i) => v.setUint8(at + i, c.charCodeAt(0)));
        text(0, 'RIFF'); v.setUint32(4, 36 + 4 * n, true); text(8, 'WAVEfmt ');
        v.setUint32(16, 16, true); v.setUint16(20, 1, true); v.setUint16(22, 2, true);
        v.setUint32(24, rate, true); v.setUint32(28, 4 * rate, true);
        v.setUint16(32, 4, true); v.setUint16(34, 16, true);
        text(36, 'data'); v.setUint32(40, 4 * n, true);
        const pcm16 = (x) => {
          const s = x * 32768;
          return Math.max(-32768, Math.min(32767, Math.sign(s) * Math.round(Math.abs(s))));
        };
        for (let i = 0; i < n; i++) {
          v.setInt16(44 + 4 * i, pcm16(left[i]), true);
          v.setInt16(46 + 4 * i, pcm16(right[i]), true);
        }
        await e2e.plant_at(wav_path, wav);
        const digest = async (bytes) => e2e.base64(new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)));
        const w = await e2e.start('encode-worker');
        const ask = (msg, transfer) => new Promise((resolve) => {
          w.onmessage = (e) => {
            if (e.data.type === 'flac' || e.data.type === 'encode-error') resolve(e.data);
          };
          w.postMessage(msg, transfer);
        });
        let t0 = performance.now();
        const d = await ask({ type: 'flac', name: 'tone.flac', left, right, rate }, [left.buffer, right.buffer]);
        const arrays = { ms: Math.round(performance.now() - t0) };
        if (d.type !== 'flac') arrays.error = d.text;
        else {
          const head = new Uint8Array(await d.file.slice(0, 4).arrayBuffer());
          Object.assign(arrays, { name: d.name, size: d.file.size, media: d.file.type,
            head: String.fromCharCode(...head), sha256: await digest(await d.file.arrayBuffer()) });
        }
        t0 = performance.now();
        const s = await ask({ type: 'flac', name: 'tone.flac', wav: wav_path, frames: n, out, rate }, []);
        const stored = { ms: Math.round(performance.now() - t0), type: s.type, name: s.name,
          path: s.path, failed: s.failed, error: s.type === 'encode-error' ? s.text : undefined };
        w.terminate();
        const file = s.path ? await e2e.read(s.path) : null;
        if (file) Object.assign(stored, { size: file.length,
          head: String.fromCharCode(...file.subarray(0, 4)), sha256: await digest(file) });
        stored.wav_left = (await e2e.read(wav_path)) !== null;
        return { arrays, stored };",
        json!([FLAC_SECONDS, FLAC_WAV, FLAC_OUT]),
        300,
    )?;
    p.note(&format!("reply: {r}"));
    for (ok, what) in flac_checks(&r["arrays"], FLAC_SECONDS) {
        p.check(ok, &what);
    }
    for (ok, what) in stored_flac_checks(&r["stored"], &r["arrays"]) {
        p.check(ok, &what);
    }
    p.note(&format!(
        "flac: {FLAC_SECONDS} s of stereo encoded in {} ms from arrays, {} ms from a stored WAV",
        r["arrays"]["ms"], r["stored"]["ms"]
    ));
    p.finish()
}

/// The checks of the `flac` scenario on the page's summary of the arrays
/// reply, for a stem of `seconds` of 44.1 kHz stereo: each with what it
/// checks.
fn flac_checks(r: &Value, seconds: u32) -> [(bool, String); 5] {
    let pcm_bytes = u64::from(seconds) * 44_100 * 4;
    [
        (r["error"].is_null(), "the worker encodes the stem".into()),
        (r["name"] == "tone.flac", "the reply keeps the name".into()),
        (r["media"] == "audio/flac", "the file is audio/flac".into()),
        (r["head"] == "fLaC", "the file starts with fLaC".into()),
        (
            r["size"].as_u64().is_some_and(|s| s < pcm_bytes),
            format!("the file is smaller than its {pcm_bytes} bytes of 16-bit PCM"),
        ),
    ]
}

/// The checks of the stored case of `flac`, on the page's summary of its
/// reply and of the arrays case's reply.
fn stored_flac_checks(s: &Value, arrays: &Value) -> [(bool, String); 5] {
    [
        (
            s["type"] == "flac" && s["error"].is_null() && s["failed"].is_null(),
            "the worker encodes the stored WAV".into(),
        ),
        (
            s["path"] == FLAC_OUT && s["name"] == "tone.flac",
            format!("the reply names {FLAC_OUT} and keeps the name"),
        ),
        (
            s["head"] == "fLaC",
            "the stored file starts with fLaC".into(),
        ),
        (
            s["sha256"].is_string() && s["sha256"] == arrays["sha256"],
            "the stored file is the arrays file, byte for byte".into(),
        ),
        (
            s["wav_left"] == false,
            "the worker removed the WAV file".into(),
        ),
    ]
}

/// The worker loads the model (from bytes, or with
/// `--download` through its download path from this server), separates
/// PyTorch's 0.5 s clip and compares every stem with PyTorch's output
/// (`--reference`: `clip.f32` and `clip_ref.f32` from
/// `tools/roformer_export.py`), then a fresh worker finds the model in
/// browser storage.  Without `--reference` only the load and storage parts
/// run.  Writes `worker_check.json`.
fn worker_check(o: &Opts) -> Result<()> {
    let mut mounts = Vec::new();
    let model = weights_mount(o, &mut mounts)?;
    if let Some(r) = &o.reference {
        mounts.push(("/reference/".into(), r.clone()));
    }
    let base = start_server(&o.dist, mounts, &["console.js"])?;
    // Only this scenario says this, before its driver starts
    // (`worker_check_with_no_driver_fails_before_a_browser_starts`).
    eprintln!("worker-check: the reference folder is {:?}", o.reference);
    let mut p = Page::open(o, base, &[WEBGPU_ARG], "__e2e/blank.html")?;
    let r = in_page(
        &mut p,
        "const [model, download, reference] = args;
        await e2e.wipe();
        const r = {};
        const gpu = navigator.gpu && await navigator.gpu.requestAdapter();
        r.adapter = gpu ? `${gpu.info.vendor} ${gpu.info.architecture}` : 'none';
        const msg = download
          ? { type: 'download', mm: 's64', model_url: model }
          : { type: 'model', mm: 's64', bytes: new Uint8Array(await (await fetch(model)).arrayBuffer()) };
        let t = performance.now();
        if (!reference) {
          const m = await e2e.ask([msg]);
          r.model = m.replies[0]; r.model_ms = performance.now() - t;
        } else {
          const clip = new Float32Array(await (await fetch('/reference/clip.f32')).arrayBuffer());
          const ref = new Float32Array(await (await fetch('/reference/clip_ref.f32')).arrayBuffer());
          const n = clip.length / 2;
          const stems = {};
          const sep = { type: 'separate', left: clip.slice(0, n), right: clip.slice(n), chunk: 32 * 512, overlap: 2, step_limit: 600 };
          const place = (d) => {
            for (const [name, l, r] of d.stems) {
              stems[name] ??= [new Float32Array(d.len), new Float32Array(d.len)];
              stems[name][0].set(l, d.start);
              stems[name][1].set(r, d.start);
            }
          };
          const m = await e2e.ask([msg, sep], { segment: place });
          r.model = m.replies[0]; r.end = m.replies[1]; r.ms = performance.now() - t;
          let mixE = 0;
          for (const v of clip) mixE += v * v;
          r.stems = {};
          ['bass', 'drums', 'other', 'vocals', 'guitar', 'piano'].forEach((name, s) => {
            if (!stems[name]) { r.stems[name] = 'missing'; return; }
            let e = 0, err = 0;
            for (let c = 0; c < 2; c++) {
              const want = ref.subarray((s * 2 + c) * n, (s * 2 + c + 1) * n);
              const got = stems[name][c];
              for (let i = 0; i < n; i++) { e += want[i] * want[i]; err += (got[i] - want[i]) ** 2; }
            }
            r.stems[name] = { vs_stem_db: 10 * Math.log10(e / err), vs_mix_db: 10 * Math.log10(mixE / err), share_pct: 100 * e / mixE };
          });
        }
        t = performance.now();
        const c = await e2e.ask([{ type: 'init', mm: 's64' }]);
        r.cached = c.replies[0]; r.cached_ms = performance.now() - t;
        r.files = c.files;
        return r;",
        json!([model, o.download, o.reference.is_some()]),
        MODEL_RUN_SECS,
    )?;
    let text = serde_json::to_string_pretty(&r)?;
    p.note(&text);
    std::fs::write(o.out.join("worker_check.json"), &text)?;
    p.check(
        r["model"]["ok"] == json!(true),
        "the worker loads the model",
    );
    p.check(
        r["cached"]["ok"] == json!(true),
        "a fresh worker loads it from browser storage",
    );
    if o.reference.is_some() {
        p.check(r["end"]["type"] == json!("done"), "the separation finishes");
        // PyTorch's own f16 run agrees with f32 to about 40 dB; well under
        // that means the GPU path is wrong.
        let worst = r["stems"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(_, v)| v["vs_mix_db"].as_f64().unwrap_or(f64::NEG_INFINITY))
            .fold(f64::INFINITY, f64::min);
        p.note(&format!(
            "worst stem vs PyTorch, relative to the mix: {worst:.1} dB"
        ));
        p.check(
            worst > 30.0,
            "every stem matches PyTorch (over 30 dB against the mix)",
        );
    } else {
        p.note("no --reference: the comparison with PyTorch did not run");
    }
    p.finish()
}

#[cfg(test)]
mod tests {

    /// Base64 of `bytes`, as the page's `e2e.base64` gives it.
    pub(super) fn base64(bytes: &[u8]) -> String {
        const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let n = chunk
                .iter()
                .enumerate()
                .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        out
    }

    fn floats(v: &[f32]) -> String {
        base64(&v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())
    }

    /// Stem `k`'s two channels in the sample result.
    fn channels(k: usize) -> (Vec<f32>, Vec<f32>) {
        let left: Vec<f32> = (0..4).map(|i| 0.1 * (k + i) as f32).collect();
        let right = left.iter().map(|x| -x).collect();
        (left, right)
    }

    /// The peaks of the sample result's clip of 4 frames, by hand: one open
    /// column for each stem.  The loudest frame of stem `k` is frame 3,
    /// `0.1 * (k + 3)` on the left and minus that on the right.  A peak is
    /// its 16-bit value divided by 32,768.
    fn whole_clip_peaks() -> Value {
        let peaks: Vec<[f32; 2]> = (0..6)
            .map(|k| {
                let high = (0.1 * (k + 3) as f32 * 32_768.0).round() / 32_768.0;
                [-high, high]
            })
            .collect();
        json!(peaks)
    }

    /// The peaks of the memory path's stems in the sample result, by hand:
    /// one open column for each stem.  The loudest frame of stem `k` is
    /// frame 3, `0.1 * (k + 3)` on the left and minus that on the right.
    /// A peak is the `f32` sample.
    fn whole_clip_f32_peaks() -> Value {
        let peaks: Vec<[f32; 2]> = (0..6)
            .map(|k| {
                let high = 0.1 * (k + 3) as f32;
                [-high, high]
            })
            .collect();
        json!(peaks)
    }

    /// The peaks of a `stored` with no new column: an empty array for each
    /// stem.
    fn no_new_column() -> Value {
        json!([[], [], [], [], [], []])
    }

    /// What the page script of `stored-stems` returns when all goes well,
    /// for a clip of 4 frames.
    fn stored_stems_reply() -> Value {
        let mut memory = serde_json::Map::new();
        let mut files = serde_json::Map::new();
        for (k, name) in roformer::STEMS.iter().enumerate() {
            let (l, r) = channels(k);
            memory.insert(name.to_string(), json!([floats(&l), floats(&r)]));
            files.insert(
                name.to_string(),
                json!(base64(&engine::wav::encode_pcm16(&l, &r, 44_100))),
            );
        }
        let stored = |frames: usize| {
            let peaks = if frames == 4 {
                whole_clip_peaks()
            } else {
                no_new_column()
            };
            json!({ "frames": frames, "len": 4, "stems": roformer::STEMS, "peaks": peaks })
        };
        json!({
            "replies": [
                { "type": "model", "ok": true, "text": "model loaded in 0.4 s (apple metal-3, fallback adapter no; own WGSL kernels; matmul s64, checked OK: i64 s64; attention split, fused attention checked OK, vfused checked OK)" },
                { "type": "done" },
                { "type": "done" },
            ],
            "len": 4,
            "segments": 2,
            "storage_segments": 0,
            "stored": [stored(2), stored(4)],
            "segment_peaks": [no_new_column(), whole_clip_f32_peaks()],
            "memory": memory,
            "files": files,
        })
    }

    /// The names of the checks that fail.
    fn failing(r: &Value, hashes: Option<&str>) -> Vec<String> {
        let (checks, _) = stored_stems_checks(r, 4, hashes, "split").unwrap();
        checks
            .into_iter()
            .filter(|(ok, _)| !ok)
            .map(|(_, what)| what)
            .collect()
    }

    #[test]
    fn the_stored_stems_checks_pass_a_good_reply_and_fail_wrong_ones() {
        let good = stored_stems_reply();
        let (checks, hashes) = stored_stems_checks(&good, 4, None, "split").unwrap();
        assert_eq!(checks.len(), 18, "twelve checks, and one for each stem");
        let mut fused = good.clone();
        fused["replies"][0]["text"] =
            json!("model loaded (matmul s64; attention fused, fused attention checked OK)");
        let (checks, _) = stored_stems_checks(&fused, 4, None, "fused").unwrap();
        let failed: Vec<&str> = checks
            .iter()
            .filter(|(ok, _)| !ok)
            .map(|(_, what)| what.as_str())
            .collect();
        assert!(failed.is_empty(), "attn fused: {failed:?}");
        assert_eq!(failing(&good, None), Vec::<String>::new());
        let all = hashes.join(",");
        assert_eq!(failing(&good, Some(&all)), Vec::<String>::new());
        let mut wrong_hashes = hashes.clone();
        wrong_hashes[5] = "0".repeat(64);
        assert_eq!(
            failing(&good, Some(&wrong_hashes.join(","))),
            ["the memory path's stems equal the hashes given"]
        );
        const PEAKS: &str = "each stored reply has the peaks of its stems";
        const SEGMENT_PEAKS: &str =
            "each segment reply of the memory path has the peaks of its stems";
        let cases: [(&str, Value, &str); 22] = [
            ("/replies/0/ok", json!(false), "the worker loads the model"),
            (
                "/replies/0/text",
                json!("model loaded (matmul s64; attention fused, fused attention checked OK)"),
                "the worker runs attention",
            ),
            (
                "/replies/1/type",
                json!("error"),
                "the memory path finishes",
            ),
            ("/len", json!(5), "the song is 4 frames"),
            ("/segments", json!(1), "several segments (1)"),
            (
                "/replies/2/type",
                json!("unstored"),
                "the storage path finishes",
            ),
            (
                "/storage_segments",
                json!(1),
                "the storage path sends no segment reply",
            ),
            (
                "/stored",
                json!([{ "frames": 4, "len": 4, "stems": roformer::STEMS, "peaks": whole_clip_peaks() }]),
                "a stored reply after each segment (1)",
            ),
            (
                "/stored/1/frames",
                json!(3),
                "the last stored reply covers the song",
            ),
            (
                "/stored/1/len",
                json!(5),
                "the last stored reply covers the song",
            ),
            (
                "/stored/1/stems",
                json!(["drums"]),
                "the stored replies name the stems",
            ),
            // A reply of a worker with no peaks.
            ("/stored/0/peaks", Value::Null, PEAKS),
            // A wrong pair: the high of vocals.
            ("/stored/1/peaks/3/1", json!(0.5), PEAKS),
            // The last column is missing.
            ("/stored/1/peaks", no_new_column(), PEAKS),
            // Five arrays for six stems.
            (
                "/stored/1/peaks",
                json!(whole_clip_peaks().as_array().unwrap()[..5]),
                PEAKS,
            ),
            // An array that is not whole pairs.
            ("/stored/1/peaks/2", json!([0.25]), PEAKS),
            // A `segment` of a worker with no peaks.
            ("/segment_peaks/0", Value::Null, SEGMENT_PEAKS),
            // The script kept the peaks of no `segment`.
            ("/segment_peaks", json!([]), SEGMENT_PEAKS),
            // A wrong pair: the low of drums.
            ("/segment_peaks/1/1/0", json!(-0.5), SEGMENT_PEAKS),
            // The open column is missing.
            ("/segment_peaks/1", no_new_column(), SEGMENT_PEAKS),
            // Five arrays for six stems.
            (
                "/segment_peaks/1",
                json!(whole_clip_f32_peaks().as_array().unwrap()[..5]),
                SEGMENT_PEAKS,
            ),
            // An array that is not whole pairs.
            ("/segment_peaks/0/4", json!([0.25]), SEGMENT_PEAKS),
        ];
        for (at, value, check) in cases {
            let mut r = good.clone();
            *r.pointer_mut(at).unwrap() = value;
            let failed = failing(&r, None);
            assert!(
                failed.len() == 1 && failed[0].starts_with(check),
                "{at}: {failed:?}"
            );
        }
        // Each guard of the peaks check gives its own text.
        let problem_of = |at: &str, value: Value| -> String {
            let mut r = good.clone();
            *r.pointer_mut(at).unwrap() = value;
            failing(&r, None).join("; ")
        };
        let five = json!(whole_clip_peaks().as_array().unwrap()[..5]);
        let said = problem_of("/stored/1/peaks", five);
        assert!(
            said.ends_with("(stored 1 has 5 arrays of peaks, not 6)"),
            "five arrays: {said}"
        );
        let said = problem_of("/stored/1/peaks/2", json!([0.25]));
        assert!(
            said.ends_with("(stored 1 has an array of peaks that is not whole pairs of numbers)"),
            "half a pair: {said}"
        );
        // Each guard of the check of the `segment` peaks gives its own text.
        let said = problem_of("/segment_peaks/0", Value::Null);
        assert!(said.ends_with("(segment 0 has no peaks)"), "none: {said}");
        let five = json!(whole_clip_f32_peaks().as_array().unwrap()[..5]);
        let said = problem_of("/segment_peaks/1", five);
        assert!(
            said.ends_with("(segment 1 has 5 arrays of peaks, not 6)"),
            "five arrays: {said}"
        );
        let said = problem_of("/segment_peaks/0/4", json!([0.25]));
        assert!(
            said.ends_with("(segment 0 has an array of peaks that is not whole pairs of numbers)"),
            "half a pair: {said}"
        );
        // A NaN peak crosses as `null`: whole pairs, with a value that is
        // not a number.
        let said = problem_of("/segment_peaks/0/4", json!([null, 0.25]));
        assert!(
            said.ends_with("(segment 0 has an array of peaks that is not whole pairs of numbers)"),
            "a null in a pair: {said}"
        );
        let said = problem_of("/segment_peaks/1/1/0", json!(-0.5));
        assert!(
            said.ends_with(
                "(drums: 1 pairs in the replies and 1 in the samples, first difference at Some(0))"
            ),
            "a wrong pair: {said}"
        );
        let mut r = good.clone();
        // The peaks of this file are those of the piano: frame 3 is the same.
        let (left, mut right) = channels(5);
        right[0] = -0.75;
        let wav = engine::wav::encode_pcm16(&left, &right, 44_100);
        r["files"]["piano"] = json!(base64(&wav));
        let failed = failing(&r, None);
        // The header is the same; the first sample of the right channel is
        // -0.75, not -0.5, so its high byte (offset 47) differs first.
        assert!(
            failed.len() == 1
                && failed[0].starts_with("the stored piano equals")
                && failed[0].ends_with("(60 of 60 bytes, first difference at Some(47))"),
            "{failed:?}"
        );
    }

    /// Finding 1-14 of review round 1 of M3 of graphs-while-live: the
    /// problem names the first pair of a stem that differs.  Each stem
    /// file has 300 frames: one whole column and an open column.
    #[test]
    fn the_peaks_problem_names_the_first_pair_that_differs() {
        let left: Vec<f32> = (0..300).map(|i| if i < 256 { 0.25 } else { 0.5 }).collect();
        let right: Vec<f32> = left.iter().map(|x| -x).collect();
        let wav = engine::wav::encode_pcm16(&left, &right, 44_100);
        let mut files = serde_json::Map::new();
        for name in roformer::STEMS {
            files.insert(name.to_string(), json!(base64(&wav)));
        }
        let files = Value::Object(files);
        let good = [-0.25, 0.25, -0.5, 0.5];
        let stored = |other: [f64; 4]| {
            let peaks: Vec<[f64; 4]> = (0..6).map(|k| if k == 2 { other } else { good }).collect();
            vec![json!({ "peaks": peaks })]
        };
        assert_eq!(
            stored_stems_stored_peaks_problem(&stored(good), &files).unwrap(),
            None
        );
        // Only the second pair of "other" differs: its high.
        let problem =
            stored_stems_stored_peaks_problem(&stored([-0.25, 0.25, -0.5, 0.75]), &files).unwrap();
        assert_eq!(
            problem.as_deref(),
            Some("other: 2 pairs in the replies and 2 in the file, first difference at Some(1)")
        );
        // Only the first pair differs: its low.
        let problem =
            stored_stems_stored_peaks_problem(&stored([-0.125, 0.25, -0.5, 0.5]), &files).unwrap();
        assert_eq!(
            problem.as_deref(),
            Some("other: 2 pairs in the replies and 2 in the file, first difference at Some(0)")
        );
        // A pair is missing: no pair of the two lists differs.
        let one_pair: Vec<[f64; 2]> = vec![[-0.25, 0.25]; 6];
        let short = vec![json!({ "peaks": one_pair })];
        assert_eq!(
            stored_stems_stored_peaks_problem(&short, &files)
                .unwrap()
                .as_deref(),
            Some("bass: 1 pairs in the replies and 2 in the file, first difference at None")
        );
    }

    /// Finding 1-7 of review round 1 of the segment peaks follow-up: the
    /// browser's JSON text of a number can drop the sign of -0.0, and the
    /// samples keep it.  So the check of
    /// the `segment` peaks reads -0.0 as 0.0.  A column of -0.0 samples
    /// passes, and a pair that differs still fails.
    #[test]
    fn the_segment_peaks_check_reads_minus_zero_as_zero() {
        let silence = floats(&[-0.0; 4]);
        let mut memory = serde_json::Map::new();
        for name in roformer::STEMS {
            memory.insert(name.to_string(), json!([silence, silence]));
        }
        let memory = Value::Object(memory);
        // What the page script gives for a column of (-0.0, -0.0).
        let zeros = json!([[
            [0.0, 0.0],
            [0.0, 0.0],
            [0.0, 0.0],
            [0.0, 0.0],
            [0.0, 0.0],
            [0.0, 0.0]
        ]]);
        assert_eq!(
            stored_stems_segment_peaks_problem(&zeros, &memory).unwrap(),
            None,
            "a column of -0.0"
        );
        let mut wrong = zeros.clone();
        wrong[0][2][1] = json!(0.25);
        assert_eq!(
            stored_stems_segment_peaks_problem(&wrong, &memory)
                .unwrap()
                .as_deref(),
            Some("other: 1 pairs in the replies and 1 in the samples, first difference at Some(0)")
        );
    }

    #[test]
    fn stem_wavs_and_hashes_are_of_16_bit_wavs() {
        let stems = json!({ "bass": [floats(&[0.5]), floats(&[-0.25])] });
        let wavs = stem_wavs(&stems, &["bass"]).unwrap();
        assert_eq!(wavs, [engine::wav::encode_pcm16(&[0.5], &[-0.25], 44_100)]);
        assert_eq!(wavs[0].len(), 48);
        // The WAV of one frame (16384, -8192), from Python's hashlib.
        assert_eq!(
            stem_hashes(&stems, &["bass"]).unwrap(),
            ["eee3c63df7f6248ef5893dfca72b1f3a92f1669294c50384ba94567001a9cd12"]
        );
        assert!(stem_wavs(&stems, &["drums"]).is_err(), "no such stem");
    }

    #[test]
    fn a_stem_file_name_is_the_name_and_wav() {
        assert_eq!(stem_protocol_file("bass"), "bass.wav");
        // `stem_protocol::stem_file` keeps letters as they are, so it
        // gives the same names for the worker's stems.
        assert!(
            roformer::STEMS
                .iter()
                .all(|n| n.chars().all(|c| c.is_ascii_lowercase())),
            "{:?}",
            roformer::STEMS
        );
    }

    #[test]
    fn the_stored_stems_clip_is_3_seconds_of_the_mix() {
        let out = std::env::temp_dir().join(format!("stemyla-clip-{}", std::process::id()));
        let (dir, n) = stored_stems_clip(&out).unwrap();
        let bytes = std::fs::read(dir.join("clip.f32")).unwrap();
        std::fs::remove_dir_all(&out).unwrap();
        assert_eq!(n, 3 * 44_100);
        assert_eq!(bytes.len(), 2 * n * 4, "two channels of f32");
        let song = crate::synth::generate();
        let first = f32::from_le_bytes(bytes[..4].try_into().unwrap());
        let right = f32::from_le_bytes(bytes[4 * n..4 * n + 4].try_into().unwrap());
        assert_eq!((first, right), (song.mix.left[0], song.mix.right[0]));
        let last = f32::from_le_bytes(bytes[4 * n - 4..4 * n].try_into().unwrap());
        assert_eq!(last, song.mix.left[n - 1]);
    }

    /// A memory line of the page in the log of a scenario, in the form of
    /// `app::page_memory_line`.
    fn page_line(at: f64, part: &str, bytes: i64, when: &str) -> String {
        format!(
            "[{at:.1}s] console.info: [app] {part}: memory: page wasm {:.0} MB ({bytes} bytes) {when}",
            bytes as f64 / 1e6
        )
    }

    /// The form of [`page_line`] is the form that the app writes.
    #[test]
    fn the_page_memory_line_is_the_text_of_the_app() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../app/src/lib.rs");
        let source = std::fs::read_to_string(path).expect("app/src/lib.rs");
        let start = source
            .find("pub fn page_memory_line(")
            .expect("the app has page_memory_line");
        let body = &source[start..];
        let body = &body[..body.find("\n}\n").expect("the end of the function")];
        let text = "\"{part}: memory: page wasm {:.0} MB ({bytes} bytes) {when}\"";
        assert!(
            body.contains(text),
            "page_memory_line has no {text}: {body}"
        );
        assert_eq!(
            page_line(9.5, "separator", 36_962_304, "with the stems shown"),
            "[9.5s] console.info: [app] separator: memory: page wasm 37 MB (36962304 bytes) with the stems shown"
        );
    }

    #[test]
    fn the_bytes_of_a_page_memory_line_are_the_value_in_brackets() {
        assert_eq!(
            page_memory_line_bytes(&page_line(
                9.5,
                "separator",
                36_962_304,
                "with the stems shown"
            )),
            Some(36_962_304)
        );
        assert_eq!(
            page_memory_line_bytes(&page_line(1.0, "decoder", 15_466_496, "as the open starts")),
            Some(15_466_496)
        );
        // The form of before step 10 of M5 has no bytes.
        assert_eq!(
            page_memory_line_bytes(
                "[9.5s] console.info: separator: memory: page wasm 37 MB with the stems shown"
            ),
            None
        );
        // The lines of the workers are not the page's, and nor is a line of
        // `e2e capture`.
        for line in [
            "separator: memory: worker wasm 57 MB at the separation's start",
            "decoder: memory: decoder wasm 6 MB at the start of the decode request",
            "capture: page wasm 15466496 bytes at the first sound, 15532032 bytes at the stop",
            "separator: memory: page wasm 37 MB as x, worker wasm 5 MB (9 bytes)",
            "separator: memory: page wasm 37 MB (many bytes) with the stems shown",
            "separator: memory: page wasm  MB (5 bytes) with the stems shown",
            "separator: memory: page wasm 37 MB (-5 bytes) with the stems shown",
            "separator: memory: page wasm 37 MB (+5 bytes) with the stems shown",
            "separator: memory: page wasm 37 MB ( bytes) with the stems shown",
            "separator: memory: page wasm 4295 MB (4294967296 bytes) as x",
            "",
        ] {
            assert_eq!(page_memory_line_bytes(line), None, "{line}");
        }
    }

    #[test]
    fn the_page_does_not_grow_with_the_song_to_the_stems_shown() {
        let log = |starts: i64, shown: i64| {
            vec![
                page_line(1.0, "separator", starts, "as the separation starts"),
                page_line(9.0, "separator", shown - 65_536, "as the separation ends"),
                page_line(9.5, "separator", shown, "with the stems shown"),
            ]
        };
        let short = page_growth(&log(15_466_496, 36_962_304));
        let long = page_growth(&log(15_269_888, 37_027_840));
        assert_eq!((short, long), (Some(21_495_808), Some(21_757_952)));
        assert!(page_song_growth_check(short, short).0, "the same growth");
        assert!(
            page_song_growth_check(short, long).0,
            "the measured growths"
        );
        let at_most = short.map(|s| s + PAGE_SONG_GROWTH_BYTES);
        assert!(page_song_growth_check(short, at_most).0, "at the limit");
        assert!(
            !page_song_growth_check(short, at_most.map(|l| l + 1)).0,
            "one byte over the limit"
        );
        // The largest measured difference, and the taken noise.
        assert_eq!(PAGE_SONG_GROWTH_BYTES - 262_144, 23 * 65_536);
        assert!(page_song_growth_check(Some(21_299_200), Some(21_757_952)).0);
        assert!(page_song_growth_check(Some(21_757_952), Some(21_299_200)).0);
        // 3 minutes more of a growth of 0.6 MB a minute.
        assert!(!page_song_growth_check(short, short.map(|s| s + 1_800_000)).0);
        // 3 minutes more of one mono 16-bit lane.
        let lane = 3 * 60 * 44_100 * 2;
        assert!(!page_song_growth_check(short, short.map(|s| s + lane)).0);
        // The read-back of the stems of 4 minutes: about 600 MB more.
        let read_back = page_growth(&log(15_269_888, 637_027_840));
        assert!(!page_song_growth_check(short, read_back).0);
        assert!(!page_song_growth_check(None, long).0);
        assert!(!page_song_growth_check(short, None).0);
        assert_eq!(
            page_song_growth_check(short, long).1,
            format!(
                "the page grows by Some(21757952) bytes from the separation's start to the stems shown for the long song, and by Some(21495808) bytes for the short one: at most {PAGE_SONG_GROWTH_BYTES} bytes more"
            )
        );
    }

    #[test]
    fn the_page_growth_to_the_stems_shown_has_a_fixed_bound() {
        assert!(page_growth_check(Some(0)).0);
        // The smallest and the largest growth of the taken noise.
        let (least, most) = (21_299_200, 21_757_952);
        assert!(page_growth_check(Some(least)).0);
        assert!(page_growth_check(Some(most)).0);
        assert_eq!(PAGE_GROWTH_BYTES - most, 23 * 65_536, "the headroom");
        assert!(page_growth_check(Some(PAGE_GROWTH_BYTES)).0, "at the limit");
        assert!(!page_growth_check(Some(PAGE_GROWTH_BYTES + 1)).0);
        // A second read-ahead buffer of the smallest size, that of one f32
        // lane: on the smallest growth, and with the 2,031,616 bytes more
        // of free heap of the page of before M4.
        let buffer = 24 * 262_144;
        assert!(!page_growth_check(Some(least + buffer)).0);
        assert!(!page_growth_check(Some(least + buffer - 2_031_616)).0);
        // A fixed growth of the old headroom plus one page.
        assert!(!page_growth_check(Some(most + 24 * 65_536)).0);
        // The two growths of the faulty page.
        assert!(!page_growth_check(Some(27_721_728)).0);
        assert!(!page_growth_check(Some(27_983_872)).0);
        assert!(!page_growth_check(None).0, "no lines");
        assert_eq!(
            page_growth_check(Some(21_495_808)).1,
            format!(
                "the page grew by Some(21495808) bytes from the separation's start to the stems shown, at most {PAGE_GROWTH_BYTES} bytes"
            )
        );
    }

    #[test]
    fn memory_budget_waits_for_the_stems_shown() {
        assert!(separation_shown(
            "[9.5s] console.info: separator: memory: page wasm 900 MB (900000000 bytes) with the stems shown"
        ));
        assert!(separation_shown("[9.5s] console.error: something broke"));
        assert!(!separation_shown(
            "[9.0s] console.info: separator: memory: page wasm 302 MB (302000000 bytes) as the separation ends"
        ));
    }

    /// The page's and the worker's lines of one separation on the storage
    /// path, in their real order: the worker's end line comes before the
    /// page's.
    fn separation_log() -> Vec<String> {
        [
            "[1.0s] console.info: separator: memory: page wasm 290 MB (290000000 bytes) before the mix is written",
            "[2.0s] console.info: separator: separating on the storage path",
            "[2.0s] console.info: separator: memory: page wasm 300 MB (300000000 bytes) as the separation starts",
            "[2.1s] console.info: separator: memory: worker wasm 57 MB at the separation's start",
            "[3.0s] console.info: separator: chunk 1/6: 0.3 s; memory: worker wasm 58 MB, model on the GPU 699 MB (f32 weights)",
            "[8.9s] console.info: separator: memory: worker wasm 60 MB at the separation's end",
            "[9.0s] console.info: separator: memory: page wasm 302 MB (302000000 bytes) as the separation ends",
            "[9.5s] console.info: separator: memory: page wasm 900 MB (900000000 bytes) with the stems shown",
        ]
        .map(String::from)
        .to_vec()
    }

    #[test]
    fn the_worker_growth_is_its_end_less_its_start() {
        let log = separation_log();
        assert_eq!(worker_growth(&log), Some(3.0));
        assert_eq!(
            page_growth(&log),
            Some(610_000_000),
            "from before the mix write"
        );
        assert_eq!(worker_growth(&log[4..]), None, "no start");
        assert_eq!(worker_growth(&log[..5]), None, "no end");
        let pages: Vec<String> = log
            .iter()
            .filter(|l| l.contains("page wasm"))
            .cloned()
            .collect();
        assert_eq!(
            worker_growth(&pages),
            None,
            "the page's lines are not the worker's"
        );
        let workers: Vec<String> = log
            .iter()
            .filter(|l| l.contains("worker wasm"))
            .cloned()
            .collect();
        assert_eq!(
            page_growth(&workers),
            None,
            "the worker's lines are not the page's"
        );
    }

    #[test]
    fn a_fallback_to_the_memory_path_fails_the_checks() {
        let log = separation_log();
        let (ok, what) = no_fallback_check(&log);
        assert!(ok, "{what}");
        for line in [
            "[2.0s] console.info: separator: separating on the memory path",
            "[5.0s] console.warn: separator: browser storage failed: NotReadableError: the mix file could not be read",
        ] {
            let mut with = log.clone();
            with.insert(5, line.to_string());
            let (ok, what) = no_fallback_check(&with);
            assert!(!ok, "{line}");
            assert!(what.contains(line), "{what}");
        }
    }

    /// Finding 1-9 of review round 1 of the peaks fallback follow-up: the
    /// app's `suspended_line` makes its text with a `format!` that starts
    /// with [`SUSPENDED_GRAPHS_LINE`].  So a change of the app's text fails
    /// here, and not only in a run with the model.
    #[test]
    fn the_suspended_graphs_line_is_the_text_of_the_app() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../app/src/listen.rs");
        let source = std::fs::read_to_string(path).expect("app/src/listen.rs");
        let start = source
            .find("pub fn suspended_line(")
            .expect("the app has suspended_line");
        let body = &source[start..];
        let body = &body[..body.find("\n}\n").expect("the end of the function")];
        let text = format!("format!(\"{SUSPENDED_GRAPHS_LINE}");
        assert!(
            body.contains(&text),
            "suspended_line has no {text:?}: {body}"
        );
    }

    /// The check of the suspended graphs passes a log with no such line.
    /// It fails the line of the separator and the line of a growing song,
    /// and names the line.
    #[test]
    fn a_line_of_suspended_graphs_fails_its_check() {
        let log = separation_log();
        let (ok, what) = no_suspended_graphs_check(&log);
        assert!(ok, "{what}");
        for prefix in ["separator", "listen"] {
            let line = format!(
                "[5.0s] console.info: [app::separator] app/src/separator.rs:440: {prefix}: \
                 the stem graphs are suspended until this job ends: no peaks field"
            );
            let mut with = log.clone();
            with.insert(5, line.clone());
            let (ok, what) = no_suspended_graphs_check(&with);
            assert!(!ok, "{prefix}: {what}");
            assert!(what.contains(&line), "the check names its line: {what}");
        }
    }

    /// Test 30 of M5 of graphs-while-live: the separator's line of the stem
    /// lanes passes only before the end of the separation, and only as
    /// the waveforms of its stored frames.
    #[test]
    fn the_line_of_the_stem_lanes_must_come_before_the_end_of_the_separation() {
        let line = |stored: u32, columns: u32, peak: &str| {
            let lanes: Vec<String> = stem_protocol::STEMS
                .iter()
                .map(|name| format!("{name} {columns} (peak {peak})"))
                .collect();
            format!(
                "[5.0s] console.info: [app::separator] app/src/separator.rs:440: separator: \
                 the stem lanes at {stored} stored frames have columns of 256 frames: {}",
                lanes.join(", ")
            )
        };
        let good = line(16_384, 64, "0.250");
        let log = separation_log();
        assert!(log[6].contains(SEPARATION_END_LINE), "the end is line 6");
        let with = |lines: &[(usize, &String)]| {
            let mut log = log.clone();
            for (at, line) in lines.iter().rev() {
                log.insert(*at, line.to_string());
            }
            log
        };
        let check = |log: &[String]| stem_waves_before_the_end_check(log, 88_200);

        let (ok, what) = check(&with(&[(5, &good)]));
        assert!(ok, "{what}");
        assert!(what.contains(&good), "the check names its line: {what}");
        let later = line(32_768, 128, "0.250");
        let (ok, what) = check(&with(&[(5, &good), (7, &later)]));
        assert!(ok, "the first line counts: {what}");

        let bad = [
            (with(&[(7, &good)]), "the line after the end"),
            (log.clone(), "no line"),
            (
                with(&[(5, &good)])
                    .into_iter()
                    .filter(|l| !l.contains(SEPARATION_END_LINE))
                    .collect(),
                "no end of the separation",
            ),
            (
                with(&[(5, &line(16_384, 64, "0.000"))]),
                "each stem is silent",
            ),
            (with(&[(5, &line(16_384, 0, "0.250"))]), "no column"),
            (
                with(&[(4, &line(16_384, 0, "0.250")), (5, &good)]),
                "the first line has no column",
            ),
            (
                with(&[(5, &good.replace("separator: the", "listen: the"))]),
                "the line of a growing song",
            ),
            (
                with(&[(5, &line(88_200, 345, "0.250"))]),
                "a first line of the whole song",
            ),
        ];
        for (log, why) in bad {
            let (ok, what) = check(&log);
            assert!(!ok, "{why}: {what}");
        }
    }

    /// The page's and the decode worker's lines of one open of a song
    /// (D12 of M5), in their real order.
    fn open_log() -> Vec<String> {
        [
            "[1.0s] console.info: [app] decoder: memory: page wasm 8 MB (8000000 bytes) as the open starts",
            "[1.1s] console.info: [app::decoder::client] decoder: memory: decoder wasm 6 MB at the start of the decode request",
            "[2.0s] console.info: [app::decoder::client] decoder: memory: decoder wasm 7 MB at the end of the decode request",
            "[2.1s] console.info: [app] decoder: memory: page wasm 9 MB (9000000 bytes) as the decode ends",
            "[2.2s] console.info: [app] song kept in browser storage as session 1",
        ]
        .map(String::from)
        .to_vec()
    }

    #[test]
    fn the_open_growths_are_the_end_less_the_start() {
        let log = open_log();
        assert_eq!(open_page_growth(&log), Some(1.0));
        assert_eq!(decoder_growth(&log), Some(1.0));
        assert_eq!(open_page_growth(&log[1..]), None, "no start");
        assert_eq!(open_page_growth(&log[..3]), None, "no end");
        assert_eq!(decoder_growth(&log[2..]), None, "no start");
        assert_eq!(decoder_growth(&log[..2]), None, "no end");
        let separation = separation_log();
        assert_eq!(
            open_page_growth(&separation),
            None,
            "a separation is no open"
        );
        assert_eq!(
            decoder_growth(&separation),
            None,
            "the stem worker is not the decode worker"
        );
        assert!(open_on_the_worker_check(&log).0, "the worker decoded it");
        let mut on_the_page = log.clone();
        on_the_page.insert(
            3,
            "[2.05s] console.info: [app] decoder: decoding on the page".into(),
        );
        assert!(
            !open_on_the_worker_check(&on_the_page).0,
            "the page decoded it"
        );
        assert!(open_growth_check("page", Some(4.0)).0, "at the limit");
        assert!(!open_growth_check("page", Some(4.5)).0);
        assert!(!open_growth_check("decode worker", None).0, "no lines");
        assert_eq!(
            open_growth_check("decode worker", Some(1.0)).1,
            "the decode worker grew by Some(1.0) MB from the open's start to the decode's end, at most 4 MB"
        );
    }

    #[test]
    fn a_mix_write_fails_the_check() {
        let (ok, what) = no_mix_write_check(&open_log());
        assert!(ok, "{what}");
        let (ok, what) = no_mix_write_check(&separation_log());
        assert!(!ok && what.contains("before the mix is written"), "{what}");
    }

    #[test]
    fn the_page_growth_is_the_stems_shown_less_the_start() {
        let log: Vec<String> = [
            "[1.0s] console.info: separator: memory: page wasm 300 MB (300000000 bytes) as the separation starts",
            "[9.0s] console.info: separator: memory: page wasm 302 MB (302000000 bytes) as the separation ends",
            "[9.5s] console.info: separator: memory: page wasm 900 MB (900000000 bytes) with the stems shown",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            page_growth(&log),
            Some(600_000_000),
            "no mix write: from the start"
        );
        assert_eq!(page_growth(&log[1..]), None, "no start");
        assert_eq!(page_growth(&log[..2]), None, "no stems shown");
    }

    #[test]
    fn sha256_matches_the_standard_vectors() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn floats_come_back_from_base64_as_sent() {
        // 1.0 and -0.5 as little-endian f32: 00 00 80 3f, 00 00 00 bf.
        assert_eq!(floats_from_base64("AACAPwAAAL8=").unwrap(), [1.0, -0.5]);
        assert!(floats_from_base64("AACA").is_err(), "3 bytes");
    }

    #[test]
    fn the_flac_clip_decodes_to_its_samples() {
        let left: Vec<f32> = (0..9_000).map(|i| 0.5 * (0.01 * i as f32).sin()).collect();
        let right: Vec<f32> = left.iter().map(|x| -x).collect();
        let bytes = flac_16(&left, &right, 96_000).unwrap();
        let audio = engine::decode_bytes(bytes, Some("flac")).unwrap();
        assert_eq!(audio.sample_rate, 96_000);
        for (got, want) in audio.channels.iter().zip([&left, &right]) {
            assert_eq!(got.len(), want.len());
            for (g, w) in got.iter().zip(want.iter()) {
                assert!((g - w).abs() <= 0.5 / 32_768.0 + 1e-7, "{g} for {w}");
            }
        }
    }

    /// The reply of a real run (`target/e2e/flac/flac.log`, 2026-10-25).
    fn real_reply() -> serde_json::Value {
        json!({"head": "fLaC", "media": "audio/flac", "ms": 11293, "name": "tone.flac", "size": 8460848})
    }

    fn passes(r: &serde_json::Value) -> Vec<bool> {
        flac_checks(r, 300).map(|(ok, _)| ok).to_vec()
    }

    #[test]
    fn the_flac_checks_pass_a_real_reply_and_fail_wrong_ones() {
        assert_eq!(passes(&real_reply()), [true; 5]);
        let wrong = |field: &str, value: serde_json::Value, check: usize| {
            let mut r = real_reply();
            r[field] = value;
            let mut want = [true; 5];
            want[check] = false;
            assert_eq!(passes(&r), want, "{field}");
        };
        wrong("error", json!("FLAC encoder: no"), 0);
        wrong("name", json!("stem.flac"), 1);
        wrong("media", json!(""), 2);
        wrong("head", json!("RIFF"), 3);
        // 300 s of 44.1 kHz 16-bit stereo is 52,920,000 bytes.
        wrong("size", json!(52_920_000), 4);
        wrong("size", json!(60_000_000), 4);
        let mut r = real_reply();
        r["size"] = json!(52_919_999);
        assert_eq!(passes(&r), [true; 5]);
        assert!(
            flac_checks(&real_reply(), 300)[4]
                .1
                .contains("52920000 bytes")
        );
    }

    fn stored_reply() -> serde_json::Value {
        json!({"type": "flac", "name": "tone.flac", "path": FLAC_OUT, "head": "fLaC",
            "size": 8460848, "sha256": "abc=", "wav_left": false, "ms": 9000})
    }

    #[test]
    fn the_stored_flac_checks_pass_a_good_reply_and_fail_wrong_ones() {
        let arrays = json!({"sha256": "abc="});
        let passes =
            |s: &serde_json::Value| stored_flac_checks(s, &arrays).map(|(ok, _)| ok).to_vec();
        assert_eq!(passes(&stored_reply()), [true; 5]);
        let wrong = |field: &str, value: serde_json::Value, check: usize| {
            let mut s = stored_reply();
            s[field] = value;
            let mut want = [true; 5];
            want[check] = false;
            assert_eq!(passes(&s), want, "{field}");
        };
        wrong("type", json!("error"), 0);
        wrong("error", json!("wav must be a file in saves/"), 0);
        wrong("failed", json!("QuotaExceededError"), 0);
        wrong("path", json!("saves/other.flac"), 1);
        wrong("name", json!("stem.flac"), 1);
        wrong("head", json!("RIFF"), 2);
        wrong("sha256", json!("abd="), 3);
        wrong("sha256", serde_json::Value::Null, 3);
        wrong("wav_left", json!(true), 4);
    }

    use super::*;

    fn lines(v: &[&str]) -> Vec<String> {
        v.iter().map(|l| l.to_string()).collect()
    }

    /// A query without `weights=f16` asks nothing.  With it, the start-up
    /// line must be there, with no line of a failed f16 check or of
    /// weights kept f32, and for the self-test a memory line of f16 weight
    /// matrices.
    #[test]
    fn an_f16_run_needs_the_start_up_line_and_f16_weights() {
        let passed = "console.log: stem-worker: f16 weights: the start-up check passed";
        let f16_memory = "console.log: stem-worker: memory: worker wasm 40 MB, model on the GPU 350 MB (f16 weight matrices)";
        let f32_memory = "console.log: stem-worker: memory: worker wasm 40 MB, model on the GPU 699 MB (f32 weights)";
        assert!(f16_problems("bench&mm=s64", &[], true).is_empty());
        assert!(f16_problems("bench&weights=f16", &lines(&[passed]), false).is_empty());
        assert!(
            f16_problems(
                "selftest=stages&weights=f16",
                &lines(&[passed, f16_memory]),
                true
            )
            .is_empty()
        );
        assert_eq!(
            f16_problems("bench&weights=f16", &[], false),
            ["no line `f16 weights: the start-up check passed`"]
        );
        let failed = "console.log: stem-worker: f16 weights: the f16 variant of matmul kernel s64 does not give its f32 output on this GPU (case 4: 4690 of 4690 values differ, the largest by 6e-5); weights stay f32";
        assert_eq!(
            f16_problems("bench&weights=f16", &lines(&[failed]), false),
            [
                "no line `f16 weights: the start-up check passed`",
                "a line says the weights stay f32"
            ]
        );
        assert_eq!(
            f16_problems(
                "selftest=stages&weights=f16",
                &lines(&[passed, f32_memory]),
                true
            ),
            ["the memory line does not name f16 weight matrices"]
        );
        assert_eq!(
            f16_problems("selftest=stages&weights=f16", &lines(&[passed]), true),
            ["the memory line does not name f16 weight matrices"]
        );
        assert_eq!(
            f16_problems(
                "selftest=stages&weights=f16",
                &lines(&[passed, f16_memory, f32_memory]),
                true
            ),
            ["the memory line does not name f16 weight matrices"]
        );
        assert!(f16_problems("weights=f16x", &[], true).is_empty());
        assert_eq!(
            f16_problems("?weights=f16", &[], false),
            ["no line `f16 weights: the start-up check passed`"]
        );
    }

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    /// `--chrome-arg` goes to Chrome after the arguments of the scenario.
    /// Chrome reads only one `--disable-features`, so a given one and that
    /// of the capture scenarios become one switch.
    #[test]
    fn a_chrome_arg_reaches_chrome_with_one_disable_features() {
        let o = Opts::parse(&args(
            "capture --browser chrome --chrome-arg --disable-features=A,B --chrome-arg --mute-audio",
        ))
        .unwrap();
        let fake = capture::fake_device_args(Path::new("/x/mix.wav"));
        let scenario: Vec<&str> = fake.iter().map(String::as_str).collect();
        assert_eq!(
            session_args(&o, &scenario, false),
            [
                "--autoplay-policy=no-user-gesture-required",
                "--use-fake-device-for-media-stream",
                "--use-fake-ui-for-media-stream",
                "--disable-features=AudioServiceOutOfProcess,A,B",
                "--use-file-for-fake-audio-capture=/x/mix.wav",
                "--headless=new",
                "--enable-unsafe-swiftshader",
                "--window-size=1100,700",
                "--mute-audio",
            ]
        );
        assert_eq!(
            session_args(&o, &[], true),
            [
                "--headless=new",
                "--enable-unsafe-swiftshader",
                "--disable-features=A,B",
                "--mute-audio",
            ]
        );
        let none = Opts::parse(&args("smoke --browser chrome --headed")).unwrap();
        assert_eq!(
            session_args(&none, &[], true),
            ["--enable-unsafe-swiftshader"]
        );
    }

    /// Chrome reads only one `--enable-features` too, so a given one and
    /// that of `--swiftshader` become one switch.
    #[test]
    fn a_chrome_arg_reaches_chrome_with_one_enable_features() {
        let o = Opts::parse(&args(
            "smoke --browser chrome --swiftshader --headed --chrome-arg --enable-features=A,B --chrome-arg --disable-features=C",
        ))
        .unwrap();
        let mut want = SWIFTSHADER.map(str::to_string);
        want[1] = "--enable-features=Vulkan,A,B".into();
        let rest = ["--enable-unsafe-swiftshader", "--disable-features=C"].map(str::to_string);
        assert_eq!(session_args(&o, &[], true), [&want[..], &rest[..]].concat());
    }

    #[test]
    fn a_chrome_arg_needs_chrome() {
        let error = Opts::parse(&args("smoke --browser safari --chrome-arg --mute-audio"))
            .err()
            .map(|e| e.to_string());
        assert_eq!(
            error.as_deref(),
            Some("--chrome-arg needs --browser chrome")
        );
        assert!(Opts::parse(&args("smoke --chrome-arg")).is_err());
    }

    /// `e2e touch` refuses Safari as it parses its options, before the
    /// check of a locked screen and the `caffeinate` of a Safari run.
    #[test]
    fn touch_refuses_safari_as_it_parses() {
        let error = Opts::parse(&args("touch --browser safari"))
            .err()
            .expect("e2e touch refuses Safari");
        assert!(
            format!("{error:#}").contains("e2e touch needs Chrome"),
            "{error:#}"
        );
        assert!(Opts::parse(&args("touch --browser chrome")).is_ok());
        assert!(Opts::parse(&args("smoke --browser safari")).is_ok());
    }

    #[test]
    fn parses_scenario_and_options() {
        let o = Opts::parse(&args(
            "smoke --browser chrome --play-x 512.5 --out /tmp/x --download",
        ))
        .unwrap();
        assert_eq!(o.scenario, "smoke");
        assert_eq!(o.browser, Browser::Chrome);
        assert_eq!(o.play_x, 512.5);
        assert_eq!(o.out, PathBuf::from("/tmp/x"));
        assert!(o.download);
        let d = Opts::parse(&args("bench")).unwrap();
        assert_eq!(d.out, crate::workspace_root().join("target/e2e/bench"));
        assert_eq!(d.dist, crate::workspace_root().join("app/dist"));
        assert!(Opts::parse(&args("--browser chrome")).is_err());
        assert!(Opts::parse(&args("smoke --play-x")).is_err());
        assert!(Opts::parse(&args("smoke --frobnicate")).is_err());
        let c = Opts::parse(&args("perf --base-dist /tmp/base --runs 8")).unwrap();
        assert_eq!(c.base_dist, Some(PathBuf::from("/tmp/base")));
        assert_eq!(c.runs, 8);
        assert_eq!(d.base_dist, None);
        assert!(Opts::parse(&args("perf --base-dist")).is_err());
        let h = Opts::parse(&args(
            "perf --base-dist /tmp/base --head-query attn=freq --query mm=v64,v64",
        ))
        .map(|o| (o.head_query, o.query))
        .map_err(|e| e.to_string());
        assert_eq!(h, Ok((Some("attn=freq".into()), Some("mm=v64,v64".into()))));
        assert_eq!(d.head_query, None);
        assert!(Opts::parse(&args("perf --head-query")).is_err());
    }

    #[test]
    fn missing_parts_gives_each_part_the_text_lacks() {
        let wanted = ["the fetch of ", "; storage {"];
        assert_eq!(
            missing_parts("error: the fetch of /lloyd.wav: x; storage {}", &wanted),
            Vec::<&str>::new()
        );
        assert_eq!(
            missing_parts(
                "error: the fetch of /lloyd.wav: x; storage TypeError",
                &wanted
            ),
            ["; storage {"]
        );
        assert_eq!(
            missing_parts("error: the body of /lloyd.wav: x; storage {}", &wanted),
            ["the fetch of "]
        );
        assert_eq!(missing_parts("acme", &wanted), wanted);
    }

    #[test]
    fn page_errors_include_the_apps_log_errors() {
        let log: Vec<String> = [
            "console.info: fine",
            "console.warn: [eframe] SetTheme not implemented",
            "console.warn: ERROR: [app] failed to start eframe",
            "console.error: boom",
            "PAGE ERROR: x is not defined",
        ]
        .map(str::to_string)
        .to_vec();
        assert_eq!(page_errors(&log), log[2..]);
    }

    /// Asserts that `CompareSites::start`, with the options of `perf
    /// --dist /tmp/head/dist --base-dist /tmp/base/dist` and a start that
    /// gives each folder it is given:
    /// * starts the base folder, then the head folder;
    /// * gives the base folder's site for `Side::Base`, and the head
    ///   folder's site for `Side::Head`.
    #[test]
    fn each_side_of_a_comparison_runs_its_own_page() {
        let o = Opts::parse(&args(
            "perf --dist /tmp/head/dist --base-dist /tmp/base/dist",
        ))
        .expect("options");
        let mut started = Vec::new();
        let sites = CompareSites::start(&o, |dist| {
            started.push(dist.to_path_buf());
            Ok(dist.to_path_buf())
        })
        .expect("sites");
        let (base, head) = (
            PathBuf::from("/tmp/base/dist"),
            PathBuf::from("/tmp/head/dist"),
        );
        assert_eq!(started, [base.clone(), head.clone()]);
        assert_eq!(*sites.of(perf::Side::Base), base);
        assert_eq!(*sites.of(perf::Side::Head), head);
    }

    /// Asserts that `CompareSites::start`, with the options of `perf
    /// --base-dist /tmp/base/dist --query mm=v64k8,v64k8&attn=fused
    /// --head-query attn=freq`, gives the base `--query` and the head
    /// `--query` with `attn=freq`, alone and as the pair (base, head) that
    /// `perf_compare` gives `run_comparison`.
    #[test]
    fn each_side_of_a_comparison_runs_its_own_query() {
        let o = Opts::parse(&args(
            "perf --base-dist /tmp/base/dist --query mm=v64k8,v64k8&attn=fused --head-query attn=freq",
        ))
        .expect("options");
        let sites = CompareSites::start(&o, |dist| Ok(dist.to_path_buf())).expect("sites");
        assert_eq!(sites.query(perf::Side::Base), "mm=v64k8,v64k8&attn=fused");
        assert_eq!(sites.query(perf::Side::Head), "mm=v64k8,v64k8&attn=freq");
        assert_eq!(
            sites.queries(),
            ["mm=v64k8,v64k8&attn=fused", "mm=v64k8,v64k8&attn=freq"]
        );
    }

    /// Asserts that `stored_stems_attn` gives `split` with no `--query` and
    /// with a query with no `attn`, and the value of `attn` otherwise
    /// (`attn=fused`, `mm=s64&attn=freq`, `?attn=fused`).
    #[test]
    fn stored_stems_takes_attn_from_the_query() {
        assert_eq!(stored_stems_attn(None), "split");
        assert_eq!(stored_stems_attn(Some("mm=v64")), "split");
        assert_eq!(stored_stems_attn(Some("attn=fused")), "fused");
        assert_eq!(stored_stems_attn(Some("mm=s64&attn=freq")), "freq");
        assert_eq!(stored_stems_attn(Some("?attn=fused")), "fused");
    }

    /// Asserts that `stored_stems_attention_problem` passes a model reply
    /// that names the asked policy (`fused`, `vfused`), and fails one that
    /// names another (`split` when `fused` was asked) or none, with a
    /// reason that names both.  `auto` passes any policy.
    #[test]
    fn stored_stems_checks_the_workers_policy() {
        let reply = |attn: &str| {
            format!(
                "model loaded in 0.4 s (apple metal-3, fallback adapter no; own WGSL kernels; matmul s64, checked OK: i64 s64; attention {attn}, fused attention checked OK, vfused checked OK)"
            )
        };
        assert_eq!(
            stored_stems_attention_problem(&reply("fused"), "fused"),
            None
        );
        assert_eq!(
            stored_stems_attention_problem(&reply("vfused"), "vfused"),
            None
        );
        let problem = stored_stems_attention_problem(&reply("split"), "fused").unwrap_or_default();
        assert!(
            problem.contains("fused") && problem.contains("split"),
            "{problem:?}"
        );
        assert!(stored_stems_attention_problem("model loaded", "split").is_some());
        assert_eq!(
            stored_stems_attention_problem(&reply("vfused"), "auto"),
            None
        );
    }

    /// Asserts that the page script of `stored-stems` takes `attn` from its
    /// arguments, not a fixed `attn: 'split'` (the defect of `a058eb6`).
    #[test]
    fn the_stored_stems_script_takes_its_attn() {
        let source = include_str!("e2e.rs");
        let fixed = ["attn: 'split'", ", chunk: 16384"].concat();
        assert!(!source.contains(&fixed), "a fixed attn in the script");
        let taken = ["{ mm: 's64', attn", ", chunk: 16384"].concat();
        assert!(source.contains(&taken), "the script takes attn");
        let args = ["const [model, session, names, attn]", " = args;"].concat();
        assert!(source.contains(&args), "the script reads attn");
    }

    /// Asserts that `selftest_query`:
    /// * gives `selftest=stages&step_limit=600&mm=s64` with no `--query`;
    /// * puts `selftest=stages&` before, and `&step_limit=600` after, a
    ///   `--query` with no `selftest` key and no `step_limit` (`mm=v64k8`,
    ///   `?mm=v64k8&weights=f16`, and `mm=i64&step_limit=`);
    /// * adds `&step_limit=600` to a `--query` with a `selftest` key and no
    ///   `step_limit` key (`selftest=stages`, and `mm=i64&selftest=full`);
    /// * keeps a `--query` with both keys as it is
    ///   (`selftest=stages&step_limit=60`), and puts only `selftest=stages&`
    ///   before one with `step_limit` alone (`step_limit=60&mm=i64`);
    /// * adds `&step_limit=600` when `step_limit` has no number
    ///   (`selftest=stages&step_limit`, `selftest=stages&step_limit=`).
    #[test]
    fn a_selftest_query_always_asks_for_the_self_test() {
        assert_eq!(
            selftest_query(None),
            "selftest=stages&step_limit=600&mm=s64"
        );
        assert_eq!(
            selftest_query(Some("mm=v64k8")),
            "selftest=stages&mm=v64k8&step_limit=600"
        );
        assert_eq!(
            selftest_query(Some("?mm=v64k8&weights=f16")),
            "selftest=stages&mm=v64k8&weights=f16&step_limit=600"
        );
        assert_eq!(
            selftest_query(Some("selftest=stages")),
            "selftest=stages&step_limit=600"
        );
        assert_eq!(
            selftest_query(Some("mm=i64&selftest=full")),
            "mm=i64&selftest=full&step_limit=600"
        );
        assert_eq!(
            selftest_query(Some("selftest=stages&step_limit=60")),
            "selftest=stages&step_limit=60"
        );
        assert_eq!(
            selftest_query(Some("step_limit=60&mm=i64")),
            "selftest=stages&step_limit=60&mm=i64"
        );
        assert_eq!(
            selftest_query(Some("mm=i64&step_limit=")),
            "selftest=stages&mm=i64&step_limit=&step_limit=600"
        );
        assert_eq!(
            selftest_query(Some("selftest=stages&step_limit")),
            "selftest=stages&step_limit&step_limit=600"
        );
        assert_eq!(
            selftest_query(Some("selftest=stages&step_limit=abc")),
            "selftest=stages&step_limit=abc&step_limit=600"
        );
        assert_eq!(
            selftest_query(Some("selftest=stages&step_limit=")),
            "selftest=stages&step_limit=&step_limit=600"
        );
    }

    /// Findings 1-29 and 1-72 of review round 1 of M5: a wait ends on its
    /// line or on a page error, not only on a line that is both.
    #[test]
    fn a_wait_ends_on_its_line_or_a_page_error() {
        let want = "song kept in browser storage as session";
        assert!(holds_or_error(
            "song kept in browser storage as session 1",
            want
        ));
        assert!(holds_or_error("PAGE ERROR: x is not defined", want));
        assert!(!holds_or_error("console.info: fine", want));
    }

    /// The worker's lines of one separation of 6 chunks, with f16
    /// weights: `wasm[k]` after chunk k + 1, then at the end.
    fn chunk_log(wasm: &[f64], end: f64) -> Vec<String> {
        let mut log = vec![
            "[0.0s] separator: memory: worker wasm 30 MB at the separation's start".to_string(),
            "[0.1s] separator: separating 6 chunks; memory: worker wasm 58 MB, model on the GPU 350 MB (f16 weight matrices), chunk buffers 322 MB, GPU buffers live 673 MB".to_string(),
        ];
        for (k, mb) in wasm.iter().enumerate() {
            log.push(format!(
                "[{}.0s] separator: chunk {}/6: 4.7 s; so far 1022 GPU steps, 1.36 TFLOP/s; memory: worker wasm {mb} MB, model on the GPU 350 MB (f16 weight matrices), chunk buffers 322 MB, GPU buffers live 673 MB",
                k + 1,
                k + 1
            ));
            log.push(format!(
                "[{}.1s] separator: chunk {}/6 after 4.7 s",
                k + 1,
                k + 1
            ));
        }
        log.push(format!(
            "[9.0s] separator: memory: worker wasm {end} MB at the separation's end"
        ));
        log
    }

    /// Check 1 of M1: flat after the warm-up, from chunk 2's line on.
    #[test]
    fn the_worker_must_stay_flat_after_the_warm_up() {
        let flat = chunk_log(&[92.0, 125.0, 125.0, 125.0, 125.0, 125.0], 125.0);
        let (ok, what) = flat_after_warm_up_check(&flat);
        assert!(ok, "flat figures pass: {what}");
        let at_most = chunk_log(&[92.0, 125.0, 125.0, 129.0, 125.0, 125.0], 129.0);
        assert!(flat_after_warm_up_check(&at_most).0, "4 MB passes");
        let rise = chunk_log(&[92.0, 125.0, 125.0, 125.0, 129.1, 129.1], 129.1);
        let (ok, what) = flat_after_warm_up_check(&rise);
        assert!(!ok, "a rise of 4.1 MB at chunk 5 fails: {what}");
        let end = chunk_log(&[92.0, 125.0, 125.0, 125.0, 125.0, 125.0], 129.1);
        assert!(!flat_after_warm_up_check(&end).0, "a rise at the end fails");
        let no_two: Vec<String> = flat
            .iter()
            .filter(|l| !l.contains("chunk 2/6:"))
            .cloned()
            .collect();
        let (ok, what) = flat_after_warm_up_check(&no_two);
        assert!(!ok, "no chunk 2 line fails: {what}");
        assert!(
            !flat_after_warm_up_check(&flat[..flat.len() - 1]).0,
            "no end line fails"
        );
        assert_eq!(
            chunk_done(&flat[1]),
            None,
            "the line of the job is no chunk line"
        );
        assert_eq!(chunk_done(&flat[4]), Some(2));
        assert_eq!(chunk_done("separator: chunk 12/48: 1.0 s"), Some(12));
        assert_eq!(
            chunk_done("chunk 2/six: worker wasm 9 MB"),
            None,
            "a total that is not a number"
        );
    }

    /// The verdict of `memory-budget` on its checks across the songs: Ok
    /// when each passes, else an error that names each failed check and
    /// no passed one.
    #[test]
    fn the_verdict_names_each_failed_check() {
        let pass = |what: &str| (true, what.to_string());
        let fail = |what: &str| (false, what.to_string());
        assert!(
            verdict(&[pass("shown"), pass("worker")]).is_ok(),
            "all pass"
        );
        let one = verdict(&[pass("shown"), fail("worker")]);
        assert!(one.is_err(), "one fails");
        let text = one.map_err(|e| e.to_string()).unwrap_err();
        assert!(text.contains("worker"), "it names the failed check: {text}");
        assert!(!text.contains("shown"), "it names no passed check: {text}");
        let both = verdict(&[fail("shown"), fail("worker")]).map_err(|e| e.to_string());
        assert_eq!(both, Err("memory-budget FAILED: shown; worker".to_string()));
    }

    /// Check 2 of M1: no growth with the song.
    #[test]
    fn the_long_song_must_not_grow_the_worker_more() {
        assert!(
            song_growth_check(Some(95.0), Some(95.0)).0,
            "equal growths pass"
        );
        assert!(
            song_growth_check(Some(95.0), Some(99.0)).0,
            "4 MB more passes"
        );
        let (ok, what) = song_growth_check(Some(95.0), Some(99.1));
        assert!(!ok, "4.1 MB more fails: {what}");
        assert!(
            !song_growth_check(None, Some(95.0)).0,
            "a missing growth fails"
        );
        assert!(
            !song_growth_check(Some(95.0), None).0,
            "a missing growth fails"
        );
    }

    /// Check 3 of M1.  It asserts:
    /// * the budget is the working set's peak plus the headroom;
    /// * a growth at the budget passes, and 0.1 MB over it fails;
    /// * the text names the peak's phase;
    /// * M6's measured growth (55 MB) with the taken noise (2.16 MB)
    ///   passes;
    /// * that growth with a lost cut 3 (9.44 MB) fails, also less the
    ///   taken noise;
    /// * no growth fails;
    /// * a query that sets the chunk or the overlap, or a log with f32
    ///   weights, is not checked; another query is checked.
    #[test]
    fn the_worker_growth_must_fit_the_working_set_budget() {
        let log = chunk_log(&[92.0, 125.0], 125.0);
        let peak = roformer::separate::working_set(roformer::CHUNK, roformer::OVERLAP);
        let budget = working_set_budget_mb();
        assert_eq!(
            budget,
            peak.peak().bytes() as f64 / 1e6 + WORKER_HEADROOM_MB
        );
        let (ok, what) = working_set_check(Some(budget), "", &log);
        assert_eq!(ok, Some(true), "growth at the budget passes: {what}");
        let (over, over_what) = working_set_check(Some(budget + 0.1), "x=1", &log);
        assert_eq!(over, Some(false), "0.1 MB over fails: {over_what}");
        assert!(what.contains("masks"), "it names the peak's phase: {what}");
        // The measured growth of Step 7 of M6, with the noise, passes.
        // The same growth with a lost cut 3 fails, also less the noise.
        let measured = 55.0;
        let (ok, what) = working_set_check(Some(measured + 2.16), "", &log);
        assert_eq!(
            ok,
            Some(true),
            "the measured growth with its noise passes: {what}"
        );
        let (ok, what) = working_set_check(Some(measured + 9.44), "", &log);
        assert_eq!(ok, Some(false), "a lost cut 3 fails: {what}");
        let (ok, what) = working_set_check(Some(measured + 9.44 - 2.16), "", &log);
        assert_eq!(ok, Some(false), "a lost cut 3 less the noise fails: {what}");
        assert_eq!(
            working_set_check(None, "", &log).0,
            Some(false),
            "no growth fails"
        );
        let (ok, what) =
            working_set_check(Some(budget + 50.0), "chunk=16384&overlap=1&mm=s64", &log);
        assert_eq!(ok, None, "a chunk in the query is not checked: {what}");
        assert_eq!(
            working_set_check(Some(budget + 50.0), "overlap=4", &log).0,
            None
        );
        assert_eq!(
            working_set_check(Some(budget + 0.1), "mm=v64&xchunk=1", &log).0,
            Some(false),
            "only a chunk or an overlap parameter is not checked"
        );
        let f32_log: Vec<String> = log
            .iter()
            .map(|l| l.replace("f16 weight matrices", "f32 weights"))
            .collect();
        let (ok, what) = working_set_check(Some(budget + 50.0), "", &f32_log);
        assert_eq!(ok, None, "f32 weights are not checked: {what}");
    }

    /// Check 4 of M1: the tab total under the iPhone's budget.  Since
    /// M5.1, it also counts the write worker's WebAssembly memory, which
    /// no log line gives ([`WRITE_WORKER_WASM_MB`]).  It counts the idle
    /// encode worker's too ([`ENCODE_WORKER_WASM_MB`]).
    #[test]
    fn the_tab_total_must_fit_the_budget() {
        let log = chunk_log(&[92.0, 125.0], 125.0);
        let peak = |gpu_live| MemoryPeak {
            page_wasm: 33.0,
            worker_wasm: 125.0,
            decoder_wasm: 6.0,
            gpu_live,
        };
        let (ok, what) = tab_total_check(Some(peak(776.35)), &log);
        assert_eq!(ok, Some(true), "943 passes: {what}");
        let (ok, what) = tab_total_check(Some(peak(776.45)), &log);
        assert_eq!(ok, Some(false), "943.1 fails: {what}");
        assert!(what.contains("write worker wasm 1.25"), "{what}");
        assert!(what.contains("encode worker wasm 1.38"), "{what}");
        assert_eq!(
            tab_total_check(None, &log).0,
            Some(false),
            "a missing part fails"
        );
        let f32_log: Vec<String> = log
            .iter()
            .map(|l| l.replace("f16 weight matrices", "f32 weights"))
            .collect();
        let (ok, what) = tab_total_check(Some(peak(979.0)), &f32_log);
        assert_eq!(ok, None, "f32 weights are not checked: {what}");
        assert!(what.contains("TD-63"), "{what}");
    }

    /// The peak of each part, from the worker's lines after the model
    /// loads and after each chunk, and the page's line at the end.
    #[test]
    fn the_memory_peak_takes_each_part_at_its_largest() {
        let log: Vec<String> = [
            "[1.0s] separator: memory: worker wasm 57 MB, model on the GPU 699 MB (f32 weights), GPU buffers live 699 MB",
            "[2.0s] separator: chunk 1/48: 9.9 s; memory: worker wasm 231 MB, model on the GPU 699 MB (f32 weights), chunk buffers 280 MB, GPU buffers live 979 MB",
            "[3.0s] separator: chunk 2/48: 9.8 s; memory: worker wasm 246 MB, model on the GPU 699 MB (f32 weights), chunk buffers 280 MB, GPU buffers live 979 MB",
            "[4.0s] song: opened at 44100 Hz (88200 frames)",
            "[5.0s] separator: memory: page wasm 325 MB (324900000 bytes) with the stems shown",
            "[0.5s] decoder: memory: decoder wasm 6 MB at the start of the decode request",
            "[0.9s] decoder: memory: decoder wasm 9 MB at the end of the decode request",
        ]
        .map(String::from)
        .to_vec();
        let peak = memory_peak(&log).expect("every part");
        assert_eq!(
            peak,
            MemoryPeak {
                page_wasm: 325.0,
                worker_wasm: 246.0,
                decoder_wasm: 9.0,
                gpu_live: 979.0
            }
        );
        assert_eq!(peak.total(), 1559.0 + 1.25 + 1.38);
        assert_eq!(memory_peak(&log[..5]), None, "no decode worker line");
        assert_eq!(memory_peak(&log[..3]), None, "no page line yet");
    }

    #[test]
    fn reads_numbers_from_log_lines() {
        let l = "[3.0s] console.info: [app] app/src/lib.rs:789: audio stats: 12 callbacks of 512 frames (11.61 ms budget), engine mean 0.100 ms (0.9%), max so far 0.3 ms (2.6%), tempo 0.75, playhead 88200";
        assert_eq!(number_after(l, "tempo "), Some(0.75));
        assert_eq!(number_after(l, "playhead "), Some(88_200.0));
        assert_eq!(number_after(l, "nothing "), None);
        let log = vec!["audio stats: no callbacks yet".to_string(), l.to_string()];
        assert_eq!(audio_stats(&log, 0), [(0.75, 88_200.0)]);
        assert!(audio_stats(&log, 2).is_empty());
        assert_eq!(callback_frames(&log, 0), [512]);
        assert!(callback_frames(&log, 2).is_empty());
    }

    /// D6 of the catch-up plan: `e2e playback` and `e2e audio-resume` fail
    /// unless the page's callbacks have the browser's buffer size.
    #[test]
    fn the_output_must_call_back_with_the_web_buffer_size() {
        let stats = |frames: u32| {
            format!(
                "[3.0s] console.info: [app] app/src/lib.rs:789: audio stats: 12 callbacks of {frames} frames (69.66 ms budget), engine mean 0.100 ms (0.1%), max so far 0.3 ms (0.4%), tempo 1.00, playhead 88200"
            )
        };
        let web = stats(engine::slot::WEB_BUFFER_FRAMES);
        let log = vec![
            "audio stats: no callbacks yet".to_string(),
            web.clone(),
            "playback: lanes from storage 7 of 7".to_string(),
            web.clone(),
        ];
        assert_eq!(callback_frames(&log, 0), [3_072, 3_072]);
        assert!(web_buffers_only(&callback_frames(&log, 0)));
        let old = vec![web.clone(), stats(2_048)];
        assert_eq!(callback_frames(&old, 0), [3_072, 2_048]);
        assert!(
            !web_buffers_only(&callback_frames(&old, 0)),
            "cpal's default of 2,048 frames"
        );
        assert!(!web_buffers_only(&[2_048]));
        assert!(!web_buffers_only(&[]), "no audio stats line");
    }

    /// Findings 1-47, 1-103, 2-30 and 2-58 of review rounds 1 and 2 of
    /// M3: a wait for the model was 4 hours in `memory_budget` with no test.
    /// Finding 4-2 of review round 4 of M3: each run of `perf` has its own
    /// limit.  Asserts:
    /// * `perf` has 10 minutes for each run, not the old 4 hours.
    /// * `perf` with `--swiftshader` has 4 hours for each run.
    /// * `--runs 5` does not change the limit.
    /// * The limit of a `perf` page ends 10 minutes after the page opens.
    /// * The limit of a `smoke` page ends 15 minutes after `Opts::started`.
    #[test]
    fn perf_has_ten_minutes_for_each_run() {
        assert_eq!(scenario_limit_secs("perf", false), Some(600));
        assert_eq!(scenario_limit_secs("perf", true), Some(MODEL_RUN_SECS));
        let perf = Opts::parse(&args("perf --runs 5")).unwrap();
        assert_eq!(perf.limit_secs, 600);
        let opened = perf.started + Duration::from_secs(3_000);
        assert_eq!(
            perf.deadline(opened).unwrap(),
            opened + Duration::from_secs(600)
        );
        let smoke = Opts::parse(&args("smoke")).unwrap();
        assert_eq!(
            smoke.deadline(opened).unwrap(),
            smoke.started + Duration::from_secs(900)
        );
    }

    /// * Each scenario of the usage text has a limit, and another name has
    ///   none.
    /// * The scenarios with no model have 15 minutes, and `storage` 30.
    /// * `save` has the limit of its CI step, also with `--swiftshader`.
    /// * The scenarios that run the model have 1 hour, and `weights` 2
    ///   hours.  With `--swiftshader`, each has 4 hours.
    #[test]
    fn each_scenario_has_a_time_limit() {
        for scenario in SCENARIOS {
            assert!(scenario_limit_secs(scenario, false).is_some(), "{scenario}");
        }
        assert_eq!(scenario_limit_secs("perfs", false), None);
        for scenario in [
            "smoke",
            "decode",
            "playback",
            "old-session",
            "audio-resume",
            "flac",
        ] {
            assert_eq!(
                scenario_limit_secs(scenario, false),
                Some(900),
                "{scenario}"
            );
            assert_eq!(scenario_limit_secs(scenario, true), Some(900), "{scenario}");
        }
        assert_eq!(scenario_limit_secs("storage", false), Some(1_800));
        assert_eq!(scenario_limit_secs("save", false), Some(save::STEP_LIMIT_S));
        assert_eq!(scenario_limit_secs("save", true), Some(save::STEP_LIMIT_S));
        for scenario in [
            "bench",
            "selftest",
            "separate",
            "worker-check",
            "stored-stems",
            "memory-budget",
        ] {
            assert_eq!(
                scenario_limit_secs(scenario, false),
                Some(3_600),
                "{scenario}"
            );
            assert_eq!(
                scenario_limit_secs(scenario, true),
                Some(MODEL_RUN_SECS),
                "{scenario}"
            );
        }
        assert_eq!(scenario_limit_secs("weights", false), Some(7_200));
        assert_eq!(scenario_limit_secs("weights", true), Some(MODEL_RUN_SECS));
    }

    /// `capture-play` needs the model: it has the limit of the GPU
    /// scenarios, its query with no chunk or overlap, and its clicks with
    /// the growing song shown (M3 of listen-along).
    #[test]
    fn capture_play_has_the_model_limit_its_query_and_its_clicks() {
        assert!(SCENARIOS.contains(&"capture-play"));
        assert_eq!(
            scenario_limit_secs("capture-play", false),
            Some(GPU_LIMIT_S)
        );
        assert_eq!(
            scenario_limit_secs("capture-play", true),
            Some(MODEL_RUN_SECS)
        );
        let plain = Opts::parse(&args("capture-play"));
        assert!(plain.is_ok(), "{:?}", plain.err());
        let plain = plain.unwrap_or_else(|_| unreachable!());
        let q = query(&plain, capture::CHECK_READS_QUERY);
        assert_eq!(q, "checkreads=1");
        assert!(
            !q.contains("chunk") && !q.contains("overlap"),
            "the default chunk"
        );
        assert_eq!(
            (
                capture::PLAY_GO_LIVE_X,
                capture::PLAY_STOP_X,
                capture::PLAY_ROW_Y
            ),
            (126.0, 52.0, 76.0)
        );
        assert_eq!(capture::PLAY_MINUTES, 2);
        assert!(
            capture::PLAY_HIDDEN_SECS + capture::PLAY_AFTER_GO_LIVE_SECS + 10.0
                < f64::from(capture::PLAY_MINUTES) * 60.0,
            "the capture stops before the file ends"
        );
    }

    /// `separate-play` needs the model: it has the limit of the GPU
    /// scenarios, and its query with no chunk or overlap.  Its song is
    /// longer than the run of the model on the M2 Pro (M5 of
    /// play-while-stemming-files).
    #[test]
    fn separate_play_has_the_model_limit_its_query_and_its_song() {
        assert!(SCENARIOS.contains(&"separate-play"));
        assert_eq!(
            scenario_limit_secs("separate-play", false),
            Some(GPU_LIMIT_S)
        );
        assert_eq!(
            scenario_limit_secs("separate-play", true),
            Some(MODEL_RUN_SECS)
        );
        let plain = Opts::parse(&args("separate-play"));
        assert!(plain.is_ok(), "{:?}", plain.err());
        let plain = plain.unwrap_or_else(|_| unreachable!());
        assert_eq!(query(&plain, capture::CHECK_READS_QUERY), "checkreads=1");
        assert_eq!(separate_play::SONG_MINUTES, 2);
    }

    /// `capture-separate` needs the model: it has the limit of the GPU
    /// scenarios, its query, and its clicks with the model loaded (M2 of
    /// listen-along).
    #[test]
    fn capture_separate_has_the_model_limit_its_query_and_its_clicks() {
        assert!(SCENARIOS.contains(&"capture-separate"));
        assert_eq!(
            scenario_limit_secs("capture-separate", false),
            Some(GPU_LIMIT_S)
        );
        assert_eq!(
            scenario_limit_secs("capture-separate", true),
            Some(MODEL_RUN_SECS)
        );
        assert_eq!(
            capture::SEPARATE_QUERY,
            "chunk=16384&overlap=2&mm=s64&attn=split"
        );
        let plain = Opts::parse(&args("capture-separate"));
        assert!(plain.is_ok(), "{:?}", plain.err());
        let plain = plain.unwrap_or_else(|_| unreachable!());
        assert_eq!(
            query(&plain, capture::SEPARATE_QUERY),
            capture::SEPARATE_QUERY
        );
        let asked = Opts::parse(&args("capture-separate --query chunk=8192"));
        assert!(asked.is_ok(), "{:?}", asked.err());
        let asked = asked.unwrap_or_else(|_| unreachable!());
        assert_eq!(query(&asked, capture::SEPARATE_QUERY), "chunk=8192");
        assert_eq!(
            (
                capture::MODEL_LISTEN_X,
                capture::MODEL_STOP_X,
                capture::MODEL_STOP_Y
            ),
            (322.0, 52.0, 76.0)
        );
    }

    /// `capture` needs no model, has the no-model limit, and takes its
    /// clicks as options (M1 of listen-along).
    #[test]
    fn capture_has_the_no_model_limit_and_its_clicks() {
        assert!(SCENARIOS.contains(&"capture"));
        assert_eq!(
            scenario_limit_secs("capture", false),
            Some(NO_MODEL_LIMIT_S)
        );
        assert_eq!(scenario_limit_secs("capture", true), Some(NO_MODEL_LIMIT_S));
        let parsed = Opts::parse(&args(
            "capture --listen-x 1 --tab-x 2 --tab-y 3 --stop-x 4 --stop-y 5 --storage-x 6 --open-x 7 --open-y 8",
        ));
        assert!(parsed.is_ok(), "{:?}", parsed.err());
        let o = parsed.unwrap_or_else(|_| unreachable!());
        assert_eq!(
            [
                o.listen_x,
                o.tab_x,
                o.tab_y,
                o.stop_x,
                o.stop_y,
                o.storage_x,
                o.open_x,
                o.open_y
            ],
            [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]
        );
        let defaults = Opts::parse(&args("capture"));
        assert!(defaults.is_ok());
        let d = defaults.unwrap_or_else(|_| unreachable!());
        assert_eq!((d.listen_x, d.storage_x), (LISTEN_X, STORAGE_X));
        assert_eq!(
            (d.tab_x, d.tab_y),
            (374.0, 358.0),
            "the middle of the tab option"
        );
    }

    /// `capture-input` needs no model, has the no-model limit, and takes
    /// its clicks as options (M4 of listen-along).
    #[test]
    fn capture_input_has_the_no_model_limit_and_its_clicks() {
        assert!(SCENARIOS.contains(&"capture-input"));
        assert_eq!(
            scenario_limit_secs("capture-input", false),
            Some(NO_MODEL_LIMIT_S)
        );
        let parsed = Opts::parse(&args(
            "capture-input --input-x 1 --input-y 2 --start-x 3 --start-y 4",
        ));
        assert!(parsed.is_ok(), "{:?}", parsed.err());
        let o = parsed.unwrap_or_else(|_| unreachable!());
        assert_eq!(
            [o.input_x, o.input_y, o.start_x, o.start_y],
            [1.0, 2.0, 3.0, 4.0]
        );
        let defaults = Opts::parse(&args("capture-input"));
        assert!(defaults.is_ok());
        let d = defaults.unwrap_or_else(|_| unreachable!());
        assert_eq!(
            (d.input_x, d.input_y),
            (378.0, 380.0),
            "the middle of the input option"
        );
        assert_eq!(
            (d.start_x, d.start_y),
            (806.0, 523.0),
            "the middle of \"Start listening\""
        );
    }

    /// * The line names the scenario, its limit and what it waited for.
    /// * `Opts::parse` gives the limit of the scenario and its options.
    /// * `Opts::parse` refuses a name that is not a scenario.
    #[test]
    fn the_limit_line_names_the_scenario_the_limit_and_the_wait() {
        assert_eq!(
            limit_line("perf-safari-1", 600, "the stems to show"),
            "e2e perf-safari-1 FAILED: its time limit of 600 s ended while it waited for the stems to show"
        );
        assert_eq!(Opts::parse(&args("perf --runs 3")).unwrap().limit_secs, 600);
        assert_eq!(
            Opts::parse(&args("perf --swiftshader")).unwrap().limit_secs,
            MODEL_RUN_SECS
        );
        assert_eq!(Opts::parse(&args("smoke")).unwrap().limit_secs, 900);
        let unknown = Opts::parse(&args("perfs")).err().map(|e| e.to_string());
        assert_eq!(unknown.as_deref(), Some("unknown scenario perfs"));
    }

    /// * A wait that ends before the limit goes on to its own end, and then
    ///   ends with no match, also past the limit.
    /// * A wait that ends after the limit goes on to the limit, and then is
    ///   over the limit.
    #[test]
    fn a_wait_stops_at_the_limit() {
        let start = Instant::now();
        let at = |secs| start + Duration::from_secs(secs);
        assert_eq!(wait_state(at(5), at(10), at(20)), WaitState::Going);
        assert_eq!(wait_state(at(10), at(10), at(20)), WaitState::Going);
        assert_eq!(wait_state(at(11), at(10), at(20)), WaitState::Ended);
        assert_eq!(wait_state(at(25), at(10), at(20)), WaitState::Ended);
        assert_eq!(wait_state(at(15), at(30), at(20)), WaitState::Going);
        assert_eq!(wait_state(at(20), at(30), at(20)), WaitState::OverLimit);
        assert_eq!(wait_state(at(35), at(30), at(20)), WaitState::OverLimit);
    }

    /// What a fake driver gives for `execute/async`: after `delay`, a reply
    /// with `status` and `value`.
    struct ScriptReply {
        delay: Duration,
        status: u16,
        value: Value,
    }

    impl ScriptReply {
        fn ok(value: Value) -> Self {
            Self {
                delay: Duration::ZERO,
                status: 200,
                value,
            }
        }
    }

    /// One request that a fake driver received: its method and path, and
    /// its JSON body.
    type Request = (String, Value);

    /// A fake WebDriver on a free port.  `execute/sync` gives `console`
    /// first and then no line, `execute/async` gives `script`, and each
    /// other request gives `null`.  It sends each request it receives on the
    /// channel before it replies.  So a caller that has the reply finds the
    /// request on the channel.
    fn fake_driver(
        console: &'static [&'static str],
        script: ScriptReply,
    ) -> (u16, std::sync::mpsc::Receiver<Request>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut console_sent = false;
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                reader.read_line(&mut request_line).unwrap();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                std::io::Read::read_exact(&mut reader, &mut body).unwrap();
                let request = request_line
                    .rsplit_once(' ')
                    .map_or(request_line.as_str(), |(head, _)| head)
                    .to_string();
                let (status, value) = if request.ends_with("/execute/sync") {
                    let lines = if console_sent { &[][..] } else { console };
                    console_sent = true;
                    (200, json!(lines))
                } else if request.ends_with("/execute/async") {
                    std::thread::sleep(script.delay);
                    (script.status, script.value.clone())
                } else if request.ends_with("/window/new") {
                    (200, json!({ "handle": "lloyd-tab" }))
                } else if request.starts_with("GET ") && request.ends_with("/window") {
                    (200, json!("lloyd-app"))
                } else {
                    (200, Value::Null)
                };
                let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
                let _ = tx.send((request, body));
                let reply = json!({ "value": value }).to_string();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}",
                    reply.len()
                );
            }
        });
        (port, rx)
    }

    /// A page of the scenario `lloyd` on the fake driver at `port`, whose
    /// time limit of `limit_secs` ends at `deadline`.
    fn fake_page(port: u16, deadline: Instant, limit_secs: u64) -> Page {
        let out = std::env::temp_dir().join(format!("xtask-e2e-page-{}", std::process::id()));
        std::fs::create_dir_all(&out).unwrap();
        Page {
            session: Session::at(port, "lloyd"),
            _driver: None,
            base: "http://127.0.0.1:1".to_string(),
            t0: Instant::now(),
            log: Vec::new(),
            out,
            scenario: "lloyd".to_string(),
            failures: Vec::new(),
            deadline,
            limit_secs,
        }
    }

    /// The requests that a fake driver received until now.
    fn received(rx: &std::sync::mpsc::Receiver<Request>) -> Vec<Request> {
        rx.try_iter().collect()
    }

    /// The tabs of `e2e capture`: the window in focus, a new tab, a switch
    /// and a close, as WebDriver asks for them.
    #[test]
    fn a_session_opens_switches_and_closes_tabs() {
        let (port, rx) = fake_driver(&[], ScriptReply::ok(Value::Null));
        let session = Session::at(port, "lloyd");
        assert_eq!(session.window().unwrap(), "lloyd-app");
        assert_eq!(session.new_tab().unwrap(), "lloyd-tab");
        session.switch_to("lloyd-tab").unwrap();
        session.close_window().unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let requests = received(&rx);
        assert_eq!(
            requests,
            [
                ("GET /session/lloyd/window".to_string(), Value::Null),
                (
                    "POST /session/lloyd/window/new".to_string(),
                    json!({ "type": "tab" })
                ),
                (
                    "POST /session/lloyd/window".to_string(),
                    json!({ "handle": "lloyd-tab" })
                ),
                ("DELETE /session/lloyd/window".to_string(), Value::Null),
            ]
        );
    }

    /// The script timeout in milliseconds of each `timeouts` request.
    fn script_timeouts(requests: &[Request]) -> Vec<u64> {
        requests
            .iter()
            .filter(|(request, _)| request.ends_with("/timeouts"))
            .filter_map(|(_, body)| body["script"].as_u64())
            .collect()
    }

    /// A deadline `secs` from now.
    fn in_secs(secs: f64) -> Instant {
        Instant::now() + Duration::from_secs_f64(secs)
    }

    /// Finding 4-1 of review round 4 of M3.  Asserts:
    /// * a wait gives the first console line that matches;
    /// * a wait with no match ends at its own end with none, before the limit;
    /// * a wait with no match whose own end is after the limit fails at the
    ///   limit with the limit line, which the log also holds.
    #[test]
    fn a_page_wait_gives_its_line_or_stops_at_the_limit() {
        let (port, _rx) = fake_driver(&["lloyd: ready"], ScriptReply::ok(Value::Null));
        let mut p = fake_page(port, in_secs(600.0), 7);
        let line = p
            .wait_for(0, 5, "the app", |l| l.contains("ready"))
            .unwrap();
        assert!(
            line.as_deref()
                .is_some_and(|l| l.ends_with("] lloyd: ready")),
            "{line:?}"
        );

        let started = Instant::now();
        let none = p.wait_for(1, 1, "a second line", |_| true).unwrap();
        assert_eq!(none, None);
        assert!(started.elapsed() >= Duration::from_secs(1));

        let mut p = fake_page(port, in_secs(1.0), 7);
        let started = Instant::now();
        let e = p
            .wait_for(0, 60, "the stems to show", |_| false)
            .unwrap_err();
        let line = limit_line("lloyd", 7, "the stems to show");
        assert_eq!(e.to_string(), line);
        assert!(started.elapsed() >= Duration::from_millis(900));
        assert!(started.elapsed() < Duration::from_secs(30));
        assert!(
            p.log.last().is_some_and(|l| l.ends_with(&line)),
            "{:?}",
            p.log
        );
    }

    /// Finding 4-1 of review round 4 of M3.  Asserts:
    /// * an idle before the limit runs to its own end, and takes the
    ///   console into the log;
    /// * an idle whose own end is after the limit fails at the limit with
    ///   the limit line.
    #[test]
    fn a_page_idle_runs_to_its_end_or_stops_at_the_limit() {
        let (port, _rx) = fake_driver(&["lloyd: idle"], ScriptReply::ok(Value::Null));
        let mut p = fake_page(port, in_secs(600.0), 7);
        let started = Instant::now();
        p.idle(0.5).unwrap();
        assert!(started.elapsed() >= Duration::from_millis(500));
        assert!(
            p.log.iter().any(|l| l.ends_with("] lloyd: idle")),
            "{:?}",
            p.log
        );

        let mut p = fake_page(port, in_secs(1.0), 7);
        let started = Instant::now();
        let e = p.idle(60.0).unwrap_err();
        assert_eq!(
            e.to_string(),
            limit_line("lloyd", 7, "the page to run for 60 s")
        );
        assert!(started.elapsed() >= Duration::from_millis(900));
        assert!(started.elapsed() < Duration::from_secs(30));
    }

    /// Finding 4-1 of review round 4 of M3.  Asserts:
    /// * a script gives the value of the driver's reply;
    /// * its script timeout is its own `secs`, when the limit ends later;
    /// * its script timeout ends at the limit, when the limit ends first.
    #[test]
    fn a_page_script_gives_its_value_within_the_limit() {
        let (port, rx) = fake_driver(&[], ScriptReply::ok(json!(42)));
        let mut p = fake_page(port, in_secs(600.0), 7);
        let value = p.run_script("lloyd", json!([]), 5, "a value").unwrap();
        assert_eq!(value, json!(42));
        let timeouts = script_timeouts(&received(&rx));
        assert_eq!(timeouts.len(), 1, "{timeouts:?}");
        assert!((4_000..=5_000).contains(&timeouts[0]), "{timeouts:?}");

        let mut p = fake_page(port, in_secs(2.0), 7);
        p.run_script("lloyd", json!([]), 60, "a value").unwrap();
        let timeouts = script_timeouts(&received(&rx));
        assert_eq!(timeouts.len(), 1, "{timeouts:?}");
        assert!((1_000..=2_000).contains(&timeouts[0]), "{timeouts:?}");
    }

    /// Finding 4-1 of review round 4 of M3.  Asserts:
    /// * a driver error before the limit gives the driver's error, not the
    ///   limit line;
    /// * a driver error after the limit gives the limit line;
    /// * a script that starts after the limit gives the limit line, and
    ///   sends no script to the driver.
    #[test]
    fn a_page_script_error_names_the_limit_only_past_the_limit() {
        let error = json!({ "error": "javascript error", "message": "lloyd" });
        let (port, _rx) = fake_driver(
            &[],
            ScriptReply {
                delay: Duration::ZERO,
                status: 500,
                value: error,
            },
        );
        let mut p = fake_page(port, in_secs(600.0), 7);
        let e = p.run_script("lloyd", json!([]), 5, "a value").unwrap_err();
        assert!(
            format!("{e:#}").contains("javascript error: lloyd"),
            "{e:#}"
        );
        assert!(!format!("{e:#}").contains("time limit"), "{e:#}");

        let timeout = json!({ "error": "script timeout", "message": "lloyd" });
        let (port, rx) = fake_driver(
            &[],
            ScriptReply {
                delay: Duration::from_millis(1_500),
                status: 500,
                value: timeout,
            },
        );
        let mut p = fake_page(port, in_secs(1.0), 7);
        let e = p.run_script("lloyd", json!([]), 60, "a value").unwrap_err();
        assert_eq!(e.to_string(), limit_line("lloyd", 7, "a value"));
        assert_eq!(script_timeouts(&received(&rx)).len(), 1);

        let mut p = fake_page(port, Instant::now(), 7);
        let e = p.run_script("lloyd", json!([]), 60, "a value").unwrap_err();
        assert_eq!(e.to_string(), limit_line("lloyd", 7, "a value"));
        assert_eq!(script_timeouts(&received(&rx)), Vec::<u64>::new());
    }

    /// Finding 4-19 of review round 4 of M3.  Asserts:
    /// * a drop sends each file's URL, name and type to the page;
    /// * a drop that the page counts in full passes;
    /// * a drop that the page counts short fails, with the count.
    #[test]
    fn a_page_drop_fails_unless_the_page_has_each_file() {
        let files = [
            ("/lloyd.wav", "lloyd.wav", "audio/wav"),
            ("/acme.wav", "acme.wav", "audio/wav"),
        ];
        let (port, rx) = fake_driver(&[], ScriptReply::ok(json!(2)));
        let mut p = fake_page(port, in_secs(600.0), 7);
        p.drop_files(&files).unwrap();
        let sent: Vec<Value> = received(&rx)
            .into_iter()
            .filter(|(request, _)| request.ends_with("/execute/async"))
            .map(|(_, body)| body["args"][0].clone())
            .collect();
        assert_eq!(sent.len(), 1, "{sent:?}");
        let text = |file: &Value, key: &str| file[key].as_str().unwrap_or_default().to_string();
        let sent_files: Vec<(String, String, String)> = sent[0]
            .as_array()
            .into_iter()
            .flatten()
            .map(|file| (text(file, "url"), text(file, "name"), text(file, "type")))
            .collect();
        let wanted: Vec<(String, String, String)> = files
            .iter()
            .map(|(url, name, kind)| (url.to_string(), name.to_string(), kind.to_string()))
            .collect();
        assert_eq!(sent_files, wanted);

        let (port, _rx) = fake_driver(&[], ScriptReply::ok(json!(1)));
        let mut p = fake_page(port, in_secs(600.0), 7);
        let e = p.drop_files(&files).unwrap_err();
        assert_eq!(e.to_string(), "the drop failed: 1");
    }

    /// Finding 4-20 of review round 4 of M3.  Asserts:
    /// * a page script's `ok` is its value;
    /// * a page script's `error` is an error that holds its text;
    /// * a time limit line names the place of the call.
    #[test]
    fn a_page_script_gives_its_ok_or_its_error() {
        let (port, _rx) = fake_driver(&[], ScriptReply::ok(json!({ "ok": "lloyd" })));
        let mut p = fake_page(port, in_secs(600.0), 7);
        assert_eq!(
            in_page(&mut p, "return 1;", json!([]), 5).unwrap(),
            json!("lloyd")
        );

        let (port, _rx) = fake_driver(&[], ScriptReply::ok(json!({ "error": "boom" })));
        let mut p = fake_page(port, in_secs(600.0), 7);
        let e = in_page(&mut p, "return 1;", json!([]), 5).unwrap_err();
        assert_eq!(e.to_string(), "in the page: boom");

        let mut p = fake_page(port, Instant::now(), 7);
        let line = line!() + 1;
        let e = in_page(&mut p, "return 1;", json!([]), 5).unwrap_err();
        assert_eq!(
            e.to_string(),
            limit_line(
                "lloyd",
                7,
                &format!("the page script of {}:{line}", file!())
            )
        );
    }

    #[test]
    fn a_run_of_the_model_may_take_four_hours() {
        assert_eq!(MODEL_RUN_SECS, 14_400);
    }

    #[test]
    fn the_drip_server_sends_slowly_with_cors() {
        let base = drip_server().unwrap();
        let port: u16 = base.rsplit(':').next().unwrap().parse().unwrap();
        let t0 = Instant::now();
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET /slow HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut raw = Vec::new();
        std::io::Read::read_to_end(&mut s, &mut raw).unwrap();
        let text = String::from_utf8_lossy(&raw).to_string();
        assert!(text.contains("Access-Control-Allow-Origin: *"), "{text}");
        assert!(text.contains("Content-Length: 1000"), "{text}");
        let head = text.find("\r\n\r\n").unwrap() + 4;
        assert_eq!(raw.len() - head, 1000);
        assert!(t0.elapsed() >= Duration::from_millis(2_500));
    }
}

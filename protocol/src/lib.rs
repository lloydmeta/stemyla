//! The messages between the page and its separation worker, written once
//! for both sides.  On the wire each is a plain JS object whose `type`
//! names it; the e2e scenarios in `xtask/src/e2e.rs` also post requests by
//! hand, so the format stays as it is.  The messages between the page and
//! its decode worker are in [`decode`], and those between the page and its
//! write worker in [`write`].  [`peaks`] has the peak columns of a lane,
//! which the stem worker and the page make with one code.  [`pcm16`] and
//! `browser` have the other small code that the workers share.
//!
//! Requests ([`Request`], page to worker), each with the page's
//! [`Settings`]:
//! * `{type: "init"}`: load the model from the browser's private file
//!   system (OPFS) if a previous session kept it.
//! * `{type: "model", file: Blob}` or `{type: "model", bytes: Uint8Array}`:
//!   load a `bs_roformer_sw.*.safetensors` file and keep it.
//! * `{type: "download"}`: fetch the model (from `model_url` if set).
//! * `{type: "forget_model"}`: delete the kept model.
//! * `{type: "separate", left: Float32Array, right: Float32Array,
//!   session?: string}` or `{type: "separate", mix: string, frames,
//!   session?: string}`: separate a 44.1 kHz stereo mix ([`Mix`]).  The
//!   two arrays are the mix (buffers transferred).  Else `mix` is the path
//!   of a mix file from the root of the browser's private file system,
//!   such as `"sessions/<id>/mix.f32"`.  The file holds `frames` frames of
//!   interleaved 32-bit little-endian floats, with no header.  No samples
//!   cross.  A request with both or neither, or with `frames` that is not
//!   a whole number from 0 to `usize::MAX`, is refused.  With `session`
//!   (a folder from the same root, such as `"sessions/<id>"`), the worker
//!   writes each stem to `<session>/stems/<file>.part`, where `<file>` is
//!   [`stem_file`] of its name (the storage path).  Without it, the worker
//!   sends the stems in `segment` replies (the memory path).
//! * `{type: "separate", capture: n}`: separate the capture with the
//!   page's number `n` (a whole number from 0 to `u32::MAX`), which grows
//!   while it runs ([`Mix::Capture`]).  It has no `session`: the first
//!   `capture_grow` gives it.  A request with `capture` and `mix`, `left`,
//!   `right` or `session` is refused.
//! * `{type: "capture_grow", capture: n, session?: string, frames, end}`:
//!   the capture `n` holds `frames` known frames
//!   ([`Request::CaptureGrow`]).  `session` is the capture's session
//!   folder, such as `"sessions/<id>"`.  The worker reads the capture file
//!   [`capture_path`] (`<session>/src/0.wav`, [`CAPTURE_FILE`]) from byte
//!   [`CAPTURE_HEAD_BYTES`] (44), and writes the stems to
//!   `<session>/stems/`.  `end: true` says that the capture stopped, with
//!   `frames` its final frames.  An end with no `session`, or of 0 frames,
//!   or with fewer frames than the last grow, cancels the separation.  A
//!   grow (not an end) with no `session` keeps the session of an earlier
//!   one.  It has no reply, and it does not wait for the turn of an
//!   earlier request.  A request with a missing or wrong
//!   `capture`, `frames` or `end`, or a `session` that is not text, is
//!   refused.
//! * `{type: "selftest", base?: string}`: compare GPU results with the CPU
//!   port's reference files (`xtask roformer-selftest`).
//! * `{type: "bench"}`: time the GPU kernels.
//! * `{type: "mp3", name, left, right, rate?}`: encode one stem or mix as a
//!   192 kbps MP3 (buffers transferred, the memory path of a save).  The
//!   worker takes 44,100 Hz with no `rate`.
//! * `{type: "flac", name, left, right, rate?}`: encode one stem or mix as
//!   a 16-bit FLAC (buffers transferred, the memory path of a save).  The
//!   worker takes 44,100 Hz with no `rate`.
//! * `{type: "alac", name, left, right, rate?}`: encode one stem or mix as
//!   a 16-bit Apple Lossless (ALAC) M4A (buffers transferred, the memory
//!   path of a save).  The worker takes 44,100 Hz with no `rate`.
//! * `{type: "aac", name, left, right, rate?}`: encode one stem or mix as
//!   an AAC-LC M4A at 256 kbit/s, with the browser's `AudioEncoder`
//!   ([`AAC_ENCODER`]).  The buffers are transferred (the memory path of a
//!   save).  The worker takes 44,100 Hz with no `rate`.
//! * Each `mp3` request also has `kbps`, the bitrate of the file in
//!   kbit/s: a whole number from 1 to [`MP3_MOST_KBPS`].  The decoded file
//!   starts [`MP3_DELAY`] frames late, and holds each frame of the audio.
//! * `{type: "mp3", "flac", "alac" or "aac", name, wav, frames, out, rate}`:
//!   encode the 16-bit stereo WAV file at `wav`, of `frames` frames, into
//!   the file at `out` ([`Encode::Stored`], the storage path of a save).
//!   Both paths are from the root of the private file system.  `wav` is in
//!   its folder [`SAVES`], and `out` is in [`SAVES`] or [`ENCODES`].  The
//!   page makes the folder of `out`.
//!   No samples cross.  The worker removes the WAV file at the end, also
//!   when the encode fails.  A request with both arrays and `wav`, or
//!   neither, with `out` or `frames` but no `wav`, with no `out` or no
//!   `rate`, or with `frames` that is not a whole number from 0 to
//!   `usize::MAX`, is refused.  A request of either form with a `rate` that
//!   is not a whole number from 1 to `u32::MAX` is refused.  The worker
//!   also refuses a `wav` or `out`
//!   outside those folders, and a `wav` equal to `out`.  Each refusal gives
//!   `error` with the `out` of the request, if it has one, and the worker
//!   removes nothing.
//!
//! Replies ([`Reply`], worker to page):
//! * `{type: "alive"}` once the worker listens.
//! * `{type: "model", ok, loaded, stored, text}`.
//! * `{type: "download", done, total}` while the model downloads.
//! * `{type: "progress", done, total, secs, behind}` per chunk.  While a
//!   capture grows, `behind` is true when the chunk took longer than its
//!   step of audio: the separation falls behind the capture.  Else it is
//!   false.  A missing `behind` is false.  For a capture job, the
//!   `progress` with `done` 0 comes once chunk 0's frames are known, just
//!   before chunk 0 runs.  The page times chunk 0 from it to `done` 1.
//! * `{type: "segment", start, len, stems: [[name, left, right], ...],
//!   peaks?: [Float32Array, ...]}` after each segment on the memory path:
//!   every stem's finished samples from `start` on, of a song of `len`
//!   samples (buffers transferred).  `peaks` is as in `stored`, below.
//!   The worker makes the peaks of a `segment` from the `f32` samples.
//! * `{type: "stored", frames, len, stems: [name, ...],
//!   peaks?: [Float32Array, ...]}` after each segment on the storage path:
//!   each stem's file holds `frames` of the song's `len` frames.  While a
//!   capture grows, `len` is its known frames; after its end, its final
//!   frames.  `stems` gives the stem names in the worker's order.  No
//!   samples cross.  The worker makes the peaks of a `stored` from the
//!   16-bit values of the stem files.  A job of the memory path sends no
//!   `stored`.
//! * `peaks`, of a `segment` and of a `stored`: one array for each stem,
//!   in the order of `stems` (buffers transferred).  Each array holds
//!   `low, high, low, high, ...`: the `(low, high)` of each new whole
//!   column of [`PEAK_COLUMN_FRAMES`] (256) frames of that stem.  The last
//!   reply of a song also has, as its last pair, the column of the frames
//!   after the last whole column, if there are any.  Each array of one
//!   reply has the same even length, which can be 0.  The decoder never
//!   refuses a reply for its `peaks`: peaks never end a separation.  A
//!   `peaks` that it cannot use gives unusable peaks with the cause
//!   ([`Peaks::Unusable`]), and the reply keeps its frames or its samples.
//!   The causes are a missing `peaks`, a `peaks` that is not an array, and
//!   another count of arrays than `stems`.  The others are an entry that
//!   is not a `Float32Array`, an odd length, and arrays of different
//!   lengths.  The page then draws no waveform of the stems for the rest
//!   of that job.  The decoder still refuses each other malformed part of
//!   a `segment` and of a `stored`.  A refused `segment` fails its
//!   separation in the page.
//! * `{type: "unstored", text}`: browser storage failed, for the reason
//!   `text`.  It could not hold the stems, or could not give the stored
//!   mix (missing, of the wrong size, or not readable).  The worker
//!   stopped the separation and removed its partial stem files.  It ends
//!   the request, as `done` and `error` do.
//! * `{type: "done", secs}`, or `{type: "error", of, text, path?}` where
//!   `of` is the request's type.  `path` is the `out` of a stored encode
//!   that the worker refused, so the page knows which encode it was.  No
//!   other `error` has it.  A separation stops with an error as soon as
//!   WebGPU reports one (an invalid kernel would otherwise produce silent
//!   garbage).
//! * `{type: "status", text}`, `{type: "log", text}`,
//!   `{type: "selftest", ok, text}`, `{type: "bench", text}`.
//! * `{type: "mp3", name, bytes}` (buffer transferred).
//! * `{type: "flac", "alac" or "aac", name, file: Blob}`: a `Blob` crosses
//!   as a reference, so the file is not copied.
//! * `{type: "mp3", "flac", "alac" or "aac", name, path}`: a stored encode
//!   wrote its file at `path`, the request's `out` ([`Encoded::Stored`]).
//! * `{type: "mp3", "flac", "alac" or "aac", name, path, failed: text,
//!   in_encoder?: bool}`: a stored encode failed, for the reason `text`
//!   ([`Encoded::Failed`]).  `in_encoder: true` says that the encoder
//!   failed, not browser storage.  A reply without it is a failure of
//!   browser storage.  The worker removed the file at `path` and the WAV
//!   file.  A stored encode that the worker started replies with one of
//!   these two, not with `error`, so the page knows which save failed.

use js_sys::{Array, Float32Array, Object, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::Blob;

#[cfg(target_arch = "wasm32")]
pub mod browser;
pub mod decode;
pub mod peaks;
pub mod write;

pub use peaks::{PEAK_COLUMN_FRAMES, PeakColumns};

/// The config of the WebCodecs `AudioEncoder` of an AAC save, without its
/// rate: the codec, the channels, the bit rate and the bit rate mode.  The
/// stem worker encodes with it, and the page probes the encoder with it
/// (LAYER-1).  A save is stereo by construction: the worker reads two
/// channels, and asserts that `channels` is 2.  The page's label of the
/// format names `bitrate`, and a browser test keeps the two the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AacEncoderConfig {
    /// The codec string of AAC-LC.
    pub codec: &'static str,
    pub channels: u32,
    /// The bit rate in bits each second.
    pub bitrate: u32,
    /// `constant`, since Safari's `variable` mode gave 72 kbit/s for a
    /// target of 256 kbit/s (M4 of `plans/completed/m4a.md`).
    pub bitrate_mode: &'static str,
}

/// The AAC encoder config of a save: AAC-LC in stereo at 256 kbit/s.
pub const AAC_ENCODER: AacEncoderConfig = AacEncoderConfig {
    codec: "mp4a.40.2",
    channels: 2,
    bitrate: 256_000,
    bitrate_mode: "constant",
};

impl AacEncoderConfig {
    /// The `AudioEncoderConfig` at `rate` Hz, as a JS object.
    pub fn to_js(&self, rate: u32) -> Object {
        let o = Object::new();
        set(&o, "codec", self.codec);
        set(&o, "sampleRate", rate);
        set(&o, "numberOfChannels", self.channels);
        set(&o, "bitrate", self.bitrate);
        set(&o, "bitrateMode", self.bitrate_mode);
        o
    }
}

/// The text of the `error` of a capture's separation that the page
/// cancelled: the capture kept nothing, its session is gone, or the write
/// worker wrote a block in part.  The page shows no text for it.
pub const CAPTURE_KEPT_NOTHING: &str = "the capture kept nothing";

/// The `type` of each message.
pub mod kind {
    pub const INIT: &str = "init";
    pub const MODEL: &str = "model";
    pub const DOWNLOAD: &str = "download";
    pub const FORGET_MODEL: &str = "forget_model";
    pub const SEPARATE: &str = "separate";
    pub const CAPTURE_GROW: &str = "capture_grow";
    pub const SELFTEST: &str = "selftest";
    pub const BENCH: &str = "bench";
    pub const MP3: &str = "mp3";
    pub const FLAC: &str = "flac";
    pub const ALAC: &str = "alac";
    pub const AAC: &str = "aac";
    pub const ALIVE: &str = "alive";
    pub const PROGRESS: &str = "progress";
    pub const SEGMENT: &str = "segment";
    pub const STORED: &str = "stored";
    pub const UNSTORED: &str = "unstored";
    pub const DONE: &str = "done";
    pub const ERROR: &str = "error";
    pub const STATUS: &str = "status";
    pub const LOG: &str = "log";
}

/// Field names, besides `type`.
mod field {
    pub const TYPE: &str = "type";
    pub const FILE: &str = "file";
    pub const BYTES: &str = "bytes";
    pub const LEFT: &str = "left";
    pub const RIGHT: &str = "right";
    pub const BASE: &str = "base";
    pub const NAME: &str = "name";
    pub const RATE: &str = "rate";
    pub const KBPS: &str = "kbps";
    pub const OK: &str = "ok";
    pub const LOADED: &str = "loaded";
    pub const STORED: &str = "stored";
    pub const TEXT: &str = "text";
    pub const DONE: &str = "done";
    pub const TOTAL: &str = "total";
    pub const SECS: &str = "secs";
    pub const START: &str = "start";
    pub const LEN: &str = "len";
    pub const STEMS: &str = "stems";
    pub const FRAMES: &str = "frames";
    pub const SESSION: &str = "session";
    pub const MIX: &str = "mix";
    pub const OF: &str = "of";
    pub const WAV: &str = "wav";
    pub const OUT: &str = "out";
    pub const PATH: &str = "path";
    pub const FAILED: &str = "failed";
    pub const IN_ENCODER: &str = "in_encoder";
    pub const CHUNK: &str = "chunk";
    pub const OVERLAP: &str = "overlap";
    pub const MAX_ELEMS: &str = "max_elems";
    pub const STEP_LIMIT: &str = "step_limit";
    pub const BENCH_ROUNDS: &str = "bench_rounds";
    pub const BENCH_QUICK: &str = "bench_quick";
    pub const GPU: &str = "gpu";
    pub const SELFTEST: &str = "selftest";
    pub const MM: &str = "mm";
    pub const MODEL_URL: &str = "model_url";
    pub const BENCH: &str = "bench";
    pub const ATTN: &str = "attn";
    pub const PROFILE: &str = "profile";
    pub const DEBUG: &str = "debug";
    pub const WEIGHTS: &str = "weights";
    pub const CAPTURE: &str = "capture";
    pub const END: &str = "end";
    pub const BEHIND: &str = "behind";
    pub const PEAKS: &str = "peaks";
}

/// Overrides from the page's address (`?chunk=16384&mm=s64`, see
/// `docs/development.md`), sent with every request.  Unset ones leave the worker's
/// defaults.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub chunk: Option<usize>,
    pub overlap: Option<usize>,
    pub max_elems: Option<usize>,
    /// Seconds a GPU step may take before the run is stopped.
    pub step_limit: Option<f64>,
    pub bench_rounds: Option<f64>,
    pub bench_quick: bool,
    /// `"integrated"` asks for the low-power GPU.
    pub gpu: Option<String>,
    /// `"stages"` skips the full-chunk check.
    pub selftest: Option<String>,
    /// Matrix-multiply kernel override.
    pub mm: Option<String>,
    /// Where Download model fetches from, instead of Hugging Face.
    pub model_url: Option<String>,
    /// Which kernels `bench` times.
    pub bench: Option<String>,
    /// Attention kernel override.
    pub attn: Option<String>,
    /// How the GPU holds the weight matrices: `f32`, `f16` or `auto`.
    pub weights: Option<String>,
    /// Logs GPU time per kernel.
    pub profile: bool,
    /// Progress notes for debugging (set by tests, not the address).
    pub debug: bool,
}

impl Settings {
    /// From a page address's query, with or without its `?`.  Values are
    /// taken as written (not percent-decoded); a number that does not parse
    /// is ignored, and a flag is on unless empty or zero.
    pub fn from_query(query: &str) -> Self {
        let mut s = Self::default();
        for pair in query.trim_start_matches('?').split('&') {
            let Some((k, v)) = pair.split_once('=') else {
                continue;
            };
            let number = v.parse::<f64>().ok();
            let text = Some(v.to_string());
            match k {
                field::CHUNK => s.chunk = number.map(|n| n as usize),
                field::OVERLAP => s.overlap = number.map(|n| n as usize),
                field::MAX_ELEMS => s.max_elems = number.map(|n| n as usize),
                field::STEP_LIMIT => s.step_limit = number,
                field::BENCH_ROUNDS => s.bench_rounds = number,
                field::BENCH_QUICK => s.bench_quick = !v.is_empty() && number != Some(0.0),
                field::GPU => s.gpu = text,
                field::SELFTEST => s.selftest = text,
                field::MM => s.mm = text,
                field::MODEL_URL => s.model_url = text,
                field::BENCH => s.bench = text,
                field::ATTN => s.attn = text,
                field::WEIGHTS => s.weights = text,
                field::PROFILE => s.profile = !v.is_empty() && number != Some(0.0),
                _ => {}
            }
        }
        s
    }

    /// From the page's own address `href`, as [`Settings::from_query`],
    /// except that `model_url` is kept only for a file on the page's own
    /// site: it is not checked against a hash, so a link could otherwise
    /// make the page fetch and store a file from anywhere.
    pub fn from_page(href: &str) -> Self {
        let Ok(page) = web_sys::Url::new(href) else {
            return Self::default();
        };
        let s = Self::from_query(&page.search());
        // Empty resolves to the page itself.
        let own_site = |url: &String| {
            !url.is_empty()
                && web_sys::Url::new_with_base(url, href).is_ok_and(|u| u.origin() == page.origin())
        };
        Self {
            model_url: s.model_url.filter(own_site),
            ..s
        }
    }

    fn write(&self, o: &Object) {
        let count = |v: Option<usize>| v.map(|v| v as f64);
        for (k, v) in [
            (field::CHUNK, count(self.chunk)),
            (field::OVERLAP, count(self.overlap)),
            (field::MAX_ELEMS, count(self.max_elems)),
            (field::STEP_LIMIT, self.step_limit),
            (field::BENCH_ROUNDS, self.bench_rounds),
        ] {
            if let Some(v) = v {
                set(o, k, v);
            }
        }
        for (k, v) in [
            (field::GPU, &self.gpu),
            (field::SELFTEST, &self.selftest),
            (field::MM, &self.mm),
            (field::MODEL_URL, &self.model_url),
            (field::BENCH, &self.bench),
            (field::ATTN, &self.attn),
            (field::WEIGHTS, &self.weights),
        ] {
            if let Some(v) = v {
                set(o, k, v.as_str());
            }
        }
        for (k, v) in [
            (field::BENCH_QUICK, self.bench_quick),
            (field::PROFILE, self.profile),
            (field::DEBUG, self.debug),
        ] {
            if v {
                set(o, k, true);
            }
        }
    }

    /// As the worker reads them: numbers that are not numbers are unset,
    /// and flags follow JS truthiness, as a hand-written request expects.
    fn read(o: &JsValue) -> Self {
        let count = |k| number(o, k).map(|n| n as usize);
        Self {
            chunk: count(field::CHUNK),
            overlap: count(field::OVERLAP),
            max_elems: count(field::MAX_ELEMS),
            step_limit: number(o, field::STEP_LIMIT),
            bench_rounds: number(o, field::BENCH_ROUNDS),
            bench_quick: get(o, field::BENCH_QUICK).is_truthy(),
            gpu: string(o, field::GPU),
            selftest: string(o, field::SELFTEST),
            mm: string(o, field::MM),
            model_url: string(o, field::MODEL_URL),
            bench: string(o, field::BENCH),
            attn: string(o, field::ATTN),
            weights: string(o, field::WEIGHTS),
            profile: get(o, field::PROFILE).is_truthy(),
            debug: get(o, field::DEBUG).is_truthy(),
        }
    }
}

/// The chunk of the demixer, in frames, when the page's query names none.
/// It is `roformer::CHUNK`: a test of `xtask` checks it, since this crate
/// cannot take `roformer` (LAYER-1).
pub const DEFAULT_CHUNK: usize = 588_800;
/// The overlap of the demixer when the page's query names none.  It is
/// `roformer::OVERLAP`.
pub const DEFAULT_OVERLAP: usize = 2;

/// The stems that the worker writes, in its order: `roformer::STEMS`.  A
/// test of `xtask` checks it, since this crate cannot take `roformer`
/// (LAYER-1).
pub const STEMS: [&str; 6] = ["bass", "drums", "other", "vocals", "guitar", "piano"];

/// The bytes of a stem file before its first frame: its 16-bit WAV header.
/// The worker writes it, and the page reads the stems after it.
pub const STEM_HEAD_BYTES: usize = 44;

/// The capture file in its session folder (M1 of listen-along): a 32-bit
/// float stereo WAV.  The page writes it, and the worker reads it while it
/// grows.
pub const CAPTURE_FILE: &str = "src/0.wav";

/// The bytes of the capture file before its first frame: its WAV header.
pub const CAPTURE_HEAD_BYTES: usize = 44;

/// The path of the capture file of the session folder `session`, such as
/// `"sessions/<id>"`.
pub fn capture_path(session: &str) -> String {
    format!("{session}/{CAPTURE_FILE}")
}

/// A sample as 16 bits, rounded and clipped at full scale, as
/// `engine::wav::encode_pcm16` does.
pub fn pcm16(x: f32) -> i32 {
    (x * 32768.0).round().clamp(-32768.0, 32767.0) as i32
}

/// The folder of the save files, at the root of the private file system.
pub const SAVES: &str = "saves";

/// The folder of the files that an extension of the page encodes, at the
/// root of the private file system.
pub const ENCODES: &str = "encodes";

/// Whether `name` names a file in a folder, and no other place.
pub fn is_file_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && name != "." && name != ".."
}

/// The frames of silence at the start of a decoded MP3 of the app: the
/// delay of its encoder and of a decoder.  The worker encodes as many
/// frames of silence after the audio, so a decode loses no frame of it.
pub const MP3_DELAY: usize = 1_057;

/// The highest bitrate of an MP3, in kbit/s.
pub const MP3_MOST_KBPS: u32 = 320;

/// The file name of the stem `name` in a session's `stems` folder: the
/// name with letters, digits, spaces and dashes only, then `.wav`.  The
/// page and the worker both use it, so they agree on the files.
pub fn stem_file(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{safe}.wav")
}

/// A model file for the worker to read.
#[derive(Clone, Debug)]
pub enum ModelSource {
    /// The file the user picked, read by the worker, never by the page.
    File(Blob),
    /// The bytes, for tests and `xtask e2e`: they are copied, not
    /// transferred (they may be a view of WebAssembly memory, which cannot
    /// be), so the page sends a picked file as `File` instead.
    Bytes(Uint8Array),
}

/// The mix that a separation reads.
#[derive(Clone, Debug)]
pub enum Mix {
    /// Both channels, transferred with the request.
    Arrays {
        left: Float32Array,
        right: Float32Array,
    },
    /// A mix file in the browser's private file system: `path` from its
    /// root, `frames` frames of interleaved 32-bit little-endian floats.
    Stored { path: String, frames: usize },
    /// A capture that grows, by the page's number for it.  Its
    /// `capture_grow` messages ([`Request::CaptureGrow`]) give its session,
    /// its known frames and its end.
    Capture { capture: u32 },
}

/// The audio that an MP3, FLAC, ALAC or AAC encode reads.
#[derive(Clone, Debug)]
pub enum Encode {
    /// Both channels, transferred with the request (the memory path of a
    /// save).
    /// `rate`: the sample rate in Hz; the worker takes 44.1 kHz with none.
    Arrays {
        left: Float32Array,
        right: Float32Array,
        rate: Option<u32>,
    },
    /// A 16-bit stereo WAV file of `frames` frames at `wav`, encoded into
    /// the file at `out` (the storage path of a save).  Both are paths from
    /// the root of the private file system.  `rate` is required.
    Stored {
        wav: String,
        frames: usize,
        out: String,
        rate: u32,
    },
}

/// The file that an MP3, FLAC, ALAC or AAC encode gives.
#[derive(Clone, Debug)]
pub enum Encoded {
    /// The MP3 of an [`Encode::Arrays`] (transferred).
    Bytes(Uint8Array),
    /// The FLAC, or the ALAC or AAC M4A, of an [`Encode::Arrays`] (a
    /// reference, not a copy).
    Blob(Blob),
    /// A stored encode wrote its file at `path`.
    Stored { path: String },
    /// A stored encode failed, for the reason `text`.  The worker removed
    /// the file at `path` and the WAV file.  `in_encoder` tells a failure
    /// of the encoder from a failure of browser storage: a second encode
    /// in memory fails the same way.  Only an AAC encode sets it.
    Failed {
        path: String,
        text: String,
        in_encoder: bool,
    },
}

/// A request from the page to the worker.
#[derive(Clone, Debug)]
pub enum Request {
    Init,
    /// `None` when the message carried neither a file nor bytes.
    Model(Option<ModelSource>),
    Download,
    ForgetModel,
    Separate {
        mix: Mix,
        /// The session folder to write the stems to (the storage path), or
        /// `None` to send them to the page (the memory path).  A capture
        /// ([`Mix::Capture`]) names no session: the encoder writes none, and
        /// the decoder refuses one.
        session: Option<String>,
    },
    /// The known frames of the capture `capture`, which the page wrote to
    /// its file.  `session` is its session folder.  An end (`end`) with no
    /// session, or of 0 frames, cancels the capture's separation.  The
    /// worker also cancels at an end with fewer frames than the last grow.
    CaptureGrow {
        capture: u32,
        session: Option<String>,
        frames: usize,
        end: bool,
    },
    Selftest {
        base: Option<String>,
    },
    Bench,
    Mp3 {
        name: Option<String>,
        /// The bitrate of the file, in kbit/s.
        kbps: u32,
        source: Encode,
    },
    Flac {
        name: Option<String>,
        source: Encode,
    },
    Alac {
        name: Option<String>,
        source: Encode,
    },
    Aac {
        name: Option<String>,
        source: Encode,
    },
}

/// A request and the settings sent with it.
#[derive(Clone, Debug)]
pub struct ToWorker {
    pub request: Request,
    pub settings: Settings,
}

/// A message that could not be read: its `type` (empty if none) and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Malformed {
    pub kind: String,
    pub text: String,
}

/// The `out` of a request, also of one that cannot be read: the file that
/// its refusal names.
pub fn out_of(msg: &JsValue) -> Option<String> {
    string(msg, field::OUT)
}

/// The `type` of a message, or `""`.
pub fn kind_of(msg: &JsValue) -> String {
    string(msg, field::TYPE).unwrap_or_default()
}

impl Request {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Init => kind::INIT,
            Self::Model(_) => kind::MODEL,
            Self::Download => kind::DOWNLOAD,
            Self::ForgetModel => kind::FORGET_MODEL,
            Self::Separate { .. } => kind::SEPARATE,
            Self::CaptureGrow { .. } => kind::CAPTURE_GROW,
            Self::Selftest { .. } => kind::SELFTEST,
            Self::Bench => kind::BENCH,
            Self::Mp3 { .. } => kind::MP3,
            Self::Flac { .. } => kind::FLAC,
            Self::Alac { .. } => kind::ALAC,
            Self::Aac { .. } => kind::AAC,
        }
    }

    /// The message to post and the buffers to transfer with it.  A
    /// transferred buffer is unusable on this side afterwards.
    pub fn to_js(&self, settings: &Settings) -> (Object, Array) {
        let o = typed(self.kind());
        settings.write(&o);
        let transfer = Array::new();
        match self {
            Self::Init | Self::Download | Self::ForgetModel | Self::Bench => {}
            Self::Model(source) => match source {
                Some(ModelSource::File(f)) => set(&o, field::FILE, f),
                Some(ModelSource::Bytes(b)) => set(&o, field::BYTES, b),
                None => {}
            },
            Self::Separate { mix, session } => {
                match mix {
                    Mix::Arrays { left, right } => put_stereo(&o, &transfer, left, right),
                    Mix::Stored { path, frames } => {
                        set(&o, field::MIX, path.as_str());
                        set(&o, field::FRAMES, *frames as f64);
                    }
                    Mix::Capture { capture } => set(&o, field::CAPTURE, *capture),
                }
                // A capture names no session: its `capture_grow` does, and the
                // decoder refuses one here.
                if let Some(s) = session
                    .as_ref()
                    .filter(|_| !matches!(mix, Mix::Capture { .. }))
                {
                    set(&o, field::SESSION, s.as_str());
                }
            }
            Self::CaptureGrow {
                capture,
                session,
                frames,
                end,
            } => {
                set(&o, field::CAPTURE, *capture);
                if let Some(s) = session {
                    set(&o, field::SESSION, s.as_str());
                }
                set(&o, field::FRAMES, *frames as f64);
                set(&o, field::END, *end);
            }
            Self::Selftest { base } => {
                if let Some(b) = base {
                    set(&o, field::BASE, b.as_str());
                }
            }
            Self::Mp3 { name, source, .. }
            | Self::Flac { name, source }
            | Self::Alac { name, source }
            | Self::Aac { name, source } => {
                if let Self::Mp3 { kbps, .. } = self {
                    set(&o, field::KBPS, *kbps);
                }
                if let Some(n) = name {
                    set(&o, field::NAME, n.as_str());
                }
                match source {
                    Encode::Arrays { left, right, rate } => {
                        put_stereo(&o, &transfer, left, right);
                        if let Some(r) = rate {
                            set(&o, field::RATE, *r);
                        }
                    }
                    Encode::Stored {
                        wav,
                        frames,
                        out,
                        rate,
                    } => {
                        set(&o, field::WAV, wav.as_str());
                        set(&o, field::FRAMES, *frames as f64);
                        set(&o, field::OUT, out.as_str());
                        set(&o, field::RATE, *rate);
                    }
                }
            }
        }
        (o, transfer)
    }
}

impl ToWorker {
    pub fn from_js(msg: &JsValue) -> Result<Self, Malformed> {
        let kind = kind_of(msg);
        let bad = |text: String| Malformed {
            kind: kind.clone(),
            text,
        };
        let request = match kind.as_str() {
            kind::INIT => Request::Init,
            kind::MODEL => {
                let file = get(msg, field::FILE);
                Request::Model(if file.is_undefined() {
                    get(msg, field::BYTES)
                        .dyn_into()
                        .ok()
                        .map(ModelSource::Bytes)
                } else {
                    file.dyn_into().ok().map(ModelSource::File)
                })
            }
            kind::DOWNLOAD => Request::Download,
            kind::FORGET_MODEL => Request::ForgetModel,
            kind::SEPARATE => {
                let mix = mix(msg).map_err(bad)?;
                let session = string(msg, field::SESSION);
                // A capture refuses a `session` of any type, also `null`.
                if matches!(mix, Mix::Capture { .. }) && !get(msg, field::SESSION).is_undefined() {
                    return Err(bad(
                        "a capture's separation names no session: its capture_grow does".into(),
                    ));
                }
                Request::Separate { mix, session }
            }
            kind::CAPTURE_GROW => capture_grow(msg).map_err(bad)?,
            kind::SELFTEST => Request::Selftest {
                base: string(msg, field::BASE),
            },
            kind::BENCH => Request::Bench,
            kind::MP3 => Request::Mp3 {
                name: string(msg, field::NAME),
                source: encode_source(msg).map_err(bad)?,
                kbps: mp3_kbps(msg).map_err(bad)?,
            },
            kind::FLAC => Request::Flac {
                name: string(msg, field::NAME),
                source: encode_source(msg).map_err(bad)?,
            },
            kind::ALAC => Request::Alac {
                name: string(msg, field::NAME),
                source: encode_source(msg).map_err(bad)?,
            },
            kind::AAC => Request::Aac {
                name: string(msg, field::NAME),
                source: encode_source(msg).map_err(bad)?,
            },
            other => return Err(bad(format!("unknown message {other}"))),
        };
        Ok(Self {
            request,
            settings: Settings::read(msg),
        })
    }
}

/// One stem's samples in a [`Reply::Segment`].
#[derive(Clone, Debug)]
pub struct SegmentStem {
    pub name: String,
    pub left: Float32Array,
    pub right: Float32Array,
}

/// The decoded `peaks` field of a [`Reply::Segment`] or a
/// [`Reply::Stored`].
#[derive(Clone, Debug, PartialEq)]
pub enum Peaks {
    /// One list for each stem of the reply, in the order of its stems.
    /// Each list has the same length, which can be 0.
    Columns(Vec<Vec<(f32, f32)>>),
    /// The page cannot use the field.  The text is the cause, for a log
    /// line.  The cause does not cross the wire: the encoder writes no
    /// field for this case, and the worker never makes it.
    Unusable(String),
}

impl Peaks {
    /// The cause that the decoder gives for a reply with no `peaks` field.
    pub const NO_FIELD: &str = "no peaks field";
}

/// A reply from the worker to the page.
#[derive(Clone, Debug)]
pub enum Reply {
    Alive,
    Model {
        ok: bool,
        loaded: bool,
        stored: bool,
        text: String,
    },
    Download {
        done: f64,
        total: f64,
    },
    /// Chunk `done` of `total` took `secs`.  `behind`: while a capture grows,
    /// the chunk took longer than its step of audio, so the separation falls
    /// behind the capture.
    Progress {
        done: u32,
        total: u32,
        secs: f64,
        behind: bool,
    },
    /// Every stem's samples `start..start + n` of a song of `len`.
    Segment {
        start: usize,
        len: usize,
        stems: Vec<SegmentStem>,
        /// The peaks of the new columns of each stem, from the `f32`
        /// samples.  It has the form of the `peaks` of [`Reply::Stored`].
        /// The last `segment` of a song has the column of the frames after
        /// the last whole column.  The page draws the waveform of each
        /// stem from the lists, when the job has a preview.  The decoder
        /// keeps a `segment` whose `peaks` it cannot use, with
        /// [`Peaks::Unusable`].
        peaks: Peaks,
    },
    /// Each stem's file holds `frames` of the song's `len` frames;
    /// `stems` are the stem names in the worker's order.
    Stored {
        frames: usize,
        len: usize,
        stems: Vec<String>,
        /// For each stem, in the order of `stems`: the `(low, high)` of each
        /// new whole column of [`PEAK_COLUMN_FRAMES`] frames, from the
        /// 16-bit values of the stem files.  The last
        /// `stored` of a song also has, as its last pair, the column of the
        /// frames after the last whole column, if there are any.  The
        /// columns have one list for each stem, each of the same length.
        /// The decoder gives [`Peaks::Unusable`] for a missing field and
        /// for each other shape, and keeps the reply.
        /// The page draws the waveform of each stem from the lists, when
        /// the job has a growing sink: the core or the link of a growing
        /// song.  A preview takes no `stored`: it takes the peaks of a
        /// `segment`.
        peaks: Peaks,
    },
    /// Browser storage failed: it could not hold the stems, or could not
    /// give the stored mix.  The separation stopped.
    Unstored {
        text: String,
    },
    Done {
        secs: f64,
    },
    /// The request of type `of` failed.  `path` is the `out` of a stored
    /// encode that the worker refused.  The worker removed nothing.
    Error {
        of: String,
        text: String,
        path: Option<String>,
    },
    Status(String),
    Log(String),
    Selftest {
        ok: bool,
        text: String,
    },
    Bench(String),
    Mp3 {
        name: String,
        file: Encoded,
    },
    Flac {
        name: String,
        file: Encoded,
    },
    Alac {
        name: String,
        file: Encoded,
    },
    Aac {
        name: String,
        file: Encoded,
    },
}

impl Reply {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Alive => kind::ALIVE,
            Self::Model { .. } => kind::MODEL,
            Self::Download { .. } => kind::DOWNLOAD,
            Self::Progress { .. } => kind::PROGRESS,
            Self::Segment { .. } => kind::SEGMENT,
            Self::Stored { .. } => kind::STORED,
            Self::Unstored { .. } => kind::UNSTORED,
            Self::Done { .. } => kind::DONE,
            Self::Error { .. } => kind::ERROR,
            Self::Status(_) => kind::STATUS,
            Self::Log(_) => kind::LOG,
            Self::Selftest { .. } => kind::SELFTEST,
            Self::Bench(_) => kind::BENCH,
            Self::Mp3 { .. } => kind::MP3,
            Self::Flac { .. } => kind::FLAC,
            Self::Alac { .. } => kind::ALAC,
            Self::Aac { .. } => kind::AAC,
        }
    }

    /// The message to post and the buffers to transfer with it.
    pub fn to_js(&self) -> (Object, Array) {
        let o = typed(self.kind());
        let transfer = Array::new();
        match self {
            Self::Alive => {}
            Self::Model {
                ok,
                loaded,
                stored,
                text,
            } => {
                set(&o, field::OK, *ok);
                set(&o, field::LOADED, *loaded);
                set(&o, field::STORED, *stored);
                set(&o, field::TEXT, text.as_str());
            }
            Self::Download { done, total } => {
                set(&o, field::DONE, *done);
                set(&o, field::TOTAL, *total);
            }
            Self::Progress {
                done,
                total,
                secs,
                behind,
            } => {
                set(&o, field::DONE, *done);
                set(&o, field::TOTAL, *total);
                set(&o, field::SECS, *secs);
                set(&o, field::BEHIND, *behind);
            }
            Self::Segment {
                start,
                len,
                stems,
                peaks,
            } => {
                set(&o, field::START, *start as f64);
                set(&o, field::LEN, *len as f64);
                let list = Array::new();
                for s in stems {
                    transfer.push(&s.left.buffer());
                    transfer.push(&s.right.buffer());
                    list.push(&Array::of3(&s.name.as_str().into(), &s.left, &s.right));
                }
                set(&o, field::STEMS, list);
                put_peaks(&o, &transfer, peaks);
            }
            Self::Stored {
                frames,
                len,
                stems,
                peaks,
            } => {
                set(&o, field::FRAMES, *frames as f64);
                set(&o, field::LEN, *len as f64);
                let names: Array = stems.iter().map(|n| JsValue::from_str(n)).collect();
                set(&o, field::STEMS, names);
                put_peaks(&o, &transfer, peaks);
            }
            Self::Unstored { text } => set(&o, field::TEXT, text.as_str()),
            Self::Done { secs } => set(&o, field::SECS, *secs),
            Self::Error { of, text, path } => {
                set(&o, field::OF, of.as_str());
                set(&o, field::TEXT, text.as_str());
                if let Some(path) = path {
                    set(&o, field::PATH, path.as_str());
                }
            }
            Self::Status(text) | Self::Log(text) | Self::Bench(text) => {
                set(&o, field::TEXT, text.as_str())
            }
            Self::Selftest { ok, text } => {
                set(&o, field::OK, *ok);
                set(&o, field::TEXT, text.as_str());
            }
            Self::Mp3 { name, file }
            | Self::Flac { name, file }
            | Self::Alac { name, file }
            | Self::Aac { name, file } => {
                set(&o, field::NAME, name.as_str());
                match file {
                    Encoded::Bytes(bytes) => {
                        set(&o, field::BYTES, bytes);
                        transfer.push(&bytes.buffer());
                    }
                    Encoded::Blob(blob) => set(&o, field::FILE, blob),
                    Encoded::Stored { path } => set(&o, field::PATH, path.as_str()),
                    Encoded::Failed {
                        path,
                        text,
                        in_encoder,
                    } => {
                        set(&o, field::PATH, path.as_str());
                        set(&o, field::FAILED, text.as_str());
                        set(&o, field::IN_ENCODER, *in_encoder);
                    }
                }
            }
        }
        (o, transfer)
    }

    pub fn from_js(msg: &JsValue) -> Result<Self, Malformed> {
        let kind = kind_of(msg);
        let bad = |text: &str| Malformed {
            kind: kind.clone(),
            text: format!("{kind} message: {text}"),
        };
        let text = || string(msg, field::TEXT).unwrap_or_default();
        let flag = |k| get(msg, k).is_truthy();
        let num = |k| number(msg, k).unwrap_or(0.0);
        Ok(match kind.as_str() {
            kind::ALIVE => Self::Alive,
            kind::MODEL => Self::Model {
                ok: flag(field::OK),
                loaded: flag(field::LOADED),
                stored: flag(field::STORED),
                text: text(),
            },
            kind::DOWNLOAD => Self::Download {
                done: num(field::DONE),
                total: num(field::TOTAL),
            },
            kind::PROGRESS => Self::Progress {
                done: num(field::DONE) as u32,
                total: num(field::TOTAL) as u32,
                secs: num(field::SECS),
                // A reply of an older worker has no `behind` (TD-16).
                behind: flag(field::BEHIND),
            },
            kind::SEGMENT => {
                let start = number(msg, field::START).ok_or_else(|| bad("no start"))?;
                let len = number(msg, field::LEN).ok_or_else(|| bad("no len"))?;
                let list: Array = get(msg, field::STEMS)
                    .dyn_into()
                    .map_err(|_| bad("no stems"))?;
                let mut stems = Vec::with_capacity(list.length() as usize);
                for entry in list.iter() {
                    let entry: Array = entry.dyn_into().map_err(|_| bad("malformed stem"))?;
                    let channel = |i| {
                        entry
                            .get(i)
                            .dyn_into::<Float32Array>()
                            .map_err(|_| bad("malformed stem"))
                    };
                    stems.push(SegmentStem {
                        name: entry.get(0).as_string().unwrap_or_default(),
                        left: channel(1)?,
                        right: channel(2)?,
                    });
                }
                let peaks = read_peaks(&get(msg, field::PEAKS), stems.len());
                Self::Segment {
                    start: start as usize,
                    len: len as usize,
                    stems,
                    peaks,
                }
            }
            kind::STORED => {
                let frames = number(msg, field::FRAMES).ok_or_else(|| bad("no frames"))?;
                let len = number(msg, field::LEN).ok_or_else(|| bad("no len"))?;
                let list: Array = get(msg, field::STEMS)
                    .dyn_into()
                    .map_err(|_| bad("no stems"))?;
                let stems = list
                    .iter()
                    .map(|n| n.as_string().ok_or_else(|| bad("a stem name is not text")))
                    .collect::<Result<_, _>>()?;
                let stems: Vec<String> = stems;
                let peaks = read_peaks(&get(msg, field::PEAKS), stems.len());
                Self::Stored {
                    frames: frames as usize,
                    len: len as usize,
                    stems,
                    peaks,
                }
            }
            kind::UNSTORED => Self::Unstored { text: text() },
            kind::DONE => Self::Done {
                secs: num(field::SECS),
            },
            kind::ERROR => Self::Error {
                of: string(msg, field::OF).unwrap_or_default(),
                text: text(),
                path: string(msg, field::PATH),
            },
            kind::STATUS => Self::Status(text()),
            kind::LOG => Self::Log(text()),
            kind::SELFTEST => Self::Selftest {
                ok: flag(field::OK),
                text: text(),
            },
            kind::BENCH => Self::Bench(text()),
            kind::MP3 => Self::Mp3 {
                name: string(msg, field::NAME).unwrap_or_default(),
                file: encoded(msg, &kind).map_err(bad)?,
            },
            kind::FLAC => Self::Flac {
                name: string(msg, field::NAME).unwrap_or_default(),
                file: encoded(msg, &kind).map_err(bad)?,
            },
            kind::ALAC => Self::Alac {
                name: string(msg, field::NAME).unwrap_or_default(),
                file: encoded(msg, &kind).map_err(bad)?,
            },
            kind::AAC => Self::Aac {
                name: string(msg, field::NAME).unwrap_or_default(),
                file: encoded(msg, &kind).map_err(bad)?,
            },
            other => return Err(bad(&format!("unknown type {other:?}"))),
        })
    }
}

fn typed(kind: &str) -> Object {
    let o = Object::new();
    set(&o, field::TYPE, kind);
    o
}

fn set(o: &Object, k: &str, v: impl Into<JsValue>) {
    let _ = Reflect::set(o, &JsValue::from_str(k), &v.into());
}

fn get(o: &JsValue, k: &str) -> JsValue {
    Reflect::get(o, &JsValue::from_str(k)).unwrap_or(JsValue::UNDEFINED)
}

fn string(o: &JsValue, k: &str) -> Option<String> {
    get(o, k).as_string()
}

fn number(o: &JsValue, k: &str) -> Option<f64> {
    get(o, k).as_f64()
}

/// Writes the `peaks` field of a `segment` or a `stored` reply.  Each stem
/// of the columns gets one new `Float32Array` of `low, high` pairs, whose
/// buffer goes in `transfer` (MEM-2).  The columns of a reply of no stems
/// give an empty array.  Unusable peaks get no field.
fn put_peaks(o: &Object, transfer: &Array, peaks: &Peaks) {
    let Peaks::Columns(peaks) = peaks else {
        return;
    };
    let list = Array::new();
    for stem in peaks {
        let flat: Vec<f32> = stem.iter().flat_map(|&(low, high)| [low, high]).collect();
        // A new array of its own, which the message takes.
        let array = Float32Array::from(flat.as_slice());
        transfer.push(&array.buffer());
        list.push(&array);
    }
    set(o, field::PEAKS, list);
}

/// The peaks of a `segment` or a `stored` reply of `stems` stems, from its
/// `peaks` field.  It never fails: a field that it cannot read gives
/// unusable peaks with the cause, and the reply keeps each other part.  A
/// missing field gives the cause [`Peaks::NO_FIELD`]: a reply of an older
/// worker has none (TD-16).
fn read_peaks(field: &JsValue, stems: usize) -> Peaks {
    if field.is_undefined() {
        return Peaks::Unusable(Peaks::NO_FIELD.into());
    }
    match read_columns(field, stems) {
        Ok(columns) => Peaks::Columns(columns),
        Err(cause) => Peaks::Unusable(cause),
    }
}

/// The columns of a `peaks` field: one `Float32Array` for each of the
/// `stems` stems, each of the same even length.  Else the cause.
fn read_columns(field: &JsValue, stems: usize) -> Result<Vec<Vec<(f32, f32)>>, String> {
    let list: &Array = field.dyn_ref().ok_or("peaks is not an array")?;
    if list.length() as usize != stems {
        return Err(format!(
            "peaks has {} arrays for {stems} stems",
            list.length()
        ));
    }
    let mut peaks: Vec<Vec<(f32, f32)>> = Vec::with_capacity(stems);
    for entry in list.iter() {
        let array: Float32Array = entry
            .dyn_into()
            .map_err(|_| "an entry of peaks is not a Float32Array")?;
        #[expect(
            clippy::disallowed_methods,
            reason = "MEM-1: the peaks of one segment, about 9 kB for each stem"
        )]
        let flat = array.to_vec();
        if !flat.len().is_multiple_of(2) {
            return Err(format!(
                "an array of peaks has the odd length {}",
                flat.len()
            ));
        }
        let pairs: Vec<(f32, f32)> = flat.chunks_exact(2).map(|p| (p[0], p[1])).collect();
        if peaks
            .first()
            .is_some_and(|first| first.len() != pairs.len())
        {
            return Err("the arrays of peaks differ in length".into());
        }
        peaks.push(pairs);
    }
    Ok(peaks)
}

fn put_stereo(o: &Object, transfer: &Array, left: &Float32Array, right: &Float32Array) {
    set(o, field::LEFT, left);
    set(o, field::RIGHT, right);
    transfer.push(&left.buffer());
    transfer.push(&right.buffer());
}

/// The number of a capture: a whole number from 0 to `u32::MAX`.
fn capture_number(msg: &JsValue) -> Result<u32, String> {
    number(msg, field::CAPTURE)
        .filter(|c| c.is_finite() && *c >= 0.0 && c.fract() == 0.0 && *c <= f64::from(u32::MAX))
        .map(|c| c as u32)
        .ok_or_else(|| format!("capture must be a whole number from 0 to {}", u32::MAX))
}

/// A `capture_grow` request.  A missing or wrong field is refused, not
/// read as a default (TD-16).
fn capture_grow(msg: &JsValue) -> Result<Request, String> {
    let capture = capture_number(msg)?;
    let session = get(msg, field::SESSION);
    let session = if session.is_undefined() {
        None
    } else {
        Some(session.as_string().ok_or("session must be a path")?)
    };
    let frames = whole_frames(msg)?;
    let end = get(msg, field::END)
        .as_bool()
        .ok_or("end must be true or false")?;
    Ok(Request::CaptureGrow {
        capture,
        session,
        frames,
        end,
    })
}

/// The mix of a `separate` request: a capture if it has `capture`, a
/// stored mix if it has `mix`, else the two arrays.
fn mix(msg: &JsValue) -> Result<Mix, String> {
    let has = |k| !get(msg, k).is_undefined();
    if has(field::CAPTURE) {
        if has(field::MIX) || has(field::LEFT) || has(field::RIGHT) {
            return Err(
                "a separation names a capture, a stored mix or two arrays, one only".into(),
            );
        }
        return Ok(Mix::Capture {
            capture: capture_number(msg)?,
        });
    }
    let path = get(msg, field::MIX);
    if path.is_undefined() {
        let (left, right) = stereo(msg)?;
        return Ok(Mix::Arrays { left, right });
    }
    if !get(msg, field::LEFT).is_undefined() || !get(msg, field::RIGHT).is_undefined() {
        return Err("a separation names a stored mix or two arrays, not both".into());
    }
    let path = path.as_string().ok_or("mix must be a path")?;
    Ok(Mix::Stored {
        path,
        frames: whole_frames(msg)?,
    })
}

/// The `frames` of a message, a whole number from 0 to `usize::MAX`.
fn whole_frames(msg: &JsValue) -> Result<usize, String> {
    // Over `usize::MAX`, `as usize` would saturate: on wasm32, 2^32 - 1.
    // `usize::MAX as f64` rounds up to 2^64 on a 64-bit target, so the
    // bound is the first power of two over `usize::MAX`, which is exact.
    let limit = 2f64.powi(usize::BITS as i32);
    let frames = number(msg, field::FRAMES)
        .filter(|f| f.is_finite() && *f >= 0.0 && f.fract() == 0.0 && *f < limit)
        .ok_or_else(|| {
            format!(
                "frames must be a whole number of frames, at most {}",
                usize::MAX
            )
        })?;
    Ok(frames as usize)
}

/// The source of an `mp3`, `flac`, `alac` or `aac` request: a stored WAV
/// if it has `wav`, else the two arrays.  A missing field is refused, not read as a
/// default (TD-16).
fn encode_source(msg: &JsValue) -> Result<Encode, String> {
    let has = |k| !get(msg, k).is_undefined();
    if !has(field::WAV) {
        if has(field::OUT) || has(field::FRAMES) {
            return Err("an encode with out or frames names its wav".into());
        }
        let (left, right) = stereo(msg)?;
        let rate = if has(field::RATE) {
            Some(whole_rate(msg)?)
        } else {
            None
        };
        return Ok(Encode::Arrays { left, right, rate });
    }
    if has(field::LEFT) || has(field::RIGHT) {
        return Err("an encode names a stored WAV or two arrays, not both".into());
    }
    let wav = string(msg, field::WAV).ok_or("wav must be a path")?;
    let frames = whole_frames(msg)?;
    if !has(field::OUT) {
        return Err("a stored encode names its out file".into());
    }
    let out = string(msg, field::OUT).ok_or("out must be a path")?;
    if !has(field::RATE) {
        return Err("a stored encode names its rate".into());
    }
    let rate = whole_rate(msg)?;
    Ok(Encode::Stored {
        wav,
        frames,
        out,
        rate,
    })
}

/// The `rate` of a message: a whole number of hertz from 1 to `u32::MAX`
/// (nit 2-8 of review round 2 of M8).
fn whole_rate(msg: &JsValue) -> Result<u32, String> {
    number(msg, field::RATE)
        .filter(|r| r.is_finite() && *r >= 1.0 && r.fract() == 0.0 && *r <= f64::from(u32::MAX))
        .map(|r| r as u32)
        .ok_or_else(|| {
            format!(
                "rate must be a whole number of hertz from 1 to {}",
                u32::MAX
            )
        })
}

/// The `kbps` of an `mp3` request: a whole number from 1 to
/// [`MP3_MOST_KBPS`].
fn mp3_kbps(msg: &JsValue) -> Result<u32, String> {
    number(msg, field::KBPS)
        .filter(|k| *k >= 1.0 && k.fract() == 0.0 && *k <= f64::from(MP3_MOST_KBPS))
        .map(|k| k as u32)
        .ok_or_else(|| format!("kbps must be a whole number from 1 to {MP3_MOST_KBPS}"))
}

/// The file of an `mp3`, `flac`, `alac` or `aac` reply: a stored file if
/// it has `path`, else the bytes of an MP3, or the `Blob` of a FLAC or an M4A.
fn encoded(msg: &JsValue, kind: &str) -> Result<Encoded, &'static str> {
    let path = get(msg, field::PATH);
    if !path.is_undefined() {
        let path = path.as_string().ok_or("path must be a path")?;
        let failed = get(msg, field::FAILED);
        if failed.is_undefined() {
            return Ok(Encoded::Stored { path });
        }
        let text = failed.as_string().ok_or("failed must be text")?;
        // A reply of an older worker has no `in_encoder`: a failure of
        // browser storage, as before (TD-16).
        let in_encoder = get(msg, field::IN_ENCODER);
        let in_encoder = if in_encoder.is_undefined() {
            false
        } else {
            in_encoder
                .as_bool()
                .ok_or("in_encoder must be true or false")?
        };
        return Ok(Encoded::Failed {
            path,
            text,
            in_encoder,
        });
    }
    if kind == kind::MP3 {
        return get(msg, field::BYTES)
            .dyn_into()
            .map(Encoded::Bytes)
            .map_err(|_| "no bytes");
    }
    get(msg, field::FILE)
        .dyn_into()
        .map(Encoded::Blob)
        .map_err(|_| "no file")
}

fn stereo(msg: &JsValue) -> Result<(Float32Array, Float32Array), String> {
    let channel = |k: &str| {
        get(msg, k)
            .dyn_into::<Float32Array>()
            .map_err(|_| format!("{k} must be a Float32Array"))
    };
    Ok((channel(field::LEFT)?, channel(field::RIGHT)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each reply's `type`.  `mp3`, `flac`, `alac` and `aac` carry JS values,
    /// which a native test cannot make; the browser tests cover them.
    #[test]
    fn each_reply_names_its_type() {
        let text = || "t".to_string();
        let kinds: Vec<&str> = [
            Reply::Alive,
            Reply::Model {
                ok: true,
                loaded: true,
                stored: true,
                text: text(),
            },
            Reply::Download {
                done: 1.0,
                total: 2.0,
            },
            Reply::Progress {
                done: 1,
                total: 2,
                secs: 0.5,
                behind: false,
            },
            Reply::Segment {
                start: 0,
                len: 4,
                stems: Vec::new(),
                peaks: Peaks::Columns(Vec::new()),
            },
            Reply::Stored {
                frames: 4,
                len: 4,
                stems: vec!["bass".to_string()],
                peaks: Peaks::Columns(vec![vec![(-0.5, 0.5)]]),
            },
            Reply::Unstored { text: text() },
            Reply::Done { secs: 1.0 },
            Reply::Error {
                of: kind::SEPARATE.into(),
                text: text(),
                path: None,
            },
            Reply::Status(text()),
            Reply::Log(text()),
            Reply::Selftest {
                ok: true,
                text: text(),
            },
            Reply::Bench(text()),
        ]
        .iter()
        .map(Reply::kind)
        .collect();
        assert_eq!(
            kinds,
            [
                "alive", "model", "download", "progress", "segment", "stored", "unstored", "done",
                "error", "status", "log", "selftest", "bench"
            ]
        );
    }

    /// Findings 1-11 and 1-12 of review round 1 of M3: each request's
    /// `type`, for the requests that a native test can make.  The arrays of
    /// a mix, an encode and a model file are JS values, so the browser tests
    /// cover those forms.
    #[test]
    fn each_request_names_its_type() {
        let stored = || Encode::Stored {
            wav: "saves/1-1.wav".into(),
            frames: 4,
            out: "saves/1-1.out".into(),
            rate: 44_100,
        };
        let name = || Some("lloyd - mix".to_string());
        let kinds: Vec<&str> = [
            Request::Init,
            Request::Model(None),
            Request::Download,
            Request::ForgetModel,
            Request::Separate {
                mix: Mix::Stored {
                    path: "sessions/1/mix.f32".into(),
                    frames: 4,
                },
                session: None,
            },
            Request::Separate {
                mix: Mix::Capture { capture: 7 },
                session: None,
            },
            Request::CaptureGrow {
                capture: 7,
                session: Some("sessions/1".into()),
                frames: 4,
                end: false,
            },
            Request::Selftest { base: None },
            Request::Bench,
            Request::Mp3 {
                name: name(),
                kbps: 192,
                source: stored(),
            },
            Request::Flac {
                name: name(),
                source: stored(),
            },
            Request::Alac {
                name: name(),
                source: stored(),
            },
        ]
        .iter()
        .map(Request::kind)
        .collect();
        assert_eq!(
            kinds,
            [
                "init",
                "model",
                "download",
                "forget_model",
                "separate",
                "separate",
                "capture_grow",
                "selftest",
                "bench",
                "mp3",
                "flac",
                "alac"
            ]
        );
    }

    /// The capture file's layout, for both sides (review round 1 of M2 of
    /// listen-along, finding 1-5).
    #[test]
    fn the_capture_file_is_src_0_wav_after_a_wav_header() {
        assert_eq!(capture_path("sessions/1"), "sessions/1/src/0.wav");
        assert_eq!(CAPTURE_HEAD_BYTES, 44);
    }

    /// The stem files' layout, for both sides (review round 2 of M3 of
    /// listen-along, finding 2-3).
    #[test]
    fn a_stem_file_has_a_44_byte_header() {
        assert_eq!(STEM_HEAD_BYTES, 44);
    }

    #[test]
    fn a_stem_file_name_keeps_only_safe_characters() {
        assert_eq!(stem_file("bass"), "bass.wav");
        assert_eq!(stem_file("classic drums"), "classic drums.wav");
        assert_eq!(stem_file("lead-vocals"), "lead-vocals.wav");
        assert_eq!(stem_file("a/b:c.d"), "a_b_c_d.wav");
        assert_eq!(stem_file("../acme"), "___acme.wav");
    }

    #[test]
    fn a_file_name_names_a_file_in_its_folder() {
        for (name, is_one) in [
            ("", false),
            ("a", true),
            ("a/b", false),
            (".", false),
            ("..", false),
            ("..a", true),
        ] {
            assert_eq!(is_file_name(name), is_one, "{name:?}");
        }
    }

    #[test]
    fn the_query_sets_numbers_strings_and_flags() {
        let s = Settings::from_query(
            "?chunk=16384&overlap=2&mm=s64&model_url=/x.safetensors&profile=1&bench_quick=0&selftest",
        );
        assert_eq!(s.chunk, Some(16384));
        assert_eq!(s.overlap, Some(2));
        assert_eq!(s.mm.as_deref(), Some("s64"));
        assert_eq!(s.model_url.as_deref(), Some("/x.safetensors"));
        assert!(s.profile);
        assert!(!s.bench_quick, "zero is off");
        assert_eq!(s.selftest, None, "a bare name has no value");
    }

    #[test]
    fn the_query_sets_the_weight_format() {
        let s = Settings::from_query("?bench&bench_quick=1&mm=s64&weights=f16");
        assert_eq!(s.weights.as_deref(), Some("f16"));
        assert_eq!(s.mm.as_deref(), Some("s64"));
        assert_eq!(Settings::from_query("chunk=4").weights, None);
    }

    #[test]
    fn a_number_that_does_not_parse_and_unknown_names_are_ignored() {
        let s = Settings::from_query("chunk=lots&colour=blue&step_limit=2.5&profile=");
        assert_eq!(s.chunk, None);
        assert_eq!(s.step_limit, Some(2.5));
        assert!(!s.profile, "empty is off");
        assert!(!Settings::from_query("profile=0").profile, "zero is off");
        assert!(Settings::from_query("profile=yes").profile);
        assert!(
            Settings::from_query("bench_quick=yes").bench_quick,
            "as profile"
        );
        assert_eq!(
            Settings {
                step_limit: Some(2.5),
                ..Settings::default()
            },
            s
        );
    }
}

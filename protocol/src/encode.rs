//! The messages between the page and its encode worker, which encodes a
//! stem or a mix for a save, or for an extension of the page.
//!
//! Requests ([`EncodeRequest`], page to worker):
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
//!   `encode-error` with the `out` of the request, if it has one, and the worker
//!   removes nothing.
//!
//! Replies ([`EncodeReply`], worker to page):
//! * `{type: "encode-alive"}` once the worker listens.
//! * `{type: "encode-log", text}`: a line for the console of the page.
//! * `{type: "encode-error", of, text, name?, path?}`: the request of type
//!   `of` failed.  `name` is the name of the request, and `path` is the
//!   `out` of a stored encode that the worker refused.  So the page knows
//!   which encode it was.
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
//!   these two, not with `encode-error`, so the page knows which save failed.

use js_sys::{Array, Float32Array, Object, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::Blob;

use crate::{
    Malformed, field as shared, get, kind_of, number, put_stereo, set, stereo, string, typed,
    whole_frames,
};

/// The `type` of each message.
pub mod kind {
    pub const MP3: &str = "mp3";
    pub const FLAC: &str = "flac";
    pub const ALAC: &str = "alac";
    pub const AAC: &str = "aac";
    pub const ALIVE: &str = "encode-alive";
    pub const LOG: &str = "encode-log";
    pub const ERROR: &str = "encode-error";
}

/// Field names, besides those that the crate's root shares.
mod field {
    pub use super::shared::{BYTES, FILE, FRAMES, LEFT, NAME, OF, RIGHT, TEXT};
    pub const RATE: &str = "rate";
    pub const KBPS: &str = "kbps";
    pub const WAV: &str = "wav";
    pub const OUT: &str = "out";
    pub const PATH: &str = "path";
    pub const FAILED: &str = "failed";
    pub const IN_ENCODER: &str = "in_encoder";
}

/// The config of the WebCodecs `AudioEncoder` of an AAC save, without its
/// rate: the codec, the channels, the bit rate and the bit rate mode.  The
/// encode worker encodes with it, and the page probes the encoder with it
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

/// The folder of the save files, at the root of the private file system.
pub const SAVES: &str = "saves";

/// The folder of the files that an extension of the page encodes, at the
/// root of the private file system.
pub const ENCODES: &str = "encodes";

/// The frames of silence at the start of a decoded MP3 of the app: the
/// delay of its encoder and of a decoder.  The worker encodes as many
/// frames of silence after the audio, so a decode loses no frame of it.
pub const MP3_DELAY: usize = 1_057;

/// The highest bitrate of an MP3, in kbit/s.
pub const MP3_MOST_KBPS: u32 = 320;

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

/// A request from the page to the encode worker.
#[derive(Clone, Debug)]
pub enum EncodeRequest {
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

/// A reply of the encode worker.
#[derive(Clone, Debug)]
pub enum EncodeReply {
    Alive,
    Log(String),
    /// The request of type `of` failed.  `name` is its name, and `path` is
    /// the `out` of a stored encode that the worker refused.  The worker
    /// removed nothing.
    Error {
        of: String,
        text: String,
        name: Option<String>,
        path: Option<String>,
    },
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

/// The `out` of a request, also of one that cannot be read: the file that
/// its refusal names.
pub fn out_of(msg: &JsValue) -> Option<String> {
    string(msg, field::OUT)
}

/// The `name` of a request, also of one that cannot be read.  A refusal has
/// it, since the encodes on the memory path have no `out`.
pub fn name_of(msg: &JsValue) -> Option<String> {
    string(msg, field::NAME)
}

impl EncodeRequest {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Mp3 { .. } => kind::MP3,
            Self::Flac { .. } => kind::FLAC,
            Self::Alac { .. } => kind::ALAC,
            Self::Aac { .. } => kind::AAC,
        }
    }

    /// The message to post and the buffers to transfer with it.  A
    /// transferred buffer is unusable on this side afterwards.
    pub fn to_js(&self) -> (Object, Array) {
        let o = typed(self.kind());
        let transfer = Array::new();
        match self {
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

    pub fn from_js(msg: &JsValue) -> Result<Self, Malformed> {
        let kind = kind_of(msg);
        let bad = |text: String| Malformed {
            kind: kind.clone(),
            text,
        };
        Ok(match kind.as_str() {
            kind::MP3 => Self::Mp3 {
                name: string(msg, field::NAME),
                source: encode_source(msg).map_err(bad)?,
                kbps: mp3_kbps(msg).map_err(bad)?,
            },
            kind::FLAC => Self::Flac {
                name: string(msg, field::NAME),
                source: encode_source(msg).map_err(bad)?,
            },
            kind::ALAC => Self::Alac {
                name: string(msg, field::NAME),
                source: encode_source(msg).map_err(bad)?,
            },
            kind::AAC => Self::Aac {
                name: string(msg, field::NAME),
                source: encode_source(msg).map_err(bad)?,
            },
            other => return Err(bad(format!("unknown message {other}"))),
        })
    }
}

impl EncodeReply {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Alive => kind::ALIVE,
            Self::Log(_) => kind::LOG,
            Self::Error { .. } => kind::ERROR,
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
            Self::Log(text) => set(&o, field::TEXT, text.as_str()),
            Self::Error {
                of,
                text,
                name,
                path,
            } => {
                set(&o, field::OF, of.as_str());
                set(&o, field::TEXT, text.as_str());
                if let Some(name) = name {
                    set(&o, field::NAME, name.as_str());
                }
                if let Some(path) = path {
                    set(&o, field::PATH, path.as_str());
                }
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
        Ok(match kind.as_str() {
            kind::ALIVE => Self::Alive,
            kind::LOG => Self::Log(text()),
            kind::ERROR => Self::Error {
                of: string(msg, field::OF).unwrap_or_default(),
                text: text(),
                name: string(msg, field::NAME),
                path: string(msg, field::PATH),
            },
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

/// The source of an `mp3`, `flac`, `alac` or `aac` request: a stored WAV
/// if it has `wav`, else the two arrays.  A missing field is refused, not read
/// as a default (TD-16).  Only the `rate` of two arrays can be missing.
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The `type` of each message that a native test can make.  The arrays
    /// and the files are JS values, so the browser tests cover those forms.
    #[test]
    fn each_message_names_its_type() {
        let stored = || Encode::Stored {
            wav: "saves/1-1.wav".into(),
            frames: 4,
            out: "saves/1-1.out".into(),
            rate: 44_100,
        };
        let name = || Some("lloyd - mix".to_string());
        let kinds = [
            EncodeRequest::Mp3 {
                name: name(),
                kbps: 192,
                source: stored(),
            },
            EncodeRequest::Flac {
                name: name(),
                source: stored(),
            },
            EncodeRequest::Alac {
                name: name(),
                source: stored(),
            },
            EncodeRequest::Aac {
                name: name(),
                source: stored(),
            },
        ]
        .map(|r| r.kind());
        assert_eq!(kinds, ["mp3", "flac", "alac", "aac"]);
        let text = || "t".to_string();
        let replies = [
            EncodeReply::Alive,
            EncodeReply::Log(text()),
            EncodeReply::Error {
                of: kind::FLAC.into(),
                text: text(),
                name: None,
                path: None,
            },
        ]
        .map(|r| r.kind());
        assert_eq!(replies, ["encode-alive", "encode-log", "encode-error"]);
    }
}

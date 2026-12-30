//! The MP3, FLAC, ALAC and AAC encoders of a save (M8 of
//! `plans/completed/stream-from-storage.md`, and M3 of
//! `plans/completed/m4a.md`).
//!
//! An encode reads its audio from one of two sources ([`Encode`]): two
//! transferred arrays (the memory path of a save), or a 16-bit stereo WAV
//! file in the `saves` folder of browser storage (the storage path).  It
//! reads either source one block at a time.  It converts each 16-bit sample
//! of a WAV to `s / 32768`, which is exact, so [`pcm16`] gives the same 16
//! bits back.
//!
//! On the memory path, the reply carries the file: the MP3's bytes, or a
//! `Blob` of the encoded parts of a FLAC or an M4A (ALAC or AAC).  On the
//! storage path, the encoder writes the file to `out` through one
//! `FileSystemSyncAccessHandle`, each write a whole new `Uint8Array`
//! (MEM-5).  It replies with the path ([`Encoded::Stored`]).  At the end of
//! a stored encode, the worker removes the WAV file, also when the encode
//! fails.  A failed stored encode also removes its output, and replies with
//! the reason ([`Encoded::Failed`]), not with `encode-error`.  So the page knows
//! which save failed.  A malformed request gives `encode-error` with its `out`,
//! and the worker removes nothing.  So does a WAV outside `saves/`, or an
//! output outside `saves/` and `encodes/`, the folder of the encodes of an
//! extension of the page.
//!
//! A FLAC encode first reserves the length of its stream header with zeros,
//! since the frame count is not known yet.  It then puts each frame as it is
//! encoded, then the final header in place of the reserve.  It holds no list of encoded parts.
//!
//! An ALAC encode writes an M4A with its head first (fast start): `ftyp`,
//! `moov` and the `mdat` header.  The `m4a` crate gives the length of the
//! head from the frame count.  The encode reserves that length, puts each
//! packet of 4096 frames as it is encoded, then puts the final head in
//! place of the reserve.  It keeps only the packet table, 4 bytes for
//! each packet, since `moov` needs the size of each packet.
//!
//! An AAC encode uses the browser's WebCodecs `AudioEncoder`, and writes an
//! M4A with its `moov` last ([`super::aac`]).  It probes the encoder's delay,
//! puts a lead-in of silence before the source, and waits for the
//! encoder's queue and its output.  Only its failures tell the encoder from
//! browser storage ([`Failure`]).
//!
//! The MP3 exception (D4 of the M8 plan, TD-59).  `rusty_mp3` 1.0.0 keeps
//! every encoded frame until `finish()` at 256 kbps or less on MPEG-1 (its
//! bit reservoir).  So an MP3 encode holds the MP3's frames in WebAssembly
//! memory, about 3.5 times the MP3's size at its peak (TD-59).  The worker
//! writes the packets to the output file after `finish()`, as `next_packet`
//! gives them, so the Info frame is first at every rate.
//!
//! After each encode, the worker logs a `memory: encode` line
//! with its WebAssembly memory before and after (D9 of the M8 plan).

use flacenc::component::{BitRepr, Stream, StreamInfo};
use flacenc::error::Verify;
use flacenc::source::{Context, Fill, FrameBuf};
use js_sys::{Float32Array, Uint8Array};
use m4a::{AlacEncoder, FRAMES_PER_PACKET, Layout, MAX_PACKET_BYTES, Order, SampleEntry};
use stem_protocol::browser::{blob_range, file_at, js_text, wasm_bytes};
use stem_protocol::encode::{ENCODES, Encode, EncodeReply, Encoded, MP3_DELAY, SAVES};
use stem_protocol::pcm16;
use wasm_bindgen::prelude::*;
use web_sys::Blob;

use super::aac::aac_into;
use super::{log, send};

#[wasm_bindgen(inline_js = r#"
async function folder_and_name(path) {
  const parts = path.split("/").filter((s) => s);
  const name = parts.pop();
  let d = await navigator.storage.getDirectory();
  for (const p of parts) d = await d.getDirectoryHandle(p);
  return [d, name];
}
export async function out_open(path) {
  const [d, name] = await folder_and_name(path);
  const h = await (await d.getFileHandle(name, { create: true })).createSyncAccessHandle();
  try { await h.truncate(0); }
  catch (e) { try { await h.close(); } catch (_) {} throw e; }
  return h;
}
// `write` returns the bytes written.  Old browsers return a promise, so
// it is awaited, as `flush` and `close` are.
export async function out_write(h, bytes, at) {
  const n = await h.write(bytes, { at });
  if (n !== bytes.byteLength) throw new Error(`wrote ${n} of ${bytes.byteLength} bytes`);
}
export async function out_close(h) {
  try { await h.flush(); }
  finally { await h.close(); }
}
export async function out_drop(h) {
  try { await h.close(); } catch (_) {}
}
export async function save_remove(path) {
  try { const [d, name] = await folder_and_name(path); await d.removeEntry(name); return true; }
  catch (e) { return e.name === "NotFoundError"; }
}
// The worker's JS heap after a garbage collection, where Chrome gives
// `performance.memory` here and `gc` is exposed; else null.
export function js_heap() {
  const m = globalThis.performance && performance.memory;
  if (!m) return null;
  if (typeof globalThis.gc === "function") globalThis.gc();
  return m.usedJSHeapSize;
}
"#)]
extern "C" {
    /// A sync access handle on the file at `path`, made if missing, and
    /// emptied.
    #[wasm_bindgen(catch)]
    async fn out_open(path: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn out_write(h: &JsValue, bytes: &Uint8Array, at: f64) -> Result<(), JsValue>;
    /// Flushes and closes the handle.
    #[wasm_bindgen(catch)]
    async fn out_close(h: &JsValue) -> Result<(), JsValue>;
    /// Closes the handle, and ignores a failure.
    async fn out_drop(h: &JsValue);
    /// Removes the file at `path`: whether it is gone.
    async fn save_remove(path: &str) -> JsValue;
    fn js_heap() -> Option<f64>;
}

/// Frames of each channel that an MP3 encode reads at a time: 16 MP3
/// frames, 72 KB for each channel of floats.
pub(super) const MP3_BLOCK: usize = 1152 * 16;

/// Frames of each channel in one FLAC frame.  RFC 9639's streamable subset
/// allows 4,608 at 48 kHz or less, so every player reads the file.
pub(super) const FLAC_BLOCK: usize = 4096;

/// FLAC frames that an encode reads at a time.  Each read has a fixed cost,
/// and reads of one frame took about a tenth of an encode.  The bytes of a
/// read stay outside WebAssembly memory, which gets one frame at a time.
pub(super) const FLAC_BATCH: usize = 8;

/// Bytes of the header of a 16-bit stereo WAV that the page writes.
const WAV_HEADER_BYTES: usize = 44;
/// Bytes of one frame of a 16-bit stereo WAV.
const WAV_FRAME_BYTES: usize = 4;

/// The four encoders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Codec {
    Mp3 {
        /// The bitrate, in kbit/s.
        kbps: u32,
    },
    Flac,
    /// Apple Lossless (ALAC) in an M4A.
    Alac,
    /// AAC-LC in an M4A, from the browser's `AudioEncoder`.
    Aac,
}

impl Codec {
    pub(super) fn kind(self) -> &'static str {
        match self {
            Codec::Mp3 { .. } => stem_protocol::encode::kind::MP3,
            Codec::Flac => stem_protocol::encode::kind::FLAC,
            Codec::Alac => stem_protocol::encode::kind::ALAC,
            Codec::Aac => stem_protocol::encode::kind::AAC,
        }
    }

    /// The extension of the file, for the default name of a reply.
    pub(super) fn extension(self) -> &'static str {
        match self {
            Codec::Mp3 { .. } => "mp3",
            Codec::Flac => "flac",
            Codec::Alac => "m4a",
            Codec::Aac => "m4a",
        }
    }

    fn reply(self, name: String, file: Encoded) -> EncodeReply {
        match self {
            Codec::Mp3 { .. } => EncodeReply::Mp3 { name, file },
            Codec::Flac => EncodeReply::Flac { name, file },
            Codec::Alac => EncodeReply::Alac { name, file },
            Codec::Aac => EncodeReply::Aac { name, file },
        }
    }
}

/// The audio of an encode, read one block at a time.
pub(super) enum Input {
    Arrays([Float32Array; 2]),
    /// A 16-bit stereo WAV file of `frames` frames, as a `File` of its
    /// state at the open.
    Wav {
        file: Blob,
        frames: usize,
    },
}

impl Input {
    /// Opens the WAV file at `path`, and checks that it holds `frames`
    /// frames.
    #[cfg_attr(mutants, mutants::skip)]
    async fn wav(path: &str, frames: usize) -> Result<Self, String> {
        let file = file_at(path)
            .await
            .map_err(|e| format!("the WAV file could not be opened: {}", js_text(&e)))?;
        // In f64: the bytes of a long song do not fit a wasm32 usize.
        let want = WAV_HEADER_BYTES as f64 + WAV_FRAME_BYTES as f64 * frames as f64;
        if file.size() != want {
            return Err(format!(
                "the WAV file holds {} bytes, not the {want} bytes of {frames} frames",
                file.size()
            ));
        }
        Ok(Self::Wav { file, frames })
    }

    #[cfg_attr(mutants, mutants::skip)]
    pub(super) fn frames(&self) -> usize {
        match self {
            Self::Arrays([left, right]) => left.length().min(right.length()) as usize,
            Self::Wav { frames, .. } => *frames,
        }
    }

    /// Reads the frames from `at` into `left` and `right`, which have the
    /// same length.
    #[cfg_attr(mutants, mutants::skip)]
    pub(super) fn read(
        &self,
        at: usize,
        left: &mut [f32],
        right: &mut [f32],
    ) -> Result<(), String> {
        self.part(at, left.len())?.copy_to(0, left, right);
        Ok(())
    }

    /// The `n` frames from `at`, held outside WebAssembly memory.
    #[cfg_attr(mutants, mutants::skip)]
    fn part(&self, at: usize, n: usize) -> Result<Part, String> {
        match self {
            Self::Arrays([l, r]) => {
                let (start, end) = (at as u32, (at + n) as u32);
                Ok(Part::Arrays([
                    l.subarray(start, end),
                    r.subarray(start, end),
                ]))
            }
            Self::Wav { file, .. } => {
                let byte =
                    |frame: usize| WAV_HEADER_BYTES as f64 + WAV_FRAME_BYTES as f64 * frame as f64;
                let bytes = blob_range(file, byte(at), byte(at + n))
                    .map_err(|e| format!("the WAV file could not be read: {}", js_text(&e)))?;
                if bytes.length() as usize != WAV_FRAME_BYTES * n {
                    return Err(format!(
                        "the WAV file gave {} bytes of frames {at} to {}, not {}",
                        bytes.length(),
                        at + n,
                        WAV_FRAME_BYTES * n
                    ));
                }
                Ok(Part::Pcm(bytes))
            }
        }
    }
}

/// Frames of an [`Input`], in JS arrays.
enum Part {
    Arrays([Float32Array; 2]),
    /// The bytes of 16-bit stereo frames.
    Pcm(Uint8Array),
}

impl Part {
    /// Copies the frames from `at` of the part into `left` and `right`, which
    /// have the same length.
    #[cfg_attr(mutants, mutants::skip)]
    fn copy_to(&self, at: usize, left: &mut [f32], right: &mut [f32]) {
        let end = at + left.len();
        match self {
            Self::Arrays([l, r]) => {
                l.subarray(at as u32, end as u32).copy_to(left);
                r.subarray(at as u32, end as u32).copy_to(right);
            }
            Self::Pcm(bytes) => {
                let byte = |frame: usize| (WAV_FRAME_BYTES * frame) as u32;
                #[expect(
                    clippy::disallowed_methods,
                    reason = "MEM-1: one block of the WAV file, not the song"
                )]
                let bytes = bytes.subarray(byte(at), byte(end)).to_vec();
                let sample = |k: usize| f32::from(i16::from_le_bytes([bytes[k], bytes[k + 1]]));
                for (f, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
                    *l = sample(WAV_FRAME_BYTES * f) / 32768.0;
                    *r = sample(WAV_FRAME_BYTES * f + 2) / 32768.0;
                }
            }
        }
    }
}

/// The output file of a stored encode, written through one sync access
/// handle.
pub(super) struct OutFile {
    handle: JsValue,
    path: String,
    /// Bytes written from the start.
    at: f64,
}

impl OutFile {
    #[cfg_attr(mutants, mutants::skip)]
    pub(super) async fn open(path: &str) -> Result<Self, String> {
        let handle = out_open(path)
            .await
            .map_err(|e| format!("the output file could not be opened: {}", js_text(&e)))?;
        Ok(Self {
            handle,
            path: path.into(),
            at: 0.0,
        })
    }

    /// Writes `bytes` after the bytes so far.
    #[cfg_attr(mutants, mutants::skip)]
    async fn append(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.write_at(bytes, self.at).await?;
        self.at += bytes.len() as f64;
        Ok(())
    }

    /// Writes the JS array `whole` after the bytes so far.  The caller
    /// makes `whole` as a new array, never a view (MEM-5).
    #[cfg_attr(mutants, mutants::skip)]
    async fn append_array(&mut self, whole: &Uint8Array) -> Result<(), String> {
        self.write_array(whole, self.at).await?;
        self.at += f64::from(whole.length());
        Ok(())
    }

    /// Writes `bytes` at `at`, as a new array of their own, never a view
    /// of WebAssembly memory (MEM-5).
    #[cfg_attr(mutants, mutants::skip)]
    async fn write_at(&self, bytes: &[u8], at: f64) -> Result<(), String> {
        self.write_array(&Uint8Array::from(bytes), at).await
    }

    #[cfg_attr(mutants, mutants::skip)]
    async fn write_array(&self, whole: &Uint8Array, at: f64) -> Result<(), String> {
        out_write(&self.handle, whole, at)
            .await
            .map_err(|e| format!("the output file could not be written: {}", js_text(&e)))
    }

    #[cfg_attr(mutants, mutants::skip)]
    pub(super) async fn close(&self) -> Result<(), String> {
        out_close(&self.handle)
            .await
            .map_err(|e| format!("the output file could not be closed: {}", js_text(&e)))
    }

    /// Closes the handle and removes the file.
    #[cfg_attr(mutants, mutants::skip)]
    async fn abandon(&self) {
        out_drop(&self.handle).await;
        save_remove(&self.path).await;
    }
}

/// Bytes of each write of zeros that [`EncodeOut::reserve`] makes on the
/// storage path.
const RESERVE_BLOCK: usize = 64 * 1024;

/// Where a FLAC or an ALAC encode puts its head and its frames or packets:
/// the sink.
pub(super) enum EncodeOut {
    /// Each part as a `Uint8Array` in a JS array, for one `Blob` at the
    /// end (the memory path).
    Parts(js_sys::Array),
    File(OutFile),
}

impl EncodeOut {
    #[cfg_attr(mutants, mutants::skip)]
    pub(super) async fn put(&mut self, bytes: &[u8]) -> Result<(), String> {
        match self {
            Self::Parts(parts) => {
                parts.push(&Uint8Array::from(bytes));
                Ok(())
            }
            Self::File(file) => file.append(bytes).await,
        }
    }

    /// Puts the JS array `whole`, which the caller made as a new array,
    /// never a view (MEM-5).  On the storage path, it is written as it is.
    /// On the memory path, it is the part.  So WebAssembly memory never
    /// holds its bytes.
    #[cfg_attr(mutants, mutants::skip)]
    pub(super) async fn put_array(&mut self, whole: &Uint8Array) -> Result<(), String> {
        match self {
            Self::Parts(parts) => {
                parts.push(whole);
                Ok(())
            }
            Self::File(file) => file.append_array(whole).await,
        }
    }

    /// Puts `len` zero bytes, as one unit that [`Self::replace_head`]
    /// replaces.  Call it first in an encode, before each `put`.  JS makes
    /// the zeros, so WebAssembly memory never holds them.  On the storage
    /// path, each write is a new array of at most [`RESERVE_BLOCK`] bytes
    /// (MEM-5).
    #[cfg_attr(mutants, mutants::skip)]
    pub(super) async fn reserve(&mut self, len: usize) -> Result<(), String> {
        match self {
            Self::Parts(parts) => {
                parts.push(&Uint8Array::new_with_length(len as u32));
                Ok(())
            }
            Self::File(file) => {
                for start in (0..len).step_by(RESERVE_BLOCK) {
                    let n = RESERVE_BLOCK.min(len - start);
                    file.append_array(&Uint8Array::new_with_length(n as u32))
                        .await?;
                }
                Ok(())
            }
        }
    }

    /// Puts the final head in place of the reserve: part 0 on the memory
    /// path, the bytes from 0 on the storage path.  So the reserve must be
    /// the first put of the encode, with the length of `bytes`.
    #[cfg_attr(mutants, mutants::skip)]
    pub(super) async fn replace_head(&mut self, bytes: &[u8]) -> Result<(), String> {
        match self {
            Self::Parts(parts) => {
                parts.set(0, Uint8Array::from(bytes).into());
                Ok(())
            }
            Self::File(file) => file.write_at(bytes, 0.0).await,
        }
    }
}

/// Why an encode failed, and whether the encoder failed, not a read or a
/// write of browser storage.  Only the AAC encode tells an encoder failure
/// apart: a second encode in memory would fail the same way.  The other
/// encoders fail only on inputs that the app does not send.
#[derive(Debug)]
pub(super) struct Failure {
    pub(super) text: String,
    pub(super) in_encoder: bool,
}

impl Failure {
    /// A failure of the encoder.
    pub(super) fn encoder(text: String) -> Self {
        Self {
            text,
            in_encoder: true,
        }
    }
}

/// A failure of a read or a write, or of an encoder other than AAC.
impl From<String> for Failure {
    fn from(text: String) -> Self {
        Self {
            text,
            in_encoder: false,
        }
    }
}

/// Encodes one stem or mix (`{type: "mp3"}`, `{type: "flac"}`,
/// `{type: "alac"}` or `{type: "aac"}`) and replies with its file.  An error is a malformed
/// request, or a failed encode on the memory path, for an
/// `encode-error` reply.
#[cfg_attr(mutants, mutants::skip)]
pub(super) async fn encode(
    codec: Codec,
    name: Option<String>,
    source: Encode,
) -> Result<(), String> {
    let name = name.unwrap_or_else(|| format!("stem.{}", codec.extension()));
    let before = wasm_bytes();
    match source {
        Encode::Arrays { left, right, rate } => {
            let rate = rate.unwrap_or(44_100);
            let input = Input::Arrays([left, right]);
            let (file, size) = match codec {
                Codec::Mp3 { kbps } => {
                    let bytes = mp3_bytes(&input, rate, kbps)?;
                    let size = bytes.length() as f64;
                    (Encoded::Bytes(bytes), size)
                }
                Codec::Flac => {
                    let blob = flac_blob(&input, rate).await?;
                    let size = blob.size();
                    (Encoded::Blob(blob), size)
                }
                Codec::Alac => {
                    let blob = alac_blob(&input, rate).await?;
                    let size = blob.size();
                    (Encoded::Blob(blob), size)
                }
                Codec::Aac => {
                    let blob = aac_blob(&input, rate).await.map_err(|f| f.text)?;
                    let size = blob.size();
                    (Encoded::Blob(blob), size)
                }
            };
            log_memory(codec, &name, before, size);
            send(codec.reply(name, file));
        }
        Encode::Stored {
            wav,
            frames,
            out,
            rate,
        } => {
            if !is_file_in(SAVES, &wav) {
                return Err(format!("wav must be a file in {SAVES}/, not {wav:?}"));
            }
            if !is_file_in(SAVES, &out) && !is_file_in(ENCODES, &out) {
                return Err(format!(
                    "out must be a file in {SAVES}/ or {ENCODES}/, not {out:?}"
                ));
            }
            if wav == out {
                return Err("wav and out must be two files".into());
            }
            let written = stored(codec, &wav, frames, &out, rate).await;
            save_remove(&wav).await;
            let file = match written {
                Ok(size) => {
                    log_memory(codec, &out, before, size);
                    Encoded::Stored { path: out }
                }
                Err(Failure { text, in_encoder }) => {
                    log_memory(codec, &out, before, 0.0);
                    Encoded::Failed {
                        path: out,
                        text,
                        in_encoder,
                    }
                }
            };
            send(codec.reply(name, file));
        }
    }
    Ok(())
}

/// Whether `path` names a file in the root's folder `folder`, so that a
/// page bug cannot remove or replace a session file.
fn is_file_in(folder: &str, path: &str) -> bool {
    path.strip_prefix(folder)
        .and_then(|rest| rest.strip_prefix('/'))
        .is_some_and(stem_protocol::is_file_name)
}

/// Encodes the WAV file at `wav` into the file at `out`: the bytes written.
/// On a failure, it leaves no file at `out`.
#[cfg_attr(mutants, mutants::skip)]
async fn stored(
    codec: Codec,
    wav: &str,
    frames: usize,
    out: &str,
    rate: u32,
) -> Result<f64, Failure> {
    let input = Input::wav(wav, frames).await?;
    let mut file = match OutFile::open(out).await {
        Ok(file) => file,
        Err(e) => {
            save_remove(out).await;
            return Err(e.into());
        }
    };
    let written: Result<(), Failure> = match codec {
        Codec::Mp3 { kbps } => mp3_into(&input, rate, kbps, &mut file)
            .await
            .map_err(Failure::from),
        Codec::Flac | Codec::Alac | Codec::Aac => {
            let mut sink = EncodeOut::File(file);
            let written = match codec {
                Codec::Flac => flac_into(&input, rate, &mut sink)
                    .await
                    .map_err(Failure::from),
                Codec::Alac => alac_into(&input, rate, &mut sink)
                    .await
                    .map_err(Failure::from),
                Codec::Aac => aac_into(&input, rate, &mut sink).await,
                Codec::Mp3 { .. } => unreachable!("an MP3 writes to its file"),
            };
            let EncodeOut::File(back) = sink else {
                unreachable!("a file stays a file")
            };
            file = back;
            written
        }
    };
    let closed = match written {
        Ok(()) => file.close().await.map_err(Failure::from),
        Err(e) => Err(e),
    };
    match closed {
        Ok(()) => Ok(file.at),
        Err(e) => {
            file.abandon().await;
            Err(e)
        }
    }
}

/// The MP3 encoder after it has taken every block of `input` and
/// finished.  Silence of [`MP3_DELAY`] frames follows the audio: a decoded
/// MP3 starts that late, and without the silence it loses the last frames.
#[cfg_attr(mutants, mutants::skip)]
fn mp3_encoder(input: &Input, rate: u32, kbps: u32) -> Result<rusty_mp3::Mp3Encoder, String> {
    let frames = input.frames();
    let mut enc = rusty_mp3::Mp3Encoder::new(rusty_mp3::Mp3EncoderConfig {
        bitrate_kbps: kbps,
        vbr_quality: None,
    });
    let (mut l, mut r) = (vec![0.0; MP3_BLOCK], vec![0.0; MP3_BLOCK]);
    let mut pcm = Vec::with_capacity(2 * MP3_BLOCK);
    let mut at = 0;
    // At least one push, so an unsupported rate fails with no samples too.
    loop {
        let n = MP3_BLOCK.min(frames - at);
        input.read(at, &mut l[..n], &mut r[..n])?;
        pcm.clear();
        for (a, b) in l[..n].iter().zip(&r[..n]) {
            pcm.push(*a);
            pcm.push(*b);
        }
        enc.push_pcm_f32(&pcm, 2, rate)
            .map_err(|e| format!("MP3 encoder: {e:?}"))?;
        at += n;
        if at == frames {
            break;
        }
    }
    pcm.clear();
    pcm.resize(2 * MP3_DELAY, 0.0);
    enc.push_pcm_f32(&pcm, 2, rate)
        .map_err(|e| format!("MP3 encoder: {e:?}"))?;
    enc.finish();
    Ok(enc)
}

/// The MP3 of `input`, for the reply of the memory path.
#[cfg_attr(mutants, mutants::skip)]
fn mp3_bytes(input: &Input, rate: u32, kbps: u32) -> Result<Uint8Array, String> {
    let mut enc = mp3_encoder(input, rate, kbps)?;
    let mut out = Vec::new();
    while let Ok(packet) = enc.next_packet() {
        out.extend_from_slice(&packet);
    }
    Ok(Uint8Array::from(out.as_slice()))
}

/// Writes the MP3 of `input` to `file`, one packet at a time, with no
/// copy of the file of its own.
#[cfg_attr(mutants, mutants::skip)]
async fn mp3_into(input: &Input, rate: u32, kbps: u32, file: &mut OutFile) -> Result<(), String> {
    let mut enc = mp3_encoder(input, rate, kbps)?;
    while let Ok(packet) = enc.next_packet() {
        file.append(&packet).await?;
    }
    Ok(())
}

/// The FLAC of `input`, for the reply of the memory path: a `Blob` of its
/// parts, which stay outside WebAssembly memory.
#[cfg_attr(mutants, mutants::skip)]
async fn flac_blob(input: &Input, rate: u32) -> Result<Blob, String> {
    let mut out = EncodeOut::Parts(js_sys::Array::new());
    flac_into(input, rate, &mut out).await?;
    let EncodeOut::Parts(parts) = out else {
        unreachable!("parts stay parts")
    };
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("audio/flac");
    Blob::new_with_u8_array_sequence_and_options(&parts, &options)
        .map_err(|e| format!("FLAC file: {e:?}"))
}

/// Encodes `input` as a 16-bit FLAC into `out`: a reserve of the stream
/// header's length, each frame as soon as it is encoded, then the final
/// stream header in place of the reserve.  It reads [`FLAC_BATCH`] frames at
/// a time, and WebAssembly memory holds one of them.  So it never holds the
/// samples or the file (MEM-1, MEM-4).
#[cfg_attr(mutants, mutants::skip)]
async fn flac_into(input: &Input, rate: u32, out: &mut EncodeOut) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Debug| format!("FLAC encoder: {e:?}");
    let frames = input.frames();
    if frames == 0 {
        return Err("FLAC encoder: the stem has no samples".into());
    }
    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|e| fail(&e))?;
    let mut info = StreamInfo::new(rate as usize, 2, 16).map_err(|e| fail(&e))?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    // The frame count, the sizes and the MD5 are not known yet, so this
    // header gives only the length of the reserve.
    Stream::with_stream_info(info.clone())
        .write(&mut sink)
        .map_err(|e| fail(&e))?;
    let header_bytes = sink.as_slice().len();
    out.reserve(header_bytes).await?;
    let mut block = FrameBuf::with_size(2, FLAC_BLOCK).map_err(|e| fail(&e))?;
    let mut md5 = Context::new(16, 2);
    let batch = FLAC_BATCH * FLAC_BLOCK;
    let (mut l, mut r) = (vec![0.0; FLAC_BLOCK], vec![0.0; FLAC_BLOCK]);
    let mut interleaved = Vec::with_capacity(2 * FLAC_BLOCK);
    let mut number = 0;
    for start in (0..frames).step_by(batch) {
        let held = batch.min(frames - start);
        let part = input.part(start, held)?;
        for at in (0..held).step_by(FLAC_BLOCK) {
            let n = FLAC_BLOCK.min(held - at);
            part.copy_to(at, &mut l[..n], &mut r[..n]);
            interleaved.clear();
            for (a, b) in l[..n].iter().zip(&r[..n]) {
                interleaved.push(pcm16(*a));
                interleaved.push(pcm16(*b));
            }
            (&mut block, &mut md5)
                .fill_interleaved(&interleaved)
                .map_err(|e| fail(&e))?;
            let frame = flacenc::encode_fixed_size_frame(&config, &block, number, &info)
                .map_err(|e| fail(&e))?;
            number += 1;
            info.update_frame_info(&frame);
            sink.clear();
            frame.write(&mut sink).map_err(|e| fail(&e))?;
            out.put(sink.as_slice()).await?;
        }
    }
    info.set_md5_digest(&md5.md5_digest());
    // flacenc gives a short last block as the minimum, which RFC 9639 (8.2)
    // excludes; Symphonia then reads the stream as variable-blocksize, and
    // refuses every frame.
    info.set_block_sizes(FLAC_BLOCK, FLAC_BLOCK)
        .map_err(|e| fail(&e))?;
    sink.clear();
    Stream::with_stream_info(info)
        .write(&mut sink)
        .map_err(|e| fail(&e))?;
    if sink.as_slice().len() != header_bytes {
        return Err(format!(
            "FLAC encoder: the stream header grew from {header_bytes} to {} bytes",
            sink.as_slice().len()
        ));
    }
    out.replace_head(sink.as_slice()).await
}

/// The AAC M4A of `input`, for the reply of the memory path: a `Blob` of
/// its parts, which stay outside WebAssembly memory.
#[cfg_attr(mutants, mutants::skip)]
async fn aac_blob(input: &Input, rate: u32) -> Result<Blob, Failure> {
    let mut out = EncodeOut::Parts(js_sys::Array::new());
    aac_into(input, rate, &mut out).await?;
    let EncodeOut::Parts(parts) = out else {
        unreachable!("parts stay parts")
    };
    m4a_blob(&parts).map_err(Failure::from)
}

/// A `Blob` of type `audio/mp4` of the M4A `parts`.
fn m4a_blob(parts: &js_sys::Array) -> Result<Blob, String> {
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("audio/mp4");
    Blob::new_with_u8_array_sequence_and_options(parts, &options)
        .map_err(|e| format!("M4A file: {e:?}"))
}

/// The ALAC M4A of `input`, for the reply of the memory path: a `Blob` of
/// its parts, which stay outside WebAssembly memory.
#[cfg_attr(mutants, mutants::skip)]
async fn alac_blob(input: &Input, rate: u32) -> Result<Blob, String> {
    let mut out = EncodeOut::Parts(js_sys::Array::new());
    alac_into(input, rate, &mut out).await?;
    let EncodeOut::Parts(parts) = out else {
        unreachable!("parts stay parts")
    };
    m4a_blob(&parts)
}

/// Encodes `input` as a 16-bit ALAC M4A into `out`, with its head first
/// (fast start).  It puts a reserve of the head's length, then each packet
/// as soon as it is encoded, then the final head in place of the reserve.
/// It keeps only the packet table, 4 bytes for each packet of 4096 frames.
/// So WebAssembly memory never holds the samples or the file (MEM-1,
/// MEM-4).
#[cfg_attr(mutants, mutants::skip)]
async fn alac_into(input: &Input, rate: u32, out: &mut EncodeOut) -> Result<(), String> {
    let frames = input.frames();
    if frames == 0 {
        return Err("ALAC encoder: the stem has no samples".into());
    }
    let layout = Layout::new(
        m4a::Codec::Alac,
        frames as u64,
        rate,
        None,
        Order::FastStart,
    )
    .map_err(|e| format!("ALAC encoder: {e}"))?;
    out.reserve(layout.head_len()).await?;
    let (sizes, cookie) = alac_packets(input, rate, layout.packets(), out).await?;
    alac_end(&layout, &sizes, cookie, out).await
}

/// The end of an ALAC encode: makes the final head from the packet table
/// `sizes` and the magic `cookie`, and puts it in place of the reserve.
/// Above about 10,000 packets, this is the peak of the encode: the sizes
/// and the head live together.  So it holds only the head, of
/// `head_len()` bytes, beside the sizes.
#[cfg_attr(mutants, mutants::skip)]
pub(super) async fn alac_end(
    layout: &Layout,
    sizes: &[u32],
    cookie: [u8; 24],
    out: &mut EncodeOut,
) -> Result<(), String> {
    let head = layout
        .head(&SampleEntry::Alac { cookie }, sizes)
        .map_err(|e| format!("ALAC encoder: {e}"))?;
    if head.len() != layout.head_len() {
        return Err(format!(
            "ALAC encoder: the head grew from {} to {} bytes",
            layout.head_len(),
            head.len()
        ));
    }
    out.replace_head(&head).await
}

/// Puts the ALAC packets of `input` into `out`, one packet of 4096 frames
/// at a time: the packet table of the `packets` sizes, and the magic
/// cookie.  Its block buffers and the encoder are freed when it returns,
/// before the head is made.
#[cfg_attr(mutants, mutants::skip)]
async fn alac_packets(
    input: &Input,
    rate: u32,
    packets: usize,
    out: &mut EncodeOut,
) -> Result<(Vec<u32>, [u8; 24]), String> {
    let frames = input.frames();
    let mut encoder = AlacEncoder::new(rate);
    // Made once with its final capacity, so it never grows by doubling.
    let mut sizes = Vec::with_capacity(packets);
    let mut packet = Vec::with_capacity(MAX_PACKET_BYTES);
    let (mut l, mut r) = (vec![0.0; FRAMES_PER_PACKET], vec![0.0; FRAMES_PER_PACKET]);
    let mut interleaved = Vec::with_capacity(2 * FRAMES_PER_PACKET);
    for at in (0..frames).step_by(FRAMES_PER_PACKET) {
        let n = FRAMES_PER_PACKET.min(frames - at);
        input.read(at, &mut l[..n], &mut r[..n])?;
        interleaved.clear();
        for (a, b) in l[..n].iter().zip(&r[..n]) {
            interleaved.push(pcm16(*a) as i16);
            interleaved.push(pcm16(*b) as i16);
        }
        let size = encoder.encode(&interleaved, &mut packet);
        out.put(&packet).await?;
        sizes.push(size as u32);
        packet.clear();
    }
    Ok((sizes, encoder.cookie()))
}

/// The `fma` that `f64::mul_add` calls in this worker (decision 0039).
/// wasm32 has no instruction for it, so the compiler's library gives a
/// software one, which rounds once.  That took most of the time of a FLAC
/// encode.  This one is a product and a sum, so it rounds twice.
///
/// DANGER: each new caller of `f64::mul_add` in this worker, also in a crate
/// that it uses, gets the two roundings.  Code that needs one rounding gives
/// wrong results.  So this worker does the encodes and nothing else.  Today
/// only the LPC step of `flacenc` calls it.  There the predictor can differ
/// in its last bits.  So the bytes of a FLAC can differ, as in two of six
/// measured files, but each stays lossless.
///
/// The library's symbol is weak, so that a program can replace it.  The name
/// holds for the whole WebAssembly module, not for one crate of it.
#[unsafe(no_mangle)]
extern "C" fn fma(a: f64, b: f64, c: f64) -> f64 {
    a * b + c
}

/// Logs `memory: encode <codec> <what>: wasm <before> to <after> bytes,
/// file <bytes> bytes`, and the JS heap where Chrome gives it here (D9 of
/// the M8 plan).  `xtask e2e save` reads it.
#[cfg_attr(mutants, mutants::skip)]
fn log_memory(codec: Codec, what: &str, before: f64, file: f64) {
    let heap = js_heap().map_or(String::new(), |h| format!(", JS heap {h} bytes after gc"));
    log(&format!(
        "memory: encode {} {what}: wasm {before} to {} bytes, file {file} bytes{heap}",
        codec.kind(),
        wasm_bytes()
    ));
}

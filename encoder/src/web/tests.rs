//! Browser tests of the encodes and of their messages, run in a dedicated
//! worker (`cargo run -p xtask -- web-test`).
//!
//! The tests share one worker and its origin's private file system, so
//! each starts from an empty one, and they run one at a time.

#![expect(
    clippy::disallowed_methods,
    reason = "MEM-1: test code, which does not ship"
)]

use super::encode::{
    Codec, EncodeOut, FLAC_BATCH, FLAC_BLOCK, MP3_BLOCK, OutFile, alac_end, encode,
};
use super::*;
use js_sys::{Float32Array, Object, Reflect, Uint8Array};
use m4a::FRAMES_PER_PACKET;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::{Cell, RefCell};
use stem_protocol::encode::{Encode, Encoded, MP3_DELAY};
use stem_protocol::pcm16;
use wasm_bindgen_test::*;
use web_sys::Blob;

wasm_bindgen_test_configure!(run_in_dedicated_worker);

thread_local! {
    /// Every message the worker would have posted to the page.
    pub(super) static SENT: RefCell<Vec<JsValue>> = const { RefCell::new(Vec::new()) };
    /// Heap bytes allocated and not yet freed.
    static LIVE: Cell<usize> = const { Cell::new(0) };
    /// The most `LIVE` has been since a test set it.
    static PEAK: Cell<usize> = const { Cell::new(0) };
}

/// Keeps `LIVE` and `PEAK` for every test in this binary.  Only `alloc`
/// and `dealloc` are written, so the default `realloc` holds the old and
/// the new buffer at once, as `System`'s may.
struct PeakAllocator;

// SAFETY: every call is forwarded unchanged to `System`; counting touches
// only `const` thread-locals, which do not allocate.
unsafe impl GlobalAlloc for PeakAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = LIVE.try_with(|live| {
            let now = live.get() + layout.size();
            live.set(now);
            let _ = PEAK.try_with(|peak| peak.set(peak.get().max(now)));
        });
        // SAFETY: the caller's contract is the same as `System`'s.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let _ = LIVE.try_with(|live| live.set(live.get().saturating_sub(layout.size())));
        // SAFETY: the caller's contract is the same as `System`'s.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: PeakAllocator = PeakAllocator;

#[wasm_bindgen(inline_js = r#"
export async function wipe() {
  const root = await navigator.storage.getDirectory();
  for await (const name of root.keys()) await root.removeEntry(name, { recursive: true });
}
export function sleep(ms) { return new Promise((r) => setTimeout(r, ms)); }
async function folder_at(path, create) {
  let d = await navigator.storage.getDirectory();
  for (const p of path.split("/").filter((s) => s)) d = await d.getDirectoryHandle(p, { create });
  return d;
}
function split_at(path) {
  const i = path.lastIndexOf("/");
  return i < 0 ? ["", path] : [path.slice(0, i), path.slice(i + 1)];
}
export async function plant_folder(path) { await folder_at(path, true); }
// As `plant`, at `path`, with its folders.
export async function plant_at(path, bytes) {
  const [d, n] = split_at(path);
  const h = await (await (await folder_at(d, true)).getFileHandle(n, { create: true })).createSyncAccessHandle();
  try { h.truncate(0); h.write(bytes, { at: 0 }); h.flush(); } finally { h.close(); }
}
// The bytes of the file at `path`, or null if there is none.
export async function read_at(path) {
  try {
    const [d, n] = split_at(path);
    const f = await (await (await folder_at(d, false)).getFileHandle(n)).getFile();
    return new Uint8Array(await f.arrayBuffer());
  } catch (e) { if (e.name === "NotFoundError") return null; throw e; }
}
// The names of the entries in the folder `path`, sorted and joined by
// spaces, or null if there is no such folder.
export async function names_in(path) {
  try {
    const out = [];
    for await (const name of (await folder_at(path, false)).keys()) out.push(name);
    return out.sort().join(" ");
  } catch (e) { if (e.name === "NotFoundError") return null; throw e; }
}
// Records what each FileSystemSyncAccessHandle.write gets: "whole" or
// "view".  Call `fail_at` (from 1; 0 for none) is refused, as a full
// disk refuses it.
let sync_record = null;
let sync_real = null;
export function start_sync_spy(fail_at) {
  if (sync_real) throw new Error("a spy is already on the sync write");
  const proto = FileSystemSyncAccessHandle.prototype;
  sync_real = proto.write;
  sync_record = [];
  proto.write = function (data, options) {
    if (sync_record.length + 1 === fail_at) {
      sync_record.push("refused");
      throw new DOMException("refused by the test", "QuotaExceededError");
    }
    sync_record.push(ArrayBuffer.isView(data) && data.byteOffset === 0 && data.byteLength === data.buffer.byteLength ? "whole" : "view");
    return sync_real.call(this, data, options);
  };
}
// The next `createSyncAccessHandle` call `n` (from 1) is refused, as when
// another writer holds the file; the returned function restores it.
export function refuse_sync_handle(n) {
  const proto = FileSystemFileHandle.prototype;
  const real = proto.createSyncAccessHandle;
  let calls = 0;
  proto.createSyncAccessHandle = function () {
    calls++;
    if (calls === n) return Promise.reject(new DOMException("refused by the test", "NoModificationAllowedError"));
    return real.call(this);
  };
  return () => { proto.createSyncAccessHandle = real; };
}
export function stop_sync_spy() {
  FileSystemSyncAccessHandle.prototype.write = sync_real;
  sync_real = null;
  return sync_record.join(" ");
}
// Records, in one sequence, each FileReaderSync read ("r<bytes>") and
// each FileSystemSyncAccessHandle write ("w<bytes>@<at>", with " view"
// for a view).
let order_record = null;
let order_read = null;
let order_write = null;
export function start_order_spy() {
  if (order_read || order_write) throw new Error("a spy is already on the reads or writes");
  const rp = FileReaderSync.prototype;
  const wp = FileSystemSyncAccessHandle.prototype;
  order_read = rp.readAsArrayBuffer;
  order_write = wp.write;
  order_record = [];
  rp.readAsArrayBuffer = function (blob) {
    order_record.push(`r${blob.size}`);
    return order_read.call(this, blob);
  };
  wp.write = function (data, options) {
    const whole = ArrayBuffer.isView(data) && data.byteOffset === 0 && data.byteLength === data.buffer.byteLength;
    order_record.push(`w${data.byteLength}@${options && options.at}${whole ? "" : " view"}`);
    return order_write.call(this, data, options);
  };
}
// Restores both and returns the record, joined by spaces.
export function stop_order_spy() {
  FileReaderSync.prototype.readAsArrayBuffer = order_read;
  FileSystemSyncAccessHandle.prototype.write = order_write;
  order_read = null;
  order_write = null;
  return order_record.join(" ");
}
"#)]
extern "C" {
    async fn wipe();
    async fn sleep(ms: u32);
    async fn plant_folder(path: &str);
    #[wasm_bindgen(js_name = plant_at)]
    async fn plant_at_js(path: &str, bytes: &Uint8Array);
    #[wasm_bindgen(js_name = read_at)]
    async fn read_at_js(path: &str) -> JsValue;
    #[wasm_bindgen(js_name = names_in)]
    async fn names_in_js(path: &str) -> JsValue;
    fn start_sync_spy(fail_at: u32);
    fn stop_sync_spy() -> String;
    fn refuse_sync_handle(n: u32) -> js_sys::Function;
    fn start_order_spy();
    fn stop_order_spy() -> String;
}

/// Writes a file at `path`, with its folders.
async fn plant_at(path: &str, bytes: &[u8]) {
    plant_at_js(path, &Uint8Array::from(bytes)).await;
}

/// The bytes of the file at `path`, or `None` if there is none.
async fn read_at(path: &str) -> Option<Vec<u8>> {
    let got = read_at_js(path).await;
    (!got.is_null()).then(|| got.unchecked_into::<Uint8Array>().to_vec())
}

/// The entries of the folder `path`, sorted and joined by spaces, or
/// `None` if there is no such folder.
async fn names_in(path: &str) -> Option<String> {
    names_in_js(path).await.as_string()
}

/// Waits until `done` holds, or 10 s (the assertions after it then fail).
async fn until(done: impl Fn() -> bool) {
    for _ in 0..1000 {
        if done() {
            return;
        }
        sleep(10).await;
    }
}

async fn fresh() {
    wipe().await;
    SENT.with_borrow_mut(Vec::clear);
}

fn field(o: &JsValue, k: &str) -> JsValue {
    Reflect::get(o, &JsValue::from_str(k)).unwrap_or(JsValue::UNDEFINED)
}

/// The messages of type `kind` posted since the last [`fresh`].
fn sent(kind: &str) -> Vec<JsValue> {
    SENT.with_borrow(|s| {
        s.iter()
            .filter(|m| field(m, "type").as_string().as_deref() == Some(kind))
            .cloned()
            .collect()
    })
}

fn message(fields: &[(&str, JsValue)]) -> JsValue {
    let o = Object::new();
    for (k, v) in fields {
        Reflect::set(&o, &JsValue::from_str(k), v).expect("set");
    }
    o.into()
}

#[wasm_bindgen_test]
async fn errors_name_the_request_they_answer() {
    fresh().await;
    // 4 frames at a rate that MP3, M4A and AAC refuse, then none: each
    // fails.  96 kHz is in the AAC table, so the AAC case uses 22 kHz,
    // which the worker refuses.
    for (kind, frames, rate) in [
        ("mp3", 4, 96_000),
        ("mp3", 0, 96_000),
        ("alac", 4, 96_000),
        ("alac", 0, 96_000),
        ("aac", 4, 22_000),
        ("aac", 0, 96_000),
    ] {
        let samples = Float32Array::new_with_length(frames);
        handle(message(&[
            ("type", kind.into()),
            ("name", "x".into()),
            ("left", samples.clone().into()),
            ("right", samples.into()),
            ("rate", rate.into()),
            ("kbps", 192.into()),
        ]))
        .await;
    }
    let errors = sent("encode-error");
    let of: Vec<String> = errors
        .iter()
        .map(|e| field(e, "of").as_string().unwrap_or_default())
        .collect();
    assert_eq!(of, ["mp3", "mp3", "alac", "alac", "aac", "aac"]);
}

/// The MP3 of a save.
const MP3_192: Codec = Codec::Mp3 { kbps: 192 };

const TONE_RATE: u32 = 44_100;
/// 30 s at 44.1 kHz.
const TONE_FRAMES: usize = 30 * TONE_RATE as usize;

/// Both channels, as the memory path of a save sends them.
fn arrays(left: &Float32Array, right: &Float32Array, rate: Option<u32>) -> Encode {
    Encode::Arrays {
        left: left.clone(),
        right: right.clone(),
        rate,
    }
}

/// `frames` of a sine at `hz`, as the page sends a channel.
fn tone(hz: f32, frames: usize) -> Float32Array {
    let step = std::f32::consts::TAU * hz / TONE_RATE as f32;
    let samples: Vec<f32> = (0..frames).map(|i| 0.5 * (step * i as f32).sin()).collect();
    Float32Array::from(samples.as_slice())
}

/// The MP3 of `left` and `right` encoded in one push, as `mp3` did before
/// it read the channels in blocks.  It stops at the shorter channel, and
/// the silence of [`MP3_DELAY`] frames follows.
fn encoded_in_one_push(left: &Float32Array, right: &Float32Array) -> Vec<u8> {
    let mut pcm = Vec::new();
    for (a, b) in left.to_vec().iter().zip(&right.to_vec()) {
        pcm.push(*a);
        pcm.push(*b);
    }
    pcm.resize(pcm.len() + 2 * MP3_DELAY, 0.0);
    let mut enc = rusty_mp3::Mp3Encoder::new(rusty_mp3::Mp3EncoderConfig {
        bitrate_kbps: 192,
        vbr_quality: None,
    });
    enc.push_pcm_f32(&pcm, 2, TONE_RATE).expect("encoded");
    enc.finish();
    let mut out = Vec::new();
    while let Ok(packet) = enc.next_packet() {
        out.extend_from_slice(&packet);
    }
    out
}

#[wasm_bindgen_test]
async fn an_mp3_is_encoded_in_blocks() {
    fresh().await;
    let (left, right) = (tone(220.0, TONE_FRAMES), tone(330.0, TONE_FRAMES));
    let before = LIVE.with(Cell::get);
    PEAK.with(|peak| peak.set(before));
    encode(
        MP3_192,
        Some("tone.mp3".into()),
        arrays(&left, &right, Some(TONE_RATE)),
    )
    .await
    .expect("encoded");
    let held = PEAK.with(Cell::get) - before;
    let replies = sent("mp3");
    assert_eq!(replies.len(), 1, "one mp3 reply");
    let bytes = Uint8Array::new(&field(&replies[0], "bytes")).to_vec();
    assert_eq!(
        bytes,
        encoded_in_one_push(&left, &right),
        "the MP3 is the same as one encoded in one push"
    );
    let one_channel = 4 * TONE_FRAMES;
    assert!(
        held < one_channel,
        "MEM-1: encoding 30 s held {held} bytes at its peak, more than one channel's \
         {one_channel}.  Fix: read the channels from JS in blocks."
    );
}

#[wasm_bindgen_test]
async fn an_mp3_of_unequal_channels_stops_at_the_shorter() {
    fresh().await;
    // The shorter channel ends inside the second block, on either side.
    let (long, short) = (TONE_FRAMES, MP3_BLOCK + 7);
    for (left_frames, right_frames) in [(long, short), (short, long)] {
        let (left, right) = (tone(220.0, left_frames), tone(330.0, right_frames));
        encode(
            MP3_192,
            Some("tone.mp3".into()),
            arrays(&left, &right, Some(TONE_RATE)),
        )
        .await
        .expect("encoded");
        let reply = sent("mp3").pop().expect("an mp3 reply");
        let bytes = Uint8Array::new(&field(&reply, "bytes")).to_vec();
        assert_eq!(
            bytes,
            encoded_in_one_push(&left, &right),
            "left {left_frames} frames, right {right_frames}"
        );
    }
    assert_eq!(sent("mp3").len(), 2, "one mp3 reply for each encode");
}

/// `frames` of noise below about 5 kHz, which sounds until its last frame.
fn noise(frames: usize, mut seed: u32) -> Float32Array {
    let mut white = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1 << 24) as f32 - 0.5
    };
    let mut last = [0.0f32; 8];
    let samples: Vec<f32> = (0..frames)
        .map(|i| {
            last[i % 8] = white();
            last.iter().sum::<f32>() / 4.0
        })
        .collect();
    Float32Array::from(samples.as_slice())
}

/// How alike `a` and `b` are: 1 for the same wave.
fn likeness(a: &[f32], b: &[f32]) -> f32 {
    let dot = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(x, y)| x * y).sum::<f32>();
    dot(a, b) / (dot(a, a) * dot(b, b)).sqrt().max(1e-9)
}

/// A decoded MP3 starts [`MP3_DELAY`] frames late, and then holds each
/// frame of its source, also the last ones of a wave that sounds until its
/// end.  One length is a whole number of MP3 frames.
#[wasm_bindgen_test]
async fn a_decoded_mp3_holds_each_frame_of_its_source_after_the_delay() {
    for kbps in [192, 256] {
        for frames in [40 * 1152, 40 * 1152 + 333, 41 * 1152 - 1] {
            fresh().await;
            let (left, right) = (noise(frames, 1), noise(frames, 2));
            encode(
                Codec::Mp3 { kbps },
                None,
                arrays(&left, &right, Some(44_100)),
            )
            .await
            .expect("encoded");
            let Encoded::Bytes(bytes) = last_file("mp3") else {
                panic!("the bytes of an MP3");
            };
            let bytes = bytes.to_vec();
            let rates = mp3_bitrates(&bytes);
            assert!(rates.len() >= 40, "{} frames", rates.len());
            assert!(rates.iter().all(|&r| r == kbps), "{kbps}: {rates:?}");
            let (_, channels, _) = decode_as("mp3", bytes);
            let got = channels[0].len();
            assert!(
                (MP3_DELAY + frames..=frames + 2 * 1152).contains(&got),
                "{kbps} kbit/s, {frames} frames: the decode has {got}"
            );
            for (source, channel) in [&left, &right].iter().zip(&channels) {
                let source = source.to_vec();
                let decoded = &channel[MP3_DELAY..MP3_DELAY + frames];
                for (at, (want, have)) in source
                    .rchunks(500)
                    .zip(decoded.rchunks(500))
                    .enumerate()
                    .filter(|(_, (want, _))| want.len() == 500)
                {
                    let like = likeness(want, have);
                    assert!(
                        like > 0.95,
                        "{kbps} kbit/s, {frames} frames: part {at} from the end: {like}"
                    );
                }
            }
        }
    }
}

/// The bitrate of each frame of the MPEG-1 Layer III file `mp3` at 44.1
/// kHz, in kbit/s, from its header.
fn mp3_bitrates(mp3: &[u8]) -> Vec<u32> {
    const KBPS: [u32; 16] = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
    ];
    let mut rates = Vec::new();
    let mut at = 0;
    while at + 4 <= mp3.len() {
        assert_eq!(
            (mp3[at], mp3[at + 1] & 0xfe),
            (0xff, 0xfa),
            "a header at {at}"
        );
        let kbps = KBPS[usize::from(mp3[at + 2] >> 4)];
        rates.push(kbps);
        at += (144_000 * kbps / 44_100) as usize + usize::from(mp3[at + 2] >> 1 & 1);
    }
    rates
}

/// A page's extension encodes a lane into `encodes/`: a FLAC, and an MP3 at
/// the bitrate that the request names.  The Save menu asks for 192 kbit/s.
#[wasm_bindgen_test]
async fn a_stored_encode_writes_into_encodes_at_its_bitrate() {
    let frames = 30_000;
    let (wav, _, _) = save_wav(frames);
    for (kind, kbps, out) in [
        ("flac", None, "encodes/bass.flac"),
        ("mp3", Some(256), "encodes/bass.mp3"),
        ("mp3", Some(192), SAVE_MP3),
    ] {
        fresh().await;
        plant_at(SAVE_WAV, &wav).await;
        plant_at("encodes/lloyd.txt", b"lloyd").await;
        let mut fields = vec![
            ("type", kind.into()),
            ("wav", SAVE_WAV.into()),
            ("frames", frames.into()),
            ("rate", 44_100.into()),
            ("out", out.into()),
        ];
        if let Some(kbps) = kbps {
            fields.push(("kbps", kbps.into()));
        }
        handle(message(&fields)).await;
        assert_eq!(sent("encode-error").len(), 0, "{out}: no error");
        assert!(
            matches!(last_file(kind), Encoded::Stored { path } if path == out),
            "{out}: the reply names the file"
        );
        let file = read_at(out).await.expect("the file");
        assert_eq!(read_at(SAVE_WAV).await, None, "{out}: no WAV stays");
        if let Some(kbps) = kbps {
            let rates = mp3_bitrates(&file);
            assert!(rates.len() > 26, "{} frames", rates.len());
            assert!(rates.iter().all(|&r| r == kbps as u32), "{kbps}: {rates:?}");
        } else {
            assert_eq!(decode_flac(file).1[0].len(), frames);
        }
    }
}

/// The bytes of the FLAC that the last `flac` reply carries.
async fn flac_reply() -> Vec<u8> {
    let reply = sent("flac").pop().expect("a flac reply");
    let file: Blob = field(&reply, "file").dyn_into().expect("a Blob");
    assert_eq!(file.type_(), "audio/flac");
    let bytes = wasm_bindgen_futures::JsFuture::from(file.array_buffer())
        .await
        .expect("read");
    Uint8Array::new(&bytes).to_vec()
}

/// A FLAC decoded by Symphonia: its rate, its channels, and whether its
/// MD5 matches the audio.
fn decode_flac(bytes: Vec<u8>) -> (u32, Vec<Vec<f32>>, Option<bool>) {
    decode_as("flac", bytes)
}

/// [`decode_flac`] of a file with the extension `extension`.
fn decode_as(extension: &str, bytes: Vec<u8>) -> (u32, Vec<Vec<f32>>, Option<bool>) {
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;

    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(
            Hint::new().with_extension(extension),
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .expect("a file that Symphonia reads");
    let track = format.default_track(TrackType::Audio).expect("a track");
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .expect("audio")
        .clone();
    let options = AudioDecoderOptions::default().verify(true);
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &options)
        .expect("a decoder");
    let mut channels: Vec<Vec<f32>> = Vec::new();
    let mut planes: Vec<Vec<f32>> = Vec::new();
    while let Ok(Some(packet)) = format.next_packet() {
        let buf = decoder.decode(&packet).expect("every frame decodes");
        buf.copy_to_vecs_planar::<f32>(&mut planes);
        channels.resize(planes.len(), Vec::new());
        for (c, p) in channels.iter_mut().zip(&planes) {
            c.extend_from_slice(p);
        }
    }
    let rate = params.sample_rate.expect("a rate");
    (rate, channels, decoder.finalize().verify_ok)
}

/// `channel` as the 16-bit samples that a FLAC holds.
fn as_16_bits(channel: &Float32Array) -> Vec<f32> {
    channel
        .to_vec()
        .iter()
        .map(|x| pcm16(*x) as f32 / 32768.0)
        .collect()
}

async fn encode_flac(left: &Float32Array, right: &Float32Array, rate: u32) -> Vec<u8> {
    encode(
        Codec::Flac,
        Some("tone.flac".into()),
        arrays(left, right, Some(rate)),
    )
    .await
    .expect("encoded");
    flac_reply().await
}

#[wasm_bindgen_test]
async fn a_flac_decodes_to_the_stem() {
    fresh().await;
    let (left, right) = (tone(220.0, TONE_FRAMES), tone(330.0, TONE_FRAMES));
    let bytes = encode_flac(&left, &right, 48_000).await;
    assert!(bytes.len() < TONE_FRAMES * 4, "{} bytes", bytes.len());
    let (rate, channels, verified) = decode_flac(bytes);
    assert_eq!(rate, 48_000);
    // Against the input, not `pcm16`, so a wrong quantiser fails.
    for (got, sent) in channels.iter().zip([&left, &right]) {
        let sent = sent.to_vec();
        assert_eq!(got.len(), sent.len());
        for (g, s) in got.iter().zip(&sent) {
            assert!((g - s).abs() <= 0.5 / 32768.0 + 1e-7, "{g} for {s}");
        }
    }
    assert_eq!(verified, Some(true), "the MD5 matches the audio");
    let reply = sent("flac").pop().expect("a flac reply");
    assert_eq!(
        field(&reply, "name").as_string().as_deref(),
        Some("tone.flac")
    );
}

/// The linker takes the worker's own `fma` (`encode.rs`), which rounds the
/// product.  The software one of the compiler's library gives 2^-60 here.
#[wasm_bindgen_test]
fn mul_add_calls_the_fast_fma_of_the_worker() {
    use std::hint::black_box;
    let a = 1.0 + 2.0_f64.powi(-30);
    let c = -(1.0 + 2.0_f64.powi(-29));
    let got = black_box(a).mul_add(black_box(a), black_box(c));
    assert_eq!(got, 0.0, "the slow software fma is linked");
}

#[wasm_bindgen_test]
async fn a_flac_is_encoded_in_blocks() {
    fresh().await;
    let (left, right) = (tone(220.0, TONE_FRAMES), tone(330.0, TONE_FRAMES));
    let before = LIVE.with(Cell::get);
    PEAK.with(|peak| peak.set(before));
    encode(Codec::Flac, None, arrays(&left, &right, Some(TONE_RATE)))
        .await
        .expect("encoded");
    let held = PEAK.with(Cell::get) - before;
    let one_channel = 4 * TONE_FRAMES;
    assert!(
        held < one_channel / 10,
        "MEM-1: encoding 30 s held {held} bytes at its peak, more than a tenth of one \
         channel's {one_channel}.  Fix: read the channels from JS in blocks, and put each \
         FLAC frame in JS."
    );
    assert_eq!(sent("flac").len(), 1, "one flac reply");
}

#[wasm_bindgen_test]
async fn a_flac_of_unequal_channels_stops_at_the_shorter() {
    fresh().await;
    // The shorter channel ends inside the second block, on either side.
    let (long, short) = (3 * FLAC_BLOCK, FLAC_BLOCK + 7);
    for (left_frames, right_frames) in [(long, short), (short, long)] {
        let (left, right) = (tone(220.0, left_frames), tone(330.0, right_frames));
        let (_, channels, verified) = decode_flac(encode_flac(&left, &right, TONE_RATE).await);
        let shorter = |c: &Float32Array| as_16_bits(&c.subarray(0, short as u32));
        assert_eq!(
            channels,
            [shorter(&left), shorter(&right)],
            "left {left_frames} frames, right {right_frames}"
        );
        assert_eq!(verified, Some(true));
    }
}

#[wasm_bindgen_test]
async fn a_flac_clips_at_full_scale_and_rounds() {
    fresh().await;
    let step = 1.0 / 32_768.0;
    let left = Float32Array::from(&[1.5_f32, -1.5, 1.0, -1.0, 0.5, 0.75 * step, 0.25 * step][..]);
    let right = Float32Array::from(&[0.0_f32; 7][..]);
    let (_, channels, _) = decode_flac(encode_flac(&left, &right, TONE_RATE).await);
    // Clipped at full scale, and rounded to the nearest step.
    assert_eq!(
        channels[0],
        [32_767.0 * step, -1.0, 32_767.0 * step, -1.0, 0.5, step, 0.0]
    );
}

/// flacenc has no escape codes and Rice parameters of 14 bits at most,
/// which at 24 bits made a square wave 1,270 times its PCM size.  At 16
/// bits, signals that are hard to predict still encode smaller than PCM.
#[wasm_bindgen_test]
async fn a_flac_of_worst_case_signals_is_no_larger_than_pcm() {
    fresh().await;
    let frames = 2 * TONE_RATE as usize;
    let mut seed = 7_u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let signals: [(&str, Vec<f32>); 4] = [
        ("noise", (0..frames).map(|_| noise()).collect()),
        (
            "square",
            (0..frames)
                .map(|i| if (i / 50) % 2 == 0 { 1.0 } else { -1.0 })
                .collect(),
        ),
        (
            "alternate",
            (0..frames)
                .map(|i| if i % 2 == 0 { 1.0 } else { -1.0 })
                .collect(),
        ),
        (
            "clipped",
            (0..frames)
                .map(|i| (4.0 * (0.05 * i as f32).sin()).clamp(-1.0, 1.0))
                .collect(),
        ),
    ];
    for (name, samples) in signals {
        let left = Float32Array::from(samples.as_slice());
        let right = Float32Array::from(samples.iter().map(|x| -x).collect::<Vec<f32>>().as_slice());
        let bytes = encode_flac(&left, &right, TONE_RATE).await;
        assert!(bytes.len() < frames * 4, "{name}: {} bytes", bytes.len());
        let (_, channels, verified) = decode_flac(bytes);
        assert_eq!(channels, [as_16_bits(&left), as_16_bits(&right)], "{name}");
        assert_eq!(verified, Some(true), "{name}");
    }
}

#[wasm_bindgen_test]
async fn a_flac_of_no_samples_is_refused() {
    fresh().await;
    let empty = Float32Array::new_with_length(0);
    let error = encode(Codec::Flac, None, arrays(&empty, &empty, None))
        .await
        .expect_err("refused");
    assert!(error.contains("no samples"), "{error}");
    assert!(sent("flac").is_empty());
}

/// The bytes of the M4A that the last reply of `kind`, `alac` or `aac`,
/// carries.
async fn m4a_reply(kind: &str) -> Vec<u8> {
    let reply = sent(kind).pop();
    assert!(reply.is_some(), "an {kind} reply");
    let file: Blob = field(&reply.expect("a reply"), "file")
        .dyn_into()
        .expect("a Blob");
    assert_eq!(file.type_(), "audio/mp4");
    let bytes = wasm_bindgen_futures::JsFuture::from(file.array_buffer())
        .await
        .expect("read");
    Uint8Array::new(&bytes).to_vec()
}

/// An M4A decoded by Symphonia: its rate and its 16-bit channels.
fn decode_m4a(bytes: Vec<u8>) -> Result<(u32, Vec<Vec<i16>>), String> {
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;

    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(
            Hint::new().with_extension("m4a"),
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| format!("not an M4A that Symphonia reads: {e}"))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or("no audio track")?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or("no audio parameters")?
        .clone();
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| format!("no decoder: {e}"))?;
    let mut channels: Vec<Vec<i16>> = Vec::new();
    let mut planes: Vec<Vec<i16>> = Vec::new();
    while let Some(packet) = format.next_packet().map_err(|e| format!("a packet: {e}"))? {
        let buf = decoder
            .decode(&packet)
            .map_err(|e| format!("a packet that does not decode: {e}"))?;
        buf.copy_to_vecs_planar::<i16>(&mut planes);
        channels.resize(planes.len(), Vec::new());
        for (c, p) in channels.iter_mut().zip(&planes) {
            c.extend_from_slice(p);
        }
    }
    let rate = params.sample_rate.ok_or("no rate")?;
    Ok((rate, channels))
}

/// `channel` as the 16-bit samples of `pcm16`.
fn pcm16_of(channel: &Float32Array) -> Vec<i16> {
    channel.to_vec().iter().map(|x| pcm16(*x) as i16).collect()
}

/// The reference M4A of the 16-bit samples of `left` and `right`, up to
/// the shorter: `m4a::alac_file`, which holds the whole file in memory.
fn reference_m4a(left: &Float32Array, right: &Float32Array, rate: u32) -> Vec<u8> {
    let interleaved: Vec<i16> = pcm16_of(left)
        .into_iter()
        .zip(pcm16_of(right))
        .flat_map(|(l, r)| [l, r])
        .collect();
    m4a::alac_file(&interleaved, rate, None, m4a::Order::FastStart).expect("a reference M4A")
}

/// The encode of `left` and `right` as an M4A on the memory path.
async fn encode_alac(left: &Float32Array, right: &Float32Array, rate: u32) -> Vec<u8> {
    encode(
        Codec::Alac,
        Some("tone.m4a".into()),
        arrays(left, right, Some(rate)),
    )
    .await
    .expect("encoded");
    m4a_reply("alac").await
}

/// Asserts that `bytes` is the reference M4A of `left` and `right`, and
/// that Symphonia decodes it to their 16-bit samples at `rate`.
fn assert_m4a_of(bytes: Vec<u8>, left: &Float32Array, right: &Float32Array, rate: u32, what: &str) {
    assert!(
        bytes == reference_m4a(left, right, rate),
        "{what}: the M4A is the one of `alac_file` of the same 16-bit samples"
    );
    let decoded = decode_m4a(bytes);
    assert!(decoded.is_ok(), "{what}: {decoded:?}");
    let (got_rate, channels) = decoded.expect("decoded");
    assert_eq!(got_rate, rate, "{what}");
    let frames = left.length().min(right.length());
    let shorter = |c: &Float32Array| pcm16_of(&c.subarray(0, frames));
    assert!(
        channels == [shorter(left), shorter(right)],
        "{what}: the M4A decodes to the 16 bits of `pcm16`"
    );
}

#[wasm_bindgen_test]
async fn an_alac_decodes_to_the_stem() {
    let frames = TONE_FRAMES / 3;
    for rate in [48_000, TONE_RATE] {
        fresh().await;
        let (left, right) = (tone(220.0, frames), tone(330.0, frames));
        let bytes = encode_alac(&left, &right, rate).await;
        assert_m4a_of(bytes, &left, &right, rate, &format!("{rate} Hz"));
        let reply = sent("alac").pop();
        assert!(reply.is_some(), "an alac reply");
        assert_eq!(
            field(&reply.expect("a reply"), "name")
                .as_string()
                .as_deref(),
            Some("tone.m4a")
        );
    }
}

/// The lengths at each side of a packet of 4096 frames, on both paths.
#[wasm_bindgen_test]
async fn an_alac_of_each_length_is_the_reference_on_both_paths() {
    for frames in [1, 4095, 4096, 4097, 3 * 4096 + 7] {
        fresh().await;
        let (left, right) = (tone(220.0, frames), tone(330.0, frames));
        let bytes = encode_alac(&left, &right, TONE_RATE).await;
        assert_m4a_of(
            bytes,
            &left,
            &right,
            TONE_RATE,
            &format!("{frames} frames, arrays"),
        );

        let (wav, left, right) = save_wav(frames);
        plant_at(SAVE_WAV, &wav).await;
        let encoded = encode_stored(Codec::Alac, SAVE_WAV, frames, SAVE_M4A).await;
        assert!(encoded.is_ok(), "{frames} frames: {encoded:?}");
        let stored = read_at(SAVE_M4A).await.unwrap_or_default();
        assert_m4a_of(
            stored,
            &left,
            &right,
            TONE_RATE,
            &format!("{frames} frames, stored"),
        );
    }
}

#[wasm_bindgen_test]
async fn an_alac_clips_at_full_scale_and_rounds() {
    fresh().await;
    let step = 1.0 / 32_768.0;
    let left = Float32Array::from(&[1.5_f32, -1.5, 1.0, -1.0, 0.5, 0.75 * step, 0.25 * step][..]);
    let right = Float32Array::from(&[0.0_f32; 7][..]);
    let bytes = encode_alac(&left, &right, TONE_RATE).await;
    assert!(
        bytes == reference_m4a(&left, &right, TONE_RATE),
        "the M4A of the same 16-bit samples"
    );
    let decoded = decode_m4a(bytes);
    assert!(decoded.is_ok(), "{decoded:?}");
    let (_, channels) = decoded.expect("decoded");
    // Clipped at full scale, and rounded to the nearest step, as
    // `engine::wav::encode_pcm16` does.
    assert_eq!(
        channels[0],
        [32_767, -32_768, 32_767, -32_768, 16_384, 1, 0]
    );
}

#[wasm_bindgen_test]
async fn an_alac_of_unequal_channels_stops_at_the_shorter() {
    fresh().await;
    // The shorter channel ends inside the second packet, on either side.
    let (long, short) = (3 * FRAMES_PER_PACKET, FRAMES_PER_PACKET + 7);
    for (left_frames, right_frames) in [(long, short), (short, long)] {
        let (left, right) = (tone(220.0, left_frames), tone(330.0, right_frames));
        let bytes = encode_alac(&left, &right, TONE_RATE).await;
        assert_m4a_of(
            bytes,
            &left,
            &right,
            TONE_RATE,
            &format!("left {left_frames} frames, right {right_frames}"),
        );
    }
}

/// The app sends neither input ("The inputs that the app gives an
/// encode", `plans/completed/m4a-m3.md`).
#[wasm_bindgen_test]
async fn an_alac_of_no_samples_is_refused() {
    fresh().await;
    let empty = Float32Array::new_with_length(0);
    let result = encode(Codec::Alac, None, arrays(&empty, &empty, None)).await;
    assert!(result.is_err(), "no samples: {result:?}");
    let error = result.unwrap_err();
    assert_eq!(error, "ALAC encoder: the stem has no samples");
    let seven = Float32Array::new_with_length(7);
    let result = encode(Codec::Alac, None, arrays(&seven, &seven, Some(65_536))).await;
    assert!(result.is_err(), "65,536 Hz: {result:?}");
    assert_eq!(
        result.unwrap_err(),
        format!("ALAC encoder: {}", m4a::Error::SampleRate(65_536))
    );
    assert!(sent("alac").is_empty());
}

/// A save's WAV file and its outputs, as the page names them (D1 of M8).
const SAVE_WAV: &str = "saves/1792640000000-1.wav";
const SAVE_FLAC: &str = "saves/1792640000000-1.flac";
const SAVE_MP3: &str = "saves/1792640000000-1.mp3";
const SAVE_M4A: &str = "saves/1792640000000-1.m4a";

/// The output of a stored encode of `codec`, as the page names it.
fn save_out(codec: Codec) -> &'static str {
    match codec {
        Codec::Mp3 { .. } => SAVE_MP3,
        Codec::Flac => SAVE_FLAC,
        Codec::Alac | Codec::Aac => SAVE_M4A,
    }
}

/// A save's 16-bit WAV of `frames` frames of two tones: its bytes, and its
/// channels as the floats `s / 32768` of its 16-bit samples.
fn save_wav(frames: usize) -> (Vec<u8>, Float32Array, Float32Array) {
    let (left, right) = (tone(220.0, frames).to_vec(), tone(330.0, frames).to_vec());
    let pairs: Vec<(i16, i16)> = left
        .iter()
        .zip(&right)
        .map(|(l, r)| (pcm16(*l) as i16, pcm16(*r) as i16))
        .collect();
    let as_16_bits = |c: &[f32]| {
        let floats: Vec<f32> = c.iter().map(|x| pcm16(*x) as f32 / 32768.0).collect();
        Float32Array::from(floats.as_slice())
    };
    (wav_file(&pairs), as_16_bits(&left), as_16_bits(&right))
}

/// A stored encode of the WAV at `wav`, of `frames` frames, into `out`.
async fn encode_stored(codec: Codec, wav: &str, frames: usize, out: &str) -> Result<(), String> {
    encode(
        codec,
        Some(format!("lloyd - mix.{}", codec.extension())),
        Encode::Stored {
            wav: wav.into(),
            frames,
            out: out.into(),
            rate: TONE_RATE,
        },
    )
    .await
}

/// The file of the last reply of `kind`, read as the page reads it.
fn last_file(kind: &str) -> Encoded {
    let reply = sent(kind).pop().expect("a reply");
    match EncodeReply::from_js(&reply).expect("a reply the page reads") {
        EncodeReply::Mp3 { file, .. }
        | EncodeReply::Flac { file, .. }
        | EncodeReply::Alac { file, .. }
        | EncodeReply::Aac { file, .. } => file,
        other => panic!("{other:?}"),
    }
}

/// The bytes of the file that the arrays path gives for the same samples.
async fn arrays_file(codec: Codec, left: &Float32Array, right: &Float32Array) -> Vec<u8> {
    encode(codec, None, arrays(left, right, Some(TONE_RATE)))
        .await
        .expect("encoded");
    match last_file(codec.kind()) {
        Encoded::Bytes(bytes) => bytes.to_vec(),
        Encoded::Blob(_) if matches!(codec, Codec::Alac | Codec::Aac) => {
            m4a_reply(codec.kind()).await
        }
        Encoded::Blob(_) => flac_reply().await,
        other => panic!("{other:?}"),
    }
}

/// D2 and D4 of M8: a stored FLAC is the FLAC of the WAV's 16-bit samples,
/// bit for bit, and the worker removes the WAV at the end.
#[wasm_bindgen_test]
async fn a_stored_flac_is_the_flac_of_its_16_bit_samples() {
    for frames in [3 * FLAC_BLOCK + 7, TONE_FRAMES] {
        fresh().await;
        let (wav, left, right) = save_wav(frames);
        plant_at(SAVE_WAV, &wav).await;
        encode_stored(Codec::Flac, SAVE_WAV, frames, SAVE_FLAC)
            .await
            .expect("no error reply");
        assert!(
            matches!(last_file("flac"), Encoded::Stored { path } if path == SAVE_FLAC),
            "the reply names the output file"
        );
        let stored = read_at(SAVE_FLAC).await.expect("the FLAC file");
        assert_eq!(
            names_in("saves").await.as_deref(),
            Some("1792640000000-1.flac"),
            "the worker removed the WAV"
        );
        let (_, channels, verified) = decode_flac(stored.clone());
        assert_eq!(verified, Some(true), "{frames} frames: the MD5 matches");
        assert_eq!(channels[0].len(), frames);
        assert!(
            stored == arrays_file(Codec::Flac, &left, &right).await,
            "{frames} frames: the stored FLAC is the arrays FLAC of the same 16-bit samples"
        );
        let memory = sent("encode-log")
            .iter()
            .filter_map(|l| field(l, "text").as_string())
            .find(|t| t.starts_with(&format!("memory: encode flac {SAVE_FLAC}: wasm ")));
        assert!(
            memory
                .as_ref()
                .is_some_and(|m| m.contains(&format!("bytes, file {} bytes", stored.len()))),
            "D9: a memory line names the file's size: {memory:?}"
        );
    }
}

/// D2 of M8: a stored MP3 is the MP3 of the WAV's 16-bit samples, bit for
/// bit, and the worker removes the WAV at the end.
#[wasm_bindgen_test]
async fn a_stored_mp3_is_the_mp3_of_its_16_bit_samples() {
    fresh().await;
    let (wav, left, right) = save_wav(TONE_FRAMES);
    plant_at(SAVE_WAV, &wav).await;
    encode_stored(MP3_192, SAVE_WAV, TONE_FRAMES, SAVE_MP3)
        .await
        .expect("no error reply");
    assert!(
        matches!(last_file("mp3"), Encoded::Stored { path } if path == SAVE_MP3),
        "the reply names the output file"
    );
    let stored = read_at(SAVE_MP3).await.expect("the MP3 file");
    assert_eq!(
        names_in("saves").await.as_deref(),
        Some("1792640000000-1.mp3"),
        "the worker removed the WAV"
    );
    assert!(
        stored == arrays_file(MP3_192, &left, &right).await,
        "the stored MP3 is the arrays MP3 of the same 16-bit samples"
    );
}

/// A stored ALAC is the M4A of the WAV's 16-bit samples, bit for bit, and
/// the worker removes the WAV at the end.
#[wasm_bindgen_test]
async fn a_stored_alac_is_the_alac_of_its_16_bit_samples() {
    for frames in [3 * FRAMES_PER_PACKET + 7, TONE_FRAMES] {
        fresh().await;
        let (wav, left, right) = save_wav(frames);
        plant_at(SAVE_WAV, &wav).await;
        encode_stored(Codec::Alac, SAVE_WAV, frames, SAVE_M4A)
            .await
            .expect("no error reply");
        assert!(
            matches!(last_file("alac"), Encoded::Stored { path } if path == SAVE_M4A),
            "the reply names the output file"
        );
        let stored = read_at(SAVE_M4A).await.unwrap_or_default();
        assert_eq!(
            names_in("saves").await.as_deref(),
            Some("1792640000000-1.m4a"),
            "the worker removed the WAV"
        );
        assert!(
            stored == arrays_file(Codec::Alac, &left, &right).await,
            "{frames} frames: the stored M4A is the arrays M4A of the same 16-bit samples"
        );
        let size = stored.len();
        assert_m4a_of(
            stored,
            &left,
            &right,
            TONE_RATE,
            &format!("{frames} frames"),
        );
        let memory = sent("encode-log")
            .iter()
            .filter_map(|l| field(l, "text").as_string())
            .find(|t| t.starts_with(&format!("memory: encode alac {SAVE_M4A}: wasm ")));
        assert!(
            memory
                .as_ref()
                .is_some_and(|m| m.contains(&format!("bytes, file {size} bytes"))),
            "D9: a memory line names the file's size: {memory:?}"
        );
    }
}

/// MEM-5 and the order of D4 of M8: every write of a stored encode is a
/// whole array, and each read of the WAV is one block.  A FLAC reads a batch
/// of frames, and writes each one before it reads the next batch.  So it
/// keeps no parts, and its stream header has the same length at the start and at the
/// end.  An ALAC does the same with one packet and its head.
#[wasm_bindgen_test]
async fn stored_encodes_write_whole_arrays_as_they_read() {
    fresh().await;
    let batch = FLAC_BATCH * FLAC_BLOCK;
    let frames = 2 * batch + FLAC_BLOCK + 7;
    let (wav, _, _) = save_wav(frames);
    plant_at(SAVE_WAV, &wav).await;
    start_order_spy();
    let encoded = encode_stored(Codec::Flac, SAVE_WAV, frames, SAVE_FLAC).await;
    let record = stop_order_spy();
    encoded.expect("no error reply");
    assert!(matches!(last_file("flac"), Encoded::Stored { .. }));
    let steps: Vec<&str> = record.split(' ').collect();
    assert!(!record.contains("view"), "MEM-5: {record}");
    let whole = format!("r{}", 4 * batch);
    let rest = format!("r{}", 4 * (FLAC_BLOCK + 7));
    let reads: Vec<&str> = steps
        .iter()
        .copied()
        .filter(|s| s.starts_with('r'))
        .collect();
    assert_eq!(reads, [whole.as_str(), &whole, &rest], "{record}");
    // The header at 0, then each read and the writes of its frames, then the
    // header at 0 again.
    let kinds: String = steps.iter().map(|s| &s[..1]).collect();
    let batch_steps = format!("r{}", "w".repeat(FLAC_BATCH));
    assert_eq!(
        kinds,
        format!("w{batch_steps}{batch_steps}rwww"),
        "{record}"
    );
    assert_eq!(steps[0], "w42@0", "{record}");
    assert_eq!(steps[steps.len() - 1], "w42@0", "{record}");

    fresh().await;
    let (wav, _, _) = save_wav(TONE_FRAMES);
    plant_at(SAVE_WAV, &wav).await;
    start_order_spy();
    let encoded = encode_stored(MP3_192, SAVE_WAV, TONE_FRAMES, SAVE_MP3).await;
    let record = stop_order_spy();
    encoded.expect("no error reply");
    assert!(matches!(last_file("mp3"), Encoded::Stored { .. }));
    assert!(!record.contains("view"), "MEM-5: {record}");
    let most = 4 * MP3_BLOCK;
    // Nit 1-14 of review round 1 of M8: an MPEG-1 Layer III frame holds
    // 144 x bitrate / rate bytes, and one more with padding.  So each write
    // is one packet, and a stored MP3 makes one write for each frame.
    let packet = 144 * 192_000 / TONE_RATE as usize + 1;
    let mut writes = 0;
    for step in record.split(' ') {
        if let Some(bytes) = step.strip_prefix('r') {
            let bytes: usize = bytes.parse().expect("a size");
            assert!(bytes <= most, "a read of {bytes} bytes, over one block");
        }
        if let Some(write) = step.strip_prefix('w') {
            let bytes: usize = write
                .split('@')
                .next()
                .and_then(|b| b.parse().ok())
                .expect("a size");
            assert!(
                bytes <= packet,
                "a write of {bytes} bytes, over one packet of {packet}"
            );
            writes += 1;
        }
    }
    assert!(
        writes >= TONE_FRAMES / 1152,
        "{writes} writes, fewer than the {} frames of the MP3",
        TONE_FRAMES / 1152
    );

    // An ALAC reserves its head at 0, in blocks of at most 64 KiB, then
    // writes each packet after its read, then the head at 0.
    fresh().await;
    let frames = 3 * FRAMES_PER_PACKET + 7;
    let (wav, _, _) = save_wav(frames);
    plant_at(SAVE_WAV, &wav).await;
    start_order_spy();
    let encoded = encode_stored(Codec::Alac, SAVE_WAV, frames, SAVE_M4A).await;
    let record = stop_order_spy();
    encoded.expect("no error reply");
    assert!(matches!(last_file("alac"), Encoded::Stored { .. }));
    assert!(!record.contains("view"), "MEM-5: {record}");
    let head = m4a::Layout::new(
        m4a::Codec::Alac,
        frames as u64,
        TONE_RATE,
        None,
        m4a::Order::FastStart,
    )
    .expect("a layout")
    .head_len();
    assert!(
        head <= 64 * 1024,
        "the reserve is one write of {head} bytes"
    );
    let steps: Vec<&str> = record.split(' ').collect();
    let block = format!("r{}", 4 * FRAMES_PER_PACKET);
    let reads: Vec<&str> = steps
        .iter()
        .copied()
        .filter(|s| s.starts_with('r'))
        .collect();
    assert_eq!(reads, [block.as_str(), &block, &block, "r28"], "{record}");
    let at_0 = format!("w{head}@0");
    assert_eq!(steps.len(), 2 + 2 * reads.len(), "{record}");
    assert_eq!(steps[0], at_0, "the reserve first: {record}");
    assert_eq!(steps[steps.len() - 1], at_0, "the head last: {record}");
    let mut at = head;
    for pair in steps[1..steps.len() - 1].chunks(2) {
        assert!(pair[0].starts_with('r'), "a read: {record}");
        let packet = pair[1]
            .strip_prefix('w')
            .and_then(|w| w.split_once('@'))
            .and_then(|(bytes, from)| {
                Some((bytes.parse::<usize>().ok()?, from.parse::<usize>().ok()?))
            });
        assert!(
            packet.is_some_and(|(bytes, from)| from == at && bytes <= m4a::MAX_PACKET_BYTES),
            "each read is followed by its packet's write, after the last: {record}"
        );
        at += packet.map_or(0, |(bytes, _)| bytes);
    }
}

/// The output of a sink test, in `saves/`.
const SAVE_SINK: &str = "saves/1792640000000-1.out";
/// What a sink test puts after its reserve.
const MARKER: [u8; 3] = [7, 8, 9];

/// A head of `len` bytes, with no zero, so a reserve left in place shows.
fn head_of(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8 + 1).collect()
}

/// A sink on the file at [`SAVE_SINK`], made empty.
async fn file_sink() -> EncodeOut {
    plant_folder("saves").await;
    EncodeOut::File(OutFile::open(SAVE_SINK).await.expect("the file opens"))
}

/// The parts of a sink of the memory path, as bytes.
fn parts_of(parts: &js_sys::Array) -> Vec<Vec<u8>> {
    parts
        .iter()
        .map(|part| Uint8Array::new(&part).to_vec())
        .collect()
}

/// Step 1 of `plans/completed/m4a-m3.md`: a reserve is one unit that the head
/// replaces.  On the storage path, the zeros go in writes of at most 64
/// KiB, each a whole array (MEM-5).  The head then goes in one write at 0.
#[wasm_bindgen_test]
async fn a_reserve_is_one_unit_that_the_head_replaces() {
    let block = 64 * 1024;
    for (len, reserve_writes) in [
        (block + 1, format!("w{block}@0 w1@{block}")),
        (block, format!("w{block}@0")),
    ] {
        fresh().await;
        let head = head_of(len);
        let mut out = file_sink().await;
        start_order_spy();
        let written = async {
            out.reserve(len).await?;
            out.put(&MARKER).await?;
            out.replace_head(&head).await
        }
        .await;
        let record = stop_order_spy();
        written.expect("written");
        let EncodeOut::File(file) = out else {
            unreachable!("a file stays a file")
        };
        file.close().await.expect("closed");
        assert_eq!(
            record,
            format!("{reserve_writes} w3@{len} w{len}@0"),
            "{len} bytes: the reserve in blocks, the marker after it, then the head at 0"
        );
        let bytes = read_at(SAVE_SINK).await.expect("the file");
        assert!(
            bytes == [head.as_slice(), &MARKER].concat(),
            "{len} bytes: the file is the head, then the marker"
        );

        let mut out = EncodeOut::Parts(js_sys::Array::new());
        out.reserve(len).await.expect("reserved");
        out.put(&MARKER).await.expect("put");
        let EncodeOut::Parts(parts) = &out else {
            unreachable!("parts stay parts")
        };
        assert!(
            parts_of(parts) == [vec![0; len], MARKER.to_vec()],
            "{len} bytes: the reserve is one part of zeros, then the marker"
        );
        out.replace_head(&head).await.expect("replaced");
        let EncodeOut::Parts(parts) = out else {
            unreachable!("parts stay parts")
        };
        assert!(
            parts_of(&parts) == [head.clone(), MARKER.to_vec()],
            "{len} bytes: the head replaces the reserve, and the marker stays"
        );
    }
}

/// MEM-1 and MEM-4: the zeros of a reserve are made in JS, not in
/// WebAssembly memory, on each sink.
#[wasm_bindgen_test]
async fn a_reserve_holds_its_zeros_outside_wasm_memory() {
    fresh().await;
    let len = 1 << 20;
    for mut out in [file_sink().await, EncodeOut::Parts(js_sys::Array::new())] {
        let before = LIVE.with(Cell::get);
        PEAK.with(|peak| peak.set(before));
        out.reserve(len).await.expect("reserved");
        let held = PEAK.with(Cell::get) - before;
        let what = match &out {
            EncodeOut::File(_) => "file",
            EncodeOut::Parts(_) => "parts",
        };
        assert!(
            held < 1024,
            "MEM-1: a reserve of {len} bytes on the {what} sink held {held} bytes of \
             WebAssembly memory.  Fix: make the zeros as JS arrays."
        );
        if let EncodeOut::File(file) = out {
            file.close().await.expect("closed");
            let size = read_at(SAVE_SINK).await.map(|b| b.len());
            assert_eq!(size, Some(len), "the file holds the reserve");
        }
    }
}

/// The peak of the counting allocator during a stored encode of `seconds`
/// of a save's WAV, and the size of the file.
async fn stored_peak(codec: Codec, seconds: usize) -> (usize, usize) {
    fresh().await;
    let frames = seconds * TONE_RATE as usize;
    let (wav, _, _) = save_wav(frames);
    plant_at(SAVE_WAV, &wav).await;
    drop(wav);
    let out = save_out(codec);
    let before = LIVE.with(Cell::get);
    PEAK.with(|peak| peak.set(before));
    encode_stored(codec, SAVE_WAV, frames, out)
        .await
        .expect("no error reply");
    let held = PEAK.with(Cell::get) - before;
    assert!(matches!(last_file(codec.kind()), Encoded::Stored { .. }));
    (held, read_at(out).await.expect("the file").len())
}

/// MEM-1: a stored FLAC encode holds the same memory whatever the song's
/// length.
#[wasm_bindgen_test]
async fn a_stored_flac_keeps_the_worker_memory_flat() {
    let (ten, _) = stored_peak(Codec::Flac, 10).await;
    let (sixty, _) = stored_peak(Codec::Flac, 60).await;
    assert!(
        sixty <= ten + 64 * 1024,
        "MEM-1: a stored FLAC of 60 s held {sixty} bytes at its peak, and of 10 s {ten}.  \
         Fix: read the WAV one batch at a time, and write each frame at once."
    );
    let (thirty, _) = stored_peak(Codec::Flac, 30).await;
    let one_channel = 4 * TONE_FRAMES;
    assert!(
        thirty < one_channel / 10,
        "MEM-1: a stored FLAC of 30 s held {thirty} bytes at its peak, more than a tenth \
         of one channel's {one_channel}"
    );
}

/// The packets of an ALAC of `seconds` at [`TONE_RATE`], from `Layout`.
fn alac_packets_of(seconds: usize) -> usize {
    m4a::Layout::new(
        m4a::Codec::Alac,
        (seconds * TONE_RATE as usize) as u64,
        TONE_RATE,
        None,
        m4a::Order::FastStart,
    )
    .expect("a layout")
    .packets()
}

/// The peak of the counting allocator during an encode of `seconds` of
/// two tones on the memory path.  JS holds the input and the parts.
async fn arrays_peak(codec: Codec, seconds: usize) -> usize {
    fresh().await;
    let frames = seconds * TONE_RATE as usize;
    let (left, right) = (tone(220.0, frames), tone(330.0, frames));
    let before = LIVE.with(Cell::get);
    PEAK.with(|peak| peak.set(before));
    encode(codec, None, arrays(&left, &right, Some(TONE_RATE)))
        .await
        .expect("encoded");
    let held = PEAK.with(Cell::get) - before;
    assert_eq!(sent(codec.kind()).len(), 1, "one {} reply", codec.kind());
    held
}

/// The growth of an ALAC encode's peak from 10 s to 60 s, on `path`, is the
/// packet table only ("Memory of the encode", `plans/completed/m4a-m3.md`).
/// The parent allows 12 bytes for each packet more: 4 for its size, and
/// about 8 in `moov`.  That is the parent's bound for the end of the encode,
/// which `the_end_of_an_alac_holds_only_its_head` measures.  At 10 s and
/// 60 s the peak is in the loop, where only the sizes grow, so the growth is
/// also at most 4 bytes for each packet.  The 4-byte bound implies the
/// 12-byte one.  Each bound has a fixed slack of 1 KiB.
fn assert_packet_table_growth(path: &str, ten: usize, sixty: usize) {
    let more = alac_packets_of(60) - alac_packets_of(10);
    let slack = 1024;
    let growth = sixty.saturating_sub(ten);
    web_sys::console::log_1(
        &format!(
            "an ALAC of 10 s and 60 s on the {path} path: peaks of {ten} and {sixty} bytes, \
             {growth} bytes more for {more} more packets"
        )
        .into(),
    );
    assert!(
        growth <= 12 * more + slack,
        "MEM-1: on the {path} path, an ALAC of 60 s held {growth} bytes more than one of 10 s, \
         more than 12 bytes for each of {more} more packets and {slack}, the parent's \
         bound for the end.  The 4-byte bound below implies it.  Fix: keep only the packet \
         sizes, and put each packet at once."
    );
    assert!(
        growth <= 4 * more + slack,
        "MEM-1: on the {path} path, an ALAC of 60 s held {growth} bytes more than one of 10 s, \
         more than 4 bytes for each of {more} more packets and {slack}.  Fix: make the sizes \
         with `Vec::with_capacity(layout.packets())`."
    );
}

/// MEM-1 and MEM-4: a stored ALAC encode holds its packet table, and no
/// more, as the song grows.
#[wasm_bindgen_test]
async fn a_stored_alac_holds_only_its_packet_table() {
    let (ten, _) = stored_peak(Codec::Alac, 10).await;
    let (sixty, _) = stored_peak(Codec::Alac, 60).await;
    assert_packet_table_growth("storage", ten, sixty);
    let (thirty, _) = stored_peak(Codec::Alac, 30).await;
    let one_channel = 4 * TONE_FRAMES;
    assert!(
        thirty < one_channel / 10,
        "MEM-1: a stored ALAC of 30 s held {thirty} bytes at its peak, more than a tenth \
         of one channel's {one_channel}"
    );
}

/// MEM-1 and MEM-4: an ALAC encode on the memory path holds its packet
/// table, and no more, as the song grows.  A request with no name gets the
/// reply name `stem.m4a`.
#[wasm_bindgen_test]
async fn an_alac_is_encoded_in_blocks() {
    let ten = arrays_peak(Codec::Alac, 10).await;
    let sixty = arrays_peak(Codec::Alac, 60).await;
    // Nit 1-9 of review round 1 of M3: a request with no name gets the
    // name of an M4A, not of the kind `alac`.
    let reply = sent("alac").pop();
    assert!(reply.is_some(), "an alac reply");
    assert_eq!(
        field(&reply.expect("a reply"), "name")
            .as_string()
            .as_deref(),
        Some("stem.m4a")
    );
    assert_packet_table_growth("memory", ten, sixty);
}

/// Finding 2-1 of review round 2 of M3: the end of an ALAC encode holds
/// only the head beside the packet table, on each sink.  The layout has 20
/// minutes, 12,920 packets: above about 10,000 packets the end is the peak
/// of the encode.  The test makes the sizes, so it encodes nothing.
#[wasm_bindgen_test]
async fn the_end_of_an_alac_holds_only_its_head() {
    fresh().await;
    let frames = 20 * 60 * TONE_RATE as usize;
    let layout = m4a::Layout::new(
        m4a::Codec::Alac,
        frames as u64,
        TONE_RATE,
        None,
        m4a::Order::FastStart,
    )
    .expect("a layout");
    assert!(layout.packets() > 10_000, "{} packets", layout.packets());
    let sizes = vec![4_000_u32; layout.packets()];
    let cookie = m4a::AlacEncoder::new(TONE_RATE).cookie();
    let slack = 1024;
    for mut out in [file_sink().await, EncodeOut::Parts(js_sys::Array::new())] {
        out.reserve(layout.head_len()).await.expect("reserved");
        let before = LIVE.with(Cell::get);
        PEAK.with(|peak| peak.set(before));
        let ended = alac_end(&layout, &sizes, cookie, &mut out).await;
        let held = PEAK.with(Cell::get) - before;
        assert!(ended.is_ok(), "{ended:?}");
        let what = match &out {
            EncodeOut::File(_) => "file",
            EncodeOut::Parts(_) => "parts",
        };
        assert!(
            held <= layout.head_len() + slack,
            "MEM-1: the end of an ALAC of {} packets on the {what} sink held {held} bytes, \
             more than its head of {} bytes and {slack}.  Fix: make the head in one buffer \
             of `head_len()`, and hold nothing more.",
            layout.packets(),
            layout.head_len()
        );
        if let EncodeOut::File(file) = out {
            file.close().await.expect("closed");
        }
    }
}

/// The MP3 exception of D4 of M8 (TD-59): a stored MP3 encode holds the
/// MP3's frames until `finish()`, and no more than 4 times the MP3's size
/// plus 1 MiB.
#[wasm_bindgen_test]
async fn a_stored_mp3_holds_at_most_four_times_its_file() {
    for kbps in [192, 256] {
        let (held, size) = stored_peak(Codec::Mp3 { kbps }, 60).await;
        web_sys::console::log_1(
            &format!(
                "a stored MP3 of 60 s at {kbps} kbit/s: {size} bytes of MP3, a peak of {held} bytes ({:.2} times the MP3)",
                held as f64 / size as f64
            )
            .into(),
        );
        assert!(
            held < 4 * size + (1 << 20),
            "MEM-1: a stored MP3 of 60 s at {kbps} kbit/s ({size} bytes) held {held} bytes at its peak"
        );
    }
}

/// D4 of M8: a stored encode that fails replies `failed` with its output
/// path, removes its WAV, and leaves no output file.  Only a malformed
/// request gives `error`.
#[wasm_bindgen_test]
async fn a_failed_stored_encode_says_why_and_leaves_no_file() {
    let frames = 3 * FLAC_BLOCK + 7;
    for codec in [Codec::Flac, Codec::Alac, MP3_192] {
        let (kind, out) = (codec.kind(), save_out(codec));
        for case in [
            "wrong size",
            "too long",
            "missing",
            "no handle",
            "write refused",
        ] {
            fresh().await;
            let (wav, _, _) = save_wav(frames);
            match case {
                "wrong size" => plant_at(SAVE_WAV, &wav[..wav.len() - 4]).await,
                // Finding 3-4 of review round 3 of M8: 4 bytes more.
                "too long" => plant_at(SAVE_WAV, &[wav.as_slice(), &[0; 4]].concat()).await,
                "missing" => plant_folder("saves").await,
                _ => plant_at(SAVE_WAV, &wav).await,
            }
            let restore = (case == "no handle").then(|| refuse_sync_handle(1));
            if case == "write refused" {
                start_sync_spy(2);
            }
            let encoded = encode_stored(codec, SAVE_WAV, frames, out).await;
            if case == "write refused" {
                stop_sync_spy();
            }
            if let Some(restore) = restore {
                restore.call0(&JsValue::NULL).expect("restored");
            }
            encoded.unwrap_or_else(|e| panic!("{kind}, {case}: an error reply: {e}"));
            match last_file(kind) {
                Encoded::Failed { path, text, .. } => {
                    assert_eq!(path, out, "{kind}, {case}");
                    assert!(!text.is_empty(), "{kind}, {case}");
                }
                other => panic!("{kind}, {case}: {other:?}"),
            }
            assert_eq!(
                names_in("saves").await.as_deref(),
                Some(""),
                "{kind}, {case}: no WAV and no output stay"
            );
            assert!(sent("encode-error").is_empty(), "{kind}, {case}");
        }
    }
}

/// D4 of M8: two stored encodes run at once, and the one that fails
/// leaves the other's WAV and output whole.
#[wasm_bindgen_test]
async fn a_failed_stored_encode_leaves_another_encode_whole() {
    for codec in [Codec::Flac, Codec::Alac] {
        let (kind, ext) = (codec.kind(), codec.extension());
        fresh().await;
        let (wav, left, right) = save_wav(TONE_FRAMES);
        plant_at(SAVE_WAV, &wav).await;
        plant_at("saves/1792640000000-2.wav", &wav[..wav.len() - 4]).await;
        let (good, bad) = (save_out(codec), format!("saves/1792640000000-2.{ext}"));
        for (wav, out) in [
            (SAVE_WAV.to_string(), good.to_string()),
            ("saves/1792640000000-2.wav".to_string(), bad.clone()),
        ] {
            wasm_bindgen_futures::spawn_local(async move {
                encode_stored(codec, &wav, TONE_FRAMES, &out)
                    .await
                    .expect("no error reply");
            });
        }
        until(|| sent(kind).len() == 2).await;
        let files: Vec<Encoded> = sent(kind)
            .iter()
            .map(|r| match EncodeReply::from_js(r).expect("a reply") {
                EncodeReply::Flac { file, .. } | EncodeReply::Alac { file, .. } => file,
                other => panic!("{other:?}"),
            })
            .collect();
        assert!(
            files
                .iter()
                .any(|f| matches!(f, Encoded::Failed { path, .. } if *path == bad)),
            "{kind}: the short WAV fails: {files:?}"
        );
        assert!(
            files
                .iter()
                .any(|f| matches!(f, Encoded::Stored { path } if path == good)),
            "{kind}: the other is stored: {files:?}"
        );
        assert_eq!(
            names_in("saves").await,
            Some(format!("1792640000000-1.{ext}")),
            "{kind}"
        );
        let stored = read_at(good).await.unwrap_or_default();
        assert!(!stored.is_empty(), "{kind}: the stored file has its bytes");
        assert!(
            stored == arrays_file(codec, &left, &right).await,
            "{kind}: the stored file is whole"
        );
    }
}

/// D5 of M8: a stored request that names a file outside `saves/`, or a
/// malformed one, gives `error`, and the worker removes nothing.
#[wasm_bindgen_test]
async fn a_stored_encode_outside_saves_or_malformed_is_refused() {
    let session_wav = "sessions/1792640000000/stems/bass.wav";
    let (wav, _, _) = save_wav(7);
    let request = |kind: &str, wav: &str, out: Option<&str>| {
        let mut fields = vec![
            ("type", kind.into()),
            ("wav", wav.into()),
            ("frames", 7.into()),
            ("rate", 44_100.into()),
        ];
        if let Some(out) = out {
            fields.push(("out", out.into()));
        }
        message(&fields)
    };
    let outside = |field: &str, path: &str| {
        let or_encodes = if field == "out" { " or encodes/" } else { "" };
        format!("{field} must be a file in saves/{or_encodes}, not {path:?}")
    };
    for (wav_path, out, why) in [
        (session_wav, Some(SAVE_FLAC), outside("wav", session_wav)),
        (
            SAVE_WAV,
            Some("sessions/1792640000000/stems/bass.flac"),
            outside("out", "sessions/1792640000000/stems/bass.flac"),
        ),
        (
            SAVE_WAV,
            Some("saves/../bass.flac"),
            outside("out", "saves/../bass.flac"),
        ),
        (SAVE_WAV, Some("saves/"), outside("out", "saves/")),
        (SAVE_WAV, Some("encodes/"), outside("out", "encodes/")),
        (
            SAVE_WAV,
            Some("encodes/../bass.flac"),
            outside("out", "encodes/../bass.flac"),
        ),
        (
            "encodes/1.wav",
            Some(SAVE_FLAC),
            outside("wav", "encodes/1.wav"),
        ),
        (
            "saves/sub/1.wav",
            Some(SAVE_FLAC),
            outside("wav", "saves/sub/1.wav"),
        ),
        (
            SAVE_WAV,
            Some(SAVE_WAV),
            "wav and out must be two files".to_string(),
        ),
        (
            SAVE_WAV,
            None,
            "a stored encode names its out file".to_string(),
        ),
    ] {
        for kind in ["flac", "alac", "aac"] {
            fresh().await;
            plant_at(wav_path, &wav).await;
            handle(request(kind, wav_path, out)).await;
            let errors = sent("encode-error");
            assert_eq!(errors.len(), 1, "{kind}: {wav_path} to {out:?}");
            assert_eq!(field(&errors[0], "of").as_string().as_deref(), Some(kind));
            // Nit 2-9 of review round 2 of M8: each case for its own reason.
            assert_eq!(
                field(&errors[0], "text").as_string().as_deref(),
                Some(why.as_str()),
                "{wav_path} to {out:?}"
            );
            // So the page knows which encode the worker refused.
            assert_eq!(
                field(&errors[0], "path").as_string().as_deref(),
                out,
                "{kind}: {wav_path} to {out:?}: the refusal names its output"
            );
            assert!(sent(kind).is_empty(), "{kind}: {wav_path} to {out:?}");
            assert_eq!(
                read_at(wav_path).await,
                Some(wav.clone()),
                "{wav_path} to {out:?}: the worker removed nothing"
            );
        }
    }
}

/// The refusal of a stored encode that the worker cannot read names its
/// output too.  A refused request with no output names none.
#[wasm_bindgen_test]
async fn the_refusal_of_a_malformed_encode_names_its_output() {
    for (out, want) in [
        (Some("encodes/bass.flac".into()), Some("encodes/bass.flac")),
        (Some(5.into()), None),
        (None, None),
    ] {
        fresh().await;
        // With no `rate` and no `frames`.
        let mut fields = vec![
            ("type", "flac".into()),
            ("name", "bass".into()),
            ("wav", SAVE_WAV.into()),
        ];
        fields.extend(out.map(|out| ("out", out)));
        handle(message(&fields)).await;
        let errors = sent("encode-error");
        assert_eq!(errors.len(), 1, "{want:?}");
        assert_eq!(field(&errors[0], "path").as_string().as_deref(), want);
        let name = field(&errors[0], "name").as_string();
        assert_eq!(name.as_deref(), Some("bass"), "and its name");
    }
}

/// The 44-byte header of a 16-bit stereo WAV at 44.1 kHz of `frames`
/// frames, written out field by field.
fn wav_header(frames: u32) -> Vec<u8> {
    let data = 4 * frames;
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&44_100u32.to_le_bytes());
    out.extend_from_slice(&176_400u32.to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    out
}

/// A WAV file of interleaved 16-bit `frames` (left, right).
fn wav_file(frames: &[(i16, i16)]) -> Vec<u8> {
    let mut out = wav_header(frames.len() as u32);
    for (l, r) in frames {
        out.extend_from_slice(&l.to_le_bytes());
        out.extend_from_slice(&r.to_le_bytes());
    }
    out
}

/// MEM-1: proves each path in this crate's `clippy.toml` (see the `#[expect]`s).
#[wasm_bindgen_test]
fn mem1_lint_is_on_for_js_arrays() {
    #[expect(
        clippy::disallowed_methods,
        reason = "MEM-1 canary: clippy fails here if this path is off"
    )]
    let slice = [1.0_f32].to_vec();
    #[expect(
        clippy::disallowed_methods,
        reason = "MEM-1 canary: clippy fails here if this path is off"
    )]
    let bytes = js_sys::Uint8Array::from(&[2_u8][..]).to_vec();
    #[expect(
        clippy::disallowed_methods,
        reason = "MEM-1 canary: clippy fails here if this path is off"
    )]
    let floats = js_sys::Float32Array::from(&[3.0_f32][..]).to_vec();
    assert_eq!((slice, bytes, floats), (vec![1.0], vec![2], vec![3.0]));
}

mod aac;

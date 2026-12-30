//! Browser tests of reads of a file that another worker writes (Step 1 of
//! `plans/completed/listen-along-m2.md`).  A second worker, from a Blob URL,
//! writes a capture file as the write worker does.  This worker reads each
//! new span as `CaptureMix` does: a new `getFile()`, then `FileReaderSync`.
//! Step 2 of `plans/completed/listen-along-m3.md` adds a second worker that
//! reads each `.part` file of `StemWriter` as the page does.

use super::*;
use crate::web::capture::CAPTURE_TRIES;
use std::collections::BTreeMap;
use stem_protocol::browser::file_at;

#[wasm_bindgen(inline_js = r#"
// The second worker.  For each block, it writes `block_bytes` after the
// bytes so far, flushes, and posts the end of the bytes.  With `hold`, it
// keeps one sync access handle open for all the blocks, as `StemWriter`
// does.  Else it opens and closes one for each block, as the write worker
// does.  The first block is the 44-byte header.
const WRITER = `
const byte_at = (off) => (off * 7 + (off >> 11)) & 255;
self.onmessage = async (e) => {
  const { path, blocks, block_bytes, every_ms, hold } = e.data;
  const parts = path.split("/").filter((s) => s);
  const name = parts.pop();
  let d = await navigator.storage.getDirectory();
  for (const p of parts) d = await d.getDirectoryHandle(p, { create: true });
  const fh = await d.getFileHandle(name, { create: true });
  let held = null;
  if (hold) held = await fh.createSyncAccessHandle();
  let at = 0;
  for (let i = 0; i <= blocks; i++) {
    const n = i === 0 ? 44 : block_bytes;
    const bytes = new Uint8Array(n);
    for (let k = 0; k < n; k++) bytes[k] = byte_at(at + k);
    try {
      const h = held || (await fh.createSyncAccessHandle());
      try {
        if (i === 0) await h.truncate(0);
        await h.write(bytes, { at });
        await h.flush();
      } finally {
        if (!held) await h.close();
      }
      at += n;
      self.postMessage({ end: at });
    } catch (err) {
      self.postMessage({ failed: err.name || String(err) });
    }
    await new Promise((r) => setTimeout(r, every_ms));
  }
  if (held) await held.close();
  self.postMessage({ done: true });
};
`;
export function growing_writer(path, blocks, block_bytes, every_ms, hold) {
  const url = URL.createObjectURL(new Blob([WRITER], { type: "text/javascript" }));
  const worker = new Worker(url);
  const queue = [];
  let wake = null;
  const put = (m) => { queue.push(m); if (wake) { const w = wake; wake = null; w(); } };
  worker.onmessage = (e) => put(e.data);
  worker.onerror = (e) => { e.preventDefault(); put({ failed: "WorkerError: " + e.message, done: true }); };
  worker.postMessage({ path, blocks, block_bytes, every_ms, hold });
  return {
    next: async () => {
      while (queue.length === 0) await new Promise((r) => { wake = r; });
      return queue.shift();
    },
    end: () => { worker.terminate(); URL.revokeObjectURL(url); },
  };
}
export async function growing_next(writer) { return await writer.next(); }
export function growing_end(writer) { writer.end(); }
"#)]
extern "C" {
    fn growing_writer(
        path: &str,
        blocks: u32,
        block_bytes: u32,
        every_ms: u32,
        hold: bool,
    ) -> JsValue;
    async fn growing_next(writer: &JsValue) -> JsValue;
    fn growing_end(writer: &JsValue);
}

/// The byte at offset `off` of the file that the second worker writes.
fn byte_at(off: usize) -> u8 {
    ((off * 7 + (off >> 11)) & 255) as u8
}

/// Blocks of one second of 32-bit float stereo, as a capture writes.
const BLOCK_BYTES: u32 = 352_800;
const BLOCKS: u32 = 100;
/// The most tries of one span in the measure.
const MOST_TRIES: u32 = 10;

/// What one run of the measure counted.
#[derive(Debug, Default)]
struct Measure {
    /// The posts of the second worker that gave the end of a block.
    written: u32,
    /// The failed writes, by error name.
    write_failures: BTreeMap<String, u32>,
    /// The failed `getFile()` calls, by error name.
    file_failures: BTreeMap<String, u32>,
    /// The failed reads, by error name; "short" for fewer bytes than the
    /// span.
    read_failures: BTreeMap<String, u32>,
    /// The spans read whole, and the spans that no try read.
    read: u32,
    unread: u32,
    /// The most tries that one span needed.
    most_tries: u32,
    /// The bytes read that were not the bytes written.
    wrong_bytes: usize,
}

fn error_name(e: &JsValue) -> String {
    e.dyn_ref::<js_sys::Error>()
        .map(|err| String::from(err.name()))
        .unwrap_or_else(|| js_text(e))
}

/// Bytes `start..end` of the file, as `CaptureMix` will read them.
fn read_span(file: &Blob, start: f64, end: f64) -> Result<Uint8Array, JsValue> {
    blob_range(file, start, end)
}

/// Runs the second worker over `path`, and reads each new span as it is
/// posted.  `hold` keeps one handle open for all the blocks.
async fn measure(path: &str, hold: bool) -> Measure {
    let writer = growing_writer(path, BLOCKS, BLOCK_BYTES, 20, hold);
    let mut m = Measure::default();
    let mut last = 0usize;
    loop {
        let post = growing_next(&writer).await;
        let field = |name: &str| Reflect::get(&post, &name.into()).unwrap_or(JsValue::UNDEFINED);
        if let Some(name) = field("failed").as_string() {
            *m.write_failures.entry(name).or_default() += 1;
        }
        if field("done").as_bool() == Some(true) {
            break;
        }
        let Some(end) = field("end").as_f64() else {
            continue;
        };
        m.written += 1;
        let end = end as usize;
        let mut tries = 0;
        let got = loop {
            if tries == MOST_TRIES {
                break None;
            }
            tries += 1;
            let file = match file_at(path).await {
                Ok(file) => file,
                Err(e) => {
                    *m.file_failures.entry(error_name(&e)).or_default() += 1;
                    continue;
                }
            };
            match read_span(&file, last as f64, end as f64) {
                Ok(bytes) if bytes.length() as usize == end - last => break Some(bytes.to_vec()),
                Ok(_) => *m.read_failures.entry("short".into()).or_default() += 1,
                Err(e) => *m.read_failures.entry(error_name(&e)).or_default() += 1,
            }
        };
        match got {
            Some(bytes) => {
                m.read += 1;
                m.most_tries = m.most_tries.max(tries);
                m.wrong_bytes += (0..bytes.len())
                    .filter(|&k| bytes[k] != byte_at(last + k))
                    .count();
            }
            None => m.unread += 1,
        }
        last = end;
    }
    growing_end(&writer);
    m
}

fn browser() -> String {
    Reflect::get(&js_sys::global(), &"navigator".into())
        .and_then(|n| Reflect::get(&n, &"userAgent".into()))
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default()
}

/// The write worker's way: a handle for each block.  Each write succeeds,
/// and each span reads whole, with the bytes written, within the tries of
/// `CaptureMix`.
#[wasm_bindgen_test]
async fn a_file_that_another_worker_writes_block_by_block_reads_as_it_grows() {
    wipe().await;
    let m = measure("sessions/1/src/0.wav", false).await;
    web_sys::console::log_1(
        &format!(
            "growing reads, a handle for each block, {}: {m:?}",
            browser()
        )
        .into(),
    );
    assert_eq!(m.write_failures, BTreeMap::new(), "no write fails: {m:?}");
    assert_eq!(m.written, BLOCKS + 1, "{m:?}");
    assert_eq!(m.unread, 0, "each span reads: {m:?}");
    assert_eq!(m.read, BLOCKS + 1, "{m:?}");
    assert_eq!(m.wrong_bytes, 0, "the bytes written: {m:?}");
    assert!(
        m.most_tries <= CAPTURE_TRIES,
        "each span reads within the tries of the route: {m:?}"
    );
    wipe().await;
}

/// `StemWriter`'s way: one handle for all the blocks, for the reads of the
/// stem files (Step 6 and M3).  Each write runs, and each span reads, with
/// the bytes written.
#[wasm_bindgen_test]
async fn a_file_that_another_worker_holds_open_reads_as_it_grows() {
    wipe().await;
    let m = measure("sessions/1/stems/bass.part", true).await;
    web_sys::console::log_1(
        &format!("growing reads, one handle held, {}: {m:?}", browser()).into(),
    );
    assert_eq!(m.written, BLOCKS + 1, "{m:?}");
    assert_eq!(m.unread, 0, "each span reads: {m:?}");
    assert_eq!(m.wrong_bytes, 0, "the bytes written: {m:?}");
    wipe().await;
}

#[wasm_bindgen(inline_js = r#"
// A second worker that reads a range of a file as the page's reader does:
// a new `File` from `getFile()`, then `Blob.slice().arrayBuffer()`.
const READER = `
self.onmessage = async (e) => {
  const { path, start, end } = e.data;
  try {
    const parts = path.split("/").filter((s) => s);
    const name = parts.pop();
    let d = await navigator.storage.getDirectory();
    for (const p of parts) d = await d.getDirectoryHandle(p);
    const file = await (await d.getFileHandle(name)).getFile();
    const bytes = await file.slice(start, end).arrayBuffer();
    self.postMessage({ bytes, size: file.size }, [bytes]);
  } catch (err) {
    self.postMessage({ failed: (err.name || "Error") + ": " + err.message });
  }
};
`;
export function part_reader() {
  const url = URL.createObjectURL(new Blob([READER], { type: "text/javascript" }));
  const worker = new Worker(url);
  return {
    read: (path, start, end) =>
      new Promise((resolve) => {
        worker.onmessage = (e) => resolve(e.data);
        worker.onerror = (e) => { e.preventDefault(); resolve({ failed: "WorkerError: " + e.message }); };
        worker.postMessage({ path, start, end });
      }),
    end: () => { worker.terminate(); URL.revokeObjectURL(url); },
  };
}
export async function part_read(reader, path, start, end) { return await reader.read(path, start, end); }
export function part_reader_end(reader) { reader.end(); }
"#)]
extern "C" {
    fn part_reader() -> JsValue;
    async fn part_read(reader: &JsValue, path: &str, start: f64, end: f64) -> JsValue;
    fn part_reader_end(reader: &JsValue);
}

/// The stems that `StemWriter` writes in the test of the `.part` files.
const PART_STEMS: [&str; 6] = ["bass", "drums", "other", "vocals", "guitar", "piano"];
/// Segments of one step at the default chunk, a tenth of it, so the test
/// writes 6 x 20 segments quickly.
const PART_SEGMENT: usize = 29_440;
const PART_SEGMENTS: usize = 20;

/// The sample of stem `stem`, channel `side`, at frame `k`: a pattern that
/// differs for each stem, channel and frame.
fn part_sample(stem: usize, side: usize, k: usize) -> f32 {
    let v = (k * 31 + stem * 7_919 + side * 104_729) % 60_000;
    v as f32 / 30_000.0 - 1.0
}

/// The bytes that `StemWriter::put` writes for frames `from..to` of a
/// stem: interleaved 16-bit samples, as `pcm16` converts them.
fn part_bytes(stem: usize, from: usize, to: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 * (to - from));
    for k in from..to {
        for side in 0..2 {
            out.extend((pcm16(part_sample(stem, side, k)) as i16).to_le_bytes());
        }
    }
    out
}

/// What one run of the measure of the `.part` files counted.
#[derive(Debug, Default)]
struct PartMeasure {
    /// The reads that gave the whole range, with the bytes written.
    read: u32,
    /// The reads that failed, by error text; "short" for fewer bytes.
    failed: BTreeMap<String, u32>,
    /// The reads whose bytes were not the bytes written.
    wrong: u32,
}

/// Step 2 of `plans/completed/listen-along-m3.md`: after each segment that
/// `StemWriter` writes, with no flush, a second worker reads each `.part`
/// file as the page's reader does.  Each read gives the bytes written.
#[wasm_bindgen_test]
async fn a_part_file_reads_with_its_bytes_after_each_segment_with_no_flush() {
    fresh().await;
    plant_folder(SESSION).await;
    let mut w = StemWriter::open(SESSION, &PART_STEMS, PART_SEGMENT * PART_SEGMENTS)
        .await
        .expect("opened");
    let reader = part_reader();
    let mut m = PartMeasure::default();
    for s in 0..PART_SEGMENTS {
        let start = s * PART_SEGMENT;
        let end = start + PART_SEGMENT;
        let stems = (0..PART_STEMS.len())
            .map(|stem| {
                let side = |side| (start..end).map(|k| part_sample(stem, side, k)).collect();
                [side(0), side(1)]
            })
            .collect();
        w.put(&Segment { start, stems }).await.expect("written");
        for (stem, name) in PART_STEMS.iter().enumerate() {
            let at = |frame: usize| (44 + 4 * frame) as f64;
            let post = part_read(&reader, &part_path(name), at(start), at(end)).await;
            if let Some(text) = field(&post, "failed").as_string() {
                *m.failed.entry(text).or_default() += 1;
                continue;
            }
            let bytes = Uint8Array::new(&field(&post, "bytes")).to_vec();
            if bytes.len() != 4 * PART_SEGMENT {
                *m.failed.entry("short".into()).or_default() += 1;
            } else if bytes != part_bytes(stem, start, end) {
                m.wrong += 1;
            } else {
                m.read += 1;
            }
        }
    }
    part_reader_end(&reader);
    w.abandon().await;
    web_sys::console::log_1(
        &format!(
            "part reads with no flush, {} segments of {PART_SEGMENT} frames, {}: {m:?}",
            PART_SEGMENTS,
            browser()
        )
        .into(),
    );
    assert_eq!(m.failed, BTreeMap::new(), "no read fails: {m:?}");
    assert_eq!(m.wrong, 0, "each read gives the bytes written: {m:?}");
    assert_eq!(m.read, (PART_SEGMENTS * PART_STEMS.len()) as u32, "{m:?}");
    wipe().await;
}

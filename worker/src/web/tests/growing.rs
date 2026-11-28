//! Browser tests of reads of a file that another worker writes (Step 1 of
//! `plans/active/listen-along-m2.md`).  A second worker, from a Blob URL,
//! writes a capture file as the write worker does.  This worker reads each
//! new span as `CaptureMix` does: a new `getFile()`, then `FileReaderSync`.

use super::*;
use crate::web::mix::mix_file;
use std::collections::BTreeMap;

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
/// The tries of one span on M2's route: the most that a run needed (1, in
/// Chrome 158 and Safari 27.2 on 2026-11-29), plus 1.
const ROUTE_TRIES: u32 = 2;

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
            let file = match mix_file(path).await {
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
        m.most_tries <= ROUTE_TRIES,
        "each span reads within the tries of the route: {m:?}"
    );
    wipe().await;
}

/// `StemWriter`'s way: one handle for all the blocks.  A measure for the
/// reads of the stem files (Step 6 and M3): it asserts only that the
/// writes ran and that each span read holds the bytes written.
#[wasm_bindgen_test]
async fn a_file_that_another_worker_holds_open_is_measured() {
    wipe().await;
    let m = measure("sessions/1/stems/bass.part", true).await;
    web_sys::console::log_1(
        &format!("growing reads, one handle held, {}: {m:?}", browser()).into(),
    );
    assert_eq!(m.written, BLOCKS + 1, "{m:?}");
    assert_eq!(m.wrong_bytes, 0, "the bytes written: {m:?}");
    wipe().await;
}

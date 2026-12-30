//! What the workers of the page share beside their messages: small helpers
//! over the browser.  They are here since `stem-protocol` is the one crate
//! that each worker and the page may take (LAYER-1).

use js_sys::Uint8Array;
use wasm_bindgen::prelude::*;
use web_sys::Blob;

#[wasm_bindgen(inline_js = r#"
export function blob_range(blob, start, end) {
  return new Uint8Array(new FileReaderSync().readAsArrayBuffer(blob.slice(start, end)));
}
export async function file_at(path) {
  const parts = path.split("/").filter((s) => s);
  const name = parts.pop();
  let d = await navigator.storage.getDirectory();
  for (const p of parts) d = await d.getDirectoryHandle(p);
  return await (await d.getFileHandle(name)).getFile();
}
"#)]
extern "C" {
    /// Bytes `start..end` of a `Blob`, read synchronously (workers only).
    #[wasm_bindgen(catch)]
    pub fn blob_range(blob: &Blob, start: f64, end: f64) -> Result<Uint8Array, JsValue>;
    /// The file at `path` from the root of the private file system, as a
    /// `File` of its state on disk now.
    #[wasm_bindgen(catch)]
    pub async fn file_at(path: &str) -> Result<Blob, JsValue>;
}

/// A thrown JS value as text: "NotReadableError: ..." for an exception.
pub fn js_text(e: &JsValue) -> String {
    match e.dyn_ref::<js_sys::Error>() {
        Some(err) => format!("{}: {}", err.name(), err.message()),
        None => e.as_string().unwrap_or_else(|| format!("{e:?}")),
    }
}

/// Bytes of the WebAssembly memory of this module, which only ever grows.
pub fn wasm_bytes() -> f64 {
    let mem: js_sys::WebAssembly::Memory = wasm_bindgen::memory().unchecked_into();
    mem.buffer()
        .unchecked_into::<js_sys::ArrayBuffer>()
        .byte_length() as f64
}

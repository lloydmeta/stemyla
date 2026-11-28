//! The stored mix: a mix file in browser storage that the worker reads
//! one span at a time, so its memory does not grow with the song (M4 of
//! `plans/completed/stream-from-storage.md`).
//!
//! The file holds interleaved 32-bit little-endian floats, two for each
//! frame, with no header.  The worker opens it once with `getFile()`,
//! which takes no lock.  The page does not write the file while a
//! separation runs.  Each span is read with `FileReaderSync`, so the
//! demixer's loop needs no `await` to read.
//!
//! If the file is written again after the open, Chrome refuses the next
//! read, but Safari reads the bytes on disk now, at the old size
//! (`docs/references/browser-quirks.md`).  So after the last chunk, the
//! worker gets the file again and compares its size and `lastModified`
//! ([`StoredMix::unchanged`]).  Safari gives `lastModified` in whole
//! seconds, so it misses a write of the same size in the same second
//! (TD-55).
//!
//! [`CaptureMix`] reads a capture file while the page writes it, from byte
//! [`CAPTURE_HEAD`], with no check of its size: the page gives the known
//! frames (M2 of `plans/active/listen-along.md`).

use roformer::demix::{MixSource, Stereo};
use wasm_bindgen::prelude::*;
use web_sys::Blob;

use super::{blob_range, js_text};

#[wasm_bindgen(inline_js = r#"
export async function mix_file(path) {
  const parts = path.split("/").filter((s) => s);
  const name = parts.pop();
  let d = await navigator.storage.getDirectory();
  for (const p of parts) d = await d.getDirectoryHandle(p);
  return await (await d.getFileHandle(name)).getFile();
}
"#)]
extern "C" {
    /// The file at `path` from the root of the private file system, as a
    /// `File` of its state on disk now.
    #[wasm_bindgen(catch)]
    pub(super) async fn mix_file(path: &str) -> Result<Blob, JsValue>;
}

/// Bytes in one frame of the mix file: two 32-bit floats.
const FRAME_BYTES: usize = 8;

/// A mix file, opened and checked against its frames.
pub(super) struct StoredMix {
    path: String,
    file: Blob,
    frames: usize,
    /// The file's size and `lastModified` at the open, kept as numbers:
    /// Safari's `File` gives the values on disk now, not those at the
    /// open.
    opened: (f64, Option<f64>),
}

/// The size and the `lastModified` of a file.
fn stamp(file: &Blob) -> (f64, Option<f64>) {
    let modified = js_sys::Reflect::get(file, &"lastModified".into())
        .ok()
        .and_then(|v| v.as_f64());
    (file.size(), modified)
}

impl StoredMix {
    /// Opens the mix file at `path`, and checks that it holds `frames`
    /// frames.  The error is a text for `unstored`.
    pub(super) async fn open(path: &str, frames: usize) -> Result<Self, String> {
        let file = mix_file(path)
            .await
            .map_err(|e| format!("the mix file could not be opened: {}", js_text(&e)))?;
        // In f64: 8 x frames of a long song does not fit a wasm32 usize.
        let want = FRAME_BYTES as f64 * frames as f64;
        if file.size() != want {
            return Err(format!(
                "the mix file holds {} bytes, not the {want} bytes of {frames} frames",
                file.size()
            ));
        }
        Ok(Self {
            path: path.into(),
            opened: stamp(&file),
            file,
            frames,
        })
    }

    /// Whether the file on disk is still the one opened: the same size and
    /// `lastModified`.  The error is a text for `unstored`.
    pub(super) async fn unchanged(&self) -> Result<(), String> {
        let now = mix_file(&self.path)
            .await
            .map_err(|e| format!("the mix file could not be opened again: {}", js_text(&e)))?;
        let (before, after) = (self.opened, stamp(&now));
        if before != after {
            return Err(format!(
                "the mix file changed during the separation: {} bytes, modified at {:?} ms, then {} bytes at {:?} ms",
                before.0, before.1, after.0, after.1
            ));
        }
        Ok(())
    }

    /// A mix of `frames` frames read from `file`, with no check of its
    /// size, so a test can make a read short.
    #[cfg(test)]
    pub(super) fn unchecked(file: Blob, frames: usize) -> Self {
        Self {
            path: String::new(),
            opened: stamp(&file),
            file,
            frames,
        }
    }
}

impl MixSource for StoredMix {
    type Error = String;

    fn frames(&self) -> usize {
        self.frames
    }

    fn read(&mut self, start: usize, end: usize) -> Result<Stereo, String> {
        read_frames(&self.file, 0, start, end, "the mix file")
    }
}

/// Frames `start..end` of `file`, whose frames start at byte `head`: both
/// channels of interleaved 32-bit little-endian floats.  `what` names the
/// file in an error.
fn read_frames(
    file: &Blob,
    head: usize,
    start: usize,
    end: usize,
    what: &str,
) -> Result<Stereo, String> {
    let at = |frame: usize| head as f64 + FRAME_BYTES as f64 * frame as f64;
    let bytes = blob_range(file, at(start), at(end))
        .map_err(|e| format!("{what} could not be read: {}", js_text(&e)))?;
    let want = FRAME_BYTES * (end - start);
    if bytes.length() as usize != want {
        return Err(format!(
            "{what} gave {} bytes of frames {start} to {end}, not {want}",
            bytes.length()
        ));
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "MEM-1: one span of the file, at most one chunk, not the song"
    )]
    let bytes = bytes.to_vec();
    let sample =
        |k: usize| f32::from_le_bytes([bytes[k], bytes[k + 1], bytes[k + 2], bytes[k + 3]]);
    let channel = |c: usize| {
        (0..end - start)
            .map(|f| sample(FRAME_BYTES * f + 4 * c))
            .collect()
    };
    Ok([channel(0), channel(1)])
}

/// The bytes before the first frame of a capture file: the header of a
/// 32-bit float WAV (M1 of `plans/completed/listen-along-m1.md`).
pub(super) const CAPTURE_HEAD: usize = 44;

/// A source whose known frames grow: a capture file that the page writes
/// while the worker separates it.
pub(super) trait Growing: MixSource<Error = String> {
    /// Gets the file again, as it is on disk now.  Chrome refuses a read of
    /// a `File` after a later write (`docs/references/browser-quirks.md`).
    async fn reopen(&mut self) -> Result<(), String>;
    /// The known frames: the page wrote them to the file.
    fn grow(&mut self, known: usize);
}

/// The capture file of a session, `<session>/src/0.wav`, read from byte
/// [`CAPTURE_HEAD`] while it grows.  It reads no frame past the known
/// frames.  The page writes the file between reads, so it does not use
/// [`StoredMix::unchanged`].
pub(super) struct CaptureMix {
    path: String,
    file: Option<Blob>,
    known: usize,
}

impl CaptureMix {
    pub(super) fn new(session: &str) -> Self {
        Self {
            path: format!("{session}/src/0.wav"),
            file: None,
            known: 0,
        }
    }
}

impl Growing for CaptureMix {
    async fn reopen(&mut self) -> Result<(), String> {
        let file = mix_file(&self.path)
            .await
            .map_err(|e| format!("the capture file could not be opened: {}", js_text(&e)))?;
        self.file = Some(file);
        Ok(())
    }

    fn grow(&mut self, known: usize) {
        self.known = self.known.max(known);
    }
}

impl MixSource for CaptureMix {
    type Error = String;

    fn frames(&self) -> usize {
        self.known
    }

    fn read(&mut self, start: usize, end: usize) -> Result<Stereo, String> {
        if end > self.known {
            return Err(format!(
                "a read of frames {start} to {end} passes the {} known frames of the capture",
                self.known
            ));
        }
        let file = self.file.as_ref().ok_or("the capture file is not open")?;
        read_frames(file, CAPTURE_HEAD, start, end, "the capture file")
    }
}

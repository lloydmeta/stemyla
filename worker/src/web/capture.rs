//! The separation of a capture that grows (M2 of
//! `plans/completed/listen-along.md`).  The page posts `separate` with the
//! capture's number when the user starts to listen.  Then it posts
//! `capture_grow` after each block that it writes to the capture file, and
//! once at the end.  `capture_grow` waits for no turn, so it reaches a
//! separation that runs, or one that waits for its turn.
//!
//! The worker keeps the state of each capture in [`CAPTURES`]: the session
//! of the first `capture_grow` that names one, the known frames, and the
//! end.  Only the separation task of a capture removes its entry, at its
//! end.  So an end that comes before the separation gets its turn is kept.
//! A `capture_grow` wakes each task that waits on its capture, with no
//! timer, since a hidden tab can slow timers.
//!
//! The separation waits for the session, then until the known frames pass
//! `2 * border`, or the end comes.  If the end comes first, or `border` is
//! 0, it separates the whole capture after the end, as [`Demixer::new`]
//! decides.  Else it separates on the growing path
//! ([`Demixer::growing`]).  Both give the same stems.

use std::cell::RefCell;
use std::collections::HashMap;

use roformer::SAMPLE_RATE;
use roformer::demix::Demixer;
use stem_protocol::Reply;
use wasm_bindgen::prelude::*;

use super::mix::{CaptureMix, Growing};
use super::stems::{MAX_WAV_FRAMES, StemError, StemWriter};
use super::{Network, STEMS, Stems, Stop, emit, log, now_s, send, wasm_mb};

/// The error of a capture's separation that the page cancelled: the
/// capture kept nothing, its session is gone, or the write worker wrote a
/// block in part.
pub(super) const KEPT_NOTHING: &str = stem_protocol::CAPTURE_KEPT_NOTHING;

/// The tries of one span of a capture file, each with a new `File`: the
/// most that a run of Step 1 of `plans/completed/listen-along-m2.md` needed
/// (1), plus 1.
pub(super) const CAPTURE_TRIES: u32 = 2;

/// What the page told the worker of one capture.
#[derive(Default)]
struct CaptureState {
    /// The session folder of the first `capture_grow` that named one.
    session: Option<String>,
    /// The known frames of the last `capture_grow`.
    frames: usize,
    /// The capture stopped: `frames` are its final frames.
    end: bool,
    /// A cancel: an end with no session, of 0 frames, or with fewer frames
    /// than the last grow.
    cancel: bool,
    /// The tasks that wait for the next `capture_grow`.
    waiting: Vec<js_sys::Function>,
}

thread_local! {
    static CAPTURES: RefCell<HashMap<u32, CaptureState>> = RefCell::new(HashMap::new());
    /// The captures whose separation task ended.  A later `capture_grow` of
    /// one of them makes no entry again (finding 1-10 of review round 1).
    static ENDED: RefCell<std::collections::HashSet<u32>> =
        RefCell::new(std::collections::HashSet::new());
}

/// What a separation reads of its capture.
#[derive(Clone, Debug, Default)]
struct Seen {
    session: Option<String>,
    frames: usize,
    end: bool,
    cancel: bool,
}

fn seen(capture: u32) -> Seen {
    CAPTURES.with_borrow_mut(|all| {
        let c = all.entry(capture).or_default();
        Seen {
            session: c.session.clone(),
            frames: c.frames,
            end: c.end,
            cancel: c.cancel,
        }
    })
}

/// Waits for the next `capture_grow` of `capture`.
async fn changed(capture: u32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        CAPTURES.with_borrow_mut(|all| all.entry(capture).or_default().waiting.push(resolve));
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// A `capture_grow` request: it keeps what the page said of `capture`, and
/// wakes each task that waits on it.  It refuses, with a log line, a grow
/// (not an end) with fewer frames than the last, and anything after the
/// end.  An end with no session cancels, whatever its frames.  So does an
/// end of 0 frames: the capture kept nothing.  So does an end with fewer
/// frames than the last grow.  A grow of a capture whose task ended is
/// dropped.
pub(super) fn capture_grow(capture: u32, session: Option<String>, frames: usize, end: bool) {
    if ENDED.with_borrow(|ended| ended.contains(&capture)) {
        log(&format!(
            "capture {capture}: a capture_grow after the end of its separation is dropped"
        ));
        return;
    }
    let woken = CAPTURES.with_borrow_mut(|all| {
        let c = all.entry(capture).or_default();
        if c.end {
            log(&format!(
                "capture {capture}: a capture_grow after the end is refused"
            ));
            return Vec::new();
        }
        if end && (session.is_none() || frames == 0) {
            c.end = true;
            c.cancel = true;
        } else if frames < c.frames && end {
            // The end is not lost: the capture cannot shrink, so it cancels
            // (finding 2-9 of review round 2).
            log(&format!(
                "capture {capture}: an end of {frames} frames, after {}, cancels",
                c.frames
            ));
            c.end = true;
            c.cancel = true;
        } else if frames < c.frames {
            log(&format!(
                "capture {capture}: a capture_grow of {frames} frames, after {}, is refused",
                c.frames
            ));
            return Vec::new();
        } else {
            if c.session.is_none() {
                c.session = session;
            }
            c.frames = frames;
            c.end = end;
        }
        std::mem::take(&mut c.waiting)
    });
    for wake in woken {
        let _ = wake.call0(&JsValue::NULL);
    }
}

/// Removes the entry of its capture when dropped: the end of the
/// capture's separation task, whatever way it ends.
pub(super) struct CaptureEntry(pub(super) u32);

impl Drop for CaptureEntry {
    fn drop(&mut self) {
        CAPTURES.with_borrow_mut(|all| all.remove(&self.0));
        ENDED.with_borrow_mut(|ended| ended.insert(self.0));
    }
}

/// The entry of `capture`, if there is one: its session, its frames, its
/// end and its cancel.  For the tests.
#[cfg(test)]
pub(super) fn entry_of(capture: u32) -> Option<(Option<String>, usize, bool, bool)> {
    CAPTURES.with_borrow(|all| {
        all.get(&capture)
            .map(|c| (c.session.clone(), c.frames, c.end, c.cancel))
    })
}

/// Separates the capture `capture` through the network that `network`
/// makes, as "The design" of `plans/completed/listen-along-m2.md` says.  A
/// cancel gives the error [`KEPT_NOTHING`], and leaves no stem file.
pub(super) async fn separate_capture<N: Network>(
    capture: u32,
    chunk: usize,
    overlap: usize,
    network: impl FnOnce(usize) -> N,
    t0: f64,
) -> Result<(), String> {
    separate_capture_from(capture, chunk, overlap, network, t0, CaptureMix::new).await
}

/// [`separate_capture`], with the source that `source` makes for the
/// session, so a test can give a source that fails.
pub(super) async fn separate_capture_from<N: Network, S: Growing>(
    capture: u32,
    chunk: usize,
    overlap: usize,
    network: impl FnOnce(usize) -> N,
    t0: f64,
    source: impl FnOnce(&str) -> S,
) -> Result<(), String> {
    let _entry = CaptureEntry(capture);
    let border = chunk - chunk / overlap;
    let session = loop {
        let now = seen(capture);
        if now.cancel {
            return Err(KEPT_NOTHING.into());
        }
        if let Some(session) = now.session {
            break session;
        }
        changed(capture).await;
    };
    let start = loop {
        let now = seen(capture);
        if now.cancel {
            return Err(KEPT_NOTHING.into());
        }
        if now.end || Demixer::<S>::can_grow(now.frames, chunk, overlap) {
            break now;
        }
        changed(capture).await;
    };
    let mut source = source(&session);
    let d = if start.end {
        source.grow(start.frames);
        log(&format!(
            "capture {capture}: the end came first, so it separates {} frames whole",
            start.frames
        ));
        Demixer::new(source, chunk, overlap, STEMS.len())
    } else {
        log(&format!(
            "capture {capture}: it separates while the capture grows, from {} frames (border {border})",
            start.frames
        ));
        Demixer::growing(source, chunk, overlap, STEMS.len())
    };
    let mut net = network(0);
    capture_song(&mut net, d, &session, capture, chunk, chunk / overlap, t0).await
}

/// Separates the capture in `d` into `session`, as `separate_song` does
/// for a song: `stored` after each segment, then `done` after the end.  A
/// failure of browser storage removes the stem files and sends
/// `unstored`.  A cancel or any other failure removes them too, and is
/// returned for an `error`.
async fn capture_song<S: Growing>(
    net: &mut impl Network,
    mut d: Demixer<S>,
    session: &str,
    capture: u32,
    chunk: usize,
    step: usize,
    t0: f64,
) -> Result<(), String> {
    let mut writer = match StemWriter::open(session, &STEMS, MAX_WAV_FRAMES).await {
        Ok(w) => w,
        Err(StemError::Storage(text)) => {
            send(Reply::Unstored { text });
            return Ok(());
        }
        Err(StemError::Refused(text)) => return Err(text),
    };
    let finished = match capture_chunks(net, &mut d, &mut writer, capture, chunk, step, t0).await {
        Ok(()) => writer.finish(d.output_len()).await.map_err(Stop::from),
        failed => failed,
    };
    match finished {
        Ok(()) => {
            net.finish();
            log(&format!(
                "memory: worker wasm {:.0} MB at the separation's end",
                wasm_mb()
            ));
            send(Reply::Done { secs: now_s() - t0 });
            Ok(())
        }
        Err(stop) => {
            writer.abandon().await;
            match stop {
                Stop::Storage(text) => {
                    send(Reply::Unstored { text });
                    Ok(())
                }
                Stop::Failed(text) => Err(text),
            }
        }
    }
}

/// The chunks that the known frames of a growing capture would give if it
/// ended now: the `total` of its `progress`.
fn known_chunks<S: Growing>(d: &Demixer<S>, known: usize, chunk: usize, step: usize) -> usize {
    if d.needs().is_none() {
        return d.num_chunks();
    }
    (known + 2 * (chunk - step)).div_ceil(step)
}

/// The loop of [`capture_song`] over the chunks.  Before each chunk, it
/// waits until the known frames reach what the chunk needs, or the end
/// comes.  It gets the capture file again before each read, and tries a
/// read that fails again, at most [`CAPTURE_TRIES`] times in all.
async fn capture_chunks<S: Growing>(
    net: &mut impl Network,
    d: &mut Demixer<S>,
    writer: &mut StemWriter,
    capture: u32,
    chunk: usize,
    step: usize,
    t0: f64,
) -> Result<(), Stop> {
    let chunk_secs = step as f64 / f64::from(SAMPLE_RATE);
    let mut first = true;
    loop {
        let known = loop {
            let now = seen(capture);
            if now.cancel {
                return Err(Stop::Failed(KEPT_NOTHING.into()));
            }
            match d.needs() {
                None => break now.frames,
                Some(need) if need <= now.frames => {
                    d.source_mut().grow(now.frames);
                    break now.frames;
                }
                Some(_) if now.end => {
                    d.source_mut().grow(now.frames);
                    d.end(now.frames);
                    break now.frames;
                }
                Some(_) => changed(capture).await,
            }
        };
        let growing = d.needs().is_some();
        let len = if growing { known } else { d.output_len() };
        let total = known_chunks(d, known, chunk, step) as u32;
        if first {
            send(Reply::Progress {
                done: 0,
                total,
                secs: 0.0,
                behind: false,
            });
            first = false;
        }
        if !growing && d.chunk_index() >= d.num_chunks() {
            break;
        }
        let Some(x) = next_input(d).await? else {
            break;
        };
        let tc = now_s();
        let index = d.chunk_index();
        net.stems(index, x, |stem, stereo| d.accept_stem(stem, &stereo))
            .await
            .map_err(Stop::Failed)?;
        d.end_chunk();
        if let Some(seg) = d.take_ready() {
            // `!growing` is a guard.  No segment of a growing capture ends at
            // the known frames, so no run of this loop can tell it from
            // `true`.  The test of `emit` pins it:
            // `emit_sends_the_open_column_only_at_the_end_of_a_song_that_ended`.
            emit(seg, len, !growing, &mut Stems::Stored(&mut *writer)).await?;
        }
        let secs = now_s() - tc;
        let done = d.chunk_index().min(total as usize) as u32;
        log(&format!(
            "chunk {done}/{total}: {secs:.2} s; {}",
            net.so_far()
        ));
        send(Reply::Progress {
            done,
            total,
            secs: now_s() - t0,
            behind: growing && secs > chunk_secs,
        });
    }
    // No segment is left: after the last chunk, `pos` is past the padded
    // song, so its `take_ready` gave every frame that was left.
    Ok(())
}

/// The next chunk's input, with the file got again before each try.  A
/// read that fails [`CAPTURE_TRIES`] times stops the separation for
/// `unstored`.  A failed read changes nothing in the demixer, so a try
/// again reads the same chunk.
async fn next_input<S: Growing>(
    d: &mut Demixer<S>,
) -> Result<Option<roformer::demix::Stereo>, Stop> {
    let mut tries = 0;
    loop {
        tries += 1;
        let read = match d.source_mut().reopen().await {
            Ok(()) => d.next_input(),
            Err(text) => Err(text),
        };
        match read {
            Ok(x) => return Ok(x),
            Err(text) if tries < CAPTURE_TRIES => {
                log(&format!(
                    "a read of the capture failed, so it tries again: {text}"
                ));
            }
            Err(text) => return Err(Stop::Storage(text)),
        }
    }
}

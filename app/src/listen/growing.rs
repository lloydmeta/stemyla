//! The link of a growing song (M3 of `docs/plans/active/listen-along.md`).
//! Web only.
//!
//! A capture whose separation starts at the click of "A browser tab" is
//! the open song from the click: a growing song.  The link is the state
//! that the capture glue, the separator's `onmessage` and `StemApp` share.
//! Each of them runs outside egui frames too, so a hidden tab keeps the
//! ready count and the reader going.

use crate::lane_store::LaneStore;
use crate::lanes::{LaneAudio, Overview, Shown, ShownLane};
use crate::playback::Growth;
use crate::store_meta::LaneFile;
use engine::SharedParams;
use engine::readahead::LaneFormat;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
// The monitor's gain node in the capture context, to its output.
export function lg_gain(ctx, value) {
  const gain = new GainNode(ctx, { gain: value });
  gain.connect(ctx.destination);
  return gain;
}
export function lg_set_gain(node, value) {
  if (node) node.gain.value = value;
}
export function lg_now() { return performance.now(); }
export function lg_gain_value(node) { return node ? node.gain.value : NaN; }
"#)]
extern "C" {
    fn lg_gain(ctx: &JsValue, value: f32) -> JsValue;
    fn lg_set_gain(node: &JsValue, value: f32);
    fn lg_now() -> f64;
    #[cfg(test)]
    fn lg_gain_value(node: &JsValue) -> f64;
}

/// The stems that the worker writes, in its order (`roformer::STEMS`).
pub const STEMS: [&str; 6] = ["bass", "drums", "other", "vocals", "guitar", "piano"];
/// The lane names of a growing song, in the order of
/// `with_original_files`: the stems, then the original.
pub const LANES: [&str; 7] = [
    "bass", "drums", "other", "vocals", "guitar", "piano", "original",
];
/// The bytes before the first frame of a stem file and of the capture
/// file.
const HEAD_BYTES: u64 = 44;

/// The path of each lane file of session `id`, in the order of
/// [`LANES`]: each stem's `.part` file, then the capture file.
pub fn lane_paths(id: &str) -> Vec<String> {
    let folder = crate::store::session_folder(id);
    STEMS
        .iter()
        .map(|name| format!("{folder}/stems/{}.part", stem_protocol::stem_file(name)))
        .chain(std::iter::once(format!("{folder}/src/0.wav")))
        .collect()
}

/// The shown song of a growing capture, at the click: 7 stored lanes of
/// [`super::LIMIT_FRAMES`] frames with no waveform.  The reader takes each
/// lane's path from the link.
pub fn shown(store: &Rc<dyn LaneStore>) -> Shown {
    let frames = super::LIMIT_FRAMES;
    let lane = |name: &str| {
        let format = if name == "original" {
            LaneFormat::F32
        } else {
            LaneFormat::Pcm16
        };
        ShownLane {
            name: name.to_string(),
            audio: LaneAudio::Stored {
                file: LaneFile {
                    path: String::new(),
                    format,
                    data_offset: HEAD_BYTES,
                    data_frames: frames as u64,
                },
                overview: Rc::new(Overview {
                    columns: Vec::new(),
                    scale: 1.0,
                }),
                store: Rc::clone(store),
            },
        }
    };
    Shown {
        sample_rate: super::CAPTURE_RATE,
        frames,
        lanes: LANES.iter().map(|name| lane(name)).collect(),
        mix_overview: None,
    }
}

/// The link of one growing song.  See the module doc.
pub struct Link {
    /// The growing song's controls, with `growing` true.
    pub params: Arc<SharedParams>,
    /// The reader's path list, waker and automatic start.
    pub growth: Rc<Growth>,
    /// The song shown before the click, to show again if the capture keeps
    /// nothing.
    pub earlier: Option<Rc<Shown>>,
    session: RefCell<Option<String>>,
    gain: RefCell<JsValue>,
    first_sound_ms: Cell<Option<f64>>,
    /// The live edge: the frames of the capture file.
    live: Cell<u64>,
    last_stored_ms: Cell<Option<f64>>,
    failed: Cell<bool>,
    /// The reason of an `unstored` of the job, for the status of the end.
    unstored: RefCell<Option<String>>,
    ended: Cell<bool>,
    /// The end (Step 5 of the M3 plan): the stop, the end of the stop's
    /// decode, the move of the stems, and the open of the kept song.
    stopped: Cell<bool>,
    decoded: Cell<bool>,
    kept: Cell<bool>,
    ending: Cell<bool>,
}

impl Link {
    /// The link of the song whose controls are `params`, and whose reader
    /// shares `growth`.  It sets the ready count to 0 and `growing`.
    pub fn new(params: Arc<SharedParams>, growth: Rc<Growth>, earlier: Option<Rc<Shown>>) -> Self {
        params.set_ready(0);
        params.set_growing(true);
        Self {
            params,
            growth,
            earlier,
            session: RefCell::new(None),
            gain: RefCell::new(JsValue::NULL),
            first_sound_ms: Cell::new(None),
            live: Cell::new(0),
            last_stored_ms: Cell::new(None),
            failed: Cell::new(false),
            unstored: RefCell::new(None),
            ended: Cell::new(false),
            stopped: Cell::new(false),
            decoded: Cell::new(false),
            kept: Cell::new(false),
            ending: Cell::new(false),
        }
    }

    /// Makes the monitor's gain node in the capture context `ctx`, with
    /// gain 0, and gives it, for `Options::monitor`.
    pub fn monitor(&self, ctx: &JsValue) -> JsValue {
        let gain = lg_gain(ctx, 0.0);
        self.gain.replace(gain.clone());
        gain
    }

    /// The first sound: the capture file of session `id` is open.  The
    /// reader gets the path of each lane.
    pub fn first_sound(&self, id: &str) {
        self.session.replace(Some(id.to_string()));
        let now = lg_now();
        self.first_sound_ms.set(Some(now));
        self.growth.set_first_sound(now);
        self.growth.set_paths(lane_paths(id));
    }

    /// A write of the capture: the capture file holds `frames` frames.
    pub fn grow(&self, frames: usize) {
        self.live.set(frames as u64);
    }

    /// The live edge: the frames of the capture file.
    pub fn live(&self) -> u64 {
        self.live.get()
    }

    /// The session of the capture, from its first sound.
    pub fn session(&self) -> Option<String> {
        self.session.borrow().clone()
    }

    /// A `stored` of the capture's job: the stems hold `frames` frames.
    pub fn stored(&self, frames: usize) {
        if self.failed.get() {
            return;
        }
        self.params.set_ready(frames as u64);
        let now = lg_now();
        self.last_stored_ms.set(Some(now));
        // `e2e capture-play` reads it.
        let after = self.first_sound_ms.get().map(|at| now - at);
        log::info!("{}", super::stored_line(frames, after));
        self.growth.wake();
    }

    /// `done` of the capture's job, with its last `stored` as
    /// `(frames, len)`.  The song stops growing at the final frames.  A
    /// short last `stored` is a failure.  Gives whether the stems are kept.
    pub fn done(&self, last: Option<(usize, usize)>) -> bool {
        match last {
            Some((frames, len)) if frames == len && !self.failed.get() => {
                self.params.set_ready(frames as u64);
                self.params.set_growing(false);
                self.ended.set(true);
                self.growth.wake();
                true
            }
            _ => {
                self.fail();
                false
            }
        }
    }

    /// A failure of the stems: the player pauses and reads no more, and the
    /// user hears the capture again.
    pub fn fail(&self) {
        self.failed.set(true);
        self.params.playing.store(false, Relaxed);
        self.params.set_ready(0);
        lg_set_gain(&self.gain.borrow(), 1.0);
    }

    /// `unstored` of the job, with its reason: a failure.
    pub fn unstored(&self, reason: &str) {
        self.unstored.replace(Some(reason.to_string()));
        self.fail();
    }

    /// The status of the end after `unstored`, as M2's open says it.
    pub fn unstored_note(&self) -> Option<String> {
        self.unstored
            .borrow()
            .as_deref()
            .map(|why| super::unstored_text(why, false))
    }

    pub fn failed(&self) -> bool {
        self.failed.get()
    }

    /// Whether `done` came, with the stems kept.
    pub fn ended(&self) -> bool {
        self.ended.get()
    }

    /// The monitor's gain, or `None` with no gain node, for a test.
    #[cfg(test)]
    pub fn gain_value(&self) -> Option<f64> {
        Some(lg_gain_value(&self.gain.borrow())).filter(|v| !v.is_nan())
    }

    /// The capture stopped, with a session.
    pub fn stop(&self) {
        self.stopped.set(true);
    }

    pub fn stopped(&self) -> bool {
        self.stopped.get()
    }

    /// The stop's decode ended: `meta` has its `decoded` line, or the
    /// decode failed and the open decodes again.
    pub fn set_decoded(&self) {
        self.decoded.set(true);
    }

    /// The stems moved into place, and their overviews are made.
    pub fn set_kept(&self) {
        self.kept.set(true);
    }

    /// Whether the kept song opens now: the stop's decode ended, and the
    /// stems moved or failed.  It gives true once.
    pub fn end_due(&self) -> bool {
        let due = self.stopped.get()
            && self.decoded.get()
            && (self.kept.get() || self.failed.get())
            && !self.ending.get();
        if due {
            self.ending.set(true);
        }
        due
    }

    /// The time of the first sound, `performance.now()` in ms.
    pub fn first_sound_ms(&self) -> Option<f64> {
        self.first_sound_ms.get()
    }

    /// The seconds since the last `stored`, or `None` before the first.
    pub fn secs_since_stored(&self) -> Option<f64> {
        self.last_stored_ms.get().map(|at| (lg_now() - at) / 1000.0)
    }

    /// The time of the last `stored`, `performance.now()` in ms.
    pub fn last_stored_ms(&self) -> Option<f64> {
        self.last_stored_ms.get()
    }
}

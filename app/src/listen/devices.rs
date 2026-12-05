//! The browser glue of the input route (M4 of
//! `docs/plans/active/listen-along.md`): the audio devices, the open of an
//! input device, its settings, the platform's strings and the feature
//! checks.  Web only.
//!
//! The device list needs the permission of `getUserMedia` first: before
//! it, the labels are empty.  So [`list`] asks for a stream, reads the
//! list, then stops the tracks of that stream.  Each stream asks for the
//! sound as it is: no echo cancellation, gain control or noise
//! suppression, and two channels.

use super::{Device, INPUT_KEY, OUTPUT_KEY, Platform};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
// The constraints of each stream of the input route.
function audio() {
  return { echoCancellation: false, autoGainControl: false, noiseSuppression: false, channelCount: 2 };
}
export function ld_has_user_media() {
  return !!(navigator.mediaDevices && navigator.mediaDevices.getUserMedia);
}
export function ld_has_sink_id() {
  return typeof AudioContext !== "undefined" && "setSinkId" in AudioContext.prototype;
}
// The permission, then the audio devices as [kind, deviceId, label,
// groupId].  The tracks of the permission's stream stop in each case.
export async function ld_list() {
  const stream = await navigator.mediaDevices.getUserMedia({ audio: audio() });
  try {
    const all = await navigator.mediaDevices.enumerateDevices();
    return all
      .filter((d) => d.kind === "audioinput" || d.kind === "audiooutput")
      .map((d) => [d.kind, d.deviceId, d.label, d.groupId]);
  } finally {
    for (const t of stream.getTracks()) t.stop();
  }
}
export async function ld_open(id) {
  return navigator.mediaDevices.getUserMedia({ audio: { ...audio(), deviceId: { exact: id } } });
}
// The settings of the stream's audio track: [channelCount or null, voice
// processing on].
export function ld_settings(stream) {
  const track = stream.getAudioTracks()[0];
  const s = track && track.getSettings ? track.getSettings() : {};
  const channels = typeof s.channelCount === "number" ? s.channelCount : null;
  const voice = s.echoCancellation === true || s.autoGainControl === true || s.noiseSuppression === true;
  return [channels, voice];
}
// [navigator.userAgentData.platform or null, navigator.platform or null].
export function ld_platform() {
  const ua = navigator.userAgentData;
  return [
    ua && typeof ua.platform === "string" ? ua.platform : null,
    typeof navigator.platform === "string" ? navigator.platform : null,
  ];
}
"#)]
extern "C" {
    fn ld_has_user_media() -> bool;
    fn ld_has_sink_id() -> bool;
    #[wasm_bindgen(catch)]
    async fn ld_list() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn ld_open(id: &str) -> Result<JsValue, JsValue>;
    fn ld_settings(stream: &JsValue) -> js_sys::Array;
    fn ld_platform() -> js_sys::Array;
}

/// Whether this browser has the input route (`getUserMedia`).
pub fn has_user_media() -> bool {
    ld_has_user_media()
}

/// Whether this browser can choose the output of an audio context
/// (`AudioContext.setSinkId`).
pub fn has_sink_id() -> bool {
    ld_has_sink_id()
}

/// The audio devices of the browser, in its order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Devices {
    pub inputs: Vec<Device>,
    pub outputs: Vec<Device>,
}

/// Asks for the permission, then lists the audio devices.  An error, with
/// the browser's text, when the user or the browser refuses.
pub async fn list() -> Result<Devices, String> {
    let all = ld_list().await.map_err(|e| {
        let text = super::web::js_text(&e);
        log::warn!("listen: the device list failed: {text}");
        text
    })?;
    let mut devices = Devices::default();
    for entry in js_sys::Array::from(&all).iter() {
        let entry = js_sys::Array::from(&entry);
        let text = |i: u32| entry.get(i).as_string().unwrap_or_default();
        let device = Device {
            id: text(1),
            label: text(2),
            group: text(3),
        };
        match text(0).as_str() {
            "audioinput" => devices.inputs.push(device),
            _ => devices.outputs.push(device),
        }
    }
    Ok(devices)
}

/// Opens the input device `id`, and no other, with the constraints of
/// the module doc.  An error, with the browser's text, when it fails.
pub async fn open(id: &str) -> Result<JsValue, String> {
    ld_open(id).await.map_err(|e| {
        let text = super::web::js_text(&e);
        log::warn!("listen: the input {id} did not open: {text}");
        text
    })
}

/// What the audio track of an input stream gives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// The `channelCount`, if stated.
    pub channels: Option<u32>,
    /// The browser changes the sound.
    pub voice_processing: bool,
}

/// The settings of the audio track of `stream` (`getSettings`).
pub fn settings(stream: &JsValue) -> Settings {
    let found = ld_settings(stream);
    Settings {
        channels: found.get(0).as_f64().map(|n| n as u32),
        voice_processing: found.get(1).as_bool() == Some(true),
    }
}

/// The platform, for the text of the setup steps only.
pub fn platform() -> Platform {
    let found = ld_platform();
    super::platform(
        found.get(0).as_string().as_deref(),
        found.get(1).as_string().as_deref(),
    )
}

/// The `deviceId` of the input chosen last, from `localStorage`.
pub fn remembered_input() -> Option<String> {
    super::web::kept(INPUT_KEY)
}

/// The `deviceId` of the output chosen last, from `localStorage`.
pub fn remembered_output() -> Option<String> {
    super::web::kept(OUTPUT_KEY)
}

/// Keeps the input and the output of a start in `localStorage`.  `None`
/// for the output is the choice "Default", which removes the key.
pub fn remember(input: &str, output: Option<&str>) {
    super::web::keep(INPUT_KEY, Some(input.to_string()));
    super::web::keep(OUTPUT_KEY, output.map(str::to_string));
}

//! Browser tests of the device glue of the input route (Step 3 of
//! `plans/active/listen-along-m4.md`).  A spy replaces `enumerateDevices`
//! and `getUserMedia` of `navigator.mediaDevices`.  Its `getUserMedia`
//! records the constraints, and gives the stream of a
//! `MediaStreamAudioDestinationNode`.

use super::*;
use crate::listen::devices::{self, Devices};
use crate::listen::{Device, sink_id};

#[wasm_bindgen(inline_js = r#"
// Replaces the two methods of `navigator.mediaDevices`.  `devices` is a
// JSON list of [kind, deviceId, label, groupId].  With `refuse`, each
// `getUserMedia` rejects as a refused permission.
export function dv_spy(devices, refuse) {
  const md = navigator.mediaDevices;
  const spy = { asked: [], streams: [], contexts: [] };
  window.__dv = spy;
  md.enumerateDevices = async () =>
    JSON.parse(devices).map(([kind, deviceId, label, groupId]) => ({ kind, deviceId, label, groupId }));
  md.getUserMedia = async (constraints) => {
    spy.asked.push(JSON.parse(JSON.stringify(constraints)));
    if (refuse) throw new DOMException("the test refuses", "NotAllowedError");
    const ctx = new AudioContext();
    spy.contexts.push(ctx);
    const stream = ctx.createMediaStreamDestination().stream;
    spy.streams.push(stream);
    return stream;
  };
}
// The spy of `dv_spy`, whose open of a device gives `stream`, or a new
// silent stream when `stream` is null.  The audio track of an opened stream
// adds the JSON `settings` to its `getSettings()`.  The permission's
// stream of the list is a new silent stream.
export function dv_spy_open(devices, stream, settings) {
  dv_spy(devices, false);
  const md = navigator.mediaDevices;
  const spy = window.__dv;
  const silent = md.getUserMedia;
  md.getUserMedia = async (constraints) => {
    if (!(constraints.audio && constraints.audio.deviceId)) return silent(constraints);
    const opened = stream || (await silent(constraints));
    if (stream) spy.asked.push(JSON.parse(JSON.stringify(constraints)));
    const track = opened.getAudioTracks()[0];
    const real = track.getSettings.bind(track);
    track.getSettings = () => ({ ...real(), ...JSON.parse(settings) });
    return opened;
  };
}
// Puts the real methods back, and closes the spy's contexts.
export async function dv_unspy() {
  const md = navigator.mediaDevices;
  delete md.enumerateDevices;
  delete md.getUserMedia;
  const spy = window.__dv;
  delete window.__dv;
  if (!spy) return;
  for (const s of spy.streams) for (const t of s.getTracks()) t.stop();
  for (const ctx of spy.contexts) await ctx.close().catch(() => {});
}
// The constraints of each `getUserMedia`, as JSON.
export function dv_asked() { return JSON.stringify(window.__dv ? window.__dv.asked : null); }
// Whether each track of the `i`th stream has ended.
export function dv_tracks_ended(i) {
  const s = window.__dv && window.__dv.streams[i];
  return !!s && s.getTracks().every((t) => t.readyState === "ended");
}
// Whether the methods of `navigator.mediaDevices` are the browser's.
export function dv_spied() {
  const md = navigator.mediaDevices;
  return Object.prototype.hasOwnProperty.call(md, "getUserMedia")
    || Object.prototype.hasOwnProperty.call(md, "enumerateDevices");
}
"#)]
extern "C" {
    pub(super) fn dv_spy(devices: &str, refuse: bool);
    pub(super) fn dv_spy_open(devices: &str, stream: &JsValue, settings: &str);
    pub(super) async fn dv_unspy();
    fn dv_asked() -> String;
    fn dv_tracks_ended(i: u32) -> bool;
    fn dv_spied() -> bool;
}

/// A list as Chrome gives it on a Mac with BlackHole: each device has a
/// "default" entry, and the camera is not audio.
const LIST: &str = r#"[
  ["audioinput", "default", "Default - BlackHole 2ch (Virtual)", "g-bh"],
  ["audioinput", "bh", "BlackHole 2ch (Virtual)", "g-bh"],
  ["audioinput", "mic", "MacBook Pro Microphone", "g-mac"],
  ["videoinput", "cam", "FaceTime HD Camera", "g-cam"],
  ["audiooutput", "default", "Default - MacBook Pro Speakers", "g-mac"],
  ["audiooutput", "spk", "MacBook Pro Speakers", "g-mac"],
  ["audiooutput", "bh-out", "BlackHole 2ch (Virtual)", "g-bh"]
]"#;

/// The constraints of each stream of the input route, as JSON.
const AUDIO: &str =
    r#""echoCancellation":false,"autoGainControl":false,"noiseSuppression":false,"channelCount":2"#;

fn device(id: &str, label: &str, group: &str) -> Device {
    Device {
        id: id.into(),
        label: label.into(),
        group: group.into(),
    }
}

/// Spies on `navigator.mediaDevices` with `LIST`, and lists the devices.
async fn listed(refuse: bool) -> (Result<Devices, String>, String, bool) {
    dv_unspy().await;
    dv_spy(LIST, refuse);
    let listed = devices::list().await;
    let (asked, ended) = (dv_asked(), dv_tracks_ended(0));
    dv_unspy().await;
    (listed, asked, ended)
}

/// The list reaches Rust with each label and `groupId`, after the
/// permission's stream, whose tracks then stop.
#[wasm_bindgen_test]
async fn the_device_list_reaches_rust_with_labels_and_groups() {
    let (listed, asked, ended) = listed(false).await;
    assert!(!dv_spied(), "the spy ends with the test");
    assert_eq!(asked, format!(r#"[{{"audio":{{{AUDIO}}}}}]"#));
    assert!(ended, "the tracks of the permission's stream stop");
    let listed = listed.unwrap_or_default();
    assert_eq!(
        listed.inputs,
        [
            device("default", "Default - BlackHole 2ch (Virtual)", "g-bh"),
            device("bh", "BlackHole 2ch (Virtual)", "g-bh"),
            device("mic", "MacBook Pro Microphone", "g-mac"),
        ]
    );
    assert_eq!(
        listed.outputs,
        [
            device("default", "Default - MacBook Pro Speakers", "g-mac"),
            device("spk", "MacBook Pro Speakers", "g-mac"),
            device("bh-out", "BlackHole 2ch (Virtual)", "g-bh"),
        ]
    );
}

/// A refused permission gives the browser's error, and no list.
#[wasm_bindgen_test]
async fn a_refused_permission_gives_its_error() {
    let (listed, _, _) = listed(true).await;
    let error = listed.err().unwrap_or_default();
    assert!(error.contains("NotAllowedError"), "the error: {error:?}");
}

/// The open asks for the chosen device and no other, with the
/// constraints of the input route.
#[wasm_bindgen_test]
async fn the_open_asks_for_the_exact_device_and_the_constraints() {
    dv_unspy().await;
    dv_spy(LIST, false);
    let opened = devices::open("bh").await;
    let asked = dv_asked();
    dv_unspy().await;
    assert!(opened.is_ok(), "{:?}", opened.err());
    assert_eq!(
        asked,
        format!(r#"[{{"audio":{{{AUDIO},"deviceId":{{"exact":"bh"}}}}}}]"#)
    );
}

/// The choice "Default" gives the concrete `deviceId` of the default
/// entry's `groupId`, never "default".
#[wasm_bindgen_test]
async fn the_default_output_resolves_to_its_device() {
    let (listed, _, _) = listed(false).await;
    let outputs = listed.unwrap_or_default().outputs;
    assert_eq!(sink_id(None, &outputs), "spk");
    assert_eq!(sink_id(Some("bh-out"), &outputs), "bh-out");
}

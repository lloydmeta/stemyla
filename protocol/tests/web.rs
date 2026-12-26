//! Every message survives the trip it makes: encoded, structured-cloned with
//! its transfer list as `postMessage` does, and decoded on the other side
//! (`cargo run -p xtask -- web-test`).

#![cfg(target_arch = "wasm32")]
#![expect(
    clippy::disallowed_methods,
    reason = "MEM-1: test code, which does not ship"
)]

use js_sys::{Array, Float32Array, Object, Reflect, Uint8Array};
use stem_protocol::decode::{
    ClassicRequest, DecodeReply, DecodeRequest, LaneEncoding, LaneRef, OverviewLane,
    OverviewsRequest, Source, StemRequest, WorkerRequest,
};
use stem_protocol::write::{Body, Outcome, WriteReply, WriteRequest};
use stem_protocol::{
    Encode, Encoded, Malformed, Mix, ModelSource, Peaks, Reply, Request, SegmentStem, Settings,
    ToWorker,
};
use wasm_bindgen::prelude::*;
use wasm_bindgen_test::*;

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen(inline_js = r#"
export function post(msg, transfer) { return structuredClone(msg, { transfer }); }
export function blob(bytes) { return new Blob([bytes]); }
export function from_json(text) { return JSON.parse(text); }
// A `stored` reply of `stems` with the given `peaks` field, or with none
// if `peaks` is `undefined`: JSON has no `Float32Array`.
export function stored_with_peaks(stems, peaks) {
  const msg = { type: "stored", frames: 512, len: 600, stems };
  if (peaks !== undefined) { msg.peaks = peaks; }
  return msg;
}
// A `segment` reply of `stems`, each with 2 frames, with the given `peaks`
// field, or with none if `peaks` is `undefined`.
export function segment_with_peaks(stems, peaks) {
  const side = () => new Float32Array([0.25, -0.25]);
  const msg = { type: "segment", start: 0, len: 600, stems: stems.map((name) => [name, side(), side()]) };
  if (peaks !== undefined) { msg.peaks = peaks; }
  return msg;
}
export function f32s(values) { return new Float32Array(values); }
export function own_property(o, name) { return Object.hasOwn(o, name); }
// A storage-path separation, as `xtask e2e stored-stems` writes it: its
// `opts` and `session`, with short channels.
export function hand_written_separate() {
  const opts = { mm: "s64", attn: "split", chunk: 16384, overlap: 2, step_limit: 600 };
  return { type: "separate", left: new Float32Array([0.5]), right: new Float32Array([0.25]),
    session: "sessions/1792640000000", ...opts };
}
// A separation of a stored mix, as `xtask e2e stored-stems` writes it.
export function hand_written_stored_separate() {
  const opts = { mm: "s64", attn: "split", chunk: 16384, overlap: 2, step_limit: 600 };
  return { type: "separate", mix: "sessions/1792640000000/mix.f32", frames: 132300,
    session: "sessions/1792640000000", ...opts };
}
// A stored-mix request whose `frames` is the given value, or missing if
// `undefined`: JSON has no NaN.
export function stored_separate_with_frames(frames) {
  const msg = { type: "separate", mix: "sessions/1/mix.f32" };
  if (frames !== undefined) { msg.frames = frames; }
  return msg;
}
// A stored FLAC encode, as `xtask e2e flac` writes it.
export function hand_written_stored_flac() {
  return { type: "flac", name: "tone.flac", wav: "saves/e2e-1.wav", frames: 13230000,
    out: "saves/e2e-1.flac", rate: 44100 };
}
"#)]
extern "C" {
    /// What the receiving side of `postMessage` gets.
    fn post(msg: &Object, transfer: &Array) -> JsValue;
    fn blob(bytes: &[u8]) -> web_sys::Blob;
    fn from_json(text: &str) -> JsValue;
    fn stored_with_peaks(stems: &Array, peaks: &JsValue) -> JsValue;
    fn segment_with_peaks(stems: &Array, peaks: &JsValue) -> JsValue;
    fn f32s(values: &Array) -> Float32Array;
    fn own_property(o: &JsValue, name: &str) -> bool;
    fn hand_written_separate() -> JsValue;
    fn hand_written_stored_separate() -> JsValue;
    fn stored_separate_with_frames(frames: JsValue) -> JsValue;
    fn hand_written_stored_flac() -> JsValue;
}

fn samples(v: &[f32]) -> Float32Array {
    Float32Array::from(v)
}

fn settings() -> Settings {
    Settings {
        chunk: Some(16384),
        overlap: Some(2),
        step_limit: Some(600.0),
        mm: Some("s64".into()),
        model_url: Some("/weights/m.safetensors".into()),
        weights: Some("f16".into()),
        profile: true,
        debug: true,
        ..Settings::default()
    }
}

fn request_trip(r: &Request, s: &Settings) -> ToWorker {
    let (msg, transfer) = r.to_js(s);
    ToWorker::from_js(&post(&msg, &transfer)).expect("decodes")
}

fn reply_trip(r: &Reply) -> Reply {
    let (msg, transfer) = r.to_js();
    Reply::from_js(&post(&msg, &transfer)).expect("decodes")
}

#[wasm_bindgen_test]
fn requests_and_their_settings_arrive_intact() {
    let s = settings();
    for r in [
        Request::Init,
        Request::Download,
        Request::ForgetModel,
        Request::Bench,
        Request::Selftest {
            base: Some("/selftest/".into()),
        },
    ] {
        let got = request_trip(&r, &s);
        assert_eq!(got.request.kind(), r.kind());
        assert_eq!(got.settings, s, "{}", r.kind());
    }
    let got = request_trip(&Request::Selftest { base: None }, &Settings::default());
    assert!(matches!(got.request, Request::Selftest { base: None }));
    assert_eq!(got.settings, Settings::default());
}

#[wasm_bindgen_test]
fn a_model_arrives_as_the_file_or_the_bytes_it_was_sent_as() {
    let s = Settings::default();
    let file = request_trip(&Request::Model(Some(ModelSource::File(blob(&[1, 2])))), &s);
    match file.request {
        Request::Model(Some(ModelSource::File(b))) => assert_eq!(b.size(), 2.0),
        other => panic!("{other:?}"),
    }
    let bytes = Uint8Array::from(&[7u8, 8, 9][..]);
    let got = request_trip(&Request::Model(Some(ModelSource::Bytes(bytes))), &s);
    match got.request {
        Request::Model(Some(ModelSource::Bytes(b))) => assert_eq!(b.to_vec(), [7, 8, 9]),
        other => panic!("{other:?}"),
    }
    let none = request_trip(&Request::Model(None), &s);
    assert!(matches!(none.request, Request::Model(None)));
}

#[wasm_bindgen_test]
fn a_mix_is_transferred_not_copied() {
    let (left, right) = (samples(&[0.5, -0.5]), samples(&[0.25, 0.75]));
    let r = Request::Separate {
        mix: Mix::Arrays {
            left: left.clone(),
            right: right.clone(),
        },
        session: None,
    };
    let got = request_trip(&r, &Settings::default());
    match got.request {
        Request::Separate {
            mix: Mix::Arrays { left: l, right: r },
            session,
        } => {
            assert_eq!(l.to_vec(), [0.5, -0.5]);
            assert_eq!(r.to_vec(), [0.25, 0.75]);
            assert_eq!(session, None, "the memory path");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(left.length(), 0, "the sender's buffer was transferred");
    assert_eq!(right.length(), 0);
}

#[wasm_bindgen_test]
fn a_separation_into_storage_names_its_session() {
    let (left, right) = (samples(&[0.5, -0.5]), samples(&[0.25, 0.75]));
    let r = Request::Separate {
        mix: Mix::Arrays {
            left: left.clone(),
            right: right.clone(),
        },
        session: Some("sessions/1792640000000".into()),
    };
    let (msg, transfer) = r.to_js(&Settings::default());
    assert_eq!(transfer.length(), 2, "MEM-2: both channels are transferred");
    match ToWorker::from_js(&post(&msg, &transfer))
        .expect("decodes")
        .request
    {
        Request::Separate {
            mix: Mix::Arrays { left: l, right: r },
            session,
        } => {
            assert_eq!(session.as_deref(), Some("sessions/1792640000000"));
            assert_eq!(
                (l.to_vec(), r.to_vec()),
                (vec![0.5, -0.5], vec![0.25, 0.75])
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(left.length() + right.length(), 0, "transferred");
}

#[wasm_bindgen_test]
fn a_stored_mix_arrives_with_its_path_and_frames() {
    for session in [Some("sessions/1792640000000".to_string()), None] {
        let r = Request::Separate {
            mix: Mix::Stored {
                path: "sessions/1792640000000/mix.f32".into(),
                frames: 10_584_000,
            },
            session: session.clone(),
        };
        let (msg, transfer) = r.to_js(&settings());
        assert_eq!(transfer.length(), 0, "no samples cross");
        let got = ToWorker::from_js(&post(&msg, &transfer)).expect("decodes");
        match got.request {
            Request::Separate {
                mix: Mix::Stored { path, frames },
                session: s,
            } => {
                assert_eq!(path, "sessions/1792640000000/mix.f32");
                assert_eq!(frames, 10_584_000);
                assert_eq!(s, session);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(got.settings, settings());
    }
}

/// TD-16: a separation that does not name exactly one mix, or a stored
/// mix without whole frames, is refused, not read as a default.
#[wasm_bindgen_test]
fn a_separation_must_name_one_mix_with_whole_frames() {
    let err = |msg: &JsValue| ToWorker::from_js(msg).expect_err("refused");
    let neither = err(&from_json(
        r#"{"type": "separate", "session": "sessions/1"}"#,
    ));
    assert_eq!(neither.kind, "separate");
    assert_eq!(neither.text, "left must be a Float32Array");
    let both = hand_written_separate();
    let _ = Reflect::set(&both, &"mix".into(), &"sessions/1/mix.f32".into());
    let _ = Reflect::set(&both, &"frames".into(), &1.0.into());
    assert_eq!(
        err(&both).text,
        "a separation names a stored mix or two arrays, not both"
    );
    for channel in ["left", "right"] {
        let one_array =
            from_json(r#"{"type": "separate", "mix": "sessions/1/mix.f32", "frames": 4}"#);
        let _ = Reflect::set(&one_array, &channel.into(), &samples(&[0.5]));
        assert_eq!(
            err(&one_array).text,
            "a separation names a stored mix or two arrays, not both",
            "a stored mix with {channel} only"
        );
    }
    let not_text = from_json(r#"{"type": "separate", "mix": 5, "frames": 4}"#);
    assert_eq!(err(&not_text).text, "mix must be a path");
    for frames in [
        JsValue::UNDEFINED,
        JsValue::from_f64(f64::NAN),
        JsValue::from_f64(-1.0),
        JsValue::from_f64(1.5),
        JsValue::from_f64(f64::INFINITY),
        JsValue::from_str("4"),
        // Over a wasm32 usize, which `as usize` would saturate.
        JsValue::from_f64(2f64.powi(33)),
        JsValue::from_f64(usize::MAX as f64 + 1.0),
    ] {
        let e = err(&stored_separate_with_frames(frames.clone()));
        assert_eq!(e.kind, "separate", "{frames:?}");
        assert_eq!(
            e.text,
            format!(
                "frames must be a whole number of frames, at most {}",
                usize::MAX
            ),
            "{frames:?}"
        );
    }
    let most = ToWorker::from_js(&stored_separate_with_frames(JsValue::from_f64(
        usize::MAX as f64,
    )));
    assert!(
        matches!(
            most.map(|w| w.request),
            Ok(Request::Separate {
                mix: Mix::Stored {
                    frames: usize::MAX,
                    ..
                },
                ..
            })
        ),
        "usize::MAX frames is the most"
    );
    let zero = ToWorker::from_js(&stored_separate_with_frames(JsValue::from_f64(0.0)));
    assert!(
        matches!(
            zero.map(|w| w.request),
            Ok(Request::Separate {
                mix: Mix::Stored { frames: 0, .. },
                session: None
            })
        ),
        "0 frames is a whole number"
    );
}

#[wasm_bindgen_test]
fn stored_and_unstored_replies_arrive_intact() {
    let r = Reply::Stored {
        frames: 44_100,
        len: 88_200,
        stems: vec!["bass".into(), "drums".into()],
        peaks: no_field(),
    };
    let (_, transfer) = r.to_js();
    assert_eq!(transfer.length(), 0, "no samples cross");
    match reply_trip(&r) {
        Reply::Stored {
            frames,
            len,
            stems,
            peaks,
        } => {
            assert_eq!((frames, len), (44_100, 88_200));
            assert_eq!(stems, ["bass", "drums"]);
            assert_eq!(peaks, no_field(), "no peaks field");
        }
        other => panic!("{other:?}"),
    }
    match reply_trip(&Reply::Unstored {
        text: "QuotaExceededError: the disk is full".into(),
    }) {
        Reply::Unstored { text } => assert_eq!(text, "QuotaExceededError: the disk is full"),
        other => panic!("{other:?}"),
    }
}

/// The unusable peaks that the decoder gives for a reply with no `peaks`
/// field.
fn no_field() -> Peaks {
    Peaks::Unusable(Peaks::NO_FIELD.into())
}

/// The bits of each pair, so -0.0 and a NaN compare as they are.  It
/// panics on unusable peaks.
fn peak_bits(peaks: &Peaks) -> Vec<Vec<(u32, u32)>> {
    let Peaks::Columns(columns) = peaks else {
        panic!("the columns: {peaks:?}");
    };
    columns
        .iter()
        .map(|stem| {
            stem.iter()
                .map(|(low, high)| (low.to_bits(), high.to_bits()))
                .collect()
        })
        .collect()
}

fn names(stems: &[&str]) -> Array {
    stems.iter().map(|name| JsValue::from_str(name)).collect()
}

/// A JS array of numbers.
fn numbers(values: &[f32]) -> Array {
    values.iter().map(|&v| JsValue::from(v)).collect()
}

/// The `peaks` field of a message as its `Float32Array`s.
fn peaks_on_the_wire(msg: &JsValue) -> Vec<Float32Array> {
    let field = Reflect::get(msg, &"peaks".into()).expect("a field");
    let list: Array = field.dyn_into().unwrap_or_default();
    list.iter()
        .map(|entry| entry.dyn_into::<Float32Array>().expect("a Float32Array"))
        .collect()
}

/// Test 1 of M3 of graphs-while-live: the peaks cross in their order, one
/// `Float32Array` of `low, high, ...` for each stem, and each buffer is
/// transferred (MEM-2).
#[wasm_bindgen_test]
fn a_stored_reply_keeps_its_peaks_and_transfers_them() {
    let sent = vec![
        vec![(-0.125_f32, 0.25_f32), (-0.5, 0.75)],
        vec![(-1.0, 0.0), (-0.0, 0.0625)],
        vec![(0.375, 0.4375), (-0.875, -0.8125)],
    ];
    let r = Reply::Stored {
        frames: 512,
        len: 1_000,
        stems: vec!["bass".into(), "drums".into(), "other".into()],
        peaks: Peaks::Columns(sent.clone()),
    };
    let (msg, transfer) = r.to_js();
    let arrays = peaks_on_the_wire(&msg);
    assert_eq!(arrays.len(), 3, "one array for each stem");
    assert_eq!(
        arrays[0].to_vec(),
        [-0.125, 0.25, -0.5, 0.75],
        "low, high, low, high of stem 0"
    );
    assert_eq!(arrays[2].to_vec(), [0.375, 0.4375, -0.875, -0.8125]);
    assert_eq!(transfer.length(), 3, "the buffer of each array");
    for (i, array) in arrays.iter().enumerate() {
        assert!(
            Object::is(&transfer.get(i as u32), &array.buffer()),
            "buffer {i} is that of array {i}"
        );
    }
    match Reply::from_js(&post(&msg, &transfer)).expect("decodes") {
        Reply::Stored {
            frames,
            len,
            stems,
            peaks,
        } => {
            assert_eq!((frames, len), (512, 1_000));
            assert_eq!(stems, ["bass", "drums", "other"]);
            assert_eq!(peak_bits(&peaks), peak_bits(&Peaks::Columns(sent.clone())));
        }
        other => panic!("{other:?}"),
    }
    let left: Vec<u32> = arrays.iter().map(Float32Array::length).collect();
    assert_eq!(left, [0, 0, 0], "each array is detached");
}

/// Test 2: a `stored` with no `peaks` field, as a reply of an older worker
/// (TD-16), decodes with unusable peaks, and the cause "no peaks field".
/// A reply of unusable peaks writes no field, and its cause does not
/// cross.  A `stored` with no new column keeps its empty lists.
#[wasm_bindgen_test]
fn a_stored_reply_with_no_peaks_has_no_peaks_field() {
    let peaks_of = |msg: &JsValue| match Reply::from_js(msg) {
        Ok(Reply::Stored { peaks, .. }) => Ok(peaks),
        Ok(other) => panic!("{other:?}"),
        Err(e) => Err(e.text),
    };
    let one = stored_with_peaks(
        &names(&["bass"]),
        &Array::of1(&f32s(&numbers(&[-0.5, 0.25]))).into(),
    );
    assert_eq!(
        peaks_of(&one),
        Ok(Peaks::Columns(vec![vec![(-0.5, 0.25)]])),
        "a hand-written stored with peaks"
    );
    let none = stored_with_peaks(&names(&["bass"]), &JsValue::UNDEFINED);
    assert!(!own_property(&none, "peaks"));
    assert_eq!(peaks_of(&none), Ok(no_field()), "a hand-written stored");

    let r = Reply::Stored {
        frames: 100,
        len: 1_000,
        stems: vec!["bass".into(), "drums".into()],
        peaks: Peaks::Unusable("a cause of the page".into()),
    };
    let (msg, transfer) = r.to_js();
    assert!(!own_property(&msg, "peaks"), "no peaks field");
    assert_eq!(transfer.length(), 0, "nothing to transfer");
    assert_eq!(
        peaks_of(&post(&msg, &transfer)),
        Ok(no_field()),
        "the cause does not cross"
    );

    let r = Reply::Stored {
        frames: 100,
        len: 1_000,
        stems: vec!["bass".into(), "drums".into()],
        peaks: Peaks::Columns(vec![Vec::new(), Vec::new()]),
    };
    let (msg, transfer) = r.to_js();
    let lengths: Vec<u32> = peaks_on_the_wire(&msg)
        .iter()
        .map(Float32Array::length)
        .collect();
    assert_eq!(lengths, [0, 0], "two arrays of length 0");
    assert_eq!(
        peaks_of(&post(&msg, &transfer)),
        Ok(Peaks::Columns(vec![Vec::new(), Vec::new()])),
        "two empty lists"
    );
}

/// Test 1 of `plans/completed/graphs-while-live-peaks-fallback.md`: a `stored`
/// with each wrong `peaks` field decodes.  Its peaks are unusable, with the
/// cause of the fault.  Its frames, its length and its stem names are those
/// of the message.
#[wasm_bindgen_test]
fn a_stored_reply_with_wrong_peaks_keeps_its_frames() {
    for (stems, peaks, why, cause) in wrong_peaks() {
        let got = Reply::from_js(&stored_with_peaks(&names(stems), &peaks));
        match got {
            Ok(Reply::Stored {
                frames,
                len,
                stems: got_stems,
                peaks,
            }) => {
                assert_eq!((frames, len), (512, 600), "{why}");
                assert_eq!(got_stems, stems, "{why}");
                assert_eq!(peaks, Peaks::Unusable(cause.into()), "{why}");
            }
            other => panic!("{why}: {other:?}"),
        }
    }
}

/// Each wrong `peaks` field of a reply with the stems named, why it is
/// wrong, and the cause that the decoder gives.  The 5 faults: a field
/// that is not an array, a count that differs from the stems, an entry
/// that is not a `Float32Array`, an odd length, and arrays of different
/// lengths.
fn wrong_peaks() -> [(&'static [&'static str], JsValue, &'static str, &'static str); 9] {
    let pair = || JsValue::from(f32s(&numbers(&[-0.5, 0.25])));
    let list = |entries: &[JsValue]| -> JsValue { entries.iter().collect::<Array>().into() };
    [
        (&["bass"], JsValue::NULL, "null", "peaks is not an array"),
        (
            &["bass"],
            JsValue::from(3),
            "a number",
            "peaks is not an array",
        ),
        (
            &["bass", "drums"],
            list(&[pair()]),
            "fewer arrays than stems",
            "peaks has 1 arrays for 2 stems",
        ),
        (
            &["bass"],
            list(&[pair(), pair()]),
            "more arrays than stems",
            "peaks has 2 arrays for 1 stems",
        ),
        (
            &["bass"],
            list(&[]),
            "an empty array with 1 stem",
            "peaks has 0 arrays for 1 stems",
        ),
        (
            &["bass"],
            list(&[numbers(&[-0.5, 0.25]).into()]),
            "an entry that is a plain array",
            "an entry of peaks is not a Float32Array",
        ),
        (
            &["bass"],
            list(&[f32s(&numbers(&[-0.5, 0.25, 0.5])).into()]),
            "an odd length",
            "an array of peaks has the odd length 3",
        ),
        (
            &["bass", "drums"],
            list(&[pair(), f32s(&numbers(&[-0.5, 0.25, -0.5, 0.25])).into()]),
            "arrays of different lengths",
            "the arrays of peaks differ in length",
        ),
        (
            &["bass", "drums"],
            list(&[f32s(&numbers(&[])).into(), pair()]),
            "an empty array and a pair",
            "the arrays of peaks differ in length",
        ),
    ]
}

/// `msg` with the field `name` set to `value`.
fn with_field(msg: JsValue, name: &str, value: &JsValue) -> JsValue {
    Reflect::set(&msg, &name.into(), value).expect("set");
    msg
}

/// `msg` with no field `name`.
fn without_field(msg: JsValue, name: &str) -> JsValue {
    Reflect::delete_property(msg.unchecked_ref::<Object>(), &name.into()).expect("delete");
    msg
}

/// Test 3: unusable peaks do not hide another fault of the message.  A
/// `stored` and a `segment` with a wrong `peaks` and one other fault are
/// refused, with the text of the other fault.  The control: with only the
/// wrong `peaks`, each decodes.
#[wasm_bindgen_test]
fn each_other_fault_is_refused_beside_wrong_peaks() {
    let bass = || names(&["bass"]);
    let stored = || stored_with_peaks(&bass(), &JsValue::NULL);
    let segment = || segment_with_peaks(&bass(), &JsValue::NULL);
    assert!(Reply::from_js(&stored()).is_ok(), "the control of stored");
    assert!(Reply::from_js(&segment()).is_ok(), "the control of segment");
    let plain_side: JsValue = numbers(&[0.25, -0.25]).into();
    let bad_stem: JsValue =
        Array::of1(&Array::of3(&"bass".into(), &plain_side, &plain_side)).into();
    let not_text: JsValue = Array::of1(&JsValue::from(1)).into();
    let cases = [
        (without_field(stored(), "frames"), "stored", "no frames"),
        (without_field(stored(), "len"), "stored", "no len"),
        (without_field(stored(), "stems"), "stored", "no stems"),
        (
            with_field(stored(), "stems", &not_text),
            "stored",
            "a stem name is not text",
        ),
        (without_field(segment(), "start"), "segment", "no start"),
        (without_field(segment(), "len"), "segment", "no len"),
        (without_field(segment(), "stems"), "segment", "no stems"),
        (
            with_field(segment(), "stems", &bad_stem),
            "segment",
            "malformed stem",
        ),
        (
            with_field(segment(), "stems", &not_text),
            "segment",
            "malformed stem",
        ),
    ];
    for (msg, kind, fault) in cases {
        match Reply::from_js(&msg) {
            Err(e) => {
                assert_eq!(e.kind, kind, "{fault}");
                assert_eq!(e.text, format!("{kind} message: {fault}"));
            }
            Ok(reply) => panic!("{kind}, {fault}: {reply:?}"),
        }
    }
}

/// A stem of a `segment` with 2 frames.
fn segment_stem(name: &str) -> SegmentStem {
    SegmentStem {
        name: name.into(),
        left: samples(&[0.5, -0.5]),
        right: samples(&[0.25, -0.25]),
    }
}

/// Test 1 of `plans/completed/graphs-while-live-segment-peaks.md`: the peaks
/// of a `segment` cross in their order, one `Float32Array` of `low, high,
/// ...` for each stem.  Each buffer is in the transfer list, after those
/// of the samples (MEM-2).
#[wasm_bindgen_test]
fn a_segment_reply_keeps_its_peaks_and_transfers_them() {
    let sent = vec![
        vec![(-0.125_f32, 0.25_f32), (-0.5, 0.75)],
        vec![(-1.5, 0.0), (-0.0, f32::NAN)],
    ];
    let stems = vec![segment_stem("bass"), segment_stem("drums")];
    let sides: Vec<Float32Array> = stems
        .iter()
        .flat_map(|stem| [stem.left.clone(), stem.right.clone()])
        .collect();
    let r = Reply::Segment {
        start: 512,
        len: 1_000,
        stems,
        peaks: Peaks::Columns(sent.clone()),
    };
    let (msg, transfer) = r.to_js();
    let arrays = peaks_on_the_wire(&msg);
    assert_eq!(arrays.len(), 2, "one array for each stem");
    assert_eq!(
        arrays[0].to_vec(),
        [-0.125, 0.25, -0.5, 0.75],
        "low, high, low, high of stem 0"
    );
    assert_eq!(transfer.length(), 6, "4 sides and 2 arrays of peaks");
    for (i, side) in sides.iter().enumerate() {
        assert!(
            Object::is(&transfer.get(i as u32), &side.buffer()),
            "buffer {i} is that of side {i}"
        );
    }
    for (i, array) in arrays.iter().enumerate() {
        assert!(
            Object::is(&transfer.get(4 + i as u32), &array.buffer()),
            "buffer {} is that of array {i}",
            4 + i
        );
    }
    match Reply::from_js(&post(&msg, &transfer)).expect("decodes") {
        Reply::Segment {
            start,
            len,
            stems,
            peaks,
        } => {
            assert_eq!((start, len), (512, 1_000));
            assert_eq!(stems[1].name, "drums");
            assert_eq!(stems[1].right.to_vec(), [0.25, -0.25]);
            assert_eq!(peak_bits(&peaks), peak_bits(&Peaks::Columns(sent.clone())));
        }
        other => panic!("{other:?}"),
    }
    let left: Vec<u32> = arrays
        .iter()
        .chain(&sides)
        .map(Float32Array::length)
        .collect();
    assert_eq!(left, [0; 6], "each array is detached");
}

/// Test 2: a `segment` with no `peaks` field, as a reply of an older
/// worker (TD-16), decodes with unusable peaks, and the cause "no peaks
/// field".  A reply of unusable peaks writes no field, and its cause does
/// not cross.  A `segment` with no new column keeps its empty lists.
#[wasm_bindgen_test]
fn a_segment_reply_with_no_peaks_has_no_peaks_field() {
    let peaks_of = |msg: &JsValue| match Reply::from_js(msg) {
        Ok(Reply::Segment { peaks, .. }) => Ok(peaks),
        Ok(other) => panic!("{other:?}"),
        Err(e) => Err(e.text),
    };
    let one = segment_with_peaks(
        &names(&["bass"]),
        &Array::of1(&f32s(&numbers(&[-0.5, 0.25]))).into(),
    );
    assert_eq!(
        peaks_of(&one),
        Ok(Peaks::Columns(vec![vec![(-0.5, 0.25)]])),
        "a hand-written segment with peaks"
    );
    let none = segment_with_peaks(&names(&["bass"]), &JsValue::UNDEFINED);
    assert!(!own_property(&none, "peaks"));
    assert_eq!(peaks_of(&none), Ok(no_field()), "a hand-written segment");

    let r = Reply::Segment {
        start: 0,
        len: 1_000,
        stems: vec![segment_stem("bass"), segment_stem("drums")],
        peaks: Peaks::Unusable("a cause of the page".into()),
    };
    let (msg, transfer) = r.to_js();
    assert!(!own_property(&msg, "peaks"), "no peaks field");
    assert_eq!(transfer.length(), 4, "only the sides to transfer");
    assert_eq!(
        peaks_of(&post(&msg, &transfer)),
        Ok(no_field()),
        "the cause does not cross"
    );

    let r = Reply::Segment {
        start: 0,
        len: 1_000,
        stems: vec![segment_stem("bass"), segment_stem("drums")],
        peaks: Peaks::Columns(vec![Vec::new(), Vec::new()]),
    };
    let (msg, transfer) = r.to_js();
    let lengths: Vec<u32> = peaks_on_the_wire(&msg)
        .iter()
        .map(Float32Array::length)
        .collect();
    assert_eq!(lengths, [0, 0], "two arrays of length 0");
    assert_eq!(
        peaks_of(&post(&msg, &transfer)),
        Ok(Peaks::Columns(vec![Vec::new(), Vec::new()])),
        "two empty lists"
    );

    // The columns of a reply of no stems: an empty array, not a missing
    // field.
    let r = Reply::Segment {
        start: 0,
        len: 1_000,
        stems: Vec::new(),
        peaks: Peaks::Columns(Vec::new()),
    };
    let (msg, transfer) = r.to_js();
    assert!(own_property(&msg, "peaks"), "a field for no stems");
    assert_eq!(
        peaks_of(&post(&msg, &transfer)),
        Ok(Peaks::Columns(Vec::new())),
        "no list for no stems"
    );
}

/// Test 1 of `plans/completed/graphs-while-live-peaks-fallback.md`: a
/// `segment` with each wrong `peaks` field decodes.  Its peaks are
/// unusable, with the cause of the fault.  Its start, its length, its stem
/// names and its samples are those of the message.
#[wasm_bindgen_test]
fn a_segment_reply_with_wrong_peaks_keeps_its_samples() {
    for (stems, peaks, why, cause) in wrong_peaks() {
        let got = Reply::from_js(&segment_with_peaks(&names(stems), &peaks));
        match got {
            Ok(Reply::Segment {
                start,
                len,
                stems: got_stems,
                peaks,
            }) => {
                assert_eq!((start, len), (0, 600), "{why}");
                let got_names: Vec<&str> = got_stems.iter().map(|s| s.name.as_str()).collect();
                assert_eq!(got_names, stems, "{why}");
                for stem in &got_stems {
                    assert_eq!(stem.left.to_vec(), [0.25, -0.25], "{why}");
                    assert_eq!(stem.right.to_vec(), [0.25, -0.25], "{why}");
                }
                assert_eq!(peaks, Peaks::Unusable(cause.into()), "{why}");
            }
            other => panic!("{why}: {other:?}"),
        }
    }
}

#[wasm_bindgen_test]
fn a_stored_reply_without_its_counts_is_refused() {
    for json in [
        r#"{"type": "stored", "len": 4, "stems": ["bass"]}"#,
        r#"{"type": "stored", "frames": 4, "stems": ["bass"]}"#,
        r#"{"type": "stored", "frames": 4, "len": 4}"#,
        r#"{"type": "stored", "frames": 4, "len": 4, "stems": [1]}"#,
    ] {
        let e = Reply::from_js(&from_json(json)).expect_err(json);
        assert_eq!(e.kind, "stored", "{json}");
    }
}

#[wasm_bindgen_test]
fn an_mp3_request_keeps_its_name_and_rate() {
    let r = Request::Mp3 {
        name: Some("bass.mp3".into()),
        kbps: 256,
        source: Encode::Arrays {
            left: samples(&[0.1]),
            right: samples(&[0.2]),
            rate: Some(48_000),
        },
    };
    match request_trip(&r, &Settings::default()).request {
        Request::Mp3 {
            name,
            kbps,
            source: Encode::Arrays { left, rate, .. },
        } => {
            assert_eq!(name.as_deref(), Some("bass.mp3"));
            assert_eq!(kbps, 256);
            assert_eq!(rate, Some(48_000));
            assert_eq!(left.to_vec(), [0.1]);
        }
        other => panic!("{other:?}"),
    }
}

/// An `mp3` request names its bitrate: a whole number that an MP3 can have.
#[wasm_bindgen_test]
fn an_mp3_request_without_a_usable_bitrate_is_refused() {
    let request = |kbps: &str| {
        let json = format!(
            r#"{{"type": "mp3", "wav": "saves/1-1.wav", "frames": 4, "out": "encodes/1.mp3", "rate": 44100{kbps}}}"#
        );
        ToWorker::from_js(&js_sys::JSON::parse(&json).expect("json"))
            .map(|w| w.request.kind())
            .map_err(|e| (e.kind, e.text))
    };
    let refused = (
        "mp3".to_string(),
        "kbps must be a whole number from 1 to 320".to_string(),
    );
    for kbps in ["", "0", "-1", "1.5", "321", r#""192""#, "null"] {
        let field = if kbps.is_empty() {
            String::new()
        } else {
            format!(r#", "kbps": {kbps}"#)
        };
        assert_eq!(request(&field), Err(refused.clone()), "kbps {kbps}");
    }
    assert_eq!(request(r#", "kbps": 1"#), Ok("mp3"));
    assert_eq!(request(r#", "kbps": 320"#), Ok("mp3"));
}

/// The kinds whose reply carries a `Blob`, and whose requests and replies
/// have the same form.
const BLOB_KINDS: [&str; 3] = ["flac", "alac", "aac"];

/// The request of the `kind` of [`BLOB_KINDS`].
fn blob_request(kind: &str, name: Option<String>, source: Encode) -> Request {
    match kind {
        "flac" => Request::Flac { name, source },
        "alac" => Request::Alac { name, source },
        "aac" => Request::Aac { name, source },
        other => panic!("{other} is not a kind of BLOB_KINDS"),
    }
}

/// The reply of the `kind` of [`BLOB_KINDS`].
fn blob_reply(kind: &str, name: &str, file: Encoded) -> Reply {
    let name = name.to_string();
    match kind {
        "flac" => Reply::Flac { name, file },
        "alac" => Reply::Alac { name, file },
        "aac" => Reply::Aac { name, file },
        other => panic!("{other} is not a kind of BLOB_KINDS"),
    }
}

/// The name and source of an encode request.
fn encode_request(r: Request) -> Option<(Option<String>, Encode)> {
    match r {
        Request::Mp3 { name, source, .. }
        | Request::Flac { name, source }
        | Request::Alac { name, source }
        | Request::Aac { name, source } => Some((name, source)),
        _ => None,
    }
}

/// The name and file of an encode reply.
fn encode_reply(r: Reply) -> Option<(String, Encoded)> {
    match r {
        Reply::Mp3 { name, file }
        | Reply::Flac { name, file }
        | Reply::Alac { name, file }
        | Reply::Aac { name, file } => Some((name, file)),
        _ => None,
    }
}

/// The request of `kind` after its trip, which first asserts the `type`
/// on the wire.
fn blob_trip(kind: &str, r: &Request) -> ToWorker {
    let (msg, transfer) = r.to_js(&Settings::default());
    assert_eq!(stem_protocol::kind_of(&msg), kind, "the type on the wire");
    ToWorker::from_js(&post(&msg, &transfer)).expect("decodes")
}

#[wasm_bindgen_test]
fn a_blob_kind_request_keeps_its_name_and_rate() {
    for kind in BLOB_KINDS {
        let (left, right) = (samples(&[0.1]), samples(&[0.2]));
        let r = blob_request(
            kind,
            Some(format!("bass.{kind}")),
            Encode::Arrays {
                left: left.clone(),
                right: right.clone(),
                rate: Some(48_000),
            },
        );
        let got = blob_trip(kind, &r).request;
        assert_eq!(got.kind(), kind);
        match encode_request(got) {
            Some((
                name,
                Encode::Arrays {
                    left: l,
                    right: r,
                    rate,
                },
            )) => {
                assert_eq!(name, Some(format!("bass.{kind}")));
                assert_eq!(rate, Some(48_000));
                assert_eq!((l.to_vec(), r.to_vec()), (vec![0.1], vec![0.2]));
            }
            other => panic!("{kind}: {other:?}"),
        }
        assert_eq!(left.length() + right.length(), 0, "{kind}: transferred");
        let none = blob_request(
            kind,
            None,
            Encode::Arrays {
                left: samples(&[0.1]),
                right: samples(&[0.2]),
                rate: None,
            },
        );
        let got = blob_trip(kind, &none).request;
        assert_eq!(got.kind(), kind);
        assert!(
            matches!(
                encode_request(got),
                Some((None, Encode::Arrays { rate: None, .. }))
            ),
            "{kind}: no name and no rate"
        );
    }
}

fn stored_encode() -> Encode {
    Encode::Stored {
        wav: "saves/1792640000000-3.wav".into(),
        frames: 13_230_000,
        out: "saves/1792640000000-3.flac".into(),
        rate: 44_100,
    }
}

/// D5 of M8: a stored encode names its files and its rate, and no samples
/// cross.
#[wasm_bindgen_test]
fn a_stored_encode_names_its_files_and_transfers_nothing() {
    for (kind, r) in [
        (
            "flac",
            Request::Flac {
                name: Some("lloyd - mix.flac".into()),
                source: stored_encode(),
            },
        ),
        (
            "alac",
            Request::Alac {
                name: Some("lloyd - mix.m4a".into()),
                source: stored_encode(),
            },
        ),
        (
            "aac",
            Request::Aac {
                name: Some("lloyd - mix.m4a".into()),
                source: stored_encode(),
            },
        ),
        (
            "mp3",
            Request::Mp3 {
                name: Some("lloyd - mix.mp3".into()),
                kbps: 192,
                source: stored_encode(),
            },
        ),
    ] {
        let (msg, transfer) = r.to_js(&Settings::default());
        assert_eq!(stem_protocol::kind_of(&msg), kind, "the type on the wire");
        assert_eq!(transfer.length(), 0, "{kind}: no samples cross");
        let got = ToWorker::from_js(&post(&msg, &transfer)).expect("decodes");
        assert_eq!(got.request.kind(), kind);
        let (name, source) = encode_request(got.request).expect("an encode request");
        assert!(name.is_some_and(|n| n.starts_with("lloyd - mix.")));
        match source {
            Encode::Stored {
                wav,
                frames,
                out,
                rate,
            } => {
                assert_eq!(wav, "saves/1792640000000-3.wav");
                assert_eq!(frames, 13_230_000);
                assert_eq!(out, "saves/1792640000000-3.flac");
                assert_eq!(rate, 44_100);
            }
            other => panic!("{other:?}"),
        }
    }
}

/// D5 of M8, TD-16: an encode names exactly one source, and a stored one
/// names its whole frames and its output.  A missing field is refused,
/// not read as a default.
#[wasm_bindgen_test]
fn an_encode_must_name_one_source_with_whole_frames_and_an_output() {
    for kind in ["flac", "alac", "aac", "mp3"] {
        let err = |json: &str| {
            let e = ToWorker::from_js(&from_json(&json.replace("KIND", kind)))
                .expect_err(&format!("{kind}: {json}"));
            assert_eq!(e.kind, kind, "{json}");
            e.text
        };
        assert_eq!(
            err(r#"{"type": "KIND", "name": "x"}"#),
            "left must be a Float32Array"
        );
        assert_eq!(
            err(r#"{"type": "KIND", "wav": "saves/1-1.wav", "frames": 4}"#),
            "a stored encode names its out file"
        );
        // Nit 2-8 of review round 2 of M8: a rate is a whole number of
        // hertz from 1 to u32::MAX.
        for rate in [r#""44100""#, "0", "-1", "1.5", "4294967296", "null"] {
            let json = format!(
                r#"{{"type": "KIND", "wav": "saves/1-1.wav", "frames": 4, "out": "saves/1-1.flac", "rate": {rate}}}"#
            );
            assert_eq!(
                err(&json),
                format!(
                    "rate must be a whole number of hertz from 1 to {}",
                    u32::MAX
                ),
                "{rate}"
            );
        }
        // Finding 3-3 of review round 3 of M8: the arrays form refuses each
        // bad rate too.
        for rate in [r#""44100""#, "0", "-1", "1.5", "4294967296", "null"] {
            let arrays =
                from_json(&format!(r#"{{"type": "KIND", "rate": {rate}}}"#).replace("KIND", kind));
            let _ = Reflect::set(&arrays, &"left".into(), &samples(&[0.5]));
            let _ = Reflect::set(&arrays, &"right".into(), &samples(&[0.5]));
            assert_eq!(
                ToWorker::from_js(&arrays).expect_err("refused").text,
                format!(
                    "rate must be a whole number of hertz from 1 to {}",
                    u32::MAX
                ),
                "{kind}: arrays at {rate}"
            );
        }
        // Nit 3-9 of review round 3 of M8: 1 Hz is the least rate.
        let least = from_json(
            &r#"{"type": "KIND", "wav": "saves/1-1.wav", "frames": 4, "out": "saves/1-1.flac", "rate": 1, "kbps": 192}"#
                .replace("KIND", kind),
        );
        assert!(
            matches!(
                ToWorker::from_js(&least).map(|w| (w.request.kind(), encode_request(w.request))),
                Ok((k, Some((_, Encode::Stored { rate: 1, .. })))) if k == kind
            ),
            "{kind}: 1 Hz decodes as 1"
        );
        let most = from_json(
            &r#"{"type": "KIND", "wav": "saves/1-1.wav", "frames": 4, "out": "saves/1-1.flac", "rate": 4294967295, "kbps": 192}"#
                .replace("KIND", kind),
        );
        assert!(
            matches!(
                ToWorker::from_js(&most).map(|w| (w.request.kind(), encode_request(w.request))),
                Ok((k, Some((_, Encode::Stored { rate: u32::MAX, .. })))) if k == kind
            ),
            "{kind}: u32::MAX Hz is the most"
        );
        // Nit 1-12 of review round 1 of M8: the rate of a stored encode is
        // not read as a default.
        assert_eq!(
            err(
                r#"{"type": "KIND", "wav": "saves/1-1.wav", "frames": 4, "out": "saves/1-1.flac"}"#
            ),
            "a stored encode names its rate"
        );
        assert_eq!(
            err(r#"{"type": "KIND", "wav": "saves/1-1.wav", "frames": 4, "out": 5}"#),
            "out must be a path"
        );
        assert_eq!(
            err(r#"{"type": "KIND", "wav": 5, "frames": 4, "out": "saves/1-1.flac"}"#),
            "wav must be a path"
        );
        assert_eq!(
            err(r#"{"type": "KIND", "frames": 4, "out": "saves/1-1.flac"}"#),
            "an encode with out or frames names its wav"
        );
        for frames in [r#""4""#, "-1", "1.5", "null"] {
            let json = format!(
                r#"{{"type": "KIND", "wav": "saves/1-1.wav", "frames": {frames}, "out": "saves/1-1.flac"}}"#
            );
            assert_eq!(
                err(&json),
                format!(
                    "frames must be a whole number of frames, at most {}",
                    usize::MAX
                ),
                "{frames}"
            );
        }
        assert_eq!(
            err(r#"{"type": "KIND", "wav": "saves/1-1.wav", "out": "saves/1-1.flac"}"#),
            format!(
                "frames must be a whole number of frames, at most {}",
                usize::MAX
            ),
        );
        for channel in ["left", "right"] {
            let both = from_json(
                &r#"{"type": "KIND", "wav": "saves/1-1.wav", "frames": 4, "out": "saves/1-1.flac"}"#
                    .replace("KIND", kind),
            );
            let _ = Reflect::set(&both, &channel.into(), &samples(&[0.5]));
            let e = ToWorker::from_js(&both).expect_err("refused");
            assert_eq!(
                e.text, "an encode names a stored WAV or two arrays, not both",
                "{kind} with {channel}"
            );
        }
    }
}

/// As `xtask e2e` writes them by hand.
#[wasm_bindgen_test]
fn hand_written_requests_are_read() {
    let got = ToWorker::from_js(&from_json(
        r#"{"type": "download", "model_url": "/weights/m", "mm": "s64", "step_limit": 600}"#,
    ))
    .unwrap();
    assert!(matches!(got.request, Request::Download));
    assert_eq!(got.settings.model_url.as_deref(), Some("/weights/m"));
    assert_eq!(got.settings.mm.as_deref(), Some("s64"));
    assert_eq!(got.settings.step_limit, Some(600.0));
    let init = ToWorker::from_js(&from_json(r#"{"type": "init", "chunk": "big"}"#)).unwrap();
    assert_eq!(init.settings.chunk, None, "not a number: the default");
    let separate = ToWorker::from_js(&hand_written_separate()).unwrap();
    match separate.request {
        Request::Separate {
            mix: Mix::Arrays { left, right },
            session,
        } => {
            assert_eq!(session.as_deref(), Some("sessions/1792640000000"));
            assert_eq!((left.to_vec(), right.to_vec()), (vec![0.5], vec![0.25]));
        }
        other => panic!("{other:?}"),
    }
    let stored = ToWorker::from_js(&hand_written_stored_separate()).unwrap();
    match stored.request {
        Request::Separate {
            mix: Mix::Stored { path, frames },
            session,
        } => {
            assert_eq!(path, "sessions/1792640000000/mix.f32");
            assert_eq!(frames, 132_300);
            assert_eq!(session.as_deref(), Some("sessions/1792640000000"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(stored.settings.chunk, Some(16384));
    match ToWorker::from_js(&hand_written_stored_flac())
        .unwrap()
        .request
    {
        Request::Flac {
            name,
            source:
                Encode::Stored {
                    wav,
                    frames,
                    out,
                    rate,
                },
        } => {
            assert_eq!(name.as_deref(), Some("tone.flac"));
            assert_eq!(wav, "saves/e2e-1.wav");
            assert_eq!(frames, 13_230_000);
            assert_eq!(out, "saves/e2e-1.flac");
            assert_eq!(rate, 44_100);
        }
        other => panic!("{other:?}"),
    }
    let s = separate.settings;
    assert_eq!((s.chunk, s.overlap), (Some(16384), Some(2)));
    assert_eq!(
        (s.mm.as_deref(), s.attn.as_deref()),
        (Some("s64"), Some("split"))
    );
    assert_eq!(s.step_limit, Some(600.0));
}

#[wasm_bindgen_test]
fn an_unknown_or_incomplete_request_names_its_type() {
    let err = |json| ToWorker::from_js(&from_json(json)).expect_err("refused");
    assert_eq!(
        err(r#"{"type": "dance"}"#),
        Malformed {
            kind: "dance".into(),
            text: "unknown message dance".into()
        }
    );
    let e = err(r#"{"type": "separate", "left": [1, 2]}"#);
    assert_eq!(e.kind, "separate");
    assert_eq!(e.text, "left must be a Float32Array");
    assert_eq!(err("{}").kind, "");
}

#[wasm_bindgen_test]
fn replies_arrive_intact() {
    match reply_trip(&Reply::Model {
        ok: true,
        loaded: true,
        stored: false,
        text: "model loaded".into(),
    }) {
        Reply::Model {
            ok,
            loaded,
            stored,
            text,
        } => assert!(ok && loaded && !stored && text == "model loaded"),
        other => panic!("{other:?}"),
    }
    for behind in [false, true] {
        match reply_trip(&Reply::Progress {
            done: 3,
            total: 6,
            secs: 1.5,
            behind,
        }) {
            Reply::Progress {
                done,
                total,
                secs,
                behind: b,
            } => assert_eq!((done, total, secs, b), (3, 6, 1.5, behind)),
            other => panic!("{other:?}"),
        }
    }
    for (kind, out) in [("separate", None), ("flac", Some("encodes/bass.flac"))] {
        match reply_trip(&Reply::Error {
            of: kind.into(),
            text: "GPU lost".into(),
            path: out.map(String::from),
        }) {
            Reply::Error { of, text, path } => {
                assert_eq!((of.as_str(), text.as_str()), (kind, "GPU lost"));
                assert_eq!(path.as_deref(), out, "{kind}");
            }
            other => panic!("{other:?}"),
        }
    }
    for (r, want) in [
        (Reply::Status("s".into()), "status"),
        (Reply::Log("l".into()), "log"),
        (Reply::Bench("b".into()), "bench"),
        (Reply::Alive, "alive"),
        (Reply::Done { secs: 2.0 }, "done"),
        (
            Reply::Download {
                done: 1.0,
                total: 2.0,
            },
            "download",
        ),
        (
            Reply::Selftest {
                ok: false,
                text: "t".into(),
            },
            "selftest",
        ),
    ] {
        assert_eq!(reply_trip(&r).kind(), want);
    }
}

#[wasm_bindgen_test]
fn a_segment_keeps_its_stems_in_order_and_transfers_them() {
    let (bass, drums) = (samples(&[1.0, 2.0]), samples(&[3.0, 4.0]));
    let r = Reply::Segment {
        start: 44_100,
        len: 88_200,
        stems: vec![
            SegmentStem {
                name: "bass".into(),
                left: bass.clone(),
                right: samples(&[-1.0, -2.0]),
            },
            SegmentStem {
                name: "drums".into(),
                left: drums.clone(),
                right: samples(&[-3.0, -4.0]),
            },
        ],
        peaks: no_field(),
    };
    match reply_trip(&r) {
        Reply::Segment {
            start, len, stems, ..
        } => {
            assert_eq!((start, len), (44_100, 88_200));
            let names: Vec<_> = stems.iter().map(|s| s.name.as_str()).collect();
            assert_eq!(names, ["bass", "drums"]);
            assert_eq!(stems[1].left.to_vec(), [3.0, 4.0]);
            assert_eq!(stems[1].right.to_vec(), [-3.0, -4.0]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(bass.length() + drums.length(), 0, "transferred");
}

#[wasm_bindgen_test]
fn an_mp3_reply_transfers_its_file() {
    let bytes = Uint8Array::from(&[0xffu8, 0xfb][..]);
    match reply_trip(&Reply::Mp3 {
        name: "bass.mp3".into(),
        file: Encoded::Bytes(bytes.clone()),
    }) {
        Reply::Mp3 {
            name,
            file: Encoded::Bytes(b),
        } => {
            assert_eq!((name.as_str(), b.to_vec()), ("bass.mp3", vec![0xff, 0xfb]))
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(bytes.length(), 0);
}

/// A `Blob` is not transferable: it crosses as a reference to the same
/// file, so the reply keeps it whole and the page does not copy it.
#[wasm_bindgen_test]
fn a_blob_reply_keeps_its_blob() {
    for kind in BLOB_KINDS {
        let parts = Array::of1(&Uint8Array::from(&b"fLaC"[..]));
        let file = web_sys::Blob::new_with_u8_array_sequence(&parts).expect("a blob");
        let reply = blob_reply(kind, "bass", Encoded::Blob(file));
        let (msg, transfer) = reply.to_js();
        assert_eq!(stem_protocol::kind_of(&msg), kind, "the type on the wire");
        let got = Reply::from_js(&post(&msg, &transfer)).expect("decodes");
        assert_eq!(got.kind(), kind);
        match encode_reply(got) {
            Some((name, Encoded::Blob(file))) => {
                assert_eq!((name.as_str(), file.size()), ("bass", 4.0), "{kind}")
            }
            other => panic!("{kind}: {other:?}"),
        }
    }
}

/// D5 of M8: a stored encode's reply names its output file, or the
/// reason it failed, and transfers nothing.
#[wasm_bindgen_test]
fn a_stored_encode_reply_names_its_file_or_why_it_failed() {
    let made = |kind: &str, file: Encoded| match kind {
        "mp3" => Reply::Mp3 {
            name: "bass".into(),
            file,
        },
        blob_kind => blob_reply(blob_kind, "bass", file),
    };
    for kind in ["flac", "alac", "aac", "mp3"] {
        let stored = made(
            kind,
            Encoded::Stored {
                path: "saves/1-2.flac".into(),
            },
        );
        let (msg, transfer) = stored.to_js();
        assert_eq!(stem_protocol::kind_of(&msg), kind, "the type on the wire");
        assert_eq!(transfer.length(), 0, "{kind}: nothing crosses");
        let got = reply_trip(&stored);
        assert_eq!(got.kind(), kind);
        let (name, file) = encode_reply(got).expect("an encode reply");
        assert_eq!(name, "bass");
        assert!(
            matches!(&file, Encoded::Stored { path } if path == "saves/1-2.flac"),
            "{kind}: {file:?}"
        );
        // M4 of `plans/completed/m4a.md`: a failure of the encoder, or of
        // browser storage.
        for in_encoder in [false, true] {
            let failed = made(
                kind,
                Encoded::Failed {
                    path: "saves/1-2.mp3".into(),
                    text: "QuotaExceededError: the disk is full".into(),
                    in_encoder,
                },
            );
            let (msg, transfer) = failed.to_js();
            assert_eq!(stem_protocol::kind_of(&msg), kind, "the type on the wire");
            assert_eq!(transfer.length(), 0, "{kind}: nothing crosses");
            let got = reply_trip(&failed);
            assert_eq!(got.kind(), kind);
            match encode_reply(got) {
                Some((
                    _,
                    Encoded::Failed {
                        path,
                        text,
                        in_encoder: got,
                    },
                )) => {
                    assert_eq!(path, "saves/1-2.mp3");
                    assert_eq!(text, "QuotaExceededError: the disk is full");
                    assert_eq!(got, in_encoder, "{kind}: in_encoder");
                }
                other => panic!("{kind}: {other:?}"),
            }
        }
    }
}

/// M4 of `plans/completed/m4a.md`, TD-16: a failed reply with no `in_encoder`,
/// as an older worker sends, is a failure of browser storage.
#[wasm_bindgen_test]
fn a_failed_reply_without_in_encoder_is_a_storage_failure() {
    for kind in ["flac", "alac", "aac", "mp3"] {
        let json = format!(
            r#"{{"type": "{kind}", "name": "bass", "path": "saves/1-1.m4a", "failed": "full"}}"#
        );
        let got = Reply::from_js(&from_json(&json)).map(encode_reply);
        assert!(
            matches!(
                &got,
                Ok(Some((_, Encoded::Failed { in_encoder: false, text, .. }))) if text == "full"
            ),
            "{kind}: {got:?}"
        );
    }
}

/// Nit 2-7 of review round 2 of M8: an MP3 reply carries bytes, and a FLAC
/// or an ALAC reply a `Blob`.  A reply made with the other codec's payload
/// does not arrive.
#[wasm_bindgen_test]
fn a_reply_with_the_other_codecs_file_is_refused() {
    for kind in BLOB_KINDS {
        let blob_kind = blob_reply(kind, "bass", Encoded::Bytes(Uint8Array::from(&[1u8][..])));
        let (msg, transfer) = blob_kind.to_js();
        assert_eq!(stem_protocol::kind_of(&msg), kind, "the type on the wire");
        let e = Reply::from_js(&post(&msg, &transfer)).expect_err("refused");
        assert_eq!(e.text, format!("{kind} message: no file"));
    }
    let mp3 = Reply::Mp3 {
        name: "bass.mp3".into(),
        file: Encoded::Blob(blob(&[1])),
    };
    let (msg, transfer) = mp3.to_js();
    let e = Reply::from_js(&post(&msg, &transfer)).expect_err("refused");
    assert_eq!(e.text, "mp3 message: no bytes");
}

#[wasm_bindgen_test]
fn an_encode_reply_without_its_file_is_refused() {
    let mut cases = vec![
        (
            r#"{"type": "mp3", "name": "bass.mp3"}"#.to_string(),
            "no bytes",
        ),
        (
            r#"{"type": "mp3", "name": "bass.mp3", "bytes": [1]}"#.to_string(),
            "no bytes",
        ),
        (
            r#"{"type": "mp3", "name": "bass.mp3", "path": "saves/1-1.mp3", "failed": 3}"#
                .to_string(),
            "failed must be text",
        ),
    ];
    for kind in BLOB_KINDS {
        for (json, why) in [
            (r#"{"type": "KIND", "name": "bass", "file": 1}"#, "no file"),
            (r#"{"type": "KIND", "name": "bass"}"#, "no file"),
            (
                r#"{"type": "KIND", "name": "bass", "path": 3}"#,
                "path must be a path",
            ),
            (
                r#"{"type": "KIND", "name": "bass", "path": "saves/1-1.m4a", "failed": 3}"#,
                "failed must be text",
            ),
            (
                r#"{"type": "KIND", "name": "bass", "path": "saves/1-1.m4a", "failed": "x", "in_encoder": "yes"}"#,
                "in_encoder must be true or false",
            ),
        ] {
            cases.push((json.replace("KIND", kind), why));
        }
    }
    for (json, why) in cases {
        let kind = stem_protocol::kind_of(&from_json(&json));
        let e = Reply::from_js(&from_json(&json)).expect_err(&json);
        assert_eq!(e.kind, kind, "{json}");
        assert_eq!(e.text, format!("{kind} message: {why}"), "{json}");
    }
    // Nit 1-13 of review round 1 of M8: an MP3 carries bytes, and a FLAC or
    // an ALAC a `Blob`, never the other way round.
    for kind in BLOB_KINDS {
        let with_bytes = from_json(&format!(r#"{{"type": "{kind}", "name": "bass"}}"#));
        let _ = Reflect::set(&with_bytes, &"bytes".into(), &Uint8Array::from(&[1u8][..]));
        let e = Reply::from_js(&with_bytes).expect_err("refused");
        assert_eq!(e.text, format!("{kind} message: no file"));
    }
    let mp3_with_a_blob = from_json(r#"{"type": "mp3", "name": "bass.mp3"}"#);
    let _ = Reflect::set(&mp3_with_a_blob, &"file".into(), &blob(&[1]));
    let e = Reply::from_js(&mp3_with_a_blob).expect_err("refused");
    assert_eq!(e.text, "mp3 message: no bytes");
}

#[wasm_bindgen_test]
fn a_malformed_segment_is_refused_with_its_type() {
    let o = from_json(r#"{"type": "segment", "start": 0, "len": 4, "stems": [["bass", 1, 2]]}"#);
    let e = Reply::from_js(&o).expect_err("refused");
    assert_eq!(e.kind, "segment");
    assert!(e.text.contains("malformed stem"), "{}", e.text);
    let missing = Object::new();
    let _ = Reflect::set(&missing, &"type".into(), &"segment".into());
    assert!(Reply::from_js(&missing).is_err());
}

#[wasm_bindgen_test]
fn a_model_url_is_taken_only_from_the_pages_own_site() {
    let page = "http://127.0.0.1:8080/app/?mm=s64&model_url=";
    let url = |model: &str| Settings::from_page(&format!("{page}{model}")).model_url;
    assert_eq!(
        url("/weights/m.safetensors").as_deref(),
        Some("/weights/m.safetensors")
    );
    assert_eq!(url("m.safetensors").as_deref(), Some("m.safetensors"));
    let own = "http://127.0.0.1:8080/weights/m";
    assert_eq!(url(own).as_deref(), Some(own));
    for other in [
        "https://example.com/m.safetensors",
        "//example.com/m.safetensors",
        "http://127.0.0.1:9090/m",
        "javascript:alert(1)",
        "",
    ] {
        assert_eq!(url(other), None, "{other}");
    }
    let s = Settings::from_page(&format!("{page}https://example.com/m"));
    assert_eq!(s.mm.as_deref(), Some("s64"), "the other settings are kept");
    assert_eq!(Settings::from_page("not a url"), Settings::default());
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

fn decode_request() -> DecodeRequest {
    DecodeRequest {
        session: "sessions/1792640000000".into(),
        sources: vec![
            Source {
                file: "src/0.wav".into(),
                index: 0,
                ext: "wav".into(),
                in_mix: true,
            },
            Source {
                file: "src/1.flac".into(),
                index: 1,
                ext: "flac".into(),
                in_mix: false,
            },
        ],
        mix_frames: Some(132_300),
    }
}

fn decode_replies() -> Vec<DecodeReply> {
    vec![
        DecodeReply::Alive,
        DecodeReply::Decoded {
            frames: 132_300,
            new_mix: true,
            channels: vec![2, 1],
        },
        DecodeReply::Decoded {
            frames: 1,
            new_mix: false,
            channels: vec![],
        },
        DecodeReply::Undecodable {
            text: "unsupported or unrecognised format".into(),
        },
        DecodeReply::Unstored {
            text: "QuotaExceededError".into(),
        },
        DecodeReply::Log(
            "decoder: memory: decoder wasm 2 MB at the start of the decode request".into(),
        ),
    ]
}

#[wasm_bindgen_test]
fn decode_messages_arrive_intact_with_nothing_transferred() {
    for request in [
        decode_request(),
        DecodeRequest {
            mix_frames: None,
            ..decode_request()
        },
    ] {
        let (msg, transfer) = request.to_js();
        assert_eq!(transfer.length(), 0, "no samples cross");
        assert_eq!(
            DecodeRequest::from_js(&post(&msg, &transfer)),
            Ok(request.clone())
        );
    }
    for reply in decode_replies() {
        let (msg, transfer) = reply.to_js();
        assert_eq!(transfer.length(), 0, "no samples cross");
        assert_eq!(
            DecodeReply::from_js(&post(&msg, &transfer)),
            Ok(reply.clone())
        );
    }
}

/// `text`, a decode message in JSON, is refused, and the reason names the
/// field.
fn refused_request(text: &str, field: &str) {
    let got = DecodeRequest::from_js(&from_json(text));
    match got {
        Err(Malformed { kind, text: why }) => {
            assert_eq!(kind, "decode", "{text}");
            assert!(why.contains(field), "{text}: {why}");
        }
        Ok(r) => panic!("{text} was read as {r:?}"),
    }
}

#[wasm_bindgen_test]
fn a_decode_request_with_a_missing_or_wrong_field_is_refused() {
    let source = r#"{"file": "src/0.wav", "index": 0, "ext": "wav", "in_mix": true}"#;
    let request = |fields: &str| format!(r#"{{"type": "decode", {fields}}}"#);
    let with_sources = |sources: &str| {
        request(&format!(
            r#""session": "sessions/1", "sources": [{sources}]"#
        ))
    };
    refused_request(&request(&format!(r#""sources": [{source}]"#)), "session");
    refused_request(
        &request(&format!(r#""session": 7, "sources": [{source}]"#)),
        "session",
    );
    refused_request(&request(r#""session": "sessions/1""#), "sources");
    refused_request(
        &request(r#""session": "sessions/1", "sources": {}"#),
        "sources",
    );
    refused_request(&with_sources("7"), "source");
    refused_request(
        &with_sources(&source.replace(r#""file": "src/0.wav", "#, "")),
        "file",
    );
    refused_request(
        &with_sources(&source.replace(r#""index": 0"#, r#""index": 0.5"#)),
        "index",
    );
    refused_request(
        &with_sources(&source.replace(r#""index": 0"#, r#""index": -1"#)),
        "index",
    );
    refused_request(
        &with_sources(&source.replace(r#""index": 0"#, r#""index": 4294967296"#)),
        "index",
    );
    refused_request(
        &with_sources(&source.replace(r#", "ext": "wav""#, "")),
        "ext",
    );
    refused_request(
        &with_sources(&source.replace(r#""in_mix": true"#, r#""in_mix": 1"#)),
        "in_mix",
    );
    refused_request(
        &with_sources(&source.replace(r#", "in_mix": true"#, "")),
        "in_mix",
    );
    for frames in ["-1", "0.5", "\"12\"", "null", "9007199254740993"] {
        refused_request(
            &request(&format!(
                r#""session": "sessions/1", "sources": [{source}], "mix_frames": {frames}"#
            )),
            "mix_frames",
        );
    }
    // No sources is a request the page never makes, but it is well formed.
    assert_eq!(
        DecodeRequest::from_js(&from_json(&with_sources(""))).map(|r| r.sources.len()),
        Ok(0)
    );
}

/// `text`, a decode reply in JSON, is refused, and the reason names the
/// field.
fn refused_reply(text: &str, field: &str) {
    match DecodeReply::from_js(&from_json(text)) {
        Err(Malformed { text: why, .. }) => assert!(why.contains(field), "{text}: {why}"),
        Ok(r) => panic!("{text} was read as {r:?}"),
    }
}

#[wasm_bindgen_test]
fn a_decode_reply_with_a_missing_or_wrong_field_is_refused() {
    let decoded = |fields: &str| format!(r#"{{"type": "decoded", {fields}}}"#);
    refused_reply(&decoded(r#""new_mix": true, "channels": [2]"#), "frames");
    refused_reply(
        &decoded(r#""frames": 0.5, "new_mix": true, "channels": [2]"#),
        "frames",
    );
    refused_reply(&decoded(r#""frames": 4, "channels": [2]"#), "new_mix");
    refused_reply(
        &decoded(r#""frames": 4, "new_mix": "yes", "channels": [2]"#),
        "new_mix",
    );
    refused_reply(&decoded(r#""frames": 4, "new_mix": true"#), "channels");
    for channel in ["0", "3", "1.5", "\"2\"", "null"] {
        refused_reply(
            &decoded(&format!(
                r#""frames": 4, "new_mix": true, "channels": [2, {channel}]"#
            )),
            "channels",
        );
    }
    for kind in ["undecodable", "decode-unstored", "decode-log"] {
        refused_reply(&format!(r#"{{"type": "{kind}"}}"#), "text");
        refused_reply(&format!(r#"{{"type": "{kind}", "text": 7}}"#), "text");
    }
}

fn lane_ref(path: &str, encoding: LaneEncoding) -> LaneRef {
    LaneRef {
        path: path.into(),
        encoding,
        data_offset: 44,
        data_frames: 132_299,
    }
}

/// D7 and D8 of the M7 plan: one of each request of the decode worker.
fn worker_requests() -> Vec<WorkerRequest> {
    let lanes = vec![
        lane_ref("stems/bass.wav", LaneEncoding::Pcm16),
        LaneRef {
            data_offset: 0,
            data_frames: 132_300,
            ..lane_ref("decoded/0.f32", LaneEncoding::F32)
        },
    ];
    let overviews = OverviewsRequest {
        session: "sessions/1792640000000".into(),
        frames: 132_300,
        lanes: lanes
            .iter()
            .enumerate()
            .map(|(k, lane)| OverviewLane {
                lane: lane.clone(),
                overview: format!("overviews/stems/{k}.f32.3.decode.part"),
            })
            .collect(),
        mix: Some("overviews/stems/mix.f32.3.decode.part".into()),
    };
    vec![
        WorkerRequest::Decode(decode_request()),
        WorkerRequest::Stem(StemRequest {
            session: "sessions/1792640000000".into(),
            file: "src/3.flac".into(),
            ext: "flac".into(),
            frames: 132_300,
            out: "decoded/3.f32.decode.part".into(),
        }),
        WorkerRequest::Overviews(overviews.clone()),
        WorkerRequest::Overviews(OverviewsRequest {
            mix: None,
            lanes: Vec::new(),
            ..overviews
        }),
        WorkerRequest::Classic(ClassicRequest {
            session: "sessions/1792640000000".into(),
            frames: 132_300,
            lanes,
            wav: "classic.wav.decode.part".into(),
            overview: "overviews/classic.f32.decode.part".into(),
        }),
    ]
}

#[wasm_bindgen_test]
fn worker_requests_and_the_new_replies_arrive_intact_with_nothing_transferred() {
    for request in worker_requests() {
        let (msg, transfer) = request.to_js();
        assert_eq!(transfer.length(), 0, "no samples cross");
        assert_eq!(
            WorkerRequest::from_js(&post(&msg, &transfer)),
            Ok(request.clone())
        );
    }
    // A decode request reads the same either way.
    let (msg, transfer) = decode_request().to_js();
    assert_eq!(
        WorkerRequest::from_js(&post(&msg, &transfer)),
        Ok(WorkerRequest::Decode(decode_request()))
    );
    for reply in [DecodeReply::OverviewsMade, DecodeReply::ClassicMade] {
        let (msg, transfer) = reply.to_js();
        assert_eq!(transfer.length(), 0);
        assert_eq!(
            DecodeReply::from_js(&post(&msg, &transfer)),
            Ok(reply.clone())
        );
    }
}

/// `text`, a request of the decode worker in JSON, is refused, and the
/// reason names `field`.
fn refused_worker_request(text: &str, kind: &str, field: &str) {
    match WorkerRequest::from_js(&from_json(text)) {
        Err(Malformed {
            kind: got,
            text: why,
        }) => {
            assert_eq!(got, kind, "{text}");
            assert!(why.contains(field), "{text}: {why}");
        }
        Ok(r) => panic!("{text} was read as {r:?}"),
    }
}

#[wasm_bindgen_test]
fn a_decode_stem_request_with_a_missing_or_wrong_field_is_refused() {
    let fields = [
        ("session", r#""sessions/1""#),
        ("file", r#""src/0.flac""#),
        ("ext", r#""flac""#),
        ("frames", "10"),
        ("out", r#""decoded/0.f32.decode.part""#),
    ];
    let text = |of: &dyn Fn(usize) -> Option<String>| {
        let mut parts = vec![r#""type": "decode-stem""#.to_string()];
        parts.extend((0..fields.len()).filter_map(of));
        format!("{{{}}}", parts.join(", "))
    };
    let whole = |i: usize| Some(format!(r#""{}": {}"#, fields[i].0, fields[i].1));
    let read = WorkerRequest::from_js(&from_json(&text(&whole)));
    assert!(read.is_ok(), "{read:?}");
    for (k, (name, _)) in fields.iter().enumerate() {
        let missing = text(&|i| (i != k).then(|| whole(i)).flatten());
        refused_worker_request(&missing, "decode-stem", name);
        let wrong = text(&|i| match i == k {
            true => Some(format!(r#""{name}": -1"#)),
            false => whole(i),
        });
        refused_worker_request(&wrong, "decode-stem", name);
    }
}

#[wasm_bindgen_test]
fn an_overviews_or_classic_request_with_a_missing_or_wrong_field_is_refused() {
    let lane =
        r#"{"path": "stems/bass.wav", "format": "pcm16", "data_offset": 44, "data_frames": 10}"#;
    let with_overview = lane.replace(
        '}',
        r#", "overview": "overviews/stems/0.f32.1.decode.part"}"#,
    );
    let overviews = |fields: &str| format!(r#"{{"type": "overviews", {fields}}}"#);
    let classic = |fields: &str| format!(r#"{{"type": "classic", {fields}}}"#);
    let ok_overviews = |lanes: &str| {
        overviews(&format!(
            r#""session": "sessions/1", "frames": 10, "lanes": [{lanes}]"#
        ))
    };
    let ok_classic = |lanes: &str| {
        classic(&format!(
            r#""session": "sessions/1", "frames": 10, "lanes": [{lanes}], "wav": "classic.wav.decode.part", "overview": "overviews/classic.f32.decode.part""#
        ))
    };
    assert!(WorkerRequest::from_js(&from_json(&ok_overviews(&with_overview))).is_ok());
    assert!(WorkerRequest::from_js(&from_json(&ok_classic(lane))).is_ok());
    for (text, field) in [
        (
            overviews(&format!(r#""frames": 10, "lanes": [{with_overview}]"#)),
            "session",
        ),
        (
            overviews(&format!(
                r#""session": 1, "frames": 10, "lanes": [{with_overview}]"#
            )),
            "session",
        ),
        (
            overviews(&format!(r#""session": "s", "lanes": [{with_overview}]"#)),
            "frames",
        ),
        (
            overviews(&format!(
                r#""session": "s", "frames": -1, "lanes": [{with_overview}]"#
            )),
            "frames",
        ),
        (overviews(r#""session": "s", "frames": 10"#), "lanes"),
        (
            overviews(r#""session": "s", "frames": 10, "lanes": {}"#),
            "lanes",
        ),
        (ok_overviews("7"), "lane"),
        // Each reason starts with "overviews message: ", so the check
        // names the field's own phrase (finding 1-15 of review round 1 of
        // M7).
        (ok_overviews(lane), "overview must be text"),
        (
            ok_overviews(&with_overview.replace(r#""path": "stems/bass.wav", "#, "")),
            "path",
        ),
        (
            ok_overviews(&with_overview.replace(r#""pcm16""#, r#""pcm24""#)),
            "format",
        ),
        (
            ok_overviews(&with_overview.replace(r#""format": "pcm16", "#, "")),
            "format",
        ),
        (
            ok_overviews(&with_overview.replace(r#""data_offset": 44"#, r#""data_offset": 4.5"#)),
            "data_offset",
        ),
        (
            ok_overviews(&with_overview.replace(r#""data_frames": 10"#, r#""data_frames": "10""#)),
            "data_frames",
        ),
        (
            overviews(&format!(
                r#""session": "s", "frames": 10, "lanes": [{with_overview}], "mix": 7"#
            )),
            "mix",
        ),
    ] {
        refused_worker_request(&text, "overviews", field);
    }
    for (text, field) in [
        (
            classic(&format!(
                r#""frames": 10, "lanes": [{lane}], "wav": "w", "overview": "o""#
            )),
            "session",
        ),
        (
            classic(&format!(
                r#""session": "s", "lanes": [{lane}], "wav": "w", "overview": "o""#
            )),
            "frames",
        ),
        (
            classic(r#""session": "s", "frames": 10, "wav": "w", "overview": "o""#),
            "lanes",
        ),
        (
            classic(&format!(
                r#""session": "s", "frames": 10, "lanes": [{lane}], "overview": "o""#
            )),
            "wav",
        ),
        (
            classic(&format!(
                r#""session": "s", "frames": 10, "lanes": [{lane}], "wav": "w""#
            )),
            "overview",
        ),
        (
            ok_classic(&lane.replace(r#""data_offset": 44, "#, "")),
            "data_offset",
        ),
    ] {
        refused_worker_request(&text, "classic", field);
    }
    refused_worker_request(r#"{"type": "lloyd"}"#, "lloyd", "not a request");
}

#[wasm_bindgen_test]
fn a_message_for_one_worker_is_not_read_as_one_for_the_other() {
    for reply in decode_replies() {
        let (msg, transfer) = reply.to_js();
        let err = Reply::from_js(&post(&msg, &transfer)).expect_err("not a stem worker reply");
        assert_eq!(err.kind, reply.kind());
    }
    let stem_replies = [
        Reply::Alive,
        Reply::Unstored { text: "t".into() },
        Reply::Log("t".into()),
        Reply::Done { secs: 1.0 },
    ];
    for reply in stem_replies {
        let (msg, transfer) = reply.to_js();
        let err = DecodeReply::from_js(&post(&msg, &transfer)).expect_err("not a decode reply");
        assert_eq!(err.kind, reply.kind());
    }
    let (msg, transfer) = decode_request().to_js();
    assert!(ToWorker::from_js(&post(&msg, &transfer)).is_err());
    let (msg, transfer) = Request::Init.to_js(&Settings::default());
    assert!(DecodeRequest::from_js(&post(&msg, &transfer)).is_err());
    assert!(WorkerRequest::from_js(&post(&msg, &transfer)).is_err());
    for request in worker_requests() {
        let (msg, transfer) = request.to_js();
        assert!(
            ToWorker::from_js(&post(&msg, &transfer)).is_err(),
            "{request:?}"
        );
    }
    for reply in [DecodeReply::OverviewsMade, DecodeReply::ClassicMade] {
        let (msg, transfer) = reply.to_js();
        let err = Reply::from_js(&post(&msg, &transfer)).expect_err("not a stem worker reply");
        assert_eq!(err.kind, reply.kind());
    }
    // The write worker (M5.1): none of its messages is read by the other
    // two workers or by the page's readers of their replies, and it reads
    // none of theirs.
    for request in write_requests() {
        let (msg, transfer) = request.to_js();
        let msg = post(&msg, &transfer);
        assert!(ToWorker::from_js(&msg).is_err(), "{}", request.kind());
        assert!(WorkerRequest::from_js(&msg).is_err(), "{}", request.kind());
        assert!(DecodeRequest::from_js(&msg).is_err(), "{}", request.kind());
    }
    for reply in write_replies() {
        let (msg, transfer) = reply.to_js();
        let msg = post(&msg, &transfer);
        let err = Reply::from_js(&msg).expect_err("not a stem worker reply");
        assert_eq!(err.kind, reply.kind());
        let err = DecodeReply::from_js(&msg).expect_err("not a decode reply");
        assert_eq!(err.kind, reply.kind());
    }
    let (msg, transfer) = Request::Init.to_js(&Settings::default());
    assert!(WriteRequest::from_js(&post(&msg, &transfer)).is_err());
    for request in worker_requests() {
        let (msg, transfer) = request.to_js();
        assert!(WriteRequest::from_js(&post(&msg, &transfer)).is_err());
    }
    for reply in decode_replies() {
        let (msg, transfer) = reply.to_js();
        let err = WriteReply::from_js(&post(&msg, &transfer)).expect_err("not a write reply");
        assert_eq!(err.kind, reply.kind());
    }
    let (msg, transfer) = Reply::Alive.to_js();
    assert!(WriteReply::from_js(&post(&msg, &transfer)).is_err());
}

/// `n` bytes, each its index modulo 251, in a whole array of their own.
fn numbered(n: u32) -> Uint8Array {
    let bytes: Vec<u8> = (0..n).map(|i| (i % 251) as u8).collect();
    Uint8Array::from(&bytes[..])
}

/// The typed array of a write request or reply, if any.
fn array_of_request(request: &WriteRequest) -> Option<Uint8Array> {
    match request {
        WriteRequest::File {
            body: Body::Bytes(bytes),
            ..
        }
        | WriteRequest::Block { bytes, .. } => Some(bytes.clone()),
        WriteRequest::File { .. } | WriteRequest::End { .. } => None,
    }
}

/// A write request as text, with its bytes or the size of its `Blob`.
fn request_text(request: &WriteRequest) -> String {
    match request {
        WriteRequest::File { within, rel, body } => {
            let body = match body {
                Body::Blob(blob) => format!("blob of {} bytes", blob.size()),
                Body::Bytes(bytes) => format!("bytes {:?}", bytes.to_vec()),
            };
            format!("file {within:?} {rel:?} {body}")
        }
        WriteRequest::Block {
            within,
            rel,
            at,
            bytes,
        } => format!("block {within:?} {rel:?} at {at} {:?}", bytes.to_vec()),
        WriteRequest::End { within, rel, size } => format!("end {within:?} {rel:?} {size:?}"),
    }
}

/// A write reply as text, with its bytes.
fn reply_text(reply: &WriteReply) -> String {
    match reply {
        WriteReply::Ready => "ready".into(),
        WriteReply::Done { outcome, bytes } => format!(
            "done {outcome:?} {:?}",
            bytes.as_ref().map(Uint8Array::to_vec)
        ),
    }
}

fn write_requests() -> Vec<WriteRequest> {
    vec![
        WriteRequest::File {
            within: String::new(),
            rel: "sessions/1792640000000/src/0.wav".into(),
            body: Body::Blob(blob(b"lloyd")),
        },
        WriteRequest::File {
            within: "sessions/1792640000000".into(),
            rel: "stems/bass.wav.page.part".into(),
            body: Body::Bytes(numbered(300)),
        },
        WriteRequest::Block {
            within: "sessions/1792640000000".into(),
            rel: "mix.f32.part".into(),
            at: 1_048_576,
            bytes: numbered(4),
        },
        WriteRequest::Block {
            within: String::new(),
            rel: "saves/1-1.wav".into(),
            at: 0,
            bytes: numbered(44),
        },
        WriteRequest::End {
            within: "sessions/1792640000000".into(),
            rel: "mix.f32.part".into(),
            size: Some(84_672_000),
        },
        WriteRequest::End {
            within: String::new(),
            rel: "saves/1-1.wav".into(),
            size: None,
        },
    ]
}

fn write_replies() -> Vec<WriteReply> {
    vec![
        WriteReply::Ready,
        WriteReply::Done {
            outcome: Outcome::Written,
            bytes: None,
        },
        WriteReply::Done {
            outcome: Outcome::Written,
            bytes: Some(numbered(8)),
        },
        WriteReply::Done {
            outcome: Outcome::Gone,
            bytes: Some(numbered(2)),
        },
        WriteReply::Done {
            outcome: Outcome::Failed("QuotaExceededError".into()),
            bytes: None,
        },
    ]
}

/// PROTO-1, MEM-2: each request of the write worker arrives intact
/// through a structured clone, and its typed array is transferred: the
/// page's array is empty after the post.
#[wasm_bindgen_test]
fn write_requests_arrive_intact_with_their_arrays_transferred() {
    for request in write_requests() {
        let want = request_text(&request);
        let (msg, transfer) = request.to_js();
        let got = WriteRequest::from_js(&post(&msg, &transfer)).map(|r| request_text(&r));
        assert_eq!(got, Ok(want.clone()));
        if let Some(sent) = array_of_request(&request) {
            assert_eq!(sent.byte_length(), 0, "transferred: {want}");
        } else {
            assert_eq!(transfer.length(), 0, "a Blob is not transferred");
        }
    }
}

/// PROTO-1, MEM-2: each reply of the write worker arrives intact, the
/// ready message too, and the array given back is transferred.
#[wasm_bindgen_test]
fn write_replies_arrive_intact_with_the_array_given_back() {
    for reply in write_replies() {
        let want = reply_text(&reply);
        let (msg, transfer) = reply.to_js();
        let got = WriteReply::from_js(&post(&msg, &transfer)).map(|r| reply_text(&r));
        assert_eq!(got, Ok(want.clone()));
        if let WriteReply::Done {
            bytes: Some(bytes), ..
        } = &reply
        {
            assert_eq!(bytes.byte_length(), 0, "transferred: {want}");
        }
    }
}

/// TD-16: a write message with a missing or wrong field is refused, with
/// its type.
#[wasm_bindgen_test]
fn a_write_message_with_a_missing_or_wrong_field_is_refused() {
    let requests = [
        r#"{"type": "write-file", "rel": "a", "body": "lloyd"}"#,
        r#"{"type": "write-file", "within": "", "body": "lloyd"}"#,
        r#"{"type": "write-file", "within": "", "rel": "a"}"#,
        r#"{"type": "write-file", "within": "", "rel": "a", "body": "lloyd"}"#,
        r#"{"type": "write-block", "within": "", "rel": "a", "at": -1}"#,
        r#"{"type": "write-block", "within": "", "rel": "a", "at": 1.5}"#,
        r#"{"type": "write-block", "within": "", "rel": "a", "at": 0}"#,
        r#"{"type": "write-end", "within": "", "rel": "a"}"#,
        r#"{"type": "write-end", "within": "", "rel": "a", "size": -1}"#,
        r#"{"type": "write-end", "within": "", "rel": "a", "size": "8"}"#,
        r#"{"type": "write-end", "rel": "a", "size": 8}"#,
    ];
    for text in requests {
        let msg = from_json(text);
        let kind = WriteRequest::from_js(&msg).err().map(|e| e.kind);
        assert_eq!(kind, Some(stem_protocol::kind_of(&msg)), "refused: {text}");
    }
    let replies = [
        r#"{"type": "write-done"}"#,
        r#"{"type": "write-done", "result": "lost"}"#,
        r#"{"type": "write-done", "result": "failed"}"#,
        r#"{"type": "write-done", "result": "written", "bytes": [1]}"#,
        r#"{"type": "write-progress"}"#,
    ];
    for text in replies {
        let msg = from_json(text);
        let kind = WriteReply::from_js(&msg).err().map(|e| e.kind);
        assert_eq!(kind, Some(stem_protocol::kind_of(&msg)), "refused: {text}");
    }
}

/// Each write message names its kind, and each kind starts with
/// `write-`.
#[wasm_bindgen_test]
fn each_write_message_names_its_kind() {
    let requests: Vec<&str> = write_requests().iter().map(WriteRequest::kind).collect();
    assert_eq!(
        requests,
        [
            "write-file",
            "write-file",
            "write-block",
            "write-block",
            "write-end",
            "write-end"
        ]
    );
    let replies: Vec<&str> = write_replies().iter().map(WriteReply::kind).collect();
    assert_eq!(
        replies,
        [
            "write-ready",
            "write-done",
            "write-done",
            "write-done",
            "write-done"
        ]
    );
}

/// M2 of `plans/completed/listen-along.md`: the separation of a capture names
/// it by its number, and transfers nothing.  Each `capture_grow` keeps its
/// number, its session, its frames and its end.
#[wasm_bindgen_test]
fn a_capture_separation_and_its_growth_arrive_intact() {
    let r = Request::Separate {
        mix: Mix::Capture { capture: 7 },
        session: None,
    };
    let (msg, transfer) = r.to_js(&settings());
    assert_eq!(transfer.length(), 0, "no samples cross");
    let got = ToWorker::from_js(&post(&msg, &transfer)).expect("decodes");
    assert!(
        matches!(
            got.request,
            Request::Separate {
                mix: Mix::Capture { capture: 7 },
                session: None,
            }
        ),
        "{:?}",
        got.request
    );
    assert_eq!(got.settings, settings());
    for (session, frames, end) in [
        (Some("sessions/1792640000000".to_string()), 44_100, false),
        (Some("sessions/1792640000000".to_string()), 26_460_000, true),
        (None, 88_200, false),
        (None, 0, true),
    ] {
        let r = Request::CaptureGrow {
            capture: u32::MAX,
            session: session.clone(),
            frames,
            end,
        };
        let (msg, transfer) = r.to_js(&Settings::default());
        assert_eq!(transfer.length(), 0, "no samples cross");
        match ToWorker::from_js(&post(&msg, &transfer))
            .expect("decodes")
            .request
        {
            Request::CaptureGrow {
                capture,
                session: s,
                frames: f,
                end: e,
            } => assert_eq!((capture, s, f, e), (u32::MAX, session, frames, end)),
            other => panic!("{other:?}"),
        }
    }
}

/// TD-16: a capture's separation with a second mix, or a `capture_grow`
/// with a missing or wrong field, is refused, not read as a default.
#[wasm_bindgen_test]
fn a_capture_message_with_a_missing_or_wrong_field_is_refused() {
    let err = |json: &str| {
        ToWorker::from_js(&from_json(json))
            .err()
            .map(|e| (e.kind, e.text))
            .unwrap_or_default()
    };
    let one_only = "a separation names a capture, a stored mix or two arrays, one only";
    assert_eq!(
        err(r#"{"type": "separate", "capture": 1, "mix": "sessions/1/mix.f32", "frames": 4}"#),
        ("separate".to_string(), one_only.to_string())
    );
    for channel in ["left", "right"] {
        let msg = from_json(r#"{"type": "separate", "capture": 1}"#);
        let _ = Reflect::set(&msg, &channel.into(), &samples(&[0.5]));
        let e = ToWorker::from_js(&msg).err().map(|e| e.text);
        assert_eq!(e.as_deref(), Some(one_only), "a capture with {channel}");
    }
    let number = format!("capture must be a whole number from 0 to {}", u32::MAX);
    for capture in ["-1", "1.5", "\"7\"", "4294967296", "null"] {
        assert_eq!(
            err(&format!(r#"{{"type": "separate", "capture": {capture}}}"#)).1,
            number,
            "separate with capture {capture}"
        );
        assert_eq!(
            err(&format!(
                r#"{{"type": "capture_grow", "capture": {capture}, "frames": 4, "end": false}}"#
            ))
            .1,
            number,
            "capture_grow with capture {capture}"
        );
    }
    let grow = |rest: &str| err(&format!(r#"{{"type": "capture_grow", {rest}}}"#));
    assert_eq!(
        grow(r#""frames": 4, "end": false"#),
        ("capture_grow".to_string(), number.clone())
    );
    let frames = format!(
        "frames must be a whole number of frames, at most {}",
        usize::MAX
    );
    for f in [
        r#""end": true"#,
        r#""frames": -1, "end": true"#,
        r#""frames": 1.5, "end": true"#,
    ] {
        assert_eq!(grow(&format!(r#""capture": 1, {f}"#)).1, frames, "{f}");
    }
    for e in [
        r#""frames": 4"#,
        r#""frames": 4, "end": "yes""#,
        r#""frames": 4, "end": 1"#,
    ] {
        assert_eq!(
            grow(&format!(r#""capture": 1, {e}"#)).1,
            "end must be true or false",
            "{e}"
        );
    }
    assert_eq!(
        grow(r#""capture": 1, "session": 5, "frames": 4, "end": false"#).1,
        "session must be a path"
    );
    assert_eq!(
        err(r#"{"type": "separate", "capture": 1, "session": "sessions/1"}"#),
        (
            "separate".to_string(),
            "a capture's separation names no session: its capture_grow does".to_string()
        ),
        "the first capture_grow names the session"
    );
    // Outside review of the PR, O3: a `session` of any type is refused.
    for session in ["5", "null"] {
        assert_eq!(
            err(&format!(
                r#"{{"type": "separate", "capture": 1, "session": {session}}}"#
            )),
            (
                "separate".to_string(),
                "a capture's separation names no session: its capture_grow does".to_string()
            ),
            "a capture with session {session}"
        );
    }
}

/// TD-16: a `progress` of an older worker, with no `behind`, decodes as not
/// behind.
#[wasm_bindgen_test]
fn a_progress_with_no_behind_is_not_behind() {
    let old = from_json(r#"{"type": "progress", "done": 1, "total": 2, "secs": 0.5}"#);
    match Reply::from_js(&old).expect("decodes") {
        Reply::Progress {
            done,
            total,
            behind,
            ..
        } => assert_eq!((done, total, behind), (1, 2, false)),
        other => panic!("{other:?}"),
    }
}

/// Finding 2-8 of review round 2 of M2: the one encoder writes no `session`
/// for a capture's separation, which the one decoder would refuse.
#[wasm_bindgen_test]
fn a_capture_separation_is_encoded_with_no_session() {
    let r = Request::Separate {
        mix: Mix::Capture { capture: 3 },
        session: Some("sessions/1".into()),
    };
    let (msg, transfer) = r.to_js(&settings());
    let got = ToWorker::from_js(&post(&msg, &transfer))
        .ok()
        .map(|w| w.request);
    assert!(
        matches!(
            got,
            Some(Request::Separate {
                mix: Mix::Capture { capture: 3 },
                session: None
            })
        ),
        "{got:?}"
    );
}

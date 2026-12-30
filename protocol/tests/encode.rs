//! Every message of the encode worker survives the trip it makes, as the
//! messages in `web.rs` do (`cargo run -p xtask -- web-test`).

#![cfg(target_arch = "wasm32")]
#![expect(
    clippy::disallowed_methods,
    reason = "MEM-1: test code, which does not ship"
)]

use js_sys::{Array, Float32Array, Object, Reflect, Uint8Array};
use stem_protocol::encode::{Encode, EncodeReply, EncodeRequest, Encoded};
use wasm_bindgen::prelude::*;
use wasm_bindgen_test::*;

wasm_bindgen_test_configure!(run_in_browser);

#[wasm_bindgen(inline_js = r#"
export function post(msg, transfer) { return structuredClone(msg, { transfer }); }
export function blob(bytes) { return new Blob([bytes]); }
export function from_json(text) { return JSON.parse(text); }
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
    fn hand_written_stored_flac() -> JsValue;
}

fn samples(v: &[f32]) -> Float32Array {
    Float32Array::from(v)
}

fn request_trip(r: &EncodeRequest) -> EncodeRequest {
    let (msg, transfer) = r.to_js();
    EncodeRequest::from_js(&post(&msg, &transfer)).expect("decodes")
}

fn reply_trip(r: &EncodeReply) -> EncodeReply {
    let (msg, transfer) = r.to_js();
    EncodeReply::from_js(&post(&msg, &transfer)).expect("decodes")
}

#[wasm_bindgen_test]
fn an_mp3_request_keeps_its_name_and_rate() {
    let r = EncodeRequest::Mp3 {
        name: Some("bass.mp3".into()),
        kbps: 256,
        source: Encode::Arrays {
            left: samples(&[0.1]),
            right: samples(&[0.2]),
            rate: Some(48_000),
        },
    };
    match request_trip(&r) {
        EncodeRequest::Mp3 {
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
        EncodeRequest::from_js(&js_sys::JSON::parse(&json).expect("json"))
            .map(|r| r.kind())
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
fn blob_request(kind: &str, name: Option<String>, source: Encode) -> EncodeRequest {
    match kind {
        "flac" => EncodeRequest::Flac { name, source },
        "alac" => EncodeRequest::Alac { name, source },
        "aac" => EncodeRequest::Aac { name, source },
        other => panic!("{other} is not a kind of BLOB_KINDS"),
    }
}

/// The reply of the `kind` of [`BLOB_KINDS`].
fn blob_reply(kind: &str, name: &str, file: Encoded) -> EncodeReply {
    let name = name.to_string();
    match kind {
        "flac" => EncodeReply::Flac { name, file },
        "alac" => EncodeReply::Alac { name, file },
        "aac" => EncodeReply::Aac { name, file },
        other => panic!("{other} is not a kind of BLOB_KINDS"),
    }
}

/// The name and source of an encode request.
fn encode_request(r: EncodeRequest) -> (Option<String>, Encode) {
    match r {
        EncodeRequest::Mp3 { name, source, .. }
        | EncodeRequest::Flac { name, source }
        | EncodeRequest::Alac { name, source }
        | EncodeRequest::Aac { name, source } => (name, source),
    }
}

/// The name and file of an encode reply.
fn encode_reply(r: EncodeReply) -> Option<(String, Encoded)> {
    match r {
        EncodeReply::Mp3 { name, file }
        | EncodeReply::Flac { name, file }
        | EncodeReply::Alac { name, file }
        | EncodeReply::Aac { name, file } => Some((name, file)),
        _ => None,
    }
}

/// The request of `kind` after its trip, which first asserts the `type`
/// on the wire.
fn blob_trip(kind: &str, r: &EncodeRequest) -> EncodeRequest {
    let (msg, transfer) = r.to_js();
    assert_eq!(stem_protocol::kind_of(&msg), kind, "the type on the wire");
    EncodeRequest::from_js(&post(&msg, &transfer)).expect("decodes")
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
        let got = blob_trip(kind, &r);
        assert_eq!(got.kind(), kind);
        match encode_request(got) {
            (
                name,
                Encode::Arrays {
                    left: l,
                    right: r,
                    rate,
                },
            ) => {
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
        let got = blob_trip(kind, &none);
        assert_eq!(got.kind(), kind);
        assert!(
            matches!(
                encode_request(got),
                (None, Encode::Arrays { rate: None, .. })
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
            EncodeRequest::Flac {
                name: Some("lloyd - mix.flac".into()),
                source: stored_encode(),
            },
        ),
        (
            "alac",
            EncodeRequest::Alac {
                name: Some("lloyd - mix.m4a".into()),
                source: stored_encode(),
            },
        ),
        (
            "aac",
            EncodeRequest::Aac {
                name: Some("lloyd - mix.m4a".into()),
                source: stored_encode(),
            },
        ),
        (
            "mp3",
            EncodeRequest::Mp3 {
                name: Some("lloyd - mix.mp3".into()),
                kbps: 192,
                source: stored_encode(),
            },
        ),
    ] {
        let (msg, transfer) = r.to_js();
        assert_eq!(stem_protocol::kind_of(&msg), kind, "the type on the wire");
        assert_eq!(transfer.length(), 0, "{kind}: no samples cross");
        let got = EncodeRequest::from_js(&post(&msg, &transfer)).expect("decodes");
        assert_eq!(got.kind(), kind);
        let (name, source) = encode_request(got);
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
            let e = EncodeRequest::from_js(&from_json(&json.replace("KIND", kind)))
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
                EncodeRequest::from_js(&arrays).expect_err("refused").text,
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
                EncodeRequest::from_js(&least).map(|r| (r.kind(), encode_request(r))),
                Ok((k, (_, Encode::Stored { rate: 1, .. }))) if k == kind
            ),
            "{kind}: 1 Hz decodes as 1"
        );
        let most = from_json(
            &r#"{"type": "KIND", "wav": "saves/1-1.wav", "frames": 4, "out": "saves/1-1.flac", "rate": 4294967295, "kbps": 192}"#
                .replace("KIND", kind),
        );
        assert!(
            matches!(
                EncodeRequest::from_js(&most).map(|r| (r.kind(), encode_request(r))),
                Ok((k, (_, Encode::Stored { rate: u32::MAX, .. }))) if k == kind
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
            let e = EncodeRequest::from_js(&both).expect_err("refused");
            assert_eq!(
                e.text, "an encode names a stored WAV or two arrays, not both",
                "{kind} with {channel}"
            );
        }
    }
}

/// As `xtask e2e` writes it by hand.
#[wasm_bindgen_test]
fn a_hand_written_request_is_read() {
    match EncodeRequest::from_js(&hand_written_stored_flac()).unwrap() {
        EncodeRequest::Flac {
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
}

#[wasm_bindgen_test]
fn the_other_replies_arrive_intact() {
    for (name, path) in [
        (None, None),
        (Some("bass"), None),
        (Some("bass"), Some("encodes/bass.flac")),
    ] {
        match reply_trip(&EncodeReply::Error {
            of: "flac".into(),
            text: "refused".into(),
            name: name.map(String::from),
            path: path.map(String::from),
        }) {
            EncodeReply::Error {
                of,
                text,
                name: got_name,
                path: got,
            } => {
                assert_eq!((of.as_str(), text.as_str()), ("flac", "refused"));
                assert_eq!((got_name.as_deref(), got.as_deref()), (name, path));
            }
            other => panic!("{other:?}"),
        }
    }
    assert!(matches!(
        reply_trip(&EncodeReply::Alive),
        EncodeReply::Alive
    ));
    match reply_trip(&EncodeReply::Log("l".into())) {
        EncodeReply::Log(text) => assert_eq!(text, "l"),
        other => panic!("{other:?}"),
    }
}

#[wasm_bindgen_test]
fn an_mp3_reply_transfers_its_file() {
    let bytes = Uint8Array::from(&[0xffu8, 0xfb][..]);
    match reply_trip(&EncodeReply::Mp3 {
        name: "bass.mp3".into(),
        file: Encoded::Bytes(bytes.clone()),
    }) {
        EncodeReply::Mp3 {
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
        let got = EncodeReply::from_js(&post(&msg, &transfer)).expect("decodes");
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
        "mp3" => EncodeReply::Mp3 {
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
        let got = EncodeReply::from_js(&from_json(&json)).map(encode_reply);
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
        let e = EncodeReply::from_js(&post(&msg, &transfer)).expect_err("refused");
        assert_eq!(e.text, format!("{kind} message: no file"));
    }
    let mp3 = EncodeReply::Mp3 {
        name: "bass.mp3".into(),
        file: Encoded::Blob(blob(&[1])),
    };
    let (msg, transfer) = mp3.to_js();
    let e = EncodeReply::from_js(&post(&msg, &transfer)).expect_err("refused");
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
        let e = EncodeReply::from_js(&from_json(&json)).expect_err(&json);
        assert_eq!(e.kind, kind, "{json}");
        assert_eq!(e.text, format!("{kind} message: {why}"), "{json}");
    }
    // Nit 1-13 of review round 1 of M8: an MP3 carries bytes, and a FLAC or
    // an ALAC a `Blob`, never the other way round.
    for kind in BLOB_KINDS {
        let with_bytes = from_json(&format!(r#"{{"type": "{kind}", "name": "bass"}}"#));
        let _ = Reflect::set(&with_bytes, &"bytes".into(), &Uint8Array::from(&[1u8][..]));
        let e = EncodeReply::from_js(&with_bytes).expect_err("refused");
        assert_eq!(e.text, format!("{kind} message: no file"));
    }
    let mp3_with_a_blob = from_json(r#"{"type": "mp3", "name": "bass.mp3"}"#);
    let _ = Reflect::set(&mp3_with_a_blob, &"file".into(), &blob(&[1]));
    let e = EncodeReply::from_js(&mp3_with_a_blob).expect_err("refused");
    assert_eq!(e.text, "mp3 message: no bytes");
}

//! A 32-bit float stereo WAV, the form of a tab capture (M1 of
//! `docs/plans/completed/listen-along.md`), decodes bit for bit.  Both the
//! whole-file decode and the block decode of the decode worker are checked,
//! with the final header and with the streaming header.

use anyhow::Result;
use engine::decode::{Decoder, HeadLength, decode_bytes, head_length};
use engine::song::{FrameSink, decode_into};
use engine::wav::{F32_FRAME_BYTES, HEADER_BYTES, header_f32};
use std::io::Cursor;

const RATE: u32 = 44_100;

/// The samples of one channel: the edge values, then 10,000 frames of a
/// sine.
fn samples() -> Vec<f32> {
    let edges = [
        0.0,
        -0.0,
        1.5,
        -1.5,
        1e-30,
        f32::from_bits(1),
        f32::MAX,
        0.25,
    ];
    let sine = (0..10_000).map(|i| (i as f32 * 0.013).sin() * 0.8);
    edges.into_iter().chain(sine).collect()
}

/// A float WAV of `left` and `right`, with a final header or a streaming
/// one.
fn float_wav(left: &[f32], right: &[f32], streaming: bool) -> Vec<u8> {
    let frames = left.len();
    let stated = if streaming { None } else { Some(frames) };
    let mut bytes = Vec::with_capacity(HEADER_BYTES + frames * F32_FRAME_BYTES);
    bytes.extend_from_slice(&header_f32(stated, RATE));
    for (l, r) in left.iter().zip(right) {
        bytes.extend_from_slice(&l.to_le_bytes());
        bytes.extend_from_slice(&r.to_le_bytes());
    }
    bytes
}

fn bits(samples: &[f32]) -> Vec<u32> {
    samples.iter().map(|s| s.to_bits()).collect()
}

/// Keeps every block that `decode_into` gives.
#[derive(Default)]
struct Kept {
    left: Vec<f32>,
    right: Vec<f32>,
}

impl FrameSink for Kept {
    fn put(&mut self, left: &[f32], right: &[f32]) -> Result<()> {
        self.left.extend_from_slice(left);
        self.right.extend_from_slice(right);
        Ok(())
    }
}

fn check_bit_for_bit(streaming: bool) {
    let left = samples();
    let right: Vec<f32> = left.iter().rev().copied().collect();
    let bytes = float_wav(&left, &right, streaming);

    let audio = decode_bytes(bytes.clone(), Some("wav"));
    assert!(audio.is_ok(), "the whole decode: {audio:?}");
    let audio = audio.unwrap();
    assert_eq!(audio.sample_rate, RATE);
    assert_eq!(audio.channels.len(), 2);
    assert_eq!(bits(&audio.channels[0]), bits(&left), "left, whole");
    assert_eq!(bits(&audio.channels[1]), bits(&right), "right, whole");

    let decoder = Decoder::new(Box::new(Cursor::new(bytes)), Some("wav"));
    assert!(decoder.is_ok(), "the block decode opens");
    let mut kept = Kept::default();
    let decoded = decode_into(decoder.unwrap(), &mut kept);
    assert!(decoded.is_ok(), "the block decode: {decoded:?}");
    let decoded = decoded.unwrap();
    assert_eq!(decoded.frames, left.len());
    assert_eq!(decoded.channels, 2);
    assert_eq!(bits(&kept.left), bits(&left), "left, blocks");
    assert_eq!(bits(&kept.right), bits(&right), "right, blocks");
}

#[test]
fn a_float_wav_with_its_final_header_decodes_bit_for_bit() {
    check_bit_for_bit(false);
}

#[test]
fn a_float_wav_with_a_streaming_header_decodes_bit_for_bit() {
    check_bit_for_bit(true);
}

#[test]
fn the_head_states_the_frames_of_a_final_header_only() {
    let left = samples();
    let frames = left.len();
    let final_wav = float_wav(&left, &left, false);
    let streaming_wav = float_wav(&left, &left, true);
    assert_eq!(
        head_length(&final_wav, final_wav.len() as u64),
        HeadLength::Frames(frames as u64)
    );
    assert_eq!(
        head_length(&streaming_wav, streaming_wav.len() as u64),
        HeadLength::UnstatedPcm
    );
}

#[test]
fn the_header_names_two_channels_of_32_bit_float() {
    let header = header_f32(Some(3), RATE);
    let u16_at = |at: usize| u16::from_le_bytes([header[at], header[at + 1]]);
    let u32_at = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
    assert_eq!(&header[0..4], b"RIFF");
    assert_eq!(u32_at(4), 36 + 24);
    assert_eq!(&header[8..16], b"WAVEfmt ");
    assert_eq!(u32_at(16), 16);
    assert_eq!(u16_at(20), 3, "WAVE_FORMAT_IEEE_FLOAT");
    assert_eq!(u16_at(22), 2);
    assert_eq!(u32_at(24), RATE);
    assert_eq!(u32_at(28), RATE * 8);
    assert_eq!(u16_at(32), 8);
    assert_eq!(u16_at(34), 32);
    assert_eq!(&header[36..40], b"data");
    assert_eq!(u32_at(40), 24);
    let streaming = header_f32(None, RATE);
    assert_eq!(&streaming[..4], &header[..4]);
    assert_eq!(&streaming[8..40], &header[8..40]);
    assert_eq!(&streaming[4..8], &u32::MAX.to_le_bytes());
    assert_eq!(&streaming[40..44], &u32::MAX.to_le_bytes());
}

#[test]
fn the_largest_capture_fits_the_header() {
    let most = (engine::decode::MAX_DECODED_BYTES / 8) as usize;
    let header = header_f32(Some(most), RATE);
    let data = u32::from_le_bytes(header[40..44].try_into().unwrap());
    assert_eq!(data as usize, most * F32_FRAME_BYTES);
}

#[test]
#[should_panic(expected = "below u32::MAX")]
fn a_header_past_the_riff_size_panics() {
    let _ = header_f32(Some((u32::MAX as usize - 36) / F32_FRAME_BYTES + 1), RATE);
}

//! Chunked overlap-add over a whole song, ported from
//! `bs_roformer.utils.demix_track` (bs-roformer-infer 0.1.5).
//!
//! The song is reflect-padded by `border = chunk - step` on both sides,
//! cut into chunks every `step = chunk / overlap` samples, and each chunk's
//! output is weighted by a window with linear fades of `chunk / 10` samples
//! (no fade-in on the first chunk, no fade-out on the last), summed, and
//! divided by the summed window.
//!
//! [`Demixer`] is a state machine rather than a loop around a closure, so
//! the caller can run the network asynchronously (a browser cannot block
//! on GPU readback).
//!
//! The demixer does not keep the song.  It reads the frames of each chunk
//! from a [`MixSource`], one span at a time, so its memory does not grow
//! with the song.  A span is at most one chunk of frames, and the
//! demixer reads the reflect padding from it by index.  A whole [`Stereo`]
//! in memory is a source that cannot fail.  The worker reads a mix file
//! in browser storage through a source of its own.
//!
//! [`Demixer::growing`] separates a song whose frames are known only at
//! its end, such as a capture that grows (M2 of
//! `plans/completed/listen-along.md`).  It runs a chunk only when the known
//! frames reach [`Demixer::needs`], and gives the stems of
//! [`Demixer::new`] bit for bit.

use std::convert::Infallible;
use std::ops::Range;

use crate::CHANNELS;

pub type Stereo = [Vec<f32>; CHANNELS];

/// Finished samples of every stem, `start` samples into the song.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub start: usize,
    pub stems: Vec<Stereo>,
}

/// The song that a [`Demixer`] separates, read in spans of frames.
pub trait MixSource {
    type Error;

    /// The frames in the song.
    fn frames(&self) -> usize;

    /// Both channels of the frames `start..end`, with `start < end` and
    /// `end <= self.frames()`.
    fn read(&mut self, start: usize, end: usize) -> Result<Stereo, Self::Error>;
}

/// The whole song in memory: both channels, of the same length.
impl MixSource for Stereo {
    type Error = Infallible;

    fn frames(&self) -> usize {
        assert_eq!(self[0].len(), self[1].len());
        self[0].len()
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "MEM-1: a span is at most one chunk, not the song"
    )]
    fn read(&mut self, start: usize, end: usize) -> Result<Stereo, Infallible> {
        Ok([0, 1].map(|c| self[c][start..end].to_vec()))
    }
}

pub struct Demixer<S: MixSource> {
    chunk: usize,
    step: usize,
    fade: usize,
    border: usize,
    padded: bool,
    /// The song, read one span for each chunk.
    source: S,
    /// The frames of the song: `source.frames()` at the start, or the
    /// frames that [`Self::end`] gave to a growing demixer.  Until then, a
    /// growing demixer reads the known frames from `source.frames()`.
    frames: usize,
    /// Whether the frames of the song are known: from the start, or after
    /// [`Self::end`] of a growing demixer.
    ended: bool,
    /// The end of the frames that the chunks so far read.
    read_to: usize,
    pos: usize,
    window: Vec<f32>,
    /// Running sums from `base` (in padded samples) on: at most one chunk
    /// is kept, since a sample before `pos` gets no further contributions.
    base: usize,
    result: Vec<Stereo>,
    counter: Vec<f32>,
    /// Which stems of the chunk in progress [`Self::accept_stem`] took.
    accepted: Vec<bool>,
}

/// `torch.linspace(start, end, n)` in f32.
fn linspace(start: f32, end: f32, n: usize) -> Vec<f32> {
    if n == 1 {
        return vec![start];
    }
    let step = (end - start) / (n - 1) as f32;
    // torch fills the first half from the start and the second from the end
    (0..n)
        .map(|k| {
            if k < n / 2 {
                start + step * k as f32
            } else {
                end - step * (n - 1 - k) as f32
            }
        })
        .collect()
}

/// Reflect padding on the right to `to` samples, numpy/torch `reflect`
/// mode, in place.  `x` grows within its capacity when it holds `to`.
fn reflect_right_in_place(x: &mut Vec<f32>, to: usize) {
    let n = x.len();
    assert!(
        to - n < n,
        "reflect padding must be shorter than the signal"
    );
    for j in n..to {
        let mirrored = x[2 * (n - 1) - j];
        x.push(mirrored);
    }
}

impl<S: MixSource> Demixer<S> {
    /// `source`: the song.  `stems`: outputs per chunk.
    pub fn new(source: S, chunk: usize, overlap: usize, stems: usize) -> Self {
        let frames = source.frames();
        let step = chunk / overlap;
        let fade = chunk / 10;
        let border = chunk - step;
        let padded = frames > 2 * border && border > 0;
        let mut window = vec![1.0f32; chunk];
        let fade_in = linspace(0.0, 1.0, fade);
        let fade_out = linspace(1.0, 0.0, fade);
        for k in 0..fade {
            window[chunk - fade + k] *= fade_out[k];
        }
        for k in 0..fade {
            window[k] *= fade_in[k];
        }
        Self {
            chunk,
            step,
            fade,
            border,
            padded,
            source,
            frames,
            ended: true,
            read_to: 0,
            pos: 0,
            window,
            base: 0,
            result: (0..stems).map(|_| [Vec::new(), Vec::new()]).collect(),
            counter: Vec::new(),
            accepted: vec![false; stems],
        }
    }

    /// A demixer over a song whose frames are known only at its end: a
    /// capture that grows.  `source.frames()` gives the known frames.  It
    /// always reflect-pads, so [`Self::end`] needs more than `2 * border`
    /// frames, as [`Self::can_grow`] says.  Before the end, the caller runs
    /// a chunk only when the known frames reach [`Self::needs`].  Such a
    /// chunk reads no frame of the right reflection.  So its input, its
    /// length and its weights are those of [`Self::new`] over the whole
    /// song, and the stems are equal bit for bit.
    pub fn growing(source: S, chunk: usize, overlap: usize, stems: usize) -> Self {
        let mut d = Self::new(source, chunk, overlap, stems);
        assert!(
            d.border > 0,
            "a growing demixer needs an overlap of 2 or more"
        );
        d.padded = true;
        d.ended = false;
        d.frames = 0;
        d
    }

    /// Whether a song of `frames` frames can separate on the growing path:
    /// it reflect-pads, as [`Self::new`] does.
    pub fn can_grow(frames: usize, chunk: usize, overlap: usize) -> bool {
        let border = chunk - chunk / overlap;
        border > 0 && frames > 2 * border
    }

    /// The known frames that the next chunk needs, or `None` after
    /// [`Self::end`], and for a demixer of [`Self::new`].
    pub fn needs(&self) -> Option<usize> {
        if self.ended {
            return None;
        }
        Some(self.whole(self.span(self.pos..self.pos + self.chunk)).end)
    }

    /// Gives the frames of a growing song, at its end.  Then the last
    /// chunks run as in [`Self::new`].  It panics if `frames` is less than
    /// the frames that the chunks so far read, or not more than
    /// `2 * border`.
    pub fn end(&mut self, frames: usize) {
        assert!(!self.ended, "the end of the song came twice");
        assert!(
            frames >= self.read_to,
            "the song ends at frame {frames}, before the {} frames that the chunks read",
            self.read_to
        );
        assert!(
            frames > 2 * self.border,
            "a growing song of {frames} frames is not longer than its padding"
        );
        self.frames = frames;
        self.ended = true;
    }

    /// The source of the song.
    pub fn source(&self) -> &S {
        &self.source
    }

    /// The source of the song, to change: the worker grows the known
    /// frames of a growing song, and gets its file again before a read.
    /// The frames of a demixer of [`Self::new`] must not change.
    pub fn source_mut(&mut self) -> &mut S {
        &mut self.source
    }

    /// Length of the (padded) signal the chunks are cut from.  Before the
    /// end of a growing song, it has no end: no chunk is the last, and
    /// `take_ready` has no right edge.
    fn total(&self) -> usize {
        if !self.ended {
            usize::MAX
        } else if self.padded {
            self.frames + 2 * self.border
        } else {
            self.frames
        }
    }

    /// The frame of the song at index `i` of the padded signal: reflect
    /// padding by `border` on both sides, numpy/torch `reflect` mode.
    fn frame(&self, i: usize) -> usize {
        if !self.padded {
            return i;
        }
        let n = self.frames as isize;
        let i = i as isize - self.border as isize;
        let j = if i < 0 {
            -i
        } else if self.ended && i >= n {
            2 * (n - 1) - i
        } else {
            i
        };
        j as usize
    }

    /// The frames of the song that the padded samples `padded` read.
    fn span(&self, padded: Range<usize>) -> Range<usize> {
        let first = self.frame(padded.start);
        let last = self.frame(padded.end - 1);
        let mut lo = first.min(last);
        let mut hi = first.max(last);
        if self.padded {
            // The reflection turns at the song's first and last frames.
            if padded.start < self.border && padded.end > self.border {
                lo = 0;
            }
            let end = self.border + self.frames;
            if self.ended && padded.start < end && padded.end > end {
                hi = self.frames - 1;
            }
        }
        lo..hi + 1
    }

    /// `span`, widened inside the song to a chunk of frames, or to the
    /// whole song if it is shorter.  So each read, the last chunks' too,
    /// takes buffers of the same size, and leaves no new holes in the
    /// heap (M1 of `plans/completed/gpu-speed.md`).  Before the end of a
    /// growing song, it widens to a chunk from the span's start.
    fn whole(&self, span: Range<usize>) -> Range<usize> {
        let want = if self.ended {
            self.chunk.min(self.frames)
        } else {
            self.chunk
        };
        if span.end - span.start >= want {
            return span;
        }
        let start = if self.ended {
            span.start.min(self.frames - want)
        } else {
            span.start
        };
        start..start + want
    }

    /// Samples in each output stem: the song's length.  A growing demixer
    /// knows it only after [`Self::end`].
    pub fn output_len(&self) -> usize {
        self.frames
    }

    /// The chunks of the song.  A growing demixer knows them only after
    /// [`Self::end`].
    pub fn num_chunks(&self) -> usize {
        self.total().div_ceil(self.step)
    }

    /// Index of the next chunk, counting from 0.
    pub fn chunk_index(&self) -> usize {
        self.pos / self.step
    }

    /// The next chunk, padded to `chunk` samples, or `None` when done.  It
    /// reads one span of the song from the source, and gives the source's
    /// error if that read fails.  The span is a chunk of frames, or the
    /// whole song if it is shorter: it holds the frames that the chunk
    /// reads.
    ///
    /// Before the end of a growing song, it reads at most the frames of
    /// [`Self::needs`].  It panics if the source does not hold them yet.
    pub fn next_input(&mut self) -> Result<Option<Stereo>, S::Error> {
        if let Some(need) = self.needs() {
            let known = self.source.frames();
            assert!(
                need <= known,
                "the next chunk needs {need} frames, and the song has {known} so far"
            );
        }
        let total = self.total();
        if self.pos >= total {
            return Ok(None);
        }
        let end = (self.pos + self.chunk).min(total);
        let span = self.whole(self.span(self.pos..end));
        let frames = self.source.read(span.start, span.end)?;
        self.read_to = self.read_to.max(span.end);
        // Each channel is made at the chunk's size and padded in place.
        // So the last chunks, which are shorter, take buffers of the
        // same size as the others, and leave no new holes in the heap.
        let part = |c: usize| {
            let mut x = Vec::with_capacity(self.chunk);
            x.extend((self.pos..end).map(|i| frames[c][self.frame(i) - span.start]));
            if x.len() > self.chunk / 2 + 1 {
                reflect_right_in_place(&mut x, self.chunk);
            } else {
                x.resize(self.chunk, 0.0);
            }
            x
        };
        Ok(Some([part(0), part(1)]))
    }

    /// Adds the network output for the chunk last returned by
    /// [`Self::next_input`]; each stem must have at least as many samples
    /// as the unpadded part of the chunk.  It is [`Self::accept_stem`] for
    /// each stem in turn, then [`Self::end_chunk`].
    pub fn accept(&mut self, out: &[Stereo]) {
        assert_eq!(out.len(), self.result.len());
        for (stem, x) in out.iter().enumerate() {
            self.accept_stem(stem, x);
        }
        self.end_chunk();
    }

    /// The samples of the chunk in progress that its stems add to: the
    /// unpadded part of the chunk.
    fn length(&self) -> usize {
        (self.total() - self.pos).min(self.chunk)
    }

    /// The weight of sample `k` of the chunk in progress: the window, with
    /// no fade-in on the first chunk, else no fade-out on the last.
    fn weight(&self, k: usize) -> f32 {
        if self.pos == 0 {
            if k < self.fade { 1.0 } else { self.window[k] }
        } else if self.pos + self.chunk >= self.total() && k >= self.chunk - self.fade {
            1.0
        } else {
            self.window[k]
        }
    }

    /// Adds stem `stem` of the chunk last returned by [`Self::next_input`],
    /// weighted by the window.  It must have at least as many samples as
    /// the unpadded part of the chunk.  Each stem comes once in a chunk,
    /// in any order; then [`Self::end_chunk`] ends the chunk.
    pub fn accept_stem(&mut self, stem: usize, x: &Stereo) {
        assert!(!self.accepted[stem], "stem {stem} came twice in a chunk");
        self.accepted[stem] = true;
        let length = self.length();
        let off = self.pos - self.base;
        let need = off + length;
        if self.counter.len() < need {
            self.counter.resize(need, 0.0);
            for acc in &mut self.result {
                for ch in acc.iter_mut() {
                    ch.resize(need, 0.0);
                }
            }
        }
        for c in 0..CHANNELS {
            assert!(x[c].len() >= length, "stem shorter than the chunk");
            for k in 0..length {
                let w = self.weight(k);
                self.result[stem][c][off + k] += x[c][k] * w;
            }
        }
    }

    /// Ends the chunk last returned by [`Self::next_input`], after
    /// [`Self::accept_stem`] took each of its stems: it adds the window to
    /// the summed weights and moves on to the next chunk.  So the next
    /// chunk cannot be read before every stem of this one is taken.
    pub fn end_chunk(&mut self) {
        assert!(
            self.accepted.iter().all(|&a| a),
            "a chunk ended before each of its stems came"
        );
        self.accepted.fill(false);
        let length = self.length();
        let off = self.pos - self.base;
        for k in 0..length {
            let w = self.weight(k);
            self.counter[off + k] += w;
        }
        self.pos += self.step;
    }

    /// The samples that no later chunk can change, divided by the summed
    /// window and without the padding, or `None` if there are none yet.
    /// After the last chunk this returns the rest of the song.  Taking
    /// them frees their running sums, so a long song never needs more
    /// than a chunk of them.
    pub fn take_ready(&mut self) -> Option<Segment> {
        let ready = self
            .pos
            .min(self.total())
            .min(self.base + self.counter.len());
        if ready <= self.base {
            return None;
        }
        let n = ready - self.base;
        let (from, to) = if self.padded {
            (self.border, self.total() - self.border)
        } else {
            (0, self.total())
        };
        // The part of [base, ready) inside [from, to), relative to base.
        let lo = from.clamp(self.base, ready) - self.base;
        let hi = to.clamp(self.base, ready) - self.base;
        let counter = &self.counter;
        let stems: Vec<Stereo> = self
            .result
            .iter()
            .map(|stem| {
                [0, 1].map(|c| {
                    (lo..hi)
                        .map(|k| {
                            if counter[k] == 0.0 {
                                0.0
                            } else {
                                stem[c][k] / counter[k]
                            }
                        })
                        .collect()
                })
            })
            .collect();
        let start = (self.base + lo).saturating_sub(from);
        self.counter.drain(..n);
        for acc in &mut self.result {
            for ch in acc.iter_mut() {
                ch.drain(..n);
            }
        }
        self.base = ready;
        (hi > lo).then_some(Segment { start, stems })
    }

    /// Divides by the summed window and strips the padding: every stem
    /// from where [`Self::take_ready`] left off to the end of the song.
    pub fn finish(mut self) -> Vec<Stereo> {
        assert!(self.ended, "a growing song finishes only after its end");
        let mut out: Vec<Stereo> = (0..self.result.len())
            .map(|_| [Vec::new(), Vec::new()])
            .collect();
        self.pos = self.pos.max(self.total());
        while let Some(seg) = self.take_ready() {
            for (o, s) in out.iter_mut().zip(seg.stems) {
                for c in 0..CHANNELS {
                    o[c].extend_from_slice(&s[c]);
                }
            }
        }
        out
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "MEM-1: test code, which does not ship"
)]
mod tests {
    use super::*;

    #[test]
    fn linspace_endpoints_are_exact() {
        let v = linspace(1.0, 0.0, 5);
        assert_eq!(v, vec![1.0, 0.75, 0.5, 0.25, 0.0]);
    }

    #[test]
    fn identity_model_returns_the_mix() {
        let n: usize = 5000;
        let mix: Stereo = [
            (0..n).map(|i| (i as f32 * 0.01).sin()).collect(),
            (0..n).map(|i| i as f32 / n as f32).collect(),
        ];
        let mut d = Demixer::new(mix.clone(), 1000, 2, 1);
        let mut chunks = 0;
        while let Some(x) = d.next_input().unwrap() {
            d.accept(&[x]);
            chunks += 1;
        }
        assert_eq!(chunks, (n + 1000).div_ceil(500));
        let out = d.finish();
        for c in 0..2 {
            assert_eq!(out[0][c].len(), n);
            for k in 0..n {
                assert!(
                    (out[0][c][k] - mix[c][k]).abs() < 1e-5,
                    "channel {c} sample {k}"
                );
            }
        }
    }

    /// Reflect padding on the right, numpy/torch `reflect` mode, into a
    /// new buffer: the padding of the reference.
    fn reflect_right(x: &[f32], to: usize) -> Vec<f32> {
        let n = x.len();
        (0..to)
            .map(|j| if j < n { x[j] } else { x[2 * (n - 1) - j] })
            .collect()
    }

    /// The previous implementation: song-length running sums over a padded
    /// copy of the mix, divided at the end.  The streaming one must match it
    /// exactly.
    fn reference(
        mix: &Stereo,
        chunk: usize,
        overlap: usize,
        model: impl Fn(&Stereo) -> Vec<Stereo>,
    ) -> Vec<Stereo> {
        let step = chunk / overlap;
        let fade = chunk / 10;
        let border = chunk - step;
        let padded = mix[0].len() > 2 * border && border > 0;
        let reflect_both = |x: &[f32], p: usize| -> Vec<f32> {
            let n = x.len() as isize;
            (-(p as isize)..n + p as isize)
                .map(|i| {
                    let j = if i < 0 {
                        -i
                    } else if i >= n {
                        2 * (n - 1) - i
                    } else {
                        i
                    };
                    x[j as usize]
                })
                .collect()
        };
        let mix = if padded {
            [reflect_both(&mix[0], border), reflect_both(&mix[1], border)]
        } else {
            mix.clone()
        };
        let mut window = vec![1.0f32; chunk];
        let fade_in = linspace(0.0, 1.0, fade);
        let fade_out = linspace(1.0, 0.0, fade);
        for k in 0..fade {
            window[chunk - fade + k] *= fade_out[k];
        }
        for k in 0..fade {
            window[k] *= fade_in[k];
        }
        let total = mix[0].len();
        let mut result: Vec<Stereo> = Vec::new();
        let mut counter = vec![0.0f32; total];
        let mut pos = 0;
        while pos < total {
            let end = (pos + chunk).min(total);
            let part = |c: usize| {
                let x = &mix[c][pos..end];
                if x.len() == chunk {
                    x.to_vec()
                } else if x.len() > chunk / 2 + 1 {
                    reflect_right(x, chunk)
                } else {
                    let mut v = x.to_vec();
                    v.resize(chunk, 0.0);
                    v
                }
            };
            let out = model(&[part(0), part(1)]);
            if result.is_empty() {
                result = (0..out.len())
                    .map(|_| [vec![0.0; total], vec![0.0; total]])
                    .collect();
            }
            let length = (total - pos).min(chunk);
            let mut w = window.clone();
            if pos == 0 {
                w[..fade].fill(1.0);
            } else if pos + chunk >= total {
                w[chunk - fade..].fill(1.0);
            }
            for (acc, x) in result.iter_mut().zip(&out) {
                for c in 0..CHANNELS {
                    for k in 0..length {
                        acc[c][pos + k] += x[c][k] * w[k];
                    }
                }
            }
            for k in 0..length {
                counter[pos + k] += w[k];
            }
            pos += step;
        }
        let (from, to) = if padded {
            (border, total - border)
        } else {
            (0, total)
        };
        result
            .into_iter()
            .map(|stem| {
                stem.map(|ch| {
                    (from..to)
                        .map(|k| {
                            if counter[k] == 0.0 {
                                0.0
                            } else {
                                ch[k] / counter[k]
                            }
                        })
                        .collect()
                })
            })
            .collect()
    }

    /// A stand-in network: three stems that differ, nonlinear so a wrong
    /// alignment of chunks shows.
    fn fake(x: &Stereo) -> Vec<Stereo> {
        (0..3)
            .map(|s| {
                [0, 1].map(|c| {
                    x[c].iter()
                        .enumerate()
                        .map(|(k, v)| {
                            (v * (s + 1) as f32).sin() + 0.001 * (k % 7) as f32 * c as f32
                        })
                        .collect()
                })
            })
            .collect()
    }

    fn song(n: usize) -> Stereo {
        [
            (0..n).map(|i| (i as f32 * 0.013).sin() * 0.7).collect(),
            (0..n)
                .map(|i| ((i * 7919) % 1000) as f32 / 1000.0 - 0.5)
                .collect(),
        ]
    }

    /// Short (unpadded), just over two chunks, and long songs; chunk sizes
    /// with and without a remainder; overlaps 1 (no padding), 2 and 4.  In
    /// (15, 10, 2) and (5000, 1000, 2), a chunk starts at `border + n`, one
    /// frame after the right reflection turns at `border + n - 1`.  At
    /// overlap 1, (5000, 1000, 1) and (4950, 1000, 1) end with a chunk
    /// whose unpadded part reaches into its fade-out, which the last chunk
    /// does not apply.
    const STREAM_CASES: &[(usize, usize, usize)] = &[
        (15, 10, 2),
        (700, 1000, 2),
        (1000, 1000, 2),
        (2001, 1000, 2),
        (5000, 1000, 2),
        (5003, 1000, 2),
        (12345, 1000, 4),
        (9999, 640, 2),
        (5003, 1000, 1),
        (5000, 1000, 1),
        (4950, 1000, 1),
    ];

    #[test]
    fn streamed_segments_match_the_whole_song_result_exactly() {
        for &(n, chunk, overlap) in STREAM_CASES {
            let mix = song(n);
            let want = reference(&mix, chunk, overlap, fake);
            let mut d = Demixer::new(mix.clone(), chunk, overlap, 3);
            assert_eq!(d.output_len(), n);
            let mut got: Vec<Stereo> = (0..3).map(|_| [Vec::new(), Vec::new()]).collect();
            let mut held = 0;
            while let Some(x) = d.next_input().unwrap() {
                d.accept(&fake(&x));
                held = held.max(d.counter.len());
                if let Some(seg) = d.take_ready() {
                    assert_eq!(seg.start, got[0][0].len(), "n={n}: segments are contiguous");
                    for (g, s) in got.iter_mut().zip(seg.stems) {
                        for c in 0..2 {
                            g[c].extend_from_slice(&s[c]);
                        }
                    }
                }
            }
            for (g, s) in got.iter_mut().zip(d.finish()) {
                for c in 0..2 {
                    g[c].extend_from_slice(&s[c]);
                }
            }
            assert!(
                held <= chunk,
                "n={n}: kept {held} running sums, over a chunk"
            );
            for (s, (g, w)) in got.iter().zip(&want).enumerate() {
                for c in 0..2 {
                    assert_eq!(g[c].len(), n, "n={n} stem {s} channel {c}");
                    for k in 0..n {
                        assert_eq!(
                            g[c][k].to_bits(),
                            w[c][k].to_bits(),
                            "n={n} chunk={chunk} overlap={overlap} stem {s} channel {c} sample {k}"
                        );
                    }
                }
            }
        }
    }

    /// The running sums of `d`, as bits, to compare them exactly.
    fn sums_of<S: MixSource>(d: &Demixer<S>) -> (usize, Vec<u32>) {
        let bits = d
            .result
            .iter()
            .flat_map(|stem| stem.iter().flatten())
            .chain(&d.counter)
            .map(|v| v.to_bits())
            .collect();
        (d.base, bits)
    }

    /// The bits of each sample of each stem of `seg`.
    fn bits_of(seg: &Option<Segment>) -> Option<(usize, Vec<u32>)> {
        seg.as_ref().map(|seg| {
            let bits = seg
                .stems
                .iter()
                .flat_map(|stem| stem.iter().flatten())
                .map(|v| v.to_bits())
                .collect();
            (seg.start, bits)
        })
    }

    /// `Demixer::accept` as it was before cut 1 of M1: it cloned the window
    /// and set its fades to 1 on the first and the last chunk.  The
    /// reference for `accept_stem` and `end_chunk`.
    fn accept_with_a_window_clone<S: MixSource>(d: &mut Demixer<S>, out: &[Stereo]) {
        assert_eq!(out.len(), d.result.len());
        let total = d.total();
        let i = d.pos;
        let length = (total - i).min(d.chunk);
        let mut window = d.window.clone();
        if i == 0 {
            window[..d.fade].fill(1.0);
        } else if i + d.chunk >= total {
            window[d.chunk - d.fade..].fill(1.0);
        }
        let off = i - d.base;
        let need = off + length;
        if d.counter.len() < need {
            d.counter.resize(need, 0.0);
            for acc in &mut d.result {
                for ch in acc.iter_mut() {
                    ch.resize(need, 0.0);
                }
            }
        }
        for (acc, x) in d.result.iter_mut().zip(out) {
            for c in 0..CHANNELS {
                for k in 0..length {
                    acc[c][off + k] += x[c][k] * window[k];
                }
            }
        }
        for k in 0..length {
            d.counter[off + k] += window[k];
        }
        d.pos += d.step;
    }

    /// Cut 1 of M1 of `plans/completed/gpu-speed.md`: each stem goes to the
    /// demixer as it is made.  `accept_stem` for each stem, then
    /// `end_chunk`, give the sums and the segments of the old `accept`
    /// (`accept_with_a_window_clone`), bit for bit, also at the first and
    /// the last chunk, whose fades are 1.  The stems come in reverse
    /// order, to show that the order does not change a sum.
    #[test]
    fn stems_one_at_a_time_give_the_sums_of_a_whole_chunk_exactly() {
        for &(n, chunk, overlap) in STREAM_CASES {
            let mut whole = Demixer::new(song(n), chunk, overlap, 3);
            let mut each = Demixer::new(song(n), chunk, overlap, 3);
            let mut index = 0;
            while let Some(x) = whole.next_input().unwrap() {
                assert_eq!(each.next_input().unwrap().as_ref(), Some(&x));
                let out = fake(&x);
                accept_with_a_window_clone(&mut whole, &out);
                for (stem, y) in out.iter().enumerate().rev() {
                    each.accept_stem(stem, y);
                }
                each.end_chunk();
                assert_eq!(
                    sums_of(&each),
                    sums_of(&whole),
                    "n={n} chunk={chunk} overlap={overlap}: the sums after chunk {index}"
                );
                assert_eq!(
                    bits_of(&each.take_ready()),
                    bits_of(&whole.take_ready()),
                    "n={n} chunk={chunk} overlap={overlap}: the segment after chunk {index}"
                );
                index += 1;
            }
            assert_eq!(each.next_input().unwrap(), None);
            let bits = |stems: Vec<Stereo>| bits_of(&Some(Segment { start: 0, stems }));
            assert_eq!(bits(each.finish()), bits(whole.finish()), "n={n}: the end");
        }
    }

    /// `accept` and `accept_stem` take stems of the unpadded length of
    /// each chunk, as their docs say: the last chunks' stems may be
    /// shorter than a chunk.  The result is that of whole stems, bit for
    /// bit.
    #[test]
    fn stems_of_the_unpadded_length_are_enough() {
        let mut shorter = 0;
        for &(n, chunk, overlap) in STREAM_CASES {
            let step = chunk / overlap;
            let border = chunk - step;
            let total = if n > 2 * border && border > 0 {
                n + 2 * border
            } else {
                n
            };
            let mut whole = Demixer::new(song(n), chunk, overlap, 3);
            let mut cut = Demixer::new(song(n), chunk, overlap, 3);
            let mut k = 0;
            while let Some(x) = whole.next_input().unwrap() {
                cut.next_input().unwrap();
                let out = fake(&x);
                let unpadded = (total - k * step).min(chunk);
                shorter += usize::from(unpadded < chunk);
                let short: Vec<Stereo> = out
                    .iter()
                    .map(|stem| {
                        stem.clone().map(|mut c| {
                            c.truncate(unpadded);
                            c
                        })
                    })
                    .collect();
                whole.accept(&out);
                if k % 2 == 0 {
                    cut.accept(&short);
                } else {
                    for (stem, y) in short.iter().enumerate() {
                        cut.accept_stem(stem, y);
                    }
                    cut.end_chunk();
                }
                k += 1;
            }
            let bits = |stems: Vec<Stereo>| bits_of(&Some(Segment { start: 0, stems }));
            assert_eq!(
                bits(cut.finish()),
                bits(whole.finish()),
                "n={n} chunk={chunk} overlap={overlap}"
            );
        }
        assert!(shorter > 9, "the cases have short chunks: {shorter}");
    }

    /// The song reflect-padded by `border` on both sides, numpy/torch
    /// `reflect` mode, worked out again.
    fn reflect_both(x: &[f32], border: usize) -> Vec<f32> {
        let last = x.len() as isize - 1;
        (-(border as isize)..x.len() as isize + border as isize)
            .map(|i| x[i.abs().min(2 * last - i) as usize])
            .collect()
    }

    /// Each chunk's input is the padded song at its position, padded on
    /// the right by reflection when more than half of it plus one frame is
    /// song, and with zeros else.  The song lengths put the last chunks at
    /// each length around that boundary.
    #[test]
    fn each_chunk_input_is_the_padded_song_at_its_position() {
        let (chunk, overlap) = (1000, 2);
        let step = chunk / overlap;
        let border = chunk - step;
        let mut paths = [0; 3];
        for n in 2000..2600 {
            let mix = song(n);
            let padded = [0, 1].map(|c| reflect_both(&mix[c], border));
            let total = n + 2 * border;
            let mut d = Demixer::new(mix, chunk, overlap, 1);
            let mut k = 0;
            while let Some(x) = d.next_input().unwrap() {
                let pos = k * step;
                for c in 0..2 {
                    let part = &padded[c][pos..(pos + chunk).min(total)];
                    let len = part.len();
                    let want: Vec<f32> = if len == chunk {
                        paths[0] += 1;
                        part.to_vec()
                    } else if 2 * len > chunk + 2 {
                        paths[1] += 1;
                        (0..chunk)
                            .map(|j| part[if j < len { j } else { 2 * (len - 1) - j }])
                            .collect()
                    } else {
                        paths[2] += 1;
                        (0..chunk)
                            .map(|j| if j < len { part[j] } else { 0.0 })
                            .collect()
                    };
                    assert!(
                        x[c].iter()
                            .zip(&want)
                            .all(|(a, b)| a.to_bits() == b.to_bits()),
                        "n={n}: chunk {k} channel {c}, {len} frames of song"
                    );
                }
                d.accept(&[x]);
                k += 1;
            }
        }
        assert!(
            paths.iter().all(|&p| p > 0),
            "each path is taken: {paths:?}"
        );
    }

    #[test]
    #[should_panic(expected = "reflect padding must be shorter than the signal")]
    fn a_reflection_longer_than_its_signal_is_refused() {
        let mut x = vec![1.0, 2.0, 3.0, 4.0];
        reflect_right_in_place(&mut x, 8);
    }

    #[test]
    #[should_panic(expected = "a chunk ended before each of its stems came")]
    fn a_chunk_cannot_end_before_each_stem_comes() {
        let mut d = Demixer::new(song(5000), 1000, 2, 3);
        let x = d.next_input().unwrap().expect("a chunk");
        let out = fake(&x);
        d.accept_stem(0, &out[0]);
        d.accept_stem(2, &out[2]);
        d.end_chunk();
    }

    #[test]
    #[should_panic(expected = "stem 1 came twice in a chunk")]
    fn a_stem_cannot_come_twice_in_a_chunk() {
        let mut d = Demixer::new(song(5000), 1000, 2, 3);
        let x = d.next_input().unwrap().expect("a chunk");
        let out = fake(&x);
        d.accept_stem(1, &out[1]);
        d.accept_stem(1, &out[1]);
    }

    /// A source that keeps only the song, and records the frames of each
    /// read.  It fails its read number `fail_at` (from 1), if given.
    struct Recorder {
        song: Stereo,
        reads: Vec<(usize, usize)>,
        fail_at: Option<usize>,
    }

    impl MixSource for Recorder {
        type Error = String;

        fn frames(&self) -> usize {
            self.song[0].len()
        }

        fn read(&mut self, start: usize, end: usize) -> Result<Stereo, String> {
            self.reads.push((start, end));
            if self.fail_at == Some(self.reads.len()) {
                return Err(format!("read {} failed", self.reads.len()));
            }
            Ok([0, 1].map(|c| self.song[c][start..end].to_vec()))
        }
    }

    #[test]
    fn a_block_source_gives_the_whole_mix_result_exactly() {
        for &(n, chunk, overlap) in STREAM_CASES {
            let mix = song(n);
            let want = reference(&mix, chunk, overlap, fake);
            let source = Recorder {
                song: mix,
                reads: Vec::new(),
                fail_at: None,
            };
            let mut d = Demixer::new(source, chunk, overlap, 3);
            let chunks = d.num_chunks();
            let mut got: Vec<Stereo> = (0..3).map(|_| [Vec::new(), Vec::new()]).collect();
            while let Some(x) = d.next_input().unwrap() {
                d.accept(&fake(&x));
                if let Some(seg) = d.take_ready() {
                    for (g, s) in got.iter_mut().zip(seg.stems) {
                        for c in 0..2 {
                            g[c].extend_from_slice(&s[c]);
                        }
                    }
                }
            }
            let reads = d.source().reads.clone();
            for (g, s) in got.iter_mut().zip(d.finish()) {
                for c in 0..2 {
                    g[c].extend_from_slice(&s[c]);
                }
            }
            assert_eq!(reads.len(), chunks, "n={n}: one read for each chunk");
            let step = chunk / overlap;
            let border = chunk - step;
            let padded = n > 2 * border && border > 0;
            let total = if padded { n + 2 * border } else { n };
            // The frame of the song at padded index `i`, worked out again.
            let frame = |i: usize| -> usize {
                if !padded {
                    return i;
                }
                let j = i as isize - border as isize;
                let last = n as isize - 1;
                (if j < 0 {
                    -j
                } else if j > last {
                    2 * last - j
                } else {
                    j
                }) as usize
            };
            for (k, &read) in reads.iter().enumerate() {
                let pos = k * step;
                let frames: Vec<usize> = (pos..(pos + chunk).min(total)).map(frame).collect();
                let lo = *frames.iter().min().unwrap();
                let hi = *frames.iter().max().unwrap() + 1;
                assert!(
                    read.0 <= lo && hi <= read.1,
                    "n={n} chunk={chunk} overlap={overlap}: read {k} {read:?} holds the frames {lo}..{hi} that its chunk reads"
                );
                assert_eq!(
                    read.1 - read.0,
                    chunk.min(n),
                    "n={n} chunk={chunk} overlap={overlap}: read {k} {read:?} is a chunk of frames, or the song"
                );
            }
            for &(start, end) in &reads {
                assert!(
                    start < end && end <= n,
                    "n={n}: read {start}..{end} is not inside the song"
                );
                assert!(
                    end - start <= chunk,
                    "n={n}: read {start}..{end} is longer than a chunk"
                );
            }
            for (s, (g, w)) in got.iter().zip(&want).enumerate() {
                for c in 0..2 {
                    assert_eq!(g[c].len(), n, "n={n} stem {s} channel {c}");
                    for k in 0..n {
                        assert_eq!(
                            g[c][k].to_bits(),
                            w[c][k].to_bits(),
                            "n={n} chunk={chunk} overlap={overlap} stem {s} channel {c} sample {k}"
                        );
                    }
                }
            }
        }
    }

    /// M1 of `plans/completed/gpu-speed.md`: each chunk's input has the
    /// chunk's size and capacity, the last chunks' too, so their buffers
    /// leave no new holes in the heap.
    #[test]
    fn each_chunk_input_has_the_capacity_of_a_chunk() {
        for &(n, chunk, overlap) in STREAM_CASES {
            let mut d = Demixer::new(song(n), chunk, overlap, 3);
            while let Some(x) = d.next_input().unwrap() {
                for c in &x {
                    assert_eq!(
                        (c.len(), c.capacity()),
                        (chunk, chunk),
                        "n={n} chunk={chunk} overlap={overlap}: chunk {}",
                        d.chunk_index()
                    );
                }
                d.accept(&fake(&x));
            }
        }
    }

    #[test]
    fn a_failed_read_stops_the_demixer() {
        let source = Recorder {
            song: song(5000),
            reads: Vec::new(),
            fail_at: Some(3),
        };
        let mut d = Demixer::new(source, 1000, 2, 3);
        for _ in 0..2 {
            let x = d.next_input().unwrap().expect("a chunk");
            d.accept(&fake(&x));
        }
        assert_eq!(d.next_input(), Err("read 3 failed".to_string()));
    }

    #[test]
    fn finish_alone_matches_the_whole_song_result_exactly() {
        let mix = song(7777);
        let want = reference(&mix, 1000, 2, fake);
        let mut d = Demixer::new(mix, 1000, 2, 3);
        while let Some(x) = d.next_input().unwrap() {
            d.accept(&fake(&x));
        }
        assert_eq!(d.finish(), want);
    }

    /// A song that grows: `frames()` gives the known frames.  A read past
    /// them is counted, and gives zeros, so a chunk that reads too far
    /// fails an assert, not a panic.
    struct Growing {
        song: Stereo,
        known: usize,
        past: usize,
    }

    impl MixSource for Growing {
        type Error = Infallible;

        fn frames(&self) -> usize {
            self.known
        }

        fn read(&mut self, start: usize, end: usize) -> Result<Stereo, Infallible> {
            self.past += end - end.min(self.known).max(start);
            Ok([0, 1].map(|c| {
                (start..end)
                    .map(|i| if i < self.known { self.song[c][i] } else { 0.0 })
                    .collect()
            }))
        }
    }

    /// The cases of the growing path: each case of `STREAM_CASES` that can
    /// grow, and a chunk with a remainder after the division by 3.
    fn growing_cases() -> Vec<(usize, usize, usize)> {
        let mut cases: Vec<_> = STREAM_CASES
            .iter()
            .copied()
            .filter(|&(n, chunk, overlap)| Demixer::<Stereo>::can_grow(n, chunk, overlap))
            .collect();
        cases.push((5000, 1000, 3));
        cases
    }

    /// The sizes of the blocks that the song grows by, in turn.
    fn growth_patterns(step: usize) -> Vec<Vec<usize>> {
        vec![vec![1], vec![4_410], vec![step], vec![7, 300, step + 3]]
    }

    /// What a growing separation gave.
    struct Grown {
        stems: Vec<Stereo>,
        /// The segments taken before the end.
        early: usize,
        /// The frames read past the known frames.
        past: usize,
        /// The most running sums kept.
        held: usize,
        /// The bits of each chunk's input, in order.
        inputs: Vec<Vec<u32>>,
    }

    /// The bits of both channels of a chunk's input.
    fn input_bits(x: &Stereo) -> Vec<u32> {
        x.iter().flatten().map(|v| v.to_bits()).collect()
    }

    /// The bits of each chunk's input of a padded song, worked out again
    /// as in `each_chunk_input_is_the_padded_song_at_its_position`.
    fn padded_inputs(mix: &Stereo, chunk: usize, overlap: usize) -> Vec<Vec<u32>> {
        let step = chunk / overlap;
        let border = chunk - step;
        let padded = [0, 1].map(|c| reflect_both(&mix[c], border));
        let total = padded[0].len();
        (0..total.div_ceil(step))
            .map(|k| {
                let pos = k * step;
                let x = [0, 1].map(|c| {
                    let part = &padded[c][pos..(pos + chunk).min(total)];
                    let len = part.len();
                    (0..chunk)
                        .map(|j| {
                            if j < len {
                                part[j]
                            } else if 2 * len > chunk + 2 {
                                part[2 * (len - 1) - j]
                            } else {
                                0.0
                            }
                        })
                        .collect()
                });
                input_bits(&x)
            })
            .collect()
    }

    /// Grows a song of `n` frames in blocks of `blocks`, in turn.  After
    /// each block, it runs each chunk that `needs` allows, and takes each
    /// ready segment.  Then `end`, the last chunks and `finish`.
    fn grow(n: usize, chunk: usize, overlap: usize, blocks: &[usize]) -> Grown {
        let source = Growing {
            song: song(n),
            known: 0,
            past: 0,
        };
        let mut d = Demixer::growing(source, chunk, overlap, 3);
        let mut stems: Vec<Stereo> = (0..3).map(|_| [Vec::new(), Vec::new()]).collect();
        let (mut early, mut held) = (0, 0);
        let mut inputs = Vec::new();
        let take = |d: &mut Demixer<Growing>, stems: &mut Vec<Stereo>| {
            let seg = d.take_ready();
            if let Some(seg) = seg {
                assert_eq!(
                    seg.start,
                    stems[0][0].len(),
                    "n={n}: segments are contiguous"
                );
                for (g, s) in stems.iter_mut().zip(seg.stems) {
                    for c in 0..2 {
                        g[c].extend_from_slice(&s[c]);
                    }
                }
                return true;
            }
            false
        };
        let mut b = 0;
        while d.source().known < n {
            let known = (d.source().known + blocks[b % blocks.len()]).min(n);
            b += 1;
            d.source.known = known;
            while d.needs().is_some_and(|need| need <= known) {
                let x = d.next_input().unwrap().expect("a chunk before the end");
                inputs.push(input_bits(&x));
                d.accept(&fake(&x));
                held = held.max(d.counter.len());
                early += usize::from(take(&mut d, &mut stems));
            }
        }
        // A read past the known frames can pass the end, which `end`
        // refuses: so the test of the reads fails on its assert.
        if d.source().past > 0 {
            let past = d.source().past;
            return Grown {
                stems,
                early,
                past,
                held,
                inputs,
            };
        }
        d.end(n);
        assert_eq!(d.needs(), None);
        while let Some(x) = d.next_input().unwrap() {
            inputs.push(input_bits(&x));
            d.accept(&fake(&x));
            held = held.max(d.counter.len());
            take(&mut d, &mut stems);
        }
        let past = d.source().past;
        for (g, s) in stems.iter_mut().zip(d.finish()) {
            for c in 0..2 {
                g[c].extend_from_slice(&s[c]);
            }
        }
        Grown {
            stems,
            early,
            past,
            held,
            inputs,
        }
    }

    /// M2 of `plans/completed/listen-along.md`: for each case that can grow,
    /// and each pattern of growth, the growing demixer gives each stem bit
    /// for bit as `reference` and as `Demixer::new`.  `fake` gives each
    /// output sample from its input sample alone, so the trim hides an
    /// input frame of the right padding.  So the test also compares each
    /// chunk's input with that of `Demixer::new`, bit for bit.
    #[test]
    fn a_growing_song_gives_the_whole_song_result_exactly() {
        for (n, chunk, overlap) in growing_cases() {
            let want = reference(&song(n), chunk, overlap, fake);
            let whole = {
                let mut d = Demixer::new(song(n), chunk, overlap, 3);
                while let Some(x) = d.next_input().unwrap() {
                    d.accept(&fake(&x));
                }
                d.finish()
            };
            let want_inputs = padded_inputs(&song(n), chunk, overlap);
            for blocks in growth_patterns(chunk / overlap) {
                let grown = grow(n, chunk, overlap, &blocks);
                let first_other = (0..want_inputs.len().max(grown.inputs.len()))
                    .find(|&k| want_inputs.get(k) != grown.inputs.get(k));
                assert_eq!(
                    first_other,
                    None,
                    "n={n} chunk={chunk} overlap={overlap} blocks={blocks:?}: the first chunk whose input is not the padded song, of {} and {}",
                    want_inputs.len(),
                    grown.inputs.len()
                );
                let got = grown.stems;
                let bits = |stems: &[Stereo]| {
                    bits_of(&Some(Segment {
                        start: 0,
                        stems: stems.to_vec(),
                    }))
                };
                assert_eq!(
                    bits(&got),
                    bits(&whole),
                    "n={n} chunk={chunk} overlap={overlap} blocks={blocks:?}: as Demixer::new"
                );
                for (s, (g, w)) in got.iter().zip(&want).enumerate() {
                    for c in 0..2 {
                        assert_eq!(g[c].len(), n, "n={n} stem {s} channel {c}");
                        let wrong = (0..n).find(|&k| g[c][k].to_bits() != w[c][k].to_bits());
                        assert_eq!(
                            wrong, None,
                            "n={n} chunk={chunk} overlap={overlap} blocks={blocks:?} stem {s} channel {c}: the first sample that differs from the reference"
                        );
                    }
                }
            }
        }
    }

    /// A song of more than 3 chunks gives a segment before its end.
    #[test]
    fn a_growing_song_gives_segments_before_its_end() {
        let mut long = 0;
        for (n, chunk, overlap) in growing_cases() {
            if Demixer::new(song(n), chunk, overlap, 3).num_chunks() <= 3 {
                continue;
            }
            long += 1;
            for blocks in growth_patterns(chunk / overlap) {
                let early = grow(n, chunk, overlap, &blocks).early;
                assert!(
                    early > 0,
                    "n={n} chunk={chunk} overlap={overlap} blocks={blocks:?}: no segment before the end"
                );
            }
        }
        assert!(long > 3, "the cases have long songs: {long}");
    }

    /// No chunk reads a frame past the known frames.
    #[test]
    fn a_growing_song_is_never_read_past_its_known_frames() {
        for (n, chunk, overlap) in growing_cases() {
            for blocks in growth_patterns(chunk / overlap) {
                let past = grow(n, chunk, overlap, &blocks).past;
                assert_eq!(
                    past, 0,
                    "n={n} chunk={chunk} overlap={overlap} blocks={blocks:?}: frames read past the known frames"
                );
            }
        }
    }

    /// The growing demixer keeps at most a chunk of running sums.
    #[test]
    fn a_growing_song_keeps_at_most_a_chunk_of_sums() {
        for (n, chunk, overlap) in growing_cases() {
            for blocks in growth_patterns(chunk / overlap) {
                let held = grow(n, chunk, overlap, &blocks).held;
                assert!(
                    held <= chunk,
                    "n={n} chunk={chunk} overlap={overlap} blocks={blocks:?}: kept {held} running sums, over a chunk"
                );
            }
        }
    }

    /// `can_grow` is false for overlap 1, and for a song not longer than
    /// its padding.
    #[test]
    fn only_a_song_longer_than_its_padding_can_grow() {
        assert!(!Demixer::<Stereo>::can_grow(100_000, 1000, 1));
        assert!(!Demixer::<Stereo>::can_grow(1000, 1000, 2));
        assert!(Demixer::<Stereo>::can_grow(1001, 1000, 2));
        assert!(!Demixer::<Stereo>::can_grow(1334, 1000, 3));
        assert!(Demixer::<Stereo>::can_grow(1335, 1000, 3));
        let (chunk, overlap) = (crate::CHUNK, crate::OVERLAP);
        let border = chunk - chunk / overlap;
        assert!(!Demixer::<Stereo>::can_grow(2 * border, chunk, overlap));
        assert!(Demixer::<Stereo>::can_grow(2 * border + 1, chunk, overlap));
    }

    #[test]
    #[should_panic(expected = "before the 1000 frames that the chunks read")]
    fn an_end_before_the_frames_read_is_refused() {
        let source = Growing {
            song: song(5000),
            known: 1000,
            past: 0,
        };
        let mut d = Demixer::growing(source, 1000, 2, 3);
        let x = d.next_input().unwrap().expect("a chunk");
        d.accept(&fake(&x));
        d.end(999);
    }

    #[test]
    #[should_panic(expected = "is not longer than its padding")]
    fn an_end_not_longer_than_the_padding_is_refused() {
        let source = Growing {
            song: song(5000),
            known: 0,
            past: 0,
        };
        Demixer::growing(source, 1000, 2, 3).end(1000);
    }
}

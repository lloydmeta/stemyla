//! Browser tests of the separation of a capture that grows (Step 4 of
//! `plans/completed/listen-along-m2.md`), with the fake network.  A test
//! writes the capture file of [`SESSION`] in blocks, as the write worker
//! does, and posts `capture_grow` through the worker's handler after each
//! block, as the page does.

use super::*;
use crate::web::capture::{
    CAPTURE_TRIES, CaptureEntry, KEPT_NOTHING, entry_of, separate_capture, separate_capture_from,
};
use crate::web::mix::Growing;
use std::rc::Rc;
use stem_protocol::CAPTURE_HEAD_BYTES as CAPTURE_HEAD;

#[wasm_bindgen(inline_js = r#"
function split_path(path) {
  const i = path.lastIndexOf("/");
  return [path.slice(0, i), path.slice(i + 1)];
}
async function folder(path, create) {
  let d = await navigator.storage.getDirectory();
  for (const p of path.split("/").filter((s) => s)) d = await d.getDirectoryHandle(p, { create });
  return d;
}
// Writes `bytes` at byte `at` of the file at `path`, with its folders, as
// the write worker writes a block: a sync access handle that it opens,
// writes, flushes and closes.  It does not cut the file.
export async function write_at(path, bytes, at) {
  const [d, n] = split_path(path);
  const fh = await (await folder(d, true)).getFileHandle(n, { create: true });
  const h = await fh.createSyncAccessHandle();
  try { await h.write(bytes, { at }); await h.flush(); } finally { await h.close(); }
}
// Removes the folder at `path` with all it holds: "removed", or the
// error's name and text.
export async function remove_folder(path) {
  const [d, n] = split_path(path);
  try { await (await folder(d, false)).removeEntry(n, { recursive: true }); return "removed"; }
  catch (e) { return `${e.name}: ${e.message}`; }
}
"#)]
extern "C" {
    #[wasm_bindgen(js_name = write_at)]
    async fn write_at_js(path: &str, bytes: &Uint8Array, at: f64);
    async fn remove_folder(path: &str) -> JsValue;
}

/// The capture file of [`SESSION`].
fn capture_file() -> String {
    stem_protocol::capture_path(SESSION)
}

/// Writes `bytes` at byte `at` of the file at `path`.
async fn write_at(path: &str, bytes: &[u8], at: usize) {
    write_at_js(path, &Uint8Array::from(bytes), at as f64).await;
}

/// Frames `from..to` of `mix`, as the bytes of a capture file.
fn frames_bytes(mix: &Stereo, from: usize, to: usize) -> Vec<u8> {
    mix_file(&[mix[0][from..to].to_vec(), mix[1][from..to].to_vec()])
}

/// Bytes that are not a song, from a fixed seed.
fn noise(n: usize) -> Vec<u8> {
    let mut x = 0x2545_f491_u32;
    (0..n)
        .map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 24) as u8
        })
        .collect()
}

/// Posts a `capture_grow` through the worker's handler, as the page does.
async fn grow(capture: u32, session: Option<&str>, frames: usize, end: bool) {
    let (msg, _) = Request::CaptureGrow {
        capture,
        session: session.map(String::from),
        frames,
        end,
    }
    .to_js(&Settings::default());
    handle(msg.into()).await;
}

/// The result of a separation task, when it ends.
type Outcome = Rc<RefCell<Option<Result<(), String>>>>;

/// Starts the separation of `capture` with `network` in a task of its
/// own, as the worker runs each message.  With `turn`, it first waits for
/// its turn, as `handle` does.
fn start<N: Network + 'static>(capture: u32, chunk: usize, network: N, turn: bool) -> Outcome {
    let out: Outcome = Rc::default();
    let put = out.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let _turn = if turn { Some(Held::turn().await) } else { None };
        let r = separate_capture(capture, chunk, 2, |_| network, now_s()).await;
        *put.borrow_mut() = Some(r);
    });
    out
}

/// The result of a separation within `ms`, or `None`.
async fn outcome(out: &Outcome, ms: u32) -> Option<Result<(), String>> {
    for _ in 0..ms / 10 {
        let got = out.borrow().clone();
        if got.is_some() {
            return got;
        }
        sleep(10).await;
    }
    out.borrow().clone()
}

/// The stem files of a separation of `mix` on the stored path.
async fn stored_stems(mix: &Stereo, chunk: usize) -> Vec<Option<Vec<u8>>> {
    fresh().await;
    plant_at(MIX_PATH, &mix_file(mix)).await;
    separate_mix(
        stored_mix(mix[0].len()),
        Some(SESSION),
        chunk,
        2,
        |_| FakeNetwork { fail_at: None },
        now_s(),
    )
    .await
    .expect("separated on the stored path");
    let stems = part_files().await;
    assert!(stems.iter().all(Option::is_some), "six stem files");
    stems
}

/// How a test writes the capture file.
struct Feed {
    capture: u32,
    block: usize,
    /// Bytes that are not a song after each block, which the next block
    /// writes over.
    noise_after: usize,
}

/// What a capture's separation gave.
struct Fed {
    result: Option<Result<(), String>>,
    stems: Vec<Option<Vec<u8>>>,
    /// The replies sent before the end was posted.
    before_end: Vec<String>,
    /// The replies sent after it.
    after_end: Vec<String>,
    /// The count of messages sent, and the known frames, after each
    /// `capture_grow`, the end included.
    grown: Vec<(usize, usize)>,
}

/// Writes `mix` as a capture file in blocks, with a `capture_grow` after
/// each block, while the capture's separation runs.  Then it posts the
/// end, and waits for the separation.
async fn feed(mix: &Stereo, chunk: usize, how: &Feed, network: impl Network + 'static) -> Fed {
    fresh().await;
    let n = mix[0].len();
    write_at(&capture_file(), &[0x5a; CAPTURE_HEAD], 0).await;
    let out = start(how.capture, chunk, network, false);
    let mut known = 0;
    let mut grown = Vec::new();
    let sent_now = || SENT.with_borrow(Vec::len);
    while known < n {
        let to = (known + how.block).min(n);
        let at = CAPTURE_HEAD + 8 * known;
        write_at(&capture_file(), &frames_bytes(mix, known, to), at).await;
        if how.noise_after > 0 {
            write_at(
                &capture_file(),
                &noise(how.noise_after),
                CAPTURE_HEAD + 8 * to,
            )
            .await;
        }
        known = to;
        grow(how.capture, Some(SESSION), known, false).await;
        grown.push((sent_now(), known));
        // The separation runs between the blocks.
        sleep(1).await;
    }
    let before_end = reply_types();
    grow(how.capture, Some(SESSION), n, true).await;
    grown.push((sent_now(), n));
    let result = outcome(&out, 20_000).await;
    let after_end = reply_types()[before_end.len()..].to_vec();
    Fed {
        result,
        stems: part_files().await,
        before_end,
        after_end,
        grown,
    }
}

/// The `frames` and `len` of each `stored` reply since the last [`fresh`],
/// with the known frames of the last `capture_grow` before it, from
/// `grown` of [`Fed`].
fn stored_with_known(grown: &[(usize, usize)]) -> Vec<(usize, usize, usize)> {
    SENT.with_borrow(|s| {
        s.iter()
            .enumerate()
            .filter(|(_, m)| field(m, "type").as_string().as_deref() == Some("stored"))
            .map(|(i, m)| {
                let number = |k: &str| field(m, k).as_f64().unwrap_or(f64::NAN) as usize;
                let known = grown
                    .iter()
                    .filter(|(at, _)| *at <= i)
                    .map(|(_, known)| *known)
                    .max()
                    .unwrap_or(0);
                (number("frames"), number("len"), known)
            })
            .collect()
    })
}

/// A network that waits `ms` for each chunk, then gives the fake stems.
struct SlowNetwork {
    ms: u32,
}

impl Network for SlowNetwork {
    async fn stems(
        &mut self,
        index: usize,
        x: Stereo,
        each: impl FnMut(usize, Stereo),
    ) -> Result<(), String> {
        sleep(self.ms).await;
        FakeNetwork { fail_at: None }.stems(index, x, each).await
    }

    fn so_far(&self) -> String {
        "the slow network".into()
    }

    fn finish(&self) {}
}

/// A capture file grown in blocks gives each stem file of the stored
/// path, byte for byte: a capture of 3 chunks or less, on the whole path
/// after the end, and one of more than 6 chunks, on the growing path.
/// The long one sends `stored` before the end, and `done` only after it.
#[wasm_bindgen_test]
async fn a_capture_grown_in_blocks_gives_the_stems_of_the_stored_path() {
    for (n, capture) in [(1_500, 11), (FAKE_FRAMES, 12)] {
        let mix = mix_of(n);
        let chunks = Demixer::new(mix_of(n), FAKE_CHUNK, 2, STEMS.len()).num_chunks();
        let want = stored_stems(&mix, FAKE_CHUNK).await;
        let how = Feed {
            capture,
            block: 500,
            noise_after: 0,
        };
        let fed = feed(&mix, FAKE_CHUNK, &how, FakeNetwork { fail_at: None }).await;
        assert_eq!(fed.result, Some(Ok(())), "n={n}: the separation ends");
        assert!(
            fed.stems == want,
            "n={n}, {chunks} chunks: the stem files of the stored path"
        );
        let count = |types: &[String], kind: &str| types.iter().filter(|t| *t == kind).count();
        assert_eq!(
            count(&fed.before_end, "done"),
            0,
            "n={n}: no done before the end"
        );
        assert_eq!(
            count(&fed.after_end, "done"),
            1,
            "n={n}: done after the end"
        );
        if chunks > 6 {
            assert!(
                count(&fed.before_end, "stored") > 0,
                "n={n}: stored before the end: {:?}",
                fed.before_end
            );
        } else {
            assert!(chunks <= 3, "n={n}: the short capture has {chunks} chunks");
            assert_eq!(
                count(&fed.before_end, "stored"),
                0,
                "n={n}: the whole path writes nothing before the end"
            );
        }
        // Finding 1-6 of review round 1: `stored_at_done` reads these.
        let stored = stored_with_known(&fed.grown);
        for (frames, len, known) in &stored {
            assert!(
                frames <= len && len <= known,
                "n={n}: a stored reply holds at most its len, and len at most the known frames: {stored:?}"
            );
        }
        assert_eq!(
            stored.last().map(|(frames, len, _)| (*frames, *len)),
            Some((n, n)),
            "n={n}: the last stored reply holds the whole capture"
        );
        let last_progress = sent("progress").last().map(|p| {
            let number = |k: &str| field(p, k).as_f64().unwrap_or(f64::NAN) as usize;
            (number("done"), number("total"))
        });
        assert_eq!(
            last_progress,
            Some((chunks, chunks)),
            "n={n}: the last progress counts the chunks of the whole capture"
        );
        assert_eq!(entry_of(capture), None, "n={n}: the task removed its entry");
    }
    fresh().await;
}

/// Test 5 of M3 of graphs-while-live: the peaks that a capture's
/// separation sends are those of its stem files.  The long captures send
/// `stored` while they grow, with whole columns only.  With a chunk of
/// 2,000, a segment of a growing capture ends inside a column.
#[wasm_bindgen_test]
async fn a_capture_sends_the_peaks_of_its_stem_files() {
    for (n, capture, chunk) in [
        (1_500, 111, FAKE_CHUNK),
        (FAKE_FRAMES, 112, FAKE_CHUNK),
        (FAKE_FRAMES, 113, 2_000),
    ] {
        let when = format!("n={n}, a chunk of {chunk}");
        let how = Feed {
            capture,
            block: 500,
            noise_after: 0,
        };
        let fed = feed(&mix_of(n), chunk, &how, FakeNetwork { fail_at: None }).await;
        assert_eq!(fed.result, Some(Ok(())), "{when}: the separation ends");
        let stored = assert_the_peaks_of(&fed.stems, &when);
        let before_end = fed.before_end.iter().filter(|t| *t == "stored").count();
        assert!(before_end < stored.len(), "{when}: a stored after the end");
        assert_eq!(
            entry_of(capture),
            None,
            "{when}: the task removed its entry"
        );
        if n == FAKE_FRAMES {
            assert!(before_end > 0, "{when}: a stored before the end");
        }
        if chunk == 2_000 {
            assert!(
                stored[..before_end]
                    .iter()
                    .any(|reply| reply.frames % 256 != 0),
                "{when}: a segment of the growing capture ends inside a column"
            );
        }
    }
    fresh().await;
}

/// The worker reads no frame past the known frames: after each block, the
/// file holds bytes that are not a song, and the stems still equal.
#[wasm_bindgen_test]
async fn a_capture_is_never_read_past_its_known_frames() {
    let mix = mix_of(FAKE_FRAMES);
    let want = stored_stems(&mix, FAKE_CHUNK).await;
    let how = Feed {
        capture: 13,
        block: 700,
        noise_after: 8 * 3 * FAKE_CHUNK,
    };
    let fed = feed(&mix, FAKE_CHUNK, &how, FakeNetwork { fail_at: None }).await;
    assert_eq!(fed.result, Some(Ok(())));
    assert!(fed.stems == want, "the stem files of the stored path");
    fresh().await;
}

/// An end that comes while another request holds the turn reaches the
/// worker at once.  The capture's separation, which waits for its turn,
/// then ends with its stems.
#[wasm_bindgen_test]
async fn an_end_before_the_turn_of_the_separation_is_kept() {
    let mix = mix_of(FAKE_FRAMES);
    let want = stored_stems(&mix, FAKE_CHUNK).await;
    fresh().await;
    let mut bytes = vec![0x5a; CAPTURE_HEAD];
    bytes.extend(mix_file(&mix));
    write_at(&capture_file(), &bytes, 0).await;
    // As a queued `init` does.
    let held = Held::turn().await;
    let out = start(21, FAKE_CHUNK, FakeNetwork { fail_at: None }, true);
    let (half, all) = (FAKE_FRAMES / 2, FAKE_FRAMES);
    for (frames, end) in [(half, false), (all, true)] {
        wasm_bindgen_futures::spawn_local(
            async move { grow(21, Some(SESSION), frames, end).await },
        );
    }
    sleep(50).await;
    assert_eq!(
        entry_of(21),
        Some((Some(SESSION.to_string()), all, true, false)),
        "capture_grow waits for no turn"
    );
    assert_eq!(
        outcome(&out, 300).await,
        None,
        "the separation waits for its turn"
    );
    drop(held);
    assert_eq!(outcome(&out, 10_000).await, Some(Ok(())));
    assert!(
        part_files().await == want,
        "the stem files of the stored path"
    );
    assert_eq!(entry_of(21), None, "the task removed its entry");
    fresh().await;
}

/// A grow with no session keeps the session of an earlier one, and a grow
/// (not an end) with fewer frames is refused.  An end with fewer frames
/// cancels.  An end with no session cancels, also after 2 chunks: no stem
/// file stays, and the result is the error of a capture that kept nothing.
/// So does an end with fewer frames than the last grow, while the
/// separation runs.
#[wasm_bindgen_test]
async fn a_grow_keeps_its_session_and_an_end_with_none_cancels() {
    fresh().await;
    {
        let _entry = CaptureEntry(31);
        grow(31, Some(SESSION), 100, false).await;
        grow(31, None, 200, false).await;
        assert_eq!(
            entry_of(31),
            Some((Some(SESSION.to_string()), 200, false, false))
        );
        grow(31, Some(SESSION), 150, false).await;
        assert_eq!(
            entry_of(31).map(|e| e.1),
            Some(200),
            "fewer frames are refused"
        );
        // Finding 2-9 of review round 2: an end with fewer frames is not
        // lost: it cancels.
        grow(31, Some(SESSION), 150, true).await;
        assert_eq!(
            entry_of(31),
            Some((Some(SESSION.to_string()), 200, true, true)),
            "an end with fewer frames cancels"
        );
    }
    assert_eq!(entry_of(31), None);

    let mix = mix_of(FAKE_FRAMES);
    let mut bytes = vec![0x5a; CAPTURE_HEAD];
    bytes.extend(mix_file(&mix));
    write_at(&capture_file(), &bytes, 0).await;
    let out = start(32, FAKE_CHUNK, FakeNetwork { fail_at: None }, false);
    let mut known = 0;
    let chunks_done = || {
        sent("progress")
            .iter()
            .filter_map(|p| field(p, "done").as_f64())
            .fold(0.0, f64::max)
    };
    while chunks_done() < 2.0 && known < FAKE_FRAMES {
        known = (known + 1_000).min(FAKE_FRAMES);
        grow(32, Some(SESSION), known, false).await;
        sleep(5).await;
    }
    assert!(chunks_done() >= 2.0, "2 chunks ran before the end");
    assert!(known < FAKE_FRAMES, "the capture still grows");
    grow(32, None, 0, true).await;
    assert_eq!(outcome(&out, 10_000).await, Some(Err(KEPT_NOTHING.into())));
    assert_eq!(
        part_files().await,
        vec![None; STEMS.len()],
        "no stem file stays"
    );
    assert_eq!(entry_of(32), None, "the task removed its entry");

    // Finding 3-1 of review round 3: an end with fewer frames than the last
    // grow cancels a separation that runs, and wakes it.
    SENT.with_borrow_mut(Vec::clear);
    let out = start(33, FAKE_CHUNK, FakeNetwork { fail_at: None }, false);
    let mut known = 0;
    while chunks_done() < 2.0 && known < FAKE_FRAMES {
        known = (known + 1_000).min(FAKE_FRAMES);
        grow(33, Some(SESSION), known, false).await;
        sleep(5).await;
    }
    assert!(chunks_done() >= 2.0, "2 chunks ran before the end");
    // The separation ran each chunk that it can, and waits for a grow: so
    // only the wake of the end ends it.
    sleep(200).await;
    assert_eq!(outcome(&out, 10).await, None, "the separation waits");
    grow(33, Some(SESSION), known - 500, true).await;
    assert_eq!(
        outcome(&out, 10_000).await,
        Some(Err(KEPT_NOTHING.into())),
        "an end with fewer frames cancels the separation that runs"
    );
    assert_eq!(
        part_files().await,
        vec![None; STEMS.len()],
        "no stem file stays"
    );
    fresh().await;
}

/// A cancel before the first sound: the separation never had a session,
/// so it ends with the error, and makes no stem file.
#[wasm_bindgen_test]
async fn a_cancel_before_the_first_sound_ends_the_separation() {
    fresh().await;
    plant_folder(SESSION).await;
    let out = start(41, FAKE_CHUNK, FakeNetwork { fail_at: None }, false);
    sleep(20).await;
    assert_eq!(outcome(&out, 10).await, None, "it waits for the session");
    grow(41, None, 0, true).await;
    assert_eq!(outcome(&out, 10_000).await, Some(Err(KEPT_NOTHING.into())));
    assert_eq!(
        names_in(&format!("{SESSION}/stems")).await,
        None,
        "no stem file"
    );
    assert_eq!(entry_of(41), None);
    fresh().await;
}

/// `behind` is true when a chunk takes 2 x its step of audio, and false
/// when it takes no time.  The step is 0.2 s (8,820 frames), so the jitter
/// of a timer does not change the result.
#[wasm_bindgen_test]
async fn behind_says_when_a_chunk_takes_longer_than_its_step() {
    let chunk = 17_640;
    let step = chunk / 2;
    let mix = mix_of(6 * step);
    // A number for each capture: a grow after the end of a task is dropped.
    for (capture, ms, want) in [(51, 400, true), (52, 0, false)] {
        fresh().await;
        let mut bytes = vec![0x5a; CAPTURE_HEAD];
        bytes.extend(mix_file(&mix));
        write_at(&capture_file(), &bytes, 0).await;
        let out = start(capture, chunk, SlowNetwork { ms }, false);
        grow(capture, Some(SESSION), 4 * step, false).await;
        until(|| {
            sent("progress")
                .iter()
                .any(|p| field(p, "done").as_f64() >= Some(2.0))
        })
        .await;
        let behind: Vec<bool> = sent("progress")
            .iter()
            .filter(|p| field(p, "done").as_f64() >= Some(1.0))
            .map(|p| field(p, "behind").as_bool() == Some(true))
            .collect();
        grow(capture, Some(SESSION), 6 * step, true).await;
        assert_eq!(outcome(&out, 20_000).await, Some(Ok(())), "{ms} ms a chunk");
        assert!(
            behind.len() >= 2,
            "{ms} ms a chunk: progress before the end"
        );
        assert!(
            behind.iter().all(|&b| b == want),
            "{ms} ms a chunk: behind {behind:?}"
        );
    }
    fresh().await;
}

/// A stem write that browser storage refuses gives `unstored`, and the
/// worker removes its `.part` files.
#[wasm_bindgen_test]
async fn a_refused_stem_write_of_a_capture_is_unstored() {
    fresh().await;
    let mix = mix_of(FAKE_FRAMES);
    let mut bytes = vec![0x5a; CAPTURE_HEAD];
    bytes.extend(mix_file(&mix));
    write_at(&capture_file(), &bytes, 0).await;
    // The six headers, then the first segment's stems: the eighth write
    // is a stem's samples.
    start_sync_spy(8);
    let out = start(61, FAKE_CHUNK, FakeNetwork { fail_at: None }, false);
    for known in [3_000, 6_000] {
        grow(61, Some(SESSION), known, false).await;
        sleep(5).await;
    }
    grow(61, Some(SESSION), FAKE_FRAMES, true).await;
    let result = outcome(&out, 10_000).await;
    let writes = stop_sync_spy();
    assert!(writes.contains("refused"), "a write was refused: {writes}");
    assert_eq!(result, Some(Ok(())), "unstored is not an error");
    assert_eq!(sent("unstored").len(), 1, "{:?}", reply_types());
    assert_eq!(sent("done").len(), 0);
    assert_eq!(
        part_files().await,
        vec![None; STEMS.len()],
        "no .part file stays"
    );
    fresh().await;
}

/// A source of a mix in memory whose reads fail: read `fail_from` (from 1)
/// and the next `fails - 1` reads fail.
struct FailingSource {
    mix: Stereo,
    known: usize,
    reads: Rc<Cell<usize>>,
    reopens: Rc<Cell<usize>>,
    fail_from: usize,
    fails: usize,
}

impl MixSource for FailingSource {
    type Error = String;

    fn frames(&self) -> usize {
        self.known
    }

    fn read(&mut self, start: usize, end: usize) -> Result<Stereo, String> {
        let r = self.reads.get() + 1;
        self.reads.set(r);
        if r >= self.fail_from && r < self.fail_from + self.fails {
            return Err(format!("read {r} failed"));
        }
        self.mix.read(start, end).map_err(|e| match e {})
    }
}

impl Growing for FailingSource {
    async fn reopen(&mut self) -> Result<(), String> {
        self.reopens.set(self.reopens.get() + 1);
        Ok(())
    }

    fn grow(&mut self, known: usize) {
        self.known = known;
    }
}

/// A read that fails once is tried again, with the file got again, and
/// the separation ends.  A read that fails each time gives `unstored`.
#[wasm_bindgen_test]
async fn a_failed_read_of_a_capture_is_tried_again_then_unstored() {
    for (capture, fails, done) in [(71, 1, true), (72, usize::MAX / 2, false)] {
        fresh().await;
        plant_folder(SESSION).await;
        let (reads, reopens) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let source = FailingSource {
            mix: mix_of(FAKE_FRAMES),
            known: 0,
            reads: reads.clone(),
            reopens: reopens.clone(),
            fail_from: 3,
            fails,
        };
        grow(capture, Some(SESSION), FAKE_FRAMES, true).await;
        let result = separate_capture_from(
            capture,
            FAKE_CHUNK,
            2,
            |_| FakeNetwork { fail_at: None },
            now_s(),
            |_| source,
        )
        .await;
        assert_eq!(result, Ok(()), "fails {fails}");
        let chunks = Demixer::new(mix_of(FAKE_FRAMES), FAKE_CHUNK, 2, STEMS.len()).num_chunks();
        if done {
            assert_eq!(sent("done").len(), 1, "{:?}", reply_types());
            assert_eq!(reads.get(), chunks + 1, "one read again");
            assert_eq!(reopens.get(), chunks + 1, "a new file before each read");
        } else {
            assert_eq!(sent("unstored").len(), 1, "{:?}", reply_types());
            assert_eq!(
                reads.get(),
                2 + CAPTURE_TRIES as usize,
                "the tries of one read"
            );
            assert_eq!(part_files().await, vec![None; STEMS.len()]);
        }
    }
    fresh().await;
}

/// M2's rule of a forget (Step 4 of `plans/completed/listen-along-m2.md`, TD-112):
/// a recursive removal of the session folder while `StemWriter` holds a sync
/// access handle on each `.part` file fails with NoModificationAllowedError.
/// It removes nothing: the capture file and each `.part` file stay, and a
/// later write succeeds.  Chrome 158 and Safari 27.2 gave this result.
#[wasm_bindgen_test]
async fn a_removal_of_the_session_while_the_stems_are_written_removes_nothing() {
    fresh().await;
    write_at(&capture_file(), &vec![0x5a; CAPTURE_HEAD + 8 * 1_000], 0).await;
    let mut w = StemWriter::open(SESSION, &STEMS, 1_000)
        .await
        .expect("opened");
    let silent = || [vec![0.25; 100], vec![-0.25; 100]];
    w.put(&Segment {
        start: 0,
        stems: (0..STEMS.len()).map(|_| silent()).collect(),
    })
    .await
    .expect("written");
    let held = w.frames();
    let removed = remove_folder(SESSION).await.as_string().unwrap_or_default();
    let left = (
        names_in(SESSION).await,
        names_in(&format!("{SESSION}/src")).await,
        names_in(&format!("{SESSION}/stems")).await,
        read_at(&capture_file()).await.map(|b| b.len()),
    );
    let put_after = w
        .put(&Segment {
            start: 100,
            stems: (0..STEMS.len()).map(|_| silent()).collect(),
        })
        .await
        .err()
        .map(|e| format!("{e:?}"));
    w.abandon().await;
    let after_abandon = names_in(SESSION).await;
    let line = format!(
        "a removal of the session while the stems are written: {removed}; left: session {:?}, src {:?}, stems {:?}, capture file {:?} bytes; a write after it: {put_after:?}; after the abandon: {after_abandon:?}",
        left.0, left.1, left.2, left.3
    );
    web_sys::console::log_1(&line.clone().into());
    assert_eq!(held, 100, "the handles were held and written");
    assert!(
        removed.starts_with("NoModificationAllowedError"),
        "the removal fails: {line}"
    );
    let parts = STEMS
        .iter()
        .map(|n| format!("{n}.wav.part"))
        .collect::<Vec<_>>();
    let mut sorted = parts.clone();
    sorted.sort();
    assert_eq!(
        left,
        (
            Some("src stems".to_string()),
            Some("0.wav".to_string()),
            Some(sorted.join(" ")),
            Some(CAPTURE_HEAD + 8 * 1_000)
        ),
        "the removal removes nothing: {line}"
    );
    assert_eq!(put_after, None, "a later write succeeds: {line}");
    fresh().await;
}

/// Finding 1-7 of review round 1: an end of 0 frames that names a session
/// is a capture that kept nothing.  The separation ends with the error of
/// a cancel, and leaves no stem file.
#[wasm_bindgen_test]
async fn an_end_of_no_frames_cancels() {
    fresh().await;
    write_at(&capture_file(), &[0x5a; CAPTURE_HEAD], 0).await;
    let out = start(81, FAKE_CHUNK, FakeNetwork { fail_at: None }, false);
    grow(81, Some(SESSION), 0, true).await;
    assert_eq!(outcome(&out, 10_000).await, Some(Err(KEPT_NOTHING.into())));
    assert_eq!(
        names_in(&format!("{SESSION}/stems")).await,
        None,
        "no stem file"
    );
    assert_eq!(sent("done").len(), 0, "{:?}", reply_types());
    fresh().await;
}

/// Finding 1-10 of review round 1: once the task of a capture ended, a
/// later `capture_grow` of it makes no entry again.
#[wasm_bindgen_test]
async fn a_grow_after_the_task_of_its_capture_ended_is_dropped() {
    fresh().await;
    plant_folder(SESSION).await;
    let out = start(91, FAKE_CHUNK, FakeNetwork { fail_at: None }, false);
    grow(91, None, 0, true).await;
    assert_eq!(outcome(&out, 10_000).await, Some(Err(KEPT_NOTHING.into())));
    assert_eq!(entry_of(91), None, "the task removed its entry");
    grow(91, Some(SESSION), 44_100, false).await;
    assert_eq!(entry_of(91), None, "a later grow makes no entry");
    fresh().await;
}

/// Finding 1-11 of review round 1: the log of the network of a capture
/// does not say "0 chunks".
#[wasm_bindgen_test]
fn the_network_of_a_capture_says_that_it_grows() {
    assert_eq!(
        crate::web::separating_text(0),
        "separating a capture that grows"
    );
    assert_eq!(crate::web::separating_text(12), "separating 12 chunks");
}

/// The `done` of each `progress` reply since the last [`fresh`].
fn progress_dones() -> Vec<f64> {
    sent("progress")
        .iter()
        .map(|m| field(m, "done").as_f64().unwrap_or(f64::NAN))
        .collect()
}

/// A network that keeps [`progress_dones`] as chunk 0 starts, then gives
/// the fake stems.
struct RecordingNetwork {
    dones_at_chunk_0: Rc<std::cell::RefCell<Option<Vec<f64>>>>,
}

impl Network for RecordingNetwork {
    async fn stems(
        &mut self,
        index: usize,
        x: Stereo,
        each: impl FnMut(usize, Stereo),
    ) -> Result<(), String> {
        if index == 0 {
            *self.dones_at_chunk_0.borrow_mut() = Some(progress_dones());
        }
        FakeNetwork { fail_at: None }.stems(index, x, each).await
    }

    fn so_far(&self) -> String {
        "the recording network".into()
    }

    fn finish(&self) {}
}

/// Finding 1-3 of review round 1 of M4: the `progress` with `done` 0 of a
/// capture job comes once chunk 0's frames are known, just before chunk 0
/// runs.  The page times chunk 0 from it to `done` 1.  Below that need,
/// the job waits before its growing path starts (`can_grow`).  Chunk 0
/// sees `done` 0 and no other `done` (finding 2-4 of review round 2).
#[wasm_bindgen_test]
async fn done_0_comes_only_once_chunk_0_can_run() {
    let need = Demixer::growing(mix_of(FAKE_FRAMES), FAKE_CHUNK, 2, STEMS.len())
        .needs()
        .expect("the frames of chunk 0");
    let mix = mix_of(FAKE_FRAMES);
    fresh().await;
    write_at(&capture_file(), &[0x5a; CAPTURE_HEAD], 0).await;
    let dones_at_chunk_0 = Rc::new(std::cell::RefCell::new(None));
    let network = RecordingNetwork {
        dones_at_chunk_0: Rc::clone(&dones_at_chunk_0),
    };
    let out = start(101, FAKE_CHUNK, network, false);
    let below = need - 1;
    write_at(&capture_file(), &frames_bytes(&mix, 0, below), CAPTURE_HEAD).await;
    grow(101, Some(SESSION), below, false).await;
    sleep(300).await;
    assert_eq!(
        progress_dones(),
        Vec::<f64>::new(),
        "no progress below the {need} frames of chunk 0: {:?}",
        reply_types()
    );
    write_at(
        &capture_file(),
        &frames_bytes(&mix, below, FAKE_FRAMES),
        CAPTURE_HEAD + 8 * below,
    )
    .await;
    grow(101, Some(SESSION), FAKE_FRAMES, false).await;
    for _ in 0..200 {
        if progress_dones().contains(&1.0) {
            break;
        }
        sleep(10).await;
    }
    let dones = progress_dones();
    assert!(
        dones.starts_with(&[0.0, 1.0]),
        "done 0, then done 1: {dones:?}"
    );
    assert_eq!(
        *dones_at_chunk_0.borrow(),
        Some(vec![0.0]),
        "the dones as chunk 0 runs"
    );
    grow(101, Some(SESSION), FAKE_FRAMES, true).await;
    assert_eq!(outcome(&out, 20_000).await, Some(Ok(())));
    fresh().await;
}

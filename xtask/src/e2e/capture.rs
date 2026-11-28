//! `e2e capture` (M1 of `docs/plans/active/listen-along.md`): "Listen…",
//! "A browser tab", a capture, "Stop listening", and the kept song.
//!
//! A tab capture under WebDriver on macOS raises the system's screen and
//! audio recording prompt, which no automated check may need (TD-109).  So
//! the scenario uses Chrome's fake input device, which plays the `synth`
//! mix that the scenario writes under `<out>` at run time (ASSET-1).  The
//! injected `xtask/e2e/capture_fake.js` makes `getDisplayMedia` give that
//! device's audio track, so the page's capture code runs from the dialog to
//! the open.  A blank second tab is in front while the page listens, as
//! after a real pick, so the app's tab is hidden.
//!
//! The parts, in order, on the same page:
//! 1. The recovery: a capture of about 3 s of sound, then a reload.  No song
//!    shows, and the Storage menu opens the capture with the frames that its
//!    file holds.
//! 2. A capture of about 8 s, then "Stop listening": the song opens with the
//!    frames of the time from its first sound to the stop, and is not
//!    silent.  The Storage menu lists it.
//! 3. The end of sharing: the track ends, as when a shared tab closes; the
//!    capture stops by itself, and the song opens.

use super::{Opts, Page, in_page, number_after, start_server};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The frames that a capture holds before the scenario sees its first
/// sound: the page logs the first sound when the worklet posts its first
/// block, of about 1 s (`app::listen::BLOCK_FRAMES`).
pub(super) const FRAMES_BEFORE_SEEN: f64 = 44_100.0;

/// The most frames by which a capture may differ from the frames of the
/// time that the scenario measures, from the log of the first sound to the
/// stop, and [`FRAMES_BEFORE_SEEN`]: 0.5 s.  The scenario reads the log
/// every 250 ms through WebDriver.  In 5 runs on the M2 Pro, the capture
/// held 1.01 to 1.02 s more than the measured time (Surprises of
/// `plans/active/listen-along-m1.md`).
pub(super) const MOST_FRAMES_OFF: f64 = 0.5 * 44_100.0;

/// Whether `frames` captured are those of `secs` from the log of the first
/// sound, within [`MOST_FRAMES_OFF`].
pub(super) fn frames_match(frames: f64, secs: f64) -> bool {
    (frames - FRAMES_BEFORE_SEEN - secs * 44_100.0).abs() <= MOST_FRAMES_OFF
}

/// The frames of a `listen: capture stopped (...): N frames` line.
pub(super) fn stopped_frames(line: &str) -> Option<f64> {
    number_after(line, "): ")
}

/// The session of a `listen:` line that names one.
pub(super) fn session_of(line: &str) -> Option<String> {
    let rest = &line[line.find("session ")? + "session ".len()..];
    let id: String = rest.chars().take_while(char::is_ascii_digit).collect();
    (!id.is_empty()).then_some(id)
}

/// The capture file of `args[0]`: its bytes, the peak of its samples after
/// the header, whether its session has `meta`, which the Storage menu lists,
/// and the frames of the `decoded` line of `meta`, once the song opened.
const FILE_OF: &str = "const [id] = args;
    const root = await navigator.storage.getDirectory();
    const d = await (await root.getDirectoryHandle('sessions')).getDirectoryHandle(id);
    const f = await (await (await d.getDirectoryHandle('src')).getFileHandle('0.wav')).getFile();
    const samples = new Float32Array(await f.slice(44, 44 + Math.floor((f.size - 44) / 4) * 4).arrayBuffer());
    let peak = 0;
    for (const x of samples) peak = Math.max(peak, Math.abs(x));
    let meta = true;
    let decoded = null;
    try {
      const text = await (await (await d.getFileHandle('meta')).getFile()).text();
      const line = text.split('\\n').find((l) => l.startsWith('decoded\\t'));
      if (line) decoded = Number(line.split('\\t')[1]);
    } catch (_) { meta = false; }
    return { bytes: f.size, peak, meta, decoded };";

/// The `synth` mix as a 16-bit PCM WAV for Chrome's fake input device,
/// written at run time (ASSET-1) in the temporary folder, so the browser
/// reads no file in a folder that macOS guards.  It goes when dropped.
struct SourceWav(PathBuf);

impl SourceWav {
    fn write() -> Result<Self> {
        let wav = std::env::temp_dir().join(format!("stemyla-capture-{}.wav", std::process::id()));
        let mix = crate::synth::generate().mix;
        let bytes = engine::wav::encode_pcm16(&mix.left, &mix.right, crate::synth::SAMPLE_RATE);
        std::fs::write(&wav, bytes).with_context(|| format!("writing {}", wav.display()))?;
        Ok(Self(wav))
    }
}

impl Drop for SourceWav {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Chrome's flags for its fake input device, which plays `wav`.  Audio runs
/// in the browser process: the sandboxed audio service gives silence, since
/// it cannot read the file (Surprises of `plans/active/listen-along-m1.md`).
fn fake_device_args(wav: &Path) -> Vec<String> {
    vec![
        "--autoplay-policy=no-user-gesture-required".into(),
        "--use-fake-device-for-media-stream".into(),
        "--use-fake-ui-for-media-stream".into(),
        "--disable-features=AudioServiceOutOfProcess".into(),
        format!("--use-file-for-fake-audio-capture={}", wav.display()),
    ]
}

/// The app's tab and a blank tab that hides it.
struct Tabs {
    app: String,
    other: String,
}

pub(super) fn run(o: &Opts) -> Result<()> {
    let wav = SourceWav::write()?;
    let base = start_server(&o.dist, vec![], &["console.js", "capture_fake.js"])?;
    let args = fake_device_args(&wav.0);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut p = Page::open(o, base.clone(), &args, "index.html")?;
    p.wait_for(0, 60, "the app to start", |l| l.contains("separator: "))?;
    let tabs = open_other_tab(&mut p, &base)?;
    recovery(o, &mut p, &tabs)?;
    stop_listening(o, &mut p, &tabs)?;
    end_of_sharing(o, &mut p, &tabs)?;
    let errors = p.errors();
    p.check(
        errors.is_empty(),
        &format!("no page errors ({})", errors.len()),
    );
    p.finish()
}

/// Opens a blank second tab, then goes back to the app.
fn open_other_tab(p: &mut Page, base: &str) -> Result<Tabs> {
    let app = p.session.window()?;
    let other = p.session.new_tab()?;
    p.session.switch_to(&other)?;
    p.session.goto(&format!("{base}/__e2e/blank.html"))?;
    p.session.switch_to(&app)?;
    Ok(Tabs { app, other })
}

/// Clicks "Listen…", then "A browser tab", and waits for the first sound.
/// The session that the capture writes.
fn start_capture(o: &Opts, p: &mut Page) -> Result<Option<String>> {
    p.click(o.listen_x, "Listen…")?;
    p.idle(0.5)?;
    let from = p.mark();
    p.click_at(o.tab_x, o.tab_y, "A browser tab")?;
    let picked = p.wait_for(from, 30, "the pick", |l| {
        l.contains("listen: the stream of the pick")
    })?;
    p.check(
        picked
            .as_deref()
            .is_some_and(|l| l.contains("tab: Ready") || l.contains("tab: NotMuted")),
        &format!("the pick gives a stream with sound: {picked:?}"),
    );
    let opened = p.wait_for(from, 30, "the first sound", |l| {
        l.contains("listen: capture file of session")
    })?;
    p.check(
        opened.is_some(),
        "the capture keeps a session at its first sound",
    );
    Ok(opened.as_deref().and_then(session_of))
}

/// Puts the other tab in front for `secs`, as after a real pick, then the
/// app's tab again.
fn listen_behind_another_tab(p: &mut Page, tabs: &Tabs, secs: f64) -> Result<()> {
    p.session.switch_to(&tabs.other)?;
    std::thread::sleep(Duration::from_secs_f64(secs));
    p.session.switch_to(&tabs.app)?;
    p.poll()
}

/// The capture file of `session`, read in the page.
fn file_of(p: &mut Page, session: &str) -> Result<Value> {
    in_page(p, FILE_OF, json!([session]), 60)
}

/// Part 1: a reload during a capture keeps what it wrote, and the Storage
/// menu opens it.
fn recovery(o: &Opts, p: &mut Page, tabs: &Tabs) -> Result<()> {
    let session = start_capture(o, p)?;
    listen_behind_another_tab(p, tabs, 3.0)?;
    p.reload()?;
    let from = p.mark();
    p.wait_for(from, 60, "the app to start again", |l| {
        l.contains("separator: ")
    })?;
    p.idle(2.0)?;
    let restored = p.log[from..].iter().any(|l| l.contains("song: opened"));
    p.check(!restored, "after the reload, no song shows");
    let Some(session) = session else {
        return Ok(());
    };
    let file = file_of(p, &session)?;
    p.note(&format!("the capture file after the reload: {file}"));
    let frames = (file["bytes"].as_f64().unwrap_or(0.0) - 44.0) / 8.0;
    p.check(
        frames > 2.0 * 44_100.0,
        &format!("the reload keeps the frames written before it: {frames}"),
    );
    let from = p.mark();
    p.click(o.storage_x, "Storage")?;
    p.idle(0.5)?;
    p.screenshot("capture_storage")?;
    p.click_at(o.open_x, o.open_y, "Open, of the capture")?;
    // The Storage menu's open logs no frames: the `decoded` line of `meta`
    // gives the song's frames once it opened.
    let current = format!("store: session {session} is current");
    let opened = p.wait_for(from, 60, "the capture to open", |l| l.contains(&current))?;
    p.check(opened.is_some(), "the Storage menu opens the capture");
    let got = file_of(p, &session)?["decoded"].as_f64().unwrap_or(0.0);
    p.check(
        (got - frames).abs() <= 44_100.0,
        &format!("the stored capture opens with its {frames} frames, within a block: {got}"),
    );
    Ok(())
}

/// Part 2: "Stop listening" after about 8 s opens the kept song.
fn stop_listening(o: &Opts, p: &mut Page, tabs: &Tabs) -> Result<()> {
    let session = start_capture(o, p)?;
    let sound = Instant::now();
    listen_behind_another_tab(p, tabs, 8.0)?;
    p.screenshot("capture_listening")?;
    let from = p.mark();
    p.click_at(o.stop_x, o.stop_y, "Stop listening")?;
    let secs = sound.elapsed().as_secs_f64();
    let stopped = p.wait_for(from, 30, "the capture to stop", |l| {
        l.contains("listen: capture stopped (User)")
    })?;
    let frames = stopped.as_deref().and_then(stopped_frames).unwrap_or(0.0);
    p.note(&format!(
        "captured {frames} frames in {secs:.2} s: {:+.2} s",
        (frames - FRAMES_BEFORE_SEEN) / 44_100.0 - secs
    ));
    p.check(
        frames_match(frames, secs),
        &format!("the frames are those of {secs:.2} s, within {MOST_FRAMES_OFF}: {frames}"),
    );
    let kept = p.wait_for(from, 60, "the song to open", |l| {
        l.contains("song kept in browser storage as session")
    })?;
    p.check(kept.is_some(), "the capture opens as a kept song");
    if let Some(session) = session {
        let file = file_of(p, &session)?;
        let peak = file["peak"].as_f64().unwrap_or(0.0);
        p.check(peak > 0.01, &format!("the song is not silent: peak {peak}"));
        p.check(
            file["meta"] == json!(true),
            "the Storage menu lists it: its session has meta",
        );
    }
    Ok(())
}

/// Part 3: the track ends during a capture, as when a shared tab closes;
/// the capture stops by itself, and the song opens.
fn end_of_sharing(o: &Opts, p: &mut Page, tabs: &Tabs) -> Result<()> {
    start_capture(o, p)?;
    listen_behind_another_tab(p, tabs, 2.0)?;
    let from = p.mark();
    let ended = p
        .session
        .execute("return window.__e2e_end_capture();", json!([]))?;
    p.check(ended == json!(true), "the track ends");
    let stopped = p.wait_for(from, 30, "the capture to stop", |l| {
        l.contains("listen: capture stopped (Ended)")
    })?;
    p.check(stopped.is_some(), "the end of sharing stops the capture");
    let kept = p.wait_for(from, 60, "the song to open", |l| {
        l.contains("song kept in browser storage as session")
    })?;
    p.check(kept.is_some(), "the capture opens after the end of sharing");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_of_a_capture_match_its_time_within_the_tolerance() {
        let seen = 8.0 * 44_100.0 + FRAMES_BEFORE_SEEN;
        assert!(frames_match(seen, 8.0));
        assert!(frames_match(seen + MOST_FRAMES_OFF, 8.0));
        assert!(frames_match(seen - MOST_FRAMES_OFF, 8.0));
        assert!(!frames_match(seen + MOST_FRAMES_OFF + 1.0, 8.0));
        assert!(!frames_match(8.0 * 44_100.0 - MOST_FRAMES_OFF, 8.0));
        assert!(!frames_match(0.0, 8.0));
    }

    #[test]
    fn the_lines_of_the_page_are_read() {
        let stopped = "[9.1s] console.info: [app::listen::web] app/src/listen/web.rs:530: \
             listen: capture stopped (User): 352800 frames in session 1795841678760";
        assert_eq!(stopped_frames(stopped), Some(352_800.0));
        assert_eq!(session_of(stopped).as_deref(), Some("1795841678760"));
        let opened = "[5.1s] console.info: listen: capture file of session 17958 opened";
        assert_eq!(session_of(opened).as_deref(), Some("17958"));
        assert_eq!(session_of("listen: capture started"), None);
    }
}

//! `e2e capture` (M1 of `docs/plans/completed/listen-along.md`): "Listen…",
//! "A browser tab", a capture, "Stop listening", and the kept song.
//!
//! The scenario writes the `synth` mix as a WAV in the temporary folder at
//! run time (ASSET-1).  It has two routes ([`Route`]):
//! * The tab route, off macOS only: a second tab plays the mix from
//!   `xtask/e2e/capture_source.html`, and Chrome's flag
//!   `--auto-select-tab-capture-source-by-title` picks it, with its sound.
//!   So the page's whole tab route runs, `getDisplayMedia` too.
//! * The fake route: Chrome's fake input device plays the mix, and the
//!   injected `xtask/e2e/capture_fake.js` makes `getDisplayMedia` give that
//!   device's audio track.  So the page's capture code runs from the dialog
//!   to the open.  A blank second tab hides the app's tab while it listens.
//!
//! On macOS, a tab capture under WebDriver raises the system's screen and
//! audio recording prompt, which no automated check may need, so the
//! scenario takes the fake route there (TD-109).  Elsewhere it tries the tab
//! route first, and takes the fake route, with the reason in its log, when
//! the pick gives no sound.  The log names the route that ran, and the
//! tab route's page then keeps its own log, `capture-tab-route.log`.  With
//! `STEMYLA_REQUIRE=tab-capture`, as on CI's Chrome step, a run that does not
//! take the tab route fails.  The source tab loads again before each pick.
//!
//! The parts, in order, on the same page:
//! 1. The recovery: a capture of about 3 s of sound, then a reload.  No song
//!    shows, and the Storage menu opens the capture with the frames that its
//!    file holds.
//! 2. A capture of about 8 s, then "Stop listening": the song opens with the
//!    frames of the time from its first sound to the stop, and is not
//!    silent.  The page's WebAssembly memory does not grow with the capture
//!    (MEM-4).
//! 3. The end of sharing: the source tab closes (tab route), or the track
//!    ends (fake route); the capture stops by itself, and the song opens.
//!
//! While the page listens, the other tab is in front, and the page's tab
//! must be hidden: at the start of the window, as after the pick of the tab
//! route, or by a change that `xtask/e2e/visibility.js` logs.

use super::save::WASM_MEMORY;
use super::{Opts, Page, in_page, number_after, start_server};
use anyhow::{Context, Result};
use engine::source::BLOCK_FRAMES;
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
/// every 250 ms through WebDriver.  In 3 runs on the M2 Pro, the capture
/// held 0.24 to 0.25 s more than that (Surprises of
/// `plans/completed/listen-along-m1.md`).
pub(super) const MOST_FRAMES_OFF: f64 = 0.5 * 44_100.0;

/// The most growth of the page's WebAssembly memory from the first sound
/// of an 8 s capture to its stop: 1 MiB (MEM-4).  In the runs of the M1
/// plan's Surprises, it grew by 0 bytes.  A page that kept each block grew
/// from 15,466,496 to 24,051,712 bytes, and failed the check, twice.
pub(super) const MOST_WASM_GROWTH: f64 = 1_048_576.0;

/// The title of the source tab of the tab route, which Chrome's flag picks.
const SOURCE_TITLE: &str = "stemyla-capture-source";

/// Whether `frames` captured are those of `secs` from the log of the first
/// sound, within [`MOST_FRAMES_OFF`].
pub(super) fn frames_match(frames: f64, secs: f64) -> bool {
    (frames - FRAMES_BEFORE_SEEN - secs * 44_100.0).abs() <= MOST_FRAMES_OFF
}

/// The frames of a 32-bit float stereo WAV of `bytes` bytes.
pub(super) fn file_frames(bytes: f64) -> f64 {
    (bytes - 44.0) / 8.0
}

/// Whether a reload after about 3 s of sound kept at least 2 s.
pub(super) fn reload_kept_enough(frames: f64) -> bool {
    frames > 2.0 * 44_100.0
}

/// Whether the song that opened has the frames of its file, within one
/// block of the worklet.
pub(super) fn opened_within_a_block(got: f64, frames: f64) -> bool {
    (got - frames).abs() <= 44_100.0
}

/// Whether a song with this peak is not silent.
pub(super) fn not_silent(peak: f64) -> bool {
    peak > 0.01
}

/// Whether the page's WebAssembly memory stayed within
/// [`MOST_WASM_GROWTH`] from `before` to `after`.
pub(super) fn memory_flat(before: f64, after: f64) -> bool {
    after - before <= MOST_WASM_GROWTH
}

/// Whether the pick's line says that the stream has an audio track.
pub(super) fn pick_has_sound(line: Option<&str>) -> bool {
    line.is_some_and(|l| l.contains("tab: Ready") || l.contains("tab: NotMuted"))
}

/// Whether the scenario tries the tab route first: never on macOS, where
/// it raises a prompt of the system (TD-109).
pub(super) fn tries_the_tab_route(on_macos: bool) -> bool {
    !on_macos
}

/// The words of `STEMYLA_REQUIRE`, as `test_support` has them.  The
/// scenarios of `xtask` are not tests, so they cannot call `test_support`,
/// a dev-dependency only (LAYER-1); a test checks that the words agree.
pub(super) const REQUIRE_WORDS: [&str; 6] =
    ["gpu", "timestamps", "f16", "fixtures", "aac", "tab-capture"];

/// Whether the value of `STEMYLA_REQUIRE` has `tab-capture`, which makes a
/// run that does not take the tab route fail (TD-109).  An unknown word is
/// an error, so a typo cannot turn the check off.
pub(super) fn requires_tab_capture(list: Option<&str>) -> std::result::Result<bool, String> {
    let Some(list) = list else {
        return Ok(false);
    };
    let mut tab = false;
    for word in list
        .split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty())
    {
        if !REQUIRE_WORDS.contains(&word) {
            return Err(format!(
                "VERIFY-1: {REQUIRE} has the unknown word \"{word}\".  Fix: use only {}, separated by commas.",
                REQUIRE_WORDS.join(", ")
            ));
        }
        tab = tab || word == "tab-capture";
    }
    Ok(tab)
}

/// After the tab route did not run, for `why`: the note of the fake route,
/// or, when `tab-capture` is required, the error that fails the run.
pub(super) fn fallback(why: &str, required: bool) -> std::result::Result<String, String> {
    if required {
        Err(format!(
            "VERIFY-1: {REQUIRE} has tab-capture, but the tab route did not run: {why}.  Fix: run it off macOS, in a Chrome that picks a tab with its sound, or remove tab-capture from {REQUIRE} (TD-109)."
        ))
    } else {
        Ok(format!("capture: {why}"))
    }
}

/// The page of the source tab, which loads again before each pick: on the
/// tab route only.
pub(super) fn source_url(route: Route, url: String) -> Option<String> {
    (route == Route::Tab).then_some(url)
}

/// Whether `line` ends the wait for a pick: its stream, or why it failed.
pub(super) fn ends_the_pick(line: &str) -> bool {
    line.contains("listen: the stream of the pick")
        || line.contains("listen: the pick failed")
        || line.contains("listen: the capture could not start")
}

/// Whether the page's tab was hidden in a window that started with the
/// page in `state_at_start`, and logged `lines`: the pick of the tab route
/// can hide it before the window starts.
pub(super) fn hidden_in_window(state_at_start: Option<&str>, lines: &[String]) -> bool {
    state_at_start == Some("hidden")
        || lines
            .iter()
            .any(|line| line.contains("e2e: visibility hidden"))
}

/// Whether a reply of the page is `true`.
pub(super) fn is_true(reply: &Value) -> bool {
    *reply == json!(true)
}

/// The bytes of a reply of `WASM_MEMORY`; NaN for any other reply, so no
/// bound holds.
pub(super) fn memory_of(reply: &Value) -> f64 {
    reply.as_f64().unwrap_or(f64::NAN)
}

/// The frames of a `listen: capture stopped (...): N frames` line.
pub(super) fn stopped_frames(line: &str) -> Option<f64> {
    number_after(line, "): ")
}

/// The columns, the frames of a column and the frames of a `listen: the
/// original lane has C columns of F frames, N frames` line.
pub(super) fn original_wave_of(line: &str) -> Option<(f64, f64, f64)> {
    Some((
        number_after(line, "the original lane has ")?,
        number_after(line, " columns of ")?,
        number_after(line, " frames, ")?,
    ))
}

/// Whether `line`, the page's line of the wave of the original lane at
/// the stop, is the waveform of a kept song of `kept_frames` frames.  The
/// wave has 1 to 4,096 columns of 256 frames times a power of two.  It
/// ends in its columns, and at most at the kept frames.  It lacks less
/// than one column of the kept song.
pub(super) fn original_wave_ok(
    line: Option<&str>,
    kept_frames: f64,
) -> std::result::Result<(), String> {
    let line = line.ok_or("the page logged no line of the original lane")?;
    let (columns, column_frames, frames) =
        original_wave_of(line).ok_or_else(|| format!("the line lacks a number: {line}"))?;
    let doublings = column_frames / stem_protocol::PEAK_COLUMN_FRAMES as f64;
    let rules = [
        ((1.0..=4_096.0).contains(&columns), "1 to 4,096 columns"),
        (
            doublings >= 1.0 && doublings.log2().fract() == 0.0,
            "columns of 256 frames times a power of two",
        ),
        (frames <= columns * column_frames, "frames in the columns"),
        (frames <= kept_frames, "at most the kept frames"),
        (
            kept_frames - frames < column_frames,
            "less than one column of the kept song lacks",
        ),
    ];
    match rules.iter().find(|(holds, _)| !holds) {
        Some((_, rule)) => Err(format!(
            "not {rule}: {columns} columns of {column_frames} frames, {frames} frames, \
             {kept_frames} kept frames"
        )),
        None => Ok(()),
    }
}

/// The numbers of a `the stem lanes at N stored frames have columns of F
/// frames: bass C (peak P), ...` line.  The link of a growing song logs it
/// after "listen: ", and the separator logs the line of a normal
/// separation after "separator: " (M5 of graphs-while-live).
#[derive(Debug, PartialEq)]
pub(super) struct StemLanes {
    stored: f64,
    column_frames: f64,
    /// The columns and the peak of each stem of `STEMS`.
    stems: Vec<(f64, f64)>,
}

/// The numbers of the page's line of the stem lanes, after any prefix.
/// `None` for a line that lacks a number, or a stem of `STEMS` in its
/// place.
pub(super) fn stem_waves_of(line: &str) -> Option<StemLanes> {
    let key = "the stem lanes at ";
    let line = &line[line.find(key)?..];
    let stored = number_after(line, key)?;
    let column_frames = number_after(line, " stored frames have columns of ")?;
    let (_, lanes) = line.split_once(" frames: ")?;
    let lanes: Vec<&str> = lanes.split(", ").collect();
    if lanes.len() != stem_protocol::STEMS.len() {
        return None;
    }
    let stems = stem_protocol::STEMS
        .iter()
        .zip(lanes)
        .map(|(name, lane)| {
            let key = format!("{name} ");
            let numbers = lane.strip_prefix(&key)?;
            Some((number_after(lane, &key)?, number_after(numbers, " (peak ")?))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(StemLanes {
        stored,
        column_frames,
        stems,
    })
}

/// Whether `line`, the page's line of the stem lanes after a `stored`, is
/// the waveforms of the stored frames.  It reads one line, so the order
/// of the page's lines does not matter.  Each stem has the same count of
/// columns, 1 to 4,096, of 256 frames times a power of two.  The columns
/// pass the stored frames by less than 256 frames: the short last column.
/// They lack less than one column of the stored frames.  Each peak is
/// from 0 to 1, and at least one is above 0.  No peak passes 1: the
/// worker makes the peaks from the 16-bit values of the stem files.
pub(super) fn stem_waves_ok(line: &str) -> std::result::Result<(), String> {
    let StemLanes {
        stored,
        column_frames,
        stems,
    } = stem_waves_of(line).ok_or_else(|| format!("the line lacks a stem or a number: {line}"))?;
    let (columns, _) = stems[0];
    let held = columns * column_frames;
    let first = stem_protocol::PEAK_COLUMN_FRAMES as f64;
    let doublings = column_frames / first;
    let rules = [
        (
            doublings >= 1.0 && doublings.log2().fract() == 0.0,
            "columns of 256 frames times a power of two",
        ),
        (
            stems.iter().all(|(count, _)| *count == columns),
            "the same count of columns in each stem",
        ),
        ((1.0..=4_096.0).contains(&columns), "1 to 4,096 columns"),
        (
            held < stored + first,
            "columns that pass the stored frames by less than 256 frames",
        ),
        (
            stored - held < column_frames,
            "less than one column of the stored frames lacks",
        ),
        (
            stems.iter().all(|(_, peak)| (0.0..=1.0).contains(peak)),
            "each peak from 0 to 1",
        ),
        (stems.iter().any(|(_, peak)| *peak > 0.0), "a peak above 0"),
    ];
    match rules.iter().find(|(holds, _)| !holds) {
        Some((_, rule)) => Err(format!("not {rule}: {line}")),
        None => Ok(()),
    }
}

/// The session of a line that names one.
pub(super) fn session_of(line: &str) -> Option<String> {
    let rest = &line[line.find("session ")? + "session ".len()..];
    let id: String = rest.chars().take_while(char::is_ascii_digit).collect();
    (!id.is_empty()).then_some(id)
}

/// The line that says that the song of `session` opened as a kept song.
pub(super) fn kept_line(session: &str) -> String {
    format!("song kept in browser storage as session {session}")
}

/// The capture file of `args[0]`: its bytes, the peak of its samples after
/// the header, whether its session has `meta`, and the frames of the
/// `decoded` line of `meta`, once the song opened.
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

/// A folder in the temporary folder that holds the `synth` mix as a 16-bit
/// PCM WAV, `mix.wav`, written at run time (ASSET-1).  So the browser reads
/// no file in a folder that macOS guards.  It goes when dropped.
pub(super) struct SourceWav(PathBuf);

impl SourceWav {
    pub(super) fn write() -> Result<Self> {
        let dir = std::env::temp_dir().join(format!("stemyla-capture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).with_context(|| format!("making {}", dir.display()))?;
        let source = Self(dir);
        let mix = crate::synth::generate().mix;
        let bytes = engine::wav::encode_pcm16(&mix.left, &mix.right, crate::synth::SAMPLE_RATE);
        let wav = source.wav();
        std::fs::write(&wav, bytes).with_context(|| format!("writing {}", wav.display()))?;
        Ok(source)
    }

    /// The `synth` mix repeated for `minutes` (`long_song`), as `mix.wav`.
    pub(super) fn long(minutes: u32) -> Result<Self> {
        let dir = std::env::temp_dir().join(format!(
            "stemyla-capture-{minutes}-min-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).with_context(|| format!("making {}", dir.display()))?;
        let source = Self(dir);
        let song = super::long_song(source.dir(), minutes)?;
        std::fs::rename(song.join("song.wav"), source.wav())?;
        std::fs::remove_dir(&song)?;
        Ok(source)
    }

    /// The folder.
    pub(super) fn dir(&self) -> &Path {
        &self.0
    }

    /// The WAV file.
    pub(super) fn wav(&self) -> PathBuf {
        self.0.join("mix.wav")
    }
}

impl Drop for SourceWav {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Chrome's flags for its fake input device, which plays `wav`.  Audio runs
/// in the browser process: the sandboxed audio service gives silence, since
/// it cannot read the file (Surprises of `plans/completed/listen-along-m1.md`).
pub(super) fn fake_device_args(wav: &Path) -> Vec<String> {
    vec![
        "--autoplay-policy=no-user-gesture-required".into(),
        "--use-fake-device-for-media-stream".into(),
        "--use-fake-ui-for-media-stream".into(),
        "--disable-features=AudioServiceOutOfProcess".into(),
        format!("--use-file-for-fake-audio-capture={}", wav.display()),
    ]
}

/// Chrome's flags for the tab route: it picks the source tab by its title.
pub(super) fn tab_route_args() -> Vec<String> {
    vec![
        "--autoplay-policy=no-user-gesture-required".into(),
        format!("--auto-select-tab-capture-source-by-title={SOURCE_TITLE}"),
    ]
}

/// The route of a run: what gives the page its stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    /// A real tab, which Chrome picks by its title.
    Tab,
    /// Chrome's fake input device, through the replaced `getDisplayMedia`.
    Fake,
}

/// The app's tab and the tab in front while the page listens: the source
/// tab of the tab route, with its page, or a blank tab.
struct Tabs {
    app: String,
    other: String,
    /// The page of the source tab, which loads again before each pick.
    source_url: Option<String>,
}

/// The page, its tabs and the session of the first capture of the tab
/// route; or why the tab route did not run.
type TabRoute = std::result::Result<(Page, Tabs, Option<String>), String>;

pub(super) fn run(o: &Opts) -> Result<()> {
    let required =
        requires_tab_capture(std::env::var(REQUIRE).ok().as_deref()).map_err(anyhow::Error::msg)?;
    let source = SourceWav::write()?;
    let on_macos = cfg!(target_os = "macos");
    let tab: TabRoute = if tries_the_tab_route(on_macos) {
        try_the_tab_route(o, &source)?
    } else {
        Err("macOS takes the fake route, since the tab route raises a prompt of the system".into())
    };
    let (mut p, tabs, route, session) = match tab {
        Ok((p, tabs, session)) => (p, tabs, Route::Tab, session),
        Err(why) => {
            let note = fallback(&why, required).map_err(anyhow::Error::msg)?;
            let (mut p, tabs) = open(o, &source, Route::Fake)?;
            p.note(&note);
            let session = start_capture(o, &mut p, &tabs)?;
            (p, tabs, Route::Fake, session)
        }
    };
    p.note(&format!("capture: the {route:?} route runs"));
    recovery(o, &mut p, &tabs, session)?;
    stop_listening(o, &mut p, &tabs)?;
    end_of_sharing(o, &mut p, &tabs, route)?;
    let errors = p.errors();
    p.check(
        errors.is_empty(),
        &format!("no page errors ({})", errors.len()),
    );
    p.finish()
}

/// The environment variable of `test_support`'s needs.
const REQUIRE: &str = "STEMYLA_REQUIRE";

/// Opens the app for `route`, and the other tab, then goes back to the
/// app.
fn open(o: &Opts, source: &SourceWav, route: Route) -> Result<(Page, Tabs)> {
    let (mounts, inject, args, other) = match route {
        Route::Tab => (
            vec![("/source/".into(), source.dir().to_path_buf())],
            vec!["console.js", "visibility.js"],
            tab_route_args(),
            "capture_source.html",
        ),
        Route::Fake => (
            vec![],
            vec!["console.js", "visibility.js", "capture_fake.js"],
            fake_device_args(&source.wav()),
            "blank.html",
        ),
    };
    let base = start_server(&o.dist, mounts, &inject)?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut p = Page::open(o, base.clone(), &args, "index.html")?;
    p.wait_for(0, 60, "the app to start", |l| l.contains("separator: "))?;
    let app = p.session.window()?;
    let tab = p.session.new_tab()?;
    let url = format!("{base}/__e2e/{other}");
    p.session.switch_to(&tab)?;
    p.session.goto(&url)?;
    p.session.switch_to(&app)?;
    let source_url = source_url(route, url);
    Ok((
        p,
        Tabs {
            app,
            other: tab,
            source_url,
        },
    ))
}

/// The tab route's first capture, when the pick gives sound.  Else the
/// reason; the page then ends, and its log is `capture-tab-route.log`.
fn try_the_tab_route(o: &Opts, source: &SourceWav) -> Result<TabRoute> {
    let (mut p, tabs) = open(o, source, Route::Tab)?;
    let (from, picked) = pick(o, &mut p, &tabs)?;
    let why = if pick_has_sound(picked.as_deref()) {
        let opened = p.wait_for(from, 30, "the first sound", |l| {
            l.contains("listen: capture file of session")
        })?;
        match opened {
            Some(opened) => return Ok(Ok((p, tabs, session_of(&opened)))),
            None => "the tab route gave no first sound".to_string(),
        }
    } else {
        format!("the tab route gave no sound ({picked:?})")
    };
    p.note(&format!("capture: {why}, so the fake route runs"));
    p.scenario = "capture-tab-route".into();
    Ok(Err(why))
}

/// Loads the source tab again, if any, then clicks "Listen…" and "A browser
/// tab".  The log position of the click, and the line of the pick: its
/// stream, or why it failed.
fn pick(o: &Opts, p: &mut Page, tabs: &Tabs) -> Result<(usize, Option<String>)> {
    if let Some(url) = &tabs.source_url {
        p.session.switch_to(&tabs.other)?;
        p.session.goto(url)?;
        p.session.switch_to(&tabs.app)?;
    }
    p.click(o.listen_x, "Listen…")?;
    p.idle(0.5)?;
    let from = p.mark();
    p.click_at(o.tab_x, o.tab_y, "A browser tab")?;
    let picked = p.wait_for(from, 30, "the pick", ends_the_pick)?;
    Ok((from, picked))
}

/// The pick, then the first sound.  The session that the capture writes.
fn start_capture(o: &Opts, p: &mut Page, tabs: &Tabs) -> Result<Option<String>> {
    let (from, picked) = pick(o, p, tabs)?;
    p.check(
        pick_has_sound(picked.as_deref()),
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
/// app's tab again.  The app's tab must be hidden in that window: at its
/// start, as after the pick of the tab route, or by a change in it.
fn listen_behind_another_tab(p: &mut Page, tabs: &Tabs, secs: f64) -> Result<()> {
    let state = p
        .session
        .execute("return document.visibilityState;", json!([]))?;
    let from = p.mark();
    p.session.switch_to(&tabs.other)?;
    std::thread::sleep(Duration::from_secs_f64(secs));
    p.session.switch_to(&tabs.app)?;
    p.poll()?;
    let hidden = hidden_in_window(state.as_str(), &p.log[from..]);
    p.check(
        hidden,
        &format!("the app's tab is hidden while the page listens (it was {state} at the start)"),
    );
    Ok(())
}

/// The capture file of `session`, read in the page.
fn file_of(p: &mut Page, session: &str) -> Result<Value> {
    in_page(p, FILE_OF, json!([session]), 60)
}

/// The page's WebAssembly memory in bytes.
fn wasm_memory(p: &mut Page) -> Result<f64> {
    Ok(memory_of(&in_page(p, WASM_MEMORY, json!([]), 60)?))
}

/// Part 1: a reload during the capture that started keeps what it wrote,
/// and the Storage menu opens it.
fn recovery(o: &Opts, p: &mut Page, tabs: &Tabs, session: Option<String>) -> Result<()> {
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
    let frames = file_frames(file["bytes"].as_f64().unwrap_or(0.0));
    p.check(
        reload_kept_enough(frames),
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
        opened_within_a_block(got, frames),
        &format!("the stored capture opens with its {frames} frames, within a block: {got}"),
    );
    Ok(())
}

/// Part 2: "Stop listening" after about 8 s opens the kept song, and the
/// page's WebAssembly memory stays flat (MEM-4).
fn stop_listening(o: &Opts, p: &mut Page, tabs: &Tabs) -> Result<()> {
    let session = start_capture(o, p, tabs)?;
    stop_after_8_s(o, p, tabs, session, o.stop_y)
}

/// The checks of part 2 after the first sound of a capture that writes
/// `session`: about 8 s with the app's tab hidden, then "Stop listening".
/// "Stop listening" is at `stop_y`, and at `o.stop_x`.
fn stop_after_8_s(
    o: &Opts,
    p: &mut Page,
    tabs: &Tabs,
    session: Option<String>,
    stop_y: f64,
) -> Result<()> {
    let sound = Instant::now();
    let before = wasm_memory(p)?;
    listen_behind_another_tab(p, tabs, 8.0)?;
    let after = wasm_memory(p)?;
    p.note(&format!(
        "capture: page wasm {before} bytes at the first sound, {after} bytes at the stop"
    ));
    p.check(
        memory_flat(before, after),
        &format!("the page's memory does not grow with the capture: {before} to {after}"),
    );
    p.screenshot("capture_listening")?;
    let from = p.mark();
    p.click_at(o.stop_x, stop_y, "Stop listening")?;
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
    let Some(session) = session else {
        return Ok(());
    };
    let kept = kept_line(&session);
    let opened = p.wait_for(from, 60, "the song to open", |l| l.contains(&kept))?;
    p.check(opened.is_some(), "the capture opens as a kept song");
    let file = file_of(p, &session)?;
    let peak = file["peak"].as_f64().unwrap_or(0.0);
    p.check(
        not_silent(peak),
        &format!("the song is not silent: peak {peak}"),
    );
    p.check(is_true(&file["meta"]), "its session has meta");
    Ok(())
}

/// Part 3: the source tab closes, or the track ends, during a capture; the
/// capture stops by itself, and the song opens.
fn end_of_sharing(o: &Opts, p: &mut Page, tabs: &Tabs, route: Route) -> Result<()> {
    let session = start_capture(o, p, tabs)?;
    listen_behind_another_tab(p, tabs, 2.0)?;
    let from = p.mark();
    match route {
        Route::Tab => {
            p.session.switch_to(&tabs.other)?;
            p.session.close_window()?;
            p.session.switch_to(&tabs.app)?;
            p.note("the source tab is closed");
        }
        Route::Fake => {
            let ended = p
                .session
                .execute("return window.__e2e_end_capture();", json!([]))?;
            p.check(is_true(&ended), "the track ends");
        }
    }
    let stopped = p.wait_for(from, 30, "the capture to stop", |l| {
        l.contains("listen: capture stopped (Ended)")
    })?;
    p.check(stopped.is_some(), "the end of sharing stops the capture");
    let Some(session) = session else {
        return Ok(());
    };
    let kept = kept_line(&session);
    let opened = p.wait_for(from, 60, "the song to open", |l| l.contains(&kept))?;
    p.check(
        opened.is_some(),
        "the capture opens after the end of sharing",
    );
    Ok(())
}

/// The row of "Stop listening" in `capture-input`: a page with no song
/// shows the status row of the capture in the second row of the top bar.
/// Measured on 2026-12-06 (M4 of listen-along): the button spans rows 29
/// to 44.  `--stop-x` still applies.
pub(super) const INPUT_STOP_Y: f64 = 36.0;

/// The audio devices of the browser, as `enumerateDevices` gives them:
/// the kind and the label of each.
const DEVICES: &str = "const list = await navigator.mediaDevices.enumerateDevices();
    return list.map((d) => ({ kind: d.kind, label: d.label }));";

/// The line of the start of the input route, which names the route, the
/// chosen input and the check of the output.
pub(super) fn starts_the_input_route(line: &str) -> bool {
    line.contains("listen: the input route starts:")
}

/// The check of the output in the line of the start of the input route.
pub(super) fn output_check_of(line: &str) -> Option<&str> {
    line.split("check ")
        .last()
        .filter(|_| starts_the_input_route(line))
}

/// Whether `started`, the page's line of the start of the input route,
/// gives the check `Fine`.  No line gives false.
pub(super) fn starts_with_a_fine_output(started: Option<&str>) -> bool {
    started.and_then(output_check_of) == Some("Fine")
}

/// `capture-input` (M4 of listen-along): "Listen…", "An input device", the
/// setup steps, "Start listening", then the checks of part 2 of `capture`.
/// Chrome's fake input device plays the `synth` mix.  The page opens it
/// through `getUserMedia`, with no `capture_fake.js`.
pub(super) fn run_input(o: &Opts) -> Result<()> {
    let source = SourceWav::write()?;
    let base = start_server(&o.dist, vec![], &["console.js", "visibility.js"])?;
    let args = fake_device_args(&source.wav());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // Only this scenario says this, before its driver starts
    // (`capture_input_with_no_driver_fails_before_a_browser_starts`).
    eprintln!("capture-input: the input route, with Chrome's fake input device");
    let mut p = Page::open(o, base.clone(), &args, "index.html")?;
    p.wait_for(0, 60, "the app to start", |l| l.contains("separator: "))?;
    let app = p.session.window()?;
    let other = p.session.new_tab()?;
    p.session.switch_to(&other)?;
    p.session.goto(&format!("{base}/__e2e/blank.html"))?;
    p.session.switch_to(&app)?;
    let tabs = Tabs {
        app,
        other,
        source_url: None,
    };
    p.click(o.listen_x, "Listen…")?;
    p.idle(0.5)?;
    p.screenshot("capture_input_dialog")?;
    let from = p.mark();
    p.click_at(o.input_x, o.input_y, "An input device")?;
    let listed = p.wait_for(from, 30, "the device list", |l| {
        l.contains("listen: input ")
    })?;
    p.check(listed.is_some(), "the setup steps get the device list");
    let devices = in_page(&mut p, DEVICES, json!([]), 30)?;
    p.note(&format!("capture-input: the devices: {devices}"));
    p.idle(0.5)?;
    p.screenshot("capture_input_setup")?;
    let from = p.mark();
    p.click_at(o.start_x, o.start_y, "Start listening")?;
    let started = p.wait_for(
        from,
        30,
        "the start of the input route",
        starts_the_input_route,
    )?;
    p.check(
        starts_with_a_fine_output(started.as_deref()),
        &format!("the input route starts with a fine output: {started:?}"),
    );
    let opened = p.wait_for(from, 30, "the first sound", |l| {
        l.contains("listen: capture file of session")
    })?;
    p.check(
        opened.is_some(),
        "the capture keeps a session at its first sound",
    );
    let session = opened.as_deref().and_then(session_of);
    stop_after_8_s(o, &mut p, &tabs, session, INPUT_STOP_Y)?;
    let errors = p.errors();
    p.check(
        errors.is_empty(),
        &format!("no page errors ({})", errors.len()),
    );
    p.finish()
}

/// The query of `capture-separate`: a short chunk, and the same kernels in
/// each run, so two separations of one input give the same bytes (`e2e
/// stored-stems`).  `--query` replaces it.
pub(super) const SEPARATE_QUERY: &str = "chunk=16384&overlap=2&mm=s64&attn=split";

/// The clicks of `capture-separate`, with the model loaded: "Listen…" in
/// the top bar, with no song shown, so the model buttons go and "Listen…"
/// moves left (measured on 2026-11-29).  "A browser tab" is where
/// [`Opts::tab_x`] has it.  Since M3, the click shows the growing song, so
/// "Stop listening" is where `capture-play` has it.
pub(super) const MODEL_LISTEN_X: f64 = 322.0;
pub(super) const MODEL_STOP_X: f64 = 52.0;
pub(super) const MODEL_STOP_Y: f64 = PLAY_ROW_Y;

/// The seconds that the capture runs, while the source still plays: the
/// fake device plays the 30 s `synth` mix, so the capture has no zeros at
/// its end (M2 of `plans/completed/listen-along.md`).
pub(super) const SEPARATE_LISTEN_SECS: f64 = 8.0;

/// The sizes of the `.part` files of `args[0]`'s stems, by name; an empty
/// object if there are none yet.
const PART_SIZES: &str = "const [id] = args;
    const root = await navigator.storage.getDirectory();
    const out = {};
    try {
      const d = await (await (await root.getDirectoryHandle('sessions')).getDirectoryHandle(id)).getDirectoryHandle('stems');
      for await (const [name, h] of d.entries()) {
        if (name.endsWith('.part')) out[name] = (await h.getFile()).size;
      }
    } catch (e) { if (e.name !== 'NotFoundError') throw e; }
    return out;";

/// The stems of `args[0]`: the `stem` names and the `stems-generation` of
/// its `meta`, the frames of its `decoded` line, and the SHA-256 of each
/// stem file in `stems/`, by name.
const STEMS_OF: &str = "const [id] = args;
    const root = await navigator.storage.getDirectory();
    const d = await (await root.getDirectoryHandle('sessions')).getDirectoryHandle(id);
    const text = await (await (await d.getFileHandle('meta')).getFile()).text();
    const lines = text.split('\\n');
    const stems = lines.filter((l) => l.startsWith('stem\\t')).map((l) => l.split('\\t')[1]);
    const generation = Number((lines.find((l) => l.startsWith('stems-generation\\t')) || 'x\\t0').split('\\t')[1]);
    const decoded = lines.find((l) => l.startsWith('decoded\\t'));
    const hashes = {};
    try {
      const s = await d.getDirectoryHandle('stems');
      for await (const [name, h] of s.entries()) {
        if (!name.endsWith('.wav')) continue;
        const bytes = await (await h.getFile()).arrayBuffer();
        const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
        hashes[name] = Array.from(digest, (b) => b.toString(16).padStart(2, '0')).join('');
      }
    } catch (e) { if (e.name !== 'NotFoundError') throw e; }
    return { stems, generation, decoded: decoded ? Number(decoded.split('\\t')[1]) : null, hashes };";

/// Whether a `.part` file grew from `before` to `after` (both from
/// [`PART_SIZES`]).
pub(super) fn a_part_grew(before: &Value, after: &Value) -> bool {
    after.as_object().is_some_and(|after| {
        after.iter().any(|(name, size)| {
            let was = before.get(name).and_then(Value::as_f64).unwrap_or(0.0);
            size.as_f64().is_some_and(|now| now > was)
        })
    })
}

/// The six stem files of a [`STEMS_OF`] reply, with their SHA-256s, in
/// name order; `None` unless `meta` lists six stems and each has its file.
pub(super) fn six_stem_hashes(stems: &Value) -> Option<Vec<(String, String)>> {
    let names: Vec<&str> = stems["stems"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    if names.len() != 6 {
        return None;
    }
    let mut out: Vec<(String, String)> = names
        .iter()
        .map(|name| {
            let file = format!("{name}.wav");
            let hash = stems["hashes"][&file].as_str()?.to_string();
            Some((file, hash))
        })
        .collect::<Option<_>>()?;
    out.sort();
    Some(out)
}

/// Whether a `song: N lanes shown` line, or the kept line of a growing
/// song (M3), shows the original and six stems.
pub(super) fn shows_six_stems(line: &str) -> bool {
    let lanes = if line.contains("lanes shown") {
        number_after(line, "song: ")
    } else {
        same_player_lanes(line)
    };
    lanes.is_some_and(|lanes| lanes >= 7.0)
}

/// Whether `line` ends the wait for the model: it loaded, it could not
/// load, or the page failed.
pub(super) fn ends_the_model_load(line: &str) -> bool {
    line.contains("separator: model loaded")
        || line.contains("could not be loaded")
        || super::is_page_error(line)
}

/// Whether the line that ended the wait for the model says that it loaded.
pub(super) fn model_loaded(line: Option<&str>) -> bool {
    line.is_some_and(|l| l.contains("model loaded"))
}

/// Whether `line` ends the wait for a separation: its end, or a page
/// error.
pub(super) fn ends_a_separation(line: &str) -> bool {
    a_separation_ended(Some(line)) || super::is_page_error(line)
}

/// Whether the line that ended the wait for a separation is its end.
pub(super) fn a_separation_ended(line: Option<&str>) -> bool {
    line.is_some_and(|l| l.contains("at the separation's end"))
}

/// Whether `line` is the worker's memory line at the start or the end of
/// a separation.
pub(super) fn a_memory_line_of_a_separation(line: &str) -> bool {
    line.contains("memory: worker wasm") && line.contains("at the separation's")
}

/// Whether the stems of a [`STEMS_OF`] reply are of a generation after
/// `after`: a separation kept new stems.
pub(super) fn newer_stems(stems: &Value, after: f64) -> bool {
    stems["generation"].as_f64().unwrap_or(0.0) > after
}

/// Whether the stem files of the two separations are there, and equal.
pub(super) fn same_stems(
    first: &Option<Vec<(String, String)>>,
    second: &Option<Vec<(String, String)>>,
) -> bool {
    first.is_some() && first == second
}

/// The end of a wait of `secs` that starts at `start`.
pub(super) fn deadline(start: Instant, secs: u64) -> Instant {
    start + Duration::from_secs(secs)
}

/// Whether the wait of [`stems_kept`] ends at `now`: the six stems of a
/// generation after `after` are kept, or the wait passed `end`.
pub(super) fn stems_wait_ends(got: &Value, after: f64, now: Instant, end: Instant) -> bool {
    (six_stem_hashes(got).is_some() && newer_stems(got, after)) || now > end
}

/// The waits of the scenario while the app's tab is hidden, in seconds:
/// before the first read of the `.part` sizes, between the two reads, and
/// after them.  Their sum is [`SEPARATE_LISTEN_SECS`].
pub(super) fn listen_waits() -> [f64; 3] {
    [
        SEPARATE_LISTEN_SECS / 2.0,
        SEPARATE_LISTEN_SECS / 4.0,
        SEPARATE_LISTEN_SECS / 4.0,
    ]
}

/// Waits up to `secs` for the stems of `session` to be in `meta` and in
/// their files, with a generation after `after`.
fn stems_kept(p: &mut Page, session: &str, after: f64, secs: u64) -> Result<Value> {
    let end = deadline(Instant::now(), secs);
    loop {
        let got = in_page(p, STEMS_OF, json!([session]), 60)?;
        if stems_wait_ends(&got, after, Instant::now(), end) {
            return Ok(got);
        }
        p.idle(1.0)?;
    }
}

/// `e2e capture-separate` (M2 of `plans/completed/listen-along.md`): with the
/// model loaded, a capture on the fake route separates while it grows.
/// While the app's tab is hidden, a `.part` file grows.  At the stop, the
/// page's line of the original lane is the waveform of the kept song
/// ([`original_wave_ok`], M2 of graphs-while-live).  The first line of the
/// stem lanes after the click has columns for its stored frames in each
/// stem, and they are not all zero ([`stem_waves_ok`], M4).  After the stop,
/// the capture opens with its stems.  Then "Separate 6 stems" separates
/// the opened capture again, from the `mix.f32` that the open decoded from
/// the stopped capture file.  Each new stem file has the SHA-256 of the
/// growing separation's file.  So the compare is against the stopped
/// capture file, never the source song.
pub(super) fn run_separate(o: &Opts) -> Result<()> {
    let source = SourceWav::write()?;
    let mut mounts = Vec::new();
    let model = super::weights_mount(o, &mut mounts)?;
    let base = start_server(
        &o.dist,
        mounts,
        &["console.js", "visibility.js", "capture_fake.js"],
    )?;
    let q = super::query(o, SEPARATE_QUERY);
    let mut args = fake_device_args(&source.wav());
    args.push(super::WEBGPU_ARG.into());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // Only this scenario says this, before its driver starts
    // (`capture_separate_with_no_driver_fails_before_a_browser_starts`).
    eprintln!("capture-separate: the page query is {q}");
    let mut p = Page::open(o, base.clone(), &args, &format!("index.html?{q}"))?;
    p.wait_for(0, 60, "the app to start", |l| l.contains("separator: "))?;
    let from = p.mark();
    super::drop_model(&mut p, &model)?;
    let loaded = p.wait_for(from, 1200, "the model to load", ends_the_model_load)?;
    p.check(
        model_loaded(loaded.as_deref()),
        &format!("the model loads: {loaded:?}"),
    );
    p.idle(1.0)?;
    p.screenshot("capture_separate_model")?;
    let app = p.session.window()?;
    let other = p.session.new_tab()?;
    p.session.switch_to(&other)?;
    p.session.goto(&format!("{base}/__e2e/blank.html"))?;
    p.session.switch_to(&app)?;

    p.click(MODEL_LISTEN_X, "Listen…, with the model loaded")?;
    p.idle(0.5)?;
    p.screenshot("capture_separate_dialog")?;
    let from = p.mark();
    p.click_at(o.tab_x, o.tab_y, "A browser tab")?;
    let started = from;
    let opened = p.wait_for(from, 30, "the first sound", |l| {
        l.contains("listen: capture file of session")
    })?;
    let session = opened.as_deref().and_then(session_of);
    p.check(
        session.is_some(),
        "the capture keeps a session at its first sound",
    );
    p.check(
        p.log[from..]
            .iter()
            .any(|l| l.contains("listen: the capture separates while it grows")),
        "the click posts the capture's separation",
    );
    let growing_path = p.wait_for(started, 60, "the growing path", |l| {
        l.contains("it separates while the capture grows")
    })?;
    p.check(
        growing_path.is_some(),
        "the worker separates while the capture grows, not after its end",
    );
    let Some(session) = session else {
        return p.finish();
    };

    // The app's tab is hidden: egui frames do not run.
    let state = p
        .session
        .execute("return document.visibilityState;", json!([]))?;
    let window = p.mark();
    p.session.switch_to(&other)?;
    let [first_wait, between, last_wait] = listen_waits();
    std::thread::sleep(Duration::from_secs_f64(first_wait));
    let before = in_page(&mut p, PART_SIZES, json!([session]), 60)?;
    std::thread::sleep(Duration::from_secs_f64(between));
    let after = in_page(&mut p, PART_SIZES, json!([session]), 60)?;
    std::thread::sleep(Duration::from_secs_f64(last_wait));
    p.session.switch_to(&app)?;
    p.poll()?;
    p.check(
        hidden_in_window(state.as_str(), &p.log[window..]),
        "the app's tab is hidden while the page listens",
    );
    p.note(&format!(
        "capture-separate: .part sizes {before} then {after}"
    ));
    p.check(
        a_part_grew(&before, &after),
        "a .part file grows while the app's tab is hidden",
    );
    p.screenshot("capture_separate_listening")?;

    let from = p.mark();
    p.click_at(MODEL_STOP_X, MODEL_STOP_Y, "Stop listening")?;
    let stopped = p.wait_for(from, 30, "the capture to stop", |l| {
        l.contains("listen: capture stopped (User)")
    })?;
    p.check(stopped.is_some(), "the capture stops");
    // The link logs the line at the trim, before the line of the stop.
    let wave = p.log[from..]
        .iter()
        .find(|l| l.contains("listen: the original lane has "))
        .cloned();
    let kept_frames = stopped.as_deref().and_then(stopped_frames).unwrap_or(0.0);
    let wave_ok = original_wave_ok(wave.as_deref(), kept_frames);
    p.check(
        wave_ok.is_ok(),
        &format!(
            "the original lane has the waveform of the kept song: {wave:?} with {kept_frames} kept frames{}",
            wave_ok.err().map(|e| format!(" ({e})")).unwrap_or_default()
        ),
    );
    // A `.part` file grew before the stop, so a `stored` came before it.
    let stems = p.log[started..]
        .iter()
        .find(|l| l.contains("listen: the stem lanes at "))
        .cloned();
    let stems_ok = stems
        .as_deref()
        .ok_or_else(|| "the page logged no line of the stem lanes".to_string())
        .and_then(stem_waves_ok);
    p.check(
        stems_ok.is_ok(),
        &format!(
            "each stem lane has columns after a stored, and they are not all zero: {stems:?}{}",
            stems_ok
                .err()
                .map(|e| format!(" ({e})"))
                .unwrap_or_default()
        ),
    );
    let ended = p.wait_for(
        from,
        MODEL_RUN_SECS_OF_A_CAPTURE,
        "the capture's separation to end",
        ends_a_separation,
    )?;
    p.check(
        a_separation_ended(ended.as_deref()),
        "the capture's separation ends",
    );
    let kept = kept_line(&session);
    let shown = p.wait_for(from, 120, "the capture to open", |l| l.contains(&kept))?;
    p.check(shown.is_some(), "the capture opens as a kept song");
    let growing = stems_kept(&mut p, &session, 0.0, 60)?;
    let first = six_stem_hashes(&growing);
    p.note(&format!(
        "capture-separate: the growing separation's stems {growing}"
    ));
    p.check(
        first.is_some(),
        "the capture's meta lists its six stems, each with its file",
    );
    p.check(
        growing["decoded"].is_number(),
        "the capture's meta has its decoded line",
    );
    let lanes = p.wait_for(from, 120, "the stems to show", shows_six_stems)?;
    p.check(lanes.is_some(), "the capture opens with its six stem lanes");
    let memory: Vec<String> = p.log[started..]
        .iter()
        .filter(|l| a_memory_line_of_a_separation(l))
        .cloned()
        .collect();
    for l in memory {
        p.note(&format!("capture-separate: {l}"));
    }
    p.idle(2.0)?;
    p.screenshot("capture_separate_opened")?;

    let from = p.mark();
    p.click(o.separate_x, "Separate 6 stems, of the opened capture")?;
    let again = p.wait_for(
        from,
        MODEL_RUN_SECS_OF_A_CAPTURE,
        "the second separation to end",
        ends_a_separation,
    )?;
    p.check(
        a_separation_ended(again.as_deref()),
        "the second separation ends",
    );
    let generation = growing["generation"].as_f64().unwrap_or(0.0);
    let whole = stems_kept(&mut p, &session, generation, 120)?;
    let second = six_stem_hashes(&whole);
    p.note(&format!(
        "capture-separate: the separation of the stopped capture's stems {whole}"
    ));
    p.check(
        newer_stems(&whole, generation),
        "the second separation keeps new stems",
    );
    p.check(
        same_stems(&first, &second),
        &format!("each stem file of the growing separation equals the separation of the stopped capture: {first:?} and {second:?}"),
    );
    // The two separations: the growing song's, and that of the opened
    // capture.
    let (ok, what) = super::no_suspended_graphs_check(&p.log[started..]);
    p.check(ok, &what);
    let errors = p.errors();
    p.check(
        errors.is_empty(),
        &format!("no page errors ({})", errors.len()),
    );
    p.finish()
}

/// The seconds of a `listen: the stems start N s after the first sound`
/// line.
pub(super) fn start_secs(line: &str) -> Option<f64> {
    number_after(line, "listen: the stems start ")
}

/// Whether a `playback:` line has no underrun, no held frame and no failed
/// lane.
pub(super) fn playback_clean(line: &str) -> bool {
    [" underruns ", " held ", " failed lanes "]
        .iter()
        .all(|key| number_after(line, key) == Some(0.0))
}

/// One `checkreads:` line of the reader: a lane of a block that it filled
/// (`app::listen::check_read_line`).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BlockRead {
    pub block: u64,
    pub lane: String,
    pub bytes: (u64, u64),
    pub edge: u64,
    pub growing: bool,
    pub sha256: String,
}

/// The [`BlockRead`] of a `checkreads:` line.
pub(super) fn block_read(line: &str) -> Option<BlockRead> {
    let rest = &line[line.find("checkreads: ")? + "checkreads: ".len()..];
    let words: Vec<&str> = rest.split_whitespace().collect();
    let value = |key: &str| {
        let at = words.iter().position(|w| *w == key)?;
        words.get(at + 1).copied()
    };
    let (start, end) = value("bytes")?.split_once("..")?;
    Some(BlockRead {
        block: value("block")?.parse().ok()?,
        lane: value("lane")?.to_string(),
        bytes: (start.parse().ok()?, end.parse().ok()?),
        edge: value("edge")?.parse().ok()?,
        growing: value("growing")? == "true",
        sha256: value("sha256")?.to_string(),
    })
}

/// The `.wav` file of the stem `lane` in session `session`, from the root
/// of browser storage.
pub(super) fn stem_file(session: &str, lane: &str) -> String {
    format!("sessions/{session}/stems/{lane}.wav")
}

/// The kept file of `lane` of a capture in session `session`, from the
/// root of browser storage: a stem's `.wav` file, or the capture file.
pub(super) fn kept_file(session: &str, lane: &str) -> String {
    if lane == "original" {
        format!("sessions/{session}/src/0.wav")
    } else {
        stem_file(session, lane)
    }
}

/// Each block from 0 to `last` of each lane of `lanes` that no read
/// covers, as `lane block`.
pub(super) fn missing_blocks(reads: &[BlockRead], lanes: &[&str], last: u64) -> Vec<String> {
    lanes
        .iter()
        .flat_map(|lane| (0..=last).map(move |block| (*lane, block)))
        .filter(|(lane, block)| !reads.iter().any(|r| r.lane == *lane && r.block == *block))
        .map(|(lane, block)| format!("{lane} {block}"))
        .collect()
}

/// The reads of a growing song whose block ends past the playable edge of
/// the read.
pub(super) fn past_the_edge(reads: &[BlockRead]) -> Vec<&BlockRead> {
    reads
        .iter()
        .filter(|r| r.growing && (r.block + 1) * BLOCK_FRAMES > r.edge)
        .collect()
}

/// The seconds after the first sound of a `listen: stored N frames T s
/// after the first sound` line (`app::listen::stored_line`).
pub(super) fn stored_secs(line: &str) -> Option<f64> {
    let rest = &line[line.find("listen: stored ")?..];
    number_after(rest, " frames ")
}

/// How late each `stored` came after the one before it plus one step, in
/// seconds: the latest of them, or `None` with fewer than two.
pub(super) fn latest_lateness(times: &[f64], step_secs: f64) -> Option<f64> {
    times
        .windows(2)
        .map(|pair| pair[1] - pair[0] - step_secs)
        .reduce(f64::max)
}

/// The guard of "Go live": the larger of 1 s and twice the latest
/// lateness.
pub(super) fn go_live_guard(lateness: f64) -> f64 {
    (2.0 * lateness).max(1.0)
}

/// The lag of a `listen: go live ...` line, in seconds.
pub(super) fn go_live_lag(line: &str) -> Option<f64> {
    let before =
        &line[line.find("listen: go live to frame ")?..line.find(" s behind the music")?];
    before.rsplit(' ').next()?.parse().ok()
}

/// Whether the stems started within [`MOST_START_SECS`] of the first
/// sound.
pub(super) fn starts_in_time(start: Option<f64>) -> bool {
    start.is_some_and(|s| s <= MOST_START_SECS)
}

/// The start of the page's line of an end on the same player
/// (`StemApp::keep_on_player` of `app`).  The count of the lanes follows it.
pub(super) const SAME_PLAYER_LINE: &str = "song: kept with the same player";

/// The count of the lanes in the kept line `line` of an end on the same
/// player.
fn same_player_lanes(line: &str) -> Option<f64> {
    number_after(line, &format!("{SAME_PLAYER_LINE}, "))
}

/// Whether the kept line `line` of an end on the same player has the
/// original and six stems, and no other lane.
pub(super) fn keeps_seven_lanes(line: &str) -> bool {
    same_player_lanes(line) == Some(7.0)
}

/// Whether `line` ends the wait for the end with the same player: the kept
/// line, or a page error.
pub(super) fn ends_the_keep(line: &str) -> bool {
    line.contains(SAME_PLAYER_LINE) || super::is_page_error(line)
}

/// Whether "Go live" left a lag from [`LEAST_GO_LIVE_LAG_SECS`] to
/// [`MOST_GO_LIVE_LAG_SECS`].
pub(super) fn lag_in_band(lag: Option<f64>) -> bool {
    lag.is_some_and(|l| (LEAST_GO_LIVE_LAG_SECS..=MOST_GO_LIVE_LAG_SECS).contains(&l))
}

/// Whether playback stopped at the song's end: the capture kept `frames`
/// frames, and playback stopped at `end_frame`, at or past them.
pub(super) fn plays_to_the_end(frames: f64, end_frame: f64) -> bool {
    frames > 0.0 && end_frame >= frames
}

/// The `playback:` lines of `log`, and those of them with an underrun, a
/// held frame or a failed lane.
pub(super) fn playback_lines(log: &[String]) -> (Vec<&String>, Vec<&String>) {
    let playback: Vec<&String> = log
        .iter()
        .filter(|l| l.contains("playback: lanes from storage"))
        .collect();
    let unclean = playback
        .iter()
        .copied()
        .filter(|l| !playback_clean(l))
        .collect();
    (playback, unclean)
}

/// Whether `log` has a `playback:` line, and each is clean.
pub(super) fn each_playback_clean(log: &[String]) -> bool {
    let (playback, unclean) = playback_lines(log);
    !playback.is_empty() && unclean.is_empty()
}

/// `Ok` when `log` has one `lanes shown` line: the click's player plays to
/// the end.  Else the count of such lines.
pub(super) fn one_open(log: &[String]) -> Result<(), usize> {
    let shows = log.iter().filter(|l| l.contains("lanes shown")).count();
    if shows == 1 { Ok(()) } else { Err(shows) }
}

/// The last block that played, when playback stopped at `end_frame`.
pub(super) fn last_block(end_frame: f64) -> u64 {
    (end_frame as u64).saturating_sub(1) / BLOCK_FRAMES
}

/// The reads whose hash differs from that of the kept file, as `lane
/// block`.  A count of hashes other than that of the reads adds a line.
pub(super) fn blocks_that_differ(reads: &[BlockRead], hashes: &[Value]) -> Vec<String> {
    let mut differ: Vec<String> = reads
        .iter()
        .zip(hashes)
        .filter(|(r, h)| h.as_str() != Some(r.sha256.as_str()))
        .map(|(r, _)| format!("{} {}", r.lane, r.block))
        .collect();
    if hashes.len() != reads.len() {
        differ.push(format!("{} hashes for {} reads", hashes.len(), reads.len()));
    }
    differ
}

/// The note of the measure of the guard of "Go live", from the times of
/// the `stored` lines.  An error with fewer than two times.
pub(super) fn guard_measure(times: &[f64]) -> Result<String, String> {
    match latest_lateness(times, PLAY_STEP_SECS) {
        Some(late) => Ok(format!(
            "capture-play: stored at {times:?} s after the first sound; the latest came {late:.2} s late; guard {:.2} s",
            go_live_guard(late)
        )),
        None => Err(format!(
            "at least 2 stored lines give a time, to measure the guard: {times:?}"
        )),
    }
}

/// The frame of a `playback: playing stopped at frame N` line.
pub(super) fn stopped_at(line: &str) -> Option<f64> {
    number_after(line, "playback: playing stopped at frame ")
}

/// The query of a scenario that compares the blocks of the reader with the
/// kept files: the worker's default chunk and overlap, and the reader's
/// log of each block that it fills.  `--query` replaces it.
pub(super) const CHECK_READS_QUERY: &str = "checkreads=1";
/// The minutes of the `long_song` WAV that the fake device plays.  The
/// capture stops before the file ends.
pub(super) const PLAY_MINUTES: u32 = 2;
/// The seconds that the app's tab stays hidden from the click.
pub(super) const PLAY_HIDDEN_SECS: f64 = 50.0;
/// The seconds from "Go live" to "Stop listening".
pub(super) const PLAY_AFTER_GO_LIVE_SECS: f64 = 25.0;
/// The most seconds from the first sound to the start of the stems.
pub(super) const MOST_START_SECS: f64 = 25.0;
/// The band of the lag after "Go live", in seconds.  `capture-play`
/// measured 18.8 s on the M2 Pro (review round 3 of M3).
pub(super) const LEAST_GO_LIVE_LAG_SECS: f64 = 15.0;
pub(super) const MOST_GO_LIVE_LAG_SECS: f64 = 22.0;
/// The step of the default chunk and overlap, in seconds.
pub(super) const PLAY_STEP_SECS: f64 =
    (roformer::CHUNK / roformer::OVERLAP) as f64 / roformer::SAMPLE_RATE as f64;
/// The lanes of a growing song, in the order of the page: the stems in
/// the model's order, then the original.
pub(super) const PLAY_LANES: [&str; 7] = {
    let s = roformer::STEMS;
    [s[0], s[1], s[2], s[3], s[4], s[5], "original"]
};
/// The clicks of `capture-play` in the status row of the growing song,
/// with the model loaded: "Go live" and "Stop listening".  The top bar
/// wraps into two rows, and the status line comes before the row.
/// "Listen…" is [`MODEL_LISTEN_X`], since no song shows before the click.
/// Measured from the screenshot `capture_play_playing` on 2026-12-05, after
/// the fix of the label of "Spectrograms", which wrapped in a child `Ui`.
pub(super) const PLAY_GO_LIVE_X: f64 = 126.0;
pub(super) const PLAY_STOP_X: f64 = 52.0;
pub(super) const PLAY_ROW_Y: f64 = 76.0;

/// The SHA-256, in hex, of bytes `start..end` of the file at `path` from
/// the root of browser storage, for each `[path, start, end]` of
/// `args[0]`.
const SLICE_HASHES: &str = "const [slices] = args;
    const root = await navigator.storage.getDirectory();
    const files = new Map();
    const out = [];
    for (const [path, start, end] of slices) {
      if (!files.has(path)) {
        let d = root;
        const parts = path.split('/');
        for (const p of parts.slice(0, -1)) d = await d.getDirectoryHandle(p);
        files.set(path, await (await d.getFileHandle(parts[parts.length - 1])).getFile());
      }
      const bytes = await files.get(path).slice(start, end).arrayBuffer();
      const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
      out.push(Array.from(digest, (b) => b.toString(16).padStart(2, '0')).join(''));
    }
    return out;";

/// The reads whose bytes differ from the same bytes of the kept file of
/// their lane, as `lane block` ([`blocks_that_differ`]).  `file_of` gives
/// the kept file of a lane, from the root of browser storage.
pub(super) fn reads_that_differ(
    p: &mut Page,
    reads: &[BlockRead],
    file_of: impl Fn(&str) -> String,
) -> Result<Vec<String>> {
    let slices: Vec<Value> = reads
        .iter()
        .map(|r| json!([file_of(&r.lane), r.bytes.0, r.bytes.1]))
        .collect();
    let hashes = in_page(p, SLICE_HASHES, json!([slices]), 300)?;
    Ok(blocks_that_differ(
        reads,
        hashes.as_array().map_or(&[], Vec::as_slice),
    ))
}

/// `e2e capture-play` (M3 of `plans/completed/listen-along.md`): with the
/// model loaded and the default chunk, a capture on the fake route is the
/// open song from the click.  The app's tab is hidden from the click.  The
/// stems start by themselves within [`MOST_START_SECS`] of the first
/// sound.  "Go live" brings the lag to 15 s to 22 s.  The frames that
/// played equal the kept files at the same places, with no underrun, no
/// held frame and no failed lane.  The same player plays to the end, and the kept song
/// opens complete after a reload.
pub(super) fn run_play(o: &Opts) -> Result<()> {
    let source = SourceWav::long(PLAY_MINUTES)?;
    let mut mounts = Vec::new();
    let model = super::weights_mount(o, &mut mounts)?;
    let base = start_server(
        &o.dist,
        mounts,
        &["console.js", "visibility.js", "capture_fake.js"],
    )?;
    let q = super::query(o, CHECK_READS_QUERY);
    let mut args = fake_device_args(&source.wav());
    args.push(super::WEBGPU_ARG.into());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // Only this scenario says this, before its driver starts
    // (`capture_play_with_no_driver_fails_before_a_browser_starts`).
    eprintln!("capture-play: the page query is {q}");
    let mut p = Page::open(o, base.clone(), &args, &format!("index.html?{q}"))?;
    p.wait_for(0, 60, "the app to start", |l| l.contains("separator: "))?;
    let from = p.mark();
    super::drop_model(&mut p, &model)?;
    let loaded = p.wait_for(from, 1200, "the model to load", ends_the_model_load)?;
    p.check(
        model_loaded(loaded.as_deref()),
        &format!("the model loads: {loaded:?}"),
    );
    p.idle(1.0)?;
    let app = p.session.window()?;
    let other = p.session.new_tab()?;
    p.session.switch_to(&other)?;
    p.session.goto(&format!("{base}/__e2e/blank.html"))?;
    p.session.switch_to(&app)?;

    // 1. The click, then the app's tab hidden at once.
    p.click(MODEL_LISTEN_X, "Listen…, with the model loaded")?;
    p.idle(0.5)?;
    let clicked = p.mark();
    p.click_at(o.tab_x, o.tab_y, "A browser tab")?;
    let state = p
        .session
        .execute("return document.visibilityState;", json!([]))?;
    p.session.switch_to(&other)?;
    std::thread::sleep(Duration::from_secs_f64(PLAY_HIDDEN_SECS));
    p.session.switch_to(&app)?;
    p.poll()?;
    p.check(
        hidden_in_window(state.as_str(), &p.log[clicked..]),
        "the app's tab is hidden while the page listens",
    );
    let session = p.log[clicked..]
        .iter()
        .find(|l| l.contains("listen: capture file of session"))
        .and_then(|l| session_of(l));
    p.check(
        session.is_some(),
        "the capture keeps a session at its first sound",
    );
    p.check(
        p.log[clicked..]
            .iter()
            .any(|l| l.contains("song: 7 lanes shown")),
        "the click opens the growing song of 7 lanes",
    );

    // 2. The start, while the app's tab was hidden.
    let start = p.log[clicked..].iter().find_map(|l| start_secs(l));
    p.check(
        starts_in_time(start),
        &format!("the stems start within {MOST_START_SECS} s of the first sound: {start:?}"),
    );
    p.idle(3.0)?;
    p.screenshot("capture_play_playing")?;

    // 3. Go live.
    let before = p.mark();
    p.click_at(PLAY_GO_LIVE_X, PLAY_ROW_Y, "Go live")?;
    let went = p.wait_for(before, 10, "the line of Go live", |l| {
        l.contains("listen: go live")
    })?;
    p.note(&format!("capture-play: {went:?}"));
    let lag = went.as_deref().and_then(go_live_lag);
    p.check(
        lag_in_band(lag),
        &format!(
            "Go live seeks, to a lag of {LEAST_GO_LIVE_LAG_SECS} s to {MOST_GO_LIVE_LAG_SECS} s: {lag:?}"
        ),
    );

    // 4. The stop, the end with the same player, and the end of playback.
    p.idle(PLAY_AFTER_GO_LIVE_SECS)?;
    p.screenshot("capture_play_live")?;
    let stop = p.mark();
    p.click_at(PLAY_STOP_X, PLAY_ROW_Y, "Stop listening")?;
    let stopped = p.wait_for(stop, 30, "the capture to stop", |l| {
        l.contains("listen: capture stopped (User)")
    })?;
    p.check(stopped.is_some(), "the capture stops");
    let frames = stopped.as_deref().and_then(stopped_frames).unwrap_or(0.0);
    let kept = p.wait_for(
        stop,
        MODEL_RUN_SECS_OF_A_CAPTURE,
        "the end with the same player",
        ends_the_keep,
    )?;
    p.check(
        kept.as_deref().is_some_and(keeps_seven_lanes),
        &format!("the song is kept with the same player: {kept:?}"),
    );
    let ended = p.wait_for(stop, 120, "the end of playback", |l| {
        stopped_at(l).is_some()
    })?;
    let end_frame = ended.as_deref().and_then(stopped_at).unwrap_or(0.0);
    p.check(
        plays_to_the_end(frames, end_frame),
        &format!("playback ends at the song's end, {frames} frames: {end_frame}"),
    );
    p.screenshot("capture_play_kept")?;
    let decoded = p.log[stop..]
        .iter()
        .any(|l| l.contains("listen: the stop decoded session"));
    p.check(decoded, "the stop decodes the capture");

    // 5. The checks of the log.
    let log: Vec<String> = p.log[clicked..].to_vec();
    let (playback, unclean) = playback_lines(&log);
    p.check(
        each_playback_clean(&log),
        &format!(
            "each of {} playback lines has no underrun, no held frame and no failed lane: {unclean:?}",
            playback.len()
        ),
    );
    let shows = one_open(&log);
    p.check(
        shows.is_ok(),
        &format!("the click's player plays to the end: lines of lanes shown {shows:?}"),
    );
    let reads: Vec<BlockRead> = log.iter().filter_map(|l| block_read(l)).collect();
    let last = last_block(end_frame);
    let missing = missing_blocks(&reads, &PLAY_LANES, last);
    p.check(
        missing.is_empty(),
        &format!(
            "the {} reads cover each block of each lane to block {last}: missing {missing:?}",
            reads.len()
        ),
    );
    let past = past_the_edge(&reads);
    p.check(
        past.is_empty(),
        &format!("no block is read past the playable edge: {past:?}"),
    );
    if let Some(session) = &session {
        let differ = reads_that_differ(&mut p, &reads, |lane| kept_file(session, lane))?;
        p.check(
            differ.is_empty(),
            &format!(
                "each block that played equals the kept file at its place: {} of {} differ: {differ:?}",
                differ.len(),
                reads.len()
            ),
        );
    }
    let times: Vec<f64> = log.iter().filter_map(|l| stored_secs(l)).collect();
    match guard_measure(&times) {
        Ok(note) => p.note(&note),
        Err(why) => p.check(false, &why),
    }

    // 6. After a reload, the kept song opens complete.
    p.reload()?;
    let again = p.mark();
    let shown = p.wait_for(again, 120, "the kept song to open", |l| {
        l.contains("lanes shown")
    })?;
    p.check(
        p.log[again..]
            .iter()
            .any(|l| l.contains("a complete session opens as stored lanes")),
        "the kept song opens complete after a reload",
    );
    p.check(
        shown
            .as_deref()
            .is_some_and(|l| l.contains("song: 7 lanes shown")),
        &format!("the kept song has 7 lanes: {shown:?}"),
    );
    let errors = p.errors();
    p.check(
        errors.is_empty(),
        &format!("no page errors ({})", errors.len()),
    );
    p.finish()
}

/// The longest wait for the end of a separation of a capture of about
/// 8 s, in seconds.
const MODEL_RUN_SECS_OF_A_CAPTURE: u64 = 600;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_of_a_capture_match_its_time_within_the_tolerance() {
        assert_eq!(FRAMES_BEFORE_SEEN, 44_100.0);
        assert_eq!(MOST_FRAMES_OFF, 22_050.0);
        let seen = 8.0 * 44_100.0 + FRAMES_BEFORE_SEEN;
        assert!(frames_match(seen, 8.0));
        assert!(frames_match(seen + MOST_FRAMES_OFF, 8.0));
        assert!(frames_match(seen - MOST_FRAMES_OFF, 8.0));
        assert!(!frames_match(seen + MOST_FRAMES_OFF + 1.0, 8.0));
        assert!(!frames_match(seen - MOST_FRAMES_OFF - 1.0, 8.0));
        assert!(!frames_match(8.0 * 44_100.0 - MOST_FRAMES_OFF, 8.0));
        assert!(!frames_match(0.0, 8.0));
    }

    #[test]
    fn the_checks_of_the_parts() {
        assert_eq!(file_frames(44.0 + 8.0 * 1_000.0), 1_000.0);
        assert_eq!(file_frames(44.0), 0.0);
        assert!(reload_kept_enough(88_201.0));
        assert!(!reload_kept_enough(88_200.0));
        assert!(opened_within_a_block(176_000.0, 175_959.0));
        assert!(opened_within_a_block(175_959.0 + 44_100.0, 175_959.0));
        assert!(!opened_within_a_block(175_959.0 + 44_101.0, 175_959.0));
        assert!(!opened_within_a_block(0.0, 175_959.0));
        assert!(not_silent(0.5));
        assert!(!not_silent(0.01));
        assert!(!not_silent(0.0));
        assert_eq!(MOST_WASM_GROWTH, 1_048_576.0);
        assert!(memory_flat(8.0e6, 8.0e6));
        assert!(memory_flat(8.0e6, 8.0e6 + MOST_WASM_GROWTH));
        assert!(!memory_flat(8.0e6, 8.0e6 + MOST_WASM_GROWTH + 1.0));
        assert!(pick_has_sound(Some(
            "listen: the stream of the pick: Checked { tab: Ready, .. }"
        )));
        assert!(pick_has_sound(Some(
            "Checked { tab: NotMuted, voice_processing: false }"
        )));
        assert!(!pick_has_sound(Some(
            "Checked { tab: NoAudio, voice_processing: false }"
        )));
        assert!(!pick_has_sound(None));
        assert!(tries_the_tab_route(false));
        assert!(!tries_the_tab_route(true));
    }

    /// Finding 2-3, 2-18 and the mutants of review round 2.
    #[test]
    fn the_need_the_visibility_and_the_replies() {
        assert_eq!(requires_tab_capture(Some("tab-capture")), Ok(true));
        assert_eq!(
            requires_tab_capture(Some("gpu, tab-capture ,aac")),
            Ok(true)
        );
        assert_eq!(requires_tab_capture(Some("gpu,aac")), Ok(false));
        assert_eq!(requires_tab_capture(Some("")), Ok(false));
        assert_eq!(requires_tab_capture(None), Ok(false));
        let typo = requires_tab_capture(Some("gpu,tab-captures"));
        assert!(
            typo.as_ref()
                .is_err_and(|e| e.contains("unknown word \"tab-captures\"")),
            "{typo:?}"
        );
        let lines = |l: &[&str]| -> Vec<String> { l.iter().map(|s| s.to_string()).collect() };
        assert!(hidden_in_window(
            Some("hidden"),
            &lines(&["e2e: visibility visible"])
        ));
        assert!(hidden_in_window(
            Some("visible"),
            &lines(&["x e2e: visibility hidden"])
        ));
        assert!(!hidden_in_window(
            Some("visible"),
            &lines(&["e2e: visibility visible"])
        ));
        assert!(!hidden_in_window(None, &[]));
        assert!(is_true(&json!(true)));
        assert!(!is_true(&json!(false)));
        assert!(!is_true(&json!("true")));
        assert!(!is_true(&Value::Null));
        assert_eq!(memory_of(&json!(15_597_568)), 15_597_568.0);
        assert!(memory_of(&Value::Null).is_nan());
        assert!(!memory_flat(memory_of(&Value::Null), 8.0e6));
        assert!(!memory_flat(8.0e6, memory_of(&Value::Null)));
    }

    /// The words of `STEMYLA_REQUIRE` are those of `test_support` (finding 3-5
    /// of review round 3).
    #[test]
    fn the_words_of_the_need_agree_with_test_support() {
        assert_eq!(REQUIRE_WORDS.to_vec(), test_support::words());
    }

    /// A run that does not take the tab route fails under `tab-capture`,
    /// and notes why otherwise; the source tab and the end of a pick
    /// (findings 3-6 and the mutants of review round 3).
    #[test]
    fn the_choice_of_route_and_the_end_of_a_pick() {
        let failed = fallback("the tab route gave no sound", true);
        assert!(
            failed.as_ref().is_err_and(|e| e.contains(
                "has tab-capture, but the tab route did not run: the tab route gave no sound"
            )),
            "{failed:?}"
        );
        assert_eq!(
            fallback("the tab route gave no sound", false),
            Ok("capture: the tab route gave no sound".to_string())
        );
        assert_eq!(
            source_url(Route::Tab, "http://x/s".into()),
            Some("http://x/s".into())
        );
        assert_eq!(source_url(Route::Fake, "http://x/s".into()), None);
        assert!(ends_the_pick(
            "listen: the stream of the pick: Checked { tab: Ready }"
        ));
        assert!(ends_the_pick("listen: the pick failed: NotAllowedError"));
        assert!(ends_the_pick("listen: the capture could not start: x"));
        assert!(!ends_the_pick("listen: capture started"));
    }

    #[test]
    fn the_flags_of_each_route() {
        let fake = fake_device_args(Path::new("/x/mix.wav"));
        assert_eq!(
            fake,
            [
                "--autoplay-policy=no-user-gesture-required",
                "--use-fake-device-for-media-stream",
                "--use-fake-ui-for-media-stream",
                "--disable-features=AudioServiceOutOfProcess",
                "--use-file-for-fake-audio-capture=/x/mix.wav",
            ]
        );
        assert_eq!(
            tab_route_args(),
            [
                "--autoplay-policy=no-user-gesture-required",
                "--auto-select-tab-capture-source-by-title=stemyla-capture-source",
            ]
        );
        let page = include_str!("../../e2e/capture_source.html");
        assert!(page.contains(&format!("<title>{SOURCE_TITLE}</title>")));
        assert!(page.contains("/source/mix.wav"));
    }

    #[test]
    fn the_line_of_the_input_route_gives_its_check() {
        let line = "[2.0s] console.info: [app] app/src/lib.rs:4892: listen: the input route starts: input \"Fake Default Audio Input\", output Some(\"Fake Default Audio Output\"), check Fine";
        assert!(starts_the_input_route(line));
        assert_eq!(output_check_of(line), Some("Fine"));
        let other = "listen: input Some(\"a\"), output None, check Unknown";
        assert!(!starts_the_input_route(other));
        assert_eq!(output_check_of(other), None);
        assert_eq!(INPUT_STOP_Y, 36.0, "rows 29 to 44 of \"Stop listening\"");
    }

    /// Finding 1-22 of review round 1 of M4: the check of `run_input`
    /// passes only a start with a fine output.
    #[test]
    fn only_a_fine_check_passes_the_start_of_the_input_route() {
        let start = "listen: the input route starts: input \"bh\", output None, check ";
        assert!(starts_with_a_fine_output(Some(&format!("{start}Fine"))));
        assert!(!starts_with_a_fine_output(Some(&format!("{start}Unknown"))));
        assert!(!starts_with_a_fine_output(Some(&format!("{start}Refuse"))));
        assert!(
            !starts_with_a_fine_output(Some("listen: input Some(\"a\"), check Fine")),
            "not the line of the start"
        );
        assert!(!starts_with_a_fine_output(None), "no line");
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
        assert_eq!(
            kept_line("17958"),
            "song kept in browser storage as session 17958"
        );
    }

    /// Test 18 of M2 of graphs-while-live: the line of the wave of the
    /// original lane passes only as the waveform of the kept song.
    #[test]
    fn the_line_of_the_original_wave_is_checked_against_the_kept_frames() {
        let line = |columns: u32, column_frames: u32, frames: u32| {
            format!(
                "[9.0s] console.info: [app::listen::growing] app/src/listen/growing.rs:275: \
                 listen: the original lane has {columns} columns of {column_frames} frames, \
                 {frames} frames"
            )
        };
        let good = line(1_378, 256, 352_768);
        assert_eq!(
            original_wave_of(&good),
            Some((1_378.0, 256.0, 352_768.0)),
            "the three numbers"
        );
        assert_eq!(original_wave_ok(Some(&good), 352_800.0), Ok(()));
        assert_eq!(
            original_wave_ok(Some(&line(1_378, 256, 352_000)), 352_000.0),
            Ok(()),
            "a trimmed song: the wave ends at the kept frames"
        );
        assert_eq!(
            original_wave_ok(Some(&line(4_096, 512, 2_097_152)), 2_097_663.0),
            Ok(()),
            "the most columns, of 512 frames, and a gap of 511 frames"
        );
        assert_eq!(original_wave_ok(Some(&line(1, 256, 256)), 256.0), Ok(()));
        let bad = [
            (None, 352_800.0, "no line"),
            (
                Some("listen: the original lane has 3 columns of 256 frames".to_string()),
                768.0,
                "a line with two numbers",
            ),
            (Some(line(0, 256, 0)), 100.0, "0 columns"),
            (
                Some(line(4_097, 256, 1_048_832)),
                1_048_832.0,
                "4,097 columns",
            ),
            (
                Some(line(1_176, 300, 352_800)),
                352_800.0,
                "columns of 300 frames",
            ),
            (
                Some(line(2_756, 128, 352_768)),
                352_800.0,
                "columns of 128 frames",
            ),
            (
                Some(line(459, 768, 352_512)),
                352_800.0,
                "columns of 3 times 256 frames",
            ),
            (
                Some(line(1_378, 256, 352_769)),
                352_800.0,
                "frames past the columns",
            ),
            (
                Some(line(1_378, 256, 352_768)),
                352_767.0,
                "frames past the kept frames",
            ),
            (
                Some(line(1_378, 256, 352_768)),
                353_024.0,
                "a gap of one column",
            ),
            (
                Some(line(1_000, 256, 256_000)),
                352_800.0,
                "a gap of more columns",
            ),
        ];
        for (line, kept, why) in bad {
            assert!(original_wave_ok(line.as_deref(), kept).is_err(), "{why}");
        }
    }

    /// Test 18 of M4 of graphs-while-live: the line of the stem lanes
    /// passes only as the waveforms of its stored frames.  Test 15 of M5:
    /// each rule reads the line of the link ("listen: ") and the line of
    /// the separator ("separator: ") the same.
    #[test]
    fn the_line_of_the_stem_lanes_is_checked_against_its_stored_frames() {
        let line_of = |stored: u32, column_frames: u32, lanes: [(u32, &str); 6]| {
            let lanes: Vec<String> = stem_protocol::STEMS
                .iter()
                .zip(lanes)
                .map(|(name, (columns, peak))| format!("{name} {columns} (peak {peak})"))
                .collect();
            format!(
                "[9.0s] console.info: [app::listen::growing] app/src/listen/growing.rs:380: \
                 listen: the stem lanes at {stored} stored frames have columns of \
                 {column_frames} frames: {}",
                lanes.join(", ")
            )
        };
        let peaks = ["0.412", "0.731", "0.000", "0.500", "1.000", "0.001"];
        let line = |stored: u32, column_frames: u32, columns: u32| {
            line_of(stored, column_frames, peaks.map(|peak| (columns, peak)))
        };
        let good = line(20_000, 256, 78);
        assert_eq!(
            stem_waves_of(&good),
            Some(StemLanes {
                stored: 20_000.0,
                column_frames: 256.0,
                stems: vec![
                    (78.0, 0.412),
                    (78.0, 0.731),
                    (78.0, 0.0),
                    (78.0, 0.5),
                    (78.0, 1.0),
                    (78.0, 0.001)
                ]
            }),
            "the numbers of the line"
        );
        // The form that test 16 of `app/src/listen.rs` pins, after the
        // prefix of the link: change the two together.  This test does not
        // read the code of the app.
        assert_eq!(
            good.split_once("growing.rs:380: listen: ")
                .map(|(_, line)| line),
            Some(
                "the stem lanes at 20000 stored frames have columns of 256 frames: \
                 bass 78 (peak 0.412), drums 78 (peak 0.731), other 78 (peak 0.000), \
                 vocals 78 (peak 0.500), guitar 78 (peak 1.000), piano 78 (peak 0.001)"
            )
        );
        assert_eq!(stem_waves_ok(&good), Ok(()));
        // The line of a normal separation, as the separator logs it.
        let of_separator = |line: &str| {
            let separated = line.replace(
                "[app::listen::growing] app/src/listen/growing.rs:380: listen: ",
                "[app::separator] app/src/separator.rs:420: separator: ",
            );
            assert_ne!(separated, line, "the line has the prefix of the link");
            separated
        };
        let separated = of_separator(&good);
        assert!(
            separated.contains("separator: the stem lanes at 20000 stored frames")
                && !separated.contains("listen"),
            "{separated}"
        );
        assert_eq!(stem_waves_of(&separated), stem_waves_of(&good));
        assert_eq!(stem_waves_ok(&separated), Ok(()));
        assert_eq!(stem_waves_ok(&line(256, 256, 1)), Ok(()), "one column");
        assert_eq!(
            stem_waves_ok(&line(868, 256, 4)),
            Ok(()),
            "the last stored: a short last column"
        );
        assert_eq!(
            stem_waves_ok(&line(1_048_932, 512, 2_049)),
            Ok(()),
            "after a join, the short last column completes a joined column"
        );
        assert_eq!(
            stem_waves_ok(&line(1_049_087, 512, 2_048)),
            Ok(()),
            "after a join, less than one joined column lacks"
        );
        assert_eq!(
            stem_waves_ok(&line(2_097_152, 512, 4_096)),
            Ok(()),
            "the most columns"
        );
        let mut unequal = peaks.map(|peak| (78, peak));
        unequal[3].0 = 77;
        let peaks_of =
            |peaks: [&'static str; 6]| line_of(20_000, 256, peaks.map(|peak| (78, peak)));
        let bad = [
            (
                good.split(" have columns")
                    .next()
                    .unwrap_or_default()
                    .into(),
                "a line with no column size",
            ),
            (good.replace("guitar", "kazoo"), "a stem of STEMS lacks"),
            (good.replace(" (peak 0.500)", ""), "a stem with no peak"),
            (line(20_000, 300, 66), "columns of 300 frames"),
            (line(20_000, 128, 156), "columns of 128 frames"),
            (line(20_000, 768, 26), "columns of 3 times 256 frames"),
            (line_of(20_000, 256, unequal), "a stem with fewer columns"),
            (line(100, 256, 0), "no column"),
            (line(1_048_832, 256, 4_097), "4,097 columns"),
            (line(20_000, 256, 80), "columns past the stored frames"),
            (
                line(19_712, 256, 78),
                "columns one first column past the stored frames",
            ),
            (line(20_224, 256, 78), "a gap of one column"),
            (line(1_049_088, 512, 2_048), "a gap of one joined column"),
            (peaks_of(["0.000"; 6]), "each stem is silent"),
            (
                peaks_of(["0.412", "0.731", "0.000", "1.001", "1.000", "0.001"]),
                "a peak above 1",
            ),
            (
                peaks_of(["0.412", "-0.731", "0.000", "0.500", "1.000", "0.001"]),
                "a peak below 0",
            ),
            (
                peaks_of(["0.412", "NaN", "0.000", "0.500", "1.000", "0.001"]),
                "a peak that is no number",
            ),
        ];
        for (line, why) in bad {
            assert!(stem_waves_ok(&line).is_err(), "{why}: {line}");
            let separated = of_separator(&line);
            assert!(stem_waves_ok(&separated).is_err(), "{why}: {separated}");
        }
    }

    /// The checks of `capture-separate` on what its page scripts return.
    #[test]
    fn the_checks_of_capture_separate() {
        let sizes = |b: f64, d: f64| json!({"bass.wav.part": b, "drums.wav.part": d});
        assert!(a_part_grew(&sizes(44.0, 44.0), &sizes(44.0, 400.0)));
        assert!(
            a_part_grew(&json!({}), &sizes(44.0, 44.0)),
            "a new file grew from nothing"
        );
        assert!(!a_part_grew(&sizes(400.0, 400.0), &sizes(400.0, 400.0)));
        assert!(!a_part_grew(&sizes(400.0, 400.0), &json!({})));
        // The worker's order, whose first name is not first in name order
        // (finding 1-4 of review round 1).
        let names = ["vocals", "bass", "drums", "other", "guitar", "piano"];
        let hashes: serde_json::Map<String, Value> = names
            .iter()
            .map(|n| (format!("{n}.wav"), json!(format!("h-{n}"))))
            .collect();
        let all = json!({"stems": names, "hashes": hashes});
        let got = six_stem_hashes(&all);
        assert_eq!(got.as_ref().map(Vec::len), Some(6));
        let in_order: Vec<(String, String)> =
            ["bass", "drums", "guitar", "other", "piano", "vocals"]
                .iter()
                .map(|n| (format!("{n}.wav"), format!("h-{n}")))
                .collect();
        assert_eq!(got, Some(in_order), "in name order");
        let five = json!({"stems": &names[..5], "hashes": hashes});
        assert_eq!(six_stem_hashes(&five), None, "meta lists five stems");
        let mut missing = hashes.clone();
        missing.remove("piano.wav");
        let one_file_less = json!({"stems": names, "hashes": missing});
        assert_eq!(six_stem_hashes(&one_file_less), None, "a stem has no file");
        assert!(shows_six_stems("[14.6s] console.info: song: 7 lanes shown"));
        assert!(!shows_six_stems(
            "[13.5s] console.info: song: 1 lanes shown"
        ));
        assert!(!shows_six_stems("song: opened at 44100 Hz"));
        assert_eq!(SEPARATE_LISTEN_SECS, 8.0);
    }

    /// The lines, the waits and the compares of `capture-separate`, as
    /// pure functions (the mutants of review round 1 of M2).
    #[test]
    fn the_lines_waits_and_compares_of_capture_separate() {
        assert!(ends_the_model_load("separator: model loaded in 0.6 s"));
        assert!(ends_the_model_load("the model could not be loaded: x"));
        assert!(ends_the_model_load("PAGE ERROR: x"));
        assert!(!ends_the_model_load("separator: kernels: matmul s64"));
        assert!(model_loaded(Some("separator: model loaded in 0.6 s")));
        assert!(!model_loaded(Some("the model could not be loaded")));
        assert!(!model_loaded(None));
        let end = "separator: memory: worker wasm 31 MB at the separation's end";
        let start = "separator: memory: worker wasm 31 MB at the separation's start";
        assert!(ends_a_separation(end));
        assert!(ends_a_separation("PAGE ERROR: x"));
        assert!(!ends_a_separation(start));
        assert!(a_separation_ended(Some(end)));
        assert!(!a_separation_ended(Some("PAGE ERROR: x")));
        assert!(!a_separation_ended(None));
        assert!(a_memory_line_of_a_separation(start));
        assert!(a_memory_line_of_a_separation(end));
        assert!(!a_memory_line_of_a_separation(
            "separator: memory: worker wasm 31 MB, model on the GPU 350 MB"
        ));
        assert!(!a_memory_line_of_a_separation("at the separation's end"));
        assert!(shows_six_stems("song: 7 lanes shown"));
        assert!(shows_six_stems(
            "console.info: song: kept with the same player, 7 lanes"
        ));
        assert!(!shows_six_stems("song: kept with the same player, 1 lanes"));
        assert!(!shows_six_stems("song: 7 frames"), "not a lanes line");
        assert!(newer_stems(&json!({"generation": 2}), 1.0));
        assert!(!newer_stems(&json!({"generation": 1}), 1.0));
        assert!(!newer_stems(&json!({"generation": 0}), 1.0));
        assert!(!newer_stems(&json!({}), 0.0));
        let a = Some(vec![("bass.wav".to_string(), "h-1".to_string())]);
        let b = Some(vec![("bass.wav".to_string(), "h-2".to_string())]);
        assert!(same_stems(&a, &a.clone()));
        assert!(!same_stems(&a, &b));
        assert!(!same_stems(&None, &None), "no stems are not the same stems");
        assert!(!same_stems(&None, &a));
        let t0 = Instant::now();
        assert_eq!(deadline(t0, 60), t0 + Duration::from_secs(60));
        let end_at = deadline(t0, 60);
        let names = ["bass", "drums", "other", "vocals", "guitar", "piano"];
        let hashes: serde_json::Map<String, Value> = names
            .iter()
            .map(|n| (format!("{n}.wav"), json!("h")))
            .collect();
        let kept = json!({"stems": names, "hashes": hashes, "generation": 2});
        let older = json!({"stems": names, "hashes": hashes, "generation": 1});
        let none = json!({"stems": [], "hashes": {}, "generation": 2});
        assert!(stems_wait_ends(&kept, 1.0, t0, end_at));
        assert!(
            !stems_wait_ends(&older, 1.0, t0, end_at),
            "an older generation"
        );
        assert!(!stems_wait_ends(&none, 1.0, t0, end_at), "no stems");
        assert!(
            !stems_wait_ends(&none, 1.0, end_at, end_at),
            "at the end, not past it"
        );
        assert!(stems_wait_ends(
            &none,
            1.0,
            end_at + Duration::from_millis(1),
            end_at
        ));
        assert_eq!(listen_waits(), [4.0, 2.0, 2.0]);
        assert_eq!(listen_waits().iter().sum::<f64>(), SEPARATE_LISTEN_SECS);
    }

    /// The lines of `capture-play`, as the page logs them (M3 of
    /// listen-along).
    #[test]
    fn the_lines_of_capture_play_are_read() {
        let start = "[61.2s] console.info: [app::playback] app/src/playback.rs:540: listen: the stems start 21.4 s after the first sound";
        assert_eq!(start_secs(start), Some(21.4));
        assert_eq!(
            start_secs("listen: the stems start after the first sound"),
            None
        );
        let clean = "playback: lanes from storage 7 of 7, read-ahead 10.5 MiB, underruns 0 (callbacks), missed lane frames 0, held 0 frames, failed lanes 0, lanes read 7, reads 40, read p50 1.0 ms, p99 3.0 ms";
        assert!(playback_clean(clean));
        for (from, to) in [
            ("underruns 0", "underruns 2"),
            ("held 0", "held 512"),
            ("failed lanes 0", "failed lanes 1"),
        ] {
            assert!(!playback_clean(&clean.replace(from, to)), "{to}");
        }
        assert!(
            !playback_clean("playback: lanes from storage 7 of 7"),
            "no counts"
        );
        let stored = "[30.0s] console.info: [app::listen::growing] x: listen: stored 294400 frames 21.03 s after the first sound";
        assert_eq!(stored_secs(stored), Some(21.03));
        assert_eq!(stored_secs("playback: 294400 frames 21.03 s"), None);
        let live = "console.info: listen: go live to frame 1660348 from 1600000, edge 2000000, 0.52 s after the last stored, 18.3 s behind the music";
        assert_eq!(go_live_lag(live), Some(18.3));
        assert_eq!(go_live_lag("listen: go live does nothing"), None);
        assert_eq!(
            stopped_at("console.info: playback: playing stopped at frame 3528000"),
            Some(3_528_000.0)
        );
        assert_eq!(stopped_at("playback: lanes from storage 7 of 7"), None);
    }

    fn read(block: u64, lane: &str, edge: u64, growing: bool) -> BlockRead {
        BlockRead {
            block,
            lane: lane.into(),
            bytes: (44, 44 + 4 * 32_768),
            edge,
            growing,
            sha256: "ab".into(),
        }
    }

    #[test]
    fn the_reads_of_capture_play_are_read_and_checked() {
        let line = "[70.1s] console.info: checkreads: block 3 lane original bytes 786476..1048620 edge 294912 growing true first-failed 0 sha256 00ff";
        assert_eq!(
            block_read(line),
            Some(BlockRead {
                block: 3,
                lane: "original".into(),
                bytes: (786_476, 1_048_620),
                edge: 294_912,
                growing: true,
                sha256: "00ff".into(),
            })
        );
        assert_eq!(
            block_read(&line.replace("growing true", "growing false")).map(|r| r.growing),
            Some(false)
        );
        assert_eq!(
            block_read("checkreads: block 3 lane bass"),
            None,
            "cut short"
        );
        assert_eq!(block_read("playback: block 3"), None);
        assert_eq!(stem_file("17", "bass"), "sessions/17/stems/bass.wav");
        assert_eq!(kept_file("17", "bass"), stem_file("17", "bass"));
        assert_eq!(kept_file("17", "original"), "sessions/17/src/0.wav");
        let reads = vec![
            read(0, "bass", 65_536, true),
            read(1, "bass", 65_536, true),
            read(0, "original", 65_536, true),
        ];
        assert_eq!(
            missing_blocks(&reads, &["bass", "original"], 1),
            ["original 1"]
        );
        assert!(missing_blocks(&reads, &["bass"], 1).is_empty());
        let past = vec![
            read(1, "bass", 65_536, true),
            read(2, "bass", 65_536, true),
            read(2, "bass", 70_000, false),
        ];
        assert_eq!(
            past_the_edge(&past),
            [&past[1]],
            "block 2 ends at 98,304, past 65,536, while the song grew"
        );
    }

    #[test]
    fn the_guard_of_go_live_is_twice_the_latest_lateness_and_at_least_1_s() {
        let step = PLAY_STEP_SECS;
        let times = [21.0, 21.0 + step + 0.4, 21.0 + 2.0 * step + 0.3];
        let late = latest_lateness(&times, step);
        assert!(late.is_some_and(|l| (l - 0.4).abs() < 1e-9), "{late:?}");
        assert_eq!(latest_lateness(&[21.0], step), None);
        assert_eq!(go_live_guard(0.3), 1.0);
        assert_eq!(go_live_guard(0.8), 1.6);
        assert_eq!(go_live_guard(-2.0), 1.0);
    }

    /// The page's default chunk and overlap are `roformer`'s, and the step
    /// of `capture-play` is theirs (review round 1 of M3, findings 1-5
    /// and 1-14).
    #[test]
    fn the_page_takes_the_chunk_and_the_overlap_of_the_model() {
        assert_eq!(stem_protocol::DEFAULT_CHUNK, roformer::CHUNK);
        assert_eq!(stem_protocol::DEFAULT_OVERLAP, roformer::OVERLAP);
        assert_eq!(PLAY_STEP_SECS, 294_400.0 / 44_100.0, "6.68 s");
    }

    /// The page's stem order is the model's, and the lanes of
    /// `capture-play` follow it (review round 2 of M3, finding 2-3).
    #[test]
    fn the_page_takes_the_stem_order_of_the_model() {
        assert_eq!(stem_protocol::STEMS, roformer::STEMS);
        assert_eq!(
            PLAY_LANES,
            [
                "bass", "drums", "other", "vocals", "guitar", "piano", "original"
            ]
        );
    }

    /// The measure of the guard needs two `stored` lines with a time
    /// (review round 1 of M3, finding 1-7).
    #[test]
    fn the_measure_of_the_guard_needs_two_stored_times() {
        let step = PLAY_STEP_SECS;
        let note = guard_measure(&[21.0, 21.0 + step + 0.4]).expect("a measure");
        assert!(note.contains("came 0.40 s late"), "{note}");
        assert!(note.contains("guard 1.00 s"), "{note}");
        let late = guard_measure(&[21.0, 21.0 + step + 0.8]).expect("a measure");
        assert!(late.contains("guard 1.60 s"), "{late}");
        assert!(guard_measure(&[21.0]).is_err(), "one time");
        assert!(guard_measure(&[]).is_err(), "no time");
    }

    /// The checks of `run_play`, as pure functions (review round 1 of M3,
    /// the missed mutants of `run_play`).
    #[test]
    fn the_checks_of_capture_play_pass_only_a_clean_run() {
        assert!(starts_in_time(Some(20.0)));
        assert!(starts_in_time(Some(MOST_START_SECS)));
        assert!(!starts_in_time(Some(MOST_START_SECS + 0.1)));
        assert!(!starts_in_time(None));

        assert!(lag_in_band(Some(18.8)));
        assert!(lag_in_band(Some(LEAST_GO_LIVE_LAG_SECS)));
        assert!(lag_in_band(Some(MOST_GO_LIVE_LAG_SECS)));
        assert!(!lag_in_band(Some(LEAST_GO_LIVE_LAG_SECS - 0.1)));
        assert!(!lag_in_band(Some(MOST_GO_LIVE_LAG_SECS + 0.1)));
        assert!(!lag_in_band(None));

        assert!(ends_the_keep("song: kept with the same player, 7 lanes"));
        assert!(!ends_the_keep("song: 7 lanes shown"));
        assert!(ends_the_keep("PAGE ERROR: lloyd"));
        assert!(!ends_the_keep("listen: stored 294400 frames"));

        assert!(keeps_seven_lanes(
            "console.info: song: kept with the same player, 7 lanes"
        ));
        assert!(!keeps_seven_lanes(
            "song: kept with the same player, 1 lanes"
        ));
        assert!(!keeps_seven_lanes(
            "song: kept with the same player, 17 lanes"
        ));
        assert!(!keeps_seven_lanes("song: 7 lanes shown"));
        assert!(!keeps_seven_lanes("PAGE ERROR: lloyd"));

        assert!(plays_to_the_end(1_000.0, 1_000.0));
        assert!(plays_to_the_end(1_000.0, 1_200.0));
        assert!(!plays_to_the_end(1_000.0, 999.0));
        assert!(!plays_to_the_end(0.0, 10.0), "no frames");

        let line = |u: u32, h: u32| {
            format!("playback: lanes from storage 7, underruns {u}, held {h}, failed lanes 0, ok")
        };
        let clean = vec![line(0, 0), line(0, 0)];
        assert!(each_playback_clean(&clean));
        let (playback, unclean) = playback_lines(&clean);
        assert_eq!((playback.len(), unclean.len()), (2, 0));
        let dirty = vec![line(0, 0), line(1, 0), "listen: stored".to_string()];
        let (playback, unclean) = playback_lines(&dirty);
        assert_eq!(playback.len(), 2);
        assert_eq!(unclean, [&dirty[1]]);
        assert!(!each_playback_clean(&dirty));
        assert!(!each_playback_clean(&[line(0, 3)]), "held");
        assert!(!each_playback_clean(&[]), "no playback line");

        let shown = |n: usize| -> Vec<String> {
            (0..n).map(|_| "song: 7 lanes shown".to_string()).collect()
        };
        assert_eq!(one_open(&shown(1)), Ok(()));
        assert_eq!(one_open(&shown(2)), Err(2));
        assert_eq!(one_open(&shown(0)), Err(0));

        assert_eq!(last_block(5_000_000.0), 152);
        assert_eq!(last_block(32_768.0), 0);
        assert_eq!(last_block(32_769.0), 1);
        assert_eq!(last_block(0.0), 0);

        let reads = [read(0, "bass", 32_768, true), read(1, "bass", 65_536, true)];
        let same = [json!("ab"), json!("ab")];
        assert!(blocks_that_differ(&reads, &same).is_empty());
        let one_differs = [json!("ab"), json!("cd")];
        assert_eq!(blocks_that_differ(&reads, &one_differs), ["bass 1"]);
        assert_eq!(
            blocks_that_differ(&reads, &same[..1]),
            ["1 hashes for 2 reads"]
        );
        // More hashes than reads fails too (review round 2 of M3, finding
        // 2-11).
        let three = [json!("ab"), json!("ab"), json!("ab")];
        assert_eq!(blocks_that_differ(&reads, &three), ["3 hashes for 2 reads"]);
    }

    /// The source WAV is the 16-bit mix, and goes with its folder when
    /// dropped.
    #[test]
    fn the_source_wav_is_written_and_goes_when_dropped() {
        let source = SourceWav::write().expect("written");
        let dir = source.dir().to_path_buf();
        let bytes = std::fs::read(source.wav()).expect("the WAV");
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), 1, "PCM");
        assert_eq!(u16::from_le_bytes([bytes[34], bytes[35]]), 16, "16 bits");
        assert!(
            bytes.len() > 44 + 4 * 44_100,
            "the mix: {} bytes",
            bytes.len()
        );
        drop(source);
        assert!(!dir.exists(), "the folder goes");
    }
}

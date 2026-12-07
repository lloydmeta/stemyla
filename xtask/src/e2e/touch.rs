//! `xtask e2e touch`: real touch input on the built page, in Chrome's
//! emulation of a phone (TD-125).  No model and no GPU.  Chrome only:
//! desktop Safari has no touch events.
//!
//! It drops two stems, so that the Storage menu has a kept song.  Then it
//! sends WebDriver touches, and checks:
//!
//! * a tap: the page keeps the default of its start and end, and Chrome
//!   sends a `click`;
//! * a pinch: the page does not zoom or pan;
//! * a tap on Storage, then on "Rename…": eframe's text agent has the focus
//!   inside the `click` of the tap, which iOS needs to show its keyboard.
//!
//! It sends no drag, double tap or long press.  In this emulation none of
//! them can fail: the page cannot scroll and has no text, Chrome turns off
//! double-tap zoom, and a WebDriver long press gives a `click`, not a
//! `contextmenu`.  TD-125 lists them for the iPhone.  The emulation has a
//! pixel ratio of 1: at 3, Chrome gives the canvas a backing store of the
//! CSS size, and egui lays out a third of the screen.  Neither Chrome nor
//! this scenario shows a keyboard (TD-125).

use super::{Opts, Page, start_server, synth_stems};
use crate::drivers::Browser;
use crate::webdriver::{Phone, finger};
use anyhow::{Result, bail};

/// Why `e2e touch` refuses a browser other than Chrome.
const NEEDS_CHROME: &str =
    "e2e touch needs Chrome: only Chrome emulates a phone, and desktop Safari has no touch events";

/// Refuses `scenario` `touch` in a browser other than Chrome.  `Opts::parse`
/// calls it, so a Safari run stops before any of its own setup.
pub(super) fn needs_chrome(scenario: &str, browser: Browser) -> Result<()> {
    if scenario == "touch" && browser != Browser::Chrome {
        bail!(NEEDS_CHROME);
    }
    Ok(())
}
use serde_json::{Value, json};

/// The phone that Chrome emulates: the viewport of an iPhone 14, at a
/// pixel ratio of 1 (see the module docs).
const PHONE: Phone = Phone {
    width: 390,
    height: 844,
    pixel_ratio: 1.0,
};

/// A point of the canvas below the lanes, where a touch hits no widget.
const EMPTY: (f64, f64) = (195.0, 600.0);

/// The Storage button of the phone's layout, in CSS pixels.
const STORAGE: (f64, f64) = (151.0, 35.0);

/// "Rename…" of the first kept song in the Storage menu.
const RENAME: (f64, f64) = (41.0, 121.0);

/// How long a finger rests for a tap, in ms.
const TAP_MS: u64 = 100;

/// Records what the page does with each touch and click.  A listener at the
/// capture phase of `window` runs first, so it reads `defaultPrevented`
/// after the dispatch ends.  A listener on the canvas records the focus
/// at each click, after the app's capture listener on `<body>` ran.
const PROBE: &str = "
    const canvas = document.getElementById('stem_explorer');
    const probe = { touches: [], clicks: [] };
    window.__touch = probe;
    for (const type of ['touchstart', 'touchend']) {
        window.addEventListener(type, (e) => {
            setTimeout(() => probe.touches.push({ type, prevented: e.defaultPrevented }), 0);
        }, true);
    }
    canvas.addEventListener('click', () => {
        const agent = canvas.nextElementSibling;
        probe.clicks.push({
            agent: document.activeElement === agent && agent !== null && agent.tagName === 'INPUT',
        });
    });
    return true;";

/// The page's state that a touch must not change, and the probe's record
/// since the last view.
const VIEW: &str = "
    const selection = window.getSelection();
    const probe = window.__touch;
    const record = { touches: probe.touches, clicks: probe.clicks };
    probe.touches = [];
    probe.clicks = [];
    return {
        scroll_x: window.scrollX,
        scroll_y: window.scrollY,
        scale: window.visualViewport.scale,
        offset_left: window.visualViewport.offsetLeft,
        offset_top: window.visualViewport.offsetTop,
        selected: selection ? selection.toString() : '',
        record,
    };";

/// Whether the page is as a touch must leave it: not scrolled, not zoomed,
/// and with no text selected.  `view` is the result of [`VIEW`].
pub(super) fn untouched(view: &Value) -> bool {
    let zero = |key: &str| view[key].as_f64() == Some(0.0);
    zero("scroll_x")
        && zero("scroll_y")
        && zero("offset_left")
        && zero("offset_top")
        && view["scale"].as_f64() == Some(1.0)
        && view["selected"].as_str() == Some("")
}

/// Whether the record of [`VIEW`] holds a start and an end of a touch,
/// and no touch with its default cancelled.
pub(super) fn touches_keep_their_default(view: &Value) -> bool {
    let touches = view["record"]["touches"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let has = |kind: &str| touches.iter().any(|t| t["type"] == kind);
    has("touchstart") && has("touchend") && touches.iter().all(|t| t["prevented"] == json!(false))
}

/// The clicks in the record of [`VIEW`], each as whether the text agent had
/// the focus at the click.
pub(super) fn clicks(view: &Value) -> Vec<bool> {
    view["record"]["clicks"]
        .as_array()
        .map(|clicks| clicks.iter().map(|c| c["agent"] == json!(true)).collect())
        .unwrap_or_default()
}

pub(super) fn run(o: &Opts) -> Result<()> {
    needs_chrome(&o.scenario, o.browser)?;
    let stems = synth_stems(&o.out)?;
    let base = start_server(&o.dist, vec![("/stems/".into(), stems)], &["console.js"])?;
    let mut p = Page::open_phone(o, base, "index.html", PHONE)?;
    let ready = p.wait_for(0, 60, "the app to start", |l| l.contains("separator: "))?;
    p.check(ready.is_some(), "the app started");
    keep_a_song(&mut p)?;
    p.session.execute(PROBE, json!([]))?;
    p.screenshot("touch_loaded")?;

    let tap = touch(&mut p, vec![finger("one", EMPTY, &[], 0, TAP_MS)], "a tap")?;
    p.check(
        touches_keep_their_default(&tap),
        "a tap keeps the default of its start and end",
    );
    p.check(
        clicks(&tap) == [false],
        "a tap gives one click, with no text agent focused",
    );

    let (x, y) = EMPTY;
    let pinch = vec![
        finger("one", (x - 20.0, y), &[(x - 150.0, y)], 300, 0),
        finger("two", (x + 20.0, y), &[(x + 150.0, y)], 300, 0),
    ];
    let pinched = touch(&mut p, pinch, "a pinch")?;
    p.check(untouched(&pinched), "a pinch does not zoom or pan the page");

    let storage = finger("one", STORAGE, &[], 0, TAP_MS);
    touch(&mut p, vec![storage], "a tap on Storage")?;
    p.screenshot("touch_storage")?;
    let rename = finger("one", RENAME, &[], 0, TAP_MS);
    let rename = touch(&mut p, vec![rename], "a tap on Rename…")?;
    p.screenshot("touch_rename")?;
    p.check(
        clicks(&rename) == [true],
        &format!(
            "the click of the tap on Rename… has the text agent focused: {:?}",
            clicks(&rename)
        ),
    );
    let errors = p.errors();
    p.check(
        errors.is_empty(),
        &format!("no page errors ({})", errors.len()),
    );
    p.finish()
}

/// Drops two stems, so that the Storage menu has a kept song.
fn keep_a_song(p: &mut Page) -> Result<()> {
    let names = ["drums", "bass"];
    let urls: Vec<String> = names.iter().map(|n| format!("/stems/{n}.wav")).collect();
    let files: Vec<String> = names.iter().map(|n| format!("{n}.wav")).collect();
    let drop: Vec<(&str, &str, &str)> = urls
        .iter()
        .zip(&files)
        .map(|(u, f)| (u.as_str(), f.as_str(), "audio/wav"))
        .collect();
    let from = p.mark();
    p.drop_files(&drop)?;
    let kept = p.wait_for(from, 60, "the dropped stems to be kept", |l| {
        l.contains("song kept in browser storage as session")
    })?;
    p.check(kept.is_some(), "the dropped stems open and are kept");
    p.idle(1.0)
}

/// Sends the touch of `fingers` and lets the page settle.  It gives the
/// view, with the probe's record of the touch.
fn touch(p: &mut Page, fingers: Vec<Value>, what: &str) -> Result<Value> {
    p.session.touch(fingers)?;
    p.idle(0.5)?;
    let view = p.session.execute(VIEW, json!([]))?;
    p.note(&format!("after {what}: {view}"));
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(scale: f64, scroll_y: f64, selected: &str, record: Value) -> Value {
        json!({
            "scroll_x": 0, "scroll_y": scroll_y, "scale": scale,
            "offset_left": 0, "offset_top": 0, "selected": selected, "record": record,
        })
    }

    /// A scroll, a zoom, a pan or a selection each makes the page touched.
    #[test]
    fn a_scroll_a_zoom_or_a_selection_is_seen() {
        let record = json!({ "touches": [], "clicks": [] });
        assert!(untouched(&view(1.0, 0.0, "", record.clone())));
        assert!(!untouched(&view(1.25, 0.0, "", record.clone())));
        assert!(!untouched(&view(1.0, 40.0, "", record.clone())));
        assert!(!untouched(&view(1.0, 0.0, "lloyd", record.clone())));
        let mut panned = view(1.0, 0.0, "", record);
        panned["offset_top"] = json!(12);
        assert!(!untouched(&panned));
    }

    /// A tap keeps its default only when its start and end are both there
    /// and neither has its default cancelled.
    #[test]
    fn a_cancelled_or_missing_touch_is_seen() {
        let touch = |kind: &str, prevented: bool| json!({ "type": kind, "prevented": prevented });
        let with =
            |touches: Vec<Value>| view(1.0, 0.0, "", json!({ "touches": touches, "clicks": [] }));
        assert!(touches_keep_their_default(&with(vec![
            touch("touchstart", false),
            touch("touchend", false)
        ])));
        assert!(!touches_keep_their_default(&with(vec![
            touch("touchstart", false),
            touch("touchend", true)
        ])));
        assert!(!touches_keep_their_default(&with(vec![touch(
            "touchstart",
            false
        )])));
        assert!(!touches_keep_their_default(&with(vec![])));
    }

    /// The clicks give the focus of the text agent at each one.
    #[test]
    fn clicks_come_from_the_record() {
        let record = json!({
            "touches": [],
            "clicks": [{ "agent": false }, { "agent": true }],
        });
        assert_eq!(clicks(&view(1.0, 0.0, "", record)), [false, true]);
    }
}

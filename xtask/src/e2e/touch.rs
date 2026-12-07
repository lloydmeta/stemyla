//! `xtask e2e touch`: real touch input on the built page, in Chrome's
//! emulation of a phone (TD-125).  No model and no GPU.  Chrome only:
//! desktop Safari has no touch events.
//!
//! It drops two stems, so that the Storage menu has a kept song.  Then it
//! sends WebDriver touches, and checks after each one that the page did not
//! scroll or zoom, and that no text is selected:
//!
//! * a tap: the page keeps the default of its start and end, and Chrome
//!   sends a `click`;
//! * a drag, a pinch, a double tap and a long press;
//! * a tap on Storage, then on "Rename…": eframe's text agent has the focus
//!   inside the `click` of the tap, which iOS needs to show its keyboard.
//!
//! Each context menu of a long press has its default cancelled.  The
//! emulation has a pixel ratio of 1: at 3, Chrome gives the canvas a
//! backing store of the CSS size, and egui lays out a third of the screen.
//! Neither Chrome nor this scenario shows a keyboard (TD-124).

use super::{Opts, Page, start_server, synth_stems};
use crate::drivers::Browser;
use crate::webdriver::{Phone, finger};
use anyhow::{Result, bail};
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

/// How long a finger rests for a long press, in ms: longer than the
/// 500 ms after which a browser sends `contextmenu`.
const LONG_PRESS_MS: u64 = 1200;

/// Records what the page does with each touch and click.  A listener at the
/// capture phase of `window` runs first, so it reads `defaultPrevented`
/// after the dispatch ends.  A listener on the canvas records the focus
/// at each click, after the app's capture listener on `<body>` ran.
const PROBE: &str = "
    const canvas = document.getElementById('stem_explorer');
    const probe = { touches: [], clicks: [], menus: [] };
    window.__touch = probe;
    for (const type of ['touchstart', 'touchend']) {
        window.addEventListener(type, (e) => {
            setTimeout(() => probe.touches.push({ type, prevented: e.defaultPrevented }), 0);
        }, true);
    }
    window.addEventListener('contextmenu', (e) => {
        setTimeout(() => probe.menus.push({ prevented: e.defaultPrevented }), 0);
    }, true);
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
    const record = { touches: probe.touches, clicks: probe.clicks, menus: probe.menus };
    probe.touches = [];
    probe.clicks = [];
    probe.menus = [];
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

/// Whether each context menu in the record of [`VIEW`] had its default
/// cancelled, so no callout shows.
pub(super) fn menus_cancelled(view: &Value) -> bool {
    view["record"]["menus"]
        .as_array()
        .is_none_or(|menus| menus.iter().all(|m| m["prevented"] == json!(true)))
}

pub(super) fn run(o: &Opts) -> Result<()> {
    if o.browser != Browser::Chrome {
        bail!(
            "e2e touch needs Chrome: only Chrome emulates a phone, and desktop Safari has no touch events"
        );
    }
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
    let drag = finger(
        "one",
        (x, y + 150.0),
        &[(x, y - 150.0), (x, y - 300.0)],
        100,
        0,
    );
    touch(&mut p, vec![drag], "a drag")?;
    let pinch = vec![
        finger("one", (x - 20.0, y), &[(x - 150.0, y)], 300, 0),
        finger("two", (x + 20.0, y), &[(x + 150.0, y)], 300, 0),
    ];
    touch(&mut p, pinch, "a pinch")?;
    let quick = || vec![finger("one", EMPTY, &[], 0, 40)];
    touch(&mut p, quick(), "the first tap of a double tap")?;
    touch(&mut p, quick(), "the second tap of a double tap")?;
    let long = finger("one", EMPTY, &[], 0, LONG_PRESS_MS);
    let long = touch(&mut p, vec![long], "a long press")?;
    p.check(menus_cancelled(&long), "a long press shows no callout");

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

/// Sends the touch of `fingers`, lets the page settle, and checks that the
/// page is [`untouched`].  It gives the view, with the probe's record of
/// the touch.
fn touch(p: &mut Page, fingers: Vec<Value>, what: &str) -> Result<Value> {
    p.session.touch(fingers)?;
    p.idle(0.5)?;
    let view = p.session.execute(VIEW, json!([]))?;
    p.note(&format!("after {what}: {view}"));
    p.check(
        untouched(&view),
        &format!("after {what}, the page is not scrolled, zoomed or selected"),
    );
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
        let record = json!({ "touches": [], "clicks": [], "menus": [] });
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
        let with = |touches: Vec<Value>| {
            view(
                1.0,
                0.0,
                "",
                json!({ "touches": touches, "clicks": [], "menus": [] }),
            )
        };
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

    /// The clicks give the focus of the text agent at each one, and a
    /// context menu counts only with its default cancelled.
    #[test]
    fn clicks_and_menus_come_from_the_record() {
        let record = json!({
            "touches": [],
            "clicks": [{ "agent": false }, { "agent": true }],
            "menus": [{ "prevented": true }],
        });
        let seen = view(1.0, 0.0, "", record);
        assert_eq!(clicks(&seen), [false, true]);
        assert!(menus_cancelled(&seen));
        let shown = view(1.0, 0.0, "", json!({ "menus": [{ "prevented": false }] }));
        assert!(!menus_cancelled(&shown));
    }
}

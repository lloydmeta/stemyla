//! `e2e separate-play` (M5 of
//! `docs/plans/active/play-while-stemming-files.md`): the stems of an open
//! song play while its separation runs, and the sound goes on through the
//! end of the separation, on the same player.
//!
//! The scenario runs the real model at the default chunk, with
//! `?checkreads=1`.  The song is longer than the run of the model, and it
//! plays from before the click of "Separate 6 stems".  The parts, in order:
//! 1. Drop the song, and click Play.  Drop the model while the song plays.
//! 2. Click "Separate 6 stems".  The live song opens, and its stems play
//!    while they grow.
//! 3. The separation ends.  The page keeps the song on the same player, and
//!    the playhead goes on.
//! 4. Each block of a stem that the reader filled before the end equals
//!    the same bytes of the stem's `.wav` file after the end.

use super::capture::{
    BlockRead, CHECK_READS_QUERY, SAME_PLAYER_LINE, block_read, ends_the_model_load, model_loaded,
    one_open, past_the_edge, reads_that_differ, same_player_lanes, session_of, stem_file,
    stopped_at,
};
use super::{
    FALLBACK_LINES, GPU_AUDIO_ARGS, MODEL_RUN_SECS, Opts, Page, audio_stats, drop_model,
    holds_or_error, long_song, no_fallback_check, number_after, open_song, played_a_second, query,
    start_server, weights_mount,
};
use anyhow::Result;

/// The minutes of the song.  The song must still play when the separation
/// ends, so it is longer than the run of the model.  On the M2 Pro, the
/// model runs at about 1.7 times the speed of the song.  [`slow_run`] fails a
/// run of a slower GPU with its own reason.
pub(super) const SONG_MINUTES: u32 = 2;
/// The frames of the song.
const SONG_FRAMES: f64 = (SONG_MINUTES * 60 * crate::synth::SAMPLE_RATE) as f64;
/// A playhead this near the song's end, in seconds, at the end of the
/// separation, is too near for the check of the end ([`slow_run`]).
const SLOW_RUN_SECS: f64 = 15.0;
/// The page's line of the open of the live song: the 6 stems and the
/// original.
const OPEN_LINE: &str = "song: 7 lanes shown";
/// The start of the page's line of the end of the separation.
const END_LINE: &str = "separator: 6 stems in";
/// The page's line after the end, on each path of the end.
const SHOWN_LINE: &str = "with the stems shown";

/// Whether `line` ends a wait for `text` of the storage path: it holds
/// `text`, the page reports an error, or the separation fell back.
fn holds_or_fails(line: &str, text: &str) -> bool {
    holds_or_error(line, text) || FALLBACK_LINES.iter().any(|f| line.contains(f))
}

/// The place in `log`, at or after `from`, of the first line that holds
/// `text`.
fn line_at(log: &[String], from: usize, text: &str) -> Option<usize> {
    log.iter()
        .skip(from)
        .position(|l| l.contains(text))
        .map(|at| from + at)
}

/// Whether `line` is an "audio stats" line with a playhead.
fn has_a_playhead(line: &str) -> bool {
    !audio_stats(&[line.to_string()], 0).is_empty()
}

/// The reads to compare with the stem files: each read of `log` of a stem
/// lane, while the song grew.  `log` ends before the end line.  An error
/// names each stem with no such read.
fn reads_to_compare(log: &[String]) -> Result<Vec<BlockRead>, String> {
    let reads: Vec<BlockRead> = log
        .iter()
        .filter_map(|l| block_read(l))
        .filter(|r| r.growing && roformer::STEMS.contains(&r.lane.as_str()))
        .collect();
    let unread: Vec<&str> = roformer::STEMS
        .into_iter()
        .filter(|stem| !reads.iter().any(|r| r.lane == *stem))
        .collect();
    if unread.is_empty() {
        Ok(reads)
    } else {
        Err(format!("no read of the growing song for {unread:?}"))
    }
}

/// The frame of the first `playback: playing stopped` line of `log`.
fn first_stop(log: &[String]) -> Option<f64> {
    log.iter().find_map(|l| stopped_at(l))
}

/// Whether a separation that ended with the playhead at `head` was too
/// slow for the check of the end.  A model at or under the speed of the
/// song leaves the playhead at the playable edge, so the play ends soon
/// after the separation.
fn slow_run(head: f64) -> bool {
    SONG_FRAMES - head <= SLOW_RUN_SECS * f64::from(crate::synth::SAMPLE_RATE)
}

/// The verdict on the play through the end of the separation: `Ok` with a
/// note, or `Err` with one reason.  `window` is the log from the click of
/// Play to the "audio stats" line after the end line.  `open` and `end`
/// are the places in `window` of the open of the live song and of the end
/// line.  The rules, in order:
/// * A stop before `open`: the song ended before the stems could play.
/// * The rule of [`slow_run`], on the last playhead from `open` to `end`.
/// * No stop from `open`.
/// * The first playhead after `end` is above the last one before it.
fn play_through_the_end(window: &[String], open: usize, end: usize) -> Result<String, String> {
    if let Some(frame) = first_stop(&window[..open]) {
        return Err(format!(
            "the song ended before the stems could play: playback stopped at frame {frame} before the open of the live song"
        ));
    }
    let before = audio_stats(&window[..end], open).last().map(|s| s.1);
    let after = audio_stats(window, end).first().map(|s| s.1);
    if let Some(head) = before.filter(|head| slow_run(*head)) {
        return Err(format!(
            "the run was too slow for the check of the end: at the end of the separation, the playhead was at frame {head} of {SONG_FRAMES}, within {SLOW_RUN_SECS} s of the song's end"
        ));
    }
    if let Some(frame) = first_stop(&window[open..]) {
        return Err(format!(
            "playback stopped at frame {frame} after the open of the live song"
        ));
    }
    match before.zip(after) {
        Some((before, after)) if after > before => Ok(format!(
            "the play goes on through the end of the separation: the playhead goes from {before} to {after}"
        )),
        _ => Err(format!(
            "the play does not go on through the end of the separation: the playhead is at {before:?} before the end line, then at {after:?}"
        )),
    }
}

/// Whether `line` is an "audio stats" line with a playhead, or a stop
/// line.  Such a line ends the wait after the stems shown, and the window
/// of [`play_through_the_end`].
fn plays_or_stops(line: &str) -> bool {
    has_a_playhead(line) || stopped_at(line).is_some()
}

/// The place in `log` after the first line, at or after `from`, that
/// `matches`.  With no such line, the end of `log`.
fn place_after(log: &[String], from: usize, matches: impl Fn(&str) -> bool) -> usize {
    log.iter()
        .skip(from)
        .position(|l| matches(l))
        .map_or(log.len(), |at| from + at + 1)
}

/// The places in the log of the lines of the end of a separation, each
/// the first from the click of "Separate 6 stems".
#[derive(Debug, PartialEq)]
struct End {
    /// The open of the live song ([`OPEN_LINE`]).
    open: usize,
    /// The end line ([`END_LINE`]).
    end: usize,
    /// The line of the stems shown ([`SHOWN_LINE`]).
    shown: usize,
}

impl End {
    /// The places in `log`, from `click`.  An error names each place that
    /// it found.
    fn find(log: &[String], click: usize) -> Result<End, String> {
        let places = (
            line_at(log, click, OPEN_LINE),
            line_at(log, click, END_LINE),
            line_at(log, click, SHOWN_LINE),
        );
        match places {
            (Some(open), Some(end), Some(shown)) => Ok(End { open, end, shown }),
            _ => Err(format!(
                "the live song opens, the separation ends and the stems show: lines {places:?}"
            )),
        }
    }

    /// The verdict of [`play_through_the_end`] on `log`.  The window goes
    /// from `play`, the place of the click of Play, to the first line from
    /// the stems shown that [`plays_or_stops`].
    fn play(&self, log: &[String], play: usize) -> Result<String, String> {
        let last = place_after(log, self.shown, plays_or_stops);
        play_through_the_end(&log[play..last], self.open - play, self.end - play)
    }
}

/// `e2e separate-play`: see the module doc.
pub(super) fn run(o: &Opts) -> Result<()> {
    let mut mounts = Vec::new();
    let model = weights_mount(o, &mut mounts)?;
    mounts.push(("/test/".to_string(), long_song(&o.out, SONG_MINUTES)?));
    let base = start_server(&o.dist, mounts, &["console.js"])?;
    let q = query(o, CHECK_READS_QUERY);
    // Only this scenario says this, before its driver starts
    // (`separate_play_with_no_driver_fails_before_a_browser_starts`).
    eprintln!("separate-play: the page query is {q}");
    let mut p = Page::open(o, base, &GPU_AUDIO_ARGS, &format!("index.html?{q}"))?;
    p.wait_for(0, 60, "the app to start", |l| l.contains("separator: "))?;

    // 1. The song plays, and the model loads.  Play comes first: the
    // controls of the model move Play in the top bar.
    let dropped = open_song(&mut p, "/test/song.wav", "the song opens")?;
    let session = p.log[dropped..]
        .iter()
        .filter(|l| l.contains("song kept in browser storage as session"))
        .find_map(|l| session_of(l));
    p.check(
        session.is_some(),
        &format!("the song has a session: {session:?}"),
    );
    let play = p.mark();
    p.click(o.play_x, "Play")?;
    let played = p.wait_for(play, 60, "the playhead to move", played_a_second)?;
    p.check(played.is_some(), "the song plays before the model loads");
    let from = p.mark();
    drop_model(&mut p, &model)?;
    let loaded = p.wait_for(from, 1200, "the model to load", ends_the_model_load)?;
    p.check(
        model_loaded(loaded.as_deref()),
        &format!("the model loads: {loaded:?}"),
    );
    p.idle(1.0)?;
    p.screenshot("separate_play_model")?;

    // 2. and 3. The live song opens, the separation ends, and the play
    // goes on.  No check writes a line to the log before the copy of it.
    let click = p.mark();
    p.click(o.separate_x, "Separate 6 stems")?;
    p.wait_for(click, 300, "the open of the live song", |l| {
        holds_or_fails(l, OPEN_LINE)
    })?;
    p.screenshot("separate_play_live")?;
    p.wait_for(click, MODEL_RUN_SECS, "the end of the separation", |l| {
        holds_or_fails(l, END_LINE)
    })?;
    p.wait_for(click, 60, "the stems shown", |l| {
        holds_or_error(l, SHOWN_LINE)
    })?;
    let after_shown = place_after(&p.log, click, |l| l.contains(SHOWN_LINE));
    p.wait_for(
        after_shown,
        30,
        "an audio stats line after the end",
        plays_or_stops,
    )?;
    let log = p.log.clone();
    p.screenshot("separate_play_end")?;

    // 4. The checks of the log, and of the stem files.
    let (ok, what) = no_fallback_check(&log[click..]);
    p.check(ok, &what);
    let shows = one_open(&log[click..]);
    p.check(
        shows.is_ok(),
        &format!("the live song opens one time: lines of lanes shown {shows:?}"),
    );
    let places = match End::find(&log, click) {
        Ok(places) => places,
        Err(why) => {
            p.check(false, &why);
            return p.finish();
        }
    };
    let secs = number_after(&log[places.end], " stems in ");
    p.note(&format!(
        "separate-play: the separation of the song of {} s took {secs:?} s",
        SONG_MINUTES * 60
    ));
    match places.play(&log, play) {
        Ok(note) => p.check(true, &note),
        Err(why) => p.check(false, &why),
    }
    let kept = log[places.end..places.shown]
        .iter()
        .find(|l| l.contains(SAME_PLAYER_LINE));
    p.check(
        kept.is_some_and(|l| same_player_lanes(l) == Some(7.0)),
        &format!(
            "the song is kept with the same player, between the end and the stems shown: {kept:?}"
        ),
    );
    match (reads_to_compare(&log[click..places.end]), &session) {
        (Ok(reads), Some(session)) => {
            let past = past_the_edge(&reads);
            p.check(
                past.is_empty(),
                &format!("no block is read past the playable edge: {past:?}"),
            );
            let differ = reads_that_differ(&mut p, &reads, |lane| stem_file(session, lane))?;
            p.check(
                differ.is_empty(),
                &format!(
                    "each block of a stem that was read before the end equals the stem file at its place: {} of {} differ: {differ:?}",
                    differ.len(),
                    reads.len()
                ),
            );
        }
        (Err(why), _) => p.check(false, &why),
        (Ok(_), None) => {}
    }
    let errors = p.errors();
    p.check(
        errors.is_empty(),
        &format!("no page errors ({})", errors.len()),
    );
    p.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn stats(head: u64) -> String {
        format!(
            "[9.0s] console.info: audio stats: 43 callbacks of 2048 frames (46.44 ms budget), engine mean 1.000 ms (2.2%), max so far 2.000 ms (4.3%), tempo 1.00, playhead {head}"
        )
    }

    fn stop(frame: u64) -> String {
        format!("[9.0s] console.info: playback: playing stopped at frame {frame}")
    }

    fn read(lane: &str, growing: bool) -> String {
        format!(
            "[9.0s] console.info: checkreads: block 3 lane {lane} bytes 393260..524332 edge 294912 growing {growing} first-failed 0 sha256 00ff"
        )
    }

    #[test]
    fn a_wait_of_the_storage_path_ends_on_its_line_an_error_or_a_fallback() {
        assert!(holds_or_fails("x: song: 7 lanes shown", OPEN_LINE));
        assert!(holds_or_fails("PAGE ERROR: lloyd", OPEN_LINE));
        for fallback in FALLBACK_LINES {
            assert!(holds_or_fails(fallback, OPEN_LINE), "{fallback}");
        }
        assert!(!holds_or_fails("song: 1 lanes shown", OPEN_LINE));
    }

    #[test]
    fn the_place_of_a_line_is_its_first_at_or_after_the_start() {
        let log = lines(&["a", "song: b", "c", "song: b"]);
        assert_eq!(line_at(&log, 0, "song: b"), Some(1));
        assert_eq!(line_at(&log, 1, "song: b"), Some(1));
        assert_eq!(line_at(&log, 2, "song: b"), Some(3));
        assert_eq!(line_at(&log, 4, "song: b"), None);
        assert_eq!(line_at(&log, 0, "song: d"), None);
    }

    #[test]
    fn only_an_audio_stats_line_has_a_playhead() {
        assert!(has_a_playhead(&stats(44_100)));
        assert!(!has_a_playhead("audio stats: no callbacks yet"));
        assert!(!has_a_playhead(&stop(44_100)));
    }

    /// The reads to compare are those of a stem lane while the song grew.
    /// Each stem needs one.
    #[test]
    fn the_reads_to_compare_are_of_each_stem_while_the_song_grew() {
        let mut log: Vec<String> = roformer::STEMS.iter().map(|s| read(s, true)).collect();
        log.push(read("original", true));
        log.push(read("bass", false));
        log.push(stats(1));
        let reads = reads_to_compare(&log).expect("a read of each stem");
        let lanes: Vec<&str> = reads.iter().map(|r| r.lane.as_str()).collect();
        assert_eq!(
            lanes,
            roformer::STEMS,
            "no original, and no read after done"
        );
        assert!(reads.iter().all(|r| r.growing));

        let no_piano_and_bass: Vec<String> = log
            .iter()
            .filter(|l| {
                !l.contains("lane piano")
                    && !l.contains("lane bass bytes 393260..524332 edge 294912 growing true")
            })
            .cloned()
            .collect();
        assert_eq!(
            reads_to_compare(&no_piano_and_bass),
            Err("no read of the growing song for [\"bass\", \"piano\"]".to_string())
        );
    }

    #[test]
    fn the_first_stop_gives_its_frame() {
        assert_eq!(
            first_stop(&[stats(5), stop(7), stop(9)]),
            Some(7.0),
            "the first of two"
        );
        assert_eq!(first_stop(&[stats(5)]), None);
    }

    /// A playhead within 15 s of the end of the song of 2 minutes: at or
    /// past frame 4,630,500.
    #[test]
    fn a_run_is_slow_with_the_playhead_within_15_s_of_the_songs_end() {
        assert_eq!(SONG_FRAMES, 5_292_000.0);
        assert!(!slow_run(2_646_000.0), "the M2 Pro: about half the song");
        assert!(!slow_run(4_630_499.0));
        assert!(slow_run(4_630_500.0));
        assert!(slow_run(5_292_000.0));
    }

    /// A window: Play, stats, the open at place 2, stats, the end at place
    /// 5, the stats line after the end.
    fn window(before: u64, after: u64) -> Vec<String> {
        vec![
            "click Play".to_string(),
            stats(900_000),
            "song: 7 lanes shown".to_string(),
            stats(100_000),
            stats(before),
            "separator: 6 stems in 61.0 s".to_string(),
            stats(after),
        ]
    }

    #[test]
    fn the_play_goes_through_the_end_only_with_a_higher_playhead_and_no_stop() {
        assert_eq!(
            play_through_the_end(&window(2_000_000, 2_090_000), 2, 5),
            Ok("the play goes on through the end of the separation: the playhead goes from 2000000 to 2090000".to_string())
        );
        // The stats line of before the open has a higher playhead, and is
        // not read.
        for after in [2_000_000, 1_999_999] {
            assert_eq!(
                play_through_the_end(&window(2_000_000, after), 2, 5),
                Err(format!(
                    "the play does not go on through the end of the separation: the playhead is at Some(2000000.0) before the end line, then at Some({after}.0)"
                ))
            );
        }
        let mut none_after = window(2_000_000, 2_090_000);
        none_after.pop();
        assert_eq!(
            play_through_the_end(&none_after, 2, 5),
            Err("the play does not go on through the end of the separation: the playhead is at Some(2000000.0) before the end line, then at None".to_string())
        );
        let mut none_before = window(2_000_000, 2_090_000);
        none_before.drain(3..5);
        assert_eq!(
            play_through_the_end(&none_before, 2, 3),
            Err("the play does not go on through the end of the separation: the playhead is at None before the end line, then at Some(2090000.0)".to_string())
        );
    }

    #[test]
    fn a_stop_in_the_window_fails_with_the_reason_of_its_place() {
        let mut early = window(2_000_000, 2_090_000);
        early.insert(2, stop(5_292_000));
        assert_eq!(
            play_through_the_end(&early, 3, 6),
            Err("the song ended before the stems could play: playback stopped at frame 5292000 before the open of the live song".to_string())
        );
        for place in [3, 5, 6, 7] {
            let mut late = window(2_000_000, 2_090_000);
            late.insert(place, stop(2_050_000));
            assert_eq!(
                play_through_the_end(&late, 2, if place <= 5 { 6 } else { 5 }),
                Err(
                    "playback stopped at frame 2050000 after the open of the live song".to_string()
                ),
                "a stop at place {place}"
            );
        }
    }

    #[test]
    fn a_stats_line_or_a_stop_line_plays_or_stops() {
        assert!(plays_or_stops(&stats(44_100)));
        assert!(plays_or_stops(&stop(44_100)));
        assert!(!plays_or_stops("audio stats: no callbacks yet"));
        assert!(!plays_or_stops("separator: with the stems shown"));
    }

    #[test]
    fn the_place_after_a_line_is_one_past_its_first_from_the_start() {
        let log = lines(&["a", "b", "a", "c", "c", "b"]);
        let is = |text: &'static str| move |l: &str| l == text;
        assert_eq!(place_after(&log, 0, is("b")), 2);
        assert_eq!(place_after(&log, 2, is("b")), 6);
        assert_eq!(place_after(&log, 3, is("c")), 4);
        assert_eq!(place_after(&log, 4, is("c")), 5);
        assert_eq!(place_after(&log, 3, is("a")), 6, "no such line: the end");
        assert_eq!(place_after(&log, 6, is("a")), 6);
    }

    /// The log of a run.  The click of Play is at place 2, and the click
    /// of "Separate 6 stems" at place 5.  The open is at place 6, the end
    /// line at 9, and the stems show at 12.  The first stats line from
    /// there is at 14.
    fn run_log() -> Vec<String> {
        vec![
            "separator: ready".to_string(),
            "song: 1 lanes shown".to_string(),
            stats(50_000),
            stats(900_000),
            "separator: model loaded".to_string(),
            "separator: the job starts".to_string(),
            "song: 7 lanes shown".to_string(),
            stats(100_000),
            stats(2_000_000),
            "separator: 6 stems in 61.0 s".to_string(),
            stats(2_050_000),
            "song: kept with the same player, 7 lanes".to_string(),
            "separator: memory: page wasm 37 MB (36962304 bytes) with the stems shown".to_string(),
            "decoder: an overview".to_string(),
            stats(2_090_000),
            stats(2_200_000),
        ]
    }

    #[test]
    fn the_places_of_the_end_are_the_first_from_the_click() {
        let log = run_log();
        assert_eq!(
            End::find(&log, 5),
            Ok(End {
                open: 6,
                end: 9,
                shown: 12
            })
        );
        assert_eq!(
            End::find(&log[..12], 5),
            Err("the live song opens, the separation ends and the stems show: lines (Some(6), Some(9), None)".to_string())
        );
        assert_eq!(
            End::find(&log, 7),
            Err("the live song opens, the separation ends and the stems show: lines (None, Some(9), Some(12))".to_string()),
            "an open before the click is not read"
        );
        assert_eq!(
            End::find(&log, 10),
            Err("the live song opens, the separation ends and the stems show: lines (None, None, Some(12))".to_string())
        );
    }

    /// The window of the verdict starts at the click of Play, and ends
    /// after the first stats line from the stems shown.
    #[test]
    fn the_verdict_on_the_play_reads_the_window_from_play_to_the_line_after_the_stems_shown() {
        let log = run_log();
        let places = End::find(&log, 5).expect("the places");
        // The last playhead before the end line is that of place 8.  The
        // first after it is that of place 10, before the stems show.
        assert_eq!(
            places.play(&log, 2),
            Ok("the play goes on through the end of the separation: the playhead goes from 2000000 to 2050000".to_string())
        );
        // With no stats line between the end line and the stems shown, the
        // first playhead after the end line is that of place 13.
        let mut late = run_log();
        late.remove(10);
        let places = End::find(&late, 5).expect("the places");
        assert_eq!(
            places.play(&late, 2),
            Ok("the play goes on through the end of the separation: the playhead goes from 2000000 to 2090000".to_string())
        );
        // A stop after the first stats line from the stems shown is
        // outside the window.
        let mut stopped_later = late.clone();
        stopped_later.push(stop(2_300_000));
        assert!(places.play(&stopped_later, 2).is_ok());
        // A stop line ends the window too.
        let mut stopped = late.clone();
        stopped[13] = stop(2_060_000);
        assert_eq!(
            places.play(&stopped, 2),
            Err("playback stopped at frame 2060000 after the open of the live song".to_string())
        );
        // No line from the stems shown plays or stops: the window is the
        // whole log.
        assert_eq!(
            places.play(&late[..13], 2),
            Err("the play does not go on through the end of the separation: the playhead is at Some(2000000.0) before the end line, then at None".to_string())
        );
    }

    /// A stop between the click of "Separate 6 stems" and the open is
    /// before the open.  A stop at the open's place is after it.
    #[test]
    fn the_verdict_on_the_play_puts_a_stop_before_or_after_the_open() {
        let mut before = run_log();
        before[5] = stop(5_292_000);
        let places = End::find(&before, 5).expect("the places");
        assert_eq!(
            places.play(&before, 2),
            Err("the song ended before the stems could play: playback stopped at frame 5292000 before the open of the live song".to_string())
        );
        let mut after = run_log();
        after[7] = stop(120_000);
        assert_eq!(
            places.play(&after, 2),
            Err("playback stopped at frame 120000 after the open of the live song".to_string())
        );
        // A stop before the click of Play is not in the window.
        let mut earlier = run_log();
        earlier[1] = stop(7);
        assert!(places.play(&earlier, 2).is_ok());
    }

    /// The rule of a slow run is judged before a stop after the open, and
    /// reads only the stats lines from the open.
    #[test]
    fn a_slow_run_fails_with_its_own_reason() {
        let slow = "the run was too slow for the check of the end: at the end of the separation, the playhead was at frame 5000000 of 5292000, within 15 s of the song's end";
        let mut stopped = window(5_000_000, 5_292_000);
        stopped.push(stop(5_292_000));
        assert_eq!(play_through_the_end(&stopped, 2, 5), Err(slow.to_string()));
        assert_eq!(
            play_through_the_end(&window(5_000_000, 5_090_000), 2, 5),
            Err(slow.to_string())
        );
        let mut before_the_open = window(2_000_000, 2_090_000);
        before_the_open[1] = stats(5_000_000);
        assert!(play_through_the_end(&before_the_open, 2, 5).is_ok());
    }
}

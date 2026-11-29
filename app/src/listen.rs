//! "Listen…": the page captures the sound of another browser tab, and keeps
//! it as a song (M1 of `docs/plans/active/listen-along.md`).
//!
//! This module compiles natively, so the tests of the capture and its UI
//! need no browser.  [`Capture`] keeps the frames from the first sound to
//! the stop, [`TabCheck`] reads the stream after the pick, and [`Backlog`]
//! holds the blocks that wait for the write worker.  [`dialog`] and
//! [`status`] are the UI.  The browser glue is in `listen/web.rs`.

use eframe::egui;
use std::collections::VecDeque;
use std::ops::Range;

#[cfg(target_arch = "wasm32")]
pub mod growing;
#[cfg(test)]
pub(crate) mod holding;
#[cfg(target_arch = "wasm32")]
pub mod web;

/// The rate of the capture context, in Hz: the rate of the song.
pub const CAPTURE_RATE: u32 = 44_100;

/// The frames of one block that the worklet posts: about 1 s.
pub const BLOCK_FRAMES: usize = 44_100;

/// The most blocks that wait on the page for the write worker: about 30 s,
/// 10.6 MB.  One more stops the capture (MEM-4).
pub const MAX_WAITING_BLOCKS: usize = 30;

/// The frames of exact zeros after which the page says that the tab shares
/// only silence: 10 s.
pub const SILENCE_FRAMES: usize = 10 * CAPTURE_RATE as usize;

/// The most frames of a capture: the decode limit of decision 0013, so the
/// capture always opens.
pub const LIMIT_FRAMES: usize = (engine::decode::MAX_DECODED_BYTES / 8) as usize;

/// The `localStorage` key that keeps "this browser shared no tab audio".
pub const TAB_AUDIO_KEY: &str = "stemyla.listen.tab-audio";

/// The value of [`TAB_AUDIO_KEY`] after a pick with no audio track.
pub const TAB_AUDIO_NONE: &str = "none";

/// The button of the top bar.
pub const LISTEN_BUTTON: &str = "Listen…";
/// The hover text of [`LISTEN_BUTTON`].
pub const LISTEN_HOVER: &str = "Capture the sound of another browser tab";
/// The title of the source dialog.
pub const DIALOG_TITLE: &str = "Listen along";
/// The option of the source dialog for a browser tab.
pub const TAB_OPTION: &str = "A browser tab";
/// The rights notice of the source dialog.
pub const NOTICE: &str =
    "Capture only what you have the right to record.  The capture stays in this browser.";
/// Shown in the dialog when the last pick in this browser gave no audio.
pub const NO_TAB_AUDIO_BEFORE: &str = "Last time, this browser shared no sound of a tab.";
/// The status before the first sound.
pub const WAITING_TEXT: &str = "Listening to a tab: waiting for sound…";
/// The button of the status row.
pub const STOP_BUTTON: &str = "Stop listening";
/// Shown when the last [`SILENCE_FRAMES`] were all silence.
pub const SILENT_TEXT: &str =
    "This tab shares only silence.  Play the song in the tab, or stop listening.";
/// Shown when the browser did not mute the captured tab.
pub const NOT_MUTED_TEXT: &str =
    "The tab still plays its sound.  Mute the tab, so the sound plays only once.";
/// Shown when the pick gave no audio track.
pub const NO_AUDIO_TEXT: &str =
    "The tab shared no sound.  When you pick the tab, also share its sound.";
/// Shown when the capture stopped at [`LIMIT_FRAMES`].
pub const LIMIT_TEXT: &str = "Listening stopped at 50 minutes, the longest song that opens.";
/// Shown when more than [`MAX_WAITING_BLOCKS`] blocks waited.
pub const BACKLOG_TEXT: &str = "Browser storage could not keep up, so listening stopped.";
/// Shown when a write of the capture failed.
pub const WRITE_FAILED_TEXT: &str = "Browser storage refused the capture, so listening stopped.";
/// Shown when the browser changes the sound (echo cancellation, gain
/// control or noise suppression).
pub const VOICE_PROCESSING_TEXT: &str =
    "This browser changes the tab's sound, so the capture is not exact.";
/// Shown when a capture stops before its first sound.
pub const NOTHING_CAPTURED_TEXT: &str = "Nothing was captured: the tab shared only silence.";
/// The hover text of a disabled [`LISTEN_BUTTON`] while a separation runs
/// (M2 of `plans/active/listen-along.md`).
pub const LISTEN_BUSY_HOVER: &str = "A separation runs.  Listen after it ends.";
/// The hover text of a disabled "Separate 6 stems" while the page listens.
pub const SEPARATE_LISTENING_HOVER: &str = "Stop listening first.";
/// The status row, when the last `progress` of the capture's separation
/// said that it falls behind.
pub const BEHIND_TEXT: &str = "The separation falls behind the music on this device.  Listening goes on, and the stems end after the stop.";
/// The text after browser storage failed the stems of the capture, for
/// the worker's `reason`: in the status row while the page listens, else
/// in the status line (finding 3-2 of review round 3 of M2).
pub fn unstored_text(reason: &str, listening: bool) -> String {
    let text =
        format!("Browser storage failed ({reason}), so the stems of this capture are not kept.");
    if listening {
        format!("{text}  Listening goes on.")
    } else {
        text
    }
}
/// The status line when browser storage has too little room for a capture
/// and its stems at the click of "A browser tab".
pub const NO_ROOM_TEXT: &str = "Browser storage has no room for the stems while listening.  Press Separate 6 stems after the stop.";
/// The frames of capture that browser storage must have room for, with
/// their stems, before a capture separates while it grows: 10 minutes.
pub const CAPTURE_ROOM_FRAMES: usize = 10 * 60 * 44_100;

/// The status with sound: the minutes and seconds of the kept frames.
pub fn captured_text(frames: usize) -> String {
    let secs = frames / CAPTURE_RATE as usize;
    format!(
        "Listening to a tab: {}:{:02} captured.",
        secs / 60,
        secs % 60
    )
}

/// The song's name, from the local date and time of the capture.  It has
/// no dot, since `file_title` cuts at the last dot, and it never names the
/// tab.
pub fn capture_name(year: u32, month: u32, day: u32, hour: u32, minute: u32) -> String {
    format!("Tab capture {year:04}-{month:02}-{day:02} {hour:02}-{minute:02}")
}

/// What one [`Capture::push`] gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pushed {
    /// The samples of the block to write, as indices into the block: from
    /// the first sound on, up to the limit.  Empty before the first sound.
    pub write: Range<usize>,
    /// The capture reached its limit, at this push or before.
    pub at_limit: bool,
}

/// The state of one capture: the frames kept from the first sound, and
/// the run of silence at the end.  It holds no samples.
#[derive(Clone, Debug)]
pub struct Capture {
    limit_frames: usize,
    silence_frames: usize,
    frames: usize,
    started: bool,
    silent_run: usize,
}

impl Capture {
    /// A capture that keeps at most `limit_frames` frames, and calls
    /// `silence_frames` of exact zeros silence.
    pub fn new(limit_frames: usize, silence_frames: usize) -> Self {
        Self {
            limit_frames,
            silence_frames,
            frames: 0,
            started: false,
            silent_run: 0,
        }
    }

    /// Takes one block of interleaved stereo samples, and gives the part
    /// to write.  A frame is silence when both its samples are zero
    /// (`-0.0` too).  Panics on a block of an odd length.
    pub fn push(&mut self, block: &[f32]) -> Pushed {
        assert!(
            block.len().is_multiple_of(2),
            "a stereo block has whole frames"
        );
        let block_frames = block.len() / 2;
        let mut first_sound = None;
        for (frame, pair) in block.chunks_exact(2).enumerate() {
            if pair[0] == 0.0 && pair[1] == 0.0 {
                self.silent_run += 1;
            } else {
                self.silent_run = 0;
                first_sound.get_or_insert(frame);
            }
        }
        let start = if self.started { Some(0) } else { first_sound };
        let Some(start) = start else {
            return Pushed {
                write: 0..0,
                at_limit: self.at_limit(),
            };
        };
        self.started = true;
        let room = self.limit_frames - self.frames;
        let kept = (block_frames - start).min(room);
        self.frames += kept;
        Pushed {
            write: 2 * start..2 * (start + kept),
            at_limit: self.at_limit(),
        }
    }

    /// The frames kept.
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// No sound yet.
    pub fn waiting(&self) -> bool {
        !self.started
    }

    /// The last `silence_frames` frames were all silence.
    pub fn silent(&self) -> bool {
        self.silent_run >= self.silence_frames
    }

    /// The capture kept its limit of frames.
    pub fn at_limit(&self) -> bool {
        self.frames >= self.limit_frames
    }
}

/// What the stream of a pick gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabCheck {
    /// No audio track: the user did not share the tab's sound, or the
    /// browser cannot.
    NoAudio,
    /// An audio track, and the browser does not say that it mutes the tab.
    NotMuted,
    /// An audio track, and the tab is muted.
    Ready,
}

impl TabCheck {
    /// The check of a stream: whether it has an audio track, and the
    /// `suppressLocalAudioPlayback` of its settings, if stated.
    pub fn of(has_audio: bool, suppressed: Option<bool>) -> TabCheck {
        match (has_audio, suppressed) {
            (false, _) => TabCheck::NoAudio,
            (true, Some(true)) => TabCheck::Ready,
            (true, _) => TabCheck::NotMuted,
        }
    }
}

/// More than the most blocks would wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full;

/// The blocks that wait for the write worker.  At most one write is in
/// flight; the others wait here, at most `max` of them.
#[derive(Debug)]
pub struct Backlog<T> {
    waiting: VecDeque<T>,
    max: usize,
    in_flight: bool,
    /// A block was refused: each later block is refused too.
    refused: bool,
}

impl<T> Backlog<T> {
    /// An empty backlog of at most `max` waiting blocks.
    pub fn new(max: usize) -> Self {
        Self {
            waiting: VecDeque::new(),
            max,
            in_flight: false,
            refused: false,
        }
    }

    /// Adds `block`.  With no write in flight, it gives the block back to
    /// post now, and it is then in flight.  Else the block waits.  `Full`
    /// when one more would pass the most; the block is then dropped, and so
    /// is each later block, so the blocks written have no gap.
    pub fn push(&mut self, block: T) -> Result<Option<T>, Full> {
        if self.refused {
            return Err(Full);
        }
        if !self.in_flight {
            self.in_flight = true;
            return Ok(Some(block));
        }
        if self.waiting.len() >= self.max {
            self.refused = true;
            return Err(Full);
        }
        self.waiting.push_back(block);
        Ok(None)
    }

    /// The write in flight ended: gives the next block to post, if one
    /// waits.  It is then in flight.
    pub fn done(&mut self) -> Option<T> {
        let next = self.waiting.pop_front();
        self.in_flight = next.is_some();
        next
    }

    /// Drops the waiting blocks, as after a failed write.
    pub fn clear(&mut self) {
        self.waiting.clear();
    }

    /// A block was refused, so each later block is.
    pub fn refused(&self) -> bool {
        self.refused
    }

    /// The blocks that wait.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// No write in flight, and no block waits.
    pub fn idle(&self) -> bool {
        !self.in_flight && self.waiting.is_empty()
    }
}

/// The top bar shows "Listen…" only when the browser has a route to
/// capture.
pub fn listen_offered(has_display_media: bool) -> bool {
    has_display_media
}

/// "Listen…" is enabled unless a capture, a reset or a separation runs.
/// A separation holds the one job slot that a capture's separation takes.
pub fn listen_enabled(capturing: bool, resetting: bool, separating: bool) -> bool {
    !capturing && !resetting && !separating
}

/// "Listen…" waits for an open or a save when the model is ready: the
/// click then opens the growing song, and `load_song` ends them (M3).
pub fn listen_waits(model_ready: bool, opening: bool, saving: bool) -> bool {
    model_ready && (opening || saving)
}

/// The controls that a song turns on (M3 of listen-along).  A growing
/// song turns each one off: an open would replace it while the capture
/// goes on, and the others read the lane files up to the song's frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowed {
    /// A dropped file, the file picker, the Storage menu's "Open" and the
    /// demo song.
    pub open: bool,
    pub classic_drums: bool,
    /// The save and the export.
    pub save: bool,
    pub spectrograms: bool,
    /// `MixFollower`, which draws the mix lane.
    pub mix_follower: bool,
}

/// The controls that a song turns on: each is off while it grows.
/// "Separate 6 stems" is off too, since the capture's job holds the slot.
pub fn allowed(growing: bool) -> Allowed {
    let on = !growing;
    Allowed {
        open: on,
        classic_drums: on,
        save: on,
        spectrograms: on,
        mix_follower: on,
    }
}

/// The hover text of a control that a growing song turns off.
pub const GROWING_HOVER: &str = "Wait for the end of listening.";

/// The sessions that the Storage menu lists: all but the one that a
/// capture writes now.
pub fn listed<'a, T>(
    sessions: &'a [(String, T)],
    capturing: Option<&'a str>,
) -> impl Iterator<Item = &'a (String, T)> + 'a {
    sessions
        .iter()
        .filter(move |(id, _)| Some(id.as_str()) != capturing)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogOutcome {
    Open,
    Cancelled,
    Tab,
}

/// What the dialog shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    /// The last pick in this browser gave no audio track.
    pub no_tab_audio_before: bool,
}

/// The source dialog: the option "A browser tab", the rights notice and
/// "Cancel".
#[cfg_attr(mutants, mutants::skip)]
pub fn dialog(ctx: &egui::Context, offer: Offer) -> DialogOutcome {
    let mut outcome = DialogOutcome::Open;
    let modal = egui::Modal::new(egui::Id::new("listen_dialog")).show(ctx, |ui| {
        ui.set_max_width(440.0);
        ui.heading(DIALOG_TITLE);
        ui.label(NOTICE);
        ui.separator();
        if ui.button(TAB_OPTION).clicked() {
            outcome = DialogOutcome::Tab;
        }
        if offer.no_tab_audio_before {
            ui.small(NO_TAB_AUDIO_BEFORE);
        }
        ui.separator();
        if ui.button("Cancel").clicked() {
            outcome = DialogOutcome::Cancelled;
        }
    });
    if outcome == DialogOutcome::Open && modal.should_close() {
        DialogOutcome::Cancelled
    } else {
        outcome
    }
}

/// What the status row shows while a capture runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listening {
    /// The frames kept.
    pub frames: usize,
    /// No sound yet.
    pub waiting: bool,
    /// The last [`SILENCE_FRAMES`] were all silence.
    pub silent: bool,
    /// The browser does not mute the tab.
    pub not_muted: bool,
    /// The browser changes the tab's sound.
    pub voice_processing: bool,
    /// The capture's separation falls behind the music.
    pub behind: bool,
    /// Why browser storage failed the stems of the capture, if it did.
    pub unstored: Option<String>,
}

impl Listening {
    /// The first line of the status row.
    pub fn line(&self) -> String {
        if self.waiting {
            WAITING_TEXT.to_string()
        } else {
            captured_text(self.frames)
        }
    }

    /// The warnings under the first line, in order.
    pub fn warnings(&self) -> Vec<String> {
        let unstored = self.unstored.as_deref().map(|why| unstored_text(why, true));
        [
            (self.silent, SILENT_TEXT),
            (self.not_muted, NOT_MUTED_TEXT),
            (self.voice_processing, VOICE_PROCESSING_TEXT),
            (self.behind && unstored.is_none(), BEHIND_TEXT),
        ]
        .into_iter()
        .filter(|(shown, _)| *shown)
        .map(|(_, text)| text.to_string())
        .chain(unstored)
        .collect()
    }
}

/// The status row of a capture: its line, its warnings and "Stop
/// listening".  True when "Stop listening" is pressed.
#[cfg_attr(mutants, mutants::skip)]
pub fn status(ui: &mut egui::Ui, listening: &Listening) -> bool {
    let mut stop = false;
    ui.horizontal_wrapped(|ui| {
        ui.label(listening.line());
        stop = ui.button(STOP_BUTTON).clicked();
    });
    for warning in listening.warnings() {
        ui.colored_label(ui.visuals().warn_fg_color, warning);
    }
    stop
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block of `frames` frames whose frame `i` is `(f(i), g(i))`.
    fn block(frames: usize, f: impl Fn(usize) -> (f32, f32)) -> Vec<f32> {
        (0..frames)
            .flat_map(|i| {
                let (l, r) = f(i);
                [l, r]
            })
            .collect()
    }

    fn zeros(frames: usize) -> Vec<f32> {
        vec![0.0; 2 * frames]
    }

    #[test]
    fn a_capture_starts_at_the_first_frame_with_sound() {
        let mut c = Capture::new(1_000, 100);
        let b = block(10, |i| if i < 4 { (0.0, 0.0) } else { (0.5, 0.0) });
        let pushed = c.push(&b);
        assert_eq!(pushed.write, 8..20);
        assert!(!pushed.at_limit);
        assert_eq!(c.frames(), 6);
        assert!(!c.waiting());
    }

    #[test]
    fn sound_in_the_right_channel_alone_starts_the_capture() {
        let mut c = Capture::new(1_000, 100);
        let b = block(6, |i| if i == 3 { (0.0, -0.1) } else { (0.0, 0.0) });
        assert_eq!(c.push(&b).write, 6..12);
        assert_eq!(c.frames(), 3);
    }

    #[test]
    fn minus_zero_is_silence() {
        let mut c = Capture::new(1_000, 100);
        let b = block(5, |_| (-0.0, -0.0));
        assert_eq!(c.push(&b).write, 0..0);
        assert!(c.waiting());
        assert_eq!(c.frames(), 0);
    }

    #[test]
    fn before_the_first_sound_nothing_is_written() {
        let mut c = Capture::new(1_000, 100);
        assert_eq!(c.push(&zeros(8)).write, 0..0);
        assert_eq!(c.push(&zeros(8)).write, 0..0);
        assert!(c.waiting());
    }

    #[test]
    fn the_silence_before_the_sound_can_span_blocks() {
        let mut c = Capture::new(1_000, 100);
        assert_eq!(c.push(&zeros(7)).write, 0..0);
        let b = block(7, |i| if i < 2 { (0.0, 0.0) } else { (0.25, 0.25) });
        assert_eq!(c.push(&b).write, 4..14);
        assert_eq!(c.frames(), 5);
        // After the first sound, every frame is kept, silence too.
        assert_eq!(c.push(&zeros(7)).write, 0..14);
        assert_eq!(c.frames(), 12);
    }

    #[test]
    fn the_silence_flag_rises_before_and_after_the_first_sound_and_clears() {
        let mut c = Capture::new(1_000, 10);
        c.push(&zeros(9));
        assert!(!c.silent(), "9 frames of zeros are not yet 10");
        c.push(&zeros(1));
        assert!(c.silent(), "before the first sound");
        c.push(&block(1, |_| (0.1, 0.1)));
        assert!(!c.silent(), "sound clears it");
        c.push(&zeros(6));
        c.push(&zeros(3));
        assert!(!c.silent());
        c.push(&zeros(1));
        assert!(c.silent(), "after the first sound, across blocks");
        c.push(&block(3, |i| if i == 2 { (0.0, 0.3) } else { (0.0, 0.0) }));
        assert!(!c.silent(), "sound at the end of a block clears it");
    }

    #[test]
    fn the_limit_in_a_block_keeps_no_frame_after_it() {
        let mut c = Capture::new(10, 100);
        let first = c.push(&block(6, |_| (0.5, 0.5)));
        assert_eq!(first.write, 0..12);
        assert!(!first.at_limit);
        let second = c.push(&block(6, |_| (0.5, 0.5)));
        assert_eq!(second.write, 0..8);
        assert!(second.at_limit);
        assert_eq!(c.frames(), 10);
        let after = c.push(&block(6, |_| (0.5, 0.5)));
        assert_eq!(after.write, 0..0);
        assert!(after.at_limit);
        assert_eq!(c.frames(), 10);
    }

    #[test]
    fn the_limit_can_fall_in_the_first_block_with_sound() {
        let mut c = Capture::new(3, 100);
        let b = block(8, |i| if i < 2 { (0.0, 0.0) } else { (1.5, -1.5) });
        let pushed = c.push(&b);
        assert_eq!(pushed.write, 4..10);
        assert!(pushed.at_limit);
    }

    #[test]
    #[should_panic(expected = "whole frames")]
    fn a_block_of_an_odd_length_panics() {
        Capture::new(10, 10).push(&[0.0; 3]);
    }

    #[test]
    fn the_page_limit_is_the_decode_limit() {
        assert_eq!(LIMIT_FRAMES, 134_217_728);
        assert_eq!(LIMIT_FRAMES * 8, engine::decode::MAX_DECODED_BYTES as usize);
        // The limit text names the whole minutes of the limit.
        let minutes = LIMIT_FRAMES / CAPTURE_RATE as usize / 60;
        assert!(LIMIT_TEXT.contains(&format!("at {minutes} minutes")));
        assert_eq!(SILENCE_FRAMES, 441_000);
    }

    #[test]
    fn a_block_is_about_a_second_and_the_backlog_about_30() {
        assert_eq!(BLOCK_FRAMES, 44_100);
        assert_eq!(BLOCK_FRAMES * engine::wav::F32_FRAME_BYTES, 352_800);
        assert_eq!(MAX_WAITING_BLOCKS, 30);
    }

    #[test]
    fn a_tab_check_reads_the_track_and_the_suppression() {
        assert_eq!(TabCheck::of(false, Some(true)), TabCheck::NoAudio);
        assert_eq!(TabCheck::of(false, None), TabCheck::NoAudio);
        assert_eq!(TabCheck::of(true, Some(false)), TabCheck::NotMuted);
        assert_eq!(TabCheck::of(true, None), TabCheck::NotMuted);
        assert_eq!(TabCheck::of(true, Some(true)), TabCheck::Ready);
    }

    #[test]
    fn a_backlog_posts_one_and_holds_the_rest_in_order() {
        let mut b = Backlog::new(2);
        assert!(b.idle());
        assert_eq!(b.push(1), Ok(Some(1)));
        assert!(!b.idle());
        assert_eq!(b.push(2), Ok(None));
        assert_eq!(b.done(), Some(2));
        assert_eq!(b.push(3), Ok(None));
        assert_eq!(b.push(4), Ok(None));
        assert_eq!(b.waiting(), 2);
        assert_eq!(b.done(), Some(3));
        assert_eq!(b.done(), Some(4));
        assert!(!b.idle(), "4 is in flight");
        assert_eq!(b.done(), None);
        assert!(b.idle());
        assert_eq!(b.push(5), Ok(Some(5)), "nothing in flight: post now");
        assert_eq!(b.push(6), Ok(None));
        assert_eq!(b.push(7), Ok(None));
        assert_eq!(b.push(8), Err(Full), "one more than the most");
    }

    /// Once a block is refused, each later block is refused too, also after
    /// the writes drain: so the file never holds a block after a gap
    /// (finding 1-1 of review round 1).
    #[test]
    fn a_backlog_refuses_every_block_after_its_first_refusal() {
        let mut b = Backlog::new(1);
        assert_eq!(b.push(1), Ok(Some(1)));
        assert_eq!(b.push(2), Ok(None));
        assert!(!b.refused());
        assert_eq!(b.push(3), Err(Full));
        assert!(b.refused());
        assert_eq!(b.done(), Some(2));
        assert_eq!(b.done(), None);
        assert!(b.idle());
        assert_eq!(b.push(4), Err(Full), "refused after the writes drained");
        assert_eq!(b.waiting(), 0);
    }

    #[test]
    fn a_cleared_backlog_drops_the_waiting_blocks() {
        let mut b = Backlog::new(5);
        assert_eq!(b.push(1), Ok(Some(1)));
        assert_eq!(b.push(2), Ok(None));
        assert_eq!(b.push(3), Ok(None));
        b.clear();
        assert_eq!(b.waiting(), 0);
        assert_eq!(b.done(), None);
        assert!(b.idle());
    }

    #[test]
    fn the_app_choices() {
        assert!(listen_offered(true));
        assert!(!listen_offered(false));
        assert!(listen_enabled(false, false, false));
        assert!(!listen_enabled(true, false, false));
        assert!(!listen_enabled(false, true, false));
        assert!(!listen_enabled(true, true, false));
        assert!(
            !listen_enabled(false, false, true),
            "a separation holds the job slot"
        );
    }

    #[test]
    fn a_growing_song_turns_off_each_open_and_each_reader_of_its_files() {
        let off = Allowed {
            open: false,
            classic_drums: false,
            save: false,
            spectrograms: false,
            mix_follower: false,
        };
        assert_eq!(allowed(true), off);
        let on = Allowed {
            open: true,
            classic_drums: true,
            save: true,
            spectrograms: true,
            mix_follower: true,
        };
        assert_eq!(allowed(false), on);
        assert_eq!(GROWING_HOVER, "Wait for the end of listening.");
    }

    #[test]
    fn listen_waits_for_an_open_or_a_save_only_with_the_model() {
        assert!(listen_waits(true, true, false));
        assert!(listen_waits(true, false, true));
        assert!(!listen_waits(true, false, false));
        assert!(!listen_waits(false, true, true));
    }

    #[test]
    fn the_storage_menu_leaves_out_the_session_that_a_capture_writes() {
        let sessions = vec![
            ("3".to_string(), "lloyd"),
            ("2".to_string(), "beachape"),
            ("1".to_string(), "acme"),
        ];
        let ids = |capturing| -> Vec<&str> {
            listed(&sessions, capturing)
                .map(|(id, _)| id.as_str())
                .collect()
        };
        assert_eq!(ids(None), ["3", "2", "1"]);
        assert_eq!(ids(Some("2")), ["3", "1"]);
        assert_eq!(ids(Some("9")), ["3", "2", "1"]);
    }

    #[test]
    fn the_captured_text_gives_minutes_and_seconds() {
        assert_eq!(captured_text(0), "Listening to a tab: 0:00 captured.");
        assert_eq!(
            captured_text(83 * 44_100 + 44_099),
            "Listening to a tab: 1:23 captured."
        );
        assert_eq!(
            captured_text(LIMIT_FRAMES),
            "Listening to a tab: 50:43 captured."
        );
    }

    #[test]
    fn the_name_has_the_date_and_time_and_no_dot() {
        let name = capture_name(2026, 11, 28, 14, 5);
        assert_eq!(name, "Tab capture 2026-11-28 14-05");
        assert!(!name.contains('.'));
        assert_eq!(crate::store_meta::file_title(&format!("{name}.wav")), name);
        assert_eq!(
            capture_name(2027, 1, 2, 3, 4),
            "Tab capture 2027-01-02 03-04"
        );
    }

    #[test]
    fn the_texts() {
        assert_eq!(LISTEN_BUTTON, "Listen…");
        assert_eq!(LISTEN_HOVER, "Capture the sound of another browser tab");
        assert_eq!(DIALOG_TITLE, "Listen along");
        assert_eq!(TAB_OPTION, "A browser tab");
        assert_eq!(
            NOTICE,
            "Capture only what you have the right to record.  The capture stays in this browser."
        );
        assert_eq!(
            NO_TAB_AUDIO_BEFORE,
            "Last time, this browser shared no sound of a tab."
        );
        assert_eq!(WAITING_TEXT, "Listening to a tab: waiting for sound…");
        assert_eq!(STOP_BUTTON, "Stop listening");
        assert_eq!(
            SILENT_TEXT,
            "This tab shares only silence.  Play the song in the tab, or stop listening."
        );
        assert_eq!(
            NOT_MUTED_TEXT,
            "The tab still plays its sound.  Mute the tab, so the sound plays only once."
        );
        assert_eq!(
            NO_AUDIO_TEXT,
            "The tab shared no sound.  When you pick the tab, also share its sound."
        );
        assert_eq!(
            LIMIT_TEXT,
            "Listening stopped at 50 minutes, the longest song that opens."
        );
        assert_eq!(
            BACKLOG_TEXT,
            "Browser storage could not keep up, so listening stopped."
        );
        assert_eq!(
            WRITE_FAILED_TEXT,
            "Browser storage refused the capture, so listening stopped."
        );
        assert_eq!(
            VOICE_PROCESSING_TEXT,
            "This browser changes the tab's sound, so the capture is not exact."
        );
        assert_eq!(
            NOTHING_CAPTURED_TEXT,
            "Nothing was captured: the tab shared only silence."
        );
        assert_eq!(
            LISTEN_BUSY_HOVER,
            "A separation runs.  Listen after it ends."
        );
        assert_eq!(SEPARATE_LISTENING_HOVER, "Stop listening first.");
        assert_eq!(
            BEHIND_TEXT,
            "The separation falls behind the music on this device.  Listening goes on, and the stems end after the stop."
        );
        // Finding 3-2 of review round 3: the worker's reason, in neutral words.
        let why = "the capture file could not be read: NotReadableError: x";
        assert_eq!(
            unstored_text(why, true),
            "Browser storage failed (the capture file could not be read: NotReadableError: x), so the stems of this capture are not kept.  Listening goes on."
        );
        assert_eq!(
            unstored_text(why, false),
            "Browser storage failed (the capture file could not be read: NotReadableError: x), so the stems of this capture are not kept."
        );
        assert_eq!(
            NO_ROOM_TEXT,
            "Browser storage has no room for the stems while listening.  Press Separate 6 stems after the stop."
        );
        assert_eq!(CAPTURE_ROOM_FRAMES, 26_460_000, "10 minutes");
        assert_eq!(TAB_AUDIO_KEY, "stemyla.listen.tab-audio");
        assert_eq!(TAB_AUDIO_NONE, "none");
    }

    #[test]
    fn the_status_line_and_its_warnings() {
        let waiting = Listening {
            waiting: true,
            ..Listening::default()
        };
        assert_eq!(waiting.line(), WAITING_TEXT);
        assert!(waiting.warnings().is_empty());
        let all = Listening {
            frames: 44_100 * 61,
            waiting: false,
            silent: true,
            not_muted: true,
            voice_processing: true,
            behind: false,
            unstored: None,
        };
        assert_eq!(all.line(), "Listening to a tab: 1:01 captured.");
        assert_eq!(
            all.warnings(),
            [SILENT_TEXT, NOT_MUTED_TEXT, VOICE_PROCESSING_TEXT]
        );
        let muted_ok = Listening {
            not_muted: true,
            ..Listening::default()
        };
        assert_eq!(muted_ok.warnings(), [NOT_MUTED_TEXT]);
        let behind = Listening {
            behind: true,
            ..Listening::default()
        };
        assert_eq!(behind.warnings(), [BEHIND_TEXT]);
        let unstored = Listening {
            behind: true,
            unstored: Some("QuotaExceededError: full".into()),
            ..Listening::default()
        };
        assert_eq!(
            unstored.warnings(),
            [unstored_text("QuotaExceededError: full", true)],
            "the stems are not kept, so falling behind does not matter"
        );
    }
}

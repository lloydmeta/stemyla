//! "Listen…": the page captures the sound of another browser tab, and keeps
//! it as a song (M1 of `docs/plans/completed/listen-along.md`).
//!
//! This module compiles natively, so the tests of the capture and its UI
//! need no browser.  [`Capture`] keeps the frames from the first sound to
//! the stop, [`TabCheck`] reads the stream after the pick, and [`Backlog`]
//! holds the blocks that wait for the write worker.  [`dialog`] and
//! [`status`] are the UI.  [`output_check`] and [`pick_input`] choose the
//! devices of the input route (M4).  The browser glue is in `listen/web.rs`,
//! and the glue of the devices in `listen/devices.rs`.

use crate::lane_store::LaneStore;
use crate::lanes::{LaneAudio, Overview, Shown, ShownLane};
use crate::store_meta::LaneFile;
use eframe::egui;
use engine::overview::GrowingOverview;
use engine::readahead::LaneFormat;
use std::collections::VecDeque;
use std::ops::Range;
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;

#[cfg(target_arch = "wasm32")]
pub mod devices;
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
pub const LISTEN_HOVER: &str = "Capture the sound of any app";
/// The title of the source dialog.
pub const DIALOG_TITLE: &str = "Listen along";
/// The option of the source dialog for a browser tab.
pub const TAB_OPTION: &str = "A browser tab";
/// The option of the source dialog for an input device (M4).
pub const INPUT_OPTION: &str = "An input device";
/// The rights notice of the source dialog.
pub const NOTICE: &str =
    "Capture only what you have the right to record.  The capture stays in this browser.";
/// Shown in the dialog when the last pick in this browser gave no audio.
/// It names no browser.
pub const NO_TAB_AUDIO_BEFORE: &str = "Last time, the picker shared no sound of a tab.  If the picker cannot share it, use an input device.";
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
/// Shown when the pick gave no audio track.  It also covers a picker that
/// cannot share a tab's sound, and names no browser.
pub const NO_AUDIO_TEXT: &str = "The tab shared no sound.  If the picker offers it, also share the tab's sound.  Else use an input device.";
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
/// (M2 of `plans/completed/listen-along.md`).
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
    Source::Tab.captured_text(frames)
}

/// The song's name, from the local date and time of the capture.  It has
/// no dot, since `file_title` cuts at the last dot, and it never names the
/// tab or the device.
pub fn capture_name(source: Source, [year, month, day, hour, minute]: [u32; 5]) -> String {
    let kind = match source {
        Source::Tab => "Tab",
        Source::Input => "Input",
    };
    format!("{kind} capture {year:04}-{month:02}-{day:02} {hour:02}-{minute:02}")
}

/// The route of a capture (M4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// A browser tab, through `getDisplayMedia`.
    #[default]
    Tab,
    /// An input device, through `getUserMedia`.
    Input,
}

/// Whether the stems of a capture from `source` play while it grows (the
/// maintainer's decision in review round 3 of M4).  An input capture in a
/// browser with no `AudioContext.setSinkId` plays its stems only after the
/// stop: the system output can be the loopback device, so the stems would
/// play into the capture.
pub fn live_stems(source: Source, has_sink_id: bool) -> bool {
    source == Source::Tab || has_sink_id
}

/// Whether Play is on.  `growing` is the [`live_stems`] of the growing
/// song, if one grows.  `capture` is the route of a capture that starts or
/// runs, if one does.  A growing song with no live stems plays only after
/// its end (review round 3 of M4).  An input capture with no `setSinkId`
/// keeps Play off until its end, with or without a growing song: the
/// system output can be the loopback device (intent review of M4, round 1).
pub fn play_enabled(growing: Option<bool>, capture: Option<Source>, has_sink_id: bool) -> bool {
    growing.is_none_or(|live| live) && capture.is_none_or(|source| live_stems(source, has_sink_id))
}

/// The hover text of Play when it is off ([`play_enabled`]).
/// `capture_grows` is true while the growing song of a capture shows: its
/// stems play after the stop.  Else an input capture runs, and its end
/// opens no stems.
pub fn play_off_text(capture_grows: bool) -> &'static str {
    if capture_grows {
        NO_SINK_TEXT
    } else {
        NO_SINK_CAPTURE_TEXT
    }
}

/// The status of an input capture before the first sound.
pub const INPUT_WAITING_TEXT: &str = "Listening to the input: waiting for sound…";
/// Shown when the last [`SILENCE_FRAMES`] of an input were all silence.
pub const INPUT_SILENT_TEXT: &str =
    "The input gives only silence.  Play the music into the input, or stop listening.";
/// Shown when the browser changes the sound of an input.
pub const INPUT_VOICE_PROCESSING_TEXT: &str =
    "This browser changes the input's sound, so the capture is not exact.";
/// Shown when an input capture stops before its first sound.
pub const INPUT_NOTHING_CAPTURED_TEXT: &str = "Nothing was captured: the input gave only silence.";
/// The status line of a growing song from an input.
pub const INPUT_GROWING_STATUS: &str = "Stems of the captured input";
/// Shown when the input gives one channel.
pub const MONO_TEXT: &str =
    "This input gives one channel, so the left and right of each stem are the same.";

impl Source {
    /// The status before the first sound.
    pub fn waiting_text(self) -> &'static str {
        match self {
            Source::Tab => WAITING_TEXT,
            Source::Input => INPUT_WAITING_TEXT,
        }
    }

    /// The status with sound: the minutes and seconds of the kept frames.
    pub fn captured_text(self, frames: usize) -> String {
        let secs = frames / CAPTURE_RATE as usize;
        let what = match self {
            Source::Tab => "a tab",
            Source::Input => "the input",
        };
        format!(
            "Listening to {what}: {}:{:02} captured.",
            secs / 60,
            secs % 60
        )
    }

    /// Shown after [`SILENCE_FRAMES`] of silence.
    pub fn silent_text(self) -> &'static str {
        match self {
            Source::Tab => SILENT_TEXT,
            Source::Input => INPUT_SILENT_TEXT,
        }
    }

    /// Shown when the browser changes the sound.
    pub fn voice_processing_text(self) -> &'static str {
        match self {
            Source::Tab => VOICE_PROCESSING_TEXT,
            Source::Input => INPUT_VOICE_PROCESSING_TEXT,
        }
    }

    /// Shown when a capture stops before its first sound.
    pub fn nothing_captured_text(self) -> &'static str {
        match self {
            Source::Tab => NOTHING_CAPTURED_TEXT,
            Source::Input => INPUT_NOTHING_CAPTURED_TEXT,
        }
    }

    /// The status line of the growing song of a capture from this route.
    pub fn growing_status(self) -> &'static str {
        match self {
            Source::Tab => TAB_GROWING_STATUS,
            Source::Input => INPUT_GROWING_STATUS,
        }
    }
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
    /// The frames of exact zeros since the last sound, for the silence
    /// warning.  It also counts the frames that the capture does not keep.
    silent_run: usize,
    /// The frames of exact zeros at the end of the kept frames.
    trailing_zeros: usize,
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
            trailing_zeros: 0,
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
        for pair in block[2 * start..2 * (start + kept)].chunks_exact(2) {
            if pair[0] == 0.0 && pair[1] == 0.0 {
                self.trailing_zeros += 1;
            } else {
                self.trailing_zeros = 0;
            }
        }
        Pushed {
            write: 2 * start..2 * (start + kept),
            at_limit: self.at_limit(),
        }
    }

    /// The frames kept.
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// The frames of exact zeros at the end of the kept frames (M4).  A
    /// frame after the limit does not count.
    pub fn trailing_zeros(&self) -> usize {
        self.trailing_zeros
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

/// The frames of the kept song at the stop (M4): the `written` frames
/// less the capture's trailing zeros.  It trims only when the file holds
/// each frame that the capture kept, so a refused block never trims sound.
/// It never trims below [`fewest_stated_frames`], so the open takes the
/// file.
pub fn trimmed_frames(capture: &Capture, written: usize) -> usize {
    if capture.frames() == written {
        (written - capture.trailing_zeros()).max(fewest_stated_frames(written))
    } else {
        written
    }
}

/// The fewest frames that the final header of a capture file of
/// `written` frames can state.  The file keeps each byte written.  The
/// page's open refuses a file larger than the largest file of its stated
/// length (`engine::decode::largest_file`).  The result is at most
/// `written`.
pub fn fewest_stated_frames(written: usize) -> usize {
    let bytes =
        engine::wav::HEADER_BYTES as u64 + written as u64 * engine::wav::F32_FRAME_BYTES as u64;
    let holds = |frames: usize| {
        let song = engine::decode::song_frames(frames as u64, CAPTURE_RATE);
        let length = engine::decode::HeadLength::Frames(song);
        engine::decode::largest_file(length, usize::try_from(song).unwrap_or(usize::MAX)) >= bytes
    };
    // The largest file grows with its frames: the search finds the first
    // frames that hold the bytes.
    let (mut low, mut high) = (0, written);
    while low < high {
        let middle = low + (high - low) / 2;
        if holds(middle) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    low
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

/// The `localStorage` key that keeps the `deviceId` of the input chosen
/// last (M4).
pub const INPUT_KEY: &str = "stemyla.listen.input";
/// The `localStorage` key that keeps the `deviceId` of the output chosen
/// last (M4).
pub const OUTPUT_KEY: &str = "stemyla.listen.output";

/// One audio device of the browser's list (`enumerateDevices`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    /// The `deviceId`: "default" for the entry of the system's default.
    pub id: String,
    /// The label: empty before the permission of `getUserMedia`.
    pub label: String,
    /// The `groupId`: equal for the endpoints of one physical device.
    pub group: String,
}

/// The `deviceId` of the browser's entry of the system's default device.
pub const DEFAULT_DEVICE: &str = "default";
/// The `deviceId` of Chrome's entry of the system's communications device,
/// on Windows.  It follows that device, so it is never a concrete sink.
pub const COMMUNICATIONS_DEVICE: &str = "communications";

/// The core name of a device label, in lower case: no "default - " or
/// "communications - " at its start, no " (virtual)" at its end, no word
/// "input" or "output", and single spaces.  So the input and the output of
/// one loopback device have the same core name, in any case.
pub fn core_name(label: &str) -> String {
    let label = label.to_lowercase();
    let label = ["default - ", "communications - "]
        .iter()
        .find_map(|prefix| label.strip_prefix(prefix))
        .unwrap_or(&label);
    let label = label.strip_suffix(" (virtual)").unwrap_or(label);
    label
        .split_whitespace()
        .filter(|word| *word != "input" && *word != "output")
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a label names a known loopback driver: BlackHole, or VB-CABLE
/// ("CABLE" and "VB-Audio").
pub fn is_loopback(label: &str) -> bool {
    let label = label.to_lowercase();
    label.contains("blackhole") || (label.contains("cable") && label.contains("vb-audio"))
}

/// What the check of the output of the stems gives (M4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputCheck {
    /// The input is a loopback device, and the output is the same device:
    /// the page would hear the stems.
    Refuse,
    /// The page cannot get the output's label.
    Unknown,
    Fine,
}

/// The check of the output of the stems against the input of the capture.
/// The same device has an equal core name, or an equal `groupId` that is
/// not empty.  `None` is a device that the page does not know.
pub fn output_check(input: Option<&Device>, output: Option<&Device>) -> OutputCheck {
    let same = |input: &Device, output: &Device| {
        let named = !input.label.is_empty() && !output.label.is_empty();
        (named && core_name(&input.label) == core_name(&output.label))
            || (!input.group.is_empty() && input.group == output.group)
    };
    match (input, output) {
        (Some(input), Some(output)) if is_loopback(&input.label) && same(input, output) => {
            OutputCheck::Refuse
        }
        (_, Some(output)) if !output.label.is_empty() => OutputCheck::Fine,
        _ => OutputCheck::Unknown,
    }
}

/// The input that the setup selects first: the `remembered` one, if
/// listed; else the first that names a known loopback driver; else the
/// browser's default entry; else the first.
pub fn pick_input<'a>(inputs: &'a [Device], remembered: Option<&str>) -> Option<&'a Device> {
    remembered
        .and_then(|id| inputs.iter().find(|d| d.id == id))
        .or_else(|| inputs.iter().find(|d| is_loopback(&d.label)))
        .or_else(|| inputs.iter().find(|d| d.id == DEFAULT_DEVICE))
        .or_else(|| inputs.first())
}

/// The `deviceId` that `setSinkId` takes for the output `chosen` (M4).
/// For the choice "Default" (`None`), it is the concrete device that the
/// default entry names.  First it is a device with an equal core name and
/// an equal `groupId` that is not empty.  Then it is a device with an equal
/// core name.  Then it is the first concrete device of the default entry's
/// `groupId`, for a label in another language.  So a later change of the system output does not
/// move the stems.  The "communications" entry is not concrete.  With no
/// such device, it is "", the default.
pub fn sink_id(chosen: Option<&str>, outputs: &[Device]) -> String {
    if let Some(id) = chosen {
        return id.to_string();
    }
    let Some(default) = outputs.iter().find(|d| d.id == DEFAULT_DEVICE) else {
        return String::new();
    };
    let core = core_name(&default.label);
    let concrete = || {
        outputs
            .iter()
            .filter(|d| d.id != DEFAULT_DEVICE && d.id != COMMUNICATIONS_DEVICE)
    };
    let is_named = |d: &Device| !core.is_empty() && core_name(&d.label) == core;
    let is_grouped = |d: &Device| !d.group.is_empty() && d.group == default.group;
    concrete()
        .find(|d| is_named(d) && is_grouped(d))
        .or_else(|| concrete().find(|d| is_named(d)))
        .or_else(|| concrete().find(|d| is_grouped(d)))
        .map_or_else(String::new, |d| d.id.clone())
}

/// The platform, for the text of the setup steps only (M4): it never
/// gates a feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Windows,
    Other,
}

/// The platform from `navigator.userAgentData.platform` (`ua_platform`),
/// else from `navigator.platform`.
pub fn platform(ua_platform: Option<&str>, platform: Option<&str>) -> Platform {
    let name = ua_platform
        .filter(|name| !name.is_empty())
        .or(platform)
        .unwrap_or_default()
        .to_lowercase();
    if name.starts_with("mac") {
        Platform::Mac
    } else if name.starts_with("win") {
        Platform::Windows
    } else {
        Platform::Other
    }
}

/// Whether an input gives one channel, from the `channelCount` of its
/// settings: the left and the right of each stem are then the same.
pub fn is_mono(channel_count: Option<u32>) -> bool {
    channel_count == Some(1)
}

/// The title of the setup steps of the input route.
pub const SETUP_TITLE: &str = "Set up an input device";
/// The button of the setup steps that starts the capture.
pub const START_BUTTON: &str = "Start listening";
/// The button of the setup steps that goes back to the source dialog.
pub const BACK_BUTTON: &str = "Back";
/// Shown while the page waits for the permission and the device list.
pub const LISTING_TEXT: &str = "Waiting for the list of devices…";
/// What to do when an input does not open or the device list fails (M4,
/// finding 1-44 of review round 1).  It names no browser.
pub const INPUT_HELP_TEXT: &str = "The page could not use an input device.  Allow this page to use the microphone in the browser and in the system's settings.  Then choose \"An input device\" again.";

/// The error of an input that does not open, or of a device list that
/// fails: [`INPUT_HELP_TEXT`], then the browser's text `error`.
pub fn input_error_text(error: &str) -> String {
    format!("{INPUT_HELP_TEXT}  The browser said: {error}")
}

/// Shown when the output check gives [`OutputCheck::Refuse`].
pub const SAME_DEVICE_TEXT: &str = "The stems would play into the loopback device, and the page would hear them.  Choose another output.";
/// Shown when the output check gives [`OutputCheck::Unknown`].
pub const PICK_OUTPUT_TEXT: &str = "Play the stems on an output that is not the loopback device.";
/// Step 3, the row of a growing song and the hover of Play, when the
/// browser cannot choose the output of the stems (no
/// `AudioContext.setSinkId`): the stems of an input capture do not play
/// while it grows (the maintainer's decision in review round 3 of M4).
pub const NO_SINK_TEXT: &str =
    "This browser cannot choose an output, so the stems play after you stop listening.";
/// The row of an input capture with no growing song, and the hover of Play
/// then, when the browser cannot choose an output.  The end opens no stems
/// then (finding 7-1 of review round 7 of M4).
pub const NO_SINK_CAPTURE_TEXT: &str =
    "This browser cannot choose an output, so the page plays nothing until you stop listening.";
/// Step 3 of the setup steps: the output check cannot see an output that
/// includes the loopback device.
pub const MULTI_OUTPUT_TEXT: &str = "Do not choose an output that also plays on the loopback device, such as a Multi-Output Device.  The page cannot see it.";

/// The Windows text of step 3 for an output that also plays on the cable
/// (finding 2-8 of review round 2 of M4).  A Multi-Output Device exists
/// only on macOS.
pub const WINDOWS_MULTI_OUTPUT_TEXT: &str =
    "Do not choose an output that also plays on the cable.  The page cannot see it.";
/// The label of the choice of the input.
pub const INPUT_CHOICE: &str = "Stemyla listens to";
/// The label of the choice of the output of the stems.
pub const OUTPUT_CHOICE: &str = "Stemyla plays on";
/// The status of step 3 when the output check gives [`OutputCheck::Fine`].
pub const NOT_LOOPBACK_TEXT: &str = "Not the loopback device";
/// The status of step 1 when no input names a known loopback driver.
pub const NO_LOOPBACK_TEXT: &str = "No loopback device found";
/// The choice of the output that follows the system's default.
pub const DEFAULT_CHOICE: &str = "Default";
/// The title of step 3, on each platform.
pub const PLAY_TITLE: &str = "Play the stems on your headphones";

/// The texts of the setup steps of one platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetupText {
    /// The name of the platform, next to the title.
    pub name: &'static str,
    pub install_title: &'static str,
    pub install_body: &'static str,
    /// The page of the loopback driver.
    pub driver_url: &'static str,
    pub send_title: &'static str,
    pub send_body: &'static str,
    pub play_body: &'static str,
    /// The text of step 3 for an output that also plays on the loopback
    /// device.
    pub multi_output: &'static str,
    /// The note under the steps.
    pub note: &'static str,
}

/// The macOS steps when the browser can choose the output of the stems.
pub const MAC_TEXT: SetupText = SetupText {
    name: "macOS",
    install_title: "Install BlackHole 2ch",
    install_body: "BlackHole is a free loopback driver.  It adds an output and an input called BlackHole 2ch.",
    driver_url: "https://github.com/ExistentialAudio/BlackHole",
    send_title: "Send the sound of the Mac to BlackHole",
    send_body: "In System Settings > Sound > Output, choose BlackHole 2ch.  Then play the music.",
    play_body: "Stemyla must not play into BlackHole, or it hears itself.",
    multi_output: MULTI_OUTPUT_TEXT,
    note: "macOS sends all sound to BlackHole, notifications too.  Set the output back to your speakers after you listen.  Stemyla remembers these choices.",
};

/// The macOS steps when the browser cannot choose the output of the stems
/// (no `AudioContext.setSinkId`).  Step 2 sends the system output to
/// BlackHole, as [`MAC_TEXT`] does.  The stems play after the stop, so the
/// note says to set the system output back first.
pub const MAC_NO_SINK_TEXT: SetupText = SetupText {
    play_body: NO_SINK_TEXT,
    note: "macOS sends all sound to BlackHole, notifications too.  After you stop listening, set the system output back to your headphones.  Stemyla remembers these choices.",
    ..MAC_TEXT
};

/// The Windows steps.  The Volume mixer sends only the app that plays the
/// music to the cable, with or without `AudioContext.setSinkId`.
pub const WINDOWS_TEXT: SetupText = SetupText {
    name: "Windows",
    install_title: "Install VB-CABLE",
    install_body: "VB-CABLE is a loopback driver.  Install it as administrator, then restart Windows.",
    driver_url: "https://vb-audio.com/Cable/",
    send_title: "Send only the music to the cable",
    send_body: "In Settings > System > Sound > Volume mixer, find the app that plays the music.  Set its output device to CABLE Input.  Then play the music.",
    play_body: "Choose any output but the cable.  The default speakers are fine.",
    multi_output: WINDOWS_MULTI_OUTPUT_TEXT,
    note: "Only the app that plays the music goes to the cable.  Other apps keep playing on your speakers.  Stemyla remembers these choices.",
};

/// The Windows steps when the browser cannot choose the output of the
/// stems (no `AudioContext.setSinkId`).  Step 3 shows no output to choose.
pub const WINDOWS_NO_SINK_TEXT: SetupText = SetupText {
    play_body: NO_SINK_TEXT,
    ..WINDOWS_TEXT
};

/// The texts of the setup steps.  `Other` gets the macOS steps.
pub fn setup_text(platform: Platform, has_sink_id: bool) -> SetupText {
    match (platform, has_sink_id) {
        (Platform::Windows, true) => WINDOWS_TEXT,
        (Platform::Windows, false) => WINDOWS_NO_SINK_TEXT,
        (_, true) => MAC_TEXT,
        (_, false) => MAC_NO_SINK_TEXT,
    }
}

/// The state of the setup steps of the input route (M4): the devices, the
/// choices, the platform and the permission's error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    pub platform: Platform,
    /// The browser has `AudioContext.setSinkId`.
    pub has_sink_id: bool,
    /// The device list arrived.
    pub listed: bool,
    pub inputs: Vec<Device>,
    pub outputs: Vec<Device>,
    /// The browser's error when the user or the browser refused the list.
    pub error: Option<String>,
    /// The `deviceId` of the chosen input.
    pub input: Option<String>,
    /// The `deviceId` of the chosen output, or `None` for "Default".
    pub output: Option<String>,
}

impl Setup {
    /// The setup before the device list.
    pub fn new(platform: Platform, has_sink_id: bool) -> Self {
        Self {
            platform,
            has_sink_id,
            listed: false,
            inputs: Vec::new(),
            outputs: Vec::new(),
            error: None,
            input: None,
            output: None,
        }
    }

    /// Takes the device list.  The input is [`pick_input`].  The output is
    /// the remembered one when the browser can choose an output and lists
    /// it, else "Default".
    pub fn take_list(
        &mut self,
        inputs: Vec<Device>,
        outputs: Vec<Device>,
        remembered_input: Option<&str>,
        remembered_output: Option<&str>,
    ) {
        self.input = pick_input(&inputs, remembered_input).map(|d| d.id.clone());
        self.output = remembered_output
            .filter(|id| self.has_sink_id && outputs.iter().any(|d| d.id == *id))
            .map(str::to_string);
        self.inputs = inputs;
        self.outputs = outputs;
        self.listed = true;
        self.error = None;
    }

    /// Takes the browser's error of a refused list.
    pub fn take_error(&mut self, error: String) {
        self.listed = true;
        self.error = Some(error);
    }

    /// The chosen input.
    pub fn input_device(&self) -> Option<&Device> {
        let id = self.input.as_deref()?;
        self.inputs.iter().find(|d| d.id == id)
    }

    /// The output of the check: the chosen output, else the browser's
    /// default entry, else `None`.
    pub fn checked_output(&self) -> Option<&Device> {
        let id = self.output.as_deref().unwrap_or(DEFAULT_DEVICE);
        self.outputs.iter().find(|d| d.id == id)
    }

    /// The check of the output against the chosen input.
    pub fn check(&self) -> OutputCheck {
        output_check(self.input_device(), self.checked_output())
    }

    /// The sink of the stems, when the browser can choose it: the
    /// concrete `deviceId` of [`sink_id`], and the label of that device or
    /// of the default entry.
    pub fn sink(&self) -> Option<(String, Option<String>)> {
        if !self.has_sink_id {
            return None;
        }
        let id = sink_id(self.output.as_deref(), &self.outputs);
        let label = [id.as_str(), DEFAULT_DEVICE]
            .iter()
            .find_map(|want| self.outputs.iter().find(|d| d.id == *want))
            .map(|d| d.label.clone());
        Some((id, label))
    }

    /// The first input that names a known loopback driver, for step 1.
    pub fn loopback_found(&self) -> Option<&Device> {
        self.inputs.iter().find(|d| is_loopback(&d.label))
    }

    /// The page refuses the start: the browser can choose the output of
    /// the stems, and the check gives [`OutputCheck::Refuse`].  With no
    /// `setSinkId`, the stems do not play while the capture grows, so the
    /// page never refuses (review round 3 of M4).
    pub fn refuses(&self) -> bool {
        self.has_sink_id && self.check() == OutputCheck::Refuse
    }

    /// "Start listening" is on: the list arrived with no error, an input
    /// is chosen, and the page does not refuse.
    pub fn can_start(&self) -> bool {
        self.listed && self.error.is_none() && self.input_device().is_some() && !self.refuses()
    }
}

/// What the setup steps give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupOutcome {
    Open,
    Back,
    Start,
}

/// The width of the setup steps, in points.
const SETUP_WIDTH: f32 = 600.0;
/// The colour of a status that is fine (the mocks' green).
const FINE_COLOUR: egui::Color32 = egui::Color32::from_rgb(127, 212, 146);

/// The name of a device in a choice: its label, else its `deviceId`.
fn device_name(device: &Device) -> &str {
    if device.label.is_empty() {
        &device.id
    } else {
        &device.label
    }
}

/// One step of the setup steps: its number, its title, and what `body`
/// draws under the title.
fn setup_step(ui: &mut egui::Ui, number: u8, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.label(egui::RichText::new(number.to_string()).strong());
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(title).strong());
                body(ui);
            });
        });
    });
}

/// A choice of one device of `devices`, after the label `name`.  `first`
/// is an entry for `None`, if any.  With `first`, the choice does not list
/// the browser's "default" and "communications" entries.  Gives the new
/// choice.
fn device_choice(
    ui: &mut egui::Ui,
    name: &str,
    devices: &[Device],
    first: Option<&str>,
    chosen: &Option<String>,
) -> Option<String> {
    let mut choice = chosen.clone();
    let shown = |choice: &Option<String>| match choice {
        Some(id) => devices
            .iter()
            .find(|d| d.id == *id)
            .map_or(id.as_str(), device_name)
            .to_string(),
        None => first.unwrap_or_default().to_string(),
    };
    ui.horizontal(|ui| {
        ui.label(name);
        egui::ComboBox::from_id_salt(name)
            .selected_text(shown(&choice))
            .show_ui(ui, |ui| {
                if let Some(first) = first {
                    ui.selectable_value(&mut choice, None, first);
                }
                for device in devices.iter().filter(|d| {
                    first.is_none() || (d.id != DEFAULT_DEVICE && d.id != COMMUNICATIONS_DEVICE)
                }) {
                    ui.selectable_value(&mut choice, Some(device.id.clone()), device_name(device));
                }
            });
    });
    choice
}

/// The setup steps of the input route (M4): the platform's three steps,
/// the choices of the input and the output, the check, the note, "Back"
/// and "Start listening".  A choice changes `setup`.
#[cfg_attr(mutants, mutants::skip)]
pub fn setup(ctx: &egui::Context, setup: &mut Setup) -> SetupOutcome {
    let mut outcome = SetupOutcome::Open;
    let modal = egui::Modal::new(egui::Id::new("listen_setup")).show(ctx, |ui| {
        ui.set_width(SETUP_WIDTH);
        ui.horizontal(|ui| {
            ui.heading(SETUP_TITLE);
            ui.add_space(12.0);
            let shown = match setup.platform {
                Platform::Windows => Platform::Windows,
                Platform::Mac | Platform::Other => Platform::Mac,
            };
            let mut choice = shown;
            ui.selectable_value(&mut choice, Platform::Mac, MAC_TEXT.name);
            ui.selectable_value(&mut choice, Platform::Windows, WINDOWS_TEXT.name);
            if choice != shown {
                setup.platform = choice;
            }
        });
        let text = setup_text(setup.platform, setup.has_sink_id);
        let ready = setup.listed && setup.error.is_none();
        let warn = ui.visuals().warn_fg_color;
        let error = ui.visuals().error_fg_color;
        setup_step(ui, 1, text.install_title, |ui| {
            ui.label(text.install_body);
            ui.hyperlink(text.driver_url);
            if !setup.listed {
                ui.label(LISTING_TEXT);
            } else if ready {
                match setup.loopback_found() {
                    Some(found) => {
                        ui.colored_label(FINE_COLOUR, format!("Found {}", device_name(found)))
                    }
                    None => ui.colored_label(warn, NO_LOOPBACK_TEXT),
                };
            }
        });
        setup_step(ui, 2, text.send_title, |ui| {
            ui.label(text.send_body);
            if let Some(why) = &setup.error {
                ui.colored_label(error, why.as_str());
            } else if setup.listed {
                setup.input = device_choice(ui, INPUT_CHOICE, &setup.inputs, None, &setup.input);
            }
        });
        setup_step(ui, 3, PLAY_TITLE, |ui| {
            ui.label(text.play_body);
            if !setup.has_sink_id {
                return;
            }
            if ready {
                let default = setup
                    .outputs
                    .iter()
                    .find(|d| d.id == DEFAULT_DEVICE)
                    .map_or(DEFAULT_CHOICE, device_name)
                    .to_string();
                setup.output = device_choice(
                    ui,
                    OUTPUT_CHOICE,
                    &setup.outputs,
                    Some(&default),
                    &setup.output,
                );
                match setup.check() {
                    OutputCheck::Fine => ui.colored_label(FINE_COLOUR, NOT_LOOPBACK_TEXT),
                    OutputCheck::Refuse => ui.colored_label(error, SAME_DEVICE_TEXT),
                    OutputCheck::Unknown => ui.colored_label(warn, PICK_OUTPUT_TEXT),
                };
            }
            ui.label(text.multi_output);
        });
        ui.label(egui::RichText::new(text.note).weak());
        ui.separator();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(setup.can_start(), egui::Button::new(START_BUTTON))
                .clicked()
            {
                outcome = SetupOutcome::Start;
            }
            if ui.button(BACK_BUTTON).clicked() {
                outcome = SetupOutcome::Back;
            }
        });
    });
    if outcome == SetupOutcome::Open && modal.should_close() {
        SetupOutcome::Back
    } else {
        outcome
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
/// capture: the sound of a tab (`getDisplayMedia` with the constraint
/// `suppressLocalAudioPlayback`) or an input (`getUserMedia`).
pub fn listen_offered(has_tab_route: bool, has_user_media: bool) -> bool {
    has_tab_route || has_user_media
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

/// Whether the shown song grows, and what makes its stems.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grows {
    /// The song does not grow.
    No,
    /// The song of a capture, from the click to its end.
    Capture,
    /// The song of a file, while its separation runs.
    File,
    /// A copy with a stem that did not arrive.  Its files do not grow: a
    /// stem comes whole.
    Arriving,
}

impl Grows {
    /// The hover text of a control that the song turns off.  A song that
    /// does not grow turns no control off, so it has no text.
    pub fn off_hover(self) -> &'static str {
        match self {
            Grows::No => "",
            Grows::Capture => LISTENING_HOVER,
            Grows::File => SEPARATING_HOVER,
            Grows::Arriving => ARRIVING_HOVER,
        }
    }
}

/// The controls that a song turns on (M3 of listen-along).  A growing
/// song turns off each control that reads the lane files up to the song's
/// frames.  The song of a capture also turns the opens off: an open would
/// replace it while the capture goes on.  The mix lane's follower is not
/// here: `load_song_with` makes none for a growing song.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowed {
    /// A dropped file, the file picker, the Storage menu's "Open" and the
    /// demo song.
    pub open: bool,
    pub classic_drums: bool,
    /// The save and the export.
    pub save: bool,
    pub spectrograms: bool,
    /// "Separate 6 stems": the stems of the growing song are not yet
    /// kept.
    pub separate: bool,
}

/// The controls that `song` turns on.  The opens are on unless the song is
/// a capture's.  Each other control is on only for a song that does not
/// grow: it is off while the song grows, also after the job's `done` and
/// the stop, until the end.
pub fn allowed(song: Grows) -> Allowed {
    let on = song == Grows::No;
    Allowed {
        open: song != Grows::Capture,
        classic_drums: on,
        save: on,
        spectrograms: on,
        separate: on,
    }
}

/// The hover text of a control that the song of a capture turns off.
pub const LISTENING_HOVER: &str = "Wait for the end of listening.";
/// The hover text of a control that the song of a file turns off while its
/// separation runs.
pub const SEPARATING_HOVER: &str = "Wait for the end of the separation.";
/// The hover text of a control that a song turns off while a stem of it is
/// missing.
pub const ARRIVING_HOVER: &str = "Wait for each stem of the song.";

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
    /// "An input device" (M4).
    Input,
}

/// What the dialog shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    /// The last pick in this browser gave no audio track.
    pub no_tab_audio_before: bool,
    /// The browser has the tab route: `getDisplayMedia` and the constraint
    /// `suppressLocalAudioPlayback` (finding 3-10 of review round 3 of M4).
    pub tab: bool,
    /// The browser has `getUserMedia`.
    pub input: bool,
}

impl Default for Offer {
    /// Both routes, and no pick before.
    fn default() -> Self {
        Self {
            no_tab_audio_before: false,
            tab: true,
            input: true,
        }
    }
}

/// The source dialog: "A browser tab" and "An input device", each when the
/// browser has its route, the rights notice and "Cancel".  The tab option
/// stays first.
#[cfg_attr(mutants, mutants::skip)]
pub fn dialog(ctx: &egui::Context, offer: Offer) -> DialogOutcome {
    let mut outcome = DialogOutcome::Open;
    let modal = egui::Modal::new(egui::Id::new("listen_dialog")).show(ctx, |ui| {
        ui.set_max_width(440.0);
        ui.heading(DIALOG_TITLE);
        ui.label(NOTICE);
        ui.separator();
        if offer.tab && ui.button(TAB_OPTION).clicked() {
            outcome = DialogOutcome::Tab;
        }
        if offer.tab && offer.no_tab_audio_before {
            ui.small(NO_TAB_AUDIO_BEFORE);
        }
        if offer.input && ui.button(INPUT_OPTION).clicked() {
            outcome = DialogOutcome::Input;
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
    /// The route of the capture.
    pub source: Source,
    /// The frames kept.
    pub frames: usize,
    /// No sound yet.
    pub waiting: bool,
    /// The last [`SILENCE_FRAMES`] were all silence.
    pub silent: bool,
    /// The browser does not mute the tab.
    pub not_muted: bool,
    /// The browser changes the sound.
    pub voice_processing: bool,
    /// The input gives one channel (M4).
    pub mono: bool,
    /// The capture's separation falls behind the music.
    pub behind: bool,
    /// Why browser storage failed the stems of the capture, if it did.
    pub unstored: Option<String>,
    /// The page plays nothing while the capture runs ([`play_enabled`]),
    /// and no growing song says why.
    pub no_sink: bool,
}

impl Listening {
    /// The first line of the status row.
    pub fn line(&self) -> String {
        if self.waiting {
            self.source.waiting_text().to_string()
        } else {
            self.source.captured_text(self.frames)
        }
    }

    /// The warnings under the first line, in order.
    pub fn warnings(&self) -> Vec<String> {
        let unstored = self.unstored.as_deref().map(|why| unstored_text(why, true));
        [
            (self.no_sink, NO_SINK_CAPTURE_TEXT),
            (self.silent, self.source.silent_text()),
            (self.not_muted, NOT_MUTED_TEXT),
            (self.voice_processing, self.source.voice_processing_text()),
            (self.mono, MONO_TEXT),
            (self.behind && unstored.is_none(), BEHIND_TEXT),
        ]
        .into_iter()
        .filter(|(shown, _)| *shown)
        .map(|(_, text)| text.to_string())
        .chain(unstored)
        .collect()
    }
}

/// The button of the status row that brings a growing song's head near
/// the music (M3 of listen-along).
pub const GO_LIVE_BUTTON: &str = "Go live";
/// The label of the band of a stem lane between the playable edge and the
/// live edge.
pub const SEPARATING_LABEL: &str = "separating";
/// The status line of the growing song of a tab capture, before
/// ", playing on" and the output.  The status row says its state.
pub const TAB_GROWING_STATUS: &str = "Stems of the captured tab";
/// The head of the status line of the growing song of a file, before the
/// notes of its open.  The progress bar shows the progress.
pub const FILE_GROWING_STATUS: &str = "Separating; the stems play as they are made";
/// The text of a growing song after its stems failed.
pub const STEMS_FAILED_TEXT: &str = "The separation stopped, so this capture keeps no stems.";

/// The chunk and the overlap of the worker when the page's query names
/// none.  `stem-protocol` holds them, and a test of `xtask` ties them to
/// `roformer::CHUNK` and `roformer::OVERLAP` (LAYER-1).
pub use stem_protocol::{DEFAULT_CHUNK, DEFAULT_OVERLAP};
/// The time of one chunk on this Mac, in seconds: the lower quartile that
/// `e2e perf` gates.  The estimate of the first stems uses it.
pub const CHUNK_SECS: f64 = 3.43;
/// The guard of "Go live", in seconds: the larger of 1 s and twice the
/// latest lateness of a `stored`.  `e2e capture-play` measured at most
/// 0.36 s on the M2 Pro (Step 7 of the M3 plan, TD-114).
pub const GO_LIVE_GUARD_SECS: f64 = 1.0;

/// The step of the demixer in frames, `chunk / overlap`, as the worker
/// takes the settings: a value that the query does not name is the
/// default.
pub fn step_frames(chunk: Option<usize>, overlap: Option<usize>) -> usize {
    chunk.unwrap_or(DEFAULT_CHUNK) / overlap.unwrap_or(DEFAULT_OVERLAP).max(1)
}

/// The target of "Go live", in frames: `edge - (step - since) - guard`,
/// with `since` (the seconds since the last `stored`) clamped to
/// `0..step`.  `None` if the target is not past `head`.
pub fn go_live_target(
    edge: u64,
    head: u64,
    since_secs: f64,
    step_secs: f64,
    guard_secs: f64,
) -> Option<u64> {
    let since = since_secs.clamp(0.0, step_secs);
    let back = ((step_secs - since + guard_secs) * f64::from(CAPTURE_RATE)).round() as u64;
    edge.checked_sub(back).filter(|&target| target > head)
}

/// A seek of a growing song clamps to its playable edge.  Else the player
/// clamps it.
pub fn clamp_seek(frame: u64, edge: u64, growing: bool) -> u64 {
    if growing { frame.min(edge) } else { frame }
}

/// The loop of a growing song ends at most `crossfade` frames before the
/// playable edge, since each wrap reads `crossfade` frames after the end.
pub fn clamp_loop(start: u64, end: u64, edge: u64, crossfade: u64, growing: bool) -> (u64, u64) {
    if !growing {
        return (start, end);
    }
    let last = edge.saturating_sub(crossfade);
    (start.min(last), end.min(last))
}

/// The state of a player that a load of the same song can carry: what the
/// controls of the player say before the load (M4 of
/// `docs/plans/completed/play-while-stemming-files.md`).  The caller of the
/// load says what to carry: it takes the whole state, or
/// [`Carried::head_only`], [`Carried::paused`] or [`Carried::at_open`].
/// Then [`Carried::apply`] gives it to the controls of after the load.  The
/// load carries the tempo by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Carried {
    /// The playhead.
    pub head: u64,
    /// Whether the player plays.
    pub playing: bool,
    /// The loop region, if the loop is on.
    pub looping: Option<(u64, u64)>,
}

impl Carried {
    /// The state of the player of `params`.
    pub fn of(params: &engine::SharedParams) -> Self {
        Self {
            head: params.playhead(),
            playing: params.playing.load(Relaxed),
            looping: params.loop_region(),
        }
    }

    /// Only the playhead: the song is paused after the load, with no loop.
    pub fn head_only(self) -> Self {
        Self {
            looping: None,
            ..self.paused()
        }
    }

    /// The playhead and the loop: the song is paused after the load.
    pub fn paused(self) -> Self {
        Self {
            playing: false,
            ..self
        }
    }

    /// The state for the open of a growing song with the playable edge
    /// `edge`.  A playhead under the edge stays, and one at or past it goes
    /// to 0.  The loop is clamped as [`clamp_loop`] clamps it, for a
    /// crossfade of `crossfade` frames.  A loop that is then empty is off.
    /// The play state stays.
    pub fn at_open(self, edge: u64, crossfade: u64) -> Self {
        let head = if self.head < edge { self.head } else { 0 };
        let looping = self
            .looping
            .map(|(start, end)| clamp_loop(start, end, edge, crossfade, true))
            .filter(|(start, end)| end > start);
        Self {
            head,
            looping,
            ..self
        }
    }

    /// Gives the state to `params`, the controls of after the load: a seek
    /// to the playhead, the play state of a player that plays, and the
    /// loop.  It never pauses and never clears a loop: new controls are
    /// paused, with no loop.
    pub fn apply(self, params: &engine::SharedParams) {
        params.request_seek(self.head);
        if self.playing {
            params.playing.store(true, Relaxed);
        }
        if let Some((start, end)) = self.looping {
            params.set_loop(start, end);
        }
    }
}

/// How the growing song ends for a kept song (M5 of
/// `docs/plans/completed/play-while-stemming-files.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrowingEnd {
    /// The song is not the end of the growing song.
    NotTheEnd,
    /// The lanes of the kept song go on the player of the growing song.
    SamePlayer,
    /// The kept song opens with a new player.
    NewPlayer,
}

impl GrowingEnd {
    /// The end of a growing song that shows the lanes `shown`, for its
    /// kept song `kept`.  `failed` says that the core of the growing song
    /// failed.  The same player stays on one condition.  The core did not
    /// fail.  The lane names of `kept` are `shown`.  Each stem lane of
    /// `kept` is a stored lane.  The stem lanes are those with a name of
    /// `stem_protocol::STEMS`.
    ///
    /// Reason for the stored part: the reader of the growing song keeps
    /// the `.part` path of a stem that did not move, and that stem comes
    /// in memory.  The shown lane and the reader would then differ.
    pub fn of(failed: bool, shown: &[&str], kept: &Shown) -> Self {
        let stems_stored = kept
            .lanes
            .iter()
            .filter(|lane| stem_protocol::STEMS.contains(&lane.name.as_str()))
            .all(|lane| lane.audio.file().is_some());
        if !failed && kept.names() == shown && stems_stored {
            GrowingEnd::SamePlayer
        } else {
            GrowingEnd::NewPlayer
        }
    }
}

/// The frames that a lanes view that ends at the frame `end` spans: at
/// least 1.  The view of a capture's growing song ends at the live edge.
pub fn view_frames(end: u64) -> u64 {
    end.max(1)
}

/// What one lane of a growing song shows: a fill from 0 to `filled`, and
/// the band "separating" over `band`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaneSpan {
    pub filled: u64,
    pub band: Option<Range<u64>>,
}

/// The original lane fills to the live edge.  Each other lane fills to
/// the playable edge, with the band from there to the live edge.
pub fn lane_span(original: bool, live: u64, edge: u64) -> LaneSpan {
    let filled = if original { live } else { edge.min(live) };
    LaneSpan {
        filled,
        band: (filled < live).then_some(filled..live),
    }
}

/// What the lane `name` of the shown song `song` shows while the song
/// grows, in a lanes view that ends at the frame `end`, with the playable
/// edge `edge`.  Each lane of a capture's song has a span, as
/// [`lane_span`] gives it.  Of a file's song, only a stem lane has one,
/// with the band from the playable edge to `end`.  A lane with no span
/// draws as the lane of a kept song.
pub fn growing_lane_span(song: Grows, name: &str, end: u64, edge: u64) -> Option<LaneSpan> {
    match song {
        Grows::No | Grows::Arriving => None,
        Grows::Capture => Some(lane_span(name == "original", end, edge)),
        Grows::File => stem_index(name).map(|_| lane_span(false, end, edge)),
    }
}

/// The waveform of one lane of a growing song.
#[derive(Clone, Copy, Debug)]
pub struct LaneWave<'a> {
    /// Whole columns, each of `column_frames` frames, from frame 0.
    pub columns: &'a [(f32, f32)],
    pub column_frames: u64,
    /// The scale of the lane: `GrowingOverview::scale()`.
    pub scale: f32,
    /// The lane draws its wave only before this frame.
    pub frames: u64,
}

/// For each pixel of a lane of `pixels` pixels that spans `view` frames:
/// the pixel, and the lowest low and the highest high of its columns.  The
/// wave ends at the smallest of `wave.frames`, `view` and the frames of the
/// columns.  A pixel gives a line only if its first frame is before that
/// end, and its low and its high are finite.  The last pixel reads the
/// whole column that holds the last frame before the end.  So when the end
/// is inside a column, its line can hold samples of less than one column
/// after the end.  When the end is on a column boundary, its line holds
/// none.  Each product is in `u64`, since
/// `x * view` passes 32 bits in the page.  It does not apply the scale.
pub fn wave_pixels<'a>(
    wave: &LaneWave<'a>,
    view: u64,
    pixels: usize,
) -> impl Iterator<Item = (usize, f32, f32)> + 'a {
    let LaneWave {
        columns,
        column_frames,
        frames,
        ..
    } = *wave;
    let held = (columns.len() as u64).saturating_mul(column_frames);
    let end = frames.min(view).min(held);
    let first_frame = move |x: usize| x as u64 * view / pixels as u64;
    (0..pixels)
        .filter(move |&x| first_frame(x) < end)
        .filter_map(move |x| {
            let a = first_frame(x) / column_frames;
            let b = first_frame(x + 1)
                .min(end)
                .div_ceil(column_frames)
                .max(a + 1);
            let (low, high) = columns[a as usize..b as usize]
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), column| {
                    (low.min(column.0), high.max(column.1))
                });
            (low.is_finite() && high.is_finite()).then_some((x, low, high))
        })
}

/// The overview of one lane of unknown length: of a growing song, or of
/// a separation that runs.  It needs no `CaptureLink` and no JS type.  It holds at
/// most 4,096 columns, 32 kB.
#[derive(Default)]
pub struct LaneOverview {
    overview: GrowingOverview,
}

impl LaneOverview {
    pub fn new() -> LaneOverview {
        LaneOverview::default()
    }

    /// Takes samples, interleaved stereo, each frame in its order.  It
    /// borrows them, and copies none (MEM-1).  Panics on an odd length, as
    /// [`Capture::push`] does.
    pub fn put(&mut self, kept: &[f32]) {
        assert!(
            kept.len().is_multiple_of(2),
            "a stereo block has whole frames"
        );
        for pair in kept.chunks_exact(2) {
            self.overview.put_frame(pair[0], pair[1]);
        }
    }

    /// Takes peak columns of `stem_protocol::PEAK_COLUMN_FRAMES` frames, in
    /// their order.  It counts each one as a whole column.  So after the
    /// short last column of a lane, the frames of the columns can pass the
    /// frames of the lane by at most 255.
    pub fn put_columns(&mut self, columns: &[(f32, f32)]) {
        self.overview.put_columns(columns);
    }

    /// The wave of the lane, which draws only before `frames`: the whole
    /// columns, their scale now, and the smaller of `frames` and the frames
    /// of the columns.  A caller with no limit gives `u64::MAX`.
    pub fn wave(&self, frames: u64) -> LaneWave<'_> {
        LaneWave {
            columns: self.overview.columns(),
            column_frames: self.overview.column_frames() as u64,
            scale: self.overview.scale(),
            frames: frames.min(self.overview.frames() as u64),
        }
    }

    /// The largest magnitude of the columns, and 0 for no column.
    pub fn loudest(&self) -> f32 {
        self.overview.loudest()
    }
}

/// What one reply did to the [`StemOverviews`] of its job.
#[derive(Clone, Debug, PartialEq)]
pub enum Took {
    /// The columns of the reply are in the lanes.
    Columns,
    /// The reply changed nothing.  The lanes were suspended before it, or
    /// it has the columns of no stem, and they fit its frames.
    Nothing,
    /// The lanes became suspended with this reply, for this cause.
    Suspended(String),
}

/// The log line of a job whose stem lanes became suspended for `cause`.  It
/// has no prefix.  The separator logs it after "separator: " for a preview.
/// A core with no capture logs it after "separator: " too.  The link of a
/// capture logs it after "listen: ".
pub fn suspended_line(cause: &str) -> String {
    format!("the stem graphs are suspended until this job ends: {cause}")
}

/// Why `columns` wire columns of a stem do not fit `frames` frames so far
/// of a song of `len`, or `None` if they fit.  The worker gives each whole
/// column of `stem_protocol::PEAK_COLUMN_FRAMES` frames.  It gives the open
/// column only with the reply that ends the song, where `frames` is `len`.
/// So the columns fit when they are the whole columns of `frames`.  When
/// `frames` is `len`, they also fit with one more column for the frames
/// after the last whole column.  The cause names each count that fits.
fn misfit(columns: usize, frames: usize, len: usize) -> Option<String> {
    let whole = frames / stem_protocol::PEAK_COLUMN_FRAMES;
    let with_open = frames.div_ceil(stem_protocol::PEAK_COLUMN_FRAMES);
    let fits = columns == whole || (frames == len && columns == with_open);
    (!fits).then(|| {
        let counts = if frames == len && with_open != whole {
            format!("{whole} or {with_open}")
        } else {
            whole.to_string()
        };
        format!("the peaks have {columns} columns at {frames} of {len} frames, where {counts} fit")
    })
}

/// The overviews of the 6 stems of one job, in the order of
/// `stem_protocol::STEMS`.  They hold about 200 kB (MEM-4).
///
/// Peaks never end a separation.  After a reply with peaks that the lanes
/// cannot use, the overviews are suspended until their job ends: they have
/// no column and take none, so each lane draws no waveform.  The three
/// causes are a reply with no `peaks` field, a `peaks` field that the
/// decoder cannot read, and columns that do not fit the frames of their
/// reply.  A new job starts with new overviews.
#[derive(Default)]
pub struct StemOverviews {
    lanes: [LaneOverview; stem_protocol::STEMS.len()],
    /// The columns of the wire that each list of the job gave so far.
    /// Each list of one reply has the same length, so one count serves
    /// each stem.  A lane can hold fewer columns: it joins them.
    columns: usize,
    /// The cause, from the reply that suspended the lanes.
    suspended: Option<String>,
}

impl StemOverviews {
    pub fn new() -> StemOverviews {
        StemOverviews::default()
    }

    /// One `stored` or one `segment` of the job, with `frames` frames so
    /// far of a song of `len`: list `k` of `peaks` is of the stem with name
    /// `k` of `stems`.  A name that `STEMS` lacks gives no column.  It
    /// borrows the names and the lists (MEM-1).
    ///
    /// Unusable peaks, and columns that do not fit `frames`, suspend the
    /// lanes: each column leaves, and it gives the cause one time.  A reply
    /// after that changes nothing, so no column goes to a wrong place.
    pub fn take(
        &mut self,
        stems: impl IntoIterator<Item = impl AsRef<str>>,
        frames: usize,
        len: usize,
        peaks: &stem_protocol::Peaks,
    ) -> Took {
        if self.suspended.is_some() {
            return Took::Nothing;
        }
        let lists = match peaks {
            stem_protocol::Peaks::Columns(lists) => lists,
            stem_protocol::Peaks::Unusable(cause) => return self.suspend(cause.clone()),
        };
        let columns = self.columns + lists.first().map_or(0, Vec::len);
        if let Some(cause) = misfit(columns, frames, len) {
            return self.suspend(cause);
        }
        for (name, columns) in stems.into_iter().zip(lists) {
            if let Some(stem) = stem_index(name.as_ref()) {
                self.lanes[stem].put_columns(columns);
            }
        }
        self.columns = columns;
        if lists.is_empty() {
            Took::Nothing
        } else {
            Took::Columns
        }
    }

    fn suspend(&mut self, cause: String) -> Took {
        *self = StemOverviews {
            suspended: Some(cause.clone()),
            ..StemOverviews::new()
        };
        Took::Suspended(cause)
    }

    /// The cause, while the lanes are suspended.
    pub fn suspended(&self) -> Option<&str> {
        self.suspended.as_deref()
    }

    /// The line to log after a reply at `frames` frames that did `took`:
    /// the line of the stem lanes ([`StemOverviews::line`]) after new
    /// columns, and [`suspended_line`] one time for a job.  Else none.
    pub fn line_after(&self, took: &Took, frames: usize) -> Option<String> {
        match took {
            Took::Columns => Some(self.line(frames)),
            Took::Suspended(cause) => Some(suspended_line(cause)),
            Took::Nothing => None,
        }
    }

    /// The wave of the stem with the name `name`, which draws only before
    /// `frames`.  `None` for a name that `STEMS` lacks.
    pub fn wave_of(&self, name: &str, frames: u64) -> Option<LaneWave<'_>> {
        stem_index(name).map(|stem| self.lanes[stem].wave(frames))
    }

    /// Removes each column, for a job that failed.  It ends a suspended
    /// state too: the owner gives no more reply to cleared overviews.
    pub fn clear(&mut self) {
        *self = StemOverviews::new();
    }

    /// The log line of the stem lanes after a `stored` or a `segment` at
    /// `frames` frames: the stored frames, the frames of a column, and for
    /// each stem its name, its columns and its loudest magnitude.  The
    /// magnitude is 0 for a lane with no column.  The frames of a column
    /// are those of the first stem: each reply of a job gives each stem
    /// the same count of columns.  The line has no prefix.  The link of a
    /// capture logs it after "listen: ", and `e2e capture-separate` reads
    /// it.  The separator logs the line of a preview after "separator: ".
    /// A core with no capture logs it after "separator: " too.
    /// `e2e separate` reads the line of the sink of its job.  That sink is
    /// a core on the storage path.
    pub fn line(&self, frames: usize) -> String {
        let lanes: Vec<String> = stem_protocol::STEMS
            .iter()
            .zip(&self.lanes)
            .map(|(name, lane)| {
                let columns = lane.wave(u64::MAX).columns.len();
                format!("{name} {columns} (peak {:.3})", lane.loudest())
            })
            .collect();
        let column_frames = self.lanes[0].wave(u64::MAX).column_frames;
        format!(
            "the stem lanes at {frames} stored frames have columns of {column_frames} frames: {}",
            lanes.join(", ")
        )
    }
}

/// The waveforms of the stems of one separation of the open song, while
/// it runs.  It holds no audio: 6 overviews, about 200 kB (MEM-4).
pub struct StemPreview {
    stems: StemOverviews,
    /// The frames of the stems that came: at most `frames`.
    stored: u64,
    /// The frames of the song.
    frames: u64,
}

impl StemPreview {
    /// For a song of `frames` frames.
    pub fn new(frames: u64) -> StemPreview {
        StemPreview {
            stems: StemOverviews::new(),
            stored: 0,
            frames,
        }
    }

    /// A `segment` of the memory path that ends at `frames`, of a song of
    /// `len`: `frames` frames came.  A preview takes no `stored` reply: on
    /// the storage path, the core of the job takes it.
    /// `peaks` holds the new peak columns of each stem of `stems`, or is
    /// unusable.  The stored frames never go down, and never pass the
    /// song's frames.  They rise also when the peaks suspend the lanes, so
    /// the fill goes on.
    ///
    /// It gives the line to log, with no prefix
    /// ([`StemOverviews::line_after`]).  A second `segment` from frame 0
    /// inside one job has columns that do not fit, so it suspends the
    /// lanes ([`StemOverviews::take`]).
    pub fn stored(
        &mut self,
        frames: usize,
        len: usize,
        stems: impl IntoIterator<Item = impl AsRef<str>>,
        peaks: &stem_protocol::Peaks,
    ) -> Option<String> {
        let took = self.stems.take(stems, frames, len, peaks);
        self.stored = self.stored.max(frames as u64).min(self.frames);
        self.stems.line_after(&took, self.stored as usize)
    }

    /// The cause, while the lanes of the preview are suspended.
    pub fn suspended(&self) -> Option<&str> {
        self.stems.suspended()
    }

    /// The picker: the wave of the lane with the name `name`, to the
    /// stored frames.  `None` for a name that is not a stem.
    pub fn wave_of(&self, name: &str) -> Option<LaneWave<'_>> {
        self.stems.wave_of(name, self.stored)
    }

    /// The fill to the stored frames, and the band from there to the
    /// song's end.  No band when all frames are stored.
    pub fn span(&self) -> LaneSpan {
        lane_span(false, self.frames, self.stored)
    }

    /// The song's frames: the view of each preview lane.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The log line, as [`StemOverviews::line`] gives it, for the stored
    /// frames.
    pub fn line(&self) -> String {
        self.stems.line(self.stored as usize)
    }
}

/// The stem graphs of one separation of the open song: what the preview
/// lanes draw while the job runs, and until its stems show.
#[derive(Clone)]
pub enum StemGraphs {
    /// The preview of a job of the memory path.
    Preview(Rc<std::cell::RefCell<StemPreview>>),
    /// The core of a job of the storage path, with the frames of the song.
    /// The core is also the sink of the job.
    #[cfg(target_arch = "wasm32")]
    Core {
        core: Rc<growing::StemGrowth>,
        frames: u64,
    },
}

impl StemGraphs {
    /// The song's frames: the view of each preview lane.
    pub fn frames(&self) -> u64 {
        match self {
            StemGraphs::Preview(preview) => preview.borrow().frames(),
            #[cfg(target_arch = "wasm32")]
            StemGraphs::Core { frames, .. } => *frames,
        }
    }

    /// The fill to the stored frames, and the band from there to the
    /// song's end.  No band when all frames are stored.  For a core, the
    /// stored frames are the ready count, not the playable edge: a preview
    /// lane plays nothing.  A preview never lowers its stored frames, and
    /// clamps them to the song's frames.  A core takes the ready count as
    /// it is, and `lane_span` clamps the fill to the song's frames.
    pub fn span(&self) -> LaneSpan {
        match self {
            StemGraphs::Preview(preview) => preview.borrow().span(),
            #[cfg(target_arch = "wasm32")]
            StemGraphs::Core { core, frames } => lane_span(false, *frames, core.params.ready()),
        }
    }

    /// Gives `f` the wave of the stem with the name `name`, to the stored
    /// frames.  `f` gets `None` for a name that is not a stem.
    pub fn wave_of<R>(&self, name: &str, f: impl FnOnce(Option<&LaneWave>) -> R) -> R {
        match self {
            StemGraphs::Preview(preview) => f(preview.borrow().wave_of(name).as_ref()),
            #[cfg(target_arch = "wasm32")]
            StemGraphs::Core { core, .. } => core.stem_wave(name, core.params.ready(), f),
        }
    }
}

/// The index in `stem_protocol::STEMS` of the stem with the name `name`.
fn stem_index(name: &str) -> Option<usize> {
    stem_protocol::STEMS.iter().position(|stem| *stem == name)
}

/// Paints one lane of a growing song: a fill, the waveform of `wave` over
/// it, and the band.  The band and its label stay on top.  With no `wave`,
/// the lane has no waveform.
#[cfg_attr(mutants, mutants::skip)]
pub fn paint_growing_lane(
    painter: &egui::Painter,
    rect: egui::Rect,
    view: u64,
    span: &LaneSpan,
    wave: Option<&LaneWave>,
    color: egui::Color32,
) {
    let x_of = |f: u64| rect.left() + (f as f64 / view as f64) as f32 * rect.width();
    let filled = egui::Rect::from_x_y_ranges(rect.left()..=x_of(span.filled), rect.y_range());
    painter.rect_filled(filled, 2.0, color.gamma_multiply(0.55));
    if let Some(wave) = wave {
        let mid = rect.center().y;
        let half = rect.height() * 0.45 * wave.scale;
        let stroke = egui::Stroke::new(1.0, color);
        for (x, low, high) in wave_pixels(wave, view, rect.width().max(1.0) as usize) {
            let xf = rect.left() + x as f32 + 0.5;
            painter.line_segment(
                [
                    egui::pos2(xf, mid - high * half),
                    egui::pos2(xf, mid - low * half - 0.5),
                ],
                stroke,
            );
        }
    }
    let Some(band) = &span.band else {
        return;
    };
    let band = egui::Rect::from_x_y_ranges(x_of(band.start)..=x_of(band.end), rect.y_range());
    let clipped = painter.with_clip_rect(band.intersect(painter.clip_rect()));
    let stroke = egui::Stroke::new(1.0, color.gamma_multiply(0.6));
    let mut x = band.left() - rect.height();
    while x < band.right() {
        clipped.line_segment(
            [
                egui::pos2(x, rect.bottom()),
                egui::pos2(x + rect.height(), rect.top()),
            ],
            stroke,
        );
        x += 8.0;
    }
    clipped.text(
        band.left_center() + egui::vec2(4.0, 0.0),
        egui::Align2::LEFT_CENTER,
        SEPARATING_LABEL,
        egui::FontId::proportional(11.0),
        color,
    );
}

/// What the status row says of the growing song of a capture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CaptureRow {
    /// The live edge: the frames that the capture accepted.
    pub live: u64,
    /// The frames of the music since the first sound ([`music_frames`]),
    /// and after the stop, the frames at the stop.  The lag counts from it,
    /// as the start does.
    pub music: u64,
    /// The playable edge.
    pub edge: u64,
    /// The player's head.
    pub head: u64,
    /// The automatic start waits: no start and no press yet.
    pub armed: bool,
    pub playing: bool,
    /// The stems failed.
    pub failed: bool,
    /// The song still grows (`SharedParams::growing`).
    pub growing: bool,
    /// The demixer's step, in frames.
    pub step: u64,
    /// The whole seconds until the stems start, from the time of chunk 0
    /// (M4, [`starts_in_secs`]).  `None` before it is known: the line then
    /// takes [`first_part_secs`].
    pub first_part: Option<u64>,
    /// The stems do not play while the song grows ([`live_stems`]).
    pub no_live: bool,
}

impl CaptureRow {
    /// The line of the status row, after the first sound.
    pub fn line(&self) -> String {
        let clock = |frames: u64| crate::clock(frames as usize);
        let captured = format!("Captured {}.", clock(self.live));
        if self.failed {
            return format!("{captured}  {STEMS_FAILED_TEXT}");
        }
        if self.no_live {
            return format!("{captured}  {NO_SINK_TEXT}");
        }
        if self.armed {
            return format!(
                "{captured}  Separating the first part.  The stems start in about {} s.",
                self.starts_in()
            );
        }
        let ready = ready_text(self.edge);
        if self.playing {
            let behind = lag_secs(self.music, self.head).round() as u64;
            format!(
                "{captured}  {ready}  Playing {}, {behind} s behind the music.",
                clock(self.head)
            )
        } else {
            format!("{captured}  {ready}  Paused at {}.", clock(self.head))
        }
    }

    /// The whole seconds until the stems start, at least 1.
    pub fn starts_in(&self) -> u64 {
        self.first_part
            .unwrap_or_else(|| first_part_secs(self.step, self.live))
    }

    /// "Go live" is on while the song grows and its stems play live.
    pub fn go_live_on(&self) -> bool {
        self.growing && self.playing && !self.failed && !self.no_live
    }
}

/// How far the stems of a growing song are ready: the time of the
/// playable edge `edge`.  The row of a capture and the row of a file say it.
fn ready_text(edge: u64) -> String {
    format!("Stems ready to {}.", crate::clock(edge as usize))
}

/// The sentence of the status row of a file while its player waits at the
/// playable edge.
pub const WAITING_FOR_STEMS_TEXT: &str = "Waiting for the next stems.";

/// What the status row says of the growing song of a file.  The row shows
/// while the live song shows, so the lanes do not move at each hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileRow {
    /// The playable edge.
    pub edge: u64,
    /// The player waits at the playable edge ([`waits_at_edge`]).
    pub waits: bool,
}

impl FileRow {
    /// The line of the status row.
    pub fn line(&self) -> String {
        let ready = ready_text(self.edge);
        if self.waits {
            format!("{ready}  {WAITING_FOR_STEMS_TEXT}")
        } else {
            ready
        }
    }
}

/// The row of a growing song: one value for each kind of growing song.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveRow {
    /// The row of the song of a capture.
    Capture(CaptureRow),
    /// The row of the song of a file, while its separation runs.
    File(FileRow),
}

impl LiveRow {
    /// The line of the status row.
    pub fn line(&self) -> String {
        match self {
            LiveRow::Capture(row) => row.line(),
            LiveRow::File(row) => row.line(),
        }
    }

    /// Whether "Go live" is on.  Only a capture has a live edge to go to.
    pub fn go_live_on(&self) -> bool {
        match self {
            LiveRow::Capture(row) => row.go_live_on(),
            LiveRow::File(_) => false,
        }
    }
}

/// The seconds under the playable edge within which a player that plays
/// waits there: the bound of a hold of a growing song of a file.
///
/// The player holds while one read of its next callback can pass the edge
/// (`Player::at_edge`).  One read of the web output is at most 10,554
/// frames at the highest tempo.  That is 2 x 3,072 x 1.5 frames, 2 hops of
/// 256, the crossfade of 256, and the 570 frames of latency of the
/// stretcher.  The playhead is the read position less the latency at the
/// tempo, at most 855 frames.  So the playhead of a player that holds is
/// less than 11,409 frames under the edge.  [`START_BOUND_SECS`] is 11,025
/// frames at 44,100 Hz, which is too few.  0.3 s is 13,230 frames at
/// 44,100 Hz and 14,400 at 48,000 Hz.  The silent output of a page with no
/// audio device can read more in one call, in a frame of more than 70 ms.
pub const HOLD_BOUND_SECS: f64 = 0.3;

/// Whether the player of a growing song waits at its playable edge `edge`:
/// the song grows, the player plays, and the playhead `head` is within
/// [`HOLD_BOUND_SECS`] of the edge, at `rate` Hz.  It reads the hold from
/// the playhead, and keeps no state.  It can be true for at most that time
/// before the hold starts.
///
/// A player that loops under the edge does not wait.  `looping` is the
/// loop region of the controls, and `crossfade` the crossfade of the
/// player.  The function needs no rule of a loop in force.
/// `SharedParams::set_loop` stores only a loop with its start before its
/// end.  A loop that ends past the song's frames cannot end at or under
/// the edge less one crossfade.  Along a loop, each read of the player
/// ends at or before the end of the loop and its crossfade
/// (`Player::reach`).  So no read passes the edge when
/// that point is at or under the edge, and the playhead is before the end
/// of the loop.  A playhead at or past the end of the loop first reads a
/// crossfade from its place, which can pass the edge.  The rule with no
/// loop then applies.
pub fn waits_at_edge(
    growing: bool,
    playing: bool,
    head: u64,
    edge: u64,
    rate: u32,
    looping: Option<(u64, u64)>,
    crossfade: u64,
) -> bool {
    let bound = (HOLD_BOUND_SECS * f64::from(rate)).round() as u64;
    let loops_under = looping.is_some_and(|(_, end)| end + crossfade <= edge && head < end);
    growing && playing && !loops_under && edge.saturating_sub(head) <= bound
}

/// The seconds until the first stems, after `live` frames of capture:
/// `2 * step + 2 * CHUNK_SECS + block - captured`, rounded, and at least 1.
/// The block is the wait of the page's post of a block ([`BLOCK_FRAMES`]).
pub fn first_part_secs(step: u64, live: u64) -> u64 {
    let rate = f64::from(CAPTURE_RATE);
    let block = BLOCK_FRAMES as f64 / rate;
    let left = 2.0 * step as f64 / rate + 2.0 * CHUNK_SECS + block - live as f64 / rate;
    left.round().max(1.0) as u64
}

/// The seconds that the player stays behind the playable edge while it
/// plays: the bound of a hold (M3).  The start delay keeps it.
pub const START_BOUND_SECS: f64 = 0.25;

/// The most that one chunk takes, as a multiple of chunk 0, that the start
/// delay covers (M4).
pub const SLOWER_CHUNK: f64 = 1.25;

/// The time of chunk 0, in seconds, from the times in ms of the `progress`
/// of `done` 0 (`t0`) and of `done` 1 (`t1`).  `None` when one is missing,
/// or `t1` is not after `t0`: the estimate and the start then keep M3's
/// rules.
pub fn chunk_secs(t0: Option<f64>, t1: Option<f64>) -> Option<f64> {
    match (t0, t1) {
        (Some(t0), Some(t1)) if t1 > t0 => Some((t1 - t0) / 1_000.0),
        _ => None,
    }
}

/// The start delay after the first `stored`, in seconds, for chunks of
/// `c` s, a step of `step` s, a playable edge of `edge` s at the first
/// `stored`, and the bound `bound` s.  The next `stored` comes by
/// `max(1.25 c, step - 0.75 c)` after the first, so the head starts late
/// enough to stay `bound` behind `edge` until then:
/// `max(0, max(1.25 c, step - 0.75 c) - edge + bound)`.
pub fn start_delay_secs(c: f64, step: f64, edge: f64, bound: f64) -> f64 {
    let next = (SLOWER_CHUNK * c).max(step - (2.0 - SLOWER_CHUNK) * c);
    (next - edge + bound).max(0.0)
}

/// The start delay of a song whose chunk 0 took `chunk` s, or 0 with no
/// time of chunk 0 (M3's start).  The step and the edge are in frames.
pub fn start_delay(chunk: Option<f64>, step: u64, edge: u64) -> f64 {
    let rate = f64::from(CAPTURE_RATE);
    chunk.map_or(0.0, |c| {
        start_delay_secs(c, step as f64 / rate, edge as f64 / rate, START_BOUND_SECS)
    })
}

/// The playable edge at the first `stored`, in frames: one step of stems,
/// rounded down to a whole block, as `engine::source::playable_edge`
/// rounds it while the song grows.
pub fn first_edge(step: u64) -> u64 {
    engine::source::playable_edge(u64::MAX, step, true)
}

/// The seconds until the stems start, `since_t1` s after the `progress` of
/// `done` 1: chunk 1 runs at once and takes `c` s, as chunk 0 did, then
/// the start waits `delay` s.
pub fn first_part_estimate(c: f64, since_t1: f64, delay: f64) -> f64 {
    c - since_t1 + delay
}

/// The whole seconds of `left` s for the status row, at least 1.
pub fn starts_in_secs(left: f64) -> u64 {
    left.round().max(1.0) as u64
}

/// The log line of the start delay at the first `stored`, with chunk 0's
/// time `chunk` in seconds, if known.  `e2e capture-play` can read it.
pub fn start_delay_line(chunk: Option<f64>, delay: f64) -> String {
    match chunk {
        Some(c) => format!(
            "listen: chunk 0 took {c:.2} s, so the stems start {delay:.2} s after the first stored"
        ),
        None => "listen: no time of chunk 0, so the stems start at the first stored".into(),
    }
}

/// The frames of the music `since_ms` ms after the first sound, at
/// [`CAPTURE_RATE`].  The start counts from the same first sound.
pub fn music_frames(since_ms: f64) -> u64 {
    (since_ms.max(0.0) * f64::from(CAPTURE_RATE) / 1000.0).round() as u64
}

/// The lag of frame `at` behind the music, in seconds: the `music` frames
/// since the first sound ([`music_frames`]), less `at`.
pub fn lag_secs(music: u64, at: u64) -> f64 {
    music.saturating_sub(at) as f64 / f64::from(CAPTURE_RATE)
}

/// The first line of the status row: the wait for sound of a capture,
/// else the line of a growing song, else the time captured.
pub fn status_line(listening: Option<&Listening>, growing: Option<&LiveRow>) -> String {
    match (listening, growing) {
        (Some(listening), _) if listening.waiting => listening.line(),
        (_, Some(growing)) => growing.line(),
        (Some(listening), None) => listening.line(),
        (None, None) => String::new(),
    }
}

/// The time of the first sound, in ms: the arrival of its block at
/// `arrival_ms`, less the `kept` frames that the block holds from the first
/// sound on, at [`CAPTURE_RATE`].
pub fn first_sound_ms(arrival_ms: f64, kept: usize) -> f64 {
    arrival_ms - kept as f64 * 1000.0 / f64::from(CAPTURE_RATE)
}

/// One stored lane of a growing song, of `frames` frames in `format` after
/// `data_offset` bytes.  Its overview is empty: the growing state holds the
/// waveform while the song grows.  Its path is empty: the reader takes each
/// path from the `Growth` of the core.
pub fn growing_lane(
    name: &str,
    format: LaneFormat,
    data_offset: usize,
    frames: usize,
    store: &Rc<dyn LaneStore>,
) -> ShownLane {
    ShownLane {
        name: name.to_string(),
        audio: LaneAudio::Stored {
            file: LaneFile {
                path: String::new(),
                format,
                data_offset: data_offset as u64,
                data_frames: frames as u64,
            },
            overview: Rc::new(Overview {
                columns: Vec::new(),
                scale: 1.0,
            }),
            store: Rc::clone(store),
        },
    }
}

/// The stem lanes of a growing song of `frames` frames: the 6 stems in the
/// order of `stem_protocol::STEMS`.  Each plays the 16-bit frames of its
/// `.part` file, after the header that the worker writes.
pub fn growing_stem_lanes(frames: usize, store: &Rc<dyn LaneStore>) -> Vec<ShownLane> {
    stem_protocol::STEMS
        .iter()
        .map(|stem| {
            growing_lane(
                stem,
                LaneFormat::Pcm16,
                stem_protocol::STEM_HEAD_BYTES,
                frames,
                store,
            )
        })
        .collect()
}

/// The lane count of the song that [`separating_shown`] makes of `source`
/// and `mix`: the 6 stems, and the "original" if the song has one.  It
/// makes no song, no mix and no overview.
pub fn separating_lane_count(source: &Shown, mix: Option<LaneFile>) -> usize {
    let original = !matches!(crate::original_of(source, mix), crate::OriginalOf::Nothing);
    stem_protocol::STEMS.len() + usize::from(original)
}

/// The mix file of the session in `folder`, if it is the "original" of the
/// song of [`separating_shown`] of `source`.  That is so when `source` has
/// no lane that holds the original, and its lanes are not all in memory.
/// The caller knows that the session has a usable mix of the frames of
/// `source`.  Else `None`: the song needs no mix file.
pub fn separating_mix_file(source: &Shown, folder: &str) -> Option<LaneFile> {
    let file = crate::store_meta::mix_lane_file(folder, source.frames);
    let choice = crate::original_of(source, Some(file.clone()));
    matches!(choice, crate::OriginalOf::MixFile { .. }).then_some(file)
}

/// The shown song of a separation of the file song `source`, while its
/// stems grow: the stem lanes of a growing song with the frames of
/// `source`, then the "original" lane, as [`crate::with_original_files`]
/// gives it from `source` and `mix`, with its note.  So the lane names are
/// those of the song that shows after the separation.
///
/// For a source of several lanes in memory, the "original" is a new mix of
/// the song's length in memory (MEM-1).  Reason: it is the "original" of
/// `with_original_files`, which makes a new mix at each call.
/// The live song keeps that one mix.  At `done`, the separated song takes
/// the "original" lane of the live song, so `show_separated` makes no
/// second mix.  A restore drops the live song with its mix (M4 of
/// `docs/plans/completed/play-while-stemming-files.md`).
///
/// The mix of the song is the mix of `source`, so the song has the mix
/// overview of `source`.  When `source` has none and the "original" lane is
/// in memory, the mix overview is the columns of that lane's samples.  It
/// reads the samples, and copies none (MEM-1).  The mix lane of `source`
/// draws the same columns while no sample passes the range of -1 to 1.
/// Reason: the mix of `source` goes through `dsp::mix`, which clamps.  With
/// neither, the song has no mix overview.
pub fn separating_shown(
    source: &Shown,
    mix: Option<LaneFile>,
    store: &Rc<dyn LaneStore>,
) -> (Shown, Option<String>) {
    let stems = growing_stem_lanes(source.frames, store);
    let (song, note) = crate::with_original_files(source, stems, mix);
    let mix_overview = source.mix_overview.clone().or_else(|| {
        let original = song.lanes.iter().find(|lane| lane.name == "original")?;
        let (left, right) = original.audio.samples()?;
        let (columns, scale) = engine::overview::lane_columns(left, right);
        Some(Rc::new(Overview { columns, scale }))
    });
    let song = Shown {
        mix_overview,
        ..song
    };
    (song, note)
}

/// The path of each lane file that the reader of the growing song of a
/// file reads.  `folder` is the folder of the song's session.  `song` is
/// the song of [`separating_shown`].  The paths are those of
/// [`crate::store_meta::growing_lane_paths`]: the `.part` path of each
/// stem, then the path of each lane after the stem lanes that has a file.
/// That lane is the stored "original", if the song has one.
pub fn separating_lane_paths(folder: &str, song: &Shown) -> Vec<String> {
    let others = song
        .lanes
        .iter()
        .skip(stem_protocol::STEMS.len())
        .filter_map(|lane| lane.audio.file())
        .map(|file| file.path.clone());
    crate::store_meta::growing_lane_paths(folder, others)
}

/// The reader's lane paths of a growing song after the move of its stems.
/// They follow the reader's lane order: each stem of `stem_protocol::STEMS`,
/// then `others`.  A stem takes the path at its name's index in `names`,
/// else its path from `unmoved`.  `others` holds the path of each stored
/// lane that is not a stem, in the order of the lanes, as for
/// [`crate::store_meta::growing_lane_paths`].
pub fn kept_lane_paths(
    names: &[String],
    paths: &[String],
    unmoved: impl Fn(&str) -> String,
    others: impl IntoIterator<Item = String>,
) -> Vec<String> {
    stem_protocol::STEMS
        .iter()
        .map(|stem| {
            names
                .iter()
                .position(|name| name == stem)
                .and_then(|i| paths.get(i).cloned())
                .unwrap_or_else(|| unmoved(stem))
        })
        .chain(others)
        .collect()
}

/// The log line of a `stored` of a growing song's job, with its time after
/// the first sound.  `e2e capture-play` reads it to measure the guard of
/// "Go live".
pub fn stored_line(frames: usize, after_first_sound_ms: Option<f64>) -> String {
    match after_first_sound_ms {
        Some(ms) => format!(
            "listen: stored {frames} frames {:.2} s after the first sound",
            ms / 1000.0
        ),
        None => format!("listen: stored {frames} frames before the first sound"),
    }
}

/// The log line of the wave of the original lane of a growing song at the
/// stop: its columns, the frames of a column, and the frames that the lane
/// draws to.  `e2e capture-separate` reads it.
pub fn original_wave_line(columns: usize, column_frames: u64, frames: u64) -> String {
    format!(
        "listen: the original lane has {columns} columns of {column_frames} frames, {frames} frames"
    )
}

/// The start of the log line of one lane of one block that the reader of
/// a growing song filled, with `?checkreads=1`: the block, the lane, the
/// byte range read, the playable edge, whether the song grows, and the
/// count of failed first reads.  The page adds the SHA-256 of the bytes,
/// in hex.  `e2e capture-play` and `e2e separate-play` read it.
pub fn check_read_line(
    block: u64,
    lane: &str,
    bytes: Range<u64>,
    edge: u64,
    growing: bool,
    first_failed: u64,
) -> String {
    format!(
        "checkreads: block {block} lane {lane} bytes {}..{} edge {edge} growing {growing} first-failed {first_failed} sha256 ",
        bytes.start, bytes.end
    )
}

/// A press in the status row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Stop,
    GoLive,
}

/// The status row of a capture that runs and of a growing song.  It has
/// "Stop listening" while the capture runs, and "Go live" while the stems
/// of a capture's growing song play.  Then it has the line of the growing
/// song, and the capture's warnings.  After the stop, the growing song of
/// a capture keeps its row with no "Stop listening" until its end.  The
/// growing song of a file has its row while it shows.
#[cfg_attr(mutants, mutants::skip)]
pub fn status(
    ui: &mut egui::Ui,
    listening: Option<&Listening>,
    growing: Option<&LiveRow>,
) -> Option<Press> {
    let mut press = None;
    // The buttons come first, so they stay in place while the line changes.
    ui.horizontal_wrapped(|ui| {
        if listening.is_some() && ui.button(STOP_BUTTON).clicked() {
            press = Some(Press::Stop);
        }
        if growing.is_some_and(LiveRow::go_live_on) && ui.button(GO_LIVE_BUTTON).clicked() {
            press = Some(Press::GoLive);
        }
        ui.label(status_line(listening, growing));
    });
    for warning in listening.map(Listening::warnings).unwrap_or_default() {
        ui.colored_label(ui.visuals().warn_fg_color, warning);
    }
    press
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page reads a stem after the header that the worker writes: the
    /// 16-bit WAV header of `engine::wav` (review round 2 of M3, finding
    /// 2-3).
    #[test]
    fn a_stem_file_starts_after_the_header_of_engine_wav() {
        assert_eq!(engine::wav::HEADER_BYTES, stem_protocol::STEM_HEAD_BYTES);
    }

    /// The reader takes each kept stem by its name, in its own lane order
    /// (review round 2 of M3, finding 2-3).
    #[test]
    fn the_reader_takes_each_kept_stem_by_its_name() {
        let names: Vec<String> = stem_protocol::STEMS
            .iter()
            .rev()
            .map(|name| name.to_string())
            .collect();
        let paths: Vec<String> = names.iter().map(|n| format!("s/stems/{n}.wav")).collect();
        let part = |name: &str| format!("s/stems/{name}.wav.part");
        let want: Vec<String> = stem_protocol::STEMS
            .iter()
            .map(|n| format!("s/stems/{n}.wav"))
            .chain(["s/src/0.wav".to_string()])
            .collect();
        let capture = || ["s/src/0.wav".to_string()];
        assert_eq!(kept_lane_paths(&names, &paths, part, capture()), want);
        // "piano", first in `names`, is left out: it keeps its `.part` path.
        let kept = kept_lane_paths(&names[1..], &paths[1..], part, capture());
        assert_eq!(kept[5], "s/stems/piano.wav.part");
        assert_eq!(kept[..5], want[..5]);
        // With no stored lane after the stems, the reader has only stems.
        assert_eq!(kept_lane_paths(&names, &paths, part, []), want[..6]);
    }

    /// The names of the lanes of a growing song with an "original".
    const LIVE_LANES: [&str; 7] = [
        "bass", "drums", "other", "vocals", "guitar", "piano", "original",
    ];

    /// A kept song of 1,000 frames: the 6 stems as stored lanes, then each
    /// lane of `others` in memory.
    fn kept_song(others: &[&str]) -> Shown {
        let store: Rc<dyn LaneStore> = crate::lane_store::MemoryStore::new();
        let in_memory = |name: &&str| ShownLane {
            name: name.to_string(),
            audio: LaneAudio::Memory {
                left: vec![0.0; 1_000].into(),
                right: vec![0.0; 1_000].into(),
            },
        };
        Shown {
            sample_rate: 44_100,
            frames: 1_000,
            lanes: growing_stem_lanes(1_000, &store)
                .into_iter()
                .chain(others.iter().map(in_memory))
                .collect(),
            mix_overview: None,
        }
    }

    /// M5 of `plans/completed/play-while-stemming-files.md` (D2): the same
    /// player stays for equal lane names with each stem stored.  An
    /// "original" in memory does not change that.
    #[test]
    fn the_same_player_stays_for_equal_names_with_each_stem_stored() {
        let kept = kept_song(&["original"]);
        assert_eq!(kept.names(), LIVE_LANES, "the control");
        assert_eq!(
            GrowingEnd::of(false, &LIVE_LANES, &kept),
            GrowingEnd::SamePlayer
        );
        let no_original = kept_song(&[]);
        assert_eq!(
            GrowingEnd::of(false, &LIVE_LANES[..6], &no_original),
            GrowingEnd::SamePlayer,
            "a song with no original"
        );
    }

    /// D2: a kept song with other lane names opens with a new player.
    #[test]
    fn other_lane_names_give_a_new_player() {
        let kept = kept_song(&["original"]);
        assert_eq!(
            GrowingEnd::of(false, &LIVE_LANES[..6], &kept),
            GrowingEnd::NewPlayer,
            "the kept song has one lane more"
        );
        assert_eq!(
            GrowingEnd::of(false, &LIVE_LANES, &kept_song(&["acme"])),
            GrowingEnd::NewPlayer,
            "another name"
        );
        let mut swapped = kept_song(&["original"]);
        swapped.lanes.swap(0, 1);
        assert_eq!(
            GrowingEnd::of(false, &LIVE_LANES, &swapped),
            GrowingEnd::NewPlayer,
            "another order"
        );
        assert_eq!(
            GrowingEnd::of(false, &[], &kept),
            GrowingEnd::NewPlayer,
            "no shown lane"
        );
    }

    /// D2: a stem lane in memory is a stem that did not move.  The kept
    /// song then opens with a new player.
    #[test]
    fn a_stem_in_memory_gives_a_new_player() {
        for stem in 0..6 {
            let mut kept = kept_song(&["original"]);
            kept.lanes[stem].audio = LaneAudio::Memory {
                left: vec![0.0; 1_000].into(),
                right: vec![0.0; 1_000].into(),
            };
            assert_eq!(kept.names(), LIVE_LANES, "the control");
            assert_eq!(
                GrowingEnd::of(false, &LIVE_LANES, &kept),
                GrowingEnd::NewPlayer,
                "{} in memory",
                LIVE_LANES[stem]
            );
        }
    }

    /// D2: a core that failed gives a new player.
    #[test]
    fn a_failed_core_gives_a_new_player() {
        let kept = kept_song(&["original"]);
        assert_eq!(
            GrowingEnd::of(true, &LIVE_LANES, &kept),
            GrowingEnd::NewPlayer
        );
    }

    /// M2 of `plans/completed/play-while-stemming-files.md`: one builder makes
    /// the stem lanes of each growing song.
    #[test]
    fn the_stem_lanes_of_a_growing_song_play_the_part_files_of_its_frames() {
        let store: Rc<dyn LaneStore> = crate::lane_store::MemoryStore::new();
        let lanes = growing_stem_lanes(1_234, &store);
        let names: Vec<&str> = lanes.iter().map(|lane| lane.name.as_str()).collect();
        assert_eq!(names, stem_protocol::STEMS);
        assert_eq!(lanes.len(), 6);
        for lane in &lanes {
            let LaneAudio::Stored {
                file,
                overview,
                store: own,
            } = &lane.audio
            else {
                panic!("{} is a stored lane", lane.name);
            };
            assert_eq!(
                *file,
                LaneFile {
                    path: String::new(),
                    format: LaneFormat::Pcm16,
                    data_offset: 44,
                    data_frames: 1_234,
                },
                "{}",
                lane.name
            );
            assert!(overview.columns.is_empty(), "{}", lane.name);
            assert_eq!(overview.scale, 1.0, "{}", lane.name);
            assert!(Rc::ptr_eq(own, &store), "{}", lane.name);
        }
    }

    /// M2 of `plans/completed/play-while-stemming-files.md`: only the stem
    /// lanes of a file's song grow.  Each lane of a capture's song grows.
    #[test]
    fn the_stem_lanes_of_a_file_and_each_lane_of_a_capture_have_a_span() {
        let (end, edge) = (1_000, 400);
        let stem = Some(LaneSpan {
            filled: 400,
            band: Some(400..1_000),
        });
        for name in stem_protocol::STEMS {
            assert_eq!(growing_lane_span(Grows::File, name, end, edge), stem);
            assert_eq!(growing_lane_span(Grows::Capture, name, end, edge), stem);
            assert_eq!(growing_lane_span(Grows::No, name, end, edge), None);
        }
        for name in ["mix", "original", "classic drums", "acme"] {
            assert_eq!(growing_lane_span(Grows::File, name, end, edge), None);
            assert_eq!(growing_lane_span(Grows::No, name, end, edge), None);
        }
        assert_eq!(
            growing_lane_span(Grows::Capture, "mix", end, edge),
            stem,
            "the mix lane of a capture fills to the playable edge"
        );
        assert_eq!(
            growing_lane_span(Grows::Capture, "original", end, edge),
            Some(LaneSpan {
                filled: 1_000,
                band: None,
            }),
            "the original lane of a capture fills to the live edge"
        );
        assert_eq!(
            growing_lane_span(Grows::File, "bass", end, end),
            Some(LaneSpan {
                filled: 1_000,
                band: None,
            }),
            "no band when each frame is playable"
        );
    }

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

    /// M4: the trim counts the exact zeros at the end of the kept frames,
    /// across blocks.  Sound clears the count.
    #[test]
    fn the_trailing_zeros_follow_the_last_sound() {
        let mut c = Capture::new(1_000, 100);
        c.push(&zeros(5));
        assert_eq!(c.trailing_zeros(), 0, "zeros before the first sound");
        c.push(&block(4, |i| if i < 3 { (0.5, 0.5) } else { (0.0, 0.0) }));
        assert_eq!(c.trailing_zeros(), 1);
        c.push(&zeros(6));
        assert_eq!(c.trailing_zeros(), 7, "zeros after sound, across blocks");
        assert_eq!(trimmed_frames(&c, c.frames()), 3, "the frames of sound");
        c.push(&block(3, |i| if i == 1 { (0.0, 0.2) } else { (0.0, 0.0) }));
        assert_eq!(c.trailing_zeros(), 1, "sound after zeros");
        assert_eq!(c.frames(), 13);
        assert_eq!(trimmed_frames(&c, 13), 12);
    }

    #[test]
    fn minus_zero_trails_as_zero() {
        let mut c = Capture::new(1_000, 100);
        c.push(&block(2, |_| (0.1, 0.1)));
        c.push(&block(4, |_| (-0.0, -0.0)));
        assert_eq!(c.trailing_zeros(), 4);
        c.push(&block(1, |_| (-0.0, 0.0)));
        assert_eq!(c.trailing_zeros(), 5);
        assert_eq!(trimmed_frames(&c, c.frames()), 2);
    }

    /// The frames after the limit are not kept, so their zeros do not trim
    /// the sound that the capture kept.
    #[test]
    fn zeros_after_the_limit_do_not_trim() {
        let mut c = Capture::new(6, 100);
        c.push(&block(8, |i| if i < 5 { (0.5, 0.5) } else { (0.0, 0.0) }));
        assert!(c.at_limit());
        assert_eq!(c.frames(), 6);
        assert_eq!(c.trailing_zeros(), 1, "one zero frame before the limit");
        c.push(&zeros(10));
        assert_eq!(c.trailing_zeros(), 1, "a block after the limit");
        assert_eq!(trimmed_frames(&c, 6), 5);
        let mut sound = Capture::new(4, 100);
        sound.push(&block(8, |i| if i < 4 { (0.5, 0.5) } else { (0.0, 0.0) }));
        assert_eq!(sound.trailing_zeros(), 0, "the zeros are past the limit");
        assert_eq!(trimmed_frames(&sound, 4), 4);
    }

    /// After a block that the backlog refused, the file holds fewer frames
    /// than the capture kept: the zeros of the refused block are not at
    /// the end of the file, so nothing is trimmed.
    #[test]
    fn a_capture_whose_last_block_was_refused_does_not_trim() {
        let mut c = Capture::new(1_000, 100);
        c.push(&block(4, |_| (0.5, 0.5)));
        let written = c.frames();
        c.push(&zeros(6));
        assert_eq!(c.trailing_zeros(), 6);
        assert_eq!(trimmed_frames(&c, written), written);
        assert_eq!(trimmed_frames(&c, c.frames()), written, "all written");
    }

    /// The bytes of a capture file of `written` frames: the header, then
    /// two 32-bit floats for each frame.
    fn capture_bytes(written: usize) -> u64 {
        (engine::wav::HEADER_BYTES + written * engine::wav::F32_FRAME_BYTES) as u64
    }

    /// The refusal of the page's open for a capture file of `written`
    /// frames whose final header states `stated` frames: from its head,
    /// and from the `decoded` frames of `meta`.
    fn refusals(stated: usize, written: usize) -> [Option<crate::TooLongToOpen>; 2] {
        let header = engine::wav::header_f32(Some(stated), CAPTURE_RATE);
        let bytes = capture_bytes(written);
        let file = "capture.wav".to_string();
        [
            crate::refusal_of_heads(&[(file.clone(), Vec::from(header), bytes)], LIMIT_FRAMES),
            crate::refusal_of_sizes(&[(file, bytes)], stated),
        ]
    }

    /// The fewest stated frames hold the bytes written, and one frame
    /// fewer does not.  A small file can state 0 frames: the room for tags
    /// holds it.
    #[test]
    fn the_fewest_stated_frames_hold_the_bytes_written() {
        let holds = |stated: usize, written: usize| {
            let length = engine::decode::HeadLength::Frames(stated as u64);
            engine::decode::largest_file(length, stated) >= capture_bytes(written)
        };
        assert_eq!(fewest_stated_frames(0), 0);
        assert_eq!(fewest_stated_frames(BLOCK_FRAMES), 0, "the room for tags");
        for written in [61 * BLOCK_FRAMES, 600 * BLOCK_FRAMES, LIMIT_FRAMES] {
            let fewest = fewest_stated_frames(written);
            assert!(fewest > 0 && fewest < written, "{fewest} of {written}");
            assert!(holds(fewest, written), "{fewest} of {written}");
            assert!(!holds(fewest - 1, written), "{fewest} of {written}");
        }
    }

    /// The fix after Step 3 of M4: 1 s of sound, then 60 s of exact
    /// zeros.  The file holds more bytes than the largest file of 1 s, so
    /// the trim states fewer zeros, and the open takes the file.
    #[test]
    fn a_trimmed_capture_with_long_zeros_still_opens() {
        let mut c = Capture::new(LIMIT_FRAMES, SILENCE_FRAMES);
        c.push(&block(BLOCK_FRAMES, |_| (0.5, -0.5)));
        let silence = zeros(BLOCK_FRAMES);
        for _ in 0..60 {
            c.push(&silence);
        }
        let written = c.frames();
        assert_eq!(written, 61 * BLOCK_FRAMES);
        let trimmed = trimmed_frames(&c, written);
        assert_eq!(refusals(trimmed, written), [None, None], "{trimmed} frames");
        assert!(
            trimmed > BLOCK_FRAMES && trimmed < written,
            "{trimmed} frames"
        );
        let fewer = refusals(trimmed - 1, written);
        assert!(
            fewer.iter().all(Option::is_some),
            "the trim keeps no extra zero"
        );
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

    fn device(id: &str, label: &str, group: &str) -> Device {
        Device {
            id: id.into(),
            label: label.into(),
            group: group.into(),
        }
    }

    /// M4: the core name drops the browser's prefixes, " (Virtual)" and
    /// the words "Input" and "Output".
    #[test]
    fn the_core_name_of_a_label() {
        assert_eq!(core_name("BlackHole 2ch (Virtual)"), "blackhole 2ch");
        assert_eq!(
            core_name("Default - BlackHole 2ch (Virtual)"),
            "blackhole 2ch"
        );
        assert_eq!(core_name("Communications - BlackHole 2ch"), "blackhole 2ch");
        assert_eq!(
            core_name("CABLE Output (VB-Audio Virtual Cable)"),
            "cable (vb-audio virtual cable)"
        );
        assert_eq!(
            core_name("CABLE Input (VB-Audio Virtual Cable)"),
            "cable (vb-audio virtual cable)"
        );
        assert_eq!(
            core_name("  MacBook   Pro Speakers "),
            "macbook pro speakers"
        );
        assert_eq!(
            core_name("DEFAULT - BLACKHOLE 2CH (VIRTUAL)"),
            "blackhole 2ch",
            "a label in other case"
        );
        assert_eq!(
            core_name("communications - CABLE Input (vb-audio virtual cable)"),
            "cable (vb-audio virtual cable)"
        );
    }

    #[test]
    fn a_loopback_label_names_blackhole_or_vb_cable() {
        assert!(is_loopback("BlackHole 2ch (Virtual)"));
        assert!(is_loopback("BlackHole 64ch"));
        assert!(is_loopback("CABLE Output (VB-Audio Virtual Cable)"));
        assert!(is_loopback("CABLE-A Input (VB-Audio Cable A)"));
        assert!(!is_loopback("MacBook Pro Microphone"));
        assert!(
            !is_loopback("USB Cable Headset"),
            "a cable that is not VB-Audio's"
        );
        assert!(!is_loopback(""));
    }

    /// M4: the test cases of the parent's M4 section, with the labels of
    /// the drivers' sites.
    #[test]
    fn the_output_check_refuses_only_the_same_loopback_device() {
        let check = |input: &Device, output: &Device| output_check(Some(input), Some(output));
        let blackhole = device("bh", "BlackHole 2ch (Virtual)", "g-bh");
        assert_eq!(
            check(
                &blackhole,
                &device("default", "Default - BlackHole 2ch (Virtual)", "")
            ),
            OutputCheck::Refuse
        );
        let cable = device("co", "CABLE Output (VB-Audio Virtual Cable)", "");
        assert_eq!(
            check(
                &cable,
                &device("ci", "CABLE Input (VB-Audio Virtual Cable)", "")
            ),
            OutputCheck::Refuse,
            "the two endpoints of one VB-CABLE"
        );
        assert_eq!(
            check(&blackhole, &device("x", "Speakers of g-bh", "g-bh")),
            OutputCheck::Refuse,
            "the same groupId and another label"
        );
        assert_eq!(
            check(
                &device("bh", "BlackHole 2ch", ""),
                &device("o", "BlackHole 16ch", "")
            ),
            OutputCheck::Fine,
            "another BlackHole device"
        );
        assert_eq!(
            check(
                &cable,
                &device("ca", "CABLE-A Input (VB-Audio Cable A)", "")
            ),
            OutputCheck::Fine,
            "another VB-Audio cable"
        );
        let mic = device("mic", "MacBook Pro Microphone", "g-mac");
        assert_eq!(
            check(&mic, &device("spk", "MacBook Pro Speakers", "g-mac")),
            OutputCheck::Fine,
            "an input that is not a loopback device"
        );
        assert_eq!(
            check(&blackhole, &device("o", "", "g-other")),
            OutputCheck::Unknown,
            "no output label"
        );
        assert_eq!(
            check(&blackhole, &device("o", "", "g-bh")),
            OutputCheck::Refuse,
            "no output label and the loopback input's groupId"
        );
        assert_eq!(output_check(Some(&blackhole), None), OutputCheck::Unknown);
        assert_eq!(
            check(
                &device("bh", "BlackHole 2ch", ""),
                &device("o", "MacBook Pro Speakers", "")
            ),
            OutputCheck::Fine,
            "empty groupIds and other core names"
        );
        assert_eq!(
            check(&device("bh", "BlackHole 2ch", ""), &device("o", "", "")),
            OutputCheck::Unknown,
            "empty groupIds and no output label"
        );
    }

    #[test]
    fn the_input_is_the_remembered_one_then_a_loopback_then_the_default() {
        let inputs = [
            device("default", "Default - MacBook Pro Microphone", "g1"),
            device("mic", "MacBook Pro Microphone", "g1"),
            device("bh", "BlackHole 2ch (Virtual)", "g2"),
        ];
        let id = |remembered| pick_input(&inputs, remembered).map(|d| d.id.as_str());
        assert_eq!(id(Some("mic")), Some("mic"), "remembered");
        assert_eq!(id(Some("gone")), Some("bh"), "a remembered one not listed");
        assert_eq!(id(None), Some("bh"), "the loopback device");
        let no_loopback = &inputs[..2];
        assert_eq!(
            pick_input(no_loopback, None).map(|d| d.id.as_str()),
            Some("default")
        );
        assert_eq!(
            pick_input(&inputs[1..2], None).map(|d| d.id.as_str()),
            Some("mic"),
            "no default entry"
        );
        assert_eq!(pick_input(&[], Some("mic")), None);
    }

    #[test]
    fn the_sink_of_default_is_the_device_of_its_group() {
        let outputs = [
            device("default", "Default - MacBook Pro Speakers", "g-mac"),
            device("bh", "BlackHole 2ch (Virtual)", "g-bh"),
            device("spk", "MacBook Pro Speakers", "g-mac"),
        ];
        assert_eq!(sink_id(None, &outputs), "spk");
        assert_eq!(sink_id(Some("bh"), &outputs), "bh");
        assert_eq!(sink_id(None, &outputs[1..]), "", "no default entry");
        let no_group = [
            device("default", "Default - Speakers", ""),
            device("spk", "Speakers", ""),
        ];
        assert_eq!(sink_id(None, &no_group), "spk", "no groupId, the core name");
        let no_match = [
            device("default", "Standard - Lautsprecher", ""),
            device("spk", "Lautsprecher", ""),
        ];
        assert_eq!(
            sink_id(None, &no_match),
            "",
            "no groupId and no core name to match"
        );
        assert_eq!(sink_id(None, &[]), "");
    }

    /// M4, finding 1-1 of review round 1: Chrome on Windows lists a
    /// "communications" entry in the default's group.  It follows the
    /// system's communications device, so the choice "Default" never takes it.
    #[test]
    fn the_sink_of_default_is_never_the_communications_entry() {
        let outputs = [
            device("default", "Default - Speakers (Realtek(R) Audio)", "g-rt"),
            device(
                "communications",
                "Communications - Speakers (Realtek(R) Audio)",
                "g-rt",
            ),
            device("rt", "Speakers (Realtek(R) Audio)", "g-rt"),
            device("ci", "CABLE Input (VB-Audio Virtual Cable)", "g-cable"),
        ];
        assert_eq!(sink_id(None, &outputs), "rt");
        assert_eq!(
            sink_id(None, &outputs[..2]),
            "",
            "only the communications entry shares the default's group"
        );
    }

    /// M4, finding 3-1 of review round 3: two endpoints share the
    /// default's group.  The choice "Default" takes the endpoint that the
    /// default entry names, not the first of its group.
    #[test]
    fn the_sink_of_default_is_the_device_that_it_names() {
        let outputs = [
            device("default", "Default - Speakers (Realtek(R) Audio)", "g-rt"),
            device("spdif", "Realtek Digital Output (Realtek(R) Audio)", "g-rt"),
            device("rt", "Speakers (Realtek(R) Audio)", "g-rt"),
        ];
        assert_eq!(sink_id(None, &outputs), "rt");
        let localised = [
            device("default", "Standard - Speakers (Realtek(R) Audio)", "g-rt"),
            device("rt", "Speakers (Realtek(R) Audio)", "g-rt"),
        ];
        assert_eq!(
            sink_id(None, &localised),
            "rt",
            "with no equal core name, the group gives the device"
        );
        let same_labels = [
            device("default", "Default - USB Audio Device", "g-two"),
            device("one", "USB Audio Device", "g-one"),
            device("two", "USB Audio Device", "g-two"),
        ];
        assert_eq!(
            sink_id(None, &same_labels),
            "two",
            "of two equal core names, the one in the default entry's group"
        );
    }

    /// M4, finding 1-44 of review round 1: the error of an input says what
    /// to do, then the browser's text, and names no browser.
    #[test]
    fn the_error_of_an_input_says_what_to_do() {
        let text = input_error_text("NotAllowedError: the user refused");
        assert!(text.starts_with(INPUT_HELP_TEXT), "{text}");
        assert!(
            text.ends_with("The browser said: NotAllowedError: the user refused"),
            "{text}"
        );
        assert!(INPUT_HELP_TEXT.contains("An input device"));
        for browser in ["safari", "chrome", "edge", "firefox", "webkit"] {
            assert!(
                !INPUT_HELP_TEXT.to_lowercase().contains(browser),
                "names {browser}"
            );
        }
    }

    #[test]
    fn the_platform_picks_the_text_of_the_steps() {
        assert_eq!(platform(Some("macOS"), Some("MacIntel")), Platform::Mac);
        assert_eq!(platform(Some("Windows"), Some("Win32")), Platform::Windows);
        assert_eq!(platform(None, Some("MacIntel")), Platform::Mac);
        assert_eq!(platform(None, Some("Win32")), Platform::Windows);
        assert_eq!(platform(Some(""), Some("Win32")), Platform::Windows);
        assert_eq!(platform(Some("Linux"), Some("MacIntel")), Platform::Other);
        assert_eq!(platform(None, None), Platform::Other);
    }

    #[test]
    fn one_channel_is_mono() {
        assert!(is_mono(Some(1)));
        assert!(!is_mono(Some(2)));
        assert!(!is_mono(None));
        assert_eq!(INPUT_KEY, "stemyla.listen.input");
        assert_eq!(OUTPUT_KEY, "stemyla.listen.output");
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
        assert!(listen_offered(true, true));
        assert!(listen_offered(true, false), "a tab only");
        assert!(listen_offered(false, true), "an input only");
        assert!(!listen_offered(false, false));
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
            separate: false,
        };
        assert_eq!(allowed(Grows::Capture), off);
        let on = Allowed {
            open: true,
            classic_drums: true,
            save: true,
            spectrograms: true,
            separate: true,
        };
        assert_eq!(allowed(Grows::No), on);
        assert_eq!(LISTENING_HOVER, "Wait for the end of listening.");
    }

    /// M2 of `plans/completed/play-while-stemming-files.md`: the song of a file
    /// that separates keeps the opens, and turns off each reader of a stem
    /// file.  Its hover text names the separation.
    #[test]
    fn a_separating_file_keeps_the_opens_and_turns_off_each_reader_of_its_stems() {
        assert_eq!(
            allowed(Grows::File),
            Allowed {
                open: true,
                classic_drums: false,
                save: false,
                spectrograms: false,
                separate: false,
            }
        );
        assert_eq!(Grows::Capture.off_hover(), LISTENING_HOVER);
        assert_eq!(Grows::File.off_hover(), SEPARATING_HOVER);
        assert_eq!(SEPARATING_HOVER, "Wait for the end of the separation.");
    }

    /// A song with a missing stem keeps the opens, and turns off each
    /// control that reads each lane.  Its lanes draw as those of a kept song.
    #[test]
    fn a_song_with_a_missing_stem_turns_off_each_reader_of_its_lanes() {
        assert_eq!(allowed(Grows::Arriving), allowed(Grows::File));
        assert_eq!(
            Grows::Arriving.off_hover(),
            "Wait for each stem of the song."
        );
        assert_eq!(growing_lane_span(Grows::Arriving, "bass", 10, 5), None);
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
        let name = capture_name(Source::Tab, [2026, 11, 28, 14, 5]);
        assert_eq!(name, "Tab capture 2026-11-28 14-05");
        assert!(!name.contains('.'));
        assert_eq!(crate::store_meta::file_title(&format!("{name}.wav")), name);
        assert_eq!(
            capture_name(Source::Tab, [2027, 1, 2, 3, 4]),
            "Tab capture 2027-01-02 03-04"
        );
    }

    #[test]
    fn the_texts() {
        assert_eq!(LISTEN_BUTTON, "Listen…");
        assert_eq!(LISTEN_HOVER, "Capture the sound of any app");
        assert_eq!(DIALOG_TITLE, "Listen along");
        assert_eq!(TAB_OPTION, "A browser tab");
        assert_eq!(
            NOTICE,
            "Capture only what you have the right to record.  The capture stays in this browser."
        );
        assert_eq!(INPUT_OPTION, "An input device");
        assert_eq!(
            NO_TAB_AUDIO_BEFORE,
            "Last time, the picker shared no sound of a tab.  If the picker cannot share it, use an input device."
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
            "The tab shared no sound.  If the picker offers it, also share the tab's sound.  Else use an input device."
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

    const S: u64 = 294_400;

    #[test]
    fn the_step_is_chunk_over_overlap_with_the_defaults_of_the_worker() {
        assert_eq!(step_frames(None, None), S as usize, "6.68 s");
        assert_eq!(step_frames(Some(16_384), None), 8_192);
        assert_eq!(step_frames(None, Some(1)), 588_800);
        assert_eq!(step_frames(Some(16_384), Some(4)), 4_096);
        assert_eq!(DEFAULT_CHUNK, 588_800);
        assert_eq!(DEFAULT_OVERLAP, 2);
    }

    #[test]
    fn go_live_aims_one_step_and_the_guard_behind_the_edge_right_after_a_stored() {
        let step_s = S as f64 / 44_100.0;
        let edge = 30 * 32_768;
        let target = go_live_target(edge, 0, 0.0, step_s, 1.0);
        assert_eq!(target, Some(edge - S - 44_100));
    }

    #[test]
    fn go_live_aims_the_guard_behind_the_edge_one_step_after_a_stored() {
        let step_s = S as f64 / 44_100.0;
        let edge = 30 * 32_768;
        assert_eq!(
            go_live_target(edge, 10, step_s, step_s, 1.0),
            Some(edge - 44_100)
        );
        assert_eq!(
            go_live_target(edge, 10, 2.0, step_s, 0.5),
            Some(edge - (S - 2 * 44_100) - 22_050)
        );
    }

    #[test]
    fn go_live_clamps_the_time_since_the_last_stored_to_one_step() {
        let step_s = S as f64 / 44_100.0;
        let edge = 30 * 32_768;
        assert_eq!(
            go_live_target(edge, 10, step_s + 5.0, step_s, 1.0),
            Some(edge - 44_100),
            "a late stored"
        );
        assert_eq!(
            go_live_target(edge, 10, -1.0, step_s, 1.0),
            Some(edge - S - 44_100),
            "a clock that went back"
        );
    }

    #[test]
    fn go_live_does_nothing_when_its_target_is_not_past_the_head() {
        let step_s = S as f64 / 44_100.0;
        let edge = 30 * 32_768;
        let target = edge - S - 44_100;
        assert_eq!(go_live_target(edge, target, 0.0, step_s, 1.0), None);
        assert_eq!(go_live_target(edge, target + 1, 0.0, step_s, 1.0), None);
        assert_eq!(
            go_live_target(edge, target - 1, 0.0, step_s, 1.0),
            Some(target)
        );
        assert_eq!(
            go_live_target(100_000, 0, 0.0, step_s, 1.0),
            None,
            "an edge less than a step"
        );
    }

    #[test]
    fn a_seek_of_a_growing_song_clamps_to_the_edge_and_after_the_end_does_not() {
        assert_eq!(clamp_seek(500_000, 294_912, true), 294_912);
        assert_eq!(clamp_seek(100_000, 294_912, true), 100_000);
        assert_eq!(clamp_seek(500_000, 294_912, false), 500_000);
    }

    #[test]
    fn a_loop_of_a_growing_song_ends_a_crossfade_before_the_edge_and_after_the_end_does_not() {
        let edge = 294_912;
        assert_eq!(
            clamp_loop(100_000, 400_000, edge, 256, true),
            (100_000, edge - 256)
        );
        assert_eq!(
            clamp_loop(100_000, 200_000, edge, 256, true),
            (100_000, 200_000)
        );
        assert_eq!(
            clamp_loop(300_000, 400_000, edge, 256, true),
            (edge - 256, edge - 256),
            "a loop past the edge is empty, so `set_loop` turns it off"
        );
        assert_eq!(
            clamp_loop(100_000, 400_000, edge, 256, false),
            (100_000, 400_000)
        );
    }

    #[test]
    fn the_drawn_edges_follow_the_capture_and_the_playable_edge() {
        let (live, edge) = (441_000, 294_912);
        assert_eq!(view_frames(live), live, "the view spans the capture");
        assert_eq!(view_frames(0), 1, "before the first sound");
        assert_eq!(
            lane_span(true, live, edge),
            LaneSpan {
                filled: live,
                band: None
            },
            "the original fills to the live edge"
        );
        assert_eq!(
            lane_span(false, live, edge),
            LaneSpan {
                filled: edge,
                band: Some(edge..live)
            },
            "a stem fills to the playable edge, then the band"
        );
        assert_eq!(
            lane_span(false, live, 0),
            LaneSpan {
                filled: 0,
                band: Some(0..live)
            }
        );
        assert_eq!(
            lane_span(false, edge, edge),
            LaneSpan {
                filled: edge,
                band: None
            },
            "no band when the stems hold the whole capture"
        );
        assert_eq!(
            lane_span(false, 100, 200),
            LaneSpan {
                filled: 100,
                band: None
            },
            "never past the live edge"
        );
    }

    /// Review round 1 of M3, finding 1-9: the first sound comes before the
    /// arrival of its block, by the frames that the block keeps.
    #[test]
    fn the_first_sound_is_the_arrival_of_its_block_less_its_kept_frames() {
        assert_eq!(first_sound_ms(10_000.0, 44_100), 9_000.0);
        assert_eq!(first_sound_ms(5_000.0, 4_410), 4_900.0);
        assert_eq!(first_sound_ms(5_000.0, 0), 5_000.0);
    }

    #[test]
    fn the_first_stems_come_two_steps_and_two_chunks_after_the_first_sound() {
        assert_eq!(first_part_secs(S, 0), 21, "13.35 s + 6.86 s + 1 s");
        assert_eq!(first_part_secs(S, 12 * 44_100), 9);
        assert_eq!(first_part_secs(S, 25 * 44_100), 1, "at least 1 s");
    }

    /// The lag counts from the first sound, as the start does (review
    /// round 2 of M3, finding 2-7).
    #[test]
    fn the_lag_counts_the_time_since_the_first_sound() {
        assert_eq!(music_frames(1_000.0), 44_100);
        assert_eq!(music_frames(20_500.0), 904_050);
        assert_eq!(music_frames(-5.0), 0, "a clock before the first sound");
        assert_eq!(lag_secs(music_frames(21_000.0), 2 * 44_100), 19.0);
        assert_eq!(lag_secs(music_frames(500.0), 44_100), 0.0, "never below 0");
    }

    /// A player at frame 500 that plays, with a loop from 100 to 400.
    fn playing_with_a_loop() -> engine::SharedParams {
        let params = engine::SharedParams::new(1);
        params.request_seek(500);
        params.playing.store(true, Relaxed);
        params.set_loop(100, 400);
        params
    }

    /// What `carried` gives to new controls: the seek, the play state and
    /// the loop.
    fn given(carried: Carried) -> (Option<u64>, bool, Option<(u64, u64)>) {
        let after = engine::SharedParams::new(1);
        carried.apply(&after);
        let playing = after.playing.load(Relaxed);
        (after.take_seek(), playing, after.loop_region())
    }

    /// D2 of M4 of play-while-stemming-files: the whole state of a player
    /// carries to the controls of after a load.
    #[test]
    fn the_state_of_a_player_carries_to_new_controls() {
        let carried = Carried::of(&playing_with_a_loop());
        let want = Carried {
            head: 500,
            playing: true,
            looping: Some((100, 400)),
        };
        assert_eq!(carried, want, "what the player has");
        assert_eq!(given(want), (Some(500), true, Some((100, 400))));
        let paused = Carried::of(&engine::SharedParams::new(1));
        assert_eq!(paused, Carried::default(), "new controls");
        assert_eq!(given(paused), (Some(0), false, None));
    }

    /// The caller says what to carry: only the playhead, or the playhead
    /// and the loop with the song paused.  The apply never pauses and
    /// never clears a loop.
    #[test]
    fn the_caller_chooses_the_play_state_and_the_loop() {
        let carried = Carried::of(&playing_with_a_loop());
        assert_eq!(given(carried.head_only()), (Some(500), false, None));
        assert_eq!(
            given(carried.paused()),
            (Some(500), false, Some((100, 400)))
        );
        let same = playing_with_a_loop();
        carried.head_only().apply(&same);
        assert_eq!(
            Carried::of(&same),
            carried,
            "controls that play keep their play state and their loop"
        );
    }

    /// The open of a growing song: a playhead under the playable edge
    /// stays, and one at or past it goes to 0 (decision 2).  The loop ends
    /// one crossfade before the edge.  A loop wholly past the edge is off.
    #[test]
    fn the_open_keeps_a_playhead_under_the_edge_and_clamps_the_loop() {
        let carried = Carried::of(&playing_with_a_loop());
        let heads = [501, 500, 499, 0].map(|edge| carried.at_open(edge, 50).head);
        assert_eq!(heads, [500, 0, 0, 0], "under, at and past the edge, edge 0");
        let under = carried.at_open(1_000, 50);
        assert_eq!(under, carried, "the edge is past the head and the loop");
        let clamped = carried.at_open(300, 50);
        assert_eq!(clamped.looping, Some((100, 250)), "one crossfade before");
        assert!(clamped.playing, "the play state stays");
        let past = Carried {
            looping: Some((300, 400)),
            ..carried
        };
        assert_eq!(past.at_open(300, 50).looping, None, "an empty loop is off");
        assert_eq!(given(past.at_open(300, 50)), (Some(0), true, None));
    }

    #[test]
    fn the_line_of_a_growing_song_says_what_plays() {
        let playing = CaptureRow {
            live: (2 * 60 + 41) * 44_100,
            // The block in the worklet: the music is 1 s past the live edge.
            music: (2 * 60 + 42) * 44_100,
            edge: (2 * 60 + 27) * 44_100 + 100,
            head: (2 * 60 + 23) * 44_100 - 300,
            armed: false,
            playing: true,
            failed: false,
            growing: true,
            step: S,
            first_part: None,
            no_live: false,
        };
        assert_eq!(
            playing.line(),
            "Captured 2:41.  Stems ready to 2:27.  Playing 2:22, 19 s behind the music."
        );
        assert!(playing.go_live_on());
        let first = CaptureRow {
            live: 12 * 44_100,
            edge: 0,
            head: 0,
            armed: true,
            playing: false,
            ..playing.clone()
        };
        assert_eq!(
            first.line(),
            "Captured 0:12.  Separating the first part.  The stems start in about 9 s."
        );
        assert!(!first.go_live_on());
        let paused = CaptureRow {
            playing: false,
            ..playing.clone()
        };
        assert_eq!(
            paused.line(),
            "Captured 2:41.  Stems ready to 2:27.  Paused at 2:22."
        );
        assert!(!paused.go_live_on());
        let failed = CaptureRow {
            failed: true,
            playing: false,
            ..playing.clone()
        };
        assert_eq!(
            failed.line(),
            format!("Captured 2:41.  {STEMS_FAILED_TEXT}")
        );
        assert!(!failed.go_live_on());
        let ended = CaptureRow {
            growing: false,
            ..playing.clone()
        };
        assert!(!ended.go_live_on(), "after done the song does not grow");
        // The maintainer's decision in review round 3 of M4.
        let no_live = CaptureRow {
            no_live: true,
            ..playing.clone()
        };
        assert_eq!(no_live.line(), format!("Captured 2:41.  {NO_SINK_TEXT}"));
        assert!(!no_live.go_live_on(), "no live stems: \"Go live\" is off");
    }

    #[test]
    fn the_status_line_waits_for_sound_then_follows_the_growing_song() {
        let waiting = Listening {
            waiting: true,
            ..Listening::default()
        };
        let row = CaptureRow {
            live: 44_100,
            armed: true,
            growing: true,
            step: S,
            ..CaptureRow::default()
        };
        let row = LiveRow::Capture(row);
        assert_eq!(status_line(Some(&waiting), Some(&row)), WAITING_TEXT);
        let sound = Listening {
            frames: 44_100,
            ..Listening::default()
        };
        assert_eq!(status_line(Some(&sound), Some(&row)), row.line());
        assert_eq!(status_line(None, Some(&row)), row.line(), "after the stop");
        assert_eq!(status_line(Some(&sound), None), sound.line());
    }

    /// D8 of M4 of play-while-stemming-files: the row of the growing song
    /// of a file says how far the stems are ready.  While the player waits
    /// at the playable edge, it says so.  It has no "Go live".
    #[test]
    fn the_row_of_a_file_says_how_far_the_stems_are_ready_and_when_it_waits() {
        let row = FileRow {
            edge: (2 * 60 + 27) * 44_100 + 100,
            waits: false,
        };
        assert_eq!(row.line(), "Stems ready to 2:27.");
        let waits = FileRow { waits: true, ..row };
        assert_eq!(
            waits.line(),
            "Stems ready to 2:27.  Waiting for the next stems."
        );
        let live = LiveRow::File(waits.clone());
        assert_eq!(live.line(), waits.line());
        assert!(!live.go_live_on(), "a file has no live edge");
        assert_eq!(status_line(None, Some(&live)), waits.line());
    }

    /// D8: a player that plays waits when its playhead is within the bound
    /// of the playable edge, while the song grows.
    #[test]
    fn a_player_waits_within_the_bound_of_the_playable_edge() {
        let (rate, edge) = (44_100, 100_000);
        let bound = 13_230;
        let waits = |head: u64| waits_at_edge(true, true, head, edge, rate, None, 256);
        assert!(!waits(0), "far under the edge");
        assert!(!waits(edge - bound - 1), "one frame more than the bound");
        assert!(waits(edge - bound), "at the bound");
        assert!(waits(edge - 1), "past the bound");
        assert!(waits(edge), "at the edge");
        assert!(
            !waits_at_edge(true, false, edge - 1, edge, rate, None, 256),
            "a paused player does not wait"
        );
        assert!(
            !waits_at_edge(false, true, edge - 1, edge, rate, None, 256),
            "after the growth ended, the player plays to the end"
        );
        assert!(
            waits_at_edge(true, true, 48_000 - 14_400, 48_000, 48_000, None, 256),
            "the bound follows the rate"
        );
    }

    /// Review round 1 of M4, finding 1-2: a player that loops under the
    /// playable edge never holds there, so it does not wait.  The loop and
    /// its crossfade end at or under the edge, and the playhead is in the
    /// loop.  The rule is that of `Player::reach` (`engine/src/player.rs`).
    /// The function takes the loop region of the controls.
    #[test]
    fn a_player_that_loops_under_the_playable_edge_does_not_wait() {
        let (rate, edge, crossfade) = (44_100, 100_000, 256);
        let waits = |head: u64, looping: (u64, u64)| {
            waits_at_edge(true, true, head, edge, rate, Some(looping), crossfade)
        };
        let under = (edge - 8_000, edge - crossfade);
        assert!(!waits(edge - 5_000, under), "in a loop under the edge");
        assert!(!waits(edge - 8_000, under), "at the start of the loop");
        assert!(!waits(1_000, under), "before the loop, far from the edge");
        assert!(
            waits(edge - 5_000, (edge - 8_000, edge - crossfade + 1)),
            "the crossfade of the loop passes the edge"
        );
        assert!(
            waits(edge - 100, (10_000, 20_000)),
            "the playhead is past the end of the loop"
        );
        assert!(
            waits(edge - crossfade, under),
            "the playhead is at the end of the loop"
        );
    }

    /// D8: the bound covers one read of the web output at the highest
    /// tempo, and the latency of the playhead.  570 frames is the latency
    /// of the stretcher at that tempo.  This test holds the numbers of the
    /// page.  The test of `engine/src/player.rs` with the name
    /// `the_read_of_the_web_output_is_what_the_hold_bound_of_the_page_covers`
    /// ties `Player::read_bound` and the latency to the same numbers.
    #[test]
    fn the_hold_bound_covers_one_read_of_the_web_output() {
        let cfg = engine::PlayerConfig::default();
        let tempo = f64::from(engine::params::MAX_TEMPO);
        let out = f64::from(engine::slot::WEB_BUFFER_FRAMES);
        let latency = 570.0;
        let read = 2.0 * out * tempo + (2 * cfg.hop + cfg.crossfade) as f64 + latency;
        assert_eq!(read, 10_554.0, "the number of the engine test");
        let under_the_edge = read + latency * tempo;
        assert_eq!(under_the_edge, 11_409.0);
        for rate in [44_100.0, 48_000.0] {
            assert!(HOLD_BOUND_SECS * rate >= under_the_edge, "{rate} Hz");
        }
        assert!(
            START_BOUND_SECS * 44_100.0 < under_the_edge,
            "the bound of the start is too small"
        );
    }

    #[test]
    fn the_log_lines_of_capture_play() {
        assert_eq!(
            stored_line(294_400, Some(21_034.0)),
            "listen: stored 294400 frames 21.03 s after the first sound"
        );
        assert_eq!(
            stored_line(10, None),
            "listen: stored 10 frames before the first sound"
        );
        assert_eq!(
            check_read_line(3, "bass", 393_260..524_332, 294_912, true, 1),
            "checkreads: block 3 lane bass bytes 393260..524332 edge 294912 growing true first-failed 1 sha256 "
        );
    }

    /// Test 17 of M2 of graphs-while-live: `e2e capture-separate` reads
    /// the three numbers of the line.
    #[test]
    fn the_log_line_of_the_original_wave() {
        assert_eq!(
            original_wave_line(1_378, 256, 352_768),
            "listen: the original lane has 1378 columns of 256 frames, 352768 frames"
        );
    }

    #[test]
    fn the_growing_texts() {
        assert_eq!(GO_LIVE_BUTTON, "Go live");
        assert_eq!(TAB_GROWING_STATUS, "Stems of the captured tab");
        assert_eq!(SEPARATING_LABEL, "separating");
        assert_eq!(
            STEMS_FAILED_TEXT,
            "The separation stopped, so this capture keeps no stems."
        );
        assert_eq!(GO_LIVE_GUARD_SECS, 1.0);
        assert_eq!(CHUNK_SECS, 3.43);
    }

    /// The model of the start with slower chunks (M4): the times of the
    /// replies of the capture's job, as `capture_chunks` runs its chunks,
    /// and the head at 100 % tempo from the start.  It calls the product's
    /// functions and constants.
    mod start_model {
        use super::*;

        pub const RATE: f64 = CAPTURE_RATE as f64;

        /// The replies of one run, in seconds after the first sound.
        pub struct Run {
            /// The `progress` of `done` 0 and of `done` 1.
            pub t0: f64,
            pub t1: f64,
            /// The time and the frames of each `stored`.
            pub stored: Vec<(f64, u64)>,
        }

        /// The run of chunks of `chunks` s each.  Chunks 0 and 1 wait for
        /// `2 S + b`, and chunk `k` waits for its input `(k + 1) S + b` and
        /// for chunk `k - 1`.  Chunk `k` from 1 on ends with a `stored` of
        /// `k S` frames.
        pub fn run(chunks: &[f64], step: u64) -> Run {
            let s = step as f64 / RATE;
            let b = BLOCK_FRAMES as f64 / RATE;
            let (mut end, mut t0, mut t1) = (0.0f64, 0.0, 0.0);
            let mut stored = Vec::new();
            for (k, c) in chunks.iter().enumerate() {
                let input = (k.max(1) + 1) as f64 * s + b;
                let begin = input.max(end);
                end = begin + c;
                if k == 0 {
                    (t0, t1) = (begin, end);
                } else {
                    stored.push((end, k as u64 * step));
                }
            }
            Run { t0, t1, stored }
        }

        /// The time of chunk 0, as the page measures it.
        pub fn chunk(run: &Run) -> Option<f64> {
            chunk_secs(Some(run.t0 * 1_000.0), Some(run.t1 * 1_000.0))
        }

        /// The playable edge of a `stored` of `frames`.
        pub fn edge(frames: u64) -> u64 {
            engine::source::playable_edge(u64::MAX, frames, true)
        }

        /// The start: the first `stored`, then the product's delay.
        pub fn start(run: &Run, step: u64) -> f64 {
            let (first, frames) = run.stored[0];
            first + start_delay(chunk(run), step, edge(frames))
        }

        /// The frames that the head holds, from `start` to the last
        /// `stored`, in steps of 1 ms, with "Go live" at each time of
        /// `go_live`, in order.  It also gives the smallest margin, in seconds, of
        /// the head behind the edge less [`START_BOUND_SECS`].
        pub fn held(run: &Run, start: f64, go_live: &[f64], step: u64) -> (u64, f64) {
            let bound = START_BOUND_SECS * RATE;
            let per_ms = RATE / 1_000.0;
            let step_secs = step as f64 / RATE;
            let end_ms = (run.stored.last().map_or(0.0, |s| s.0) * 1_000.0).round() as u64;
            let mut lives = go_live.iter().peekable();
            let (mut head, mut held, mut margin) = (0.0f64, 0.0f64, f64::MAX);
            for ms in (start * 1_000.0).round() as u64..end_ms {
                let t = ms as f64 / 1_000.0;
                let Some(&(at, frames)) = run.stored.iter().rev().find(|s| s.0 <= t) else {
                    continue;
                };
                let edge = edge(frames) as f64;
                if lives.next_if(|&&g| g <= t).is_some() {
                    let target = go_live_target(
                        edge as u64,
                        head as u64,
                        t - at,
                        step_secs,
                        GO_LIVE_GUARD_SECS,
                    );
                    if let Some(target) = target {
                        head = target as f64;
                    }
                }
                let room = (edge - bound - head).max(0.0);
                margin = margin.min(room / RATE);
                head += per_ms.min(room);
                held += (per_ms - room).max(0.0);
            }
            (held.round() as u64, margin)
        }

        /// The times of each `stored` from the third on.
        pub fn third_on(run: &Run) -> Vec<f64> {
            run.stored.iter().skip(2).map(|s| s.0).collect()
        }
    }

    /// The seconds from the `progress` of `done` 1 to the start, and what
    /// the status row says then.
    fn estimate_and_start(chunks: &[f64]) -> (u64, f64) {
        let run = start_model::run(chunks, S);
        let c = start_model::chunk(&run).expect("chunk 0's time");
        let delay = start_delay(Some(c), S, first_edge(S));
        let row = CaptureRow {
            live: (run.t1 * start_model::RATE) as u64,
            armed: true,
            growing: true,
            step: S,
            first_part: Some(starts_in_secs(first_part_estimate(c, 0.0, delay))),
            ..CaptureRow::default()
        };
        (row.starts_in(), start_model::start(&run, S) - run.t1)
    }

    /// M4: the chunks take 5.4 s.  From the `progress` of `done` 1, the
    /// estimate is within 2 s of the start.
    #[test]
    fn the_estimate_after_chunk_0_is_within_2_s_of_the_start() {
        let (said, left) = estimate_and_start(&[5.4; 12]);
        assert!(
            (said as f64 - left).abs() <= 2.0,
            "the row says {said} s, the start comes in {left:.2} s"
        );
    }

    /// M4: the chunks take 5.4 s, and chunk 2 takes 6.2 s.  The head holds
    /// no frame to the stop, also after "Go live" at each `stored` from the
    /// third on.
    #[test]
    fn a_slower_chunk_2_makes_no_hold() {
        let mut chunks = [5.4; 12];
        chunks[2] = 6.2;
        let run = start_model::run(&chunks, S);
        let start = start_model::start(&run, S);
        let (held, margin) = start_model::held(&run, start, &[], S);
        assert_eq!(held, 0, "held frames, smallest margin {margin:.2} s");
        let lives = start_model::third_on(&run);
        let (held, margin) = start_model::held(&run, start, &lives, S);
        assert_eq!(
            held, 0,
            "held frames with Go live, smallest margin {margin:.2} s"
        );
    }

    /// At 3.43 s for each chunk (Chrome on the M2 Pro), the delay is 0, so
    /// the start is M3's, and the head holds no frame.
    #[test]
    fn at_the_chunks_of_the_m2_pro_the_start_does_not_wait() {
        let run = start_model::run(&[3.43; 12], S);
        let c = start_model::chunk(&run).expect("chunk 0's time");
        assert!((c - 3.43).abs() < 1e-9, "{c}");
        assert_eq!(start_delay(Some(c), S, first_edge(S)), 0.0);
        let start = start_model::start(&run, S);
        assert_eq!(start, run.stored[0].0, "the start at the first stored");
        let lives = start_model::third_on(&run);
        let (held, margin) = start_model::held(&run, start, &lives, S);
        assert_eq!(held, 0, "held frames, smallest margin {margin:.2} s");
    }

    /// A chunk 0 slower than the rest makes the estimate and the start
    /// later, never a hold.
    #[test]
    fn a_slow_chunk_0_keeps_the_estimate_and_holds_no_frame() {
        let mut chunks = [5.4; 12];
        chunks[0] = 7.0;
        let (said, left) = estimate_and_start(&chunks);
        assert!(
            (said as f64 - left).abs() <= 2.0,
            "the row says {said} s, the start comes in {left:.2} s"
        );
        let run = start_model::run(&chunks, S);
        let start = start_model::start(&run, S);
        let lives = start_model::third_on(&run);
        let (held, margin) = start_model::held(&run, start, &lives, S);
        assert_eq!(held, 0, "held frames, smallest margin {margin:.2} s");
    }

    /// With no time of chunk 0, the estimate and the start keep M3's rules.
    #[test]
    fn with_no_time_of_chunk_0_the_m3_rules_stay() {
        assert_eq!(
            chunk_secs(Some(5_000.0), Some(3_000.0)),
            None,
            "done 1 first"
        );
        assert_eq!(chunk_secs(Some(5_000.0), Some(5_000.0)), None);
        assert_eq!(chunk_secs(None, Some(3_000.0)), None);
        assert_eq!(chunk_secs(Some(3_000.0), None), None);
        assert_eq!(chunk_secs(Some(1_000.0), Some(6_400.0)), Some(5.4));
        assert_eq!(start_delay(None, S, first_edge(S)), 0.0, "M3's start");
        let row = CaptureRow {
            live: 12 * 44_100,
            armed: true,
            step: S,
            ..CaptureRow::default()
        };
        assert_eq!(row.starts_in(), first_part_secs(S, 12 * 44_100));
        assert_eq!(row.starts_in(), 9);
    }

    /// The delay at the chunk times of the plan: about 1.06 s at 5.4 s, 0
    /// at 3.43 s.  The first `stored` holds one step, rounded down to whole
    /// blocks: 8 blocks, 5.94 s.
    #[test]
    fn the_start_delay_at_known_chunk_times() {
        assert_eq!(first_edge(S), 262_144);
        let at = |c: f64| start_delay(Some(c), S, first_edge(S));
        assert!((at(5.4) - 1.0556).abs() < 1e-3, "{}", at(5.4));
        assert_eq!(at(3.43), 0.0);
        assert!(
            (start_delay_secs(2.0, 6.0, 3.0, 0.25) - 1.75).abs() < 1e-9,
            "step - 0.75 c"
        );
        assert!(
            (start_delay_secs(4.0, 6.0, 5.0, 0.25) - 0.25).abs() < 1e-9,
            "1.25 c"
        );
        assert_eq!(start_delay_secs(1.0, 1.0, 5.0, 0.25), 0.0, "never below 0");
        assert!((first_part_estimate(5.4, 2.0, 1.0) - 4.4).abs() < 1e-9);
        assert_eq!(starts_in_secs(-3.0), 1, "at least 1 s");
        assert_eq!(starts_in_secs(6.46), 6);
        assert_eq!(
            start_delay_line(Some(5.4), 1.0556),
            "listen: chunk 0 took 5.40 s, so the stems start 1.06 s after the first stored"
        );
        assert_eq!(
            start_delay_line(None, 0.0),
            "listen: no time of chunk 0, so the stems start at the first stored"
        );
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
            source: Source::Tab,
            frames: 44_100 * 61,
            waiting: false,
            silent: true,
            not_muted: true,
            voice_processing: true,
            mono: false,
            behind: false,
            unstored: None,
            no_sink: false,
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

    /// M4: each text of the input route names no tab, and says the input.
    #[test]
    fn each_text_of_the_input_route_names_no_tab() {
        let input = Source::Input;
        let texts = [
            input.waiting_text().to_string(),
            input.captured_text(61 * 44_100),
            input.silent_text().to_string(),
            input.voice_processing_text().to_string(),
            input.nothing_captured_text().to_string(),
            input.growing_status().to_string(),
            capture_name(input, [2026, 12, 6, 9, 5]),
            MONO_TEXT.to_string(),
        ];
        for text in &texts {
            let words: Vec<String> = text
                .to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .map(str::to_string)
                .collect();
            assert!(!words.iter().any(|w| w == "tab"), "{text}");
        }
        assert_eq!(texts[0], "Listening to the input: waiting for sound…");
        assert_eq!(texts[1], "Listening to the input: 1:01 captured.");
        assert_eq!(texts[5], "Stems of the captured input");
        assert_eq!(texts[6], "Input capture 2026-12-06 09-05");
        let tab = Source::Tab;
        assert_eq!(tab.waiting_text(), WAITING_TEXT);
        assert_eq!(tab.captured_text(61 * 44_100), captured_text(61 * 44_100));
        assert_eq!(tab.silent_text(), SILENT_TEXT);
        assert_eq!(tab.voice_processing_text(), VOICE_PROCESSING_TEXT);
        assert_eq!(tab.nothing_captured_text(), NOTHING_CAPTURED_TEXT);
        assert_eq!(tab.growing_status(), TAB_GROWING_STATUS);
    }

    /// M4: the texts of a tab with no sound name no browser.
    #[test]
    fn the_texts_of_no_tab_sound_name_no_browser() {
        let browsers = [
            "chrome", "chromium", "safari", "firefox", "edge", "opera", "brave", "webkit",
        ];
        for text in [NO_AUDIO_TEXT, NO_TAB_AUDIO_BEFORE] {
            let lower = text.to_lowercase();
            for browser in browsers {
                assert!(!lower.contains(browser), "{text} names {browser}");
            }
            assert!(lower.contains("input device"), "{text}");
        }
    }

    /// M4: the status row of an input capture says the input, and warns of
    /// one channel.
    #[test]
    fn the_status_row_of_an_input_says_the_input_and_warns_of_mono() {
        let waiting = Listening {
            source: Source::Input,
            waiting: true,
            ..Listening::default()
        };
        assert_eq!(waiting.line(), INPUT_WAITING_TEXT);
        let all = Listening {
            source: Source::Input,
            frames: 44_100,
            silent: true,
            voice_processing: true,
            mono: true,
            ..Listening::default()
        };
        assert_eq!(all.line(), "Listening to the input: 0:01 captured.");
        assert_eq!(
            all.warnings(),
            [INPUT_SILENT_TEXT, INPUT_VOICE_PROCESSING_TEXT, MONO_TEXT]
        );
        let no_sink = Listening {
            no_sink: true,
            ..all.clone()
        };
        assert_eq!(
            no_sink.warnings(),
            [
                NO_SINK_CAPTURE_TEXT,
                INPUT_SILENT_TEXT,
                INPUT_VOICE_PROCESSING_TEXT,
                MONO_TEXT
            ],
            "intent review of M4, round 1: the row says why Play is off"
        );
    }

    /// Finding 7-1 of review round 7 of M4: with a growing song, the stems
    /// play after the stop.  With none, the end opens no stems.
    #[test]
    fn the_hover_of_play_says_what_plays_after_the_stop() {
        assert_eq!(play_off_text(true), NO_SINK_TEXT, "a growing song");
        assert_eq!(
            play_off_text(false),
            NO_SINK_CAPTURE_TEXT,
            "an input capture with no growing song"
        );
    }

    fn named(id: &str, label: &str, group: &str) -> Device {
        Device {
            id: id.into(),
            label: label.into(),
            group: group.into(),
        }
    }

    /// M4: the setup takes the list, selects the loopback input, and checks
    /// the default output.  A refusal turns "Start listening" off.
    #[test]
    fn the_setup_checks_the_chosen_input_against_the_output() {
        let inputs = vec![
            named("default", "Default - MacBook Pro Microphone", "g-mac"),
            named("bh", "BlackHole 2ch (Virtual)", "g-bh"),
        ];
        let same = vec![named(
            "default",
            "Default - BlackHole 2ch (Virtual)",
            "g-bh",
        )];
        let mut setup = Setup::new(Platform::Mac, true);
        assert!(!setup.can_start(), "no list yet");
        setup.take_list(inputs.clone(), same, None, None);
        assert_eq!(setup.input.as_deref(), Some("bh"));
        assert_eq!(setup.check(), OutputCheck::Refuse);
        assert!(!setup.can_start());
        let speakers = vec![named("default", "MacBook Pro Speakers", "g-mac")];
        setup.take_list(inputs.clone(), speakers.clone(), None, None);
        assert_eq!(setup.check(), OutputCheck::Fine);
        assert!(setup.can_start());
        setup.take_list(inputs.clone(), Vec::new(), None, None);
        assert_eq!(setup.check(), OutputCheck::Unknown);
        assert!(setup.can_start(), "the steps say to pick another output");
        setup.take_error("NotAllowedError: no".into());
        assert!(!setup.can_start(), "a refused list");
    }

    /// M4, the maintainer's decision in review round 3: with no
    /// `setSinkId`, a default output on the loopback input never refuses
    /// the start, since the stems play only after the stop.
    #[test]
    fn with_no_set_sink_id_the_page_never_refuses() {
        let inputs = vec![named("bh", "BlackHole 2ch", "g-bh")];
        let same = vec![named("default", "Default - BlackHole 2ch", "g-bh")];
        let mut no_sink = Setup::new(Platform::Mac, false);
        no_sink.take_list(inputs.clone(), same.clone(), None, None);
        assert_eq!(no_sink.check(), OutputCheck::Refuse, "the same device");
        assert!(!no_sink.refuses());
        assert!(no_sink.can_start(), "\"Start listening\" is on");
        let mut sink = Setup::new(Platform::Mac, true);
        sink.take_list(inputs, same, None, None);
        assert!(sink.refuses());
        assert!(!sink.can_start());
    }

    /// M4, the maintainer's decision in review round 3: only an input
    /// capture with no `setSinkId` holds its stems until the stop.
    #[test]
    fn the_stems_play_live_but_for_an_input_with_no_set_sink_id() {
        assert!(live_stems(Source::Tab, true));
        assert!(live_stems(Source::Tab, false));
        assert!(live_stems(Source::Input, true));
        assert!(!live_stems(Source::Input, false));
    }

    /// M4, review round 5: Play is off while a growing song has no live
    /// stems.  Intent review of M4, round 1: an input capture with no
    /// `setSinkId` turns Play off too, with or without a growing song.  A
    /// tab capture keeps Play on.
    #[test]
    fn play_is_off_for_no_live_stems_and_for_an_input_with_no_set_sink_id() {
        for has_sink_id in [true, false] {
            assert!(play_enabled(None, None, has_sink_id), "no capture");
            assert!(
                play_enabled(None, Some(Source::Tab), has_sink_id),
                "a tab capture"
            );
            assert!(
                play_enabled(Some(true), Some(Source::Tab), has_sink_id),
                "a tab capture with live stems"
            );
            assert!(
                !play_enabled(Some(false), None, has_sink_id),
                "a growing song with no live stems after the capture"
            );
        }
        assert!(
            play_enabled(None, Some(Source::Input), true),
            "an input capture with setSinkId"
        );
        assert!(
            play_enabled(Some(true), Some(Source::Input), true),
            "an input capture with setSinkId and live stems"
        );
        assert!(
            !play_enabled(None, Some(Source::Input), false),
            "an input capture with no setSinkId and no growing song"
        );
        assert!(
            !play_enabled(Some(false), Some(Source::Input), false),
            "an input capture with no setSinkId and a growing song"
        );
    }

    /// M4: the platform and `setSinkId` pick the texts of the steps.  With
    /// no `setSinkId`, step 3 says that the stems play after the stop, and
    /// the macOS note says to set the system output back (review round 3).
    #[test]
    fn the_text_of_the_steps_follows_the_platform_and_the_sink() {
        assert_eq!(setup_text(Platform::Mac, true), MAC_TEXT);
        assert_eq!(setup_text(Platform::Other, true), MAC_TEXT);
        assert_eq!(setup_text(Platform::Mac, false), MAC_NO_SINK_TEXT);
        assert_eq!(setup_text(Platform::Other, false), MAC_NO_SINK_TEXT);
        assert_eq!(setup_text(Platform::Windows, true), WINDOWS_TEXT);
        assert_eq!(setup_text(Platform::Windows, false), WINDOWS_NO_SINK_TEXT);
        assert_eq!(WINDOWS_NO_SINK_TEXT.play_body, NO_SINK_TEXT);
        assert!(MAC_TEXT.send_body.contains("Sound > Output"));
        assert_eq!(
            MAC_NO_SINK_TEXT.send_body, MAC_TEXT.send_body,
            "the system output goes to BlackHole"
        );
        assert_eq!(MAC_NO_SINK_TEXT.play_body, NO_SINK_TEXT);
        assert!(
            MAC_NO_SINK_TEXT.note.contains(
                "After you stop listening, set the system output back to your headphones."
            ),
            "{}",
            MAC_NO_SINK_TEXT.note
        );
        assert!(WINDOWS_TEXT.send_body.contains("Volume mixer"));
    }

    /// M4: step 1 finds the first input that names a loopback driver.
    #[test]
    fn step_1_finds_a_loopback_input() {
        let mut setup = Setup::new(Platform::Windows, true);
        let mic = named(
            "default",
            "Default - Microphone (Realtek(R) Audio)",
            "g-mic",
        );
        let cable = named("cable", "CABLE Output (VB-Audio Virtual Cable)", "g-cable");
        setup.take_list(vec![mic.clone()], Vec::new(), None, None);
        assert_eq!(setup.loopback_found(), None);
        setup.take_list(vec![mic, cable.clone()], Vec::new(), None, None);
        assert_eq!(setup.loopback_found(), Some(&cable));
    }

    /// M4: the remembered output is the choice only when the browser can
    /// choose an output and lists it.
    #[test]
    fn the_setup_takes_the_remembered_output_only_with_set_sink_id() {
        let inputs = vec![named("bh", "BlackHole 2ch (Virtual)", "g-bh")];
        let outputs = vec![
            named("default", "Default - BlackHole 2ch (Virtual)", "g-bh"),
            named("spk", "MacBook Pro Speakers", "g-mac"),
        ];
        let mut sink = Setup::new(Platform::Mac, true);
        sink.take_list(inputs.clone(), outputs.clone(), Some("bh"), Some("spk"));
        assert_eq!(sink.output.as_deref(), Some("spk"));
        assert_eq!(sink.check(), OutputCheck::Fine);
        sink.take_list(inputs.clone(), outputs.clone(), Some("bh"), Some("gone"));
        assert_eq!(sink.output, None, "not listed");
        let mut no_sink = Setup::new(Platform::Mac, false);
        no_sink.take_list(inputs, outputs, Some("bh"), Some("spk"));
        assert_eq!(no_sink.output, None);
        assert_eq!(no_sink.check(), OutputCheck::Refuse, "the default output");
    }

    /// M4: the sink of the stems is the chosen device, or the device of the
    /// default entry's group, with its label.  A browser with no
    /// `setSinkId` has no sink.
    #[test]
    fn the_setup_gives_the_sink_and_its_label() {
        let inputs = vec![named("bh", "BlackHole 2ch (Virtual)", "g-bh")];
        let outputs = vec![
            named("default", "Default - MacBook Pro Speakers", "g-mac"),
            named("spk", "MacBook Pro Speakers", "g-mac"),
            named("bh-out", "BlackHole 2ch (Virtual)", "g-bh"),
        ];
        let mut setup = Setup::new(Platform::Mac, true);
        setup.take_list(inputs.clone(), outputs.clone(), None, None);
        assert_eq!(
            setup.sink(),
            Some(("spk".into(), Some("MacBook Pro Speakers".into())))
        );
        setup.output = Some("bh-out".into());
        assert_eq!(
            setup.sink(),
            Some(("bh-out".into(), Some("BlackHole 2ch (Virtual)".into())))
        );
        let lone = vec![named("default", "Default - Speakers", "")];
        setup.take_list(inputs.clone(), lone, None, None);
        assert_eq!(
            setup.sink(),
            Some((String::new(), Some("Default - Speakers".into()))),
            "no device of the default's group: the default"
        );
        let mut no_sink = Setup::new(Platform::Mac, false);
        no_sink.take_list(inputs, outputs, None, None);
        assert_eq!(no_sink.sink(), None);
        assert!(!NO_SINK_TEXT.to_lowercase().contains("safari"));
        assert!(!NO_SINK_CAPTURE_TEXT.to_lowercase().contains("safari"));
    }

    /// A wave of `columns`, each of `column_frames` frames, with the scale 1.
    fn wave(columns: &[(f32, f32)], column_frames: u64, frames: u64) -> LaneWave<'_> {
        LaneWave {
            columns,
            column_frames,
            scale: 1.0,
            frames,
        }
    }

    fn pixels_of(wave: &LaneWave, view: u64, pixels: usize) -> Vec<(usize, f32, f32)> {
        wave_pixels(wave, view, pixels).collect()
    }

    /// The low of column `i` of [`distinct`]: a later column is lower.
    fn low(i: usize) -> f32 {
        -((i + 1) as f32) / 100.0
    }

    /// The high of column `i` of [`distinct`]: an earlier column is higher.
    fn high(i: usize) -> f32 {
        1.0 - i as f32 / 100.0
    }

    /// `n` columns.  The low of columns `a..b` is `low(b - 1)`, and their
    /// high is `high(a)`, so a pixel shows its first and its last column.
    fn distinct(n: usize) -> Vec<(f32, f32)> {
        (0..n).map(|i| (low(i), high(i))).collect()
    }

    /// Pixels `0..n`, each with column `x` only.
    fn one_column_each(n: usize) -> Vec<(usize, f32, f32)> {
        (0..n).map(|x| (x, low(x), high(x))).collect()
    }

    /// Test 1 of M2 of graphs-while-live: a pixel gives a line only if its
    /// first frame is before `frames`, and has no column after `frames`.
    #[test]
    fn a_wave_ends_at_its_frames() {
        let columns = distinct(8);
        assert_eq!(
            pixels_of(&wave(&columns, 100, 450), 1_000, 10),
            one_column_each(5),
            "pixel 4 spans the frames 400 to 500, and has column 4 only"
        );
        assert_eq!(
            pixels_of(&wave(&columns, 100, 400), 1_000, 10),
            one_column_each(4),
            "pixel 4 starts at frame 400, which is not before the end"
        );
        assert_eq!(
            pixels_of(&wave(&columns, 100, 401), 1_000, 10),
            one_column_each(5)
        );
    }

    /// Test 1b: `frames` in a pixel.  The pixel has no column that starts
    /// at or after `frames`, so the loudest column of the lane does not show.
    #[test]
    fn a_pixel_has_no_column_after_the_frames_of_the_wave() {
        let columns: Vec<(f32, f32)> = (0..8)
            .map(|i| {
                if i == 3 {
                    (-0.9, 1.5)
                } else {
                    (low(i), high(i))
                }
            })
            .collect();
        assert_eq!(
            pixels_of(&wave(&columns, 100, 250), 800, 4),
            vec![(0, low(1), high(0)), (1, low(2), high(2))],
            "pixel 1 spans the frames 200 to 400, and has column 2 only"
        );
    }

    /// Test 2: a wave whose `frames` pass its columns ends at its columns.
    #[test]
    fn a_wave_ends_at_its_columns() {
        let columns = distinct(8);
        assert_eq!(
            pixels_of(&wave(&columns, 100, 10_000), 1_000, 10),
            one_column_each(8)
        );
    }

    /// Test 3: a pixel of some columns has their lowest low and their
    /// highest high.  A pixel narrower than a column has the column of its
    /// first frame.
    #[test]
    fn a_pixel_has_the_lowest_low_and_the_highest_high_of_its_columns() {
        let columns = [
            (-0.1, 0.8),
            (-0.5, 0.2),
            (-0.7, 0.1),
            (-0.2, 0.6),
            (-0.3, 0.4),
            (-0.4, 0.3),
            (-0.6, 0.5),
            (-0.6, 0.5),
        ];
        assert_eq!(
            pixels_of(&wave(&columns, 100, 800), 800, 4),
            vec![
                (0, -0.5, 0.8),
                (1, -0.7, 0.6),
                (2, -0.4, 0.4),
                (3, -0.6, 0.5)
            ],
            "more columns than pixels"
        );
        let two = [(-0.1, 0.8), (-0.5, 0.2)];
        let wide: Vec<(usize, f32, f32)> =
            (0..8).map(|x| (x, two[x / 4].0, two[x / 4].1)).collect();
        assert_eq!(
            pixels_of(&wave(&two, 100, 200), 200, 8),
            wide,
            "more pixels than columns"
        );
    }

    /// Test 3b: more pixels than frames, as the first block of a capture
    /// in a wide lane.  A pixel of no whole frame has one column.
    #[test]
    fn a_pixel_of_no_whole_frame_has_the_column_of_its_first_frame() {
        let two = [(-0.1, 0.8), (-0.5, 0.2)];
        let wide: Vec<(usize, f32, f32)> =
            (0..8).map(|x| (x, two[x / 4].0, two[x / 4].1)).collect();
        assert_eq!(pixels_of(&wave(&two, 2, 4), 4, 8), wide);
    }

    /// Test 4: a pixel whose frames are not a whole count of columns has
    /// each column that it touches.
    #[test]
    fn a_pixel_has_each_column_that_it_touches() {
        let columns = distinct(3);
        assert_eq!(
            pixels_of(&wave(&columns, 100, 300), 300, 2),
            vec![(0, low(1), high(0)), (1, low(2), high(1))],
            "pixel 0 has the frames 0 to 150, and pixel 1 the frames 150 to 300"
        );
    }

    /// Test 5: a NaN column beside a column with values is ignored, in each
    /// order.  A pixel of NaN columns only gives no line.  A pixel whose low
    /// or high is not finite gives no line.
    #[test]
    fn a_nan_column_is_ignored_and_a_pixel_of_nan_gives_no_line() {
        let nan = (f32::NAN, f32::NAN);
        let columns = [nan, (-0.2, 0.3), nan, nan, (-0.4, 0.1), nan];
        assert_eq!(
            pixels_of(&wave(&columns, 100, 600), 600, 3),
            vec![(0, -0.2, 0.3), (2, -0.4, 0.1)]
        );
        // Review round 1: one bound that is not finite is enough.
        let one_bound = [
            (f32::NAN, 0.3),
            (-0.2, f32::NAN),
            (f32::NEG_INFINITY, 0.3),
            (-0.2, f32::INFINITY),
            (-0.4, 0.1),
        ];
        assert_eq!(
            pixels_of(&wave(&one_bound, 100, 500), 500, 5),
            vec![(4, -0.4, 0.1)],
            "a pixel with one bound that is not finite gives no line"
        );
    }

    /// Test 6: a lane with nothing to draw gives no pixel, and no value
    /// makes a panic.
    #[test]
    fn a_wave_with_nothing_to_draw_gives_no_pixel() {
        let columns = distinct(2);
        assert_eq!(
            pixels_of(&wave(&columns, u64::MAX, 1_000), 1_000, 4),
            (0..4).map(|x| (x, low(0), high(0))).collect::<Vec<_>>(),
            "the frames of the columns saturate"
        );
        assert_eq!(pixels_of(&wave(&columns, 100, 200), 0, 4), vec![], "view 0");
        assert_eq!(
            pixels_of(&wave(&columns, 100, 200), 200, 0),
            vec![],
            "no pixel"
        );
        assert_eq!(
            pixels_of(&wave(&columns, 0, 200), 200, 4),
            vec![],
            "columns of 0 frames"
        );
        assert_eq!(pixels_of(&wave(&[], 100, 200), 200, 4), vec![], "no column");
        assert_eq!(
            pixels_of(&wave(&columns, 100, 0), 200, 4),
            vec![],
            "no frames"
        );
    }

    /// Noise in -1 to 1, from a seed: a block with its own values.
    pub(crate) fn noise(seed: u32, len: usize) -> Vec<f32> {
        let mut state = seed;
        (0..len)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 8) as f32 / 8_388_608.0 - 1.0
            })
            .collect()
    }

    /// The overview of the interleaved stereo samples `kept`, from
    /// `GrowingOverview::put` of their two sides: the reference of
    /// [`LaneOverview::put`].
    pub(crate) fn reference(kept: &[f32]) -> GrowingOverview {
        let left: Vec<f32> = kept.iter().copied().step_by(2).collect();
        let right: Vec<f32> = kept.iter().copied().skip(1).step_by(2).collect();
        let mut overview = GrowingOverview::new();
        overview.put(&left, &right);
        overview
    }

    /// Test 1 of M4 of graphs-while-live (test 10a of M2): the samples of
    /// 3 blocks go to the overview in their order.  A column spans two
    /// blocks, and each side counts.
    #[test]
    fn a_lane_overview_takes_each_frame_in_its_order() {
        let signal = noise(7, 2 * 1_528);
        let mut lane = LaneOverview::new();
        for slice in [&signal[..600], &signal[600..1_502], &signal[1_502..]] {
            lane.put(slice);
        }
        let reference = reference(&signal);
        assert_eq!(reference.columns().len(), 5, "1,528 frames");
        assert_eq!(lane.wave(u64::MAX).columns, reference.columns());
        assert_eq!(lane.wave(u64::MAX).frames, 5 * 256);
        // The right side alone holds the loudest sample of a column.
        let mut lane = LaneOverview::new();
        let quiet_left: Vec<f32> = (0..512)
            .map(|i| if i % 2 == 0 { 0.1 } else { -0.7 })
            .collect();
        lane.put(&quiet_left);
        assert_eq!(lane.wave(u64::MAX).columns, [(-0.7, 0.1)]);
    }

    /// Test 2 (test 14 of M2): a block of an odd length has a frame of one
    /// sample.
    #[test]
    #[should_panic(expected = "a stereo block has whole frames")]
    fn a_lane_overview_refuses_an_odd_length() {
        LaneOverview::new().put(&[0.25; 3]);
    }

    /// `n` peak columns of whole frames, each with its own values, from
    /// `seed`: at most 4,096, so no join comes.  The largest magnitude is
    /// below 1.
    fn peaks_of(seed: u32, n: usize) -> Vec<(f32, f32)> {
        let signal = noise(seed, 2 * 256 * n);
        let half: Vec<f32> = signal.iter().map(|sample| sample * 0.5).collect();
        let columns = Vec::from(reference(&half).columns());
        assert_eq!(columns.len(), n);
        columns
    }

    /// Test 3: the peaks of a signal, in two calls, give the columns, the
    /// column frames and the scale of the signal's overview.  A new lane
    /// has no column.
    #[test]
    fn a_lane_overview_takes_peak_columns() {
        let new = LaneOverview::new();
        let wave = new.wave(u64::MAX);
        assert_eq!(wave.columns, []);
        assert_eq!((wave.scale, wave.frames), (1.0, 0), "a new lane");
        let signal = noise(11, 2 * 256 * 9);
        let reference = reference(&signal);
        assert_eq!(reference.columns().len(), 9);
        let mut lane = LaneOverview::new();
        lane.put_columns(&reference.columns()[..4]);
        lane.put_columns(&reference.columns()[4..]);
        let wave = lane.wave(u64::MAX);
        assert_eq!(wave.columns, reference.columns());
        assert_eq!(wave.column_frames, 256);
        assert_eq!(wave.scale, reference.scale());
        assert_ne!(wave.scale, 1.0, "the signal has a scale of its own");
        assert_eq!(wave.frames, 9 * 256);
    }

    /// Test 4 (test 12a of M2): the wave ends at the smaller of the
    /// caller's frames and the frames of the columns.
    #[test]
    fn the_wave_of_a_lane_overview_ends_at_the_smaller_of_two_frames() {
        let mut lane = LaneOverview::new();
        lane.put_columns(&peaks_of(3, 8));
        assert_eq!(lane.wave(1_000).frames, 1_000);
        assert_eq!(lane.wave(3_000).frames, 2_048);
        assert_eq!(lane.wave(u64::MAX).frames, 2_048);
    }

    /// Test 5: the last `stored` gives a column of fewer than 256 frames.
    /// The lane takes it as a whole column, and the caller's frames end
    /// the wave: 3 whole columns and 100 frames.
    #[test]
    fn the_short_last_column_draws_to_the_stored_frames() {
        let columns = distinct(4);
        let mut lane = LaneOverview::new();
        lane.put_columns(&columns[..3]);
        lane.put_columns(&columns[3..]);
        let wave = lane.wave(868);
        assert_eq!(wave.columns.len(), 4);
        assert_eq!(wave.frames, 868);
        let pixels = pixels_of(&wave, 868, 868);
        assert_eq!(pixels.len(), 868);
        assert_eq!(pixels[867], (867, low(3), high(3)));
        assert_eq!(pixels[767], (767, low(2), high(2)), "the last whole column");
    }

    /// Test 6: the scale follows the loudest column, at each call.
    #[test]
    fn the_scale_of_a_lane_overview_follows_the_loudest_column() {
        let mut lane = LaneOverview::new();
        lane.put_columns(&[(-0.5, 0.25), (-0.125, 0.5)]);
        assert_eq!(lane.wave(u64::MAX).scale, 2.0);
        lane.put_columns(&[(-1.0, 0.5)]);
        assert_eq!(lane.wave(u64::MAX).scale, 1.0);
    }

    /// Test 6b: after a join.  4,097 whole columns, then one short column
    /// of 100 frames, are 1,048,932 stored frames.  The short column
    /// completes a joined column.
    #[test]
    fn the_short_last_column_after_a_join_completes_a_joined_column() {
        let stored = 4_097 * 256 + 100;
        assert_eq!(stored, 1_048_932);
        let mut lane = LaneOverview::new();
        let whole: Vec<(f32, f32)> = (0..4_097)
            .map(|i| (-((i % 7 + 1) as f32) / 100.0, (i % 5 + 1) as f32 / 100.0))
            .collect();
        lane.put_columns(&whole);
        assert_eq!(lane.wave(u64::MAX).columns.len(), 2_048, "one waits");
        lane.put_columns(&[(-0.25, 0.75)]);
        let wave = lane.wave(stored);
        assert_eq!(wave.columns.len(), 2_049);
        assert_eq!(wave.column_frames, 512);
        assert_eq!(wave.frames, stored);
        assert_eq!(wave.columns[2_048].1, 0.75, "the short column is in it");
        let pixels = pixels_of(&wave, stored, 1_000);
        assert_eq!(pixels.len(), 1_000);
        assert_eq!(pixels[999].2, 0.75);
    }

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    fn stem_names() -> Vec<String> {
        names(&stem_protocol::STEMS)
    }

    /// For each stem of `STEMS`, `n` columns of its own values, from `seed`.
    fn stem_peaks(seed: u32, n: usize) -> Vec<Vec<(f32, f32)>> {
        (0..6).map(|stem| peaks_of(seed + stem, n)).collect()
    }

    /// The columns `lists` as the peaks of a reply.
    fn columns(lists: &[Vec<(f32, f32)>]) -> stem_protocol::Peaks {
        stem_protocol::Peaks::Columns(Vec::from(lists))
    }

    /// The peaks of a reply with no `peaks` field.
    fn no_field() -> stem_protocol::Peaks {
        stem_protocol::Peaks::Unusable(stem_protocol::Peaks::NO_FIELD.into())
    }

    /// Gives `stems` the lists `lists` of the stems `names`, as a reply in
    /// the middle of a song whose frames the columns fit.
    fn put(
        stems: &mut StemOverviews,
        names: impl IntoIterator<Item = impl AsRef<str>>,
        lists: &[Vec<(f32, f32)>],
    ) {
        let frames = (stems.columns + lists.first().map_or(0, Vec::len)) * 256;
        let took = stems.take(names, frames, usize::MAX, &columns(lists));
        assert!(!matches!(took, Took::Suspended(_)), "{took:?}");
    }

    fn columns_of(stems: &StemOverviews) -> Vec<Vec<(f32, f32)>> {
        stem_protocol::STEMS
            .iter()
            .map(|name| {
                let wave = stems.wave_of(name, u64::MAX);
                wave.map_or(Vec::new(), |wave| Vec::from(wave.columns))
            })
            .collect()
    }

    /// Test 6c: each stem takes the lists of its own name, in each order
    /// of the names.  A name that `STEMS` lacks, and empty peaks, change
    /// no lane.
    #[test]
    fn the_stem_overviews_give_each_list_to_the_stem_of_its_name() {
        let (first, second) = (stem_peaks(20, 3), stem_peaks(40, 2));
        let joined: Vec<Vec<(f32, f32)>> = first
            .iter()
            .zip(&second)
            .map(|(a, b)| a.iter().chain(b).copied().collect())
            .collect();
        assert_ne!(joined[0], joined[1], "each stem has its own values");
        let mut stems = StemOverviews::new();
        put(&mut stems, stem_names(), &first);
        assert_eq!(columns_of(&stems), first);
        put(&mut stems, stem_names(), &second);
        assert_eq!(columns_of(&stems), joined);

        // The names in the reverse order: list `k` is of the stem `5 - k`.
        let reversed = |lists: &[Vec<(f32, f32)>]| lists.iter().rev().cloned().collect::<Vec<_>>();
        let back: Vec<String> = stem_names().into_iter().rev().collect();
        let mut stems = StemOverviews::new();
        put(&mut stems, &back, &reversed(&first));
        put(&mut stems, &back, &reversed(&second));
        assert_eq!(columns_of(&stems), joined, "by the name, not by the place");

        let mut odd = stem_names();
        odd[2] = "kazoo".into();
        put(&mut stems, &odd, &stem_peaks(60, 1));
        let other = columns_of(&stems)[2].clone();
        assert_eq!(other, joined[2], "a name that STEMS lacks");
        assert_eq!(
            columns_of(&stems)[1].len(),
            6,
            "each other stem has its list"
        );

        let before = columns_of(&stems);
        put(&mut stems, stem_names(), &[]);
        assert_eq!(columns_of(&stems), before, "empty peaks");
    }

    /// Test 6d of M4, and test 2 of M5: the wave of a stem, by its name,
    /// has the columns of that stem.  It ends at the smaller of the
    /// caller's frames and the frames of the columns.  A name that `STEMS`
    /// lacks has no wave.
    #[test]
    fn the_wave_of_a_name_is_the_wave_of_its_stem() {
        let mut stems = StemOverviews::new();
        let peaks = stem_peaks(70, 2);
        put(&mut stems, stem_names(), &peaks);
        assert_ne!(peaks[0], peaks[1], "each stem has its own values");
        let frames_of = |name: &str, frames: u64| stems.wave_of(name, frames).map(|w| w.frames);
        for (stem, name) in stem_protocol::STEMS.iter().enumerate() {
            let columns = stems.wave_of(name, u64::MAX).map(|wave| wave.columns);
            assert_eq!(columns, Some(&peaks[stem][..]), "{name}");
            assert_eq!(frames_of(name, 600), Some(512), "{name}");
            assert_eq!(frames_of(name, 300), Some(300), "{name}");
        }
        for name in ["mix", "original", "", "Drums", "drums "] {
            assert_eq!(frames_of(name, 600), None, "{name:?} is no stem");
        }
    }

    /// Test 6e: after `clear`, no stem has a column.
    #[test]
    fn a_clear_removes_each_column_of_the_stems() {
        let mut stems = StemOverviews::new();
        put(&mut stems, stem_names(), &stem_peaks(80, 3));
        stems.clear();
        for name in stem_protocol::STEMS {
            for limit in [0, 600, u64::MAX] {
                let wave = stems.wave_of(name, limit).expect("a stem");
                assert_eq!(wave.columns, [], "{name}");
                assert_eq!((wave.scale, wave.frames), (1.0, 0), "{name}");
            }
        }
    }

    /// The columns and the frames of the wave of each stem of a preview.
    /// A stem with no wave has no entry.
    fn preview_waves(preview: &StemPreview) -> Vec<(Vec<(f32, f32)>, u64)> {
        stem_protocol::STEMS
            .iter()
            .filter_map(|name| preview.wave_of(name))
            .map(|wave| (Vec::from(wave.columns), wave.frames))
            .collect()
    }

    /// `columns` with `frames` for each stem.
    fn waves_to(columns: &[Vec<(f32, f32)>], frames: u64) -> Vec<(Vec<(f32, f32)>, u64)> {
        columns.iter().map(|c| (c.clone(), frames)).collect()
    }

    /// Test 10: each `stored` gives each stem its own columns, and the
    /// stored frames.  The stored frames never go down, and never pass the
    /// song's frames.
    #[test]
    fn a_preview_takes_the_peaks_and_the_frames_of_each_stored() {
        let (first, second) = (stem_peaks(100, 1), stem_peaks(120, 1));
        let joined: Vec<Vec<(f32, f32)>> = first
            .iter()
            .zip(&second)
            .map(|(a, b)| a.iter().chain(b).copied().collect())
            .collect();
        assert_ne!(joined[0], joined[1], "each stem has its own values");
        let mut preview = StemPreview::new(2_000);
        assert_eq!(preview.frames(), 2_000);
        let none = vec![Vec::new(); 6];
        preview.stored(300, 2_000, stem_names(), &columns(&first));
        assert_eq!(preview_waves(&preview), waves_to(&first, 256));
        assert_eq!(preview.span().filled, 300);
        preview.stored(600, 2_000, stem_names(), &columns(&second));
        assert_eq!(preview_waves(&preview), waves_to(&joined, 512));
        assert_eq!(preview.span().filled, 600);
        preview.stored(520, 2_000, stem_names(), &columns(&none));
        assert_eq!(preview.span().filled, 600, "a stored of fewer frames");
        assert_eq!(preview_waves(&preview), waves_to(&joined, 512));
        assert_eq!(preview.suspended(), None, "each reply fits so far");
        // No column for 5,000 frames does not fit, so this reply also
        // suspends the lanes.  The stored frames rise.
        preview.stored(5_000, 5_000, stem_names(), &columns(&none));
        assert_eq!(preview.span().filled, 2_000, "at most the song's frames");
        assert!(preview.suspended().is_some());
        assert!(
            preview.line().starts_with("the stem lanes at 2000 stored"),
            "the stored frames of the line: {}",
            preview.line()
        );
    }

    /// Test 11: the picker gives each stem its own wave, by its name, to
    /// the stored frames.  A name that is not a stem has none.  The short
    /// last column draws to the song's end only.
    #[test]
    fn the_picker_of_a_preview_gives_the_wave_of_each_stem_by_its_name() {
        let peaks = stem_peaks(140, 4);
        let mut preview = StemPreview::new(868);
        preview.stored(868, 868, stem_names(), &columns(&peaks));
        for (stem, name) in stem_protocol::STEMS.iter().enumerate() {
            let wave = preview.wave_of(name);
            assert_eq!(
                wave.map(|wave| wave.columns),
                Some(&peaks[stem][..]),
                "{name}"
            );
            assert_eq!(wave.map(|wave| wave.frames), Some(868), "{name}");
            assert_eq!(wave.map(|wave| wave.column_frames), Some(256), "{name}");
        }
        for name in ["mix", "original", ""] {
            assert!(preview.wave_of(name).is_none(), "{name:?} is no stem");
        }
        // Before the end, a lane has only whole columns, so its wave ends
        // at the frames of its columns.
        let first: Vec<Vec<(f32, f32)>> = peaks.iter().map(|list| Vec::from(&list[..1])).collect();
        let early = {
            let mut preview = StemPreview::new(868);
            preview.stored(300, 868, stem_names(), &columns(&first));
            preview_waves(&preview)
        };
        assert_eq!(early, waves_to(&first, 256), "the frames of the columns");
    }

    /// Test 12: the fill ends at the stored frames, and the band goes from
    /// there to the song's end.
    #[test]
    fn the_span_of_a_preview_fills_to_the_stored_frames() {
        let mut preview = StemPreview::new(2_000);
        let span = |filled: u64, band: Option<Range<u64>>| LaneSpan { filled, band };
        assert_eq!(preview.span(), span(0, Some(0..2_000)), "a new preview");
        preview.stored(600, 2_000, stem_names(), &no_field());
        assert_eq!(preview.span(), span(600, Some(600..2_000)));
        preview.stored(2_000, 2_000, stem_names(), &no_field());
        assert_eq!(preview.span(), span(2_000, None), "all frames are stored");
    }

    /// Test 14: the line of a preview is the line of its stems at its
    /// stored frames, with no prefix.
    #[test]
    fn the_log_line_of_a_preview_is_the_line_of_its_stems() {
        let peaks = stem_peaks(180, 2);
        let mut preview = StemPreview::new(2_000);
        let logged = preview.stored(600, 2_000, stem_names(), &columns(&peaks));
        assert_eq!(logged, Some(preview.line()), "the line to log");
        let mut stems = StemOverviews::new();
        put(&mut stems, stem_names(), &peaks);
        assert_eq!(preview.line(), stems.line(600));
        assert!(
            preview.line().starts_with("the stem lanes at 600 stored"),
            "{}",
            preview.line()
        );
    }

    /// Test 6 of `plans/completed/graphs-while-live-peaks-fallback.md`: good
    /// replies in order add their columns.  Unusable peaks suspend the
    /// lanes: each column leaves, and the cause comes one time.  A later
    /// good reply adds nothing, and gives no cause.
    #[test]
    fn unusable_peaks_suspend_the_stem_overviews_for_the_rest_of_the_job() {
        let (first, second) = (stem_peaks(200, 2), stem_peaks(220, 2));
        let mut stems = StemOverviews::new();
        let took = stems.take(stem_names(), 600, 2_000, &columns(&first));
        assert_eq!(took, Took::Columns);
        assert_eq!(stems.line_after(&took, 600), Some(stems.line(600)));
        assert_eq!(columns_of(&stems), first, "the columns of a good reply");
        assert_eq!(stems.suspended(), None);

        let odd = stem_protocol::Peaks::Unusable("an array of peaks has the odd length 3".into());
        let took = stems.take(stem_names(), 900, 2_000, &odd);
        assert_eq!(
            took,
            Took::Suspended("an array of peaks has the odd length 3".into()),
            "the cause, one time"
        );
        assert_eq!(
            stems.line_after(&took, 900).as_deref(),
            Some(
                "the stem graphs are suspended until this job ends: \
                 an array of peaks has the odd length 3"
            )
        );
        assert_eq!(columns_of(&stems), vec![vec![]; 6], "each column leaves");
        assert_eq!(
            stems.suspended(),
            Some("an array of peaks has the odd length 3")
        );

        // The columns of this reply fit 1,100 frames after the first reply.
        let took = stems.take(stem_names(), 1_100, 2_000, &columns(&second));
        assert_eq!(took, Took::Nothing, "a later good reply gives no cause");
        assert_eq!(stems.line_after(&took, 1_100), None, "and no line");
        assert_eq!(columns_of(&stems), vec![vec![]; 6], "and adds no column");
        let took = stems.take(stem_names(), 1_200, 2_000, &no_field());
        assert_eq!(took, Took::Nothing, "later unusable peaks give no cause");
        assert_eq!(
            stems.suspended(),
            Some("an array of peaks has the odd length 3"),
            "the first cause stays"
        );
        for name in stem_protocol::STEMS {
            assert!(stems.wave_of(name, u64::MAX).is_some(), "{name} is a stem");
        }
    }

    /// Finding 1-3 of review round 1 of the peaks fallback follow-up: a
    /// reply at frame 0 with the columns of no stem changes nothing, and
    /// gives no line to log.  The control: a reply with one empty list for each stem
    /// gives the line of the stem lanes.
    #[test]
    fn the_columns_of_no_stem_give_no_line() {
        let mut stems = StemOverviews::new();
        let none: [&str; 0] = [];
        let took = stems.take(none, 0, 2_000, &columns(&[]));
        assert_eq!(took, Took::Nothing, "the columns of no stem");
        assert_eq!(stems.line_after(&took, 0), None, "no line to log");
        assert_eq!(stems.suspended(), None);
        let took = stems.take(stem_names(), 0, 2_000, &columns(&vec![Vec::new(); 6]));
        assert_eq!(took, Took::Columns, "one empty list for each stem");
        assert_eq!(stems.line_after(&took, 0), Some(stems.line(0)));
    }

    /// Test 6: the stored frames of a preview rise with good and with
    /// unusable peaks.  The preview gives the line of the suspended state
    /// one time, and no line of the stem lanes after it.
    #[test]
    fn a_suspended_preview_keeps_its_stored_frames_and_draws_no_column() {
        let peaks = stem_peaks(240, 1);
        let mut preview = StemPreview::new(2_000);
        let line = preview.stored(300, 2_000, stem_names(), &columns(&peaks));
        assert_eq!(line, Some(preview.line()), "the line of the stem lanes");
        assert_eq!(preview.suspended(), None);
        let line = preview.stored(600, 2_000, stem_names(), &no_field());
        assert_eq!(
            line.as_deref(),
            Some("the stem graphs are suspended until this job ends: no peaks field")
        );
        assert_eq!(preview.suspended(), Some("no peaks field"));
        assert_eq!(preview.span().filled, 600, "the stored frames rise");
        let none: Vec<(Vec<(f32, f32)>, u64)> = vec![(Vec::new(), 0); 6];
        assert_eq!(preview_waves(&preview), none, "no column");
        let line = preview.stored(900, 2_000, stem_names(), &columns(&stem_peaks(260, 2)));
        assert_eq!(line, None, "no line after the suspended line");
        assert_eq!(preview.span().filled, 900, "the stored frames still rise");
        assert_eq!(preview_waves(&preview), none, "no column of a later reply");

        // Test 12: the next job has a new preview, which draws.
        let mut next = StemPreview::new(2_000);
        let line = next.stored(300, 2_000, stem_names(), &columns(&peaks));
        assert_eq!(line, Some(next.line()));
        assert_eq!(next.suspended(), None);
        assert_eq!(preview_waves(&next), waves_to(&peaks, 256));
    }

    /// Finding 3-1 of review round 3 of the peaks fallback follow-up: the
    /// preview gives the song's frames of the reply to the fit rule, and not
    /// its frames so far.  4 columns at 868 of 2,000 frames are one too
    /// many.  With 868 as the song's frames, they fit.
    #[test]
    fn a_preview_gives_the_songs_frames_of_a_reply_to_the_fit_rule() {
        let cause = "the peaks have 4 columns at 868 of 2000 frames, where 3 fit";
        let mut preview = StemPreview::new(2_000);
        let line = preview.stored(868, 2_000, stem_names(), &columns(&stem_peaks(320, 4)));
        assert_eq!(preview.suspended(), Some(cause));
        assert_eq!(line, Some(suspended_line(cause)));
    }

    /// Test 6, the fit rule.  Each case is the replies of one job, as
    /// (frames so far, frames of the song, new columns), and the reply that
    /// suspends the lanes, if one does.
    #[test]
    fn the_columns_of_each_reply_must_fit_its_frames() {
        type Reply = (usize, usize, usize);
        let cases: [(&str, &[Reply], Option<usize>); 12] = [
            (
                "whole columns in the middle of a song",
                &[(600, 2_000, 2), (1_100, 2_000, 2), (1_279, 2_000, 0)],
                None,
            ),
            ("the open column at the end", &[(868, 868, 4)], None),
            (
                "a song of whole columns has no open column",
                &[(768, 768, 3)],
                None,
            ),
            (
                "a capture that grows has no open column at its known frames",
                &[(868, 868, 3), (1_100, 1_100, 1)],
                None,
            ),
            ("too few columns", &[(600, 2_000, 1)], Some(0)),
            ("too many columns", &[(600, 2_000, 3)], Some(0)),
            ("too many columns at the end", &[(868, 868, 5)], Some(0)),
            ("an open column before the end", &[(868, 2_000, 4)], Some(0)),
            (
                "a second segment from frame 0 with columns",
                &[(600, 2_000, 2), (600, 2_000, 2)],
                Some(1),
            ),
            (
                "repeated replies of 0 frames and 0 columns",
                &[(0, 2_000, 0), (0, 2_000, 0), (600, 2_000, 2)],
                None,
            ),
            (
                "an open column too soon in a capture: the next reply before the known frames does not fit",
                &[(868, 868, 4), (1_100, 1_200, 1)],
                Some(1),
            ),
            (
                "an open column too soon in a capture: the rule does not see it at the known frames",
                &[(868, 868, 4), (1_100, 1_100, 1)],
                None,
            ),
        ];
        for (what, replies, suspends_at) in cases {
            let mut stems = StemOverviews::new();
            let mut suspended_at = None;
            for (i, &(frames, len, new)) in replies.iter().enumerate() {
                let took = stems.take(stem_names(), frames, len, &columns(&stem_peaks(300, new)));
                if matches!(took, Took::Suspended(_)) {
                    suspended_at = Some(i);
                }
            }
            assert_eq!(suspended_at, suspends_at, "{what}");
            assert_eq!(stems.suspended().is_some(), suspends_at.is_some(), "{what}");
        }
        // The cause names the counts.
        let mut stems = StemOverviews::new();
        let took = stems.take(stem_names(), 600, 2_000, &columns(&stem_peaks(300, 1)));
        assert_eq!(
            took,
            Took::Suspended("the peaks have 1 columns at 600 of 2000 frames, where 2 fit".into())
        );
        // At the song's frames, the cause names the two counts that fit.
        let mut stems = StemOverviews::new();
        let took = stems.take(stem_names(), 868, 868, &columns(&stem_peaks(300, 5)));
        assert_eq!(
            took,
            Took::Suspended(
                "the peaks have 5 columns at 868 of 868 frames, where 3 or 4 fit".into()
            )
        );
        // A song of whole columns has one count that fits.
        let mut stems = StemOverviews::new();
        let took = stems.take(stem_names(), 768, 768, &columns(&stem_peaks(300, 4)));
        assert_eq!(
            took,
            Took::Suspended("the peaks have 4 columns at 768 of 768 frames, where 3 fit".into())
        );
        // One count serves a reply of fewer stems than 6.
        let mut stems = StemOverviews::new();
        let two = &stem_peaks(300, 2)[..2];
        assert_eq!(
            stems.take(["bass", "drums"], 600, 2_000, &columns(two)),
            Took::Columns
        );
        assert_eq!(
            stems.take(["bass", "drums"], 600, 2_000, &columns(two)),
            Took::Suspended("the peaks have 4 columns at 600 of 2000 frames, where 2 fit".into())
        );
    }

    /// Test 16: the log line of the stem lanes has the stored frames, the
    /// frames of a column, and the columns and the loudest magnitude of
    /// each stem.  A silent stem and a stem with no column have the peak 0.
    /// The line has no prefix (M5).  Test 18 of `xtask/src/e2e/capture.rs`
    /// reads a line of this form: change the two together.
    #[test]
    fn the_log_line_of_the_stem_lanes() {
        assert_eq!(
            StemOverviews::new().line(0),
            "the stem lanes at 0 stored frames have columns of 256 frames: \
             bass 0 (peak 0.000), drums 0 (peak 0.000), other 0 (peak 0.000), \
             vocals 0 (peak 0.000), guitar 0 (peak 0.000), piano 0 (peak 0.000)"
        );
        let peaks = vec![
            vec![(-0.412, 0.2), (-0.1, 0.3)],
            vec![(-0.5, 0.25), (-0.125, 0.731)],
            vec![(0.0, 0.0), (0.0, 0.0)],
            vec![(-0.25, 0.125), (-0.0625, 0.5)],
            vec![(-1.0, 0.5), (-0.5, 0.75)],
            vec![(-0.001, 0.0004), (0.0002, 0.0005)],
        ];
        let mut stems = StemOverviews::new();
        put(&mut stems, stem_names(), &peaks);
        assert_eq!(
            stems.line(600),
            "the stem lanes at 600 stored frames have columns of 256 frames: \
             bass 2 (peak 0.412), drums 2 (peak 0.731), other 2 (peak 0.000), \
             vocals 2 (peak 0.500), guitar 2 (peak 1.000), piano 2 (peak 0.001)"
        );
        // A name that `STEMS` lacks: its stem keeps its count.
        let mut odd = stem_names();
        odd[5] = "kazoo".into();
        put(&mut stems, &odd, &peaks);
        assert_eq!(
            stems.line(1_024),
            "the stem lanes at 1024 stored frames have columns of 256 frames: \
             bass 4 (peak 0.412), drums 4 (peak 0.731), other 4 (peak 0.000), \
             vocals 4 (peak 0.500), guitar 4 (peak 1.000), piano 2 (peak 0.001)"
        );
        // After a join, the line has the frames of a joined column.
        let long = vec![vec![(-0.25, 0.125); 4_097]; 6];
        let mut joined = StemOverviews::new();
        put(&mut joined, stem_names(), &long);
        assert_eq!(
            joined.line(1_048_832),
            "the stem lanes at 1048832 stored frames have columns of 512 frames: \
             bass 2048 (peak 0.250), drums 2048 (peak 0.250), other 2048 (peak 0.250), \
             vocals 2048 (peak 0.250), guitar 2048 (peak 0.250), piano 2048 (peak 0.250)"
        );
    }

    /// Test 7: the largest lane, 4,096 columns of 32,768 frames in 4,096
    /// pixels.  Pixel `x` has column `x`.  The page runs it too, where a
    /// `usize` has 32 bits.
    pub(crate) fn assert_the_largest_lane_gives_each_pixel_its_column() {
        let column = |x: usize| (-((x + 1) as f32) / 4_096.0, (x + 1) as f32 / 8_192.0);
        let columns: Vec<(f32, f32)> = (0..4_096).map(column).collect();
        let frames = 1_u64 << 27;
        let pixels = pixels_of(&wave(&columns, 32_768, frames), frames, 4_096);
        assert_eq!(pixels.len(), 4_096);
        for (x, pixel) in pixels.into_iter().enumerate() {
            let (low, high) = column(x);
            assert_eq!(pixel, (x, low, high), "pixel {x}");
        }
    }

    #[test]
    fn the_largest_lane_gives_each_pixel_its_column() {
        assert_the_largest_lane_gives_each_pixel_its_column();
    }
}

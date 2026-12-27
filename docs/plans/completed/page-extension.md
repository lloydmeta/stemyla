# An extension point for a page that embeds the app

## Purpose

Today a page can only start the app as it is.  After this plan, a page of another crate can add its own controls to the app.  It can read the shown song, encode its stems, and open a song whose stems arrive one at a time.  The app of this repo starts with no extension, and does not change for a person who uses it, with three exceptions.  Each MP3 of the Save menu ends with a short silence (step 4).  The refusal of a wrong output path names "saves/ or encodes/".  A save whose encode starts before the worker listens now waits for the worker.  Before, that save never ended.

## Context and orientation

* `app/src/lib.rs`: `start_web()` makes a `StemApp`, and `eframe` calls its `ui` in each frame.
* `StemApp` holds the shown song (`Shown`), its session in browser storage and its name.  `engine::SharedParams` holds the mutes, the volumes, the loop and the tempo.
* The reader of `app/src/playback.rs` fails a lane for good when its file is missing.
* The Save menu writes a WAV in `saves/`, and `stem-worker` encodes it (`worker/src/web/encode.rs`).  The worker takes only paths in `saves/`.  The MP3 rate is 192 kbit/s.
* `app/src/store.rs` holds the sessions.  Its guards know only their own tab.

Terms:

* Extension: the code of the page that the app calls.
* Copy: a song in browser storage that the extension can give again.  So the browser can remove it.
* Arriving song: a copy of which some stems are not here yet.

## The interface

All types are in `app::extension`.

```rust
/// What a page adds to the app.
pub trait Extension {
    /// The app calls it one time in each frame, in the top bar.
    fn ui(&mut self, ui: &mut egui::Ui, host: &mut Host<'_>);
}

/// `start_web()` starts the app with no extension.
pub fn start_web_with(extension: Box<dyn Extension>);

impl Host<'_> {
    /// The shown song.  `None` with no song, and while a song grows.
    pub fn song(&self) -> Option<SongView<'_>>;
    /// Sets the mix of the shown song, and the tempo of the page with it.
    /// A lane that `mix` does not name stays.
    pub fn set_mix(&mut self, mix: &Mix);
    /// `None` until the probe of the encoder ends.
    pub fn encodes_aac(&self) -> Option<bool>;
    /// Encodes one lane of the shown song into `encodes/<name>`, and gives
    /// that path.  The caller removes the file.  The call takes the lane, so
    /// the encode goes on when another song opens.  A decoded MP3 starts
    /// `MP3_DELAY` frames late, and holds each frame of the lane after that.
    pub fn encode(&mut self, lane: usize, format: LaneFormat, name: &str)
        -> impl Future<Output = Result<String, String>> + 'static + use<>;
    /// The songs in browser storage.  `None` until the page has read them.
    /// The page reads them again after `open_copy` and `trim_copies`.
    pub fn kept(&self) -> Option<Vec<KeptSong<'_>>>;
    /// `Err` if the song is not in browser storage any more.
    pub fn open_kept(&mut self, id: &str)
        -> impl Future<Output = Result<(), String>> + 'static + use<>;
    /// Opens a song whose stems are not here yet.  Its lanes draw at once.
    pub fn open_copy(&mut self, copy: NewCopy)
        -> impl Future<Output = Result<String, String>> + 'static + use<>;
    /// Gives the file of one stem of the copy `id`.
    pub fn give_stem(&mut self, id: &str, stem: &str, file: web_sys::Blob)
        -> impl Future<Output = Result<(), String>> + 'static + use<>;
    /// Removes copies, the least recently used first, until they fit in `bytes`.
    /// A copy that the person separated stays.
    pub fn trim_copies(&mut self, bytes: u64)
        -> impl Future<Output = ()> + 'static + use<>;
}

pub struct SongView<'a> {
    /// A new number after each load that resets the mix, also of the same
    /// song.  A stem that arrives keeps the number and the mix.
    pub load: u64,
    /// Its session in browser storage.
    pub id: Option<&'a str>,
    /// The key that `NewCopy` gave, for a copy.
    pub copy_of: Option<&'a str>,
    pub title: &'a str,
    pub sample_rate: u32,
    pub frames: usize,
    pub lanes: Vec<LaneView<'a>>,
    pub mix: Mix,
}
/// `here` is false for a stem that did not arrive.
pub struct LaneView<'a> { pub name: &'a str, pub peaks: &'a [(f32, f32)], pub here: bool }
pub struct Mix { pub tempo: f32, pub looped: Option<(u64, u64)>, pub lanes: Vec<LaneMix> }
pub struct LaneMix { pub name: String, pub volume: f32, pub muted: bool }
/// The frames of silence at the start of a decoded MP3 of the app.
pub const MP3_DELAY: usize = 1_057;
pub enum LaneFormat { Flac, Aac, Mp3 { kbps: u32 } }
pub struct KeptSong<'a> { pub id: &'a str, pub copy_of: Option<&'a str> }
pub struct NewCopy { pub key: String, pub title: String, pub frames: usize, pub stems: Vec<CopyStem> }
/// `extension` is that of the file, such as `flac`.  `peaks` has one column
/// or more: the app fits them to the columns of `frames`.
pub struct CopyStem { pub name: String, pub extension: String, pub peaks: Vec<(f32, f32)> }
```

Rules:

* One trait method, and no event.  The app draws a frame after each change, so the extension compares the title and the mix with those of its last frame.
* `load` tells a reset of the mix from a change by the person.
* A call takes what it needs from the app at once.  So one frame can call `encode` for each stem.
* The encodes run one at a time, in the order of the calls.  An MP3 holds about 3.5 times its file in the memory of the worker (TD-59).
* An encode holds only its own lane, until the WAV of the lane is written.  So a song in memory frees its other lanes when another song opens (MEM-4).
* `encode` replaces a file with the same name.  A failure of the stem worker removes the file.  An earlier failure leaves an older file with that name.  Two tabs need names of their own.
* The work goes on from the messages of the workers and not from a frame.  A hidden tab draws no frame.
* Each future ends.  Each but that of `trim_copies` gives `Err` when its work stops, such as at a stop of the worker or at a reset.
* A reset is a delete of all data, or "Refresh app files and reload".
* `open_copy`, `open_kept` and `give_stem` refuse during a capture and during a reset.  `encode` refuses during a reset.  `trim_copies` then does nothing.
* `open_copy` and `open_kept` also refuse while another stored song opens.  They give `Err` when a newer open replaces them, also an open of files.
* `Extension`, `Host::song` and `Host::set_mix` compile on each target.  The other methods compile for wasm32 only.

## Plan of work

Each step is a commit, and each new test fails first.  The steps are not milestones, and one agent does them on one branch.  So the plan has no "How the work runs" and no "Decisions for the maintainer" (`docs/plans/PLANS.md`).

1. The lint rule of MEM-1 on JS arrays takes each member with a dependency on `js-sys` that is not optional.  The list `MEM1_JS_CRATES` goes.  Acceptance: the test of the rule fails for a crate with `js-sys` and with no JS path in its `clippy.toml`.
2. `xtask e2e` takes `--chrome-arg`, as `web-test` does.  A given `--disable-features` and that of the capture scenario become one switch with both names, since Chrome reads only one.  So do a given `--enable-features` and that of `--swiftshader`.  Acceptance: a native test of the arguments.
3. The extension point and what it reads: `ui`, `song`, `set_mix`, `kept` and `open_kept`.  Acceptance, with a fake extension:
   * Native tests hold the peaks, the mix, a later change of it and `set_mix`.
   * Browser tests hold the title, a later change of it, and `kept`, also before the list is read.  They hold `open_kept` too, with a session that is gone.
   * The classic drums on a song give a new `load`.
   * With no extension, the tests of today pass with no change, and the page writes the same files to browser storage.
4. `encode`, the field `kbps` of the message `mp3`, and the output folder `encodes/` (PROTO-1).
   * The page, the worker and the scripts of `xtask e2e` change together.  The page makes the folder.  The worker still refuses each other output, such as one in `sessions/`.
   * The page writes the WAV of the lane in a loop of its own, since `step_save` runs in a frame.
   * The MP3 encoder gets `MP3_DELAY` frames of silence after the last sample.  The Save menu gets them too.
   * Acceptance: a browser test encodes a lane as FLAC and as MP3 at 256 kbit/s, and reads the rate in the frame header.  The Save menu still gives 192 kbit/s.
   * A decoded MP3 has each source frame after the shift, for a signal that sounds until its last frame, at both bitrates.  One length is a whole number of MP3 frames.
   * Six calls in one frame give six files, also after another song opens, and with no frame after the calls.
   * A refused name, a worker that stops and a delete of all data each give `Err`.
   * TD-59 gets the number for 256 kbit/s.
5. An arriving song: `open_copy` and `give_stem`.
   * The session has its `file` lines and the overviews from the given peaks.  The format of `meta` does not change, since an old build removes a line that it does not know.
   * `open_copy` writes the key and the frames one time, to a small file of their own in the session.  The last use is a second small file, only for a copy.
   * The number of columns depends on the exact frames.  So a native test fits 4,096 columns of 9,998,336 frames to 9,999,393 frames, which have 4,095.
   * A new `LaneAudio::Arriving` holds only the overview.  Its lane draws, and plays silence.
   * `give_stem` writes the file into `src/`, only if the session folder is there, and holds the session as a save does.  So a "Forget" waits for it, and it cannot bring a removed folder back.
   * A new request of the decode worker decodes one source to a given number of frames (PROTO-1).  Then the lane plays from its file.
   * The load after a stem carries the playhead, the play state and the loop as `Carried` does today.  New code also carries the volumes, the mutes and the solos, by the name of the lane.
   * The shown song protects its session also when no stem is here.
   * While a stem is missing, the controls that read each lane are off, as for a growing song.
   * After the last stem, the page writes the mix file and the overview of the mix with the calls of today.  Then the session opens as any other.
   * Acceptance, in a browser with a fake extension: the lanes draw before the first stem.  The song plays with two of six stems, and a third stem arrives during the play.  The position, the play state, the loop and `load` stay.  So do a muted lane, a solo, a volume that is not 1 and a tempo that is not 100 %.
   * A song above the limit of the memory path does the same.  A rewind after the last stem plays each lane from frame 0.
   * A reload with three stems shows three as missing.  A "Forget" and a delete of all data during a `give_stem` leave no folder of the song.
6. `trim_copies`.  A pure function chooses the copies, from their last use, their bytes and whether they are in use.  Each open of a copy writes its last use.  A page holds a shared Web Lock for the session that it shows, and the trim skips a session whose lock is held.  Acceptance:
   * A native test holds the order and the budget.
   * A session with no key is never a candidate.  Tests hold a session of today, a crash in the middle of `open_copy`, and a key file that is empty or damaged.
   * Browser tests show that these stay: the shown song, a song that opens or separates, and a copy with a stem on its way.  A song with a held lock and a song with no key stay too.
7. A decision record (proposed), `docs/ARCHITECTURE.md`, and the invariants if a step changes them.

## Validation and acceptance

* `cargo run -p xtask -- check --tier push`.
* `cargo run -p xtask -- web-test` in Chrome.
* `e2e smoke`, `e2e save` and `e2e decode` in Chrome.
* The tests of today pass with no change of their expected values, with two exceptions.  An MP3 is longer by the silence at its end.  The refusal of a wrong output path names "saves/ or encodes/".

## Idempotence and recovery

Each step is a commit, and a revert undoes it.  A song that a person keeps today has no key, so no step removes it.

## Progress

* [x] 2026-12-26: this plan.
* [x] 2026-12-26: step 1.  `a_crate_with_js_sys_and_no_js_path_is_a_problem` first failed with the old list: 0 problems, not 2.
* [x] 2026-12-26: step 2.  `a_chrome_arg_reaches_chrome_with_one_disable_features` first failed with two `--disable-features` switches.
* [x] 2026-12-26: step 3.  The tests of `app/tests/extension.rs` and `app/src/extension_tests.rs` first failed with a host that saw nothing.
* [x] 2026-12-26: step 4.  Each new test first failed, with an `encode` that refused all calls, and with a worker and a protocol of before.  In Chrome, an MP3 of 60 s at 256 kbit/s held 3.37 times its size (TD-59).
* [x] 2026-12-26: the refusal of a stored encode names its `out`.  Before, `an_error_of_another_save_ends_no_encode_of_the_extension` failed: an `error` of a save ended the encode of the extension.
* [x] 2026-12-26: `the_real_stem_worker_encodes_a_lane` joins `Host::encode` with the stem worker of the built page.  With a page that asked for 192 kbit/s, it failed at the rate in the frame header.
* [x] 2026-12-26: step 5.  The tests of `app/src/copy_tests.rs` first failed with an `open_copy` and a `give_stem` that did nothing.  The native tests of `app/src/copies.rs`, `decoder` and `protocol` first failed with stubs.
* [x] 2026-12-26: step 6.  The tests of `app/src/trim_tests.rs` first failed twice: with a trim that removed nothing, and with a trim that checked no key, no use and no lock.
* [x] 2026-12-26: step 7.  Decision 0038 is `proposed`.  No step changed the text of a rule.  Step 1 changed what enforces MEM-1, and the list of tests of PROTO-1 grew.
* [x] 2026-12-26: the whole `web-test`, and `e2e smoke`, `e2e decode` and `e2e save`, pass in Chrome on the M2 Pro after step 6.
* [x] 2026-12-27: the review rounds.  Their log is `docs/reviews/page-extension.md`.
  * [x] 2026-12-26: the fixes of round 1.  Each new test of a behaviour failed on an assert before its fix.
  * [x] 2026-12-27: the fixes of round 2.  Each new test of a behaviour failed on an assert before its fix.
  * [x] 2026-12-27: the fixes of round 3.  The new test of the rename failed on an assert before its fix.
  * [x] 2026-12-27: the fix of round 4, one should-fix on VERIFY-1.  Three nits stay (4-2, 4-3, 4-4).
  * [x] 2026-12-27: round 5, the last one, had no finding.
* [x] 2026-12-27: the perf gate passed in Chrome on the M2 Pro, on the code of 62cfac8.  The lower quartile of a chunk was 3.43 s, as the baseline.

## Surprises and discoveries

* 2026-12-26: `engine` decodes an MP3 of `rusty_mp3` 1.0.0 with a start that is 1,057 frames late (24 ms at 44.1 kHz).  The MP3 loses up to 1,057 frames at its end.  A noise that sounds until its last frame showed it, at 44.1 and 48 kHz and at 192 and 256 kbit/s.  With 1,057 frames of silence after the last sample, no length lost a frame.  The file grew by one MP3 frame at most.
* 2026-12-26: no script of `xtask e2e` writes an `mp3` message by hand, so step 4 changes none.
* 2026-12-26: Chrome frees a Web Lock some time after its release.  A test that asked for the lock at once did not get it.  The trim then keeps the copy, so the error is on the safe side.

## Decision log

* 2026-12-26, agent: the extension reads the song in each frame, with no event.  Reason: the app already draws after each change, and a second path for changes could miss one.
* 2026-12-26, agent: a copy is a session of source files, and a stem plays when it is whole.  Reason: a complete copy then opens, saves and reloads with the code of today.  The cost is 8 bytes for each frame and lane, as for each song of several files.
* 2026-12-26, agent: an encode of the extension does not share the slot of the Save menu.  Reason: that save stops when another song opens, and an encode of six stems takes minutes.
* 2026-12-26, agent: the Save menu gets the silence at the end of an MP3 too.  Reason: its files lose the same frames, and one encoder with one behaviour is simpler.
* 2026-12-26, agent: the key and the last use of a copy are not in `meta`.  Reason: a write of `meta` on each open can race with another tab, whose lock is its own.
* 2026-12-26, agent: a Web Lock protects a song that another tab plays.  Reason: the trim is automatic, and a removed file makes the lanes of that tab silent.
* 2026-12-26, agent: each future of `Host` has `+ use<>` in its type.  Reason: in edition 2024, the type without it keeps the borrow of the call.  Then one frame cannot call `encode` for each stem.
* 2026-12-26, agent: `open_kept` also refuses while another stored song opens, and gives `Err` when a newer open replaces it.  Reason: the Storage menu opens one song at a time, and the song of an older open does not show.
* 2026-12-26, agent: `StemApp::with_extension` gives the extension to the app.  Reason: a native test has no `start_web_with`.
* 2026-12-26, agent: `stem-protocol` has `MP3_DELAY`, the folder names and the test of a file name.  Reason: it is the one crate that the page and the worker share (LAYER-1).
* 2026-12-26, agent: the message `mp3` with no `kbps`, or with one that is not a whole number from 1 to 320, is refused.  Reason: a default would hide a page and a worker that differ.  `encode` refuses the same numbers first.
* 2026-12-26, agent: the page keeps an encode that ends in `encodes/` until the extension removes it.  A reload leaves the file.  Reason: the page cannot know when the extension has read it.
* 2026-12-26, agent: an `error` of a stored encode has its `out` as `path`, and one with no `path` never ends an encode of the extension.  Reason: an `error` of a save of the memory path has the same kind.  `error` stays, and not `failed`, since `failed` says that the worker removed the files.
* 2026-12-26, agent: a browser test starts the workers of the built page from `app/dist`.  CI builds the page before `web-test`.  Reason: the test runner serves the folder of the crate, and the page of an `e2e` scenario has no extension.  The test fails, and does not skip, when the page is not built.
* 2026-12-26, agent: a new stem of a copy resets no control, so the load also carries "Chipmunk".  Reason: a load makes new controls, and the plan did not name this one.
* 2026-12-26, agent: a stem is here when its session file has all the frames, and no file records it.  Reason: a part file moves onto its name when it is whole, so a second record could only differ.
* 2026-12-26, agent: the last request of a copy makes the overview of each stem again, from the files.  Reason: one request gives them all with that of the mix, and a damaged overview from the start gets its repair.
* 2026-12-26, agent: a copy whose mix file cannot be written, such as for a full disk, still plays each stem.  Each control is on, and the next open completes the session.  Reason: the stems are there.
* 2026-12-26, agent: an `open_copy` that ends with `Err` removes its session, also when a newer open replaced it.  Reason: the caller has no id for it.  The exception is a reset that keeps the songs: it can keep the session too.
* 2026-12-26, agent: a `give_stem` of a stem that is here gives `Ok` and writes nothing.  It puts the stem into the shown song if that song still shows it as missing.  Reason: the extension reads `here`, and can only answer it with the stem.
* 2026-12-26, agent: with no Web Locks, the trim removes nothing.  Reason: the page cannot see that another tab shows a copy, and a copy that stays costs only space.
* 2026-12-26, agent: the lock follows each use of a copy by the page, not only the shown song.  Reason: a separation, an encode or a stem on its way can go on after another song opens.
* 2026-12-26, agent: a page releases the lock in a frame or at its own trim.  Reason: one place decides, and a hidden tab only keeps a copy longer.  A capture releases none, since the song before it can show again.
* 2026-12-26, agent: a copy with no last use, or with a damaged one, counts from the start of its session.  Reason: its id has that time.
* 2026-12-26, agent: a stop in the middle of `open_copy` leaves a small folder with no `meta`, which no list shows and no trim removes.  Reason: in doubt, a session stays.  The delete of all data removes it.
* 2026-12-26, agent: the trim keeps a copy whose `meta` has `stem` lines, or whose `meta` cannot be read.  Reason: the person made these stems with a separation, and the extension cannot give them again.  The cost is that the copies can hold more than the budget.
* 2026-12-27, agent: an encode of the Save menu also waits until the worker listens.  Reason: the fix is the same held list as that of the extension.

## Outcomes and retrospective

* The extension point is in, with each method of "The interface".  The app of this repo starts with no extension.
* Checks: `check --tier push` passed at 62cfac8.  `web-test` passed in Chrome, with 527 tests in `app`.
* Not checked: Safari has not run the new browser tests, and the perf gate has not run in Safari.  The macOS job of the CI is the first run of these tests there.  No test uses two real tabs, a hidden tab or a reload of the page.  A Web Lock of the test stands in for the other tab.
* The five review rounds found two blockers.  An encode was lost when it started before the worker listened.  The trim could remove a copy whose separation had just ended.
* The lesson: the hard part of the trim was the list of the uses of a copy.  A full list of these uses before the first code of step 6 can save a round.
* The maintainer accepted decision 0038 on 2026-12-27.  Open: TD-132 and TD-133 hold two older faults that the rounds found.

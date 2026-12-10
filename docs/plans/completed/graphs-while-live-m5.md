# Waveforms while a capture grows, M5: a normal separation shows the waveforms of its stems while it runs

## Purpose

M5 of `docs/plans/completed/graphs-while-live.md`.  Today, "Separate 6 stems" shows nothing of the stems until the separation ends.  After M5, the page shows one preview lane for each stem under the song's lanes while the separation runs.  Each preview lane draws the waveform of its stem as each part is stored.  The preview lanes show waveforms only: the stems do not play, and have no mute, solo or save, before the end.  The end of a separation is as today.  M5 first repairs three choices of M4.

## Context and orientation

Terms:

* Growing song, live edge, playable edge, overview, peaks: as the parent plan defines them.
* Link: `app::listen::growing::Link`, the state of a growing song.  It is wasm32 only.
* Job: `SeparationJob` (`app/src/lib.rs`), the record of the separation that runs, in `StemApp::separating`.
* Storage path: the worker writes the stems to files, and sends `stored` replies with peaks.
* Memory path: the worker sends each part of the stems to the page in a `segment` reply, as a left and a right `Float32Array` for each stem.
* Sink: where the separator gives the peaks of one posted job.
* Preview: the new state of this milestone, `listen::StemPreview`.
* Preview lane: one lane of the preview, for one stem.

The state at `33d93e1`:

* `app/src/listen.rs` (native): `LaneOverview` (`put` of interleaved stereo, `put_columns`, `wave(frames)`), `StemOverviews` (`put(stems, peaks)` by name, `wave(stem, frames)` by index, `clear`, `line(frames)`), `LaneWave`, `LaneSpan`, `lane_span`, `wave_pixels` and `paint_growing_lane(painter, rect, view, span, wave, color)`.
* `StemOverviews::line` starts with "listen:".  It makes the peak of each stem with a fold of the lane's columns.  `StemOverviews::put` finds a stem by its name with its own search.
* `engine::overview::GrowingOverview` keeps `loudest`, the largest magnitude of its columns, for `scale()`.  It has no accessor.
* `Link::stem_wave(stem, f)` limits the wave to the ready count (`params.ready()`).  The lane's fill and the seek limit end at the playable edge.  While the song grows, the playable edge is the ready count rounded down to a block of 32,768 frames (`engine::source::playable_edge`).
* `StemApp::growing_wave_of(lane, f)` (`app/src/lib.rs`, wasm32 logic) finds a stem by its name with a third search, and reads only the link.
* `app/src/separator.rs`: `Posted::Memory` and `Posted::Storage(StoredSoFar, Option<Rc<Link>>)`, oldest first in `separations`.  Each reply belongs to the front job.  The `Reply::Stored` arm of `onmessage` gives the peaks to the link of the front job, and drops them with no link.  The `Reply::Segment` arm calls `place_stems`, which copies each side into the song-length stems of `Assembly` through a closure `|ld, rd|`.
* `Separator::separate(mix, session)` posts a job of the open song.  `StemApp::post_separation` and `StemApp::memory_input_read` call it.
* `StemApp::separating: Option<SeparationJob>` is a wasm32 field.  `SeparationJob` and `StemApp::separation_job()` are native.  `job.serial` is the `song_serial` of the job's song.  `open_song` adds 1 to `song_serial`, and the job goes on for the song that left.
* The job leaves `separating` at each end: `done` (`apply_separated`, `separation_stored`), an error of `separate`, `unstored` (`separation_unstored`, which can post the song again on the memory path), a stop of the worker (`Event::Stopped`), and the reset (`stop_separation`).  The page has no button that cancels a separation.  So "a cancel" in this plan is the reset's stop.
* `StemApp::lanes_view` draws each lane of `self.lanes`.  It gives a growing song's lanes to `paint_growing_lane`.
* `xtask/src/e2e.rs`, `separate`: drops a clip of 2 s (88,200 frames) and the model, and clicks "Separate 6 stems", at `chunk=16384&overlap=1`.  The clip separates on the storage path.  `xtask/src/e2e/capture.rs` has `stem_waves_of(line)` and `stem_waves_ok(line)`, which read the line of the stem lanes.
* `docs/ARCHITECTURE.md` ("A growing song") says "The ready count can pass the playable edge, so a stem's waveform can end inside the band."

## Plan of work

Each new test fails first, on an assert.  Write the test against a body that compiles and gives a wrong value.  Record the failed assert of each test in Progress.  A test that passes at once gets a mutant by hand: break the code, see the failed assert, restore, and record it.  Run `cargo run -p xtask -- check --tier commit` before each commit, and sign each commit.  Each step is one commit.

The design is the smallest that the parent plan allows.  It adds one native type (`StemPreview`), one field of the job, one sink for each posted job, one accessor of `engine`, and one more loop in `lanes_view`.  It adds no module, no crate, no wire field and no change of a worker.

### Step 1: two repairs of M4 (`engine/src/overview.rs`, `app/src/listen.rs`, `app/src/listen/growing.rs`, `app/src/lib.rs`)

* `GrowingOverview::loudest() -> f32`: the largest magnitude of the columns that went in, which `scale()` uses.  It is 0 for no column.
* `LaneOverview::loudest()` gives it.  `StemOverviews::line` uses it, and the fold in `app` leaves.
* `StemOverviews::wave_of(name, frames) -> Option<LaneWave>`: the wave of the stem with the name `name`.  `None` for a name that `STEMS` lacks.  One private function finds the index of a name.  `put` and `wave_of` use it.
* `Link::stem_wave` takes the name, and calls `wave_of`.  `growing_wave_of` gives it the lane's name, with no search of its own.  A name that is not a stem gets `None`.
* `StemOverviews::wave(stem, frames)` by index leaves if it has no caller.  Its tests move to `wave_of`.

Tests:

1. `engine`: `loudest()` is 0 for a new value.  After columns with the magnitudes 0.25 and 0.5 it is 0.5.  After a join it keeps 0.5.  It fails first with a body that gives 1.
2. `app/src/listen.rs`: `wave_of("drums", ..)` gives the wave of the drums' own columns; `wave_of("mix", ..)` and `wave_of("", ..)` give `None`; the clamp of M4's test 6d holds through `wave_of`.
3. M4's test 16 (the log line) still passes in this step with no change of an assert, after a join too.  Mutant by hand: a `loudest()` of 0 fails it.
4. wasm, M4's tests 13 and 13b pass with no change of an assert.  The helper `stems_seen` calls `stem_wave` by name, and test 7's assert of index 6 becomes an assert of a name that is not a stem.

### Step 2: a stem's waveform ends at the playable edge (`app/src/listen/growing.rs`, docs)

* `Link::stem_wave` limits the wave to `self.params.playable_edge(frames)`, with `frames` as the frames of the growing song (`listen::LIMIT_FRAMES`), in place of the ready count.  It is the call that `lanes_view` makes for the fill and the seek limit.
* While the song grows, a stem's wave ends at a block boundary, where the band starts.  After `done`, the playable edge is the ready count.
* `docs/ARCHITECTURE.md`: replace "The ready count can pass the playable edge, so a stem's waveform can end inside the band." and "to the ready count" in that paragraph.  The new text says that each stem's waveform ends at the playable edge, where the fill ends.  Change the doc comments of `Link::stem_wave` and `growing_wave_of` too.
* M4's tests follow: wasm tests 7, 8, 11, 12, 13 and 14 of `app/src/listen/web/tests/growing.rs`.  Tests 7, 8 and 11 get frame counts above one block of 32,768 frames.  So each still tells the columns' limit, the edge and the trim apart, and none asserts 0 only.  Test 12 gets a `done` before its assert of 868 frames.
* The UI test `growing_stem_waves` and `assert_the_shapes_of_a_stem_wave` (`app/tests/listen.rs`) make their `LaneWave` by hand, and the painter does not change.  So this is a change of the test's input and of its snapshot, with no claim that it fails first.  Its asserts "the wave passes the playable edge" become "no line at or after the edge".  Test 5 is the test of the repair that fails first.
* The snapshot `growing_stem_waves.png` changes.  Reason: the wave no longer draws under the label "separating".
* The link keeps the call `params.playable_edge(..)` of its own `SharedParams`, as the parent plan names it.  The other option gives the `edge` of `lanes_view` through `growing_wave_of`; then the link's wave has no limit of its own for its tests.

Tests:

5. wasm: after a `stored` of 40,000 frames with 156 columns, each stem's wave has `frames` 32,768, which equals `params.playable_edge(..)`.  After a `stored` of 20,000 frames only, `frames` is 0.  It fails first on the real code of M4: 39,936 for 32,768.
6. wasm: after `done` with `frames == len == 868`, each stem's wave has `frames` 868.
7. UI test `growing_stem_waves` (`app/tests/listen.rs`), changed input: the last vertical segment is before `x_of(edge)`, and no vertical segment is at or after it.  The harness gives each stem a wave whose `frames` is the playable edge.

### Step 3: the preview state (`app/src/listen.rs`, `xtask/src/e2e/capture.rs`)

All native, in `app/src/listen.rs`:

```rust
impl LaneOverview {
    /// Takes samples as a left and a right side, each frame in its order.
    /// It borrows them (MEM-1).  Panics if the lengths differ.
    pub fn put_sides(&mut self, left: &[f32], right: &[f32]);
}

impl StemOverviews {
    /// The samples of one stem, by its name, as two sides.
    pub fn put_sides(&mut self, name: &str, left: &[f32], right: &[f32]);
}

/// The waveforms of the stems of one separation of the open song, while
/// it runs.  It holds no audio.
pub struct StemPreview { /* StemOverviews, stored: u64, frames: u64 */ }

impl StemPreview {
    /// For a song of `frames` frames.
    pub fn new(frames: u64) -> StemPreview;
    /// A `stored` of the job: `frames` frames are stored.
    pub fn stored(&mut self, frames: usize, stems: &[String], peaks: &[Vec<(f32, f32)>]);
    /// One stem's part of a segment of the memory path, which starts at
    /// frame `start`.
    pub fn put_sides(&mut self, name: &str, start: usize, left: &[f32], right: &[f32]);
    /// The end of a segment of the memory path: `frames` frames came.
    pub fn segment_end(&mut self, frames: usize);
    /// The picker: the wave of the lane with the name `name`, to the
    /// stored frames.  `None` for a name that is not a stem.
    pub fn wave_of(&self, name: &str) -> Option<LaneWave<'_>>;
    /// The fill to the stored frames, and the band from there to the
    /// song's end.  No band when all frames are stored.
    pub fn span(&self) -> LaneSpan;
    /// The song's frames: the view of each preview lane.
    pub fn frames(&self) -> u64;
    /// The log line, as `StemOverviews::line` gives it.
    pub fn line(&self) -> String;
}
```

* `LaneOverview::put_sides` calls `GrowingOverview::put(left, right)`.  No interleaved copy is made (MEM-1).
* `StemPreview::stored` keeps the larger of its stored frames and `frames`, and at most the song's frames.  `wave_of` limits each wave to the stored frames, so the short last column draws to the song's end only.
* `StemPreview::put_sides` takes a part only when `start` equals the stored frames.  So a part that comes twice, or out of order, adds nothing.  `segment_end` then sets the stored frames.
* A preview of the memory path shows whole columns only.  The last part of less than one column has no line until the end.  A column has 256 frames until the lane holds 4,096 columns, then twice the frames at each join.  These peaks come from `f32` samples, not from the 16-bit values of a file.
* The log line: `StemOverviews::line` gives the text with no prefix, "the stem lanes at N stored frames have columns of F frames: bass C (peak P), ...".  The link logs it after "listen: ".  The separator logs the preview's line after "separator: " (Step 4).
* M4's native test 16 and wasm test 17 change with it: test 16 expects the text with no prefix, and test 17 expects "listen: " and `StemOverviews::line(600)`.
* `StemPreview::put_sides` repeats a check of `Assembly::place`, which refuses a part that is out of order before the closure runs.  The guard stays as a stated defence, since the preview is also used with no `Assembly` in its native tests.
* `xtask/src/e2e/capture.rs`: `stem_waves_of` reads the line from "the stem lanes at", after any prefix.  `capture-separate` still finds its line by "listen: the stem lanes".  Test 18 of M4 gets a line of each prefix.
* A preview holds 6 overviews of 32 kB, about 200 kB (MEM-4).

Native tests, in the tests of `app/src/listen.rs`:

8. `LaneOverview::put_sides`: 3 parts of a known signal, whose lengths are not multiples of 256, give the columns of `put` of the same signal interleaved.  Sides of different lengths panic.
9. `StemOverviews::put_sides`: the samples of "vocals" change only the lane of the vocals.  A name that `STEMS` lacks changes no lane.
10. `StemPreview::stored`: two `stored` (300 frames with 1 column, 600 frames with 1 more).  `wave_of` of each stem has its own columns, with `frames` 256, then 512.  A `stored` of fewer frames does not lower the stored frames.  A `stored` of more than the song's frames stores the song's frames.
11. `StemPreview::wave_of`: each name of `STEMS` gives its own wave; "mix", "original" and "" give `None`.  The last `stored` (`frames` 868 of a song of 868, 4 columns) gives `frames` 868.
12. `StemPreview::span`: with 600 of 2,000 frames stored, `filled` is 600 and the band is 600 to 2,000.  With all frames stored, there is no band.  A new preview has `filled` 0 and the band 0 to 2,000.
13. `StemPreview::put_sides` and `segment_end`: two segments in order give the columns of the joined sides.  A part with a `start` that is not the stored frames adds nothing.
14. The line: `StemPreview::line` after a `stored` of 600 frames equals `StemOverviews::line(600)` of the same peaks, and starts with "the stem lanes at 600".
15. `xtask`: test 18 with a "separator: " line and a "listen: " line; each rule still refuses its bad line.

### Step 4: each posted job carries its sink (`app/src/separator.rs`)

* A sink is a link, a preview or nothing:

  ```rust
  enum Sink {
      None,
      Link(Rc<Link>),
      Preview(Weak<RefCell<StemPreview>>),
  }
  ```

  `Posted::Storage(StoredSoFar, Sink)` and `Posted::Memory(Sink)` carry it.  A memory job never has a link; a comment says so.
* The preview is a `Weak`.  The job of the app owns the `Rc` (Step 5).  When the app drops it, late peaks of that job go nowhere: the `upgrade` gives `None`.  The peaks of a job that waits behind another job cannot reach a sink before its turn, since each reply goes to the front job.
* `Separator::separate(mix, session, preview: Option<&Rc<RefCell<StemPreview>>>)` puts the sink in the posted job.  `separate_capture` puts its link, or `Sink::None`.
* `Reply::Stored`: the link gets `link.stored(..)` as today.  A preview gets `preview.stored(frames, &stems, &peaks)`.  With peaks that are not empty, the separator then logs "separator: " and the preview's line.  This runs in `onmessage`, so a hidden tab keeps the peaks.
* `Reply::Segment`: `place_stems` gets the preview of the front job.  In the closure `|ld, rd|`, after the two `copy_to`, it gives `ld` and `rd` to `StemPreview::put_sides(name, start, ld, rd)`.  These are the slices of `Assembly`, so no copy is made (MEM-1).  After `asm.advance`, it calls `segment_end`, and logs the line.
* A `stored` or a good `segment` gives no event today, so it requests no repaint.  After a preview takes peaks, the arm calls `ctx.request_repaint()`, so the preview lanes do not wait for the next `progress`.
* The other arms keep their code: `done`, `unstored`, `error` and `onerror` give the link what they give it today.  A preview needs no call at an end: the app drops it.
* If `Assembly` does not give the two slices of a part to the closure in order, or the change of the memory path needs more than these lines, stop.  Then the memory path gets a TD in `docs/tech-debt.md` and no preview, and the plan records it.

wasm tests, in the tests of `app/src/separator.rs` (they have a fake worker and `stored(frames, len)`):

16. Storage path: a job with a preview, then two `stored` with peaks.  The preview has the columns of each stem and the stored frames.  The page's log has one "separator: the stem lanes" line for each.  No egui frame ran.  It fails first with a separator that gives a preview nothing.
17. Two jobs: a capture's job with a link at the front, and a job with a preview behind it.  A `stored` reaches only the link.  After the `done` of the first job, a `stored` reaches only the preview.
18. A dropped preview: after the test drops its `Rc`, a `stored` with peaks logs no line of the stem lanes, and `done` still gives `Event::StemsStored`.
19. Memory path: a job with a preview, then two `segment` replies.  The preview's columns equal those of the joined sides, the stored frames are the end of the second segment, and `Event::Stem` at `done` holds the same samples as today.
20. A `stored` with empty `peaks` sets the stored frames, adds no column, and logs no line.

### Step 5: the job owns the preview, and the page draws it (`app/src/lib.rs`)

* `SeparationJob` gets `preview: Option<Rc<RefCell<listen::StemPreview>>>`.  A capture's job has none.  The job owns the preview, so each path that ends the job ends the preview, with no clear of its own.
* `StemApp::separating` becomes a native field, so that the picker, the UI test and cargo-mutants see the same code.  Each of the three statements `self.separating = Some(..)` (`start_separation`, `separation_unstored` and the start of a capture) goes through a native `pub fn record_separation(&mut self, job: SeparationJob)`.  `app/tests/ui.rs` already drives `separation_job()` and `apply_separated` natively.
* `separation_running()` stays as it is: natively it gives false, since `reading_stems` and each writer of the job but `record_separation` stay wasm32.  A native build starts no separation.  The plan changes no other `cfg`.
* `pub fn begin_stem_preview(&mut self) -> Option<Rc<RefCell<listen::StemPreview>>>` (native): if a job is recorded and it is no capture's job, it gives the job a new preview of the open song's frames, and returns it.  `post_separation` and `memory_input_read` call it before they borrow `self.separator`, and give the result to `Separator::separate` as the sink.  Each caller has checked that the job is of the open song.  A post that is not sent removes the job, as today.
* `pub fn stem_preview(&self) -> Option<Rc<RefCell<listen::StemPreview>>>` (native): the preview of the recorded job, with no condition.
* `open_song` takes the preview out of the recorded job.  That take is the one rule for a new song.  So after a new song, no preview lane shows, and late peaks of the old job go nowhere.  The job itself goes on, as today.  A song that the user opens again from the Storage menu while its job runs shows no preview lane; its stems show at the end, as today.  The two other statements that add 1 to `song_serial` (the start of a capture and `close_song`) run only with no job or with a capture's job, so they need no take.
* `pub preview_rects: Vec<Rect>` (native), which `lanes_view` sets in each frame: the rectangle of each preview lane, or none.  The early return with no song clears it.  Tests read it, as they read `lane_rects`.
* `separation_unstored` posts the song again on the memory path with a new job.  That job gets a new preview through `begin_stem_preview`.
* `lanes_view`: after the loop of the song's lanes, in the same scroll area, when `stem_preview()` gives a preview, it draws one row for each stem of `STEMS`.  A row has the stem's name where a lane has its controls, in the same width as `lane_controls` (200), and a lane of `LANE_HEIGHT` with the stem's colour.  It paints with `listen::paint_growing_lane(painter, rect, preview.frames(), &preview.span(), preview.wave_of(name).as_ref(), color)`.  The row has no mute, solo, volume or save control.
* The preview lanes take no click: their painter has `Sense::hover()`.  Test 22 checks the effect, that a click on a preview lane seeks nothing; no test reads the sense.  They are not in `self.lane_rects`, so the playhead line does not cross them.  Reason: decision 3 asks for waveforms only, and a preview lane is not a lane of the song.  The parent plan lets the team pick; the Decision log records it.
* At `done`, the job leaves, so the preview lanes leave in that frame.  The stems' lanes show when the page has put them in place, as today.  Between the two, the status line says "putting the stems in place…", as today.
* The band's label is `listen::SEPARATING_LABEL`, as for a capture.  No new UI text names an app or a service.
* The status line and the progress of a separation do not change.

Tests:

21. Native, in the tests of `app/src/lib.rs`: `begin_stem_preview` with a recorded job gives a preview of the song's frames, and `stem_preview()` gives the same `Rc`.  With no job, or with a capture's job, it gives `None`.  After `open_song`, `stem_preview()` is `None`, and the old `Rc` has no other strong owner.
22. UI test, in `app/tests/ui.rs`: an app with a song, a recorded job and a preview with 6 waves to half of the song.  Half of the song is on a whole pixel of a lane (see Surprises, the CI failure of `stem_preview`).  The two apps of the test (with and with no preview) use a harness tall enough for each row with no scroll, as `render_folder` does.  A query by a stem's name can find two labels, so the test reads `preview_rects`.
    * `preview_rects` has 6 rectangles, each with the left and the right of `lane_rects[0]`, under the last lane of the song.  The app with no preview has none.
    * In each preview rectangle, the count of the vertical segments equals the count of `wave_pixels` for that stem's wave, and the band's sloped segments start at `x_of(stored)` less one lane height.
    * The pixels of the frame above the first preview row equal those of the same app with no preview: "a snapshot changes only where the lanes are".
    * A new snapshot `stem_preview`.  No snapshot that exists changes in this step.
    * A click on a preview lane requests no seek.
23. wasm, with the fake separation worker, in the app's tests (as `stored_stems_are_moved_read_and_shown` does): after Separate on the storage path and a `stored` with peaks, `app.stem_preview()` holds the columns of each stem, and `app.song` has no stem lane yet.
24. wasm, a failure: after a `stored` with peaks, an `error` of `separate` leaves no preview (`stem_preview()` is `None`), and a frame draws no preview row.
25. wasm, `unstored`: the preview of the failed job leaves.  When the song goes again on the memory path, the new preview has no column.
26. wasm, a cancel: after a `stored` with peaks, `stop_separation` (the reset's stop) leaves no preview.  A stop of the worker (`Event::Stopped`) leaves none.
27. wasm, a new song: after a `stored` with peaks, `open_song` leaves no preview.  A later `stored` of the old job logs no line of the stem lanes.  The old job's `done` goes as today.
28. wasm, the end: after `done`, no preview shows, and the stems show as today (the asserts of `stored_stems_are_moved_read_and_shown` hold).
29. wasm, the memory path: after Separate of a song with no session and a `segment`, `stem_preview()` holds columns.

### Step 6: the page scenario and the docs (`xtask/src/e2e.rs`, docs)

* `e2e separate`: after the click, find the first line with "separator: the stem lanes at".  Check that it comes before the line of the separation's end ("as the separation ends"), and that `stem_waves_ok` passes on it: "the page names the columns of each stem before `done`".  Since review round 1, the stored frames of that line must also be fewer than the song's frames.  The check is a pure function with a test (test 30).  A log passes when its first line is before the end and has fewer stored frames than the song.  A log fails with the line after the end, with no line, or with a first line of the whole song.
* If the clip's first `stored` has each peak below 0.0005, `stem_waves_ok` fails on a correct page.  Then check the first line that passes, still before the end, and record it.
* DOC-1:
  * `docs/ARCHITECTURE.md`, "From a song to six stems": while a separation of the open song runs, the page shows the preview lanes; where the peaks come from on each path; the sink of each job; what ends the preview.  "A growing song": the log line's two prefixes.  The list of what `e2e separate` checks, and the module doc of `xtask/src/e2e.rs`.
  * `README.md`, "Using it", step 3: one sentence that the waveform of each stem shows while the separation runs, and the stems play at the end.
  * The doc of the field `peaks` in `protocol/src/lib.rs`: the page draws them for each storage-path job.
  * The doc comments of `Posted`, `Separator::separate`, `place_stems`, `SeparationJob` and `lanes_view`.
* A doc change goes in the commit of the step that makes the doc wrong.  Step 6 is a last check for the rest.

### Runs before review round 1

On this Mac, with the model file `third_party/models/bs_roformer_sw.f16.safetensors`.  `docs/references/local-browser-testing.md` gives the setup.  Never quit a person's browser, and never stop `caffeinate`.

* `cargo run -p xtask -- web-test` in Chrome, and once with `--browser safari`.
* `cargo run -p xtask -- e2e separate --browser chrome --weights <the model file>`: passes with the new check.
* `e2e capture-separate`, `e2e capture-input` and `e2e capture-play`, since the repairs change M4's code.  On macOS the fake route is the evidence (TD-109).
* `STEMYLA_PERF_WEIGHTS=<the model file> cargo run -p xtask -- check --tier push`, with `$CHROMEDRIVER` set.
* `e2e stored-stems`, `worker-check` and `weights` do not run: no wire message and no worker changes.

## Validation and acceptance

* `cargo test -p engine`, `cargo test -p app` and `cargo test -p xtask` pass, with tests 1 to 3, 8 to 15, 21, 22 and 30.
* `cargo run -p xtask -- web-test` passes in Chrome and once in Safari, with tests 4 to 6, 16 to 20 and 23 to 29.
* `e2e separate` passes with the model.  Its log has a "separator: the stem lanes at" line before the end of the separation.  With no GPU or model, list the run under "Not verified".
* `e2e capture-separate`, `capture-input` and `capture-play` pass.
* The push check passes.
* `git diff --stat 33d93e1..HEAD` names no file of `worker/`, `decoder/`, `writer/` or `protocol/src/` but doc text of `protocol/src/lib.rs`.
* The snapshots: `growing_stem_waves.png` changes (Step 2), and `stem_preview.png` is new.  No other snapshot changes.

## Idempotence and recovery

Each step is one signed commit on `graphs/while-live`.  A session that resumes reads Progress below.  After Steps 1 to 4, the page shows no preview: no job has a preview until Step 5.  A revert of Step 5 turns the preview off, and leaves the sinks unused.  A revert of Step 2 puts the stem's wave of a capture back to the ready count.

## Progress

* [x] Step 1: two repairs of M4: `loudest()` and `wave_of`, with tests 1 to 4.  Done 2026-12-10.  The first failed assert of each test:
  * Test 1, `the_loudest_magnitude_of_a_growing_overview` (`engine`): with a `loudest()` that gives 1, "no column", 1 for 0.
  * Test 2, `the_wave_of_a_name_is_the_wave_of_its_stem` (M4's test 6d, changed): with a `wave_of` that gives the wave of stem 0 for each name, "drums", the columns of the bass for those of the drums.
  * Mutant by hand, restored: with a `wave_of` that gives stem 0 for a name that `STEMS` lacks, test 2 failed on "\"mix\" is no stem", `Some(512)` for `None`.
  * Test 3, `the_log_line_of_the_stem_lanes` (M4's test 16), passed with no change of an assert.  Mutant by hand, restored: with a `LaneOverview::loudest()` of 0, it failed on the line of 600 stored frames, "bass 2 (peak 0.000)" for "bass 2 (peak 0.412)".
  * Test 4: M4's wasm tests passed in Chrome with no change of an assert but one.  The assert of index 6 in M4's test 7 is now an assert of the names "original", "mix" and "".
  * `StemOverviews::wave(stem, frames)` left: it had no caller.  M4's tests 6c and 6e read `wave_of`.
  * On the real code: `cargo test -p engine`, passed.  `cargo test -p app --lib listen`, 110 passed.  `web-test --browser chrome tests::growing`, 56 passed.  Tests 13 and 13b (`web-test --browser chrome each_lane_of`) passed.
* [x] Step 2: a stem's waveform ends at the playable edge, with tests 5 to 7.  Done 2026-12-10.  The first failed assert of each changed wasm test in Chrome (`web-test --browser chrome tests::growing`), on the link of M4:
  * Test 5, `the_playable_edge_limits_the_wave_of_each_stem` (M4's test 8, replaced): "78 columns hold 19,968 frames", 19,968 for 0.  The test gives the `stored` of 20,000 frames first, so this assert comes before the plan's 39,936 for 32,768.
  * Test 6, `the_last_stored_gives_its_short_column_to_each_stem` (M4's test 12): "before done, no block is ready", 868 for 0.  After `done`, it asserts 868.
  * M4's test 11, `the_trim_limits_the_wave_of_each_stem`: "two blocks are ready", 69,888 for 65,536.  It now has 70,000 stored frames, a trim at 40,000 and a `done`: 65,536, then 32,768, then 40,000.
  * M4's test 14, `the_lanes_view_draws_the_wave_of_each_lane`: "each wave ends at the playable edge", 445 lines for 365.  It now has a live edge of 80,000 and 40,000 stored frames.
  * M4's tests 7 and 13 passed on the link of M4 with their new frame counts (33,000 and 33,300 stored frames): the columns limit their waves, 256 and 512 frames.
  * Test 7, the UI test `growing_stem_waves`: a change of input, with no claim that it fails first.  Its shape asserts passed at once: 400 lines, none at or after the edge.  It failed on its snapshot, "Image did not match snapshot. Diff: 324".
  * The snapshot `app/tests/snapshots/growing_stem_waves.png` changed: each stem's wave ends where the band starts, and no wave draws under the label "separating".  No other snapshot changed.
  * On the real code: `web-test --browser chrome tests::growing`, 56 passed.  `cargo test -p app --test listen`, 32 passed.
* [x] Step 3: the preview state, and the log line with no prefix, with tests 8 to 15.  Done 2026-12-10.  The first failed assert of each test, with a `put_sides`, a `stored` and a `segment_end` that do nothing, a `wave_of` that gives `None`, a `span` with its two values in the wrong places, a `frames()` of 0 and a `line` of no text:
  * Test 8, `a_lane_overview_takes_two_sides`: no column for the 5 of the interleaved signal.
  * Test 8, `a_lane_overview_refuses_sides_of_different_lengths`: "test did not panic as expected".
  * Test 9, `the_stem_overviews_give_two_sides_to_the_stem_of_their_name`: "only the vocals", no column for 2.
  * Test 10, `a_preview_takes_the_peaks_and_the_frames_of_each_stored`: `frames()`, 0 for 2,000.
  * Test 11, `the_picker_of_a_preview_gives_the_wave_of_each_stem_by_its_name`: "bass", `None` for its 4 columns.
  * Test 12, `the_span_of_a_preview_fills_to_the_stored_frames`: "a new preview", a fill of 2,000 for 0.
  * Test 13, `a_preview_takes_the_sides_of_each_segment_in_order`: the fill after the first segment, 3,000 for 700.
  * Test 14, `the_log_line_of_a_preview_is_the_line_of_its_stems`: "" for the line of the stems.
  * Mutants by hand, each restored.  With the prefix "listen: " back in `StemOverviews::line`, test 14 and M4's test 16 failed: "listen: the stem lanes at 0" for "the stem lanes at 0".  With a `put_sides` that takes a part whose `start` is at or before the stored frames, test 13 failed on "a part that does not start at the stored frames", 8 columns for 5.  With a `store` that keeps the new frames, test 10 failed on "a stored of fewer frames", 400 for 600, and test 13 on "an earlier end", 700 for 1,500.
  * With a `store` that has no limit of the song's frames, each test passed at first: `span` limits its fill too.  Test 10 got one more assert, on the stored frames of the line.  Then the mutant failed it: "the stored frames of the line".
  * Test 15, `the_line_of_the_stem_lanes_is_checked_against_its_stored_frames` (M4's test 18, with a "separator: " line of each case): it passed at once, since `stem_waves_of` reads from "the stem lanes at".  Mutant by hand, restored: with the key "listen: the stem lanes at ", it failed on the numbers of the separator's line, `None` for the numbers of the link's line.
  * M4's wasm test 17 now expects "listen: " and `StemOverviews::line(600)`.  It passed on the real code.  It has no run against a link with no prefix.
  * On the real code: `cargo test -p app --lib listen`, 118 passed.  `cargo test -p xtask --lib the_line_of_the_stem_lanes`, passed.  `web-test --browser chrome tests::growing`, 56 passed.
* [x] Step 4: each posted job carries its sink, with tests 16 to 20.  Done 2026-12-10.  The first failed assert of each test in Chrome (`web-test --browser chrome separator::tests`), with a separator that puts the sink in the posted job and gives a preview nothing:
  * Test 16, `the_peaks_of_each_stored_reach_the_preview_of_the_job`: "the first stored", no column in each stem for the first column.
  * Test 17, `the_peaks_reach_only_the_sink_of_the_front_job`: "the preview has its peaks", no column for the column of the second `stored`.  Its asserts on the link passed.
  * Test 18, `the_peaks_of_a_dropped_preview_go_nowhere`: "a line while the preview is owned", 0 lines for 1.
  * Test 19, `the_sides_of_each_segment_reach_the_preview_of_the_job`: "the end of the first segment", 0 stored frames for 700.
  * Test 20, `a_stored_with_no_peaks_sets_the_stored_frames_of_the_preview`: 0 stored frames for 600.
  * Mutants by hand, restored.  With a sink that holds an `Rc` of the preview, test 18 failed on "the separator owns no preview", 2 owners for 1.  With a `stored` arm that logs the line for empty peaks too, test 20 failed on its lines.
  * The memory path needed only the lines that the plan names: `Assembly::place` gives the two slices of a part to the closure, in order.  So the memory path has its preview, and no TD.
  * On the real code: `web-test --browser chrome separator::tests`, 22 passed.
* [x] Step 5: the job owns the preview, and the page draws it, with tests 21 to 29.  Done 2026-12-10.  The first failed assert of each test:
  * Test 21, `the_job_of_the_open_song_owns_its_preview` (native, `app/src/lib.rs`): with a `begin_stem_preview` and a `stem_preview` that give `None`, "a preview of the song's frames", `None` for 1,323,000.  Then, with the two real functions and an `open_song` with no take, "after a new song".
  * Test 22, `stem_preview` (`app/tests/ui.rs`): with a `lanes_view` that draws no preview row, "one preview lane for each stem", 0 for 6.  On the real code, its shape asserts passed, and it failed on "Missing snapshot".
  * Mutants by hand of test 22, each restored.  With a preview row that takes a click and seeks, "a click on a preview lane seeks nothing", 330,750 for 0.  With the preview rectangles also in `lane_rects`, "the lanes of the song", 12 for 6.  With the wave of the bass in each row, only the snapshot failed: each stem's wave has the same count of lines.
  * The new snapshot is `app/tests/snapshots/stem_preview.png`, 1,100 by 1,000 pixels.  No snapshot that exists changed: `cargo test -p app`, each test passed.
  * The wasm tests in Chrome (`web-test --browser chrome preview`), with an app that gives the separator no preview:
  * Test 23, `a_stored_with_peaks_fills_the_preview_of_the_separation`: "a preview at the post", `None` for 6 lanes with no column.
  * Test 24, `a_failed_separation_leaves_no_preview`: "the control", `None` for the columns of the `stored`.
  * Test 25, `unstored_starts_a_new_preview_on_the_memory_path`: "the control", the same.
  * Test 26, `a_stop_of_the_worker_leaves_no_preview`: "the control", no column and 0 rows for the columns and 6 rows.
  * Test 27, `a_new_song_leaves_no_preview_and_the_old_job_goes_on`: "the control", the same.
  * Test 28, `the_preview_leaves_at_done_and_the_stems_show`: "the control", the same.
  * Test 29, `a_segment_fills_the_preview_on_the_memory_path`: "a preview at the post", `None` for 6 lanes with no column.
  * Tests 24 to 28 assert that no preview stays after an end.  With no preview at all, that assert holds, so each test has a control first: the preview has columns, and 6 rows draw, before the end.  The take of `open_song` failed first in native test 21.  No wasm mutant ran for it.
  * On the real code: `web-test --browser chrome preview`, 11 passed (tests 23 to 29, and 4 of the separator).  `cargo test -p app`, each test passed.
* [x] Step 6: the page scenario and the docs, with test 30.  Done 2026-12-10.
  * Test 30, `the_line_of_the_stem_lanes_must_come_before_the_end_of_the_separation` (`xtask/src/e2e.rs`): with a `stem_waves_before_the_end_check` that passes each log and names no line, it failed on "the check names its line".  On the real code it passed.  Its bad logs: the line after the end, no line, no end, each stem silent, no column, a first line with no column, the line of a growing song, and, since review round 1, a first line of the whole song.
  * `e2e separate` checks the first "separator: the stem lanes at" line after the click.  The first `stored` of the clip is not silent, so the scenario needs no search for a later line.
  * The docs.  `docs/ARCHITECTURE.md`: the new section "The waveforms of the stems while a separation runs" came with Step 5, and the sentence on `e2e separate` with Step 6; "A growing song" changed with Steps 2 and 3.  `README.md`, "Using it", step 3, and the doc of the field `peaks` in `protocol/src/lib.rs` changed with Step 5.  The module doc of `xtask/src/e2e.rs` changed with Step 6.  The doc comments of `Posted`, `Separator::separate` and `place_stems` changed with Step 4, and those of `SeparationJob` and `lanes_view` with Step 5.  No UI text names an app or a service: the new texts are the names of the stems and the label "separating".
* [x] The runs before review round 1.  Done 2026-12-10, at the commit of Step 6 (`af46086`), on the Apple silicon Mac, with Chrome 158 and Safari 27.2.
  * `cargo run -p xtask -- web-test --browser chrome`: each crate passed.  `app`: 391 tests of its lib and 134 of `tests/web.rs`, with tests 4 to 6, 16 to 20 and 23 to 29.
  * `cargo run -p xtask -- web-test --browser safari`, once: each crate passed, with the same counts.
  * `e2e separate --browser chrome --weights <the f16 model>`: passed, with the new check.  The first line of the stem lanes after the click, which the check read: "separator: the stem lanes at 16384 stored frames have columns of 256 frames: bass 64 (peak 0.291), drums 64 (peak 0.466), other 64 (peak 0.013), vocals 64 (peak 0.000), guitar 64 (peak 0.253), piano 64 (peak 0.000)".  The page logged 6 such lines.  The last, before "as the separation ends": "separator: the stem lanes at 88200 stored frames have columns of 256 frames: bass 345 (peak 0.315), ...".  It has the short last column: 345 columns hold 88,320 frames.
  * `e2e capture-separate --browser chrome --weights <the f16 model>`: passed.  Its check of the stem lanes read "listen: the stem lanes at 8192 stored frames have columns of 256 frames: bass 32 (peak 0.312), drums 32 (peak 0.391), other 32 (peak 0.000), vocals 32 (peak 0.000), guitar 32 (peak 0.085), piano 32 (peak 0.000)".  The scenario also separates the kept capture again, and that separation logged its "separator: the stem lanes" lines.
  * `e2e capture-play --browser chrome --weights <the f16 model>`: passed.
  * `e2e capture-input --browser chrome`: passed.
  * The fake route is the evidence of each capture scenario (TD-109).
  * `CHROMEDRIVER=$CHROMEDRIVER STEMYLA_PERF_WEIGHTS=third_party/models/bs_roformer_sw.f16.safetensors cargo run -p xtask -- check --tier push`: 15 passed.  The perf gate passed in Chrome (chunk lower quartile 3.46 s, bound 3.77 s) and in Safari (5.51 s, bound 5.91 s).  Then `cargo build -p xtask` passed.
  * `git diff --stat 33d93e1..HEAD` names no file of `worker/`, `decoder/` or `writer/`.  Of `protocol/src/`, it names `lib.rs`: 3 lines of doc text in place of 2.  In `app/tests/snapshots/`, `growing_stem_waves.png` changed and `stem_preview.png` is new.
  * Not run, as the plan says: `e2e stored-stems`, `worker-check` and `weights`.  No e2e scenario ran in Safari.  The tab route did not run (TD-109).
* [x] The review rounds.  Done 2026-12-10: 6 rounds, 33 agents, 1,842,563 tokens, 39.3 wall minutes, 1 intervention.  Rounds 1 to 3 came before the first close-out.  Rounds 4 to 6 are late rounds, after the intent review and the maintainer's request on TD-127.  The log is `docs/reviews/graphs-while-live-m5.md`.
  * Round 1, 2026-12-10: 3 confirmed should-fix (1-1, 1-2, 1-3), 5 nits (1-4 to 1-8), and one missed mutant, refuted (1-9: `>` to `>=` in `stem_waves_before_the_end_check` is equivalent).  The fixes are in one commit, "review round 1 fixes".
    * 1-1 (VERIFY-1): wasm tests 16, 18 and 19 count the requests for a repaint, with `Context::set_request_repaint_callback`.  The context calls its callback for the first request after a pass only, so the helper runs empty passes of the context first.  With the two `ctx.request_repaint()` calls removed, test 16 failed on "a repaint for each stored", (0, 0) for (1, 1), and test 19 on "a repaint for each segment", (0, 0) for (1, 1).  The `stored` arm requests no repaint after the preview is dropped, and test 18 asserts that.  Mutant by hand, restored: with a request for each `stored` of the storage path, test 18 failed on "no repaint after the drop", 1 for 0.
    * 1-2 (VERIFY-1): the filter `live.is_none()` left `lanes_view`, with a comment.  The state is not reachable, so no test came in its place.  The plan's Step 5 and its Decision log line follow.  `docs/ARCHITECTURE.md` did not name the guard.
    * 1-3 (DOC-1): `docs/ARCHITECTURE.md` and Step 3 of this plan say that a column has 256 frames until the lane holds 4,096 columns.
    * 1-4: UI test 22 removes the song (`song = None`, a public field) after its 6 preview rectangles, and asserts none.  Mutant by hand, restored: with no `preview_rects.clear()` in the early return, it failed on "no song, no preview lane", 6 for 0.
    * 1-5: `stem_waves_before_the_end_check` takes the song's frames (88,200 in `separate`), and the stored frames of the first line must be below them.  Test 30 has the bad case.  Mutant by hand, restored: with no such rule, test 30 failed on "a first line of the whole song".
    * 1-6: in test 15, the bad line with no column size has the prefix of the link, and `of_separator` asserts that it changed its line.  With the old bad line, the new assert failed: "the line has the prefix of the link".
    * 1-7: the two sentences, in `docs/ARCHITECTURE.md` and in the doc of `peaks` in `protocol/src/lib.rs`.
    * 1-8: the doc comment of `place_stems` states the cost of the scan as a native figure.  No stride and no time slice.
  * Round 2, 2026-12-10: 2 confirmed should-fix (2-1 on DOC-1, 2-2 on VERIFY-1), 5 nits (2-3 to 2-7), and no missed mutant (9 tested, 9 caught).  The fixes are in one commit, "review round 2 fixes".
    * 2-1 (DOC-1): `docs/ARCHITECTURE.md`, Step 6 of this plan and the module doc of `xtask/src/e2e.rs` name the third rule of the check: the stored frames of the first line are fewer than the song's frames.  Step 6 and the line of test 30 name the bad case "a first line of the whole song".
    * 2-2 (VERIFY-1): a new wasm test, `a_stored_input_on_the_memory_path_gets_a_preview`.  Its song has a stored lane and no session, so the page reads the input first (`read_memory_input`).  With no preview in `memory_input_read`, it failed on "a preview at the post of the input that the page read", `None` for 6 lanes with no column.  Its assert before that passed: the page posts nothing while it reads the input.
    * 2-3: `docs/ARCHITECTURE.md` has the sentences on whole columns below the two bullets, for the two paths.
    * 2-4: the doc of `peaks` and the Decision log line on the guard have shorter sentences.
    * 2-5: the comment in `lanes_view` has the third reason: Separate is off while a song grows.
    * 2-6: the last assert of native test 21 left.  `begin_stem_preview` did not change.
    * 2-7: a new wasm test, `a_segment_of_a_dropped_preview_requests_no_repaint`.  With `if true` in the `segment` arm, it failed on "no repaint after the drop", 1 for 0.
  * Before round 3, 2026-12-10: CI's job `test` failed `stem_preview` on Linux (see Surprises).  The fix has its own commit: the test stores half of the song, on a whole pixel, with a new snapshot `stem_preview.png`.  With 40% stored again, the new assert failed: (0.0, 0.5999756) for (0.0, 0.0).
  * Round 3, 2026-12-10: 1 confirmed should-fix (3-1 on DOC-1), 6 nits (3-2 to 3-7), and no missed mutant (1 tested, 1 caught).  The fixes change words, and one helper call of a wasm test:
    * 3-1: `docs/ARCHITECTURE.md` said "On each path, a preview lane shows whole columns only".  Now the memory path shows whole columns only, and the last `stored` of the storage path adds the short last column.
    * 3-2, 3-3: the Surprises entry on CI gives x values of the frame, says why 8 and 9 differ, and has shorter sentences.
    * 3-4: test 22's text says that the band starts at `x_of(stored)` less one lane height.
    * 3-5: the doc comment of `start_preview` no longer claims an assert of `app/tests/listen.rs`.
    * 3-6: no test fails when `Sense::hover()` of a preview lane changes.  The docs now state the effect that test 22 checks: a click on a preview lane seeks nothing.
    * 3-7: the new wasm test of round 2 uses `song_mix_file()`.
  * After the intent review, 2026-12-10: at `done` on the storage path, the preview lanes left, and the stems' lanes came only when the page had put them in place.  Now the page holds the preview for that time (`StemApp::placing_preview`).  Wasm test 28 is `the_preview_stays_from_done_until_the_stems_show`, and `a_new_song_or_a_stop_after_done_leaves_no_preview` is new.  With a page that keeps no preview at `done`, test 28 failed on "the preview stays after done", (None, 0) for the columns and 6 lanes; the new test failed on "the control", (0, 0) for (6, 6).  Native test 21 has the same case; with a `stem_preview()` that reads only the job, it failed on "the page shows the preview while it puts the stems in place".  `Link::stem_wave` now takes the edge of `lanes_view`.
  * TD-127, 2026-12-10, at the maintainer's request: the cause of the Safari failure of CI is found and fixed, in its own commit.  With no end of the streams in the clear, `the_clear_ends_each_open_stream_of_the_fake_writer` failed on "the clear ends the stream first": the clear gave "NoModificationAllowedError" and the folder "9".  With no log line in `st_remove`, `a_failed_removal_names_its_error_and_what_is_left` failed on "one line for each failed removal", no line for 2.  With a `test_wipe` that logs nothing, it failed with 2 lines for 3.  Both passed in Chrome and in Safari on the real code.  The full `web-test` passed in Safari and in Chrome: 396 lib tests of `app` in each.
  * Round 4, 2026-12-10, the late rule: 3 confirmed should-fix, each significant (4-1 a bug, 4-2 and 4-3 on DOC-1), 5 nits (reported, not fixed), and one missed mutant, refuted (4-9: the line runs on wasm32 only).  4-1: a capture that started between `done` and the arrival of the stems kept the preview lanes of the earlier song under the growing song.  `a_capture_that_starts_after_done_removes_the_preview_lanes` failed first on "a growing song has no preview", with its 3 controls passed.  `song_changes` is now the one rule for an open, the start of a capture and the close of a song.  4-2: the first sentence of the paragraph of `docs/ARCHITECTURE.md` no longer says that `done` ends the preview on each path.  4-3: the parent plan had 4 stale lines; the orchestrator has the text.
  * Round 5, 2026-12-10, the late rule: 1 confirmed should-fix on VERIFY-1 (5-1, not significant), 3 nits (reported, not fixed), and no missed mutant (5 tested, 5 caught).  5-1: no test covered the call of `song_changes` in `close_song`.  `the_close_of_a_song_removes_a_held_preview` is new.  With the old line in `close_song`, it failed on "no preview with no song".  No preview can be held at a close today, so the call is a second guard.
  * Round 6, 2026-12-10, the late rule: no findings, and no mutant in the diff.  No fix and no commit.  The stop rule of decision 0024 holds, so round 6 is the last round.

## Surprises and discoveries

* 2026-12-10, Step 5: two more literals of `SeparationJob` needed the new field: the test helper `job` in `app/src/lib.rs`, and one in `app/src/decode_tests.rs`.  The two of `app/src/rename_tests.rs` use `..` of another job.
* 2026-12-10, review round 1 (finding 1-8): on the memory path, each `segment` reads each sample of the 6 stems on the main thread, in `onmessage`.  The memory-reviewer measured a native release build: 6 stems of 352,800 frames took 10.7 ms, about 5 ns for each frame of a stem.  That gives about 9 ms for a segment of the default step.  No browser measure exists.
* 2026-12-10, review round 1 (finding 1-1): an egui context calls its repaint callback only for the first request after a pass.  So a test that counts requests runs an empty pass of the context before each reply.
* 2026-12-10, the runs: for Steps 3 to 6, the commit check ran 12 lines, with the tests of the whole workspace and the Trunk build.  Each run took 7 to 12 minutes.
* 2026-12-10, the runs: `e2e capture-separate` now shows the preview lanes too, when it separates the kept capture again.  It has no check of them.
* 2026-12-10, Step 2: while a song grows, a stem with fewer than 32,768 stored frames draws no waveform, since the playable edge is 0.  That is 0.74 s of a capture.  M4's tests 7, 8, 12 and 13 had fewer stored frames, so each got more frames or a `done`.
* 2026-12-10, CI's job `test` at the round 1 fix commit: `stem_preview` failed on Linux (lavapipe) with 8 pixels over the default threshold.  CI's picture and the snapshot of this Mac differ by 1 level of a colour in 32,082 pixels.  The default threshold passes those.  They differ by 2 levels in 9 pixels, and the threshold fails 8 of the 9.  Each of the 9 is in a preview lane, where a letter of the label "separating" lies on a line of the band.  The stored frames were 40% of the song, at x 565.6 of the frame (the lane starts at x 216 and is 874 wide), so the band's lines started between pixels.  The growing-song snapshots of `app/tests/listen.rs` pass on both renderers.  Their harness has 1,000 frames for each pixel, and their edges are whole thousands of frames; no test asserts it.  The test now stores half of the song, at x 653 exactly, and asserts the whole pixel.  This Mac cannot run lavapipe, so CI's next run is the proof.
* 2026-12-10, CI's job `browser tests (macOS)` at the round 3 fix commit: 9 tests of `app` failed in Safari, in `decode_tests` and `store::tests`.  Each clears the storage root, and the root kept 45 sessions and more.  The cause is not in a change of M5 that the team found.  The same wasm code passed in CI one commit before; the commits between change one helper call of a wasm test.  A run on another branch, before this code, failed 4 of the same tests.  The full Safari run passed on this Mac (393 of 393).  A probe refuted the first suspect, the new test with a stored lane: Safari removed its session with the app alive.  The gap is TD-127.
* 2026-12-10, TD-127: the cause was not a sync access handle.  `app`'s tests write through a page-side fake of the write worker (`app/src/writer/fake.rs`), which keeps one write stream open for each file until its `write-end`.  A probe showed, in Chrome and in Safari, that a clear of the root removes nothing while such a stream is open, and removes all after the stream ends.  `a_gone_session_ends_the_writes` ended its stream after its asserts, and returned before them when the browser held the audio back.  CI's log of the failed run, and of the failed run before the branch, has that test's "skipped" line before the first session that stayed.  A read-only agent found the test; the team leader checked each fact.

## Decision log

* 2026-12-10, agent (M5's team leader): the preview is `listen::StemPreview`, native, in `app/src/listen.rs`.  Its picker is `StemPreview::wave_of(name)`.  Reason: the parent plan asks for native state with its own picker; native tests and cargo-mutants see it.
* 2026-12-10, agent (M5's team leader): the job owns the preview (`SeparationJob::preview`), and the separator's sink holds a `Weak`.  Reason: each path that ends the job ends the preview with no clear of its own, and late peaks of an old job go nowhere.  The other option, a field of `StemApp` beside the job, needs a clear at each of about 20 statements that end the job.
* 2026-12-10, agent (M5's team leader): `StemApp::separating` becomes a native field.  Reason: the UI test and the picker need the job with no browser.
* 2026-12-10, agent (M5's team leader): the preview lanes take no click, and the playhead line does not cross them.  Reason: decision 3 asks for waveforms only.
* 2026-12-10, agent (M5's team leader): "a cancel" is the reset's stop of the worker (`stop_separation`), since the page has no button that cancels a separation.
* 2026-12-10, agent (M5's team leader): a song that the user opens again while its job runs shows no preview lane.  Reason: `open_song` takes the preview, which is the one rule for a new song; the stems show at the end, as today.
* 2026-12-10, agent (M5's team leader): the log line has no prefix in `StemOverviews::line`; the link adds "listen: " and the separator adds "separator: ".
* 2026-12-10, agent (M5's team leader): at `done`, the preview lanes leave, and the stems' lanes show when the page has put them in place, as today.  The PR names the time between for the maintainer.
* 2026-12-10, agent (M5's team leader): a stem's wave of a growing song is limited by `params.playable_edge(LIMIT_FRAMES)` in the link, the same call as the view's.
* 2026-12-10, agent (M5's implementer): `StemPreview::segment_end` follows the rule of `stored`: it keeps the larger of the stored frames and its frames, and at most the song's frames.  Reason: one rule for the two paths, and a segment that comes twice does not lower the fill.
* 2026-12-10, agent (M5's implementer): `StemPreview::span` is `lane_span(false, frames, stored)`: the song's frames in the place of the live edge, and the stored frames in the place of the playable edge.  Reason: one code for the fill and the band.
* 2026-12-10, agent (M5's implementer): the `segment` arm takes the preview only from a front job of the memory path.  `place_stems` calls `segment_end` and logs the line, after `Assembly::advance` passes.  Reason: `Assembly::segment` skips `place_stems` for a job that failed on the page, so only `place_stems` knows that a segment went in.  The arm requests the repaint when the front job has a preview.
* 2026-12-10, agent (M5's implementer): in Step 4, the three calls of `Separator::separate` in `app/src/lib.rs` give no preview.  Step 5 gives it.
* 2026-12-10, agent (M5's implementer): the view of a preview lane is `preview.frames().max(1)`.  Reason: the painter divides by the view, as `lanes_view` does with `song.frames.max(1)`.
* 2026-12-10, agent (M5's implementer): `lanes_view` read the preview only when no song grows (`live.is_none()`), as the first plan said.  Review round 1 (finding 1-2) removed that guard, since no test can fail without it.  A growing song has no preview.  `begin_stem_preview` refuses a capture's job (test 21), and a capture starts only with no job.  Separate is off while a song grows.  A comment in `lanes_view` says so.
* 2026-12-10, agent (M5's implementer): the asserts on shapes of test 22 read `Harness::output().shapes`, so the test stays in `app/tests/ui.rs`, with the full app.  Its harness has 1,100 by 1,000 pixels.
* 2026-12-10, agent (M5's implementer): `docs/ARCHITECTURE.md` gets a section "The waveforms of the stems while a separation runs", under "From a song to six stems".  It names no plan path, so it stays right when the plan moves.
* 2026-12-10, agent (M5's implementer): the check of `e2e separate` reads the first line of the stem lanes only, and fails with no "as the separation ends" line.  Reason: the plan's first rule holds for the clip, and one rule is simpler than a search.
* 2026-12-10, agent (M5's implementer): M4's test 8 is replaced by test 5, since its 600 stored frames can assert 0 only.  M4's test 11 gets a `done`, so it tells the block boundary and the trim apart.

* 2026-12-10, agent (M5's team leader): the snapshot `stem_preview` stores half of the song, not 40%, so its band starts on a whole pixel.  Reason: CI's renderer gave 9 pixels of another colour with the band between pixels.  No threshold changed.
* 2026-12-10, agent (M5's team leader): the team leader made the snapshot fix and the fixes of round 3, not the implementer.  Reason: each was words, one test input and one helper call.
* 2026-12-10, agent (M5's team leader): the Safari failure of CI at the round 3 fix commit gets TD-127 and no change of code.  Reason: the evidence does not put its cause in this branch.  The orchestrator agreed, and ran the failed job again.
* 2026-12-10, agent (M5's team leader), after the intent review of M5: at `done` on the storage path, the preview lanes stay until the lanes of the stems show.  The page holds the preview in `StemApp::placing_preview` for that time, only for the open song.  A new song, the reset's stop and the arrival of the stems each end it.  This replaces the line above on `done`.  Reason: the finished waveforms left and came back, for a time that grows with the song.
* 2026-12-10, agent (M5's team leader), after the intent review of M5: `Link::stem_wave` takes the edge from `lanes_view`, so one value limits the fill, the band and the waveform.  This replaces the line above on `params.playable_edge(LIMIT_FRAMES)`.
* 2026-12-10, the maintainer, through the orchestrator: try to address TD-127 in this PR, if it is not much more work.
* 2026-12-10, agent (M5's team leader): TD-127 is closed.  The clear of the tests ends each open stream of the fake writer first, so a test that ends early, by a skip or by a failed assert, cannot block a later clear.  The manual end in `a_gone_session_ends_the_writes` left, since the clear has it.  `st_remove` logs a failed removal, and `test_wipe` logs the error's name and the folders left.  It does not panic: with a panic, 6 tests that pass today failed at a clear while their own read or write still ran, and a fix of each is more than the maintainer asked (TD-128).  Reason for the clear, not only the one test: each test that fails before its `write-end` has the same effect.  This replaces the line above on TD-127 with no change of code.
* 2026-12-10, agent (M5's team leader), review round 4 (finding 4-1): the start of a capture and the close of a song end each preview too, through `StemApp::song_changes`, which `open_song` also calls.  This replaces the sentence of Step 5 that these two "need no take".  Reason: "Listen…" is on while the page puts the stems in place, so a capture can start with a preview held.

## Outcomes and retrospective

Written 2026-12-10.

Achieved:

* While a separation of the open song runs, the page shows one preview lane for each stem under the lanes of the song.  Each draws the waveform of its stem to the stored frames, and the band "separating" from there to the song's end.
* The preview shows waveforms only.  A click on a preview lane seeks nothing, and the playhead does not cross it.  The end of a separation is as before.
* The preview is `listen::StemPreview`, native, with its own picker.  It uses `listen::StemOverviews`, `listen::LaneOverview` and `paint_growing_lane` of M4.
* The job owns the preview, and each posted job of the separator carries a sink: a link, a `Weak` of a preview, or nothing.  So an error, `unstored`, a stop of the worker, the reset and a new song each end the preview, and late peaks of an old job go nowhere.
* The storage path takes the peaks of each `stored`.  The memory path takes the two sides of each `segment` from the slices of `Assembly`, with no copy (MEM-1), and has no TD.
* Three repairs of M4: a stem's waveform of a growing song ends at the playable edge; `GrowingOverview::loudest()` replaces the fold in `app`; one lookup of a stem by its name.
* The log line of the stem lanes has no prefix of its own; the link adds "listen: " and the separator adds "separator: ".  `e2e separate` checks the first such line before the end of the separation.
* No wire message and no worker changed.
* The review had 3 rounds, 19 agents, 1,222,962 tokens and 27.5 wall minutes.  It confirmed 6 should-fix, none significant: 3 weak tests on VERIFY-1 and 3 doc sentences on DOC-1.
* After this retrospective was first written, the intent review and the maintainer's request on TD-127 gave 3 more rounds.  In all: 6 rounds, 33 agents, 1,842,563 tokens and 39.3 wall minutes.  Round 4 confirmed one bug of the fix that it reviewed (a capture that started after `done` kept the preview lanes) and two doc findings.  Round 5 confirmed one weak test.  Round 6 had no findings.
* TD-127 is closed: the tests' clear of storage ends each open stream of the fake writer first.  TD-128 is new.

Not achieved, or left for later:

* At `done`, the preview lanes left, and the page showed no stem until it had put the stems in place.  The intent review found it; review round 4 has the fix, and the preview lanes now stay for that time.
* A song that the user opens again while its job runs shows no preview lane.
* On the memory path, each `segment` scans the 6 stems on the main thread: about 9 ms for a default segment in a native build.  No browser measure exists.
* While a capture grows, a stem with fewer than 32,768 stored frames draws no waveform, since its waveform ends at the playable edge.
* A preview lane of the memory path never shows its last part of less than one column.
* No test fails when `Sense::hover()` of a preview lane changes; test 22 checks the effect.
* The tab route did not run (TD-109).  No e2e scenario ran in Safari.  The e2e scenarios did not run again after round 1's fixes.
* CI's Safari failed 9 tests one time at the last commit of the rounds (TD-127).  The cause was found after the retrospective, and TD-127 is closed; no run on CI's runner shows the fix yet.

To do differently:

* When a fix adds state that a change of the song must end, list each place that changes the song first.  The fix of the intent review cleared the held preview in `open_song` only, and round 4 found the start of a capture.  One function for each change of the song (`song_changes`) is the form that the first fix needed.
* Before a new check is made loud, run the whole suite with it.  A `test_wipe` that panics failed 6 tests that pass, at clears that always failed in silence.
* Put each edge of a new snapshot on a whole pixel from the start, and assert it.  The first `stem_preview` passed on the Mac and failed on CI's renderer.
* When a round's fix adds a rule to a check, search the docs for each text that lists the rules of that check.  Rounds 2 and 3 each confirmed a doc sentence that the round before made wrong.
* Read the result of each job of the last CI run that passed before a search for a cause.  That one fact, with the diff since, answered the Safari failure faster than the probe did.
* Give `CHROMEDRIVER` to each `web-test` command.  One run did not start without it.
* Wait in the foreground for an agent that makes a fix.  A hand-back while the implementer still worked cost one more exchange with the orchestrator.

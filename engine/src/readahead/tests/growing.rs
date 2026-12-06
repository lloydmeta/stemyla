//! The playable edge of a growing song (M3 of listen-along): the reader
//! wants no block at or past it, the player holds there and plays on when
//! the ready count grows, and after the end the player stops at the final
//! frames.

use super::*;
use crate::source::playable_edge;

/// The song's frames while it grows: a stand-in for the capture's limit.
const LIMIT: u64 = 400 * B;
/// The callback of the web output (`WEB_BUFFER_FRAMES`).
const WEB: usize = 3_072;
/// The stretchers that the app ships.
const SHIPPED: [StretcherKind; 2] = [StretcherKind::Varispeed, StretcherKind::Wsola];

/// A lane that counts each read of a frame at or past the playable edge
/// while the song grows.
struct Spy {
    inner: Arc<dyn StemSource>,
    params: Arc<SharedParams>,
    past: Arc<AtomicU64>,
}

impl StemSource for Spy {
    fn read(&self, from: u64, left: &mut [f32], right: &mut [f32]) {
        let edge = self.params.playable_edge(LIMIT);
        if self.params.growing() && from + left.len() as u64 > edge {
            self.past.fetch_add(1, Relaxed);
        }
        self.inner.read(from, left, right);
    }

    fn ready(&self, from: u64, frames: usize) -> bool {
        self.inner.ready(from, frames)
    }

    fn hint(&self, hint: Hint) {
        self.inner.hint(hint);
    }
}

/// A growing song of stored lanes, its player, and a reader that keeps up
/// before each callback.
struct Growing {
    files: Vec<Vec<u8>>,
    params: Arc<SharedParams>,
    ahead: Arc<ReadAhead>,
    player: Player,
    past: Arc<AtomicU64>,
    callback: usize,
}

impl Growing {
    /// A song whose lane files hold `file_frames` frames, with the ready
    /// count `ready`, playing.
    fn new(kind: StretcherKind, callback: usize, file_frames: usize, ready: u64) -> Self {
        let lanes = lanes(file_frames, 2, 1);
        let params = Arc::new(SharedParams::new(lanes.formats.len()));
        params.set_growing(true);
        params.set_ready(ready);
        let ahead = Arc::new(
            ReadAhead::new(&lanes.formats, LIMIT, Arc::clone(&params)).expect("the lanes fit"),
        );
        let past = Arc::new(AtomicU64::new(0));
        let sources = ahead
            .sources()
            .into_iter()
            .map(|inner| {
                Arc::new(Spy {
                    inner,
                    params: Arc::clone(&params),
                    past: Arc::clone(&past),
                }) as Arc<dyn StemSource>
            })
            .collect();
        let player = Player::with_sources(
            44_100,
            LIMIT as usize,
            Arc::clone(&params),
            kind.build(44_100),
            PlayerConfig::default(),
            sources,
        );
        params.playing.store(true, Relaxed);
        Self {
            files: lanes.files,
            params,
            ahead,
            player,
            past,
            callback,
        }
    }

    fn step(&mut self) {
        keep_up(&self.ahead, &self.files);
        self.player.render(self.callback);
    }

    /// Plays until `done` holds, for at most `most` callbacks.  Gives
    /// whether `done` held.
    fn play_until(&mut self, most: usize, done: impl Fn(&Self) -> bool) -> bool {
        for _ in 0..most {
            if done(self) {
                return true;
            }
            self.step();
        }
        done(self)
    }

    fn held(&self) -> u64 {
        self.params.held_frames.load(Relaxed)
    }

    fn playing(&self) -> bool {
        self.params.playing.load(Relaxed)
    }

    fn label(&self, kind: StretcherKind) -> String {
        let chip = self.params.chipmunk.load(Relaxed);
        format!(
            "{}, chipmunk {chip}, {} frames",
            kind.label(),
            self.callback
        )
    }

    /// No read past the edge, no underrun, no failed lane.
    fn assert_clean(&self, kind: StretcherKind) {
        let label = self.label(kind);
        assert_eq!(self.past.load(Relaxed), 0, "{label}: reads past the edge");
        assert_eq!(self.ahead.underruns(), 0, "{label}: underruns");
        assert_eq!(self.ahead.failed_lanes(), 0, "{label}: failed lanes");
    }
}

#[test]
fn the_edge_is_the_ready_count_in_whole_blocks_while_the_song_grows() {
    assert_eq!(playable_edge(LIMIT, 300_000, true), 294_912);
    assert_eq!(playable_edge(LIMIT, 300_000, true), 9 * B);
    assert_eq!(playable_edge(LIMIT, 0, true), 0);
    assert_eq!(playable_edge(5 * B, 9 * B, true), 5 * B);
    // A song that does not grow keeps its frames.
    assert_eq!(playable_edge(300_000, u64::MAX, false), 300_000);
    // After the end: the smaller of the frames and the ready count.
    assert_eq!(playable_edge(500_000, 300_000, false), 300_000);
    assert_eq!(playable_edge(200_000, 300_000, false), 200_000);
    let params = SharedParams::new(1);
    assert_eq!((params.ready(), params.growing()), (u64::MAX, false));
    assert_eq!(params.playable_edge(1_234), 1_234);
}

#[test]
fn the_reader_wants_no_block_at_or_past_the_edge() {
    let song = Growing::new(StretcherKind::Varispeed, 512, 20 * B as usize, 3 * B + 100);
    let ahead = &song.ahead;
    assert_eq!(ahead.edge(), 3 * B);
    assert_eq!(ahead.wanted(), [0, 1, 2]);
    // A seek past the edge wants nothing there.
    for source in ahead.sources() {
        source.hint(Hint::Seek(Some(10 * B)));
    }
    assert_eq!(ahead.wanted(), [0, 1, 2]);
    let mut read = Vec::new();
    while let Some(next) = ahead.next_read() {
        read.push(next.block);
        ahead.fill(next, |lanes| lanes.iter_mut().for_each(|l| l.fill(0)));
        assert!(read.len() <= 10, "the reader never stops: {read:?}");
    }
    assert_eq!(read, [0, 1, 2]);
    song.params.set_ready(5 * B);
    assert_eq!(ahead.next_read().map(|r| r.block), Some(3));
}

#[test]
fn a_held_block_at_the_edge_is_not_ready_after_the_ready_count_falls() {
    let song = Growing::new(StretcherKind::Varispeed, 512, 20 * B as usize, 3 * B);
    keep_up(&song.ahead, &song.files);
    let source = &song.ahead.sources()[0];
    assert!(source.ready(0, 100));
    assert!(source.ready(2 * B, B as usize));
    assert!(!source.ready(2 * B, B as usize + 1), "past the edge");
    song.params.set_ready(0);
    assert!(song.ahead.holds(0), "the slot still holds block 0");
    assert!(!source.ready(0, 100), "the edge is 0");
    song.params.set_ready(B);
    assert!(source.ready(0, 100));
    assert!(!source.ready(B, 1));
}

/// From frame 0, the chipmunk reads of 6,144 frames reach the edge (3 blocks)
/// exactly.  From frame 344, the last read before the edge starts 5,800
/// frames before it: a bound with no factor 2 lets that read pass the edge.
#[test]
fn a_growing_song_holds_at_the_edge_then_plays_on() {
    for (kind, chipmunk, start) in SHIPPED
        .into_iter()
        .flat_map(|kind| [(kind, false), (kind, true)])
        .flat_map(|(kind, chipmunk)| [(kind, chipmunk, 0), (kind, chipmunk, 344)])
    {
        let mut song = Growing::new(kind, WEB, 30 * B as usize, 3 * B + 100);
        song.params.chipmunk.store(chipmunk, Relaxed);
        song.params.playing.store(false, Relaxed);
        song.params.request_seek(start);
        song.step();
        song.params.playing.store(true, Relaxed);
        let label = format!("{}, from {start}", song.label(kind));
        assert!(
            song.play_until(400, |s| s.held() > 0),
            "{label}: no hold at the edge"
        );
        assert!(song.playing(), "{label}: stopped at the edge");
        let at = song.player.read_position();
        assert!(at <= 3 * B, "{label}: read to {at}, past the edge");
        assert!(at + B / 2 >= 3 * B, "{label}: held at {at}, early");
        let held = song.held();
        for _ in 0..20 {
            song.step();
        }
        assert!(song.held() > held, "{label}: the hold ended");
        assert_eq!(song.player.read_position(), at, "{label}: moved in a hold");
        assert!(song.playing(), "{label}: stopped in a hold");
        song.params.set_ready(6 * B + 5);
        assert!(
            song.play_until(400, |s| s.player.read_position() > 3 * B + B / 2),
            "{label}: did not play on"
        );
        assert!(song.playing(), "{label}: stopped");
        let held = song.held();
        assert!(
            song.play_until(400, |s| s.held() > held),
            "{label}: no hold at the new edge"
        );
        assert!(song.player.read_position() <= 6 * B);
        assert!(song.playing(), "{label}: stopped at the new edge");
        song.assert_clean(kind);
    }
}

#[test]
fn a_growing_song_whose_ready_count_stays_ahead_never_holds() {
    for kind in SHIPPED {
        for chipmunk in [false, true] {
            for callback in [512, WEB] {
                let mut song = Growing::new(kind, callback, 40 * B as usize, 2 * B);
                song.params.chipmunk.store(chipmunk, Relaxed);
                for _ in 0..(20 * B as usize / callback) {
                    let ready = song.player.read_position() + B + 20_000;
                    song.params.set_ready(ready);
                    song.step();
                }
                let label = song.label(kind);
                assert!(song.player.read_position() > 4 * B, "{label}: did not play");
                assert_eq!(song.held(), 0, "{label}: held");
                assert!(song.playing(), "{label}: stopped");
                song.assert_clean(kind);
            }
        }
    }
}

#[test]
fn after_the_end_the_player_stops_at_the_final_frames() {
    let last = 6 * B - 100;
    for kind in SHIPPED {
        let mut song = Growing::new(kind, WEB, 10 * B as usize, last);
        let label = song.label(kind);
        assert!(song.play_until(400, |s| s.held() > 0), "{label}: no hold");
        song.params.set_growing(false);
        assert_eq!(song.ahead.edge(), last);
        assert!(
            song.play_until(400, |s| !s.playing()),
            "{label}: did not stop at the final frames"
        );
        assert!(song.params.playhead() >= last, "{label}: stopped early");
        assert_eq!(song.ahead.underruns(), 0, "{label}: underruns");
        song.params.request_seek(last + 10 * B);
        song.step();
        assert_eq!(
            song.player.read_position(),
            last,
            "{label}: a seek past the end"
        );
    }
}

#[test]
fn a_loop_that_ends_a_crossfade_before_the_edge_loops_while_the_song_grows() {
    let xf = PlayerConfig::default().crossfade as u64;
    for kind in SHIPPED {
        let mut song = Growing::new(kind, WEB, 40 * B as usize, 4 * B);
        let (start, end) = (B, 4 * B - xf);
        song.params.set_loop(start, end);
        let (mut laps, mut last, mut callbacks) = (0, 0, 0);
        while laps < 10 && callbacks < 2_000 {
            if laps >= 5 && callbacks % 30 == 29 {
                let ready = song.params.ready() + B;
                song.params.set_ready(ready.min(30 * B));
            }
            song.step();
            callbacks += 1;
            let head = song.params.playhead();
            if head < last {
                laps += 1;
            }
            last = head;
        }
        let label = song.label(kind);
        assert_eq!(laps, 10, "{label}: laps in {callbacks} callbacks");
        assert_eq!(song.held(), 0, "{label}: held");
        song.assert_clean(kind);
    }
}

/// The frames of one step of the separation, and the callbacks of the web
/// output in its time.
const STEP: u64 = 294_400;
const STEP_CALLBACKS: usize = STEP as usize / WEB;

/// Plays `steps` steps of the separation at `tempo`: the ready count grows
/// by one step after each step's time.  Gives the lag behind the ready
/// count after each step.
fn play_steps(song: &mut Growing, steps: usize) -> Vec<u64> {
    let mut lags = Vec::new();
    for _ in 0..steps {
        for _ in 0..STEP_CALLBACKS {
            song.step();
        }
        let ready = song.params.ready() + STEP;
        song.params.set_ready(ready);
        lags.push(ready.saturating_sub(song.params.playhead()));
    }
    lags
}

#[test]
fn a_slow_tempo_falls_behind_and_a_fast_one_holds_at_the_edge() {
    for kind in SHIPPED {
        let mut slow = Growing::new(kind, WEB, 60 * B as usize, 2 * STEP);
        slow.params.set_tempo(0.75);
        let lags = play_steps(&mut slow, 4);
        let label = slow.label(kind);
        assert!(
            lags.windows(2).all(|w| w[1] > w[0]),
            "{label}: lags {lags:?}"
        );
        assert_eq!(slow.held(), 0, "{label}: held at 0.75");
        slow.assert_clean(kind);

        let mut fast = Growing::new(kind, WEB, 60 * B as usize, STEP);
        fast.params.set_tempo(1.25);
        play_steps(&mut fast, 4);
        let held = fast.held();
        assert!(held > 0, "{label}: no hold at 1.25");
        let at = fast.player.read_position();
        play_steps(&mut fast, 1);
        assert!(fast.player.read_position() > at, "{label}: did not play on");
        assert!(fast.playing(), "{label}: stopped at 1.25");
        fast.assert_clean(kind);
    }
}

#[test]
fn a_seek_back_while_the_player_holds_at_the_edge_jumps_at_once() {
    for kind in SHIPPED {
        let mut song = Growing::new(kind, WEB, 10 * B as usize, 3 * B);
        let label = song.label(kind);
        assert!(song.play_until(400, |s| s.held() > 0), "{label}: no hold");
        song.params.request_seek(B);
        song.step();
        let at = song.player.read_position();
        assert!(
            (B..2 * B).contains(&at),
            "{label}: read at {at} after a seek to {B}"
        );
        let held = song.held();
        song.step();
        assert!(song.player.read_position() > at, "{label}: did not play");
        assert_eq!(song.held(), held, "{label}: held after the seek");
        song.assert_clean(kind);
    }
}

/// After `done`, a player that holds at the rounded edge holds until the
/// reader fills the last part block, then plays on to the end (review
/// round 1 of M3, finding 1-4).
#[test]
fn after_the_end_a_hold_at_the_rounded_edge_waits_for_the_last_block() {
    let last = 6 * B - 100;
    for kind in SHIPPED {
        for chipmunk in [false, true] {
            let mut song = Growing::new(kind, WEB, 10 * B as usize, last);
            song.params.chipmunk.store(chipmunk, Relaxed);
            let label = song.label(kind);
            assert!(song.play_until(400, |s| s.held() > 0), "{label}: no hold");
            assert!(
                song.player.read_position() <= 5 * B,
                "{label}: past the edge"
            );
            song.params.set_growing(false);
            let held = song.held();
            for _ in 0..6 {
                song.player.render(WEB);
            }
            assert_eq!(
                song.ahead.underruns(),
                0,
                "{label}: underruns before the read"
            );
            assert_eq!(song.held(), held + 6 * WEB as u64, "{label}: did not hold");
            assert!(song.playing(), "{label}: stopped in the hold");
            assert!(
                song.play_until(400, |s| !s.playing()),
                "{label}: did not play on to the end"
            );
            assert!(song.params.playhead() >= last, "{label}: stopped early");
            song.assert_clean(kind);
        }
    }
}

/// A reader that lags inside the edge makes a growing song hold, with no
/// underrun, until the reader fills the run (review round 1 of M3,
/// finding 1-15).
#[test]
fn a_reader_that_lags_inside_the_edge_makes_the_player_hold() {
    for kind in SHIPPED {
        for chipmunk in [false, true] {
            let mut song = Growing::new(kind, WEB, 60 * B as usize, 50 * B);
            song.params.chipmunk.store(chipmunk, Relaxed);
            let label = song.label(kind);
            keep_up(&song.ahead, &song.files);
            for _ in 0..(40 * B as usize / WEB) {
                song.player.render(WEB);
            }
            let at = song.player.read_position();
            assert!(song.held() > 0, "{label}: no hold at {at}");
            assert!(at < 50 * B, "{label}: held at the edge, not inside it");
            assert!(
                at > 4 * B,
                "{label}: held at {at}, before the held blocks end"
            );
            assert_eq!(song.ahead.underruns(), 0, "{label}: underruns");
            assert!(song.playing(), "{label}: stopped in the hold");
            assert!(
                song.play_until(400, |s| s.player.read_position() > at + 2 * B),
                "{label}: did not play on"
            );
            song.assert_clean(kind);
        }
    }
}

/// A growing song with a loop longer than the read-ahead buffer loops
/// with no read past the edge, no underrun, and no hold that never ends.
#[test]
fn a_long_loop_loops_while_the_song_grows() {
    for kind in SHIPPED {
        let mut song = Growing::new(kind, WEB, 60 * B as usize, 40 * B);
        song.params.set_loop(B, 31 * B);
        let (mut laps, mut last, mut callbacks) = (0, 0, 0);
        while laps < 3 && callbacks < 4_000 {
            song.step();
            callbacks += 1;
            let head = song.params.playhead();
            if head < last {
                laps += 1;
            }
            last = head;
        }
        let label = song.label(kind);
        assert_eq!(laps, 3, "{label}: laps in {callbacks} callbacks");
        song.assert_clean(kind);
    }
}

/// While the song grows, the callback's read past the edge is a miss: the
/// read reaches the song's frames, not the edge (review round 2 of M3,
/// finding 2-2).
#[test]
fn a_read_past_the_edge_while_the_song_grows_counts_an_underrun() {
    let song = Growing::new(StretcherKind::Varispeed, WEB, 10 * B as usize, 3 * B);
    keep_up(&song.ahead, &song.files);
    let source = &song.ahead.sources()[0];
    let (mut left, mut right) = (vec![1.0; 200], vec![1.0; 200]);
    source.read(3 * B - 100, &mut left, &mut right);
    assert_eq!(song.ahead.underruns(), 1, "a read past the edge");
    assert!(
        left[100..].iter().chain(&right[100..]).all(|&s| s == 0.0),
        "the frames past the edge play as silence"
    );
}

/// While the song grows, a seek past the edge waits as a held seek: the
/// old position plays, and the player reads nothing past the edge.  When
/// the ready count passes the target, the seek jumps there (review round
/// 2 of M3, finding 2-2).
#[test]
fn a_seek_past_the_edge_while_the_song_grows_waits_as_a_held_seek() {
    for kind in SHIPPED {
        let mut song = Growing::new(kind, WEB, 30 * B as usize, 10 * B);
        let label = song.label(kind);
        assert!(
            song.play_until(400, |s| s.player.read_position() > B),
            "{label}: did not play"
        );
        let at = song.player.read_position();
        song.params.request_seek(20 * B);
        for _ in 0..10 {
            song.step();
        }
        let held_seeks = song.params.held_seeks.load(Relaxed);
        assert_eq!(held_seeks, 1, "{label}: held seeks");
        let now = song.player.read_position();
        assert!(now > at, "{label}: the old position did not play");
        assert!(now < 10 * B, "{label}: read at {now}, past the edge");
        song.params.set_ready(25 * B);
        assert!(
            song.play_until(400, |s| s.player.read_position() >= 20 * B),
            "{label}: the seek did not jump"
        );
        assert_eq!(song.held(), 0, "{label}: held");
        song.assert_clean(kind);
    }
}

/// Each lane failed: a failed lane is always ready, so only the growing
/// term of `Player::at_edge` holds the player at the playable edge.  The
/// player holds there and reads nothing past it (review round 3 of M4,
/// finding 3-4).
#[test]
fn with_each_lane_failed_a_growing_song_holds_at_the_edge() {
    for kind in SHIPPED {
        let mut song = Growing::new(kind, WEB, 30 * B as usize, 3 * B + 100);
        for lane in 0..3 {
            song.ahead.fail_lane(lane);
        }
        let label = song.label(kind);
        assert!(
            song.play_until(400, |s| s.held() > 0),
            "{label}: did not hold at the edge"
        );
        for _ in 0..10 {
            song.step();
        }
        let at = song.player.read_position();
        assert!(
            at <= 3 * B,
            "{label}: read at {at}, past the edge {}",
            3 * B
        );
        assert_eq!(song.past.load(Relaxed), 0, "{label}: reads past the edge");
    }
}

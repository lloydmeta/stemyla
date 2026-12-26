//! Native tests of the extension point (`app::extension`) with a fake
//! extension: the peaks and the mix that it reads, and the mix that it
//! sets.  The browser tests of the rest are in `app/src/extension_tests.rs`.
#![cfg(not(target_arch = "wasm32"))]

use app::StemApp;
use app::egui;
use app::extension::{Extension, Host, LaneMix, Mix};
use app::lanes::{LaneAudio, Overview, Shown};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use engine::{Song, Stem};
use std::cell::RefCell;
use std::rc::Rc;

/// The name of a lane, its peaks, and whether it is here.
type SeenLane = (String, Vec<(f32, f32)>, bool);

/// What the fake extension read in its last frame, with no borrow.
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    load: u64,
    id: Option<String>,
    copy_of: Option<String>,
    title: String,
    rate: u32,
    frames: usize,
    lanes: Vec<SeenLane>,
    mix: Mix,
}

/// What the test and its extension share.
#[derive(Default)]
struct Shared {
    calls: usize,
    seen: Option<Seen>,
    /// A mix that the extension sets in its next frame.
    set: Option<Mix>,
}

struct Fake(Rc<RefCell<Shared>>);

impl Extension for Fake {
    fn ui(&mut self, ui: &mut egui::Ui, host: &mut Host<'_>) {
        let mut shared = self.0.borrow_mut();
        shared.calls += 1;
        ui.label("beachape");
        if let Some(mix) = shared.set.take() {
            host.set_mix(&mix);
        }
        shared.seen = host.song().map(|song| Seen {
            load: song.load,
            id: song.id.map(String::from),
            copy_of: song.copy_of.map(String::from),
            title: song.title.to_string(),
            rate: song.sample_rate,
            frames: song.frames,
            lanes: song
                .lanes
                .iter()
                .map(|l| (l.name.to_string(), Vec::from(l.peaks), l.here))
                .collect(),
            mix: song.mix,
        });
    }
}

fn harness(song: Option<Song>) -> (Harness<'static, StemApp>, Rc<RefCell<Shared>>) {
    let shared = Rc::<RefCell<Shared>>::default();
    let fake = Fake(Rc::clone(&shared));
    let mut h = Harness::builder()
        .with_size([1100.0, 600.0])
        .with_pixels_per_point(1.0)
        .build_eframe(move |cc| {
            let mut app = StemApp::new(cc).with_extension(Box::new(fake));
            app.want_device = false; // tests never touch audio hardware
            if let Some(song) = song {
                app.open_memory_song(song);
            }
            app
        });
    h.run();
    (h, shared)
}

const FRAMES: usize = 20_000;

/// Two stems, "bass" twice as loud as "vocals".
fn song() -> Song {
    let stem = |name: &str, peak: f32| {
        let wave: Vec<f32> = (0..FRAMES)
            .map(|i| peak * (0.01 * i as f32).sin())
            .collect();
        Stem {
            name: name.into(),
            left: wave.clone().into(),
            right: wave.into(),
        }
    };
    Song {
        sample_rate: 44_100,
        frames: FRAMES,
        stems: vec![stem("bass", 0.5), stem("vocals", 0.25)],
    }
}

fn lane(name: &str, volume: f32, muted: bool) -> LaneMix {
    LaneMix {
        name: name.into(),
        volume,
        muted,
    }
}

fn seen(shared: &Rc<RefCell<Shared>>) -> Seen {
    shared
        .borrow()
        .seen
        .clone()
        .expect("the extension sees a song")
}

/// With no song, the app still calls the extension, which draws in the top
/// bar and sees no song.
#[test]
fn an_extension_draws_and_sees_no_song_before_one_opens() {
    let (h, shared) = harness(None);
    let label = h.get_by_label("beachape").rect();
    assert!(shared.borrow().calls > 0, "the app calls the extension");
    assert!(label.bottom() < 100.0, "in the top bar: {label:?}");
    assert_eq!(shared.borrow().seen, None);
}

/// The extension sees each stem with the columns of its lane, and the mix
/// that a new song starts with.  The mix lane is not one of its lanes.  A
/// native song has no name, no session and no key.
#[test]
fn an_extension_sees_the_peaks_and_the_mix() {
    let (h, shared) = harness(Some(song()));
    let seen = seen(&shared);
    let columns: Vec<_> = h.state().lanes[1..]
        .iter()
        .map(|l| (l.name.clone(), l.columns.clone(), true))
        .collect();
    assert_eq!((seen.rate, seen.frames), (44_100, FRAMES));
    assert_eq!(seen.title, "song");
    assert_eq!((&seen.id, &seen.copy_of), (&None, &None));
    assert_eq!(seen.lanes, columns);
    let loudest = |k: usize| {
        let peaks: &Vec<(f32, f32)> = &seen.lanes[k].1;
        peaks.iter().fold(0.0f32, |most, p| most.max(p.1))
    };
    assert!((loudest(0) - 0.5).abs() < 0.01, "{}", loudest(0));
    assert!((loudest(1) - 0.25).abs() < 0.01, "{}", loudest(1));
    assert_eq!(
        seen.mix,
        Mix {
            tempo: 1.0,
            looped: None,
            lanes: vec![lane("bass", 1.0, false), lane("vocals", 1.0, false)],
        }
    );
}

/// A change of the mix by the person shows in the next frame, with the
/// same `load`.
#[test]
fn an_extension_sees_a_later_change_of_the_mix() {
    let (mut h, shared) = harness(Some(song()));
    let load = seen(&shared).load;
    let params = h.state().params.clone().expect("a song");
    params.set_volume(0, 0.5);
    params.set_muted(1, true);
    params.set_loop(1_000, 9_000);
    params.set_tempo(0.75);
    h.run();
    let seen = seen(&shared);
    assert_eq!(seen.load, load, "no new load");
    assert_eq!(
        seen.mix,
        Mix {
            tempo: 0.75,
            looped: Some((1_000, 9_000)),
            lanes: vec![lane("bass", 0.5, false), lane("vocals", 1.0, true)],
        }
    );
}

/// `set_mix` sets each lane by its name, the loop and the tempo.  A lane
/// that it does not name stays, and a name that the song lacks does
/// nothing.  The next song keeps the tempo.
#[test]
fn an_extension_sets_the_mix_and_the_tempo_of_the_page() {
    let (mut h, shared) = harness(Some(song()));
    let load = seen(&shared).load;
    h.state().params.clone().expect("a song").set_volume(0, 0.5);
    shared.borrow_mut().set = Some(Mix {
        tempo: 1.25,
        looped: Some((2_000, 4_000)),
        lanes: vec![lane("lloyd", 0.1, true), lane("vocals", 1.5, true)],
    });
    h.run();
    let set = seen(&shared);
    assert_eq!(set.load, load, "no new load");
    assert_eq!(
        set.mix,
        Mix {
            tempo: 1.25,
            looped: Some((2_000, 4_000)),
            lanes: vec![lane("bass", 0.5, false), lane("vocals", 1.5, true)],
        }
    );
    assert_eq!(h.state().tempo_pct, 125.0, "the slider");
    shared.borrow_mut().set = Some(Mix {
        tempo: 9.0,
        looped: None,
        lanes: Vec::new(),
    });
    h.run();
    assert_eq!(seen(&shared).mix.looped, None, "no loop clears the loop");
    assert_eq!(h.state().tempo_pct, 150.0, "the fastest of the slider");
    h.state_mut().open_memory_song(song());
    h.run();
    let next = seen(&shared);
    assert!(next.load > load, "a new load");
    assert_eq!(next.mix.tempo, 1.5, "a later load keeps the tempo");
    assert_eq!(next.mix.lanes[1], lane("vocals", 1.0, false));
}

/// Classic drums add a lane and reset the mix of the same song, so the
/// extension sees a new `load`.
#[test]
fn classic_drums_give_a_new_load() {
    let (mut h, shared) = harness(Some(song()));
    let before = seen(&shared);
    h.state().params.clone().expect("a song").set_volume(0, 0.5);
    h.get_by_label("Classic drums").click();
    h.step();
    let start = std::time::Instant::now();
    while h.state().lanes.len() < 4 {
        assert!(start.elapsed().as_secs() < 120, "no classic drums");
        std::thread::sleep(std::time::Duration::from_millis(20));
        h.step();
    }
    h.run();
    let after = seen(&shared);
    assert!(after.load > before.load, "a new load");
    assert_eq!(
        after.mix.lanes,
        [
            lane("bass", 1.0, false),
            lane("vocals", 1.0, false),
            lane("classic drums", 1.0, true),
        ]
    );
}

/// A stem that did not arrive has the lane of its peaks, plays silence, and
/// turns off the controls that read each lane.  The extension still sees
/// the song, and sets its mix.
#[test]
fn a_missing_stem_draws_its_peaks_and_turns_off_the_readers_of_each_lane() {
    let (mut h, shared) = harness(None);
    let peaks = vec![(-0.25, 0.5); 100];
    let mut shown = Shown::in_memory(song());
    shown.lanes[1].audio = LaneAudio::Arriving(Rc::new(Overview {
        columns: peaks.clone(),
        scale: 2.0,
    }));
    h.state_mut().open_song(shown);
    let mut mix = {
        h.run();
        seen(&shared).mix
    };
    mix.lanes[0].muted = true;
    shared.borrow_mut().set = Some(mix.clone());
    h.run();
    let seen = seen(&shared);
    let last = &seen.lanes[1];
    assert_eq!(seen.lanes.len(), 2);
    assert_eq!((last.0.as_str(), last.2), ("vocals", false));
    assert_eq!(last.1, peaks);
    assert!(seen.lanes[0].2, "the bass is here");
    assert_eq!(seen.mix, mix);
    let off = |label: &str| h.get_by_label(label).accesskit_node().is_disabled();
    assert_eq!(
        ["Classic drums", "Spectrograms"].map(off),
        [true, true],
        "the readers of each lane"
    );
    assert!(!h.state().growing_now());
    // No mix is made of a part of the stems.
    assert!(h.state().lanes[0].columns.is_empty(), "the mix lane");
    let Some(app::Output::Silent(player)) = &mut h.state_mut().output else {
        panic!("a silent output");
    };
    player
        .params()
        .playing
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let [left, _] = player.render(8_192);
    // The mute of the bass fades it out first.
    let silent = left[4_096..].iter().all(|x| *x == 0.0);
    assert!(silent, "the missing stem is silent");
}

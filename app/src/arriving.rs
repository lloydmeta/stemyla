//! The page side of a copy ([`crate::copies`]): the open of a new copy, the
//! stems that the extension gives, and their arrival in the shown song.

use super::*;
use crate::extension::NewCopy;
use std::future::Future;

/// The song of a copy after a stem of it came to browser storage.
pub(crate) struct Arrival {
    session: String,
    song: Shown,
}

/// How a lane plays, which an arrival carries by the name of the lane.
struct LaneControls {
    name: String,
    volume: f32,
    muted: bool,
    soloed: bool,
}

impl StemApp {
    /// Makes the session of `new`, and opens it as the Storage menu opens a
    /// song.  With an `Err`, no session stays.  A reset that keeps the songs
    /// can keep the session too.
    pub(crate) fn open_copy(
        &mut self,
        new: NewCopy,
    ) -> impl Future<Output = Result<String, String>> + 'static + use<> {
        self.open_session(None, Box::pin(store::copies::make(new)))
    }

    /// Gives `file` to the copy `id` as its stem `stem`.  The work needs no
    /// frame.  The next frame puts the stem into the shown song.
    pub(crate) fn give_stem(
        &mut self,
        id: &str,
        stem: &str,
        file: web_sys::Blob,
    ) -> impl Future<Output = Result<(), String>> + 'static + use<> {
        let decoder = self.decoder.clone();
        let given = store::copies::give(id, stem.into(), file, decoder.clone());
        let (pending, repaint, session) = (self.pending.clone(), self.ctx.clone(), id.to_string());
        let (answer, done) = extension::answer();
        wasm_bindgen_futures::spawn_local(async move {
            let given = match given.await {
                Ok(_) if resetting(&decoder) => Err("a reset stopped the stem".into()),
                given => given.map_err(|e| format!("{e:#}")),
            };
            answer.give(given.map(|song| {
                pending
                    .borrow_mut()
                    .arrivals
                    .push(Arrival { session, song });
            }));
            if let Some(ctx) = &repaint {
                ctx.request_repaint();
            }
        });
        done
    }

    /// Removes copies until they fit in `bytes`, as [`store::copies::trim`]
    /// says.  The work needs no frame.
    pub(crate) fn trim_copies(&mut self, bytes: u64) -> impl Future<Output = ()> + 'static + use<> {
        self.release_copies();
        let (pending, repaint) = (self.pending.clone(), self.ctx.clone());
        let (answer, done) = extension::answer();
        wasm_bindgen_futures::spawn_local(async move {
            store::copies::trim(bytes).await;
            refresh_storage(&pending).await;
            answer.give(Ok(()));
            if let Some(ctx) = &repaint {
                ctx.request_repaint();
            }
        });
        async {
            let _ = done.await;
        }
    }

    /// Lets another tab remove each copy that this page does not use.  First,
    /// it tells the store which session shows.  The song before a capture can
    /// show again, so a capture releases none.
    pub(crate) fn release_copies(&self) {
        store::copies::set_shown(self.session.clone());
        if !self.listening() {
            store::copies::release_unused();
        }
    }

    /// Puts each arrival into the shown song, if it is the song of its
    /// session and has more stems here.  An arrival for a song that opens
    /// now waits, since that open can have read the files before the stem.
    pub(crate) fn stems_arrive(&mut self, arrivals: Vec<Arrival>) {
        for arrival in arrivals {
            if self.reset_started() {
                return;
            }
            if self.session.as_deref() != Some(&arrival.session) {
                if store::protected(&arrival.session) {
                    self.pending.borrow_mut().arrivals.push(arrival);
                }
                continue;
            }
            let more = self.song.as_ref().is_some_and(|song| {
                song.arriving() && song.lanes_here() < arrival.song.lanes_here()
            });
            if more {
                self.stem_arrives(arrival.song);
            }
        }
    }

    /// Loads `song`, the shown song with one more stem, and carries how the
    /// song and each lane play.  The status line stays.
    fn stem_arrives(&mut self, song: Shown) {
        let controls = self.controls_by_name();
        let chipmunk = self.params.as_ref().map(|p| p.chipmunk.load(Relaxed));
        let status = std::mem::take(&mut self.status);
        self.arrivals += 1;
        let set_controls = |song: &Shown, params: &SharedParams| {
            params.chipmunk.store(chipmunk.unwrap_or_default(), Relaxed);
            for lane in controls {
                if let Some(i) = song.stem_index(&lane.name) {
                    params.set_volume(i, lane.volume);
                    params.set_muted(i, lane.muted);
                    params.set_soloed(i, lane.soloed);
                }
            }
        };
        self.carry_across(
            |carried| carried,
            |app| app.load_song_with(song, None, set_controls),
        );
        self.status = status;
    }

    fn controls_by_name(&self) -> Vec<LaneControls> {
        let (Some(song), Some(params)) = (&self.song, &self.params) else {
            return Vec::new();
        };
        let lanes = song.lanes.iter().enumerate();
        lanes
            .map(|(i, lane)| LaneControls {
                name: lane.name.clone(),
                volume: params.stems[i].volume.get(),
                muted: params.is_muted(i),
                soloed: params.is_soloed(i),
            })
            .collect()
    }
}

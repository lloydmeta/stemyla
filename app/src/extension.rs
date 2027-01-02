//! The extension point: a page of another crate adds its own controls to
//! the app.  [`start_web_with`] starts the app with an [`Extension`], which
//! the app calls in each frame.  The extension reads and changes the app
//! only through its [`Host`].  `start_web` starts the app with none.

use crate::StemApp;
use crate::lanes::LaneAudio;
use eframe::egui;

#[cfg(target_arch = "wasm32")]
pub use web::*;

/// The frames that a decoded MP3 of the app starts late.
pub use stem_protocol::encode::MP3_DELAY;

/// What a page adds to the app.
pub trait Extension {
    /// The app calls it one time in each frame, in the top bar.
    fn ui(&mut self, ui: &mut egui::Ui, host: &mut Host<'_>);
}

/// The app, as an [`Extension`] sees it in one frame.
pub struct Host<'a> {
    app: &'a mut StemApp,
    ctx: egui::Context,
}

/// The shown song.
#[derive(Clone, Debug, PartialEq)]
pub struct SongView<'a> {
    /// A new number after each load that resets the mix, also of the same
    /// song.  A stem that arrives keeps the number and the mix.
    pub load: u64,
    /// Its session in browser storage.
    pub id: Option<&'a str>,
    /// The key that the extension gave, for a copy.
    pub copy_of: Option<&'a str>,
    pub title: &'a str,
    pub sample_rate: u32,
    pub frames: usize,
    pub lanes: Vec<LaneView<'a>>,
    pub mix: Mix,
}

/// One lane of the shown song.  The mix lane is not one of them.
#[derive(Clone, Debug, PartialEq)]
pub struct LaneView<'a> {
    pub name: &'a str,
    /// The smallest and the largest sample of each column.
    pub peaks: &'a [(f32, f32)],
    /// False for a stem that did not arrive.
    pub here: bool,
}

/// A song that [`Host::open_copy`] makes.
#[derive(Clone, Debug)]
pub struct NewCopy {
    /// The name that the extension gives the copy.
    pub key: String,
    pub title: String,
    /// The frames of the song at 44.1 kHz.  Each stem is cut or padded to
    /// them.
    pub frames: usize,
    pub stems: Vec<CopyStem>,
}

/// A stem of a [`NewCopy`], which [`Host::give_stem`] gives later.
#[derive(Clone, Debug)]
pub struct CopyStem {
    pub name: String,
    /// The extension of its file, such as `flac`.
    pub extension: String,
    /// The smallest and the largest sample of each column, in one column
    /// or more.  The app fits them to the columns of the song.
    pub peaks: Vec<(f32, f32)>,
}

/// How the shown song plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Mix {
    /// 1.0 is the speed of the song.
    pub tempo: f32,
    /// The first frame of the loop, and the frame after its last.
    pub looped: Option<(u64, u64)>,
    pub lanes: Vec<LaneMix>,
}

/// How one lane plays.
#[derive(Clone, Debug, PartialEq)]
pub struct LaneMix {
    pub name: String,
    pub volume: f32,
    pub muted: bool,
}

impl StemApp {
    /// The app with `extension`, which each frame calls.
    pub fn with_extension(self, extension: Box<dyn Extension>) -> Self {
        Self {
            extension: Some(extension),
            ..self
        }
    }

    /// Calls the extension, if there is one.  The extension leaves the app
    /// for the call, so that its [`Host`] can borrow the app.
    pub(crate) fn extension_ui(&mut self, ui: &mut egui::Ui) {
        let Some(mut extension) = self.extension.take() else {
            return;
        };
        let ctx = ui.ctx().clone();
        extension.ui(ui, &mut Host { app: self, ctx });
        self.extension = Some(extension);
    }
}

impl Host<'_> {
    /// The shown song.  `None` with no song, and while a song grows.
    pub fn song(&self) -> Option<SongView<'_>> {
        let app = &*self.app;
        if app.growing_now() {
            return None;
        }
        let (song, params) = (app.song.as_ref()?, app.params.as_ref()?);
        // Each lane but the mix lane, in the order of the song's lanes.
        let lanes = app.lanes.iter().filter_map(|lane| Some((lane, lane.stem?)));
        let here = |stem: usize| !matches!(song.lanes[stem].audio, LaneAudio::Arriving(_));
        Some(SongView {
            load: app.lanes_generation - app.arrivals,
            id: app.shown_session(),
            copy_of: app.shown_copy(),
            title: app.title(),
            sample_rate: song.sample_rate,
            frames: song.frames,
            lanes: lanes
                .map(|(lane, stem)| LaneView {
                    name: &lane.name,
                    peaks: &lane.columns,
                    here: here(stem),
                })
                .collect(),
            mix: Mix {
                tempo: params.tempo(),
                looped: params.loop_region(),
                lanes: song
                    .lanes
                    .iter()
                    .enumerate()
                    .map(|(i, lane)| LaneMix {
                        name: lane.name.clone(),
                        volume: params.stems[i].volume.get(),
                        muted: params.is_muted(i),
                    })
                    .collect(),
            },
        })
    }

    /// Sets the mix of the shown song, and the tempo of the page with it.
    /// A lane that `mix` does not name stays.
    pub fn set_mix(&mut self, mix: &Mix) {
        if self.app.growing_now() {
            return;
        }
        let (Some(song), Some(params)) = (&self.app.song, &self.app.params) else {
            return;
        };
        for set in &mix.lanes {
            if let Some(i) = song.lanes.iter().position(|lane| lane.name == set.name) {
                params.set_volume(i, set.volume);
                params.set_muted(i, set.muted);
            }
        }
        match mix.looped {
            Some((start, end)) => params.set_loop(start, end.min(song.frames as u64)),
            None => params.clear_loop(),
        }
        params.set_tempo(mix.tempo);
        // The slider, which the next load reads.
        self.app.tempo_pct = params.tempo() * 100.0;
        self.ctx.request_repaint();
    }
}

#[cfg(target_arch = "wasm32")]
#[cfg_attr(mutants, mutants::skip)]
mod web {
    use super::*;
    use crate::encodes::Order;
    use crate::{MixRecipe, SaveSource};
    use std::cell::RefCell;
    use std::future::Future;
    use std::rc::Rc;
    use std::task::{Poll, Waker};

    pub use crate::unfinished::Unfinished;

    /// Why a call refuses while a reset runs: a delete of all data, or
    /// "Refresh app files and reload".
    const RESETTING: &str = "The page resets now.";

    /// The format of an encoded lane.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum LaneFormat {
        /// 16 bits.
        Flac,
        /// AAC-LC at 256 kbit/s, in an M4A.
        Aac,
        Mp3 {
            kbps: u32,
        },
    }

    /// Gives one result to the future that [`answer`] made with it.  A drop
    /// with no result gives `Err`, so each future ends.
    pub(crate) struct Answer<T>(Rc<RefCell<Slot<T>>>);

    struct Slot<T> {
        result: Option<Result<T, String>>,
        waker: Option<Waker>,
    }

    /// An [`Answer`] and the future of its result.  The future does not
    /// need a frame.
    pub(crate) fn answer<T>() -> (Answer<T>, impl Future<Output = Result<T, String>>) {
        let slot = Rc::new(RefCell::new(Slot {
            result: None,
            waker: None,
        }));
        let answer = Answer(Rc::clone(&slot));
        let future = std::future::poll_fn(move |cx| {
            let mut slot = slot.borrow_mut();
            match slot.result.take() {
                Some(result) => Poll::Ready(result),
                None => {
                    slot.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        });
        (answer, future)
    }

    impl<T> Answer<T> {
        /// Ends the future with `result`.
        pub(crate) fn give(self, result: Result<T, String>) {
            self.0.borrow_mut().result = Some(result);
        }
    }

    impl<T> Drop for Answer<T> {
        fn drop(&mut self) {
            let waker = {
                let mut slot = self.0.borrow_mut();
                slot.result
                    .get_or_insert_with(|| Err("The work stopped.".into()));
                slot.waker.take()
            };
            if let Some(waker) = waker {
                waker.wake();
            }
        }
    }

    /// Starts the app with `extension`, as `start_web` starts it with none.
    pub fn start_web_with(extension: Box<dyn Extension>) {
        crate::start(Some(extension));
    }

    /// A song in browser storage.
    #[derive(Clone, Debug, PartialEq)]
    pub struct KeptSong<'a> {
        pub id: &'a str,
        /// The key that the extension gave, for a copy.
        pub copy_of: Option<&'a str>,
    }

    impl Host<'_> {
        /// The songs in browser storage.  `None` until the page has read
        /// them.
        pub fn kept(&self) -> Option<Vec<KeptSong<'_>>> {
            // As the Storage menu, it leaves out the session that a capture
            // writes now.
            let capturing = self.app.listen.session();
            self.app.sessions_read.then(|| {
                self.app
                    .sessions
                    .iter()
                    .filter(|(id, _)| Some(id) != capturing.as_ref())
                    .map(|(id, _)| KeptSong {
                        id,
                        copy_of: self.app.copies.get(id).map(String::as_str),
                    })
                    .collect()
            })
        }

        /// The work of the app that a reload of the page loses now.  Each
        /// kind is there one time, in the order of [`Unfinished`].  With no
        /// work, the list is empty.  An extension can call it in each frame,
        /// and a frame comes when the work ends.
        ///
        /// It has no work that the extension started and holds the future
        /// of, except an open.  It also has no state that does not end by
        /// itself, which a reload can lose too: a song with no
        /// [`SongView::id`](super::SongView::id), stems that browser storage
        /// did not take, and the lane of classic drums.  A reset stops all
        /// work, so the list is empty after its start.
        pub fn unfinished(&self) -> Vec<Unfinished> {
            self.app.unfinished()
        }

        /// Opens the song of session `id`.  `Err` if the song is not in
        /// browser storage any more, and while another stored song opens.
        /// Also `Err` during a reset, during a capture until its song shows,
        /// and if a newer open replaces this one, such as an open of files.
        pub fn open_kept(
            &mut self,
            id: &str,
        ) -> impl Future<Output = Result<(), String>> + 'static + use<> {
            let opened = self
                .may_open()
                .map(|()| self.app.open_from_storage(id.into()));
            async move { opened?.await }
        }

        /// Makes a song in browser storage whose stems arrive later, opens
        /// it, and gives its session.  Its lanes draw at once, and the song
        /// plays with the stems that are here.
        ///
        /// `Err` during a reset, while another stored song opens, and during
        /// a capture, until its song shows.  Also `Err` if a newer open replaces this
        /// one, such as an open of files.  With an `Err`, no song stays.  A
        /// reset that keeps the songs can keep the copy too.
        pub fn open_copy(
            &mut self,
            copy: NewCopy,
        ) -> impl Future<Output = Result<String, String>> + 'static + use<> {
            let opened = self.may_open().map(|()| self.app.open_copy(copy));
            async move { opened?.await }
        }

        /// Gives the copy of session `id` the file of its stem `stem`, also
        /// when another song shows.  A stem that is here stays.  With an
        /// `Err`, the stem is still missing, and the caller can give it
        /// again.  After a reset that keeps the songs, the stem can be here.
        pub fn give_stem(
            &mut self,
            id: &str,
            stem: &str,
            file: web_sys::Blob,
        ) -> impl Future<Output = Result<(), String>> + 'static + use<> {
            let given = self
                .may_store()
                .map(|()| self.app.give_stem(id, stem, file));
            async move { given?.await }
        }

        /// Removes copies from browser storage, the least recently used
        /// first, until all of them fit in `bytes`.  A copy that a page of
        /// this browser uses stays.  So does a copy that the person
        /// separated, and each song that is not a copy.  So the copies can
        /// hold more than `bytes`.  With no Web Locks in the browser, each
        /// copy stays.  During a reset, the call does nothing.
        pub fn trim_copies(&mut self, bytes: u64) -> impl Future<Output = ()> + 'static + use<> {
            let deletes = crate::resetting(&self.app.decoder);
            let trimmed = (!deletes).then(|| self.app.trim_copies(bytes));
            async move {
                if let Some(trimmed) = trimmed {
                    trimmed.await;
                }
            }
        }

        /// Why no song goes to browser storage now.
        fn may_store(&self) -> Result<(), String> {
            if crate::resetting(&self.app.decoder) {
                Err(RESETTING.into())
            } else if self.app.listening() {
                Err(crate::listen::LISTENING_HOVER.into())
            } else {
                Ok(())
            }
        }

        /// Why no song opens now.
        fn may_open(&self) -> Result<(), String> {
            self.may_store()?;
            // After its stop, the song of a capture that grows still opens.
            if !self.app.allowed().open {
                return Err(crate::listen::LISTENING_HOVER.into());
            }
            match self.app.opening {
                Some(_) => Err("Another song opens now.".into()),
                None => Ok(()),
            }
        }

        /// Whether this browser encodes AAC.  `None` until the page knows.
        pub fn encodes_aac(&self) -> Option<bool> {
            self.app.aac_encoder.get()
        }

        /// Encodes the lane at `lane` of [`SongView::lanes`] into the file
        /// `encodes/<name>` of browser storage, and gives that path.  The
        /// caller removes the file.  The call takes the lane, so the encode
        /// goes on when another song opens.  The encodes need no frame.
        /// `Err` during a reset.
        ///
        /// The encodes start in the order of the calls.  Two run at once
        /// where the main pointer is fine, else one, so a later call can end
        /// first.  A lane whose samples are in memory runs alone, and so
        /// does an MP3.  Two encodes with one name never run at once.
        ///
        /// The encode replaces a file with that name.  A failure of the encode
        /// worker removes the file.  An earlier failure leaves an older file
        /// with that name.  Two tabs share the folder, so each needs names of
        /// its own.
        ///
        /// A decoded MP3 starts [`MP3_DELAY`] frames late, and holds each
        /// frame of the lane after that.
        pub fn encode(
            &mut self,
            lane: usize,
            format: LaneFormat,
            name: &str,
        ) -> impl Future<Output = Result<String, String>> + 'static + use<> {
            let ordered = self
                .order(lane, format, name)
                .map(|order| self.app.encodes.push(order));
            async move { ordered?.await }
        }

        /// The order of [`Self::encode`], or why there is none.
        fn order(&self, lane: usize, format: LaneFormat, name: &str) -> Result<Order, String> {
            let app = &*self.app;
            if crate::resetting(&app.decoder) {
                return Err(RESETTING.into());
            }
            if !stem_protocol::is_file_name(name) {
                return Err(format!("{name:?} is not a file name"));
            }
            if let LaneFormat::Mp3 { kbps } = format
                && !(1..=stem_protocol::encode::MP3_MOST_KBPS).contains(&kbps)
            {
                return Err(format!("an MP3 has no bitrate of {kbps} kbit/s"));
            }
            let Some(song) = &app.song else {
                return Err("No song shows now.".into());
            };
            if app.growing_now() {
                return Err("The song is not complete.".into());
            }
            let stem = app.lanes.iter().filter_map(|lane| lane.stem).nth(lane);
            let Some(stem) = stem else {
                return Err(format!("the song has no lane {lane}"));
            };
            // Only this lane, so an order holds no other lane of a song in
            // memory (MEM-4).
            let audio = song.lanes[stem].audio.clone();
            if matches!(audio, LaneAudio::Arriving(_)) {
                return Err("The stem did not arrive.".into());
            }
            Ok(Order {
                source: SaveSource {
                    audio: vec![audio],
                    frames: song.frames,
                    rate: song.sample_rate,
                    stem: Some(0),
                    recipe: MixRecipe::new(vec![1.0]),
                },
                _guard: app.shown_session().map(crate::store::OpenGuard::new),
                format,
                name: name.into(),
            })
        }
    }
}

//! One encode worker, as the page sees it: the `encode-worker` crate, built by
//! Trunk next to the app.  It encodes for the Save menu and for an extension.
//! [`crate::encodes`] owns the workers of the page.  Web only.

use crate::extension::{Answer, answer};
use crate::separator::{module_worker, stop_reason};
use eframe::egui;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use stem_protocol::Malformed;
use stem_protocol::encode::{EncodeReply, EncodeRequest, Encoded};
use wasm_bindgen::prelude::*;
use web_sys::{MessageEvent, Worker};

/// A save of the Save menu that its worker has not answered.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Save {
    /// The type of its request, and of its reply.
    pub kind: &'static str,
    pub name: String,
    /// The file that the worker writes (the storage path).  `None` when the
    /// reply carries the file (the memory path).
    pub out: Option<String>,
}

/// What the Save menu learns of its encodes.
pub(crate) enum SaveEvent {
    /// The encoded file, or why a stored encode has none.
    Ended {
        kind: &'static str,
        name: String,
        file: Encoded,
    },
    /// The worker refused the request of type `kind`.
    Refused {
        kind: String,
        text: String,
        save: Option<Save>,
    },
    /// No answer comes for `save`.
    Lost { save: Save, why: String },
}

/// The [`SaveEvent`]s until the next frame, which each one asks for.
#[derive(Default)]
pub(crate) struct SaveEvents {
    queue: RefCell<VecDeque<SaveEvent>>,
    ctx: RefCell<Option<egui::Context>>,
}

impl SaveEvents {
    pub(crate) fn repaint_with(&self, ctx: &egui::Context) {
        self.ctx.borrow_mut().get_or_insert_with(|| ctx.clone());
    }

    pub(crate) fn take(&self) -> Vec<SaveEvent> {
        self.queue.borrow_mut().drain(..).collect()
    }

    fn push(&self, event: SaveEvent) {
        self.queue.borrow_mut().push_back(event);
        if let Some(ctx) = &*self.ctx.borrow() {
            ctx.request_repaint();
        }
    }
}

/// What an encode needs of its worker.
pub(crate) struct Encoder {
    worker: Worker,
    /// The worker said `encode-alive`: it hears what the page posts.
    alive: Cell<bool>,
    /// The worker ended.
    stopped: Cell<bool>,
    /// An MP3 went to the worker, which keeps the memory of it (TD-59).
    had_mp3: Cell<bool>,
    /// An encode went to the worker after or with an MP3, and no new worker
    /// started since then.
    wants_new: Cell<bool>,
    /// The encodes with their transfer lists, until the worker is alive.
    held: RefCell<Vec<(js_sys::Object, js_sys::Array)>>,
    /// The encode of an extension.  Each worker has one at a time.
    waiting: RefCell<Option<Waiting>>,
    /// The saves of the Save menu, oldest first.
    saves: RefCell<Vec<Save>>,
    events: Rc<SaveEvents>,
}

/// An encode of an extension that the worker has not answered.
struct Waiting {
    /// The type of its request, and of its reply.
    kind: &'static str,
    out: String,
    given: Answer<()>,
}

impl Encoder {
    #[cfg(test)]
    pub(crate) fn worker(&self) -> &Worker {
        &self.worker
    }

    pub(crate) fn is_alive(&self) -> bool {
        self.alive.get()
    }

    pub(crate) fn is_stopped(&self) -> bool {
        self.stopped.get()
    }

    /// `Err` once the worker ended.
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.stopped.get() {
            Err("The encoding worker is not running.".into())
        } else {
            Ok(())
        }
    }

    /// Whether a save of the Save menu waits for its answer.
    pub(crate) fn has_saves(&self) -> bool {
        !self.saves.borrow().is_empty()
    }

    /// Whether a new worker is due since the last call: the worker had an
    /// MP3, and an encode went to it.  So a new worker that does not start
    /// gives no loop of starts.  The page tries again after the next encode.
    pub(crate) fn take_wants_new(&self) -> bool {
        self.wants_new.take()
    }

    /// Posts `request`, a stored encode into `out`, once the worker is
    /// alive, and waits for its end.
    pub(crate) async fn encode(&self, request: &EncodeRequest, out: &str) -> Result<(), String> {
        self.check()?;
        let (given, ended) = answer();
        *self.waiting.borrow_mut() = Some(Waiting {
            kind: request.kind(),
            out: out.into(),
            given,
        });
        if !self.post(request) {
            self.waiting.take();
        }
        ended.await
    }

    /// Posts `request`, the encode of `save`, once the worker is alive.  Its
    /// end is a [`SaveEvent`].
    pub(crate) fn save(&self, request: &EncodeRequest, save: Save) {
        if self.post(request) {
            self.saves.borrow_mut().push(save);
        } else {
            let why = "the encoding worker did not take it".into();
            self.events.push(SaveEvent::Lost { save, why });
        }
    }

    /// Whether the worker has `request`, or gets it once it is alive.
    fn post(&self, request: &EncodeRequest) -> bool {
        if self.stopped.get() {
            return false;
        }
        if matches!(request, EncodeRequest::Mp3 { .. }) {
            self.had_mp3.set(true);
        }
        self.wants_new.set(self.had_mp3.get());
        let (message, transfer) = request.to_js();
        if !self.alive.get() {
            self.held.borrow_mut().push((message, transfer));
            return true;
        }
        let sent = self.worker.post_message_with_transfer(&message, &transfer);
        sent.is_ok()
    }

    /// The worker listens now: the encodes that it did not hear go out, in
    /// the order of the calls.
    fn set_alive(&self) {
        self.alive.set(true);
        for (message, transfer) in self.held.take() {
            let sent = self.worker.post_message_with_transfer(&message, &transfer);
            // Such a request holds only texts, numbers and new arrays, which
            // a post always takes.  So no encode waits for ever here.
            if let Err(e) = sent {
                log::error!("encoder: an encode could not be sent: {e:?}");
            }
        }
    }

    /// Ends the encode that a reply names.
    fn take_reply(&self, reply: EncodeReply) {
        let kind = reply.kind();
        match reply {
            EncodeReply::Alive => self.set_alive(),
            // At once: a hidden tab runs no egui frame.
            EncodeReply::Log(text) => log::info!("encoder: {text}"),
            EncodeReply::Error {
                of,
                text,
                name,
                path,
            } => {
                if self.end_waiting(path.as_deref(), || Err(text.clone())) {
                    return;
                }
                // Two saves with no file can encode at once, and the later one
                // can fail first.  So the name counts too.
                let named = |save: &Save| name.as_ref().is_none_or(|name| save.name == *name);
                let save =
                    self.take_save(|save| save.kind == of && save.out == path && named(save));
                self.events.push(SaveEvent::Refused {
                    kind: of,
                    text,
                    save,
                });
            }
            EncodeReply::Mp3 { name, file }
            | EncodeReply::Flac { name, file }
            | EncodeReply::Alac { name, file }
            | EncodeReply::Aac { name, file } => {
                let (path, result) = match &file {
                    Encoded::Stored { path } => (Some(path.as_str()), Ok(())),
                    Encoded::Failed { path, text, .. } => (Some(path.as_str()), Err(text.clone())),
                    Encoded::Bytes(_) | Encoded::Blob(_) => (None, Ok(())),
                };
                if self.end_waiting(path, || result) {
                    return;
                }
                self.take_save(|save| {
                    save.kind == kind
                        && match path {
                            Some(_) => save.out.as_deref() == path,
                            None => save.out.is_none() && save.name == name,
                        }
                });
                self.events.push(SaveEvent::Ended { kind, name, file });
            }
        }
    }

    /// Gives `result` to the encode of an extension, if it writes the file at
    /// `path`: whether it does.
    fn end_waiting(&self, path: Option<&str>, result: impl FnOnce() -> Result<(), String>) -> bool {
        let mut waiting = self.waiting.borrow_mut();
        let ended = waiting.take_if(|waiting| Some(waiting.out.as_str()) == path);
        let ends = ended.is_some();
        if let Some(ended) = ended {
            ended.given.give(result());
        }
        ends
    }

    /// Takes the oldest save that `is` accepts.
    fn take_save(&self, is: impl Fn(&Save) -> bool) -> Option<Save> {
        let mut saves = self.saves.borrow_mut();
        let at = saves.iter().position(is)?;
        Some(saves.remove(at))
    }

    /// Ends the encode of the type of `bad`, a reply that cannot be read: no
    /// other reply comes for it.
    fn take_unreadable(&self, bad: &Malformed) {
        let waiting = self.waiting.borrow_mut().take_if(|w| w.kind == bad.kind);
        if let Some(waiting) = waiting {
            waiting.given.give(Err(bad.text.clone()));
        } else if let Some(save) = self.take_save(|save| save.kind == bad.kind) {
            let why = bad.text.clone();
            self.events.push(SaveEvent::Lost { save, why });
        }
    }

    /// The worker ended: no encode in it gets a reply.  The encode of an
    /// extension ends with `Err`.
    fn stop(&self) {
        self.stopped.set(true);
        self.held.take();
        self.waiting.take();
    }

    /// The worker ended by itself, for `reason`: each save is lost.
    fn fail(&self, reason: &str) {
        self.stop();
        for save in self.saves.take() {
            let why = format!("the encoding worker stopped ({reason})");
            self.events.push(SaveEvent::Lost { save, why });
        }
    }
}

/// A worker that encodes.  A drop ends it, and each encode in it.
pub(crate) struct EncodeWorker {
    encoder: Rc<Encoder>,
    _onmessage: Closure<dyn FnMut(MessageEvent)>,
    _onerror: Closure<dyn FnMut(web_sys::Event)>,
}

impl EncodeWorker {
    /// Starts the worker script at `url`.  `changed` runs after each message
    /// and after its end.  It may not drop the `EncodeWorker`: it runs inside
    /// its handlers.
    pub(crate) fn start(
        url: &str,
        events: Rc<SaveEvents>,
        changed: impl Fn() + Clone + 'static,
    ) -> Result<Self, String> {
        let worker = module_worker(url)?;
        let encoder = Rc::new(Encoder {
            worker: worker.clone(),
            alive: Cell::new(false),
            stopped: Cell::new(false),
            had_mp3: Cell::new(false),
            wants_new: Cell::new(false),
            held: RefCell::default(),
            waiting: RefCell::default(),
            saves: RefCell::default(),
            events,
        });
        let (encodes, after) = (Rc::clone(&encoder), changed.clone());
        let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            match EncodeReply::from_js(&e.data()) {
                Ok(reply) => encodes.take_reply(reply),
                Err(bad) => {
                    log::warn!("encoder: {}", bad.text);
                    encodes.take_unreadable(&bad);
                }
            }
            after();
        });
        worker.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
        let encodes = Rc::clone(&encoder);
        let onerror = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
            // An uncaught error does not end the worker by itself.
            encodes.worker.terminate();
            let reason = stop_reason(&e);
            log::error!("encoder: the worker stopped: {reason}");
            encodes.fail(&reason);
            changed();
        });
        worker.set_onerror(Some(onerror.as_ref().unchecked_ref()));
        Ok(Self {
            encoder,
            _onmessage: onmessage,
            _onerror: onerror,
        })
    }

    pub(crate) fn encoder(&self) -> &Rc<Encoder> {
        &self.encoder
    }
}

impl Drop for EncodeWorker {
    fn drop(&mut self) {
        let worker = &self.encoder.worker;
        worker.set_onmessage(None);
        worker.set_onerror(None);
        worker.terminate();
        self.encoder.stop();
    }
}

/// Browser tests of what the page posts to a worker, and of the replies
/// (`cargo run -p xtask -- web-test`).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_tests::{sv_deliver, sv_silent_script, sv_spy_posts};
    use crate::separation_tests::sleep;
    use js_sys::{Array, Float32Array, Object, Reflect, Uint8Array};
    use stem_protocol::encode::Encode;
    use wasm_bindgen_test::*;

    /// A worker that does nothing, with what the page posts to it.
    fn worker() -> (EncodeWorker, Rc<SaveEvents>, Array) {
        let events = Rc::new(SaveEvents::default());
        let worker = EncodeWorker::start(&sv_silent_script(), Rc::clone(&events), || {});
        let worker = worker.expect("a worker");
        let posts = sv_spy_posts(worker.encoder().worker());
        (worker, events, posts)
    }

    fn give(worker: &EncodeWorker, reply: &EncodeReply) {
        sv_deliver(worker.encoder().worker(), &reply.to_js().0);
    }

    fn save(name: &str, request: &EncodeRequest) -> Save {
        Save {
            kind: request.kind(),
            name: name.into(),
            out: None,
        }
    }

    /// The kinds of the requests in `posts`.
    fn kinds(posts: &Array) -> Vec<String> {
        let kind = |post: JsValue| {
            let data = Reflect::get(&post, &"data".into()).expect("data");
            stem_protocol::kind_of(&data)
        };
        posts.iter().map(kind).collect()
    }

    fn arrays() -> Encode {
        Encode::Arrays {
            left: Float32Array::from(&[0.25f32][..]),
            right: Float32Array::from(&[0.5f32][..]),
            rate: Some(44_100),
        }
    }

    /// How an encode ended, once it did.
    type End = Rc<RefCell<Option<Result<(), String>>>>;

    /// Starts a stored FLAC encode as the extension does.
    fn start_encode(worker: &EncodeWorker) -> End {
        let encoder = Rc::clone(worker.encoder());
        let end = End::default();
        let ended = Rc::clone(&end);
        wasm_bindgen_futures::spawn_local(async move {
            let out = "encodes/acme.flac";
            let source = Encode::Stored {
                wav: "saves/1-1.wav".into(),
                frames: 8,
                out: out.into(),
                rate: 44_100,
            };
            let request = EncodeRequest::Flac { name: None, source };
            let result = encoder.encode(&request, out).await;
            *ended.borrow_mut() = Some(result);
        });
        end
    }

    /// MEM-1, MEM-2: the page keeps the file of each reply as the worker sent
    /// it, and makes no copy.
    #[wasm_bindgen_test]
    fn a_file_reaches_the_page_as_sent() {
        let (worker, events, _) = worker();
        let bytes = Uint8Array::from(&[0xff, 0xfb, 0x90, 0x00][..]);
        let parts = Array::of1(&Uint8Array::from(&b"fLaC"[..]));
        let blob = web_sys::Blob::new_with_u8_array_sequence(&parts).expect("a blob");
        let name = || "bass".to_string();
        let file = || Encoded::Blob(blob.clone());
        for reply in [
            EncodeReply::Mp3 {
                name: name(),
                file: Encoded::Bytes(bytes.clone()),
            },
            EncodeReply::Flac {
                name: name(),
                file: file(),
            },
            EncodeReply::Alac {
                name: name(),
                file: file(),
            },
            EncodeReply::Aac {
                name: name(),
                file: file(),
            },
        ] {
            give(&worker, &reply);
        }
        let got = events.take().into_iter().map(|event| match event {
            SaveEvent::Ended { kind, name, file } => {
                assert_eq!(name, "bass");
                let same = match &file {
                    Encoded::Bytes(got) => Object::is(got, &bytes),
                    Encoded::Blob(got) => Object::is(got, &blob),
                    other => panic!("{other:?}"),
                };
                (kind, same)
            }
            _ => panic!("no end of a save"),
        });
        let got: Vec<_> = got.collect();
        assert_eq!(
            got,
            ["mp3", "flac", "alac", "aac"].map(|kind| (kind, true)),
            "each file is the one that the worker sent"
        );
    }

    /// MEM-1, MEM-2: a request has the arrays of the page themselves, by
    /// transfer.
    #[wasm_bindgen_test]
    fn an_encode_of_arrays_sends_them_by_transfer() {
        let (worker, _, posts) = worker();
        give(&worker, &EncodeReply::Alive);
        let left = Float32Array::from(&[0.25f32, -0.5][..]);
        let right = Float32Array::from(&[0.125f32, 0.75][..]);
        let source = Encode::Arrays {
            left: left.clone(),
            right: right.clone(),
            rate: Some(48_000),
        };
        let request = EncodeRequest::Flac {
            name: Some("lloyd".into()),
            source,
        };
        worker.encoder().save(&request, save("lloyd", &request));
        assert_eq!(posts.length(), 1, "one message");
        let post = |field: &str| Reflect::get(&posts.get(0), &field.into()).expect("a field");
        let transfer: Array = post("transfer").unchecked_into();
        let Ok(EncodeRequest::Flac { name, source }) = EncodeRequest::from_js(&post("data")) else {
            panic!("a FLAC request");
        };
        let Encode::Arrays {
            left: sent_left,
            right: sent_right,
            rate,
        } = source
        else {
            panic!("a request with the arrays");
        };
        assert_eq!((name.as_deref(), rate), (Some("lloyd"), Some(48_000)));
        assert!(
            Object::is(&sent_left, &left) && Object::is(&sent_right, &right),
            "MEM-1: the request holds a copy of the channels"
        );
        assert_eq!(transfer.length(), 2, "MEM-2: both channels are transferred");
        assert!(Object::is(&transfer.get(0), &left.buffer()));
        assert!(Object::is(&transfer.get(1), &right.buffer()));
    }

    /// The worker runs two AAC encodes of arrays at once, and the later one
    /// can fail first.  Its refusal takes its own save, not the oldest one.
    #[wasm_bindgen_test]
    fn a_refusal_takes_the_save_that_it_names() {
        let (worker, events, _) = worker();
        give(&worker, &EncodeReply::Alive);
        for name in ["bass", "drums"] {
            let request = EncodeRequest::Aac {
                name: Some(name.into()),
                source: arrays(),
            };
            worker.encoder().save(&request, save(name, &request));
        }
        give(
            &worker,
            &EncodeReply::Error {
                of: "aac".into(),
                text: "no encoder".into(),
                name: Some("drums".into()),
                path: None,
            },
        );
        let refused = events.take().into_iter().map(|event| match event {
            SaveEvent::Refused { save, .. } => save.map(|save| save.name),
            _ => panic!("no refusal"),
        });
        let refused: Vec<_> = refused.collect();
        let bytes = js_sys::Array::of1(&Uint8Array::from(&b"ftyp"[..]));
        let blob = web_sys::Blob::new_with_u8_array_sequence(&bytes).expect("a blob");
        give(
            &worker,
            &EncodeReply::Aac {
                name: "bass".into(),
                file: Encoded::Blob(blob),
            },
        );
        assert_eq!(refused, [Some("drums".to_string())]);
        assert!(!worker.encoder().has_saves(), "no save stays");
    }

    /// D5 of M8: a stored encode names its files and transfers nothing.
    #[wasm_bindgen_test]
    fn a_stored_encode_asks_the_worker_with_paths_only() {
        let (worker, _, posts) = worker();
        give(&worker, &EncodeReply::Alive);
        let source = Encode::Stored {
            wav: "saves/1-1.wav".into(),
            frames: 44_100,
            out: "saves/1-1.flac".into(),
            rate: 44_100,
        };
        let request = EncodeRequest::Flac { name: None, source };
        worker.encoder().save(&request, save("lloyd", &request));
        assert_eq!(posts.length(), 1, "one message");
        let post = |field: &str| Reflect::get(&posts.get(0), &field.into()).expect("a field");
        let transfer: Array = post("transfer").unchecked_into();
        assert_eq!(transfer.length(), 0, "no samples cross");
        let sent = EncodeRequest::from_js(&post("data"));
        assert!(
            matches!(
                &sent,
                Ok(EncodeRequest::Flac { source: Encode::Stored { wav, frames: 44_100, out, .. }, .. })
                    if wav == "saves/1-1.wav" && out == "saves/1-1.flac"
            ),
            "{sent:?}"
        );
    }

    /// A page posts to its worker before the worker listens.  So an encode
    /// waits for `encode-alive`, and goes out one time after it.
    #[wasm_bindgen_test]
    async fn an_encode_before_alive_goes_out_after_it() {
        let (worker, _, posts) = worker();
        let end = start_encode(&worker);
        sleep(20).await;
        let before = kinds(&posts);
        give(&worker, &EncodeReply::Alive);
        let after = kinds(&posts);
        let file = Encoded::Stored {
            path: "encodes/acme.flac".into(),
        };
        let name = "acme.flac".into();
        give(&worker, &EncodeReply::Flac { name, file });
        sleep(20).await;
        let end = end.take();
        let second = start_encode(&worker);
        sleep(20).await;
        let later = kinds(&posts);
        drop(worker);
        sleep(20).await;
        assert_eq!(before, [""; 0], "no post before alive");
        assert_eq!(after, ["flac"], "one post after alive");
        assert_eq!(end, Some(Ok(())));
        assert_eq!(later, ["flac", "flac"], "at once when alive");
        assert!(matches!(second.take(), Some(Err(_))));
    }

    /// The encodes of the Save menu wait for `encode-alive` too.  They go out
    /// after it in the order of the calls, with that of the extension.
    #[wasm_bindgen_test]
    async fn the_saves_before_alive_go_out_after_it_in_order() {
        let (worker, _, posts) = worker();
        let mp3 = || EncodeRequest::Mp3 {
            name: None,
            kbps: 192,
            source: arrays(),
        };
        let post = |request: &EncodeRequest| {
            worker.encoder().save(request, save("lloyd", request));
        };
        post(&mp3());
        let _end = start_encode(&worker);
        sleep(20).await;
        post(&EncodeRequest::Aac {
            name: None,
            source: arrays(),
        });
        let before = kinds(&posts);
        give(&worker, &EncodeReply::Alive);
        let after = kinds(&posts);
        post(&mp3());
        let later = kinds(&posts).split_off(after.len());
        assert_eq!(before, [""; 0], "no post before alive");
        assert_eq!(after, ["mp3", "flac", "aac"]);
        assert_eq!(later, ["mp3"], "at once when alive");
    }

    /// A worker that ends before `encode-alive` ends the encode that waits for
    /// it, and drops the saves that it did not hear.
    #[wasm_bindgen_test]
    async fn a_worker_that_ends_before_alive_ends_its_encodes() {
        for by_itself in [false, true] {
            let (worker, events, posts) = worker();
            let encoder = Rc::clone(worker.encoder());
            let end = start_encode(&worker);
            sleep(20).await;
            let request = EncodeRequest::Flac {
                name: None,
                source: arrays(),
            };
            encoder.save(&request, save("lloyd", &request));
            let waits = end.borrow().is_none();
            let held = encoder.held.borrow().len();
            if by_itself {
                let event = web_sys::Event::new("error").expect("an event");
                let stop = encoder.worker().onerror().expect("a handler");
                stop.call1(&JsValue::NULL, &event).expect("stopped");
            } else {
                drop(worker);
            }
            sleep(20).await;
            let lost = events.take().len();
            encoder.save(&request, save("lloyd", &request));
            let later = events.take().len();
            assert!(waits, "the control");
            assert_eq!(held, 2, "the control: both wait");
            assert_eq!(end.take(), Some(Err("The work stopped.".into())));
            assert!(encoder.held.borrow().is_empty(), "dropped");
            assert_eq!(lost, usize::from(by_itself), "the page asked for a drop");
            assert_eq!(later, 1, "a stopped worker takes no save");
            assert_eq!(kinds(&posts), [""; 0], "no post");
        }
    }

    /// PROTO-1: a reply that cannot be read ends the encode of its kind, since
    /// no other reply comes.
    #[wasm_bindgen_test]
    async fn a_reply_that_cannot_be_read_ends_the_encode() {
        let (worker, events, _posts) = worker();
        give(&worker, &EncodeReply::Alive);
        let end = start_encode(&worker);
        sleep(20).await;
        let mp3 = EncodeRequest::Mp3 {
            name: None,
            kbps: 192,
            source: arrays(),
        };
        worker.encoder().save(&mp3, save("lloyd", &mp3));
        let bad = |kind: &str| {
            let message = Object::new();
            Reflect::set(&message, &"type".into(), &kind.into()).expect("set");
            sv_deliver(worker.encoder().worker(), &message);
        };
        bad("mp3");
        sleep(20).await;
        let other = end.borrow().clone();
        let lost: Vec<_> = events.take();
        bad("flac");
        sleep(20).await;
        assert_eq!(other, None, "a bad reply for the Save menu");
        assert!(
            matches!(lost.as_slice(), [SaveEvent::Lost { save, .. }] if save.kind == "mp3"),
            "the save ended"
        );
        assert!(matches!(end.take(), Some(Err(_))), "the encode ended");
        assert!(!worker.encoder().has_saves());
    }
}

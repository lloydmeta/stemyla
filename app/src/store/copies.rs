//! The files of a copy ([`crate::copies`]): a session with a key file.
//! Its `meta` has the lines of each session, and its overviews are there
//! from the start.  A stem is here when its session file has the frames of
//! the key file.

use super::*;
use crate::copies::{KeptCopy, Key, fit_columns, next_to_remove, planned};
use crate::decoder::{DecodeClient, Ended};
use crate::extension::NewCopy;
use crate::lanes::{LaneAudio, LanesMix, Overview, Shown, ShownLane};
use crate::store_meta::{one_source, source_file, source_lane_files};
use stem_protocol::decode::{
    DecodeReply, OverviewLane, OverviewsRequest, StemRequest, WorkerRequest,
};

/// The key file of a copy, from the session folder.  It is written one
/// time, before `meta`.
const KEY: &str = "copy";
/// The last use of a copy in milliseconds since 1970, from the session
/// folder.
const USED: &str = "used";

#[wasm_bindgen(inline_js = r#"
export function cp_has_locks() { return !!navigator.locks; }
// Asks for the lock `name`.  Gives a function that releases it, or null
// when the browser does not give it.
export function cp_lock(name, options) {
  return new Promise((given) => {
    const hold = (lock) => lock ? new Promise((release) => given(release)) : given(null);
    try { navigator.locks.request(name, options, hold).catch(() => given(null)); }
    catch (e) { given(null); }
  });
}
export function cp_shared() { return { mode: "shared" }; }
export function cp_at_once() { return { mode: "exclusive", ifAvailable: true }; }
// The bytes of the files in the folder `path`, or null if one cannot be read.
export async function cp_bytes(path) {
  const of = async (dir) => {
    let sum = 0;
    for await (const h of dir.values()) sum += h.kind === "file" ? (await h.getFile()).size : await of(h);
    return sum;
  };
  try {
    let d = await navigator.storage.getDirectory();
    for (const p of path.split("/")) d = await d.getDirectoryHandle(p);
    return await of(d);
  } catch (e) { return null; }
}
"#)]
extern "C" {
    fn cp_has_locks() -> bool;
    async fn cp_lock(name: &str, options: &JsValue) -> JsValue;
    fn cp_shared() -> JsValue;
    fn cp_at_once() -> JsValue;
    async fn cp_bytes(path: &str) -> JsValue;
}

thread_local! {
    /// The copies whose files change now ([`Turn`]).
    static TURNS: RefCell<std::collections::HashSet<String>> = RefCell::default();
    /// The shared Web Lock of each copy that this page uses.
    static LOCKS: RefCell<HashMap<String, WebLock>> = RefCell::default();
    /// The session of the separation of any stage.
    static SEPARATES: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The session of the shown song, also with no lane that plays from its
    /// files.
    static SHOWN: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// A Web Lock of this page, until it is dropped.
struct WebLock(js_sys::Function);

impl WebLock {
    /// The lock of session `id`.  `None` when the browser does not give it.
    async fn of(id: &str, options: JsValue) -> Option<Self> {
        let release = cp_lock(&format!("stemyla-copy-{id}"), &options).await;
        release.dyn_into().ok().map(Self)
    }
}

impl Drop for WebLock {
    fn drop(&mut self) {
        let _ = self.0.call0(&JsValue::NULL);
    }
}

/// Holds the shared Web Lock of the copy `id`, so that no trim of another
/// tab removes it, until [`release_unused`] finds no use of it here.  The
/// caller uses the session already.  A trim that removes the copy now holds
/// the lock, so this waits for it, and the caller then finds no session.
/// With no Web Locks, no trim removes a copy.
pub async fn hold(id: &str) {
    if LOCKS.with_borrow(|locks| locks.contains_key(id)) {
        return;
    }
    if let Some(lock) = WebLock::of(id, cp_shared()).await {
        LOCKS.with_borrow_mut(|locks| locks.insert(id.to_string(), lock));
    }
}

/// Releases the Web Lock of each copy that this page does not use.
pub fn release_unused() {
    LOCKS.with_borrow_mut(|locks| locks.retain(|id, _| in_use(id)));
}

/// Records the session that a separation reads or writes, in any stage.
pub fn set_separates(id: Option<String>) {
    SEPARATES.with_borrow_mut(|s| *s = id);
}

/// Records the session of the shown song.
pub fn set_shown(id: Option<String>) {
    SHOWN.with_borrow_mut(|s| *s = id);
}

/// Whether this page uses session `id` now: it shows or opens it, encodes a
/// lane of it, writes a file of it, decodes it or separates it.
fn in_use(id: &str) -> bool {
    protected(id)
        || decoding(id)
        || mix_in_use(id)
        || SAVING.with_borrow(|s| s.contains_key(id))
        || SEPARATES.with_borrow(|s| s.as_deref() == Some(id))
        || SHOWN.with_borrow(|s| s.as_deref() == Some(id))
}

/// Removes copies, the least recently used first, until all the copies fit
/// in `most` bytes.  It never removes a session with no valid key file, a
/// copy with separated stems, or a copy that this page or another tab uses.
/// So the copies can hold more than `most`.  With no Web Locks, it cannot see
/// the use of another tab, so it removes nothing.
pub async fn trim(most: u64) {
    if !cp_has_locks() {
        log::warn!("store: this browser has no Web Locks, so each copy stays");
        return;
    }
    remove_to_fit(kept_copies().await, most).await;
}

/// The copies in browser storage, for [`remove_to_fit`].
pub async fn kept_copies() -> Vec<KeptCopy> {
    let mut copies = Vec::new();
    for (id, _) in list().await {
        if key_of(&id).await.is_none() {
            continue;
        }
        let folder = session_folder(&id);
        let used = read(&format!("{folder}/{USED}")).await;
        let used = used.and_then(|bytes| std::str::from_utf8(&bytes).ok()?.parse().ok());
        let bytes = cp_bytes(&folder).await.as_f64();
        copies.push(KeptCopy {
            // An id is the time when the session began.
            used: used.or_else(|| id.parse().ok()).unwrap_or(u64::MAX),
            bytes: bytes.unwrap_or_default() as u64,
            in_use: bytes.is_none(),
            id,
        });
    }
    copies
}

/// Removes copies of `copies` until the rest fit in `most` bytes, as [`trim`]
/// says.  It checks each copy again right before its removal, since the list
/// can be old.
pub async fn remove_to_fit(mut copies: Vec<KeptCopy>, most: u64) {
    while let Some(i) = next_to_remove(&copies, most) {
        if remove(&copies[i].id).await {
            log::info!("store: the trim removed the copy {}", copies[i].id);
            copies.remove(i);
        } else {
            copies[i].in_use = true;
        }
    }
}

/// Whether the person separated the copy `id`: its `meta` has `stem` lines.
/// A `meta` that cannot be read counts as separated, so the copy stays.
async fn is_separated(id: &str) -> bool {
    meta_now(id)
        .await
        .map_or(true, |meta| !meta.stems.is_empty())
}

/// Removes the copy `id`, unless it is in use or separated: whether it is
/// gone.
async fn remove(id: &str) -> bool {
    let Some(_alone) = WebLock::of(id, cp_at_once()).await else {
        return false;
    };
    // Under the lock, since another tab can have separated it until now.
    if is_separated(id).await {
        return false;
    }
    // An open can have started since the list.  Nothing else runs between
    // this check and the start of the removal: `forget` waits only for a
    // save, and `in_use` saw none.  A later open waits for the lock, and
    // then finds no session.
    !in_use(id) && forget(id).await
}

/// The turn to change the files of the stems of one copy.
struct Turn(String);

impl Turn {
    /// Waits until no other work has the turn of session `id`.
    async fn of(id: &str) -> Self {
        while !TURNS.with_borrow_mut(|turns| turns.insert(id.to_string())) {
            st_sleep(10).await;
        }
        Self(id.to_string())
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        TURNS.with_borrow_mut(|turns| turns.remove(&self.0));
    }
}

/// What the key file of session `id` holds.  `None` for a session that is
/// not a copy, and for a key file that is damaged or cannot be read.
pub async fn key_of(id: &str) -> Option<Key> {
    let path = format!("{}/{KEY}", session_folder(id));
    let bytes = read(&path).await?;
    let key = std::str::from_utf8(&bytes).ok().and_then(Key::parse);
    if key.is_none() {
        log::warn!("store: {path} is damaged, so the session is not a copy");
    }
    key
}

/// Makes the session of `new`, with no stem, and gives its id.  `meta` is
/// the last file, so a stop in the middle leaves a folder that no list
/// shows.  A failure removes the folder.
pub async fn make(new: NewCopy) -> Result<String> {
    let (key, meta) = planned(&new).map_err(|e| anyhow!(e))?;
    let id = new_id().await;
    let base = session_folder(&id);
    // The caller opens the session with no await after this call.
    let _guard = OpenGuard::new(&id);
    hold(&id).await;
    let made = async {
        write(&format!("{base}/{KEY}"), key.to_text().as_bytes()).await?;
        let columns = engine::overview::column_count(new.frames);
        for (i, stem) in new.stems.iter().enumerate() {
            let bytes: Vec<u8> = fit_columns(&stem.peaks, columns)
                .into_iter()
                .flat_map(|(low, high)| [low.to_le_bytes(), high.to_le_bytes()])
                .flatten()
                .collect();
            write_bytes(&base, &format!("overviews/{i}.f32"), &bytes).await?;
        }
        write_bytes(&base, "meta", meta.to_text().as_bytes()).await
    };
    let made = made.await;
    if made.is_err() && st_remove(&base).await.as_bool() != Some(true) {
        log::warn!("could not remove {base} after a failed save");
    }
    made.map(|()| id)
}

/// Writes the time of now as the last use of the copy `id`.
pub async fn used_now(id: &str) {
    let now = (js_sys::Date::now() as u64).to_string();
    if let Err(e) = write_bytes(&session_folder(id), USED, now.as_bytes()).await {
        log::warn!("store: the last use of session {id} is not kept: {e:#}");
    }
}

/// The song of the copy `id` as an open shows it: a stem that is not here
/// is a [`LaneAudio::Arriving`].  With each stem here, it first completes
/// the session, if a page stopped before that.  It holds the session as a
/// save does.
pub async fn open(id: &str, key: &Key, decoder: &DecodeClient) -> Result<Shown> {
    let _held = SaveHeld::new(id);
    let _turn = Turn::of(id).await;
    song_now(id, key, decoder).await
}

/// Writes `file` as the stem `stem` of the copy `id`, decodes it to the
/// frames of the song, and gives the song of now.  A stem that is here
/// stays, and `file` is not read.  A failure removes the file, so the
/// caller can give the stem again.
///
/// The call holds the session as a save does until the end.  So
/// [`forget`] waits for it, and it never makes a removed folder again.
pub fn give(
    id: &str,
    stem: String,
    file: web_sys::Blob,
    decoder: DecodeClient,
) -> impl Future<Output = Result<Shown>> + use<> {
    let held = SaveHeld::new(id);
    async move {
        let id = held.0.as_str();
        hold(id).await;
        let _turn = Turn::of(id).await;
        let key = key_of(id)
            .await
            .ok_or_else(|| anyhow!("{id} is not a copy in browser storage"))?;
        let sources = planned_sources_of(&meta_now(id).await?)?;
        let source = sources
            .iter()
            .find(|source| source.name == stem)
            .ok_or_else(|| anyhow!("the copy has no stem {stem:?}"))?;
        let one = one_source(&sources);
        if !is_here(id, &key, source, one).await {
            let base = session_folder(id);
            let out = source_file(source, one);
            let placed = place(id, &key, source, &out, file, &decoder);
            if let Err(e) = placed.await {
                st_remove(&format!("{base}/{}", source.file)).await;
                // A decode worker that stopped leaves its part file.
                st_remove(&format!("{base}/{out}{DECODE_PART}")).await;
                return Err(e);
            }
        }
        song_now(id, &key, &decoder).await
    }
}

fn planned_sources_of(meta: &Meta) -> Result<Vec<PlannedSource>> {
    crate::store_meta::planned_sources(meta).map_err(|e| anyhow!(e))
}

/// Whether the session file of `source` is complete.  A part file moves
/// onto its name when it is whole.
async fn is_here(id: &str, key: &Key, source: &PlannedSource, one: bool) -> bool {
    let path = format!("{}/{}", session_folder(id), source_file(source, one));
    file_size(&path).await == Some(8.0 * key.frames as f64)
}

/// Writes `file` as the stored file of `source`, and decodes it into
/// `out`, the session file of `source`.
async fn place(
    id: &str,
    key: &Key,
    source: &PlannedSource,
    out: &str,
    file: web_sys::Blob,
    decoder: &DecodeClient,
) -> Result<()> {
    let base = session_folder(id);
    write_routed(&base, &source.file, Body::Blob(file)).await?;
    let request = WorkerRequest::Stem(StemRequest {
        session: base.clone(),
        file: source.file.clone(),
        ext: source.ext.clone(),
        frames: key.frames as u64,
        out: format!("{out}{DECODE_PART}"),
    });
    let _guard = asked(id, &request, decoder).await?;
    move_part(&base, out).await
}

/// Waits for the decode worker to do `request` on session `id`.  Gives the
/// guard, which the caller holds for the moves of the part files.
async fn asked(id: &str, request: &WorkerRequest, decoder: &DecodeClient) -> Result<DecodeGuard> {
    match decoder.request(request, DecodeGuard::new(id)).await {
        Ended::Reply(DecodeReply::Decoded { .. } | DecodeReply::OverviewsMade, guard) => Ok(guard),
        Ended::Reply(DecodeReply::Undecodable { text } | DecodeReply::Unstored { text }, _) => {
            Err(anyhow!(text))
        }
        Ended::Reply(other, _) => Err(anyhow!("the decode worker replied {}", other.kind())),
        Ended::Stopped(why) => Err(anyhow!("the decode worker stopped: {why}")),
    }
}

/// The song of the copy `id`.  The caller has the turn of the session.
async fn song_now(id: &str, key: &Key, decoder: &DecodeClient) -> Result<Shown> {
    let (sources, decoded) = match stored_now(id).await {
        None => return Err(anyhow!("session {id} is gone")),
        Some(stored) => match stored? {
            StoredSong::Complete {
                sources, decoded, ..
            } => (sources, Some(decoded)),
            StoredSong::NeedsDecode { sources, .. } => (sources, None),
        },
    };
    if let Some(decoded) = &decoded
        && let Ok(song) = stored_sources(id, &sources, decoded).await
    {
        return Ok(song);
    }
    let song = song_of(id, key, &sources).await;
    if song.arriving() {
        return Ok(song);
    }
    // With no mix file, the song plays all the same, and the next open
    // completes it.
    match complete(id, key, &sources, &song, decoder).await {
        Ok(decoded) => stored_sources(id, &sources, &decoded).await,
        Err(e) => {
            log::warn!("store: session {id} is not complete: {e:#}");
            Ok(song)
        }
    }
}

/// The lanes of the copy `id`, with the stems that are here as stored
/// lanes.  A lane whose overview cannot be read draws nothing.
async fn song_of(id: &str, key: &Key, sources: &[PlannedSource]) -> Shown {
    let base = session_folder(id);
    let one = one_source(sources);
    let store: std::rc::Rc<dyn crate::lane_store::LaneStore> =
        std::rc::Rc::new(crate::lane_store::OpfsStore::new(None));
    let mut lanes = Vec::with_capacity(sources.len());
    let files = source_lane_files(&base, sources, key.frames);
    for (source, file) in sources.iter().zip(files) {
        let path = format!("{base}/overviews/{}.f32", source.index);
        let overview = read_overview(&path, key.frames).await.unwrap_or_else(|e| {
            log::warn!("store: {e:#}");
            std::rc::Rc::new(Overview {
                columns: Vec::new(),
                scale: 1.0,
            })
        });
        let audio = if is_here(id, key, source, one).await {
            LaneAudio::Stored {
                file,
                overview,
                store: std::rc::Rc::clone(&store),
            }
        } else {
            LaneAudio::Arriving(overview)
        };
        lanes.push(ShownLane {
            name: source.name.clone(),
            audio,
        });
    }
    Shown {
        sample_rate: engine::resample::SONG_RATE,
        frames: key.frames,
        lanes,
        mix_overview: None,
    }
}

/// Completes the copy `id`, whose stems are all here as `song`: the mix
/// file, each overview, and the `decoded` line.  Then the session opens as
/// any other.
async fn complete(
    id: &str,
    key: &Key,
    sources: &[PlannedSource],
    song: &Shown,
    decoder: &DecodeClient,
) -> Result<Decoded> {
    let base = session_folder(id);
    if !one_source(sources) {
        let lanes: Vec<LaneAudio> = (sources.iter().zip(&song.lanes))
            .filter(|(source, _)| source.in_mix)
            .map(|(_, lane)| lane.audio.clone())
            .collect();
        let recipe = engine::mixdown::MixRecipe::new(vec![1.0; lanes.len()]);
        let mix = LanesMix::new(&lanes, key.frames, song.sample_rate, &recipe);
        write_mix(id, Box::new(mix)).await?;
    }
    let files = source_lane_files(&base, sources, key.frames);
    let mut lanes: Vec<(String, LaneFile)> = (sources.iter().zip(files))
        .map(|(source, file)| (format!("overviews/{}.f32", source.index), file))
        .collect();
    let mix = crate::store_meta::mix_lane_file(&base, key.frames);
    lanes.push(("overviews/mix.f32".into(), mix));
    let request = WorkerRequest::Overviews(OverviewsRequest {
        session: base.clone(),
        frames: key.frames as u64,
        lanes: lanes
            .iter()
            .map(|(overview, file)| OverviewLane {
                lane: lane_ref(&base, file),
                overview: format!("{overview}{DECODE_PART}"),
            })
            .collect(),
        mix: None,
    });
    let _guard = asked(id, &request, decoder).await?;
    for (overview, _) in &lanes {
        move_part(&base, overview).await?;
    }
    let decoded = Decoded {
        frames: key.frames,
        format: MIX_FORMAT.into(),
        channels: sources.iter().map(|source| (source.index, 2)).collect(),
    };
    let _meta = lock_meta(id).await;
    let mut meta = meta_now(id).await?;
    meta.mix = Some((key.frames, MIX_FORMAT.into()));
    meta.decoded = Some(decoded.clone());
    write_bytes(&base, "meta", meta.to_text().as_bytes()).await?;
    Ok(decoded)
}

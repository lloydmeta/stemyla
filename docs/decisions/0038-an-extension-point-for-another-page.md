# 0038: a page of another crate extends the app through a host

Status: accepted (2026-12-27, by the maintainer)

## Context

A page of another crate can start the app, but it cannot add a control to it or read the shown song.  `docs/plans/completed/page-extension.md` lists what such a page needs.  It must read the song and its mix, encode a lane, and open a song before each stem of it is there.

The page of this repo must stay as it is, also in what it writes to browser storage.  Three exceptions are part of the change.  Each MP3 of the Save menu ends with a short silence, so that its last frames are not lost.  The refusal of a wrong output path names "saves/ or encodes/".  A save whose encode starts before the worker listens now waits for the worker.  Before, that save never ended.

## Options

* a) Public fields and methods of `StemApp`.  No new type.  Each change of the app can then break the other page, and the borrow of the app holds the extension too.
* b) One trait with one method, and a `Host` that the app lends for a frame.  The extension reads the song in each frame, as the UI of the app does.
* c) Events and callbacks for each change.  The app then needs a second path for each change, and one that is missed gives a wrong page.

For a song whose stems arrive:

* d) A session of source files, with a key file of its own.  A complete copy then opens, plays and separates with the code of today.
* e) A new kind of session.  Each reader of a session needs a second path.

## Decision

Options b) and d).

* `app::extension` has the trait `Extension`, the type `Host` and `start_web_with`.  `start_web` starts the app with no extension.
* Each work of `Host` gives a future that needs no frame, and that ends also when a worker stops or the person deletes all data.
* A copy is a session with a valid key file, `sessions/<id>/copy`.  The format of `meta` does not change.
* A stem is in place when its session file has all the frames of the key file.  Until then, its lane draws the given peaks and plays silence.
* The trim removes only copies that nothing uses and that the person did not separate.  A session with no valid key file is never a candidate.
* A page holds a shared Web Lock of each copy that it uses.  With no Web Locks, the trim removes nothing.

## Consequences

* The interface of `app::extension` is public, so a change of it can break another page.
* A copy costs 8 bytes for each frame and lane, as each song of several files does.
* A build from before this record opens a complete copy as a song of today.  It cannot open one with a missing stem.
* `rename` and "Forget" work on a copy as on each other song.
* The trim keeps each copy with separated stems.  So the copies can hold more than the number of bytes that the extension gives.
* The person can give a copy a new name.  The trim removes that copy as each other one, and the new name goes with it.
* A stop in the middle of `open_copy` leaves a small folder with no `meta`.  No list shows it, and only the delete of all data removes it.
* The files in `encodes/` stay until the extension removes them.
* `web-test` needs the built page, since its tests of the extension point use the real workers.

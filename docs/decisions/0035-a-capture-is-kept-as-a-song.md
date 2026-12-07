# 0035: a capture is kept as a song

Status: accepted (2026-11-28, by the maintainer)

The maintainer chose this in decision 2 of `plans/completed/listen-along.md` ("Decisions for the maintainer") on 2026-11-28.  That answer accepts this record.

## Context

"Listen…" captures the sound of another browser tab (M1 of `plans/completed/listen-along.md`).  Loop, tempo and the separation need the capture's samples after the capture ends.  A capture can be a song that the user has no right to keep.

## Options

* a) Keep the capture as a song in browser storage, with a rights notice in the source dialog.
* b) Keep the capture for the page's session only.
* c) Keep only the stems.

## Decision

Option a).  The capture is a 32-bit float WAV in the session's `src/`, and opens as a dropped file does.  The source dialog says: "Capture only what you have the right to record.  The capture stays in this browser."  The song's name has the date and time, and never the tab's title.

## Consequences

* A capture is a normal kept song: the Storage menu lists it, opens it and forgets it, and a reload restores it.
* A capture that a closed tab or a reload stops after its first sound stays a kept song, with a streaming header.
* The capture never leaves the browser.  A save of the song or its stems is the user's act, as for a dropped file.
* Option b) would lose the song at a reload.  Option c) would lose the original lane, and a second separation would need a new capture.

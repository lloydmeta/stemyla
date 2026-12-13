# User guide

How to use the page: open a song, separate it, play and save the stems, capture music from a tab or an app, and manage what the browser keeps.  `README.md` at the root has the short form.

## Open a song

Press **Open song…** and choose an MP3, WAV, FLAC, M4A or AIFF song, drop one on the page, or press **Demo song**.  The page converts a song at a common rate from 8 kHz to 384 kHz, such as 48 kHz, to 44.1 kHz.  On a phone or tablet, **Open song…** is the way in.

## Separate it

Press **Separate 6 stems**.  On a Mac with an M2 Pro, a 3.5-minute song takes about 2 minutes in Chrome, and about 3.5 minutes in Safari.  A slower GPU takes longer.  While the separation runs, the page draws the waveform of each stem as far as it is made.  A song that the browser keeps plays its stems as they are made, some seconds after the click.  You can mute and solo them, change the tempo and loop.  The player waits where the stems end, and plays on when more are made.  The sound goes on through the end of the separation, with your mutes, solos, tempo and loop.  A song that the browser does not keep plays its stems at the end.

## Play and save the stems

An M4A is Apple Lossless, or AAC where the browser can encode it at 256 kbit/s.  Use **Mute** and **Solo** per lane, the tempo slider, and drag across the bar above the lanes to loop a section.  **Save** on a lane downloads it as WAV, FLAC, M4A (Apple Lossless) or MP3.  Where the browser can encode AAC at 256 kbit/s, as Chrome and Safari on a Mac can, the menu also offers M4A (AAC 256 kbps).  Chrome on Windows probably cannot, so its menu has no AAC item.  **Save** on the mix lane downloads the mix that you hear: the stems that Mute and Solo let through, at their volumes, at 100% tempo.  For a backing track, mute the vocals, then save the mix.

## Separate music from another browser tab

Press **Listen…**, then **A browser tab**.  Pick the tab, with its sound shared.  Play the song in that tab.  The page captures it from its first sound, while the browser mutes the tab.  Press **Stop listening**, or stop sharing the tab, and the capture opens as a kept song.  The song gets a name from its route and its time, such as "Tab capture 2026-12-07 10-00".  After the stop, **Name it…** in the status line lets you give it a name of your own.  The page separates the capture while it listens if the model is ready when you press **A browser tab**.  Browser storage also needs room for about 10 minutes of capture, its stems and its mix, about 1.1 GB.  Then the capture is the open song from the click.  The page does not play the tab to you, and the stems play by themselves about 21 s after the first sound.  **Go live** in the status row brings them to about 19 s behind the music.  At the stop, the capture becomes a kept song, and the same playback goes on with its stems.  Else the page plays the capture to you while it listens, and the capture separates only when you press **Separate 6 stems** after the stop.  Capture only what you have the right to record; the capture stays in the browser.  This works in Chrome today, and should in Edge, which has Chrome's engine; only Chrome was tested.  The page offers **A browser tab** only where the browser can share a tab's sound.  Safari cannot, so it offers only **An input device**.

## Separate music from any app

Use a loopback driver: [BlackHole 2ch](https://github.com/ExistentialAudio/BlackHole) on macOS, or [VB-CABLE](https://vb-audio.com/Cable/) on Windows.  Press **Listen…**, then **An input device**, and allow the page to use the microphone.  The setup steps show the steps for your platform.  Under **Stemyla listens to**, choose the loopback device.  On macOS, set the output in System Settings > Sound to BlackHole 2ch.  On Windows, open the Volume mixer, and set the output of the app that plays the music to CABLE Input.  Where the browser can choose an output, as Chrome can, the setup steps show **Stemyla plays on**: choose your headphones.  The page then refuses to start when it can see that the stems would play into the loopback device.  When the page cannot get the name of the output, the setup steps tell you to choose an output that is not the loopback device.  The page cannot see an output that also plays on the loopback device, such as a Multi-Output Device.  Do not choose one.  Press **Start listening**.  The capture then runs as for a tab, but the page never plays the capture to you.  Where the browser cannot choose an output, as Safari cannot, the stems do not play while the page listens.  They play after you stop listening.  The page plays no song while it listens, also the song that was open before.  On macOS, set the system output back to your headphones, then press **Play**.  The page remembers your choices.  The kept song ends at its last sound, unless the silence after it is very long.  The automated tests of this route run in Chrome.  A person ran it by hand in Safari with BlackHole 2ch.

## What the browser keeps

Each song you open, and its stems once separated, stays in the browser's storage, so a reload brings it back.  When browser storage is full or refuses a file, the page works in memory instead.  It also does so when the separation worker cannot read the song from storage.  In memory, the page opens and separates a song of up to 100 seconds.  The limit is less for a song of several files, or with stems in memory.  It saves a song of up to 100 seconds, and does not keep the stems.  The **Storage** menu lists the songs kept, opens, renames or forgets one, shows the space used, and can remove the model.  **Rename…** changes the name that the list shows and that **Save** gives the files.  It works also while the song separates.  **Reset…** (also offered when the separation worker stops) fetches the app's files again, bypassing the browser cache, or also deletes everything the page keeps, then reloads: use it when a reload does not help.  **About** links to the model, its code and its paper, and shows the build's version.

## The native app

The native app (`cargo run -p app --release`) plays songs and stems but cannot separate; separation is web only.

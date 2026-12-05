// For `xtask e2e capture`: a tab capture under WebDriver on macOS raises the
// system's screen and audio recording prompt, which no automated check may
// need (TD-109).  So this replaces `getDisplayMedia` with the audio of
// Chrome's fake input device, which plays the scenario's WAV
// (`--use-file-for-fake-audio-capture`).  The page's capture code runs as
// it does after a real pick.  `window.__e2e_capture` keeps the stream, so
// the scenario can end its track as a closed tab does.  Served by `xtask
// serve --inject`, so it runs before the app.
(() => {
  const devices = navigator.mediaDevices;
  if (!devices) return;
  devices.getDisplayMedia = async () => {
    const stream = await devices.getUserMedia({
      audio: { echoCancellation: false, autoGainControl: false, noiseSuppression: false },
    });
    window.__e2e_capture = stream;
    console.log("e2e: getDisplayMedia gives the fake input device");
    return stream;
  };
  // The track ends, as when the shared tab closes.
  window.__e2e_end_capture = () => {
    const track = window.__e2e_capture && window.__e2e_capture.getAudioTracks()[0];
    if (!track) return false;
    track.stop();
    track.dispatchEvent(new Event("ended"));
    return true;
  };
})();

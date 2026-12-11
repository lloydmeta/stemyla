
// The constraints of each stream of the input route.
function audio() {
  return { echoCancellation: false, autoGainControl: false, noiseSuppression: false, channelCount: 2 };
}
export function ld_has_user_media() {
  return !!(navigator.mediaDevices && navigator.mediaDevices.getUserMedia);
}
export function ld_has_sink_id() {
  return typeof AudioContext !== "undefined" && "setSinkId" in AudioContext.prototype;
}
// The audio session of the input route.  WebKit refuses `getUserMedia`
// for audio while `navigator.audioSession.type` is "playback", which
// index.html sets.  So each use of an input holds "play-and-record".  The
// last release sets "playback" again.  The `pageshow` handler of index.html
// reads the count of holds.  A browser with no `navigator.audioSession`
// changes nothing.
const HOLDS = "__stemyla_input_holds";
const held = new WeakSet();
function session_type(type) {
  try {
    if (navigator.audioSession && navigator.audioSession.type !== type) navigator.audioSession.type = type;
  } catch (e) {
    console.warn("audioSession", e);
  }
}
function hold() {
  globalThis[HOLDS] = (globalThis[HOLDS] || 0) + 1;
  session_type("play-and-record");
}
function release() {
  globalThis[HOLDS] = Math.max(0, (globalThis[HOLDS] || 0) - 1);
  if (globalThis[HOLDS] === 0) session_type("playback");
}
// The permission, then the audio devices as [kind, deviceId, label,
// groupId].  The tracks of the permission's stream stop in each case, and
// the hold of the audio session ends.
export async function ld_list() {
  hold();
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: audio() });
    try {
      const all = await navigator.mediaDevices.enumerateDevices();
      return all
        .filter((d) => d.kind === "audioinput" || d.kind === "audiooutput")
        .map((d) => [d.kind, d.deviceId, d.label, d.groupId]);
    } finally {
      for (const t of stream.getTracks()) t.stop();
    }
  } finally {
    release();
  }
}
// The open of the input `id`.  The stream holds the audio session until
// `ld_release` of it.  A failed open ends the hold at once.
export async function ld_open(id) {
  hold();
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: { ...audio(), deviceId: { exact: id } } });
    held.add(stream);
    return stream;
  } catch (e) {
    release();
    throw e;
  }
}
// Ends the hold of the audio session of `stream`, once.  A stream that
// `ld_open` did not give holds nothing.
export function ld_release(stream) {
  if (held.delete(stream)) release();
}
// The settings of the stream's audio track: [channelCount or null, voice
// processing on].
export function ld_settings(stream) {
  const track = stream.getAudioTracks()[0];
  const s = track && track.getSettings ? track.getSettings() : {};
  const channels = typeof s.channelCount === "number" ? s.channelCount : null;
  const voice = s.echoCancellation === true || s.autoGainControl === true || s.noiseSuppression === true;
  return [channels, voice];
}
// The `sinkId` of the audio context `ctx`, or "" for the default.
export function ld_sink_of(ctx) { return typeof ctx.sinkId === "string" ? ctx.sinkId : ""; }
// Asks `ctx` to play on the output `id`: a promise.
export function ld_set_sink(ctx, id) {
  try { return ctx.setSinkId(id); } catch (e) { return Promise.reject(e); }
}
// [navigator.userAgentData.platform or null, navigator.platform or null].
export function ld_platform() {
  const ua = navigator.userAgentData;
  return [
    ua && typeof ua.platform === "string" ? ua.platform : null,
    typeof navigator.platform === "string" ? navigator.platform : null,
  ];
}

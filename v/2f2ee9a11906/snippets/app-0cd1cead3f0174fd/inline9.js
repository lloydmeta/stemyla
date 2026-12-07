
// The worklet: it copies its input to its output (the monitor), and
// copies each render quantum into an interleaved block of `blockFrames`
// frames.  It posts each full block, transferred.  On "flush", it posts
// the part block, then says that it is empty, with the count of blocks
// posted and whether each block's buffer was detached by its post.
const WORKLET = `
class StemylaCapture extends AudioWorkletProcessor {
  constructor(options) {
    super();
    this.frames = options.processorOptions.blockFrames;
    this.block = new Float32Array(2 * this.frames);
    this.at = 0;
    this.posts = 0;
    this.detached = true;
    this.port.onmessage = (e) => {
      if (e.data !== "flush") return;
      if (this.at > 0) this.post(this.block.slice(0, 2 * this.at));
      this.port.postMessage({ flushed: true, posts: this.posts, detached: this.detached });
    };
  }
  post(block) {
    this.port.postMessage({ block }, [block.buffer]);
    this.posts++;
    this.detached = this.detached && block.byteLength === 0;
    this.block = new Float32Array(2 * this.frames);
    this.at = 0;
  }
  process(inputs, outputs) {
    const input = inputs[0];
    const output = outputs[0];
    const n = output[0].length;
    const left = input.length > 0 ? input[0] : null;
    const right = input.length > 1 ? input[1] : left;
    for (let i = 0; i < n; i++) {
      const l = left ? left[i] : 0;
      const r = right ? right[i] : 0;
      output[0][i] = l;
      if (output.length > 1) output[1][i] = r;
      this.block[2 * this.at] = l;
      this.block[2 * this.at + 1] = r;
      this.at++;
      if (this.at === this.frames) this.post(this.block);
    }
    return true;
  }
}
registerProcessor("stemyla-capture", StemylaCapture);
`;
let worklet_url = null;
export function lc_context(rate) { return new AudioContext({ sampleRate: rate }); }
// The worklet plays to `monitor`, or to the context's output when it is null.
export async function lc_start(ctx, stream, block_frames, on_block, on_flushed, monitor) {
  // A bounded wait: a browser can hold the context back for ever.
  if (ctx.state !== "running") await Promise.race([ctx.resume(), new Promise((r) => setTimeout(r, 2000))]);
  if (ctx.state !== "running") throw new Error(`the page's audio is ${ctx.state}`);
  if (!worklet_url) worklet_url = URL.createObjectURL(new Blob([WORKLET], { type: "text/javascript" }));
  await ctx.audioWorklet.addModule(worklet_url);
  const node = new AudioWorkletNode(ctx, "stemyla-capture", {
    numberOfInputs: 1,
    numberOfOutputs: 1,
    outputChannelCount: [2],
    channelCount: 2,
    channelCountMode: "explicit",
    channelInterpretation: "speakers",
    processorOptions: { blockFrames: block_frames },
  });
  node.port.onmessage = (e) => {
    const d = e.data;
    if (d.block) on_block(d.block);
    else if (d.flushed) on_flushed(d.posts, d.detached);
  };
  const source = ctx.createMediaStreamSource(stream);
  source.connect(node);
  // The monitor: the user hears the tab that the browser mutes.
  const target = monitor || ctx.destination;
  node.connect(target);
  return { node, source, target };
}
export function lc_flush(graph) { graph.node.port.postMessage("flush"); }
// Stops each track of the stream, ends the graph and closes the context.
// Gives the close, so a caller can wait until the context is gone.
export function lc_stop(ctx, stream, graph) {
  for (const t of stream.getTracks()) t.stop();
  if (graph) {
    graph.node.port.onmessage = null;
    try { graph.source.disconnect(); } catch (_) {}
    try { graph.node.disconnect(); } catch (_) {}
  }
  return ctx.close().catch(() => {});
}
// Calls `on_ended` when an audio track of the stream ends: the tab's
// sharing stopped.
export function lc_on_ended(stream, on_ended) {
  for (const t of stream.getAudioTracks()) t.addEventListener("ended", () => on_ended());
}
export function lc_close(ctx) { ctx.close().catch(() => {}); }
// The tab route: `getDisplayMedia`, and the constraint
// `suppressLocalAudioPlayback`.  The constraint is a proxy for the sound of
// a tab: a browser whose picker shares only a screen or a window has
// `getDisplayMedia` too (finding 3-10 of review round 3 of M4).
export function lc_has_tab_route() {
  const media = navigator.mediaDevices;
  if (!media || !media.getDisplayMedia || !media.getSupportedConstraints) return false;
  return media.getSupportedConstraints().suppressLocalAudioPlayback === true;
}
// The tab route, with the settings of the M0 probe.  The page's own tab
// stays out of the picker, since the monitor would feed back into the
// capture.
export async function lc_pick_tab() {
  return navigator.mediaDevices.getDisplayMedia({
    video: true,
    audio: {
      suppressLocalAudioPlayback: true,
      echoCancellation: false,
      autoGainControl: false,
      noiseSuppression: false,
    },
    systemAudio: "exclude",
    selfBrowserSurface: "exclude",
  });
}
// What the stream gives: [has an audio track, suppressLocalAudioPlayback
// (or null)].
export function lc_check(stream) {
  const track = stream.getAudioTracks()[0];
  if (!track) return [false, null];
  const s = track.getSettings ? track.getSettings() : {};
  const suppressed = typeof s.suppressLocalAudioPlayback === "boolean" ? s.suppressLocalAudioPlayback : null;
  return [true, suppressed];
}
export function lc_stop_video(stream) { for (const t of stream.getVideoTracks()) t.stop(); }
export function lc_stop_tracks(stream) { for (const t of stream.getTracks()) t.stop(); }
export function lc_kept(key) { try { return localStorage.getItem(key); } catch (_) { return null; } }
export function lc_keep(key, value) {
  // `None` reaches here as `undefined`: `== null` takes both.
  try { if (value == null) localStorage.removeItem(key); else localStorage.setItem(key, value); } catch (_) {}
}
// The local date and time: [year, month, day, hour, minute].
export function lc_now() {
  const d = new Date();
  return [d.getFullYear(), d.getMonth() + 1, d.getDate(), d.getHours(), d.getMinutes()];
}

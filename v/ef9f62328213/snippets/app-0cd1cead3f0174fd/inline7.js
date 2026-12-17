
// Reads `ranges[2i]..ranges[2i + 1]` of each `File` of `files` (null: no
// read), each on its own promise, so one bad lane does not lose the
// others'.  Gives a Uint8Array, null, or the error's text for each.
export async function pb_read(files, ranges) {
  const got = await Promise.allSettled(files.map((f, i) =>
    f ? f.slice(ranges[2 * i], ranges[2 * i + 1]).arrayBuffer() : Promise.resolve(null)));
  return got.map((r) => r.status === "fulfilled"
    ? (r.value ? new Uint8Array(r.value) : null)
    : String((r.reason && r.reason.name) || r.reason));
}
export function pb_sleep(ms) { return new Promise((r) => setTimeout(r, ms)); }
export function pb_now() { return performance.now(); }
// Logs `prefix` and the SHA-256 of `bytes` in hex, for `?checkreads=1`.
// WebCrypto copies the bytes at the call, so the caller may reuse them.
export function pb_log_digest(bytes, prefix) {
  crypto.subtle.digest("SHA-256", bytes).then((d) =>
    console.info(prefix + Array.from(new Uint8Array(d), (b) => b.toString(16).padStart(2, "0")).join("")));
}
// A waker of the reader of a growing song: `pb_wait` ends at the earlier
// of its timer and `pb_wake`.  A wake with no wait in flight ends the next
// wait at once.  A hidden tab can slow the timer, not the wake.
export function pb_waker() { return { wake: null, woken: false }; }
export function pb_wake(w) { if (w.wake) w.wake(); else w.woken = true; }
export function pb_wait(w, ms) {
  if (w.woken) { w.woken = false; return Promise.resolve(); }
  return new Promise((r) => {
    const done = () => { clearTimeout(t); w.wake = null; w.woken = false; r(); };
    const t = setTimeout(done, ms);
    w.wake = done;
  });
}

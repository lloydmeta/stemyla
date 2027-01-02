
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

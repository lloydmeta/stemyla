
// The monitor's gain node in the capture context, to its output.
export function lg_gain(ctx, value) {
  const gain = new GainNode(ctx, { gain: value });
  gain.connect(ctx.destination);
  return gain;
}
export function lg_set_gain(node, value) {
  if (node) node.gain.value = value;
}
export function lg_now() { return performance.now(); }
export function lg_gain_value(node) { return node ? node.gain.value : NaN; }

// Where the marks of a chart go: the value axis with round ticks, a place on the time
// or option axis for every point, which of their labels fit, and the marks themselves —
// one path per line (broken where a value is missing) or grouped bars. Pure, so it is
// tested with `node --test`; chart.js draws what this returns.

/** Space around the plot: room for the value labels on the left and the axis below. */
export const PAD = { top: 12, right: 12, bottom: 24, left: 56 };
const LABEL_W = 64;
const BAR_GAP = 2;
/** Bars stay thin on a wide chart: a mark, not a block. */
const BAR_MAX = 40;

/** A round step near `span / count`: 1, 2 or 5 times a power of ten. */
export function niceStep(span, count) {
  if (!(span > 0)) return 1;
  const raw = span / Math.max(1, count);
  const pow = 10 ** Math.floor(Math.log10(raw));
  const m = raw / pow;
  return (m <= 1 ? 1 : m <= 2 ? 2 : m <= 5 ? 5 : 10) * pow;
}

/**
 * Ticks of the value axis. Zero is always on it, so bars start from it and lines are not
 * read as larger than they are; goal lines are in range too.
 */
export function valueTicks(values, count = 4) {
  let lo = 0;
  let hi = 0;
  for (const v of values) {
    if (v === null || !Number.isFinite(v)) continue;
    if (v < lo) lo = v;
    if (v > hi) hi = v;
  }
  if (lo === hi) hi = lo + 1;
  const step = niceStep(hi - lo, count);
  const first = Math.floor(lo / step) * step;
  const last = Math.ceil(hi / step) * step;
  const ticks = [];
  // Rounded, so 0.1 + 0.2 does not become a label 0.30000000000000004.
  for (let v = first; v <= last + step / 2; v += step) ticks.push(Number(v.toPrecision(12)));
  return { lo: first, hi: last, ticks };
}

/** Every how many points an axis label is shown, so labels do not overlap. */
export function labelEvery(n, plotWidth) {
  if (n <= 1) return 1;
  const room = Math.max(1, Math.floor(plotWidth / LABEL_W));
  return Math.max(1, Math.ceil(n / room));
}

/** Average width of a character of an axis label, in pixels. */
const CHAR_W = 6.5;

/** A label cut with "…" to fit `room` pixels: option names can be long. */
export function fitLabel(text, room) {
  const s = String(text ?? "");
  const max = Math.max(1, Math.floor(room / CHAR_W));
  return s.length <= max ? s : `${s.slice(0, Math.max(1, max - 1)).trimEnd()}…`;
}

/** Totals of each point over the series, for the axis of a stack. */
export function stackTotals(series) {
  const n = series[0]?.length ?? 0;
  return Array.from({ length: n }, (_, i) => series.reduce((sum, s) => sum + (has(s[i]) && s[i] > 0 ? s[i] : 0), 0));
}

/**
 * `series`: arrays of numbers or null, all as long as there are points; `lines`: goal
 * values. Returns the axes and, per series, a line path or bars; `stacked` puts the bars
 * of a point one on another (only values above zero are stacked).
 */
export function chartLayout({ series, lines = [], width, height, bar = false, stacked = false }) {
  const n = series[0]?.length ?? 0;
  const w = Math.max(1, width - PAD.left - PAD.right);
  const h = Math.max(1, height - PAD.top - PAD.bottom);
  if (stacked) bar = true;
  const all = [];
  if (stacked) all.push(...stackTotals(series));
  else for (const s of series) for (const v of s) all.push(v);
  const axis = valueTicks([...all, ...lines]);
  const y = (v) => PAD.top + h - ((v - axis.lo) / (axis.hi - axis.lo)) * h;
  // Bars sit in the middle of their slot; line points spread to the edges.
  const slot = n ? w / n : w;
  const x = bar ? (i) => PAD.left + slot * (i + 0.5) : (i) => PAD.left + (n > 1 ? (w * i) / (n - 1) : w / 2);
  const marks = stacked ? stackBars(series, slot, x, y) : series.map((s, k) => (bar ? bars(s, k, series.length, slot, x, y, axis) : { path: linePath(s, x, y), alone: alonePoints(s, x, y) }));
  return {
    n,
    x,
    y,
    plot: { left: PAD.left, top: PAD.top, width: w, height: h },
    ticks: axis.ticks.map((v) => ({ v, y: round(y(v)) })),
    every: labelEvery(n, w),
    lines: lines.map((v) => ({ v, y: round(y(v)) })),
    marks,
  };
}

const round = (v) => Math.round(v * 10) / 10;

/** One path for a whole line, so a thousand points are one element; a gap breaks it. */
export function linePath(values, x, y) {
  let d = "";
  let open = false;
  for (let i = 0; i < values.length; i++) {
    const v = values[i];
    if (v === null || !Number.isFinite(v)) {
      open = false;
      continue;
    }
    d += `${open ? "L" : "M"}${round(x(i))},${round(y(v))}`;
    open = true;
  }
  return d;
}

const has = (v) => v !== null && v !== undefined && Number.isFinite(v);

/** Points with no value on either side: a line would not show them, so they get a dot. */
export function alonePoints(values, x, y) {
  const out = [];
  for (let i = 0; i < values.length; i++) {
    if (has(values[i]) && !has(values[i - 1]) && !has(values[i + 1])) out.push({ x: round(x(i)), y: round(y(values[i])) });
  }
  return out;
}

function bars(values, k, count, slot, x, y, axis) {
  const each = Math.max(1, Math.min(BAR_MAX, (slot * 0.7) / count - (count > 1 ? BAR_GAP : 0)));
  const group = count * each + (count - 1) * BAR_GAP;
  const base = y(Math.max(axis.lo, Math.min(0, axis.hi)));
  return {
    bars: values.map((v, i) => {
      // Zero is the base line itself, no bar.
      if (v === null || !Number.isFinite(v) || v === 0) return null;
      const left = x(i) - group / 2 + k * (each + BAR_GAP);
      const top = Math.min(base, y(v));
      return { i, x: round(left), y: round(top), w: round(each), h: round(Math.max(1, Math.abs(base - y(v)))) };
    }),
  };
}

/** The point nearest to a place on the plot, for the pointer. */
export function nearestPoint(px, n, layout) {
  if (!n) return -1;
  let best = 0;
  let dist = Infinity;
  // Points are evenly spaced, so the nearest is found from the position, then checked.
  const guess = Math.max(0, Math.min(n - 1, Math.round(((px - layout.plot.left) / layout.plot.width) * (n - 1))));
  for (let i = Math.max(0, guess - 2); i <= Math.min(n - 1, guess + 2); i++) {
    const d = Math.abs(layout.x(i) - px);
    if (d < dist) [best, dist] = [i, d];
  }
  return best;
}

/** Bars of every series at a point, one on another from the base: series order is stack order. */
function stackBars(series, slot, x, y) {
  const each = Math.max(1, Math.min(BAR_MAX, slot * 0.7));
  const n = series[0]?.length ?? 0;
  const below = new Array(n).fill(0);
  return series.map((s) => ({
    bars: s.map((v, i) => {
      if (!has(v) || v <= 0) return null;
      const bottom = y(below[i]);
      below[i] += v;
      const top = y(below[i]);
      return { i, x: round(x(i) - each / 2), y: round(top), w: round(each), h: round(Math.max(1, bottom - top)) };
    }),
  }));
}

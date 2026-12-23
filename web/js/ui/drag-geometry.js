// Where a dragged thing lands (docs/025): pure functions of rectangles and a point, so the
// tests check them without a browser. A rect is `{ left, top, right, bottom }`, as
// getBoundingClientRect gives it.

const middle = (a, b) => (a + b) / 2;

/** A row of a tree: the upper quarter drops before it, the lower quarter after it, the
 *  middle into it; where going in is not allowed, the halves. */
export function treeZone(rect, y, canInside = true) {
  const at = (y - rect.top) / (rect.bottom - rect.top || 1);
  if (!canInside) return at < 0.5 ? "before" : "after";
  return at < 0.25 ? "before" : at > 0.75 ? "after" : "inside";
}

/** Items one under another, `rects` in their order: the place for a point, 0..n. */
export function listIndex(rects, y) {
  const i = rects.findIndex((r) => y < middle(r.top, r.bottom));
  return i < 0 ? rects.length : i;
}

/** Items in their order, cut into the lines they fill (a grid of blocks). */
function lines(rects) {
  const out = [];
  rects.forEach((r, i) => {
    const line = out.at(-1);
    if (line && r.top < line.bottom - 1 && r.bottom > line.top + 1) {
      line.items.push(i);
      line.top = Math.min(line.top, r.top);
      line.bottom = Math.max(line.bottom, r.bottom);
    } else out.push({ top: r.top, bottom: r.bottom, items: [i] });
  });
  return out;
}

/** The line of items nearest to height `y`. */
function nearestLine(rects, y) {
  let best = null;
  let gap = Infinity;
  for (const line of lines(rects)) {
    const d = y < line.top ? line.top - y : y > line.bottom ? y - line.bottom : 0;
    if (d < gap) [best, gap] = [line, d];
  }
  return best;
}

/** Items that wrap onto lines (tabs): the line by `y`, then the place by the middle of each item, 0..n. */
export function wrapIndex(rects, x, y) {
  if (!rects.length) return 0;
  const { items } = nearestLine(rects, y);
  const i = items.find((k) => x < middle(rects[k].left, rects[k].right));
  return i ?? items.at(-1) + 1;
}

/**
 * Items flowing in lines, as blocks fill a grid: the place for a point, 0..n. The line is
 * the one the point is in, or the nearest; in it, before the first item whose middle is to
 * the right of the point. An item alone in its line (a wide block) splits by height,
 * unless the point is in the free space to its right.
 */
export function flowIndex(rects, x, y) {
  if (!rects.length) return 0;
  const { items } = nearestLine(rects, y);
  if (items.length === 1) {
    const r = rects[items[0]];
    if (x > r.right) return items[0] + 1;
    return y < middle(r.top, r.bottom) ? items[0] : items[0] + 1;
  }
  return wrapIndex(rects, x, y);
}

/**
 * The insertion mark for place `i` among blocks in a grid `width` px wide with `gap`
 * between them: a vertical line in the gap before block `i` (after the last one for the
 * end), or a horizontal one above or under a block as wide as the grid. `{ x, y, w, h }`
 * in the rects' coordinates; null without blocks.
 */
export function flowMark(rects, i, width, gap) {
  if (!rects.length) return null;
  const after = i >= rects.length;
  const r = rects[after ? rects.length - 1 : i];
  const line = 3;
  if (r.right - r.left >= width - 1) {
    const y = after ? r.bottom + gap / 2 : r.top - gap / 2;
    return { x: r.left, y: y - line / 2, w: r.right - r.left, h: line };
  }
  const x = after ? r.right + gap / 2 : r.left - gap / 2;
  return { x: x - line / 2, y: r.top, w: line, h: r.bottom - r.top };
}

/** The width in columns for a block pulled to `width` px: the nearest whole number, 1..max. */
export function snapSpan(width, colWidth, gap, max = 4) {
  const n = Math.round((width + gap) / (colWidth + gap));
  return Math.min(max, Math.max(1, n));
}

/** Scrolling near an edge while dragging: px per frame, negative towards the start; 0
 *  further than `edge` from both edges. */
export function edgeSpeed(pos, start, end, edge = 40, max = 18) {
  if (end - start < edge * 3) return 0;
  if (pos < start + edge) return -Math.ceil(max * Math.min(1, (start + edge - pos) / edge));
  if (pos > end - edge) return Math.ceil(max * Math.min(1, (pos - (end - edge)) / edge));
  return 0;
}

/** The list with the item at `from` put at the place `to` (counted before the move);
 *  the same list when the item stays where it was. */
export function moveItem(list, from, to) {
  if (to === from || to === from + 1) return list.slice();
  const out = list.slice();
  const [it] = out.splice(from, 1);
  out.splice(to > from ? to - 1 : to, 0, it);
  return out;
}

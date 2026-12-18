// Which rows of a long list to draw: only those in view plus a margin, so ten thousand
// rows cost as much as forty. Pure arithmetic, tested with `node --test`.

/**
 * `{ start, end, top }`: draw rows `start..end` (end exclusive), the first one `top` px
 * from the start of the list.
 */
export function visibleRange({ scrollTop, viewport, rowHeight, total, overscan = 8 }) {
  if (total === 0 || rowHeight <= 0) return { start: 0, end: 0, top: 0 };
  const first = Math.floor(Math.max(0, scrollTop) / rowHeight);
  const count = Math.ceil(viewport / rowHeight) + 1;
  const start = Math.max(0, Math.min(first, total - 1) - overscan);
  const end = Math.min(total, first + count + overscan);
  return { start, end, top: start * rowHeight };
}

/** Should the next page be loaded: fewer than `ahead` screens of rows left below. */
export function nearEnd({ scrollTop, viewport, rowHeight, total, ahead = 2 }) {
  return total * rowHeight - (scrollTop + viewport) < viewport * ahead;
}

/** The scroll position that brings row `index` into view, or `null` if it is already. */
export function scrollFor({ index, scrollTop, viewport, rowHeight, header = 0 }) {
  const top = index * rowHeight;
  const bottom = top + rowHeight;
  if (top < scrollTop) return top;
  if (bottom > scrollTop + viewport - header) return bottom - viewport + header;
  return null;
}

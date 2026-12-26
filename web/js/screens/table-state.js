// How a person set up a table: column order, widths and hidden columns, sort, filters
// and search. Kept in this browser per place — a collection (`table:<id>`) or a block of
// a page (`block:<page>:<n>`); a field that is gone is dropped quietly. A block starts
// from its view's columns and sort.

/** Columns every record has, after the fields. `sort`: the API's name, if sortable. */
export const META = [
  { id: "@owner", key: "owner", sort: null, label: "col_owner", width: 140 },
  { id: "@created_at", key: "created_at", sort: "created_at", label: "col_created", width: 150 },
  { id: "@updated_at", key: "updated_at", sort: "updated_at", label: "col_updated", width: 150 },
];

const WIDTH = { "core.long_text": 260, "core.text": 200, "core.bool": 90, "core.date": 120, "core.datetime": 150, "core.money": 150 };

export const defaultWidth = (type) => WIDTH[type] ?? 140;

/** The form field a column shows, as `source.id`; null for «Создано» and the like (docs/039). */
export const columnField = (col) => (col?.field ? `${col.field.source}.${col.field.id}` : null);

// Widths from content (docs/032): an average character of the system font at --fs, the
// header's a little narrower but bold with room for the sort arrow.
const CHAR = 7.4;
const HEAD_CHAR = 7;
const SORT_ROOM = 14;
const BADGE_ROOM = 16;
const PAD = 26;
export const FIT_MIN = 64;
export const FIT_MAX = 360;
export const FIT_TITLE_MAX = 420;

/**
 * When the shown columns are wider than `room`, the widest give way, each down to
 * `least` at most: the rest stays readable without scrolling sideways. `widths`: id → px.
 */
export function shrinkWidest(widths, shown, room, least = 240) {
  const out = new Map(widths);
  const total = () => shown.reduce((sum, id) => sum + (out.get(id) ?? 0), 0);
  for (let excess = total() - room; excess > 0; excess = total() - room) {
    const order = shown.filter((id) => (out.get(id) ?? 0) > least).sort((a, b) => out.get(b) - out.get(a));
    if (!order.length) break;
    const [first, second] = order;
    const floor = Math.max(least, second ? out.get(second) : least);
    // Down to the next widest at most, so the two share what is left to give.
    const next = Math.max(floor, out.get(first) - excess);
    out.set(first, next === out.get(first) ? out.get(first) - 1 : next);
  }
  return out;
}

/**
 * A column as wide as nine of ten of its texts among `texts`, and its header, within
 * reason: a rare long value is cut (and read on hover) rather than widening the column.
 */
export function fitWidth(label, texts, { max = FIT_MAX, badge = false } = {}) {
  const sizes = texts.map((s) => s.length * CHAR + (badge && s ? BADGE_ROOM : 0)).sort((a, b) => a - b);
  const most = sizes.length ? sizes[Math.floor(0.9 * (sizes.length - 1))] : 0;
  const longest = Math.max(label.length * HEAD_CHAR + SORT_ROOM, most);
  return Math.round(Math.min(max, Math.max(FIT_MIN, longest + PAD)));
}

function read(key) {
  try {
    return JSON.parse(localStorage.getItem(key)) ?? {};
  } catch {
    return {};
  }
}

/**
 * The state of a table whose fields (from `store.fieldsOf`) are `fields`:
 * `{ columns: [{ id, width, hidden, set }], sort: "-created_at" | null, filters: [{ field,
 * op, value }], q }`. `base`: `{ columns: [ids] | null, sort }` the place starts with;
 * without base columns (or with none listed, as a view for any table) every field is shown. Fields not listed come last. `set`: the
 * person dragged the width; other columns may be sized from their content.
 */
export function loadState(key, fields, base = {}) {
  const saved = read(key);
  const known = new Map([...fields.map((f) => [f.id, defaultWidth(f.type)]), ...META.map((m) => [m.id, m.width])]);
  const baseColumns = base.columns?.length ? base.columns : null;
  const start = baseColumns ? baseColumns.filter((id) => known.has(id)).map((id) => ({ id, width: known.get(id), hidden: false })) : [];
  const columns = (saved.columns ?? start).filter((c) => known.has(c.id));
  const listed = new Set(columns.map((c) => c.id));
  // Without saved columns, a place with base columns hides the rest; new fields show.
  const hideRest = !saved.columns && Boolean(baseColumns);
  for (const [id, width] of known) if (!listed.has(id)) columns.push({ id, width, hidden: hideRest });
  const sortable = new Set([...fields.filter((f) => f.ops.length).map((f) => f.id), "created_at", "updated_at"]);
  const sort = "sort" in saved ? saved.sort : (base.sort ?? null);
  const sortId = sort?.replace(/^-/, "");
  return {
    columns,
    sort: sortId && sortable.has(sortId) ? sort : null,
    filters: (saved.filters ?? []).filter((f) => fields.some((x) => x.id === f.field && x.ops.includes(f.op))),
    q: typeof saved.q === "string" ? saved.q : "",
  };
}

export function saveState(key, state) {
  try {
    localStorage.setItem(key, JSON.stringify(state));
  } catch {
    // A full or blocked storage only costs the remembered layout.
  }
}

/** Forget what a person set up here: the place's own setup again. */
export function resetState(key) {
  try {
    localStorage.removeItem(key);
  } catch {
    // Nothing kept, nothing to forget.
  }
}

/** Is the state the one the server used for the records it put into the HTML? */
export const isDefault = (state, base = {}) => (state.sort ?? null) === (base.sort ?? null) && !state.filters.length && !state.q;

/** A view's or block's sort `{ field, dir }` as the API writes it. */
export const sortParam = (sort) => (sort ? `${sort.dir === "desc" ? "-" : ""}${sort.field}` : null);

/** The next sort after a click on a column: ascending, descending, none. */
export function nextSort(current, id) {
  if (current === id) return `-${id}`;
  if (current === `-${id}`) return null;
  return id;
}

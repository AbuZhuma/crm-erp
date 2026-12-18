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

function read(key) {
  try {
    return JSON.parse(localStorage.getItem(key)) ?? {};
  } catch {
    return {};
  }
}

/**
 * The state of a table whose fields (from `store.fieldsOf`) are `fields`:
 * `{ columns: [{ id, width, hidden }], sort: "-created_at" | null, filters: [{ field,
 * op, value }], q }`. `base`: `{ columns: [ids] | null, sort }` the place starts with;
 * without base columns every field is shown. Fields not listed come last.
 */
export function loadState(key, fields, base = {}) {
  const saved = read(key);
  const known = new Map([...fields.map((f) => [f.id, defaultWidth(f.type)]), ...META.map((m) => [m.id, m.width])]);
  const start = base.columns ? base.columns.filter((id) => known.has(id)).map((id) => ({ id, width: known.get(id), hidden: false })) : [];
  const columns = (saved.columns ?? start).filter((c) => known.has(c.id));
  const listed = new Set(columns.map((c) => c.id));
  // Without saved columns, a place with base columns hides the rest; new fields show.
  const hideRest = !saved.columns && Boolean(base.columns);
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

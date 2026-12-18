// How a person set up the table of a collection: column order, widths and hidden
// columns, sort, filters and search. Kept in this browser per collection; a field that
// is gone (removed, or no longer readable) is dropped quietly.

const KEY = (collId) => `table:${collId}`;

/** Columns every record has, after the fields. `sort`: the API's name, if sortable. */
export const META = [
  { id: "@owner", key: "owner", sort: null, label: "col_owner", width: 140 },
  { id: "@created_at", key: "created_at", sort: "created_at", label: "col_created", width: 150 },
  { id: "@updated_at", key: "updated_at", sort: "updated_at", label: "col_updated", width: 150 },
];

const WIDTH = { "core.long_text": 260, "core.text": 200, "core.bool": 90, "core.date": 120, "core.datetime": 150, "core.money": 150 };

export const defaultWidth = (type) => WIDTH[type] ?? 140;

function read(collId) {
  try {
    return JSON.parse(localStorage.getItem(KEY(collId))) ?? {};
  } catch {
    return {};
  }
}

/**
 * The state for a collection whose fields (from `store.fieldsOf`) are `fields`:
 * `{ columns: [{ id, width, hidden }], sort: "-created_at" | null, filters: [{ field,
 * op, value }], q }`. New fields are appended as shown columns.
 */
export function loadState(collId, fields) {
  const saved = read(collId);
  const known = new Map([...fields.map((f) => [f.id, defaultWidth(f.type)]), ...META.map((m) => [m.id, m.width])]);
  const columns = (saved.columns ?? []).filter((c) => known.has(c.id));
  const listed = new Set(columns.map((c) => c.id));
  for (const [id, width] of known) if (!listed.has(id)) columns.push({ id, width, hidden: false });
  const sortable = new Set([...fields.filter((f) => f.ops.length).map((f) => f.id), "created_at", "updated_at"]);
  const sortId = saved.sort?.replace(/^-/, "");
  return {
    columns,
    sort: sortId && sortable.has(sortId) ? saved.sort : null,
    filters: (saved.filters ?? []).filter((f) => fields.some((x) => x.id === f.field && x.ops.includes(f.op))),
    q: typeof saved.q === "string" ? saved.q : "",
  };
}

export function saveState(collId, state) {
  try {
    localStorage.setItem(KEY(collId), JSON.stringify(state));
  } catch {
    // A full or blocked storage only costs the remembered layout.
  }
}

/** Is the state the one the server used for the page it put into the HTML? */
export const isDefault = (state) => !state.sort && !state.filters.length && !state.q;

/** The next sort after a click on a column: ascending, descending, none. */
export function nextSort(current, id) {
  if (current === id) return `-${id}`;
  if (current === `-${id}`) return null;
  return id;
}

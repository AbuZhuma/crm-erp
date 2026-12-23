// A widget of a few records (docs/023): the source's conditions and order, its columns,
// and "Add" for whoever may make records there. A row opens its record in the panel.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { formatValue } from "../fields/index.js";
import { formatDateTime } from "../core/format.js";
import { sourceCollection, sourceRecords } from "./records.js";
import { icon } from "../ui/icon.js";

export const load = (w) => sourceRecords(w);

const META = { created_at: "col_created", updated_at: "col_updated" };

function columnsOf(w, coll) {
  const { store } = w.app;
  const fields = store.fieldsOf(coll);
  const ids = w.def.source.columns?.length ? w.def.source.columns : [store.titleField(coll)?.id].filter(Boolean);
  return ids.map((id) => (META[id] ? { id, meta: true, title: t(META[id]) } : fields.find((f) => f.id === id))).filter(Boolean);
}

function cell(w, col, row) {
  const { ctx } = w.app;
  if (col.meta) return formatDateTime(row[col.id], ctx.lang, ctx.tz);
  return formatValue(col, row[col.source]?.[col.id], ctx);
}

export function draw(w, data) {
  const { store } = w.app;
  const coll = sourceCollection(w);
  if (store.canCollection("records.create", coll) && !store.archived) w.tools(el("button", { type: "button", class: "btn btn-ghost btn-small", onclick: () => w.add(coll) }, icon("plus"), t("widget_add")));
  if (!data.items.length) return el("p", { class: "text-muted widget-empty" }, t("records_none"));
  const cols = columnsOf(w, coll);
  const [first, ...rest] = cols;
  const name = (row) => (first ? cell(w, first, row) : "") || row.id.slice(0, 8);
  return el(
    "table",
    { class: "widget-list", "aria-label": cols.map((c) => (c.meta ? c.title : title(c.title))).join(", ") },
    el(
      "tbody",
      {},
      data.items.map((row) => el("tr", {}, el("td", {}, el("button", { type: "button", class: "btn-link widget-open", onclick: () => w.open(row, coll) }, name(row))), rest.map((c) => el("td", { class: "text-muted" }, cell(w, c, row))))),
    ),
  );
}

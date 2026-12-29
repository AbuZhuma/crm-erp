// The right column of a record's page (docs/081): the record's other fields to read, and
// the records of other tables that refer to it (a topic's sessions and mistakes), each
// opening in the panel.

import * as api from "../core/api.js";
import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { formatValue, typeOf } from "../fields/index.js";
import { icon } from "../ui/icon.js";

/** Records shown of each referring table; the rest only counted. */
const RELATED_MAX = 10;

const empty = (v) => v === null || v === undefined || v === "" || (Array.isArray(v) && !v.length);

/** A text to read is on a page of its own, opened beside this one (docs/089). */
export const readPath = (ctx, record, field) => `/read/${ctx.store.ws.id}/${record.id}/${encodeURIComponent(field.id)}`;

/** A value to read: long text whole (a text to read as a link), a link clickable, a reference by its title. */
function valueNode(field, v, ctx, record) {
  const type = typeOf(field.type);
  if (field.reading) return el("a", { class: "record-side-read", href: readPath(ctx, record, field), target: "_blank", rel: "noopener" }, icon("book"), t("read_open"));
  if (field.type === "core.long_text") return el("p", { class: "record-side-long" }, String(v));
  const node = el("div", { class: "record-side-value" }, type.cell?.(v, field, ctx) ?? type.view?.(v, ctx) ?? formatValue(field, v, ctx));
  if (type.async) type.async(v, ctx).then((s) => (node.textContent = s));
  return node;
}

/** Filled fields but those named in `skip`. */
export function fieldList(app, record, fields, skip) {
  const rows = [];
  for (const f of fields) {
    if (skip.has(f.id)) continue;
    const v = record[f.source]?.[f.id];
    if (empty(v)) continue;
    rows.push(el("dt", {}, title(f.title)), el("dd", {}, valueNode(f, v, app.ctx, record)));
  }
  return rows.length ? el("dl", { class: "record-side-fields" }, rows) : el("p", { class: "text-muted" }, t("record_page_no_fields"));
}

/** Reference fields of every readable table that may point at a record of `collId`. */
function referring(store, collId) {
  const out = [];
  for (const c of store.collections.values()) {
    if (c.archived_at || !store.canCollection("records.read", c.id)) continue;
    for (const f of store.fieldsOf(c.id)) {
      if (f.type === "core.ref" && store.refTargets(f.target).some((x) => x.id === collId)) out.push({ coll: c, field: f });
    }
  }
  return out;
}

/** A line of a referring record: its title, else its first date; and its first duration. */
function rowText(app, coll, r) {
  const { store, ctx } = app;
  const fields = store.fieldsOf(coll.id);
  const valueOf = (f) => r[f.source]?.[f.id];
  const named = store.titleField(coll.id);
  const dated = fields.find((f) => (f.type === "core.date" || f.type === "core.datetime") && !empty(valueOf(f)));
  const lasted = fields.find((f) => f.type === "core.duration" && !empty(valueOf(f)));
  const main = (named && valueOf(named)) || (dated && formatValue(dated, valueOf(dated), ctx)) || r.id.slice(0, 8);
  return lasted ? `${main} · ${formatValue(lasted, valueOf(lasted), ctx)}` : main;
}

async function group(app, record, { coll, field }) {
  const page = await api.get(app.store.path(`/collections/${coll.id}/records`), [
    [`f.${field.id}`, `eq:${record.id}`],
    ["sort", "-created_at"],
    ["limit", String(RELATED_MAX)],
    ["count", "true"],
  ]);
  if (!page.count) return null;
  const heading = `${coll.name} · ${title(field.title)}`;
  return el(
    "section",
    { class: "record-related" },
    el("h3", { class: "record-side-title" }, heading, el("span", { class: "text-muted" }, ` · ${page.count}`)),
    el(
      "ul",
      { class: "record-related-list" },
      page.items.map((r) => el("li", {}, el("button", { type: "button", class: "btn-link", onclick: () => app.panel.open(coll.id, r.id) }, rowText(app, coll, r)))),
    ),
  );
}

/** Records of other tables referring to this one, filled in when they come; null when no
 * table may refer to it. */
export function related(app, record) {
  const sources = referring(app.store, record.collection_id);
  if (!sources.length) return null;
  const node = el("div", { class: "record-related-all" }, el("p", { class: "text-muted" }, t("loading")));
  Promise.all(sources.map((s) => group(app, record, s).catch(() => null))).then((parts) => {
    const shown = parts.filter(Boolean);
    fill(node, shown.length ? shown : el("p", { class: "text-muted" }, t("record_page_no_related")));
  });
  return node;
}

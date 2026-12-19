// A widget of the nearest dates of a table (docs/023): "Exam — in 87 days". The source
// names the date field; dates already past are not shown, the nearest come first.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { formatDate, toIsoDateTime, zonedParts } from "../core/format.js";
import { sourceCollection, sourceRecords } from "./records.js";

const DAY = 86_400_000;
const pad = (n) => String(n).padStart(2, "0");

const isoOf = (p) => `${p.y}-${pad(p.m)}-${pad(p.d)}`;

/** Today in the member's time zone, `YYYY-MM-DD`. */
const today = (tz) => isoOf(zonedParts(Date.now(), tz));

/** The local day of a date or a moment. */
function dayOf(v, tz) {
  if (typeof v !== "string") return null;
  if (v.length === 10) return v;
  return isoOf(zonedParts(Date.parse(v), tz));
}

const utc = (iso) => Date.UTC(Number(iso.slice(0, 4)), Number(iso.slice(5, 7)) - 1, Number(iso.slice(8, 10)));

/** From the start of today on: a moment field compares with the moment it starts. */
export function load(w) {
  const { store, ctx } = w.app;
  const field = w.def.source.date;
  const type = ["created_at", "updated_at"].includes(field) ? "core.datetime" : store.fieldsOf(sourceCollection(w)).find((f) => f.id === field)?.type;
  const day = today(ctx.tz);
  const value = type === "core.datetime" ? toIsoDateTime(day, { h: 0, mi: 0 }, ctx.tz) : day;
  return sourceRecords(w, { extra: [{ field, op: "gte", value }], sort: field });
}

function left(days) {
  if (days === 0) return t("widget_today");
  if (days === 1) return t("widget_tomorrow");
  return t("widget_in_days", { n: days });
}

export function draw(w, data) {
  const { store, ctx } = w.app;
  const coll = sourceCollection(w);
  if (!data.items.length) return el("p", { class: "text-muted widget-empty" }, t("widget_no_dates"));
  const tf = store.titleField(coll);
  const field = store.fieldsOf(coll).find((f) => f.id === w.def.source.date);
  const now = today(ctx.tz);
  return el(
    "ul",
    { class: "widget-dates" },
    data.items.map((row) => {
      const day = dayOf(row[field?.source ?? "fields"]?.[w.def.source.date], ctx.tz);
      const days = day ? Math.round((utc(day) - utc(now)) / DAY) : null;
      const name = (tf && row[tf.source]?.[tf.id]) || row.id.slice(0, 8);
      return el(
        "li",
        {},
        el("button", { type: "button", class: "btn-link widget-open", onclick: () => w.open(row, coll) }, name),
        el("span", { class: "widget-days" }, days === null ? "—" : left(days)),
        day ? el("span", { class: "text-muted" }, formatDate(day, ctx.lang)) : null,
      );
    }),
  );
}

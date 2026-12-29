// How the builder names and marks details: titles of anything the client knows and the
// icon of each kind, so the palette, the canvas and the settings say it the same way.

import { t, title } from "../../core/i18n.js";
import { processDef } from "../../core/processes.js";

/** The title of any detail the client knows: schema, interface, view, form, process, action, rule, widget, metric, template; `*` is any table. */
export function detailTitle(store, id) {
  if (id === "*") return t("widget_any_table");
  const { catalog } = store;
  const d =
    catalog.widgets.find((w) => w.id === id) ??
    catalog.metrics.find((m) => m.id === id) ?? store.schemaById(id) ?? store.views.get(id) ?? store.packageForms.get(id) ?? store.templates.get(id) ?? processDef(id) ?? store.actionDefs.get(id) ?? store.ruleDefs.get(id) ?? store.catalog.interfaces?.find((i) => i.id === id);
  return title(d?.title) || id;
}

const KIND_ICONS = { schema: "schema", view: "view", widget: "widget", form: "form", process: "process", action: "action", rule: "rule", template: "template" };
/** Kinds that show a day or a period: drawn with the calendar icon. */
const DAY_KINDS = new Set(["core.day_header", "core.timeline", "core.checklist", "core.day_records", "core.ahead", "core.day_plan", "core.period_calendar"]);
const WIDGET_ICONS = { "core.number": "number", "core.progress": "progress", "core.countdown": "timer", "core.list": "list", "core.calendar": "calendar", "core.pivot": "table", "core.share": "progress", "core.task_plan": "check", "core.explorer": "chart-bar" };

/** The icon of a widget: by its kind, a chart by its lines or bars; the day's widgets a calendar. */
export function widgetIcon(def) {
  if (!def) return "widget";
  if (def.widget_kind === "core.chart") return def.chart === "line" ? "chart-line" : "chart-bar";
  return WIDGET_ICONS[def.widget_kind] ?? (DAY_KINDS.has(def.widget_kind) ? "calendar" : "widget");
}

/** The icon of a view: a table, cards, a form or a notebook. */
export const viewIcon = (view) => ({ "core.cards": "cards", "core.form": "form", "core.notebook": "book" })[view?.view_kind] ?? "table";

/** The icon of a palette item: its kind, or what exactly it is when the client knows it. */
export function itemIcon(store, item) {
  if (item.kind === "widget") return widgetIcon(store.catalog.widgets.find((w) => w.id === item.id));
  if (item.kind === "view") return viewIcon(store.views.get(item.id));
  return KIND_ICONS[item.kind] ?? "widget";
}

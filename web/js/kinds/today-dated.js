// Records of «Сегодня» (docs/023). Of the day: notes, mistakes and others with this day,
// by table, and "Add" into the chosen table with the day filled in — one or two clicks.
// Ahead: deadlines of the next two weeks with those overdue, and countdowns to dates.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { formatDate } from "../core/format.js";
import { menuButton } from "../ui/menu.js";
import { daysBetween, read, shown, tableName, value, watch } from "./today-data.js";
import { icon } from "../ui/icon.js";

export const load = read;

const open = (w, item) => el("button", { type: "button", class: "btn-link", onclick: () => w.open(item.record, item.collection) }, value(item.record, "title") || item.record.id.slice(0, 8));

/** "Add" in the head of the block: straight into the one table, or a menu of them. */
export function addTools(w, data) {
  const { store } = w.app;
  if (store.archived || data.day > data.today) return;
  const skip = new Set(w.block.skip ?? []);
  const tables = data.sources.filter((s) => s.role === "dated" && s.create && !skip.has(s.collection)).map((s) => s.collection);
  const add = (coll) => w.add(coll, { day: data.day });
  if (tables.length === 1) w.tools(el("button", { type: "button", class: "btn btn-ghost btn-small", onclick: () => add(tables[0]) }, icon("plus"), t("widget_add")));
  else if (tables.length > 1) w.tools(menuButton(t("widget_add"), () => tables.map((c) => ({ label: tableName(store, c), run: () => add(c) })), "btn btn-ghost btn-small", [icon("plus"), t("widget_add"), icon("chevron-down")]));
}

function ofDay(w, data) {
  const { store } = w.app;
  addTools(w, data);
  const items = shown(w, data.dated);
  if (!items.length) return el("p", { class: "text-muted widget-empty" }, t("today_no_records"));
  const groups = new Map();
  for (const i of items) groups.set(i.collection, [...(groups.get(i.collection) ?? []), i]);
  return el(
    "div",
    { class: "today-groups" },
    [...groups].map(([coll, list]) => el("section", { class: "today-group" }, el("h3", { class: "today-group-title" }, tableName(store, coll)), el("ul", { class: "today-list" }, list.map((i) => el("li", {}, open(w, i)))))),
  );
}

function left(days) {
  if (days < 0) return t("today_overdue", { n: -days });
  if (days === 0) return t("widget_today");
  if (days === 1) return t("widget_tomorrow");
  return t("widget_in_days", { n: days });
}

function dates(w, data, list, field, heading) {
  const { lang } = w.app.ctx;
  if (!list.length) return null;
  return el(
    "section",
    { class: "today-group" },
    el("h3", { class: "today-group-title" }, heading),
    el(
      "ul",
      { class: "widget-dates" },
      list.map((i) => {
        const day = value(i.record, field);
        const days = day ? daysBetween(data.day, day) : null;
        return el("li", { class: days !== null && days < 0 ? "is-overdue" : null }, open(w, i), el("span", { class: "widget-days" }, days === null ? "—" : left(days)), day ? el("span", { class: "text-muted" }, formatDate(day, lang)) : null);
      }),
    ),
  );
}

function ahead(w, data) {
  const deadlines = dates(w, data, shown(w, data.deadlines), "due", t("today_deadlines"));
  const countdowns = dates(w, data, shown(w, data.countdowns), "date", t("today_countdowns"));
  if (!deadlines && !countdowns) return el("p", { class: "text-muted widget-empty" }, t("widget_no_dates"));
  return el("div", { class: "today-groups" }, deadlines, countdowns);
}

export function draw(w, data) {
  watch(w);
  return w.def.widget_kind === "today.ahead" ? ahead(w, data) : ofDay(w, data);
}

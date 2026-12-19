// core.repeat: on which days something happens (core/repeat.js). Shown in words; edited
// as a kind of repeat and, for it, the days of the week, every how many weeks, the day
// of the month or the one date.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { formatDate } from "../core/format.js";
import { parse, text } from "../core/repeat.js";
import { dateInput } from "../ui/datepicker.js";
import { Select } from "../ui/select.js";

const KINDS = ["once", "day", "weekdays", "week", "month"];

/** Short weekday names, Monday first. 2026-12-21 is a Monday. */
export function weekdayNames(lang) {
  const f = new Intl.DateTimeFormat(lang, { weekday: "short", timeZone: "UTC" });
  return [1, 2, 3, 4, 5, 6, 7].map((d) => f.format(Date.UTC(2026, 11, 20 + d)));
}

export function describe(value, lang) {
  const r = parse(value);
  if (!r) return value;
  if (r.kind === "once") return t("rep_once", { date: formatDate(r.date, lang) });
  if (r.kind === "month") return t("rep_month", { d: r.day });
  if (r.kind === "week") {
    const names = weekdayNames(lang);
    const days = r.days.map((d) => names[d - 1]).join(", ");
    return r.every > 1 ? t("rep_week_n", { n: r.every, days }) : t("rep_week", { days });
  }
  return t(`rep_${r.kind}`);
}

function editor(field, value, ctx) {
  const r = parse(value) ?? { kind: "week", days: [], every: 1, from: null };
  const changed = () => ctx.onChange?.();
  const kind = new Select({
    options: KINDS.map((k) => ({ id: k, label: t(`rep_kind_${k}`) })),
    value: value ? r.kind : null,
    label: ctx.label,
    allowClear: !field.required,
    onChange: () => (show(), changed()),
  });
  const once = dateInput({ value: r.kind === "once" ? r.date : null, label: t("rep_date"), onChange: changed });
  const names = weekdayNames(ctx.lang);
  const dayBoxes = names.map((n, i) => {
    const box = el("input", { type: "checkbox", class: "checkbox", value: String(i + 1), checked: r.kind === "week" && r.days.includes(i + 1) });
    box.addEventListener("change", changed);
    return { box, node: el("label", { class: "multi-option" }, box, el("span", {}, n)) };
  });
  const every = new Select({
    options: [1, 2, 3, 4, 5, 6, 7, 8].map((n) => ({ id: String(n), label: n === 1 ? t("rep_every_1") : t("rep_every_n", { n }) })),
    value: String(r.kind === "week" ? r.every : 1),
    label: t("rep_every"),
    allowClear: false,
    onChange: () => (show(), changed()),
  });
  const from = dateInput({ value: r.kind === "week" ? r.from : null, label: t("rep_from"), onChange: changed });
  const fromRow = el("label", { class: "repeat-row" }, el("span", {}, t("rep_from")), from.node);
  const weekRow = el("div", { class: "repeat-week" }, el("span", { class: "multi-field", role: "group", "aria-label": t("rep_kind_week") }, dayBoxes.map((b) => b.node)), every.node, fromRow);
  const monthDay = el("input", { class: "input input-number", type: "number", min: "1", max: "31", value: r.kind === "month" ? String(r.day) : "1", "aria-label": t("rep_day_of_month") });
  monthDay.addEventListener("input", changed);
  const parts = { once: once.node, week: weekRow, month: el("label", { class: "repeat-row" }, el("span", {}, t("rep_day_of_month")), monthDay) };
  const show = () => {
    for (const [k, node] of Object.entries(parts)) node.hidden = kind.value !== k;
    fromRow.hidden = every.value === "1";
  };
  show();

  const get = () => {
    const k = kind.value;
    if (!k) return { value: null };
    if (k === "once") {
      const d = once.get();
      if (d.error) return d;
      return d.value ? { value: `once:${d.value}` } : { error: "v_required" };
    }
    if (k === "month") {
      const d = Number(monthDay.value);
      return Number.isInteger(d) && d >= 1 && d <= 31 ? { value: `month:${d}` } : { error: "v_repeat_month" };
    }
    if (k === "week") {
      const days = dayBoxes.filter((b) => b.box.checked).map((b) => Number(b.box.value));
      if (!days.length) return { error: "v_repeat_days" };
      const n = Number(every.value);
      if (n === 1) return { value: text({ kind: k, days, every: 1, from: null }) };
      const f = from.get();
      if (f.error) return f;
      return f.value ? { value: text({ kind: k, days, every: n, from: f.value }) } : { error: "v_required" };
    }
    return { value: k };
  };
  const node = el("span", { class: "repeat-field" }, kind.node, parts.once, weekRow, parts.month);
  const set = (v) => {
    const x = parse(v) ?? { kind: null };
    kind.set(v ? x.kind : null);
    once.set(x.kind === "once" ? x.date : null);
    for (const b of dayBoxes) b.box.checked = x.kind === "week" && x.days.includes(Number(b.box.value));
    every.set(String(x.kind === "week" ? x.every : 1));
    from.set(x.kind === "week" ? x.from : null);
    monthDay.value = x.kind === "month" ? String(x.day) : "1";
    show();
  };
  return { node, get, set, focus: () => kind.node.focus() };
}

export default { format: (v, field, ctx) => describe(v, ctx.lang), editor };

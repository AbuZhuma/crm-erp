// core.date ("2026-12-31"), core.datetime (UTC instant, shown and typed in the user's
// time zone) and core.time (a time of day, "09:30", with no date and no zone).

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { formatDate, formatDateTime, parseTime, toIsoDateTime, zonedParts, isoDate } from "../core/format.js";
import { dateInput } from "../ui/datepicker.js";

function inBounds(r, field, show) {
  if (r.error || r.value === null) return r;
  if (field.min && r.value < field.min) return { error: "v_min", params: { n: show(field.min) } };
  if (field.max && r.value > field.max) return { error: "v_max", params: { n: show(field.max) } };
  return r;
}

const date = {
  format: (v, f, ctx) => formatDate(v, ctx.lang),
  editor(field, value, ctx) {
    const d = dateInput({ value, label: ctx.label, onChange: ctx.onChange });
    return { node: d.node, get: () => inBounds(d.get(), field, (s) => formatDate(s, ctx.lang)), set: d.set, focus: d.focus };
  },
};

const pad = (n) => String(n).padStart(2, "0");

const datetime = {
  format: (v, f, ctx) => formatDateTime(v, ctx.lang, ctx.tz),
  editor(field, value, ctx) {
    const split = (iso) => {
      if (!iso) return [null, ""];
      const p = zonedParts(Date.parse(iso), ctx.tz);
      return [isoDate(p.y, p.m, p.d), `${pad(p.h)}:${pad(p.mi)}`];
    };
    const [day, clock] = split(value);
    const d = dateInput({ value: day, label: ctx.label, onChange: ctx.onChange });
    const time = el("input", { class: "input time-input", value: clock, placeholder: "09:00", "aria-label": t("time"), autocomplete: "off", inputmode: "numeric" });
    time.addEventListener("input", () => ctx.onChange?.());
    return {
      node: el("span", { class: "datetime-field" }, d.node, time),
      get() {
        const r = d.get();
        if (r.error) return r;
        if (r.value === null) return time.value.trim() ? { error: "v_date" } : { value: null };
        const tm = time.value.trim() ? parseTime(time.value) : { h: 0, mi: 0 };
        if (tm.error) return tm;
        return inBounds({ value: toIsoDateTime(r.value, tm, ctx.tz) }, field, (s) => formatDateTime(s, ctx.lang, ctx.tz));
      },
      set(v) {
        const [a, b] = split(v);
        d.set(a);
        time.value = b;
      },
      focus: d.focus,
    };
  },
};

const clock = {
  format: (v) => v,
  editor(field, value, ctx) {
    const input = el("input", { class: "input time-input", value: value ?? "", placeholder: "09:00", "aria-label": ctx.label, autocomplete: "off", inputmode: "numeric" });
    input.addEventListener("input", () => ctx.onChange?.());
    return {
      node: input,
      get() {
        if (!input.value.trim()) return { value: null };
        const tm = parseTime(input.value);
        return tm.error ? tm : { value: `${pad(tm.h)}:${pad(tm.mi)}` };
      },
      set: (v) => (input.value = v ?? ""),
      focus: () => input.focus(),
    };
  },
};

export default { date, datetime, clock };

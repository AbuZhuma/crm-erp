// core.integer, core.decimal (exact string) and core.duration (seconds).

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { compareDecimal, formatDecimal, formatDuration, formatInteger, parseDecimal, parseDuration, parseInteger } from "../core/format.js";

function input(value, ctx, attrs = {}) {
  const node = el("input", { class: "input input-number", value, inputmode: "decimal", "aria-label": ctx.label, autocomplete: "off", ...attrs });
  node.addEventListener("input", () => ctx.onChange?.());
  return node;
}

function bounds(r, field, cmp, show) {
  if (r.error || r.value === null) return r;
  if (field.min !== undefined && cmp(r.value, field.min) < 0) return { error: "v_min", params: { n: show(field.min) } };
  if (field.max !== undefined && cmp(r.value, field.max) > 0) return { error: "v_max", params: { n: show(field.max) } };
  return r;
}

const integer = {
  align: "end",
  format: (v, f, ctx) => formatInteger(v, ctx.lang),
  editor(field, value, ctx) {
    const node = input(value === null ? "" : String(value), ctx, { inputmode: "numeric" });
    return {
      node,
      get: () => bounds(parseInteger(node.value, ctx.lang), field, (a, b) => a - b, (n) => formatInteger(n, ctx.lang)),
      set: (v) => (node.value = v ?? ""),
      focus: () => node.focus(),
    };
  },
};

const decimal = {
  align: "end",
  format: (v, f, ctx) => formatDecimal(v, ctx.lang),
  editor(field, value, ctx) {
    const scale = field.scale ?? 2;
    const node = input(value === null ? "" : formatDecimal(value, ctx.lang), ctx);
    const show = (s) => formatDecimal(s, ctx.lang);
    return {
      node,
      get: () => bounds(parseDecimal(node.value, scale, ctx.lang), field, compareDecimal, show),
      set: (v) => (node.value = v ? show(v) : ""),
      focus: () => node.focus(),
    };
  },
};

export const durationUnits = () => ({ d: t("dur_d"), h: t("dur_h"), m: t("dur_m"), s: t("dur_s") });

const duration = {
  align: "end",
  format: (v) => formatDuration(v, durationUnits()),
  editor(field, value, ctx) {
    const node = input(value === null ? "" : formatDuration(value, durationUnits()), ctx, { placeholder: t("duration_hint"), inputmode: "text" });
    return {
      node,
      get: () => bounds(parseDuration(node.value), field, (a, b) => a - b, (n) => formatDuration(n, durationUnits())),
      set: (v) => (node.value = v === null ? "" : formatDuration(v, durationUnits())),
      focus: () => node.focus(),
    };
  },
};

export default { integer, decimal, duration };

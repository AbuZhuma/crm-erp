// Widgets in the builder (docs/023): put one of the catalog on a page, binding its tables
// (from any section), and set a widget block up — its width, its own goals, period and
// range of dates, and for a field chart which field it counts and how. Loaded the first
// time a widget is added or chosen.

import { el } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { openDialog } from "../../ui/dialog.js";
import { Select } from "../../ui/select.js";
import { dateInput } from "../../ui/datepicker.js";
import { actionList, prop, propsTitle, wikiLink } from "./props.js";
import { setBlock } from "./ops.js";
import { targetLabel, targetsDialog } from "./actions.js";
import { widgetIcon } from "./names.js";
import { put, removeBlock, tableView } from "./place.js";
import { defaultTargets, targetChoices } from "../../core/rules.js";
import { QueryForm } from "../analytics-form.js";
import { metricOf, widgetOf } from "../../core/blocks.js";
import { cardsSetting } from "./cards-setting.js";

const FIELD_SERIES = "core.field_series";
const PERIODS = ["day", "week", "month", "quarter", "year"];
const STYLES = ["line", "bar", "stacked"];
const TRANSFORMS = ["cumulative", "avg7"];

const defOf = (store, id) => store.catalog.widgets.find((w) => w.id === id) ?? null;
const fieldSeriesTarget = (def) => def.series?.find((s) => s.metric === FIELD_SERIES)?.target ?? null;

/** Does the widget show a series in time, so a period and a range apply to it? */
function inTime(store, def) {
  return (def.series ?? []).some((s) => s.metric === FIELD_SERIES || Boolean(metricOf(store, def, s.metric)?.by?.period));
}

/** Does a range of days apply to what the widget counts? */
function ranged(store, def) {
  return (def.series ?? []).some((s) => {
    if (s.metric === FIELD_SERIES) return true;
    const m = metricOf(store, def, s.metric);
    return Boolean(m?.by?.period || m?.by?.part || m?.date || m?.within);
  });
}

/** What a field widget counts: `{ fs, period }`, or null when cancelled. */
function fieldDialog(store, collId, current = null, period = null) {
  const form = new QueryForm(store, collId, { query: current, period });
  const error = el("p", { class: "field-error", role: "alert" });
  return openDialog({
    title: t("widget_field_title"),
    body: el("div", { class: "form" }, form.node, error),
    actions: [
      { label: t("cancel") },
      {
        label: t("apply"),
        primary: true,
        run: () => {
          const v = form.value();
          if (v.error) return (error.textContent = v.error), false;
          return { fs: v.query, period: v.period };
        },
      },
    ],
  }).then((a) => (a && typeof a === "object" ? a : null));
}

/** The tables of a widget without asking, when each target has only one that fits. */
function onlyTargets(b, def) {
  const all = [...b.store.collections.values()];
  const choices = Object.fromEntries(def.targets.map((tg) => [tg.key, targetChoices(all, b.id, tg.requires, (s, r) => b.store.fits(s, r))]));
  return Object.values(choices).every((list) => list.length === 1) ? defaultTargets(def, choices) : null;
}

/** Put a widget at place `at` of `page` (the section's first page when none), its tables chosen first. */
export async function addWidget(b, id, page = null, at = null) {
  const { store } = b;
  const def = defOf(store, id);
  if (!def) return;
  // A widget that finds its tables itself has none to choose; one choice is no choice.
  const only = def.targets.length ? onlyTargets(b, def) : {};
  const answer = only ? { targets: only } : await targetsDialog(b, def, { hint: t("widget_targets_hint"), confirm: t("cat_to_page") });
  if (!answer || typeof answer !== "object") return;
  const block = { widget: id, targets: answer.targets, width: WIDE.has(def.widget_kind) ? 4 : 2 };
  const key = fieldSeriesTarget(def);
  if (key) {
    const got = await fieldDialog(store, answer.targets[key]);
    if (!got) return;
    block.field = got.fs;
    if (got.period) block.period = got.period;
  }
  // A table made in the choice stands on the page before the widget: a table is always on a page.
  let target = page ?? store.pagesIn(b.id)[0] ?? null;
  let place = at;
  for (const c of answer.made ?? []) {
    const view = tableView(store, c);
    if (!view) continue;
    target = await put(b, target, place, { view: view.id, collection: c.id });
    if (!target) return;
    place = place === null || place === undefined ? null : place + 1;
  }
  await put(b, target, place, block);
}

/** A block with `patch` applied; a key set to undefined is dropped (back to the widget's own). */
function patched(block, patch) {
  const next = { ...block, ...patch };
  for (const k of Object.keys(next)) if (next[k] === undefined || next[k] === null) delete next[k];
  return next;
}

export function widgetProps(b, page, n) {
  const { store } = b;
  const block = page.blocks[n];
  const def = widgetOf(store, block);
  const save = (patch) => {
    const now = store.pages.get(page.id);
    return now ? setBlock(store, now, n, patch && patched(now.blocks[n], patch)) : Promise.resolve(null);
  };
  const field = (label, control) => el("div", { class: "field" }, el("span", { class: "field-label" }, label), control);
  const width = new Select({ options: [1, 2, 3, 4].map((w) => ({ id: String(w), label: t("widget_width_n", { n: w }) })), value: String(block.width ?? 2), label: t("widget_width"), allowClear: false, onChange: (v) => save({ width: Number(v) }) });
  return el(
    "div",
    { class: "props" },
    propsTitle(widgetIcon(def), title(store.catalog.widget_kinds.find((k) => k.id === def?.widget_kind)?.title) || t("kind_widget"), def ? title(def.title) : block.widget),
    def?.id ? prop(t("kind_widget"), def.id) : null,
    def ? prop(t("widget_kind"), wikiLink(def.widget_kind, title(store.catalog.widget_kinds.find((k) => k.id === def.widget_kind)?.title) || def.widget_kind)) : null,
    def ? targetsSetting(b, def, block, save) : el("p", { class: "message message-warning" }, t("widget_unknown")),
    def && ownKind(store, def) ? skipSetting(store, def, block, save) : null,
    field(t("widget_width"), width.node),
    def ? titleSetting(def, block, save) : null,
    def?.lines?.length ? linesSetting(def, block, save) : null,
    def && ranged(store, def) ? timeSetting(block, save, inTime(store, def)) : null,
    def?.widget_kind === "core.chart" ? chartSetting(def, block, save, inTime(store, def)) : null,
    def && fieldSeriesTarget(def) ? fieldSetting(store, def, block, save) : null,
    def?.widget_kind === "core.flashcards" ? cardsSetting(store, block, save) : null,
    actionList([{ label: t("block_remove"), danger: true, run: () => removeBlock(b, page, n) }]),
  );
}

/** Each target's table; a field chart's table asks again what to count in it. */
function targetsSetting(b, def, block, save) {
  const { store } = b;
  const fsKey = fieldSeriesTarget(def);
  return def.targets.map((tg) => {
    const fitting = [...store.collections.values()].filter((c) => store.fits(c.schema, tg.requires));
    const options = fitting.map((c) => ({ id: c.id, label: c.name, hint: store.sections.get(c.section_id)?.name ?? t("section_hidden") }));
    const select = new Select({
      options,
      value: block.targets[tg.key] ?? null,
      label: targetLabel(store, tg, def.targets),
      allowClear: false,
      onChange: async (id) => {
        const targets = { ...block.targets, [tg.key]: id };
        if (tg.key !== fsKey) return save({ targets });
        const got = await fieldDialog(store, id, block.field, block.period);
        if (got) save({ targets, field: got.fs, period: got.period ?? undefined });
        else b.draw();
      },
    });
    return el("div", { class: "field" }, el("span", { class: "field-label" }, targetLabel(store, tg, def.targets)), select.node);
  });
}

const reads = (store, def) => store.catalog.widget_kinds.find((k) => k.id === def.widget_kind)?.reads ?? null;
/** A widget that finds its tables and may leave some out; the report builder finds none. */
const ownKind = (store, def) => (reads(store, def)?.length ?? 0) > 0;
/** Kinds that need the whole width of a page. */
const WIDE = new Set(["core.explorer"]);

/** A widget that finds its tables: which of them it shows. */
function skipSetting(store, def, block, save) {
  const ifaces = reads(store, def);
  const tables = [...store.collections.values()].filter((c) => ifaces.some((i) => store.fits(c.schema, i)));
  const skip = new Set(block.skip ?? []);
  const toggle = (id, on) => {
    if (on) skip.delete(id);
    else skip.add(id);
    save({ skip: skip.size ? [...skip] : undefined });
  };
  const rows = tables.map((c) =>
    el("label", { class: "check-row" }, el("input", { type: "checkbox", class: "checkbox", checked: !skip.has(c.id), onchange: (e) => toggle(c.id, e.currentTarget.checked) }), `${c.name} · ${store.sections.get(c.section_id)?.name ?? t("section_hidden")}`),
  );
  return [el("h4", { class: "props-sub" }, t("widget_tables")), rows.length ? rows : el("p", { class: "text-muted props-note" }, t("widget_no_tables"))];
}

/** The block's own title; empty is the widget's. */
function titleSetting(def, block, save) {
  const input = el("input", { class: "input", maxlength: "120", value: block.title ?? "", placeholder: title(def.title), "aria-label": t("widget_title") });
  input.addEventListener("change", () => save({ title: input.value.trim() || undefined }));
  return el("label", { class: "field" }, el("span", { class: "field-label" }, t("widget_title")), input);
}

/** Own values of the goal lines; empty is the widget's own value. */
function linesSetting(def, block, save) {
  const own = block.lines ?? [];
  const inputs = def.lines.map((l, i) => el("input", { class: "input", inputmode: "decimal", value: own[i] ?? "", placeholder: l.value, "aria-label": title(l.title) }));
  const commit = () => {
    const values = inputs.map((x, i) => x.value.trim().replace(",", ".") || def.lines[i].value);
    // Trailing values equal to the widget's own are not kept.
    while (values.length && values.at(-1) === def.lines[values.length - 1].value) values.pop();
    save({ lines: values.length ? values : undefined });
  };
  for (const x of inputs) x.addEventListener("change", commit);
  return [el("h4", { class: "props-sub" }, t("widget_goals")), def.lines.map((l, i) => el("label", { class: "field" }, el("span", { class: "field-label" }, title(l.title)), inputs[i]))];
}

/** The chart's style, and a running total or average of seven for a series in time. */
function chartSetting(def, block, save, timed) {
  const style = new Select({ options: STYLES.map((v) => ({ id: v, label: t(`widget_style_${v}`) })), value: block.chart ?? null, label: t("widget_style"), empty: `${t("widget_as_widget")}: ${t(`widget_style_${def.chart ?? "line"}`)}`, onChange: (v) => save({ chart: v ?? undefined }) });
  const transform = timed ? new Select({ options: TRANSFORMS.map((v) => ({ id: v, label: t(`widget_transform_${v}`) })), value: block.transform ?? null, label: t("widget_transform"), empty: def.transform ? `${t("widget_as_widget")}: ${t(`widget_transform_${def.transform}`)}` : t("widget_transform_none"), onChange: (v) => save({ transform: v ?? undefined }) }) : null;
  const row = (label, s) => el("div", { class: "field" }, el("span", { class: "field-label" }, label), s.node);
  return [el("h4", { class: "props-sub" }, t("widget_style")), row(t("widget_style"), style), transform ? row(t("widget_transform"), transform) : null];
}

/** The period and the range of dates; not set is as the metric counts by default. */
function timeSetting(block, save, timed = true) {
  const period = new Select({ options: PERIODS.map((p) => ({ id: p, label: t(`widget_period_${p}`) })), value: block.period ?? null, label: t("widget_period"), empty: t("widget_as_metric"), onChange: (v) => save({ period: v ?? undefined }) });
  const day = (key) => {
    const d = dateInput({ value: block[key] ?? null, label: t(`widget_${key}`) });
    d.input.addEventListener("change", () => {
      const v = d.get();
      if (!v.error) save({ [key]: v.value ?? undefined });
    });
    return el("label", { class: "field" }, el("span", { class: "field-label" }, t(`widget_${key}`)), d.node);
  };
  return [el("h4", { class: "props-sub" }, t("widget_time")), timed ? el("div", { class: "field" }, el("span", { class: "field-label" }, t("widget_period")), period.node) : null, el("div", { class: "props-inline" }, day("from"), day("to")), el("p", { class: "text-muted props-note" }, t("widget_range_hint"))];
}

function fieldSetting(store, def, block, save) {
  const collId = block.targets[fieldSeriesTarget(def)];
  const fs = block.field;
  const name = (id) => (id === "created_at" ? t("col_created") : id === "updated_at" ? t("col_updated") : title(store.fieldsOf(collId).find((f) => f.id === id)?.title) || id);
  const by = fs?.by ? ` · ${t("analytics_by", { what: name(fs.by) })}` : fs?.part ? ` · ${t(`query_by_${fs.part}`)}` : "";
  const split = fs?.split ? ` · ${t("analytics_by", { what: name(fs.split) })}` : "";
  const text = fs ? `${t(`widget_op_${fs.op}`)}${fs.field ? ` · ${name(fs.field)}` : ""} · ${name(fs.date)}${by}${split}` : t("widget_field_needed");
  const change = async () => {
    const next = await fieldDialog(store, collId, fs, block.period);
    if (next) save({ field: next.fs, period: next.period ?? undefined });
  };
  return [el("h4", { class: "props-sub" }, t("widget_field_title")), el("p", { class: "props-value" }, text), el("button", { type: "button", class: "btn btn-small", onclick: change }, t("widget_field_change"))];
}

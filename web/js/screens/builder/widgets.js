// Widgets in the builder (docs/023): put one of the catalog on a page, binding its tables
// (from any section), and set a widget block up — its width, its own goals, period and
// range of dates, and for a field chart which field it counts and how. Loaded the first
// time a widget is added or chosen.

import { el } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { confirmDialog, openDialog } from "../../ui/dialog.js";
import { Select } from "../../ui/select.js";
import { dateInput } from "../../ui/datepicker.js";
import { actionList, prop, wikiLink } from "./props.js";
import { createPage, moveBlock, setBlock } from "./ops.js";
import { targetsDialog } from "./actions.js";
import { detailTitle } from "./catalog.js";

const FIELD_SERIES = "core.field_series";
const NUMERIC = new Set(["core.integer", "core.duration", "core.decimal", "core.money"]);
const DATES = new Set(["core.date", "core.datetime"]);
const OPS = ["sum", "avg", "last", "min", "max", "count"];
const PERIODS = ["day", "week", "month"];

const defOf = (store, id) => store.catalog.widgets.find((w) => w.id === id) ?? null;
const fieldSeriesTarget = (def) => def.series?.find((s) => s.metric === FIELD_SERIES)?.target ?? null;

/** Does the widget show a series in time, so a period and a range apply to it? */
function inTime(store, def) {
  return (def.series ?? []).some((s) => s.metric === FIELD_SERIES || Boolean(store.catalog.metrics.find((m) => m.id === s.metric)?.by?.period));
}

/** Fields a metric may count and date by: those of the table's schema, as metrics read them. */
function seriesFields(store, collId) {
  const fields = store.fieldsOf(collId).filter((f) => f.source === "fields");
  const numbers = fields.filter((f) => NUMERIC.has(f.type)).map((f) => ({ id: f.id, label: title(f.title) }));
  const dates = [...fields.filter((f) => DATES.has(f.type)).map((f) => ({ id: f.id, label: title(f.title) })), { id: "created_at", label: t("col_created") }, { id: "updated_at", label: t("col_updated") }];
  return { numbers, dates };
}

/** What a field chart counts: `{ field?, date, op }`, or null when cancelled. */
function fieldDialog(store, collId, current = null) {
  const { numbers, dates } = seriesFields(store, collId);
  const op = new Select({ options: OPS.map((o) => ({ id: o, label: t(`widget_op_${o}`) })), value: current?.op ?? (numbers.length ? "sum" : "count"), label: t("widget_op"), allowClear: false });
  const field = new Select({ options: numbers, value: current?.field ?? numbers[0]?.id ?? null, label: t("widget_field"), empty: t("widget_no_numbers") });
  const date = new Select({ options: dates, value: current?.date ?? dates[0].id, label: t("widget_date"), allowClear: false });
  const error = el("p", { class: "field-error", role: "alert" });
  const row = (label, s) => el("label", { class: "field" }, el("span", { class: "field-label" }, label), s.node);
  return openDialog({
    title: t("widget_field_title"),
    body: el("div", { class: "form" }, row(t("widget_op"), op), row(t("widget_field"), field), row(t("widget_date"), date), error),
    actions: [
      { label: t("cancel") },
      {
        label: t("apply"),
        primary: true,
        run: () => {
          if (op.value !== "count" && !field.value) return (error.textContent = t("widget_field_needed")), false;
          return { fs: { ...(op.value === "count" ? {} : { field: field.value }), date: date.value, op: op.value } };
        },
      },
    ],
  }).then((a) => (a && typeof a === "object" ? a.fs : null));
}

/** Put a widget on the chosen page (a new one when the section has none), its tables chosen first. */
export async function addWidget(b, id) {
  const { store } = b;
  const def = defOf(store, id);
  if (!def) return;
  // A widget that finds its tables itself has none to choose.
  const answer = def.targets.length ? await targetsDialog(b, def, { hint: t("widget_targets_hint"), confirm: t("cat_to_page") }) : { targets: {} };
  if (!answer || typeof answer !== "object") return;
  const block = { widget: id, targets: answer.targets, width: 2 };
  const key = fieldSeriesTarget(def);
  if (key) {
    const fs = await fieldDialog(store, answer.targets[key]);
    if (!fs) return;
    block.field = fs;
  }
  let page = b.page() ?? store.pagesIn(b.id)[0];
  if (page) page = await setBlock(store, page, page.blocks.length, block);
  else page = await createPage(store, b.id, t("page_main"), [block]);
  if (page) b.select({ kind: "block", id: page.id, n: page.blocks.length - 1 });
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
  const def = defOf(store, block.widget);
  const save = (patch) => {
    const now = store.pages.get(page.id);
    return now ? setBlock(store, now, n, patch && patched(now.blocks[n], patch)) : Promise.resolve(null);
  };
  const field = (label, control) => el("div", { class: "field" }, el("span", { class: "field-label" }, label), control);
  const siblings = page.blocks.length;
  const remove = async () => {
    if (await confirmDialog(t("block_remove"), t("block_remove_text"), { confirm: t("block_remove"), danger: true })) save(null).then(() => b.select({ kind: "page", id: page.id }));
  };
  const width = new Select({ options: [1, 2, 3, 4].map((w) => ({ id: String(w), label: t("widget_width_n", { n: w }) })), value: String(block.width ?? 2), label: t("widget_width"), allowClear: false, onChange: (v) => save({ width: Number(v) }) });
  return el(
    "div",
    { class: "props" },
    el("h3", { class: "props-title" }, def ? title(def.title) : block.widget),
    def ? prop(t("kind_widget"), wikiLink(def.id, def.id)) : null,
    def ? prop(t("widget_kind"), wikiLink(def.widget_kind, title(store.catalog.widget_kinds.find((k) => k.id === def.widget_kind)?.title) || def.widget_kind)) : null,
    def ? targetsSetting(b, def, block, save) : el("p", { class: "message message-warning" }, t("widget_unknown")),
    def && ownKind(store, def) ? skipSetting(store, def, block, save) : null,
    field(t("widget_width"), width.node),
    def?.lines?.length ? linesSetting(def, block, save) : null,
    def && inTime(store, def) ? timeSetting(block, save) : null,
    def && fieldSeriesTarget(def) ? fieldSetting(store, def, block, save) : null,
    actionList([
      { label: t("move_up"), disabled: n === 0, run: () => moveBlock(store, store.pages.get(page.id), n, -1).then((p) => p && b.select({ kind: "block", id: page.id, n: n - 1 })) },
      { label: t("move_down"), disabled: n >= siblings - 1, run: () => moveBlock(store, store.pages.get(page.id), n, 1).then((p) => p && b.select({ kind: "block", id: page.id, n: n + 1 })) },
      { label: t("block_remove"), danger: true, run: remove },
    ]),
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
      label: tg.key,
      allowClear: false,
      onChange: async (id) => {
        const targets = { ...block.targets, [tg.key]: id };
        if (tg.key !== fsKey) return save({ targets });
        const fs = await fieldDialog(store, id, block.field);
        if (fs) save({ targets, field: fs });
        else b.draw();
      },
    });
    return el("div", { class: "field" }, el("span", { class: "field-label" }, `${tg.key} · ${detailTitle(store, tg.requires)}`), select.node);
  });
}

const reads = (store, def) => store.catalog.widget_kinds.find((k) => k.id === def.widget_kind)?.reads ?? null;
const ownKind = (store, def) => reads(store, def) !== null;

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

/** The period and the range of dates; not set is as the metric counts by default. */
function timeSetting(block, save) {
  const period = new Select({ options: PERIODS.map((p) => ({ id: p, label: t(`widget_period_${p}`) })), value: block.period ?? null, label: t("widget_period"), empty: t("widget_as_metric"), onChange: (v) => save({ period: v ?? undefined }) });
  const day = (key) => {
    const d = dateInput({ value: block[key] ?? null, label: t(`widget_${key}`) });
    d.input.addEventListener("change", () => {
      const v = d.get();
      if (!v.error) save({ [key]: v.value ?? undefined });
    });
    return el("label", { class: "field" }, el("span", { class: "field-label" }, t(`widget_${key}`)), d.node);
  };
  return [el("h4", { class: "props-sub" }, t("widget_time")), el("div", { class: "field" }, el("span", { class: "field-label" }, t("widget_period")), period.node), el("div", { class: "props-inline" }, day("from"), day("to")), el("p", { class: "text-muted props-note" }, t("widget_range_hint"))];
}

function fieldSetting(store, def, block, save) {
  const collId = block.targets[fieldSeriesTarget(def)];
  const fs = block.field;
  const name = (id) => (id === "created_at" ? t("col_created") : id === "updated_at" ? t("col_updated") : title(store.fieldsOf(collId).find((f) => f.id === id)?.title) || id);
  const text = fs ? `${t(`widget_op_${fs.op}`)}${fs.field ? ` · ${name(fs.field)}` : ""} · ${name(fs.date)}` : t("widget_field_needed");
  const change = async () => {
    const next = await fieldDialog(store, collId, fs);
    if (next) save({ field: next });
  };
  return [el("h4", { class: "props-sub" }, t("widget_field_title")), el("p", { class: "props-value" }, text), el("button", { type: "button", class: "btn btn-small", onclick: change }, t("widget_field_change"))];
}

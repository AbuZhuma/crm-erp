// What to count in a table (docs/027): how (count, sum, average, …, a day's average, the
// best day) and of which number field, by which date, split by periods or parts of the
// date or by a choice or reference field, a second breakdown, and conditions. The
// analytics screen and the builder's field widgets ask the same way.

import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { Select } from "../ui/select.js";
import { icon } from "../ui/icon.js";

const NUMERIC = new Set(["core.integer", "core.duration", "core.decimal", "core.money"]);
const DATES = new Set(["core.date", "core.datetime"]);
const SPLITS = new Set(["core.choice", "core.ref"]);
export const OPS = ["count", "sum", "avg", "min", "max", "last", "per_day", "best"];
export const PERIODS = ["day", "week", "month", "quarter", "year"];
const MAX_FILTERS = 5;

/** Fields of a table as metrics read them: the schema's own. */
export function queryFields(store, collId) {
  const fields = store.fieldsOf(collId).filter((f) => f.source === "fields");
  const pick = (set) => fields.filter((f) => set.has(f.type)).map((f) => ({ id: f.id, label: title(f.title), type: f.type }));
  const dates = [...pick(DATES), { id: "created_at", label: t("col_created"), type: "core.datetime" }, { id: "updated_at", label: t("col_updated"), type: "core.datetime" }];
  return { all: fields, numbers: pick(NUMERIC), dates, splits: pick(SPLITS) };
}

const row = (label, control) => el("label", { class: "field" }, el("span", { class: "field-label" }, label), control);

/**
 * `query`: `{ op, field?, date, by?, part?, split?, where? }` and `period`; `onChange()` on
 * every change. `value()` is the query, or `{ error }`.
 */
export class QueryForm {
  constructor(store, collId, { query = null, period = null, onChange = () => {} } = {}) {
    this.store = store;
    this.collId = collId;
    this.onChange = onChange;
    this.q = query ? { ...query } : null;
    this.period = period;
    this.filters = (query?.where ?? []).map((f) => ({ ...f }));
    this.node = el("div", { class: "form analytics-query" });
    this.draw();
  }

  setTable(collId) {
    this.collId = collId;
    this.q = null;
    this.filters = [];
    this.draw();
  }

  draw() {
    const f = queryFields(this.store, this.collId);
    this.f = f;
    const q = this.q ?? { op: f.numbers.length ? "sum" : "count", field: f.numbers[0]?.id, date: f.dates[0].id };
    this.q = q;
    const changed = () => (this.read(), this.onChange());
    const redraw = () => (this.read(), this.draw(), this.onChange());
    this.op = new Select({ options: OPS.map((o) => ({ id: o, label: t(`widget_op_${o}`) })), value: q.op, label: t("widget_op"), allowClear: false, onChange: redraw });
    this.field = new Select({ options: f.numbers, value: q.field ?? f.numbers[0]?.id ?? null, label: t("widget_field"), empty: t("widget_no_numbers"), allowClear: false, onChange: changed });
    this.date = new Select({ options: f.dates, value: q.date, label: t("widget_date"), allowClear: false, onChange: redraw });
    const dateType = f.dates.find((d) => d.id === q.date)?.type;
    // What the points are: periods of the date, its weekdays or hours, or a field's values.
    const groups = [
      { id: "period", label: t("query_by_period") },
      { id: "part:weekday", label: t("query_by_weekday") },
      ...(dateType === "core.datetime" ? [{ id: "part:hour", label: t("query_by_hour") }] : []),
      ...(q.op === "per_day" || q.op === "best" ? [] : f.splits.map((s) => ({ id: `by:${s.id}`, label: s.label, hint: t("query_by_field") }))),
    ];
    const groupNow = q.by ? `by:${q.by}` : q.part ? `part:${q.part}` : "period";
    this.group = new Select({ options: groups, value: groups.some((g) => g.id === groupNow) ? groupNow : "period", label: t("query_by"), allowClear: false, onChange: redraw });
    this.periodSel = new Select({ options: PERIODS.map((p) => ({ id: p, label: t(`widget_period_${p}`) })), value: this.period ?? "day", label: t("widget_period"), allowClear: false, onChange: changed });
    const by = this.group.value.startsWith("by:") ? this.group.value.slice(3) : null;
    this.split = new Select({ options: f.splits.filter((s) => s.id !== by), value: q.split && q.split !== by ? q.split : null, label: t("query_split"), empty: t("query_split_none"), onChange: changed });
    fill(
      this.node,
      row(t("widget_op"), this.op.node),
      q.op === "count" ? null : row(t("widget_field"), this.field.node),
      row(t("widget_date"), this.date.node),
      row(t("query_by"), this.group.node),
      this.group.value === "period" ? row(t("widget_period"), this.periodSel.node) : null,
      row(t("query_split"), this.split.node),
      this.filtersNode(f),
    );
  }

  /** Conditions: a field, how and a value — an option of a choice, yes or no, or text. */
  filtersNode(f) {
    const box = el("div", { class: "analytics-filters" });
    const draw = () => {
      fill(
        box,
        el("span", { class: "field-label" }, t("query_where")),
        ...this.filters.map((c, i) => this.filterRow(f, c, () => (this.filters.splice(i, 1), draw(), this.onChange()), draw)),
        this.filters.length < MAX_FILTERS
          ? el("button", { type: "button", class: "btn btn-ghost btn-small", onclick: () => (this.filters.push({ field: f.all[0]?.id, op: f.all[0]?.ops?.[0] ?? "eq", value: "" }), draw()) }, icon("plus"), t("filter_add"))
          : null,
      );
    };
    draw();
    return box;
  }

  filterRow(f, c, remove, redraw) {
    const field = f.all.find((x) => x.id === c.field);
    const fieldSel = new Select({ options: f.all.map((x) => ({ id: x.id, label: title(x.title) })), value: c.field, label: t("widget_field"), allowClear: false, onChange: (v) => ((c.field = v), (c.op = f.all.find((x) => x.id === v)?.ops?.[0] ?? "eq"), (c.value = ""), redraw(), this.onChange()) });
    const opSel = new Select({ options: (field?.ops ?? []).map((o) => ({ id: o, label: t(`op_${o}`) })), value: c.op, label: t("filter_op"), allowClear: false, onChange: (v) => ((c.op = v), redraw(), this.onChange()) });
    const noValue = c.op === "empty" || c.op === "notempty";
    let value = null;
    if (!noValue && field?.type === "core.choice") value = new Select({ options: (field.options ?? []).map((o) => ({ id: o.id, label: title(o.title) })), value: c.value || null, label: t("filter_value"), onChange: (v) => ((c.value = v ?? ""), this.onChange()) }).node;
    else if (!noValue && field?.type === "core.bool") value = new Select({ options: [{ id: "true", label: t("yes") }, { id: "false", label: t("no") }], value: c.value || null, label: t("filter_value"), onChange: (v) => ((c.value = v ?? ""), this.onChange()) }).node;
    else if (!noValue) value = el("input", { class: "input", value: c.value ?? "", "aria-label": t("filter_value"), onchange: (e) => ((c.value = e.currentTarget.value.trim()), this.onChange()) });
    const gone = t("filter_remove", { name: field ? title(field.title) : c.field });
    const del = el("button", { type: "button", class: "btn btn-ghost btn-icon btn-small", title: gone, "aria-label": gone, onclick: remove }, icon("close"));
    return el("div", { class: "analytics-filter" }, fieldSel.node, opSel.node, el("span", { class: "analytics-filter-value" }, value, del));
  }

  read() {
    const g = this.group?.value ?? "period";
    const q = { op: this.op.value, date: this.date.value };
    if (q.op !== "count") q.field = this.field.value;
    if (g.startsWith("by:")) q.by = g.slice(3);
    if (g.startsWith("part:")) q.part = g.slice(5);
    if (this.split.value) q.split = this.split.value;
    this.q = q;
    this.period = g === "period" ? this.periodSel.value : null;
  }

  /** `{ query, period }`, or `{ error }` when a number field is needed and there is none. */
  value() {
    this.read();
    if (this.q.op !== "count" && !this.q.field) return { error: t("widget_field_needed") };
    const where = this.filters.filter((c) => c.field && c.op && (c.op === "empty" || c.op === "notempty" || c.value !== ""));
    return { query: { ...this.q, ...(where.length ? { where: where.map((c) => ({ field: c.field, op: c.op, ...(c.op === "empty" || c.op === "notempty" ? {} : { value: c.value }) })) } : {}) }, period: this.period };
  }
}

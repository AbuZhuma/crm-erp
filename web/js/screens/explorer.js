// The report builder (docs/027, 036): a table, what to count in it and how to split it, a
// range of days, and how to show it — lines, bars, stacked bars, a pivot, a number, shares
// or a calendar. A kind of page block draws it; the same kinds draw the result as on a
// page, so "Put on a page" makes a widget block that shows exactly this, without a change
// to any package file. What is chosen is kept on this device, for each block apart.

import * as api from "../core/api.js";
import { el, fill } from "../core/dom.js";
import { icon } from "../ui/icon.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { openDialog } from "../ui/dialog.js";
import { Select } from "../ui/select.js";
import { toast } from "../ui/toast.js";
import { QueryForm } from "./analytics-form.js";
import { RangeBar } from "./range-bar.js";
import { calendarRange } from "../kinds/calendar.js";
import { insertBlock } from "./builder/ops.js";
import { sectionItems } from "./shell.js";

const FIELD_SERIES = "core.field_series";
/** How a result is shown: the widget that shows it and the chart's style. */
const SHOWS = {
  line: { widget: "core.field_chart", chart: "line" },
  bar: { widget: "core.field_chart", chart: "bar" },
  stacked: { widget: "core.field_chart", chart: "stacked" },
  pivot: { widget: "core.field_pivot" },
  number: { widget: "core.field_number" },
  share: { widget: "core.field_share" },
  calendar: { widget: "core.field_calendar" },
};
const TRANSFORMS = ["cumulative", "avg7"];
const WAIT = 300;

export class Explorer {
  /** `key`: where the choice is kept on this device, one for each block. */
  constructor(app, key) {
    this.app = app;
    this.key = `crm-explorer:${key}`;
    this.seq = 0;
    this.cleanups = [];
    const tables = this.tables();
    if (!tables.length) {
      this.node = el("div", { class: "empty-state" }, el("h2", {}, t("analytics_empty")), el("p", { class: "text-muted" }, t("analytics_empty_text")));
      return;
    }
    let saved = {};
    try {
      saved = JSON.parse(localStorage.getItem(this.key) ?? "{}");
    } catch {
      saved = {};
    }
    this.coll = tables.some((c) => c.id === saved.coll) ? saved.coll : tables[0].id;
    this.show = SHOWS[saved.show] ? saved.show : "bar";
    this.transform = TRANSFORMS.includes(saved.transform) ? saved.transform : null;
    const soon = () => this.soon();
    this.table = new Select({ options: tables.map((c) => ({ id: c.id, label: c.name, hint: app.store.sections.get(c.section_id)?.name ?? "" })), value: this.coll, label: t("analytics_table"), allowClear: false, onChange: (id) => ((this.coll = id), this.form.setTable(id), soon()) });
    this.form = new QueryForm(app.store, this.coll, { query: saved.coll === this.coll ? saved.query : null, period: saved.period ?? null, onChange: soon });
    this.showSel = new Select({ options: Object.keys(SHOWS).map((k) => ({ id: k, label: t(`analytics_show_${k}`) })), value: this.show, label: t("analytics_show"), allowClear: false, onChange: (v) => ((this.show = v), soon()) });
    this.transformSel = new Select({ options: TRANSFORMS.map((v) => ({ id: v, label: t(`widget_transform_${v}`) })), value: this.transform, label: t("widget_transform"), empty: t("widget_transform_none"), onChange: (v) => ((this.transform = v), soon()) });
    this.range = new RangeBar(app, `explorer:${key}`, soon);
    this.tools = el("div", { class: "widget-tools" });
    this.head = el("h3", { class: "widget-title" });
    this.body = el("div", { class: "explorer-body" });
    const place = el("button", { type: "button", class: "btn btn-primary", onclick: () => this.place() }, t("analytics_place"));
    const field = (label, s) => el("label", { class: "field" }, el("span", { class: "field-label" }, label), s.node);
    const form = el(
      "aside",
      { class: "explorer-form", "aria-label": t("analytics_form") },
      el("h3", {}, t("analytics_what")),
      field(t("analytics_table"), this.table),
      this.form.node,
      field(t("analytics_show"), this.showSel),
      field(t("widget_transform"), this.transformSel),
      el("div", { class: "explorer-actions" }, place, el("button", { type: "button", class: "btn", onclick: () => this.save() }, icon("download"), t("export_result"))),
    );
    const out = el("section", { class: "explorer-out" }, el("header", { class: "widget-head" }, this.head, this.tools), this.body);
    // The range over both columns: on a small laptop its buttons fit in one line.
    this.node = el("div", { class: "explorer" }, this.range.node, form, out);
    this.run();
  }

  /** Counted again: records of the workspace changed. */
  refresh() {
    if (this.form) this.soon();
  }

  /** Tables the member reads, by section. */
  tables() {
    const { store } = this.app;
    const name = (c) => store.sections.get(c.section_id)?.name ?? "";
    return [...store.collections.values()].filter((c) => store.canCollection("records.read", c.id)).sort((a, b) => name(a).localeCompare(name(b)) || a.name.localeCompare(b.name));
  }

  soon() {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.run(), WAIT);
  }

  /** What is asked: the query, the range and how it is shown. */
  question() {
    const v = this.form.value();
    if (v.error) return v;
    const r = this.range.range;
    const body = { ...v.query };
    if (v.period) body.period = v.period;
    if (this.show === "calendar") {
      const c = calendarRange(r, r?.today ?? new Date().toISOString().slice(0, 10));
      Object.assign(body, { period: "day", from: c.from, to: c.to });
      delete body.by;
      delete body.part;
    } else if (r?.all) body.all = true;
    else if (r) Object.assign(body, { from: r.from, to: r.to });
    if (this.show === "number") body.compare = true;
    const timed = !body.by && !body.part;
    if (this.transform && timed && this.show !== "number") body.transform = this.transform;
    return { body, query: v.query, period: v.period };
  }

  /** A name of what is counted: "Sum · Duration by weeks". */
  name(q) {
    const fields = this.app.store.fieldsOf(this.coll);
    const n = (id) => (id === "created_at" ? t("col_created") : id === "updated_at" ? t("col_updated") : title(fields.find((f) => f.id === id)?.title) || id);
    const parts = [t(`widget_op_${q.op}`) + (q.field ? ` · ${n(q.field)}` : "")];
    if (q.by) parts.push(t("analytics_by", { what: n(q.by) }));
    if (q.split) parts.push(t("analytics_by", { what: n(q.split) }));
    const coll = this.app.store.collections.get(this.coll);
    return `${coll?.name ?? ""}: ${parts.join(" ")}`;
  }

  async run() {
    const seq = ++this.seq;
    const q = this.question();
    if (q.error) return this.say(q.error);
    localStorage.setItem(this.key, JSON.stringify({ coll: this.coll, query: q.query, period: q.period, show: this.show, transform: this.transform }));
    const spec = SHOWS[this.show];
    const def = this.app.store.catalog.widgets.find((w) => w.id === spec.widget);
    const kindId = def?.widget_kind;
    const module = this.app.store.catalog.widget_kinds.find((k) => k.id === kindId)?.module;
    if (!def || !module) return this.say(t("widget_unknown"));
    let result;
    let kind;
    try {
      [result, kind] = await Promise.all([api.post(this.app.store.path(`/collections/${this.coll}/query`), q.body), import(new URL(`../../${module}`, import.meta.url).href)]);
    } catch (e) {
      if (seq === this.seq) this.say(errorText(e));
      return;
    }
    if (seq !== this.seq) return;
    const name = this.name(q.query);
    const view = this.view({ ...def, title: { ru: name, en: name } }, { widget: def.id, targets: { table: this.coll }, field: q.query, chart: spec.chart, transform: q.body.transform });
    const data = { widget: def.id, series: [{ metric: FIELD_SERIES, target: "table", collection: this.coll, result }], lines: [] };
    if (kind.ready) await kind.ready(view, data);
    if (seq !== this.seq) return;
    this.clean();
    this.head.textContent = name;
    fill(this.tools);
    fill(this.body, kind.draw(view, data));
  }

  /** What a kind gets from its block, as on a page. */
  view(def, block) {
    const { app } = this;
    return {
      app,
      def,
      block,
      state: (this.state ??= {}),
      range: this.range.range,
      today: () => this.range.range?.today ?? null,
      tools: (...nodes) => this.tools.append(...nodes),
      onDestroy: (fn) => this.cleanups.push(fn),
      reload: () => this.run(),
      open: (row) => {
        const c = app.store.collections.get(this.coll);
        if (c) app.router.go(`/w/${app.store.ws.id}/s/${c.section_id}?record=${encodeURIComponent(row.id)}`);
      },
      add: () => {},
    };
  }

  say(text) {
    this.clean();
    fill(this.tools);
    fill(this.body, el("p", { class: "text-muted widget-error" }, text));
  }

  clean() {
    for (const fn of this.cleanups.splice(0)) fn();
  }

  /** What is shown, as CSV under the name the builder gives it. */
  async save() {
    const q = this.question();
    if (q.error) return;
    const { save } = await import("../core/download.js");
    const path = this.app.store.path(`/collections/${this.coll}/query/export`);
    save(path, { params: [["title", this.name(q.query).slice(0, 120).trim()]], body: q.body, fallback: "analytics.csv" });
  }

  /** The result as a widget block of a page the member sets up. */
  async place() {
    const q = this.question();
    if (q.error) return toast(q.error, { kind: "error" });
    const { store } = this.app;
    // In the order of the section tree, then of the pages.
    const pages = sectionItems(store)
      .filter((s) => store.canSection("section.configure", s.id))
      .flatMap((s) => store.pagesIn(s.id));
    if (!pages.length) return toast(t("analytics_no_pages"), { kind: "error" });
    const section = (p) => store.sections.get(p.section_id)?.name ?? "";
    const pageSel = new Select({ options: pages.map((p) => ({ id: p.id, label: p.name, hint: section(p) })), value: pages[0].id, label: t("analytics_page"), allowClear: false });
    const width = new Select({ options: [1, 2, 3, 4].map((w) => ({ id: String(w), label: t("widget_width_n", { n: w }) })), value: "2", label: t("widget_width"), allowClear: false });
    const row = (label, s) => el("label", { class: "field" }, el("span", { class: "field-label" }, label), s.node);
    const ok = await openDialog({
      title: t("analytics_place"),
      body: el("div", { class: "form" }, row(t("analytics_page"), pageSel), row(t("widget_width"), width), el("p", { class: "text-muted" }, t("analytics_place_hint"))),
      actions: [{ label: t("cancel") }, { label: t("analytics_place_ok"), primary: true, run: () => true }],
    });
    if (ok !== true) return;
    const page = store.pages.get(pageSel.value);
    const spec = SHOWS[this.show];
    const block = { widget: spec.widget, title: this.name(q.query).slice(0, 120).trim(), targets: { table: this.coll }, width: Number(width.value), field: q.query };
    if (q.period) block.period = q.period;
    if (spec.chart && spec.chart !== "line") block.chart = spec.chart;
    if (q.body.transform) block.transform = q.body.transform;
    const saved = await insertBlock(store, page, page.blocks.length, block);
    if (saved) toast(t("analytics_placed", { page: page.name }));
  }

  destroy() {
    clearTimeout(this.timer);
    this.clean();
  }
}

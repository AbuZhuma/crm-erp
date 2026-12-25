// A chart in SVG: lines or bars for one to four series over the same points, the value
// axis with round ticks, goal lines dashed, a tooltip at the point under the pointer.
// The chart takes the focus; arrows, Home and End walk its points. Colors come from the
// series slots in tokens.css, in a fixed order: a series keeps its color.
//
// `labels`: the text of each point (axis and tooltip may differ: `{ axis, full }`).
// `series`: `[{ name, values: [number|null], texts: [string], slot? }]` (`slot`: its colour,
// 1 to 8); `lines`: `[{ value, title }]`. Values are numbers for drawing; what is read is
// `texts`, exact. `stacked`: bars one on another, the tooltip with their `totals`.

import { el } from "../core/dom.js";
import { chartLayout, fitLabel, nearestPoint } from "./chart-layout.js";

const SVG = "http://www.w3.org/2000/svg";
/** The least height; a chart given more room by its place (the report builder) fills it. */
const HEIGHT = 200;

function svg(tag, attrs = {}, ...children) {
  const node = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) if (v !== null && v !== undefined) node.setAttribute(k, v);
  for (const c of children.flat(Infinity)) if (c) node.append(c);
  return node;
}

export class Chart {
  /** `format(v)` writes a tick value; `label`: what the chart shows, for a screen reader. */
  constructor({ labels, series, lines = [], bar = false, stacked = false, totals = null, format = String, label = "" }) {
    this.labels = labels;
    this.series = series;
    this.lines = lines;
    this.stacked = stacked;
    this.totals = totals;
    this.bar = bar || stacked;
    this.format = format;
    this.at = -1;
    this.svg = svg("svg", { class: "chart-svg", role: "img", "aria-label": label });
    this.tip = el("div", { class: "chart-tip", hidden: true, role: "status" });
    this.node = el(
      "div",
      { class: "chart", tabindex: "0", onkeydown: (e) => this.key(e), onpointermove: (e) => this.point(e), onpointerleave: () => this.show(-1), onblur: () => this.show(-1) },
      this.svg,
      this.tip,
    );
    // Drawn for the width it gets, again when that changes.
    this.resize = new ResizeObserver(() => this.draw());
    this.resize.observe(this.node);
  }

  draw() {
    const width = Math.round(this.node.clientWidth);
    const height = Math.max(HEIGHT, Math.round(this.node.clientHeight));
    if (!width) return;
    if (width === this.width && height === this.height) return;
    this.width = width;
    this.height = height;
    const lay = chartLayout({ series: this.series.map((s) => s.values), lines: this.lines.map((l) => l.value), width, height, bar: this.bar, stacked: this.stacked });
    this.layout = lay;
    this.svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
    this.svg.setAttribute("width", width);
    this.svg.setAttribute("height", height);
    const { plot } = lay;
    const right = plot.left + plot.width;
    const grid = lay.ticks.map((tk) => [svg("line", { class: tk.v === 0 ? "chart-base" : "chart-grid", x1: plot.left, x2: right, y1: tk.y, y2: tk.y }), svg("text", { class: "chart-tick", x: plot.left - 6, y: tk.y, "text-anchor": "end", "dominant-baseline": "middle" }, this.format(tk.v))]);
    const xs = [];
    const room = (plot.width / Math.max(1, lay.n)) * lay.every - 6;
    for (let i = 0; i < lay.n; i += lay.every) {
      const full = String(this.axisLabel(i) ?? "");
      const shown = fitLabel(full, room);
      xs.push(svg("text", { class: "chart-tick", x: lay.x(i), y: plot.top + plot.height + 16, "text-anchor": "middle" }, shown, shown === full ? null : svg("title", {}, full)));
    }
    const goals = lay.lines.map((g, k) => [svg("line", { class: "chart-goal", x1: plot.left, x2: right, y1: g.y, y2: g.y }), svg("text", { class: "chart-goal-text", x: right, y: g.y - 4, "text-anchor": "end" }, this.lines[k].title)]);
    const marks = lay.marks.map((m, k) => {
      const cls = this.cls(k);
      if (m.path !== undefined) return [svg("path", { class: `chart-line ${cls}`, d: m.path }), m.alone.map((p) => svg("circle", { class: `chart-point ${cls}`, cx: p.x, cy: p.y, r: 4 }))];
      // Segments of a stack are square; a single bar has its end rounded.
      const rx = (b) => (this.stacked ? 0 : Math.min(2, b.w / 2));
      return svg("g", { class: `chart-bars ${cls}${this.stacked ? " is-stacked" : ""}` }, m.bars.filter(Boolean).map((b) => svg("rect", { x: b.x, y: b.y, width: b.w, height: b.h, rx: rx(b) })));
    });
    this.cursor = svg("line", { class: "chart-cursor", y1: plot.top, y2: plot.top + plot.height, visibility: "hidden" });
    this.dots = this.bar ? [] : this.series.map((_, k) => svg("circle", { class: `chart-dot ${this.cls(k)}`, r: 4, visibility: "hidden" }));
    this.svg.replaceChildren(svg("g", {}, grid), svg("g", {}, xs), svg("g", {}, goals), svg("g", {}, marks), this.cursor, ...this.dots);
    this.show(this.at);
  }

  /** The colour class of series `k`: its own slot, else its place. */
  cls(k) {
    return `chart-series-${this.series[k].slot ?? k + 1}`;
  }

  axisLabel(i) {
    const l = this.labels[i];
    return typeof l === "object" ? l.axis : l;
  }

  fullLabel(i) {
    const l = this.labels[i];
    return typeof l === "object" ? l.full : l;
  }

  point(e) {
    if (!this.layout) return;
    const r = this.svg.getBoundingClientRect();
    this.show(nearestPoint(e.clientX - r.left, this.layout.n, this.layout));
  }

  key(e) {
    const n = this.layout?.n ?? 0;
    if (!n) return;
    const go = { ArrowLeft: this.at - 1, ArrowRight: this.at + 1, Home: 0, End: n - 1 }[e.key];
    if (go === undefined) return;
    e.preventDefault();
    this.show(Math.max(0, Math.min(n - 1, this.at < 0 && e.key === "ArrowLeft" ? n - 1 : go)));
  }

  /** The tooltip and the cursor at point `i`; -1 hides them. */
  show(i) {
    this.at = i;
    const lay = this.layout;
    if (!lay || i < 0 || i >= lay.n) {
      this.tip.hidden = true;
      this.cursor?.setAttribute("visibility", "hidden");
      for (const d of this.dots ?? []) d.setAttribute("visibility", "hidden");
      return;
    }
    const x = lay.x(i);
    this.cursor.setAttribute("x1", x);
    this.cursor.setAttribute("x2", x);
    this.cursor.setAttribute("visibility", this.bar ? "hidden" : "visible");
    this.series.forEach((s, k) => {
      const dot = this.dots[k];
      if (!dot) return;
      const v = s.values[i];
      dot.setAttribute("visibility", v === null ? "hidden" : "visible");
      if (v !== null) (dot.setAttribute("cx", x), dot.setAttribute("cy", lay.y(v)));
    });
    // A stack is read from the top down, as it is drawn.
    const order = this.series.map((s, k) => k);
    if (this.stacked) order.reverse();
    const rows = order.map((k) => el("div", { class: "chart-tip-row" }, el("span", { class: `chart-key ${this.cls(k)}` }), el("span", {}, this.series[k].name), el("b", {}, this.series[k].texts[i] || "—")));
    const total = this.totals ? el("div", { class: "chart-tip-row" }, el("span", {}, this.totals.label), el("b", {}, this.totals.texts[i] || "—")) : null;
    this.tip.replaceChildren(el("div", { class: "chart-tip-head" }, this.fullLabel(i)), ...rows, total);
    this.tip.hidden = false;
    // Beside the point, on the side with room.
    const w = this.tip.offsetWidth;
    const left = x + 12 + w > this.width ? x - 12 - w : x + 12;
    this.tip.style.left = `${Math.max(0, left)}px`;
    this.tip.style.top = `${lay.plot.top}px`;
  }

  destroy() {
    this.resize.disconnect();
  }
}

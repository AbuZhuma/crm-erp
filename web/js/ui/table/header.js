// The header row of the data table: a "select all" box, then one cell per column with
// sorting (click) and resizing (drag the right edge, or Alt+Left/Right on the header).

import { el } from "../../core/dom.js";
import { t } from "../../core/i18n.js";

export const MIN_WIDTH = 60;

const ARIA_SORT = { asc: "ascending", desc: "descending" };

export function header(table) {
  const all = el("input", {
    type: "checkbox",
    class: "checkbox",
    "aria-label": t("select_all"),
    onchange: (e) => table.selectAll(e.target.checked),
  });
  table.selectAllBox = all;
  const cells = table.columns.map((col) => {
    const label = el("span", { class: "dt-head-label" }, col.label);
    const arrow = col.sort ? el("span", { class: "dt-sort", "aria-hidden": "true" }, col.sort === "asc" ? "▲" : "▼") : null;
    const inner = col.sortable
      ? el("button", { type: "button", class: "dt-head-button", title: t("sort_by"), onclick: () => table.opts.onSort?.(col.id), onkeydown: (e) => resizeKey(e, table, col) }, label, arrow)
      : el("span", { class: "dt-head-button" }, label);
    const grip = el("span", { class: "dt-resize", "aria-hidden": "true", onpointerdown: (e) => startResize(e, table, col) });
    return el(
      "div",
      {
        class: `dt-cell dt-head-cell${col.align === "end" ? " is-end" : ""}`,
        role: "columnheader",
        "aria-sort": ARIA_SORT[col.sort] ?? "none",
        oncontextmenu: table.opts.onHeaderMenu && ((e) => (e.preventDefault(), table.opts.onHeaderMenu(col, e.currentTarget))),
      },
      inner,
      grip,
    );
  });
  return el("div", { class: "dt-row dt-head", role: "row" }, el("div", { class: "dt-cell dt-check", role: "columnheader" }, all), ...cells, el("div", { class: "dt-cell dt-fill" }));
}

function startResize(e, table, col) {
  e.preventDefault();
  e.stopPropagation();
  const x0 = e.clientX;
  const w0 = col.width;
  const move = (ev) => {
    col.width = Math.max(MIN_WIDTH, Math.round(w0 + ev.clientX - x0));
    table.layout();
  };
  const up = () => {
    removeEventListener("pointermove", move);
    removeEventListener("pointerup", up);
    table.opts.onResize?.(col.id, col.width);
  };
  addEventListener("pointermove", move);
  addEventListener("pointerup", up);
}

function resizeKey(e, table, col) {
  if (!e.altKey || (e.key !== "ArrowLeft" && e.key !== "ArrowRight")) return;
  e.preventDefault();
  col.width = Math.max(MIN_WIDTH, col.width + (e.key === "ArrowRight" ? 20 : -20));
  table.layout();
  table.opts.onResize?.(col.id, col.width);
}

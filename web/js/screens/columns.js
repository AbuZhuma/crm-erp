// Which columns a table shows and in what order: a list with a checkbox and up/down
// buttons per column. Widths are changed in the table header itself.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { popover } from "../ui/popover.js";
import { icon } from "../ui/icon.js";

/**
 * `columns`: the state's `[{ id, width, hidden }]`; `labelOf(id)` → text;
 * `onChange(columns)` runs on every change with a new list.
 */
export function openColumns(anchor, columns, labelOf, onChange) {
  let list = columns.map((c) => ({ ...c }));
  const box = el("ul", { class: "columns-list", "aria-label": t("columns") });
  const draw = (focusId, focusWhat) => {
    const rows = list.map((c, i) => {
      const check = el("input", {
        type: "checkbox",
        class: "checkbox",
        checked: !c.hidden,
        onchange: () => change(i, { hidden: !check.checked }, c.id, "check"),
      });
      const up = el("button", { type: "button", class: "btn btn-ghost btn-icon", "aria-label": t("move_up"), title: t("move_up"), disabled: i === 0, dataset: { what: "up" }, onclick: () => move(i, -1, c.id, "up") }, icon("arrow-up"));
      const down = el("button", { type: "button", class: "btn btn-ghost btn-icon", "aria-label": t("move_down"), title: t("move_down"), disabled: i === list.length - 1, dataset: { what: "down" }, onclick: () => move(i, 1, c.id, "down") }, icon("arrow-down"));
      check.dataset.what = "check";
      return el("li", { class: "columns-item", dataset: { id: c.id } }, el("label", { class: "check-row" }, check, el("span", {}, labelOf(c.id))), up, down);
    });
    box.replaceChildren(...rows);
    if (focusId) box.querySelector(`[data-id="${CSS.escape(focusId)}"] [data-what="${focusWhat}"]:not(:disabled)`)?.focus();
  };
  const change = (i, patch, id, what) => {
    list = list.map((c, j) => (j === i ? { ...c, ...patch } : c));
    // At least one column stays.
    if (list.every((c) => c.hidden)) list[i].hidden = false;
    draw(id, what);
    onChange(list);
  };
  const move = (i, by, id, what) => {
    const j = i + by;
    if (j < 0 || j >= list.length) return;
    list = [...list];
    [list[i], list[j]] = [list[j], list[i]];
    draw(id, what);
    onChange(list);
  };
  draw();
  popover(anchor, el("div", { class: "columns-box" }, el("div", { class: "columns-head" }, t("columns")), box), { className: "popover-columns" });
  box.querySelector("input")?.focus();
}

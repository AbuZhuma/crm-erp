// A row of tabs. Arrows move between tabs, the chosen one is a real link or button.
// Items: `{ id, label, href? }`; `extra` nodes go after the tabs (an "add" button).

import { el } from "../core/dom.js";

export function tabs(items, current, { onPick, extra = [], label } = {}) {
  const list = el("div", { class: "tabs", role: "tablist", "aria-label": label });
  const nodes = items.map((item) => {
    const selected = item.id === current;
    const attrs = {
      role: "tab",
      class: `tab${selected ? " is-active" : ""}`,
      "aria-selected": String(selected),
      tabindex: selected ? "0" : "-1",
      dataset: { id: item.id },
      onclick: onPick && ((e) => {
        if (!item.href) e.preventDefault();
        onPick(item.id);
      }),
    };
    return item.href ? el("a", { ...attrs, href: item.href }, item.label) : el("button", { ...attrs, type: "button" }, item.label);
  });
  list.append(...nodes, ...extra.filter(Boolean));
  list.addEventListener("keydown", (e) => {
    const i = nodes.indexOf(document.activeElement);
    if (i < 0) return;
    const next = e.key === "ArrowRight" ? i + 1 : e.key === "ArrowLeft" ? i - 1 : null;
    if (next === null) return;
    e.preventDefault();
    nodes[(next + nodes.length) % nodes.length].focus();
  });
  return list;
}

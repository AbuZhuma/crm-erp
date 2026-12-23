// A menu of actions under a button. Arrows move, Enter runs, Esc closes.
// Items: `{ label, run, icon?, danger?, disabled? }` or `"-"` for a separator.

import { el } from "../core/dom.js";
import { popover } from "./popover.js";
import { icon } from "./icon.js";

export function openMenu(anchor, items) {
  const buttons = [];
  const list = el("div", { class: "menu", role: "menu" });
  let pop;
  for (const item of items) {
    if (item === "-") {
      list.append(el("div", { class: "menu-sep", role: "separator" }));
      continue;
    }
    if (!item) continue;
    const b = el(
      "button",
      {
        type: "button",
        role: "menuitem",
        class: `menu-item${item.danger ? " menu-item-danger" : ""}`,
        disabled: item.disabled,
        onclick: () => {
          pop.close();
          item.run();
        },
      },
      item.icon ? icon(item.icon) : null,
      item.label,
    );
    buttons.push(b);
    list.append(b);
  }
  list.addEventListener("keydown", (e) => {
    const live = buttons.filter((b) => !b.disabled);
    const i = live.indexOf(document.activeElement);
    if (e.key === "ArrowDown") live[(i + 1) % live.length]?.focus();
    else if (e.key === "ArrowUp") live[(i - 1 + live.length) % live.length]?.focus();
    else if (e.key === "Home") live[0]?.focus();
    else if (e.key === "End") live.at(-1)?.focus();
    else if (e.key === "Tab") pop.close();
    else return;
    e.preventDefault();
  });
  anchor.setAttribute("aria-expanded", "true");
  pop = popover(anchor, list, { onClose: () => anchor.setAttribute("aria-expanded", "false") });
  buttons.find((b) => !b.disabled)?.focus();
  return pop;
}

/** A small "⋯" button (or one showing `content`) that opens a menu built when clicked. */
export function menuButton(label, items, className = "btn btn-ghost btn-icon", content = icon("more")) {
  const b = el("button", {
    type: "button",
    class: className,
    "aria-haspopup": "menu",
    "aria-expanded": "false",
    "aria-label": label,
    title: label,
    onclick: (e) => {
      e.stopPropagation();
      openMenu(b, items());
    },
  }, content);
  return b;
}

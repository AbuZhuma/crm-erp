// A column of buttons for the items of a "⋯" menu, where there is room to show them all:
// the builder's properties, a role's or a position's card.

import { el } from "../core/dom.js";

/** Items `{ label, run, danger?, disabled? }` and "-" (dropped) as buttons. */
export function actionList(items) {
  return el(
    "div",
    { class: "props-actions" },
    items.filter((i) => i !== "-").map((i) => el("button", { type: "button", class: `btn${i.danger ? " btn-danger" : ""}`, disabled: i.disabled, onclick: i.run }, i.label)),
  );
}

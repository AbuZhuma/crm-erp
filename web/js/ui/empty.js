// An empty place (docs/025): what will be here and the one thing to start with.

import { el } from "../core/dom.js";
import { icon } from "./icon.js";

/** `{ icon, title, text, actions }`; everything but the title may be left out. */
export function emptyState({ icon: name = "empty", title, text, actions = [] }) {
  const shown = actions.filter(Boolean);
  return el(
    "div",
    { class: "empty-state" },
    icon(name, "empty-state-icon"),
    el("h2", { class: "empty-state-title" }, title),
    text ? el("p", { class: "text-muted" }, text) : null,
    shown.length ? el("div", { class: "empty-actions" }, shown) : null,
  );
}

// Short notices in the corner: what happened, sometimes with an action ("Undo").

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { icon } from "./icon.js";

let host;

function ensureHost() {
  if (!host) {
    host = el("div", { class: "toasts", role: "status", "aria-live": "polite" });
    document.body.append(host);
  }
  return host;
}

/** kind: "info" | "success" | "error". Errors stay until closed. */
export function toast(text, { kind = "info", action, ms = 4000 } = {}) {
  const close = () => node.remove();
  const node = el(
    "div",
    { class: `toast toast-${kind}` },
    el("span", { class: "toast-text" }, text),
    action &&
      el("button", {
        type: "button",
        class: "btn btn-ghost toast-action",
        onclick: () => {
          close();
          action.run();
        },
      }, action.label),
    el("button", { type: "button", class: "toast-close", "aria-label": t("close"), onclick: close }, icon("close")),
  );
  ensureHost().append(node);
  if (kind !== "error") setTimeout(close, ms);
  return close;
}

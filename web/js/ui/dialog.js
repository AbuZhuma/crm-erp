// Modal dialogs on the native <dialog>: it keeps focus inside and closes on Esc.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";

/**
 * Open a dialog. `body` is a node; `actions` are `{ label, primary?, danger?, run }`;
 * `run` may return a promise and `false` to keep the dialog open (for example when the
 * server refused). Returns a promise resolved when the dialog closes.
 */
export function openDialog({ title, body, actions = [], wide = false, onOpen }) {
  return new Promise((resolve) => {
    const busy = (on) => buttons.forEach((b) => (b.disabled = on));
    const buttons = [];
    const footer = el("footer", { class: "dialog-actions" });
    const d = el(
      "dialog",
      { class: `dialog${wide ? " dialog-wide" : ""}`, "aria-labelledby": "dialog-title" },
      el("header", { class: "dialog-head" }, el("h2", { id: "dialog-title", class: "dialog-title" }, title)),
      el("div", { class: "dialog-body" }, body),
      footer,
    );
    const finish = (value) => {
      d.close();
      d.remove();
      resolve(value);
    };
    for (const a of actions) {
      const b = el("button", {
        type: a.primary ? "submit" : "button",
        class: `btn${a.primary ? " btn-primary" : ""}${a.danger ? " btn-danger" : ""}`,
        onclick: async (e) => {
          e.preventDefault();
          if (!a.run) return finish(null);
          busy(true);
          try {
            const result = await a.run();
            if (result !== false) finish(result ?? true);
          } finally {
            busy(false);
          }
        },
      }, a.label);
      buttons.push(b);
      footer.append(b);
    }
    // Enter in a field runs the primary action.
    d.addEventListener("keydown", (e) => {
      const primary = buttons[actions.findIndex((a) => a.primary)];
      const inPopup = e.defaultPrevented || e.target.closest(".popover");
      if (e.key === "Enter" && primary && !inPopup && e.target.tagName === "INPUT" && !e.isComposing) {
        e.preventDefault();
        primary.click();
      }
    });
    d.addEventListener("cancel", (e) => {
      e.preventDefault();
      finish(null);
    });
    document.body.append(d);
    d.showModal();
    onOpen?.(d);
    // The first field, whatever it is: focus moved on from a picker would check it early.
    (d.querySelector("[autofocus]") ?? d.querySelector("input, select, textarea, .select") ?? buttons.at(-1))?.focus();
  });
}

/** "Are you sure?" Resolves to true or null. */
export function confirmDialog(title, text, { confirm = t("ok"), danger = false } = {}) {
  return openDialog({
    title,
    body: el("p", {}, text),
    actions: [
      { label: t("cancel") },
      { label: confirm, primary: true, danger, run: () => true },
    ],
  });
}

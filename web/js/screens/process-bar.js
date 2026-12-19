// The process bar of the record panel (docs/021): the states of each process leading
// the record, the current one marked, and the steps out of it. A step that cannot be
// taken now stays visible, disabled, with the reason in its hint.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { manualSteps, stateTitles, stepBlocker } from "../core/processes.js";
import { toast } from "../ui/toast.js";
import { takeStep } from "./process-actions.js";
import { openProcessScheme } from "./process-scheme.js";

function reasonText(blocker, fields) {
  if (blocker.key !== "step_needs") return t(blocker.key);
  const f = fields.find((x) => x.id === blocker.field);
  return t("step_needs", { field: f ? title(f.title) : blocker.field });
}

/** The bar for the panel's record; null for a new record or without processes. */
export function processBar(app, panel) {
  const { store } = app;
  const r = panel.record;
  if (!r) return null;
  const fields = store.fieldsOf(panel.collId);
  const bars = [];
  for (const p of store.processesOf(panel.collId)) {
    const field = fields.find((f) => f.id === p.field && f.source === "fields");
    // Someone who may not read the state does not see the process either.
    if (!field) continue;
    const current = r.fields?.[p.field];
    const chain = el(
      "ol",
      { class: "process-chain", "aria-label": title(p.title) },
      stateTitles(p, field).map((s) => el("li", { class: `process-state${s.id === current ? " is-current" : ""}${s.final ? " is-final" : ""}`, "aria-current": s.id === current ? "step" : null }, s.title)),
    );
    const steps = manualSteps(p).filter((s) => s.from.includes(current));
    const buttons = steps.map((step) => {
      const blocker = stepBlocker({
        record: r,
        p,
        step,
        can: store.canStep(panel.collId, step.permission),
        fields,
        online: app.live?.state !== "offline",
        lockedByOther: Boolean(store.lockedByOther("record", r.id)),
      });
      const button = el("button", { type: "button", class: "btn", disabled: Boolean(blocker), title: blocker ? reasonText(blocker, fields) : null }, title(step.title));
      button.addEventListener("click", async () => {
        if (panel.dirty) return toast(t("step_save_first"), { kind: "error" });
        button.disabled = true;
        try {
          const saved = await takeStep(app, panel.record, p, step);
          if (saved) {
            panel.record = saved;
            panel.draw();
          }
        } catch (e) {
          toast(errorText(e), { kind: "error", ms: 8000 });
        } finally {
          button.disabled = false;
        }
      });
      return button;
    });
    const scheme = el("button", { type: "button", class: "btn btn-ghost btn-small process-scheme-open", title: t("graph_process"), onclick: () => openProcessScheme(p, field, current) }, t("graph_scheme"));
    bars.push(el("section", { class: "process-bar", "aria-label": title(p.title) }, el("div", { class: "process-bar-head" }, chain, scheme), buttons.length ? el("div", { class: "process-steps" }, buttons) : null));
  }
  return bars.length ? el("div", { class: "process-bars" }, bars) : null;
}

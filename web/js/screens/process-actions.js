// Taking steps of processes (docs/021): for one record from its panel, for the selected
// rows of a table. A step that asks for a comment opens a short dialog first. Every
// taken step is announced on the store like any saved record.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { manualSteps } from "../core/processes.js";
import { openDialog } from "../ui/dialog.js";
import { menuButton } from "../ui/menu.js";
import { toast } from "../ui/toast.js";

/**
 * Ask for the step's comment if it takes one. Resolves to `{ comment }` (maybe without
 * text), or null if the person changed their mind.
 */
async function askComment(step, n = 1) {
  if (step.comment === "none") return {};
  const required = step.comment === "required";
  const text = el("textarea", { class: "input", rows: 4, maxlength: 2000, "aria-label": t("step_comment") });
  const error = el("div", { class: "field-error", role: "alert" });
  const label = t(required ? "step_comment" : "step_comment_optional");
  const answer = await openDialog({
    title: n > 1 ? t("step_title_n", { step: title(step.title), n }) : title(step.title),
    body: el("div", { class: "form" }, el("label", { class: "field" }, el("span", { class: "field-label" }, label), text), error),
    actions: [
      { label: t("cancel") },
      {
        label: title(step.title),
        primary: true,
        run: () => {
          const comment = text.value.trim();
          if (required && !comment) return (error.textContent = t("v_required")), false;
          return { comment };
        },
      },
    ],
  });
  return answer && typeof answer === "object" ? answer : null;
}

function send(app, record, p, step, comment) {
  const body = { process: p.id, transition: step.id, revision: record.revision };
  if (comment) body.comment = comment;
  return api.command("POST", app.store.path(`/records/${record.id}/transitions`), body);
}

/** Take one step; resolves to the record as it is now, or null if not taken. */
export async function takeStep(app, record, p, step) {
  const answer = await askComment(step);
  if (!answer) return null;
  const saved = await send(app, record, p, step, answer.comment);
  app.copies?.note(saved);
  app.store.emit("record", saved);
  return saved;
}

/** Take a step for many records, one by one; tells how many went and why others not. */
async function takeSteps(app, records, p, step) {
  const ready = records.filter((r) => step.from.includes(r.fields?.[p.field]) && !r.deleted_at);
  if (!ready.length) return toast(t("steps_none_fit"), { kind: "error" });
  const answer = await askComment(step, ready.length);
  if (!answer) return;
  let done = 0;
  let firstError = null;
  for (const r of ready) {
    try {
      const saved = await send(app, r, p, step, answer.comment);
      app.copies?.note(saved);
      app.store.emit("record", saved);
      done += 1;
    } catch (e) {
      firstError ??= e;
    }
  }
  const skipped = records.length - done;
  if (!skipped) return toast(t("steps_done_n", { n: done }), { kind: "success" });
  const why = firstError ? errorText(firstError) : t("step_wrong_state");
  toast(`${t("steps_partly", { done, skipped })} ${why}`, { kind: done ? "info" : "error", ms: 8000 });
}

/** A menu of the steps the person may take on selected rows; null if there are none. */
export function stepsMenu(app, collId, rows) {
  const items = [];
  for (const p of app.store.processesOf(collId)) {
    for (const step of manualSteps(p)) {
      if (app.store.canStep(collId, step.permission)) items.push({ label: title(step.title), run: () => takeSteps(app, rows(), p, step) });
    }
  }
  return items.length ? menuButton(t("steps"), () => items, "btn", t("steps")) : null;
}

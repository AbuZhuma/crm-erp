// Editing one value right in the table cell: the field's own editor over the cell.
// Enter or Tab or a click elsewhere saves, Esc cancels. An invalid value keeps the editor
// open with the reason under it.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { makeEditor } from "../fields/index.js";
import { toast } from "../ui/toast.js";
import { saveRecord } from "./record-actions.js";

const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

/** For `DataTable`'s `onEdit`: returns `{ finish() }`, which the table calls on scroll. */
export function editCell(app, row, field, slot, done) {
  const before = row[field.source]?.[field.id] ?? null;
  const error = el("div", { class: "field-error dt-editor-error", role: "alert" });
  const ed = makeEditor(field, before, { ...app.ctx, label: title(field.title), onChange: () => (error.textContent = "") });
  slot.append(ed.node, error);
  ed.focus();
  let closed = false;

  const close = () => {
    closed = true;
    removeEventListener("pointerdown", outside, true);
    done();
  };
  const finish = async (save) => {
    if (closed) return;
    if (!save) return close();
    const r = ed.get();
    if (r.error) {
      error.textContent = t(r.error, r.params);
      ed.focus();
      return;
    }
    close();
    if (same(r.value, before)) return;
    try {
      await saveRecord(app, row, { [field.source]: { [field.id]: r.value } });
    } catch (e) {
      toast(errorText(e), { kind: "error" });
    }
  };
  // Pickers open in their own layer outside the slot; a click there is still editing.
  const outside = (e) => {
    if (!slot.contains(e.target) && !e.target.closest(".popover")) finish(true);
  };
  addEventListener("pointerdown", outside, true);
  slot.addEventListener("keydown", (e) => {
    if (e.key === "Escape") finish(false);
    else if (e.key === "Tab" || (e.key === "Enter" && !(e.target.tagName === "TEXTAREA" && !e.ctrlKey))) finish(true);
    else return;
    e.preventDefault();
    e.stopPropagation();
  });
  return { finish: () => finish(true) };
}

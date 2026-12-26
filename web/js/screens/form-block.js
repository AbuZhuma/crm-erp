// A form block of a page (docs/056): a new record of a table typed right on the page.
// Saved, the form starts over for the next one; the page's tables show the record as any
// new record, through the store's "record" event.

import { el, fill } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { RecordForm } from "../ui/form.js";
import { toast } from "../ui/toast.js";
import { createRecord } from "./record-actions.js";

export class FormBlock {
  /** `collId`: the table; `form`: the block's form (package or own) or null for all fields. */
  constructor(app, collId, form) {
    this.app = app;
    this.collId = collId;
    this.groups = app.store.formGroups(form);
    this.body = el("div", { class: "form-block-body" });
    this.error = el("div", { class: "field-error", role: "alert" });
    this.save = el("button", { type: "submit", class: "btn btn-primary" }, t("create"));
    this.node = el(
      "form",
      { class: "form-block", onsubmit: (e) => (e.preventDefault(), this.submit()) },
      this.body,
      el("div", { class: "form-block-foot" }, this.save, this.error),
    );
    this.draw();
  }

  draw() {
    const { store, ctx } = this.app;
    const fields = store.fieldsOf(this.collId).filter((f) => f.write);
    this.form = new RecordForm(fields, null, ctx, { groups: this.groups, onChange: () => (this.error.textContent = "") });
    fill(this.body, this.form.node);
  }

  async submit() {
    const values = this.form.collect();
    if (!values) return;
    this.save.disabled = true;
    try {
      await createRecord(this.app, this.collId, values);
      toast(t("record_added"), { kind: "success" });
      this.draw();
      this.form.focus();
    } catch (e) {
      if (!this.form.showServerError(e)) this.error.textContent = errorText(e);
    } finally {
      this.save.disabled = false;
    }
  }

  focus() {
    this.form.focus();
  }

  destroy() {}
}

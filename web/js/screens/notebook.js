// The notebook of a record's page (docs/081): one long text, large, written at once and
// saved by itself a moment after typing stops, on leaving the field and on leaving the
// page. Without a connection the text waits on the device like any other edit.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { saveRecord } from "./record-actions.js";

/** Quiet time after the last key before the text is saved. */
const PAUSE_MS = 1500;

function clock(lang, tz) {
  return new Intl.DateTimeFormat(lang, { hour: "2-digit", minute: "2-digit", timeZone: tz }).format(new Date());
}

export class Notebook {
  /** `field`: from `store.fieldsOf()`; `writable`: the person may change the record now. */
  constructor(app, record, field, writable) {
    this.app = app;
    this.record = record;
    this.field = field;
    this.timer = null;
    this.saving = null;
    this.dirty = false;
    this.area = el("textarea", {
      class: "input notebook-area",
      maxlength: field.max_len,
      readonly: !writable,
      "aria-label": t("notebook_label"),
      placeholder: writable ? t("notebook_placeholder") : "",
      spellcheck: "true",
    });
    this.area.value = this.stored();
    this.state = el("p", { class: "notebook-state text-muted", role: "status" });
    this.area.addEventListener("input", () => this.typed());
    this.area.addEventListener("blur", () => this.flush());
    this.area.addEventListener("keydown", (e) => {
      if ((e.ctrlKey || e.metaKey) && e.key === "s") {
        e.preventDefault();
        this.flush();
      }
    });
    this.node = el("div", { class: "notebook" }, this.area, this.state);
  }

  stored() {
    return this.record[this.field.source]?.[this.field.id] ?? "";
  }

  /** The text to save: trailing blanks are dropped, empty is no value. */
  text() {
    const s = this.area.value.replace(/\s+$/, "");
    return s === "" ? null : s;
  }

  say(text, kind = "") {
    this.state.textContent = text;
    this.state.className = `notebook-state ${kind || "text-muted"}`;
  }

  typed() {
    this.dirty = true;
    this.say(t("notebook_unsaved"));
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.flush(), PAUSE_MS);
  }

  /** Save now if anything is unsaved; one save at a time, the next one follows it. */
  async flush() {
    clearTimeout(this.timer);
    if (this.saving) {
      await this.saving;
      return this.dirty ? this.flush() : undefined;
    }
    if (!this.dirty) return;
    this.dirty = false;
    const value = this.text();
    if (value === (this.stored() || null)) return this.say("");
    this.say(t("notebook_saving"));
    const change = { fields: {}, extra: {} };
    change[this.field.source][this.field.id] = value;
    this.saving = saveRecord(this.app, this.record, change);
    try {
      this.record = await this.saving;
      const { lang, tz } = this.app.ctx;
      this.say(this.record.pending ? t("notebook_waiting") : t("notebook_saved", { time: clock(lang, tz) }));
    } catch (e) {
      this.dirty = true;
      this.say(t("notebook_failed", { error: errorText(e) }), "text-error");
    } finally {
      this.saving = null;
    }
  }

  /** Is anything still to be sent? */
  get busy() {
    return this.dirty || Boolean(this.saving);
  }

  /** The record changed elsewhere: its text is taken unless the person is writing. */
  changed(r) {
    if (r.revision < this.record.revision) return;
    if (this.busy) return;
    this.record = r;
    const text = this.stored();
    if (this.area.value.replace(/\s+$/, "") !== text) this.area.value = text;
  }
}

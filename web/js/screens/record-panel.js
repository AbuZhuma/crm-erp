// The record panel on the right: the record's form (Data) and its history, or the form
// of a new record. The table stays visible beside it, so going through rows is quick.
// Ctrl+S or Ctrl+Enter saves, Esc closes.

import * as api from "../core/api.js";
import { append, el, fill } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { formatDateTime } from "../core/format.js";
import { RecordForm } from "../ui/form.js";
import { confirmDialog } from "../ui/dialog.js";
import { menuButton } from "../ui/menu.js";
import { tabs } from "../ui/tabs.js";
import { createRecord, deleteRecords, reassignRecords, restoreRecords, saveRecord } from "./record-actions.js";
import { showHistory } from "./history.js";
import { PanelLock } from "./record-lock.js";
import { processBar } from "./process-bar.js";
import { recordActions } from "./actions.js";
import { icon } from "../ui/icon.js";
import { pageButton } from "./record-link.js";

export class RecordPanel {
  constructor(app, node) {
    this.app = app;
    this.node = node;
    this.record = null;
    this.collId = null;
    this.tab = "data";
    this.dirty = false;
    /** Set by the screen: runs after the panel closed itself. */
    this.onClose = null;
    /** Set by the screen: `formFor(collId)` → the form its place shows records with. */
    this.formFor = null;
    this.lock = new PanelLock(this);
    node.addEventListener("keydown", (e) => this.key(e));
    app.store.on("record", (r, info) => this.changed(r, info));
    app.store.on("record-gone", (r) => r.id === this.record?.id && this.close());
    // What the person may see changed: the open record is read again, unless edited.
    app.store.on("rights", () => this.record && this.isOpen && !this.dirty && this.reload());
  }

  get isOpen() {
    return !this.node.hidden;
  }

  show() {
    this.node.hidden = false;
    document.getElementById("shell").classList.add("has-detail");
  }

  /** Close; with unsaved changes ask first. Resolves to false if the person stayed. */
  async close({ ask = true } = {}) {
    if (!this.isOpen) return true;
    if (ask && this.dirty && !(await confirmDialog(t("unsaved_title"), t("unsaved_text"), { confirm: t("discard"), danger: true }))) return false;
    this.lock.release();
    this.loading = null;
    this.node.hidden = true;
    fill(this.node);
    document.getElementById("shell").classList.remove("has-detail");
    this.record = null;
    this.dirty = false;
    this.onClose?.();
    return true;
  }

  /** `at.field`: `source.id` of the field to open the form at (a clicked cell, docs/039). */
  async open(collId, id, at = {}) {
    // Opened again while it loads (the row, then the address): once is enough. Another
    // cell of the open record only moves the cursor to its field.
    if (this.loading === id && this.isOpen) {
      this.at = at.field ?? this.at;
      return;
    }
    if (this.record?.id === id && this.isOpen) {
      if (at.field && this.tab === "data") this.form?.focusField(at.field);
      return;
    }
    if (this.dirty && !(await this.close())) return;
    this.lock.release();
    this.collId = collId;
    this.tab = "data";
    this.show();
    fill(this.node, el("p", { class: "detail-loading text-muted" }, t("loading")));
    this.loading = id;
    this.at = at.field ?? null;
    try {
      // Without a connection the copy on this device, if the record is kept there.
      const r = await api.get(this.app.store.path(`/records/${id}`)).catch(async (e) => (e.status === 0 && (await this.app.copies?.get(id))) || Promise.reject(e));
      if (this.loading !== id) return;
      this.record = r;
      this.collId = r.collection_id;
      this.draw();
      if (this.at) this.form?.focusField(this.at);
    } catch (e) {
      if (this.loading !== id) return;
      this.record = null;
      fill(this.node, this.head(t("record")), el("p", { class: "message message-error detail-body" }, errorText(e)));
    } finally {
      if (this.loading === id) this.loading = null;
    }
  }

  async reload() {
    this.lock.release();
    const id = this.record.id;
    this.record = null;
    await this.open(this.collId, id);
  }

  /** A new record of `collId`, its form begun with the values in `start`. */
  async openNew(collId, start = null) {
    if (this.dirty && !(await this.close())) return;
    this.lock.release();
    this.loading = null;
    this.collId = collId;
    this.start = start;
    this.record = null;
    this.tab = "data";
    this.show();
    this.draw();
  }

  /**
   * A record changed elsewhere: the table, or someone else in real time. Shown unless
   * this form has edits. Edits stay on the revision they started from, so saving them
   * over someone else's change asks whose version stays.
   */
  changed(r, info) {
    if (r.id !== this.record?.id || r.revision < this.record.revision) return;
    const other = info?.live && !info.own;
    const who = other ? this.app.store.memberName(info.actor) : "";
    if (this.dirty && other) return this.say(t(r.deleted_at ? "record_deleted_by" : "record_changed_meanwhile", { name: who }));
    this.record = r;
    if (this.dirty) return;
    this.draw();
    if (other && r.deleted_at) this.say(t("record_deleted_by", { name: who }));
  }

  /** A notice above the form until it is drawn again. */
  say(text) {
    if (this.notice) this.notice.replaceChildren(el("p", { class: "message message-warning" }, text));
  }

  recordTitle() {
    const tf = this.app.store.titleField(this.collId);
    const r = this.record;
    if (!r) return t("record_new");
    return (tf && r[tf.source]?.[tf.id]) || r.id.slice(0, 8);
  }

  head(text, menu = null, play = null) {
    return el(
      "header",
      { class: "detail-head" },
      el("h2", { class: "detail-title", id: "detail-title" }, text),
      play,
      pageButton(this),
      menu,
      el("button", { type: "button", class: "btn btn-ghost btn-icon", "aria-label": t("close"), title: `${t("close")} (Esc)`, onclick: () => this.close() }, icon("close")),
    );
  }

  can(atom) {
    const { store } = this.app;
    return store.canCollection(atom, this.collId) && !store.archived;
  }

  menu() {
    const r = this.record;
    if (!r) return null;
    const items = [];
    if (r.deleted_at && this.can("records.restore")) items.push({ label: t("restore"), run: () => restoreRecords(this.app, [r]) });
    if (!r.deleted_at && this.can("records.reassign")) items.push({ label: t("reassign"), run: () => reassignRecords(this.app, [r]) });
    if (!r.deleted_at && this.can("records.delete")) items.push({ label: t("delete"), danger: true, run: () => deleteRecords(this.app, [r]) });
    items.push({ label: t("explain_record_short"), run: () => this.app.router.go(`/w/${this.app.store.ws.id}/access/explain?record=${r.id}`) });
    return items.length ? menuButton(t("actions"), () => items) : null;
  }

  /** "▶" on a task of «Сегодня»: time it with the stopwatch in the top bar. */
  play() {
    const { store, stopwatch } = this.app;
    const r = this.record;
    const coll = store.collections.get(this.collId);
    if (!r || r.deleted_at || store.archived || !stopwatch || !coll || !store.fits(coll.schema, "core.task")) return null;
    const label = t("sw_play", { name: this.recordTitle() });
    return el("button", { type: "button", class: "btn btn-ghost btn-icon", title: label, "aria-label": label, onclick: () => stopwatch.start({ task: r.id }) }, icon("play"));
  }

  draw() {
    const { store } = this.app;
    const r = this.record;
    this.dirty = false;
    const body = el("div", { class: "detail-body" });
    const parts = [this.head(this.recordTitle(), this.menu(), this.play())];
    if (r) {
      parts.push(tabs([{ id: "data", label: t("tab_data") }, { id: "history", label: t("tab_history") }], this.tab, { label: t("record"), onPick: (id) => ((this.tab = id), this.draw()) }));
    }
    this.notice = el("div", { class: "detail-notice", role: "status" });
    parts.push(this.notice, body);
    if (this.tab === "history" && r) {
      showHistory(this.app, r, body);
      fill(this.node, ...parts, this.meta());
      return;
    }
    const other = this.lock.other();
    this.lock.shown = other;
    if (other) this.notice.append(this.lock.note(other));
    if (r?.pending) this.notice.append(el("p", { class: "message message-info" }, t("record_not_sent")));
    const writable = r ? this.can("records.update") && !r.deleted_at && !other : this.can("records.create");
    // A process's state may close fields to editing by hand.
    const fields = store.fieldsOf(this.collId).map((f) => (writable && store.stateLets(this.collId, r, f) ? f : { ...f, write: false }));
    const save = el("button", { type: "submit", class: "btn btn-primary", disabled: Boolean(r) }, r ? t("save") : t("create"));
    const error = el("div", { class: "field-error", role: "alert" });
    const form = new RecordForm(fields, r, this.app.ctx, {
      // The place's form (package or own); without one every field in order.
      groups: store.formGroups(this.formFor?.(this.collId)),
      start: this.start,
      // The lock is taken by the first change, not by stepping in: a click on a cell
      // puts the cursor in the form, and only looking must not lock the record.
      onChange: () => {
        if (r && writable) this.lock.begin();
        this.lock.touch();
        this.dirty = true;
        save.disabled = false;
        error.textContent = "";
      },
    });
    this.form = form;
    append(body, [r?.deleted_at ? el("p", { class: "message message-warning" }, t("record_in_trash")) : null, processBar(this.app, this), recordActions(this.app, this), form.node]);
    const foot = writable
      ? el("form", { class: "detail-foot", onsubmit: (e) => (e.preventDefault(), this.submit(save, error)) }, save, el("button", { type: "button", class: "btn", onclick: () => (r ? this.revert() : this.close()) }, t("cancel")), error)
      : null;
    fill(this.node, ...parts, foot, this.meta());
    if (!r) form.focus();
  }

  /** Who owns the record, who made and changed it, when. */
  meta() {
    const r = this.record;
    if (!r) return null;
    const { store, ctx } = this.app;
    const at = (iso) => formatDateTime(iso, ctx.lang, ctx.tz);
    return el(
      "dl",
      { class: "detail-meta" },
      el("dt", {}, t("owner")),
      el("dd", {}, store.memberName(r.owner)),
      el("dt", {}, t("col_created")),
      el("dd", {}, `${at(r.created_at)} · ${store.memberName(r.created_by)}`),
      el("dt", {}, t("col_updated")),
      el("dd", {}, `${at(r.updated_at)} · ${store.memberName(r.updated_by)}`),
    );
  }

  revert() {
    this.dirty = false;
    this.lock.release();
    this.draw();
  }

  async submit(button, error) {
    const values = this.form.collect();
    if (!values) return;
    const r = this.record;
    if (r && !Object.keys(values.fields).length && !Object.keys(values.extra).length) return this.revert();
    button.disabled = true;
    try {
      if (r) {
        this.dirty = false;
        this.record = await saveRecord(this.app, r, values);
        this.lock.release();
        this.draw();
      } else {
        const created = await createRecord(this.app, this.collId, values);
        this.dirty = false;
        this.record = created;
        this.draw();
        this.app.router.setQuery({ record: created.id });
      }
    } catch (e) {
      this.dirty = true;
      button.disabled = false;
      if (!this.form.showServerError(e)) error.textContent = errorText(e);
    }
  }

  key(e) {
    if (e.key === "Escape" && !e.defaultPrevented) {
      e.preventDefault();
      this.close();
    } else if ((e.ctrlKey || e.metaKey) && (e.key === "s" || e.key === "Enter")) {
      e.preventDefault();
      this.node.querySelector(".detail-foot button[type=submit]:not(:disabled)")?.click();
    }
  }
}

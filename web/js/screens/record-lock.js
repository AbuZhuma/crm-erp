// The edit lock of the record open in the panel (docs/019). Taken when the person
// changes a value (docs/039), let go when they save, cancel or leave the record. While someone
// else holds it the panel is read only with their name; once it is let go the panel
// reads the record again and can be edited.

import { t } from "../core/i18n.js";
import { lockNote } from "./lock-note.js";

export class PanelLock {
  constructor(panel) {
    this.panel = panel;
    /** Someone else's lock the panel was drawn read only for, if any. */
    this.shown = null;
    const { store } = panel.app;
    store.on("locks", () => this.changed());
    store.on("lock-lost", (l) => l.entity === "record" && l.entity_id === this.id && this.panel.dirty && this.panel.say(t("lock_lost")));
  }

  get app() {
    return this.panel.app;
  }

  /** The record that can be locked: open, saved, not in the trash. */
  get id() {
    const r = this.panel.record;
    return r && !r.deleted_at ? r.id : null;
  }

  /** Someone else's lock on the open record. */
  other() {
    return this.id ? this.app.store.lockedByOther("record", this.id) : null;
  }

  /** The note for the panel, with "break" for those who may. */
  note(lock) {
    return lockNote(this.app, lock, this.app.store.canCollection("locks.break", this.panel.collId));
  }

  /**
   * The person starts editing: take the lock, once however fast they type. If someone
   * was faster, their name shows above the form; the edits stay, and saving them over
   * the other person's change asks whose version stays.
   */
  async begin() {
    const id = this.id;
    if (!id || this.taking === id || this.app.locks.holds("record", id)) return;
    this.taking = id;
    try {
      const r = await this.app.locks.take("record", id);
      if (!r.ok && this.id === id) {
        if (this.panel.dirty) this.panel.notice?.replaceChildren(this.note(r.lock));
        else this.panel.draw();
      }
    } catch {
      // No lock without a connection: saving still checks the revision.
    } finally {
      if (this.taking === id) this.taking = null;
    }
  }

  touch() {
    if (this.id) this.app.locks.touch("record", this.id);
  }

  release() {
    const r = this.panel.record;
    if (r) this.app.locks.release("record", r.id);
  }

  /**
   * The locks changed: one taken or let go, or a whole new list after (re)connecting,
   * which may already lack a lock let go meanwhile. So the panel compares what it
   * shows with the store, not with the message. Edits in progress are left alone.
   */
  changed() {
    if (!this.id || this.panel.dirty) return;
    const other = this.other();
    if (other?.id === this.shown?.id) return;
    if (other) this.panel.draw();
    else this.panel.reload();
  }
}

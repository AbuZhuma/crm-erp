// The builder holds the section's edit lock while it is open (docs/019): its pages,
// blocks and the forms of its collections are set up by one person at a time. If
// someone else holds it, the builder is read only with their name, and comes alive
// as soon as they let go.

import { t } from "../../core/i18n.js";
import { toast } from "../../ui/toast.js";
import { lockNote } from "../lock-note.js";

export class BuilderLock {
  constructor(screen) {
    this.screen = screen;
    /** Someone else's lock, while the builder is read only. */
    this.other = null;
    /** A take in flight, so the lock is asked for once. */
    this.taking = null;
    const { store } = screen.app;
    const mine = (l) => l.entity === "section" && l.entity_id === screen.id;
    this.off = [
      store.on("locks", () => this.changed()),
      store.on("lock-lost", (l) => mine(l) && toast(t("lock_lost"), { kind: "error" })),
    ];
    // Any work in the builder keeps the lock from running idle.
    this.touch = () => screen.app.locks.touch("section", screen.id);
    screen.app.body.addEventListener("input", this.touch);
    screen.app.body.addEventListener("click", this.touch);
    this.take();
  }

  async take() {
    const { app, id } = this.screen;
    if (!app.store.canSection("section.configure", id) || app.store.archived) return;
    try {
      const r = await app.locks.take("section", id);
      this.other = r.ok ? null : r.lock;
    } catch {
      // Without a connection there is no lock; the server still checks every change.
      this.other = null;
    }
    this.screen.update();
  }

  /**
   * While read only, follow the store rather than the message: after (re)connecting a
   * whole new list comes, which may already lack the lock that was let go meanwhile.
   */
  changed() {
    if (!this.other || this.taking) return;
    const now = this.screen.app.store.lockedByOther("section", this.screen.id);
    if (!now) {
      this.taking = this.take().finally(() => (this.taking = null));
    } else if (now.id !== this.other.id) {
      this.other = now;
      this.screen.update();
    }
  }

  /** The note above the structure while read only. */
  note() {
    const { app, id } = this.screen;
    return this.other ? lockNote(app, this.other, app.store.canSection("locks.break", id)) : null;
  }

  destroy() {
    const { app, id } = this.screen;
    this.off.forEach((f) => f());
    app.body.removeEventListener("input", this.touch);
    app.body.removeEventListener("click", this.touch);
    app.locks.release("section", id);
  }
}

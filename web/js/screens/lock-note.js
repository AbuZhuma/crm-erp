// "Someone is editing this": who and since when, and for those who may, a button that
// breaks the lock after asking. Used by the record panel and the builder.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { confirmDialog } from "../ui/dialog.js";
import { toast } from "../ui/toast.js";

/** "14:02" in the person's time zone. */
function timeOf(iso, lang, tz) {
  return new Intl.DateTimeFormat(lang, { hour: "2-digit", minute: "2-digit", timeZone: tz }).format(new Date(iso));
}

/** `canBreak`: the person holds `locks.break` here. */
export function lockNote(app, lock, canBreak) {
  const { store, ctx } = app;
  const name = store.memberName(lock.holder);
  const breakIt = async () => {
    if (!(await confirmDialog(t("lock_break_title"), t("lock_break_text", { name }), { confirm: t("lock_break"), danger: true }))) return;
    try {
      await app.locks.breakLock(lock);
    } catch (e) {
      toast(errorText(e), { kind: "error" });
    }
  };
  return el(
    "div",
    { class: "message message-warning lock-note" },
    el("span", {}, t("lock_by", { name, time: timeOf(lock.since, ctx.lang, ctx.tz) })),
    canBreak ? el("button", { type: "button", class: "btn btn-small", onclick: breakIt }, t("lock_break")) : null,
  );
}

// What can be done to records, shared by the table and the record panel: save with a
// revision (and settle a conflict), delete with undo, restore, give to another member.
// Every change is announced on the store ("record", "record-gone") for the other views.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { openDialog } from "../ui/dialog.js";
import { Select } from "../ui/select.js";
import { toast } from "../ui/toast.js";

/**
 * PATCH `change` (`{ fields, extra }`) onto `record`. If someone changed it meanwhile,
 * ask whether to put this change on top of theirs or keep theirs. Returns the record as
 * it is now on the server.
 */
export async function saveRecord(app, record, change) {
  const { store } = app;
  const path = store.path(`/records/${record.id}`);
  let saved;
  try {
    saved = await api.patch(path, { revision: record.revision, ...change });
  } catch (e) {
    if (e.code !== "revision_conflict") throw e;
    const fresh = await api.get(path);
    const pick = await openDialog({
      title: t("conflict_title"),
      body: el("p", {}, t("conflict_text")),
      actions: [
        { label: t("conflict_theirs"), run: () => "theirs" },
        { label: t("conflict_mine"), primary: true, run: () => "mine" },
      ],
    });
    saved = pick === "mine" ? await api.patch(path, { revision: fresh.revision, ...change }) : fresh;
  }
  store.emit("record", saved);
  return saved;
}

export async function createRecord(app, collId, values) {
  const { store } = app;
  const rec = await api.post(store.path(`/collections/${collId}/records`), values);
  store.emit("record", rec);
  return rec;
}

async function restoreAll(app, records) {
  const { store } = app;
  const back = [];
  for (const r of records) {
    try {
      back.push(await api.post(store.path(`/records/${r.id}/restore`), { revision: r.revision }));
    } catch (e) {
      toast(errorText(e), { kind: "error" });
    }
  }
  back.forEach((r) => store.emit("record", r));
  if (back.length) toast(t("restored_n", { n: back.length }), { kind: "success" });
  return back;
}

/**
 * Delete records one by one (each with its own revision), then offer to undo. Records
 * go to the trash, so nothing is lost even after the notice is gone.
 */
export async function deleteRecords(app, records) {
  const { store } = app;
  const gone = [];
  for (const r of records) {
    try {
      gone.push(await api.del(store.path(`/records/${r.id}`), { revision: r.revision }));
    } catch (e) {
      toast(errorText(e), { kind: "error" });
      break;
    }
  }
  gone.forEach((r) => store.emit("record-gone", r));
  if (gone.length) {
    const canUndo = gone.every((r) => store.canCollection("records.restore", r.collection_id));
    toast(t("deleted_n", { n: gone.length }), { action: canUndo ? { label: t("undo"), run: () => restoreAll(app, gone) } : null, ms: 8000 });
  }
  return gone;
}

export const restoreRecords = restoreAll;

/** Choose an active member and give them the records. */
export async function reassignRecords(app, records) {
  const { store } = app;
  const members = [...store.members.values()].map((m) => ({ id: m.id, label: m.username, hint: m.owner ? t("ws_owner") : "" }));
  const who = new Select({ options: members, label: t("owner"), allowClear: false });
  const error = el("div", { class: "field-error", role: "alert" });
  await openDialog({
    title: t("reassign_title", { n: records.length }),
    body: el("div", { class: "form" }, el("p", { class: "text-muted" }, t("reassign_text")), el("div", { class: "field" }, el("span", { class: "field-label" }, t("owner")), who.node), error),
    actions: [
      { label: t("cancel") },
      {
        label: t("reassign"),
        primary: true,
        run: async () => {
          if (!who.value) return (error.textContent = t("v_required")), false;
          let done = 0;
          for (const r of records) {
            if (r.owner === who.value) continue;
            try {
              store.emit("record", await api.post(store.path(`/records/${r.id}/owner`), { revision: r.revision, owner: who.value }));
              done += 1;
            } catch (e) {
              error.textContent = errorText(e);
              return false;
            }
          }
          if (done) toast(t("reassigned_n", { n: done, name: store.memberName(who.value) }), { kind: "success" });
        },
      },
    ],
  });
}

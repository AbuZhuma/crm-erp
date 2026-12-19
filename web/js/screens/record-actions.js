// What can be done to records, shared by the table and the record panel: save with a
// revision (and settle a conflict), delete with undo, restore, give to another member.
// Saving, creating and deleting also work without a connection (record-offline.js).
// Every change is announced on the store ("record", "record-gone") for the other views.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { openDialog } from "../ui/dialog.js";
import { askConflict } from "./conflict.js";
import { canQueue, mustQueue, noConnection, queueCreate, queueDelete, queueUpdate } from "./record-offline.js";
import { uuidv7 } from "../offline/ids.js";
import { Select } from "../ui/select.js";
import { toast } from "../ui/toast.js";

/**
 * PATCH `change` (`{ fields, extra }`) onto `record`. If someone changed it meanwhile,
 * the person chooses per field what stays. Without a connection the change waits on the
 * device (record-offline.js). Returns the record as it is now (or will be, once sent).
 */
export async function saveRecord(app, record, change) {
  const { store } = app;
  const key = crypto.randomUUID();
  if (mustQueue(app, record.id)) return queueUpdate(app, record, change, key);
  const path = store.path(`/records/${record.id}`);
  let saved;
  try {
    saved = await api.command("PATCH", path, { revision: record.revision, ...change }, key);
  } catch (e) {
    if (noConnection(e) && canQueue(app)) return queueUpdate(app, record, change, key);
    if (e.code !== "revision_conflict") throw e;
    const fresh = await api.get(path);
    const pick = await askConflict(app, record.collection_id, change, fresh);
    // Closed without deciding: the edits stay where they were typed.
    if (!pick) throw e;
    saved = pick === "theirs" ? fresh : await api.patch(path, { revision: fresh.revision, ...pick });
  }
  app.copies?.note(saved);
  store.emit("record", saved);
  return saved;
}

/** Create with an ID made here, so the record can also be made without a connection. */
export async function createRecord(app, collId, values) {
  const { store } = app;
  const path = store.path(`/collections/${collId}/records`);
  const body = { id: uuidv7(), ...values };
  const key = crypto.randomUUID();
  let rec;
  try {
    rec = await api.command("POST", path, body, key);
  } catch (e) {
    if (noConnection(e) && canQueue(app)) return queueCreate(app, collId, body, key);
    // A device clock far off: let the server choose the ID.
    if (e.code !== "invalid_id") throw e;
    rec = await api.post(path, values);
  }
  app.copies?.note(rec);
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
 * go to the trash, so nothing is lost even after the notice is gone. Without a
 * connection the deletions wait on the device; those cannot be undone from here.
 */
export async function deleteRecords(app, records) {
  const { store } = app;
  const gone = [];
  let queued = 0;
  for (const r of records) {
    const key = crypto.randomUUID();
    try {
      if (mustQueue(app, r.id)) {
        await queueDelete(app, r, key);
        queued += 1;
        continue;
      }
      gone.push(await api.command("DELETE", store.path(`/records/${r.id}`), { revision: r.revision }, key));
    } catch (e) {
      if (noConnection(e) && canQueue(app)) {
        await queueDelete(app, r, key);
        queued += 1;
        continue;
      }
      toast(errorText(e), { kind: "error" });
      break;
    }
  }
  gone.forEach((r) => (app.copies?.note(r), store.emit("record-gone", r)));
  if (gone.length + queued) {
    const canUndo = !queued && gone.every((r) => store.canCollection("records.restore", r.collection_id));
    toast(t("deleted_n", { n: gone.length + queued }), { action: canUndo ? { label: t("undo"), run: () => restoreAll(app, gone) } : null, ms: 8000 });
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

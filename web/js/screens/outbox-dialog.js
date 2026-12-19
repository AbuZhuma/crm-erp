// Own changes that wait on this device (docs/019), opened from "Not sent: N" in the top
// bar: what each is, where it stands, and what the person can do about it.

import * as api from "../core/api.js";
import { el, fill } from "../core/dom.js";
import { t, title as titleOf } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { formatDateTime } from "../core/format.js";
import { confirmDialog, openDialog } from "../ui/dialog.js";
import { toast } from "../ui/toast.js";
import { askConflict } from "./conflict.js";

function stateText(app, item) {
  if (item.state === "conflict") return t("outbox_conflict");
  if (item.state === "locked") return t("lock_by_short", { name: app.store.memberName(item.lock?.holder) });
  if (item.state === "rejected") return t("outbox_rejected", { reason: errorText(item.reason) });
  return t("outbox_queued");
}

/** What was typed, as lines "Field: value", for copying elsewhere. */
function asText(app, item) {
  const fields = app.store.fieldsOf(item.collection_id);
  const name = (id) => titleOf(fields.find((f) => f.id === id)?.title) || id;
  const values = { ...item.body?.fields, ...item.body?.extra };
  return Object.entries(values)
    .map(([id, v]) => `${name(id)}: ${v && typeof v === "object" ? (v.amount ?? JSON.stringify(v)) : (v ?? "")}`)
    .join("\n");
}

async function settle(app, item) {
  const { store, outbox } = app;
  let fresh;
  try {
    fresh = await api.get(store.path(`/records/${item.record_id}`));
  } catch (e) {
    return toast(errorText(e), { kind: "error" });
  }
  if (item.op === "delete") {
    const sure = await confirmDialog(t("conflict_title"), t("outbox_delete_changed"), { confirm: t("delete"), danger: true });
    return outbox.settle(item, fresh, sure ? {} : null);
  }
  const pick = await askConflict(app, item.collection_id, { fields: item.body.fields, extra: item.body.extra }, fresh);
  if (pick) await outbox.settle(item, fresh, pick === "theirs" ? null : pick);
}

function row(app, item) {
  const { store, ctx, outbox } = app;
  const where = store.collections.get(item.collection_id)?.name ?? "";
  const title = el("span", { class: "outbox-record" }, item.record_id.slice(0, 8));
  app.copies?.get(item.record_id).then((r) => {
    const tf = store.titleField(item.collection_id);
    const v = r && tf ? r[tf.source]?.[tf.id] : null;
    if (v) title.textContent = v;
  });
  const actions = [];
  if (item.state === "conflict") actions.push(el("button", { type: "button", class: "btn btn-small btn-primary", onclick: () => settle(app, item) }, t("outbox_settle")));
  if (item.op !== "delete" && item.body?.fields) {
    actions.push(el("button", { type: "button", class: "btn btn-small", onclick: () => navigator.clipboard?.writeText(asText(app, item)).then(() => toast(t("copied"), { kind: "success" })) }, t("outbox_copy")));
  }
  actions.push(el("button", { type: "button", class: "btn btn-small btn-ghost", onclick: () => outbox.cancel(item) }, t("outbox_cancel")));
  return el(
    "li",
    { class: `outbox-item outbox-${item.state}` },
    el("div", { class: "outbox-what" }, el("strong", {}, t(`outbox_op_${item.op}`)), " ", title, el("span", { class: "text-muted" }, ` · ${where} · ${formatDateTime(new Date(item.at).toISOString(), ctx.lang, ctx.tz)}`)),
    el("div", { class: "outbox-state" }, stateText(app, item)),
    el("div", { class: "outbox-actions" }, actions),
  );
}

export function openOutbox(app) {
  const list = el("ul", { class: "outbox-list" });
  const draw = () => fill(list, app.outbox.items.length ? app.outbox.items.map((i) => row(app, i)) : el("li", { class: "text-muted" }, t("outbox_empty")));
  draw();
  const off = app.store.on("outbox", draw);
  return openDialog({
    title: t("outbox_title"),
    wide: true,
    body: el("div", {}, el("p", { class: "text-muted" }, t("outbox_text")), list),
    actions: [{ label: t("close") }, { label: t("outbox_send"), primary: true, run: () => (app.outbox.flush(), false) }],
  }).finally(off);
}

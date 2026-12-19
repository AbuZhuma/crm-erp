// The history of a record: who changed what and when, newest first, values shown the
// way the table shows them (was → became). The server already cut what the reader
// may not see.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { formatDateTime } from "../core/format.js";
import { formatValue, typeOf } from "../fields/index.js";

const VIA = { api: "via_api" };

/** A value as text; a reference fills in its title when it arrives. */
function valueNode(field, v, ctx) {
  if (v === null || v === undefined || v === "") return el("span", { class: "text-muted" }, "—");
  if (!field) return el("span", {}, typeof v === "object" ? JSON.stringify(v) : String(v));
  const type = typeOf(field.type);
  const node = el("span", {}, formatValue(field, v, ctx));
  if (type.async) type.async(v, ctx).then((s) => (node.textContent = s));
  return node;
}

/** Rows "Field: was → became" for every value in `before`/`after`. */
function diff(change, fields, ctx) {
  const rows = [];
  for (const source of ["fields", "extra"]) {
    const before = change.before?.[source] ?? {};
    const after = change.after?.[source] ?? {};
    for (const id of new Set([...Object.keys(before), ...Object.keys(after)])) {
      const field = fields.find((f) => f.source === source && f.id === id);
      const name = field ? title(field.title) : id;
      const parts = change.op === "create" ? [valueNode(field, after[id], ctx)] : [valueNode(field, before[id], ctx), el("span", { class: "history-arrow", "aria-label": t("became") }, " → "), valueNode(field, after[id], ctx)];
      rows.push(el("li", {}, el("span", { class: "history-field" }, `${name}: `), ...parts));
    }
  }
  return rows;
}

function entry(app, change, fields) {
  const { store, ctx } = app;
  let details = [];
  if (change.op === "reassign") {
    details = [el("li", {}, el("span", { class: "history-field" }, `${t("owner")}: `), store.memberName(change.before?.owner), " → ", store.memberName(change.after?.owner))];
  } else if (change.op === "unlock") {
    details = [el("li", {}, t("lock_by_short", { name: store.memberName(change.before?.holder) }))];
  } else if (change.op === "create" || change.op === "update") {
    details = diff(change, fields, ctx);
  }
  return el(
    "li",
    { class: `history-item history-${change.op}` },
    el(
      "div",
      { class: "history-head" },
      el("span", { class: "history-op" }, t(`op_record_${change.op}`)),
      el("span", { class: "history-who" }, store.memberName(change.actor)),
      el("time", { class: "history-at text-muted", datetime: change.at }, formatDateTime(change.at, ctx.lang, ctx.tz)),
      VIA[change.via] ? el("span", { class: "badge" }, t(VIA[change.via])) : null,
    ),
    details.length ? el("ul", { class: "history-diff" }, details) : null,
  );
}

/** Load and draw the history of `record` into `node`. */
export async function showHistory(app, record, node) {
  node.replaceChildren(el("p", { class: "text-muted" }, t("loading")));
  try {
    const items = await api.get(app.store.path(`/records/${record.id}/history`));
    const fields = app.store.fieldsOf(record.collection_id);
    const list = [...items].sort((a, b) => b.seq - a.seq);
    node.replaceChildren(list.length ? el("ol", { class: "history" }, list.map((c) => entry(app, c, fields))) : el("p", { class: "text-muted" }, t("history_none")));
  } catch (e) {
    node.replaceChildren(el("p", { class: "message message-error" }, errorText(e)));
  }
}

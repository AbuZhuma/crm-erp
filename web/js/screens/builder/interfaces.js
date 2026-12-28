// Interfaces of the core on an own table (docs/068). Declared, the table gets the
// interface's fields and «Сегодня», «День» and the plan calendar find it; taken back,
// the fields and data stay.

import * as api from "../../core/api.js";
import { el } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { confirmDialog, openDialog } from "../../ui/dialog.js";
import { Select } from "../../ui/select.js";
import { toast } from "../../ui/toast.js";

const CORE = "core.";

/** The fields a declaration makes: required ones the table does not have yet. */
function missing(c, iface) {
  const have = new Set(c.own.fields.flatMap((f) => [f.id, f.role].filter(Boolean)));
  return iface.fields.filter((f) => !f.optional && !have.has(f.id));
}

/** Fields of the table that may play a missing field of the interface: same type, no part yet. */
function candidates(c, need, ifaceIds) {
  return c.own.fields.filter((f) => f.type === need.type && !f.role && !ifaceIds.has(f.id));
}

/** Which of the table's fields play the missing ones (docs/078); `{}` when none could, null when cancelled. */
async function chooseRoles(c, iface) {
  const ids = new Set(iface.fields.map((f) => f.id));
  const open = missing(c, iface)
    .concat(iface.fields.filter((f) => f.optional && !c.own.fields.some((x) => x.id === f.id)))
    .filter((need) => candidates(c, need, ids).length);
  if (!open.length) return {};
  const picks = open.map((need) => ({
    need,
    select: new Select({ options: candidates(c, need, ids).map((f) => ({ id: f.id, label: title(f.title) })), value: null, label: title(need.title), empty: need.optional ? t("iface_role_none") : t("iface_role_new") }),
  }));
  const rows = picks.map((p) => el("div", { class: "field" }, el("span", { class: "field-label" }, title(p.need.title)), p.select.node));
  return openDialog({
    title: t("iface_roles_title", { iface: title(iface.title) }),
    body: el("div", { class: "form" }, el("p", { class: "text-muted" }, t("iface_roles_hint")), rows),
    actions: [
      { label: t("cancel") },
      {
        label: t("iface_declare"),
        primary: true,
        run: () => {
          const chosen = picks.filter((p) => p.select.value).map((p) => [p.need.id, p.select.value]);
          if (new Set(chosen.map(([, f]) => f)).size < chosen.length) return toast(t("iface_role_twice"), { kind: "error" }), false;
          return Object.fromEntries(chosen);
        },
      },
    ],
  }).then((r) => (r && typeof r === "object" ? r : null));
}

async function declare(b, c, iface) {
  const roles = await chooseRoles(c, iface);
  if (!roles) return;
  try {
    const next = await api.post(b.store.path(`/collections/${c.id}/interfaces`), { interface: iface.id, revision: c.revision, roles });
    b.store.putCollection(next);
    // New fields bring their rights: refreshed, the table shows and counts them.
    await b.store.refreshRights();
    toast(t("iface_declared", { iface: title(iface.title) }));
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

async function undeclare(b, c, iface) {
  const text = t("iface_undeclare_text", { iface: title(iface.title), name: c.name });
  if (!(await confirmDialog(t("iface_undeclare"), text, { confirm: t("iface_undeclare") }))) return;
  try {
    const next = await api.del(b.store.path(`/collections/${c.id}/interfaces/${encodeURIComponent(iface.id)}`), { revision: c.revision });
    b.store.putCollection(next);
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

/** An own table's interfaces in its properties, and those it may declare. */
export function interfaceList(b, c) {
  if (!c.own) return null;
  const all = (b.store.catalog.interfaces ?? []).filter((i) => i.id.startsWith(CORE));
  const declared = new Set(c.own.implements ?? []);
  const editable = !b.store.archived;
  const small = (label, run, ghost) => el("button", { type: "button", class: `btn btn-small${ghost ? " btn-ghost" : ""}`, disabled: !editable, onclick: run }, label);
  const line = (iface, button, hint) => el("li", { class: "props-process" }, title(iface.title), hint ? el("span", { class: "text-muted" }, hint) : null, button);
  const mine = all.filter((i) => declared.has(i.id));
  const free = all.filter((i) => !declared.has(i.id));
  const fieldsHint = (i) => {
    const m = missing(c, i);
    return m.length ? t("iface_adds", { fields: m.map((f) => title(f.title)).join(", ") }) : null;
  };
  return [
    el("h4", { class: "props-sub" }, t("ifaces")),
    mine.length ? el("ul", { class: "props-links" }, mine.map((i) => line(i, small(t("iface_undeclare"), () => undeclare(b, c, i), true)))) : el("p", { class: "text-muted" }, t("ifaces_none")),
    free.length ? el("details", { class: "props-more" }, el("summary", {}, t("iface_declare_more")), el("ul", { class: "props-links" }, free.map((i) => line(i, small(t("iface_declare"), () => declare(b, c, i)), fieldsHint(i))))) : null,
  ];
}

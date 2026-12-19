// Dialogs of the members screen: invite, set positions, remove (records go to someone),
// leave, hand the workspace over. Each is one command; the server checks the rights.

import * as api from "../../core/api.js";
import { el } from "../../core/dom.js";
import { t } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { confirmDialog, openDialog } from "../../ui/dialog.js";
import { Select } from "../../ui/select.js";
import { toast } from "../../ui/toast.js";
import { positionTree, roleName } from "./org.js";

const field = (label, control, hint = null) => el("label", { class: "field" }, el("span", { class: "field-label" }, label), control, hint ? el("span", { class: "field-hint" }, hint) : null);

/** Checkboxes for `options` (`{ id, label, depth? }`); `picked()` gives the checked IDs. */
export function checkList(label, options, selected = []) {
  const boxes = options.map((o) => ({ id: o.id, box: el("input", { type: "checkbox", class: "checkbox", checked: selected.includes(o.id) }) }));
  const node = el(
    "fieldset",
    { class: "field check-list" },
    el("legend", { class: "field-label" }, label),
    options.length ? options.map((o, i) => el("label", { class: `check-row depth-${Math.min(o.depth ?? 0, 4)}` }, boxes[i].box, el("span", {}, o.label))) : el("span", { class: "text-muted" }, t("nothing_found")),
  );
  return { node, picked: () => boxes.filter((b) => b.box.checked).map((b) => b.id) };
}

/** A choice of an active member, other than `except`. */
function memberSelect(org, value, except, label) {
  const options = [...org.members.values()].filter((m) => m.status === "active" && m.id !== except).map((m) => ({ id: m.id, label: m.user.username, hint: m.user.public_id }));
  return new Select({ options, value, label, allowClear: false });
}

/** Run `send`; a refusal stays in the dialog. */
const run = (error, send) => async () => {
  try {
    await send();
  } catch (e) {
    error.textContent = errorText(e);
    return false;
  }
};

export function inviteDialog(app, org, onDone) {
  const { store } = app;
  const user = el("input", { class: "input input-wide", autofocus: true, maxlength: "64", placeholder: t("invite_user_hint"), "aria-label": t("invite_user") });
  const positions = store.canWorkspace("members.manage") ? checkList(t("positions"), positionTree(org).map((p) => ({ id: p.id, label: p.name, depth: p.depth }))) : null;
  const roles = store.canWorkspace("access.manage") ? checkList(t("invite_roles"), [...org.roles.values()].filter((r) => !r.archived_at).map((r) => ({ id: r.id, label: roleName(org, r.id) }))) : null;
  const error = el("div", { class: "field-error", role: "alert" });
  return openDialog({
    title: t("invite"),
    body: el("div", { class: "form" }, field(t("invite_user"), user, t("invite_user_text")), positions?.node, roles?.node, error),
    actions: [
      { label: t("cancel") },
      {
        label: t("invite"),
        primary: true,
        run: run(error, async () => {
          if (!user.value.trim()) throw new Error(t("v_required"));
          const body = { user: user.value.trim() };
          if (positions) body.positions = positions.picked();
          if (roles) body.roles = roles.picked();
          const m = await api.post(store.path("/members"), body);
          toast(t("invited", { name: m.user.username }), { kind: "success" });
          onDone();
        }),
      },
    ],
  });
}

export function positionsDialog(app, org, member, onDone) {
  const list = checkList(t("positions"), positionTree(org).map((p) => ({ id: p.id, label: p.name, depth: p.depth })), member.positions);
  const error = el("div", { class: "field-error", role: "alert" });
  return openDialog({
    title: t("member_positions", { name: member.user.username }),
    body: el("div", { class: "form" }, list.node, error),
    actions: [{ label: t("cancel") }, { label: t("save"), primary: true, run: run(error, async () => (await api.patch(app.store.path(`/members/${member.id}`), { revision: member.revision, positions: list.picked() }), onDone())) }],
  });
}

export async function revokeInvitation(app, member, onDone) {
  if (!(await confirmDialog(t("invite_revoke"), t("invite_revoke_text", { name: member.user.username }), { confirm: t("invite_revoke"), danger: true }))) return;
  try {
    await api.post(app.store.path(`/members/${member.id}/revoke`), {});
    onDone();
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

export function removeDialog(app, org, member, onDone) {
  const to = memberSelect(org, app.store.mine.member_id, member.id, t("records_to"));
  const error = el("div", { class: "field-error", role: "alert" });
  return openDialog({
    title: t("member_remove"),
    body: el("div", { class: "form" }, el("p", {}, t("member_remove_text", { name: member.user.username })), field(t("records_to"), to.node), error),
    actions: [{ label: t("cancel") }, { label: t("member_remove"), primary: true, danger: true, run: run(error, async () => (await api.post(app.store.path(`/members/${member.id}/remove`), { records_to: to.value }), onDone())) }],
  });
}

export function leaveDialog(app, org) {
  const owner = [...org.members.values()].find((m) => m.owner);
  const to = memberSelect(org, owner?.id ?? null, app.store.mine.member_id, t("records_to"));
  const error = el("div", { class: "field-error", role: "alert" });
  return openDialog({
    title: t("leave"),
    body: el("div", { class: "form" }, el("p", {}, t("leave_text", { name: app.store.ws.name })), field(t("records_to"), to.node), error),
    actions: [
      { label: t("cancel") },
      {
        label: t("leave"),
        primary: true,
        danger: true,
        run: run(error, async () => {
          await api.post(app.store.path("/leave"), { records_to: to.value });
          location.href = "/";
        }),
      },
    ],
  });
}

export async function transferDialog(app, member, onDone) {
  const ok = await confirmDialog(t("transfer"), t("transfer_text", { name: member.user.username }), { confirm: t("transfer"), danger: true });
  if (!ok) return;
  try {
    app.store.ws = await api.post(app.store.path("/transfer"), { member: member.id });
    await app.store.refreshRights();
    toast(t("transferred", { name: member.user.username }), { kind: "success" });
    onDone();
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

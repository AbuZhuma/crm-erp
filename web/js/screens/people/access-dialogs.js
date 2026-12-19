// Adding a role assignment, a grant or a visibility rule: every choice from a list, no
// IDs typed by hand. The server checks the rest (an atom given on too narrow an object).

import * as api from "../../core/api.js";
import { el } from "../../core/dom.js";
import { t } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { openDialog } from "../../ui/dialog.js";
import { Select } from "../../ui/select.js";
import { atomLabel, atoms, positionTree, roleName, scopeOptions, subjectOptions } from "./org.js";

const field = (label, control) => el("div", { class: "field" }, el("span", { class: "field-label" }, label), control);

const EFFECTS = () => [
  { id: "allow", label: t("effect_allow") },
  { id: "deny", label: t("effect_deny") },
];

/** A dialog whose fields are Selects; `post(values)` sends it. */
function selectDialog(heading, parts, post) {
  const error = el("div", { class: "field-error", role: "alert" });
  return openDialog({
    title: heading,
    body: el("div", { class: "form" }, parts.map(([label, s]) => field(label, s.node ?? s)), error),
    actions: [
      { label: t("cancel") },
      {
        label: t("create"),
        primary: true,
        run: async () => {
          if (parts.some(([, s]) => s instanceof Select && !s.value)) return (error.textContent = t("v_required")), false;
          try {
            await post();
          } catch (e) {
            error.textContent = errorText(e);
            return false;
          }
        },
      },
    ],
  });
}

export function addAssignment(app, org, onDone) {
  const { store } = app;
  const role = new Select({ options: [...org.roles.values()].filter((r) => !r.archived_at).map((r) => ({ id: r.id, label: roleName(org, r.id) })), label: t("role"), allowClear: false });
  const subject = new Select({ options: subjectOptions(org), label: t("subject"), allowClear: false });
  const scope = new Select({ options: scopeOptions(store, "collection"), value: "workspace", label: t("scope"), allowClear: false });
  return selectDialog(t("assignment_new"), [[t("role"), role], [t("subject"), subject], [t("scope"), scope]], async () => {
    await api.post(store.path("/assignments"), { role: role.value, subject: subject.value, scope: scope.value });
    onDone();
  });
}

export function addGrant(app, org, onDone) {
  const { store } = app;
  const scopeSlot = el("div", {});
  let scope = null;
  const drawScope = (atomId) => {
    const narrowest = atoms(store).find((a) => a.id === atomId)?.narrowest ?? "workspace";
    scope = new Select({ options: scopeOptions(store, narrowest), value: "workspace", label: t("scope"), allowClear: false });
    scopeSlot.replaceChildren(scope.node);
  };
  const atom = new Select({ options: atoms(store).map((a) => ({ id: a.id, label: atomLabel(a.id), hint: a.id })), label: t("permission"), allowClear: false, onChange: drawScope });
  const subject = new Select({ options: subjectOptions(org), label: t("subject"), allowClear: false });
  const effect = new Select({ options: EFFECTS(), value: "allow", label: t("effect"), allowClear: false });
  drawScope(null);
  return selectDialog(t("grant_new"), [[t("subject"), subject], [t("permission"), atom], [t("scope"), scopeSlot], [t("effect"), effect]], async () => {
    await api.post(store.path("/grants"), { subject: subject.value, permission: atom.value, scope: scope.value, effect: effect.value });
    onDone();
  });
}

export function addRule(app, org, onDone) {
  const { store } = app;
  const tree = positionTree(org);
  const targets = [
    ...[...org.members.values()].filter((m) => m.status === "active").map((m) => ({ id: `member:${m.id}`, label: m.user.username, hint: m.user.public_id })),
    ...tree.map((p) => ({ id: `position:${p.id}`, label: `${"· ".repeat(p.depth)}${p.name}`, hint: t("position") })),
    ...tree.map((p) => ({ id: `subtree:${p.id}`, label: t("subtree_of", { name: p.name }), hint: t("subtree") })),
  ];
  const subject = new Select({ options: subjectOptions(org), label: t("rule_who"), allowClear: false });
  const target = new Select({ options: targets, label: t("rule_whom"), allowClear: false });
  const effect = new Select({ options: EFFECTS(), value: "allow", label: t("effect"), allowClear: false });
  return selectDialog(t("rule_new"), [[t("rule_who"), subject], [t("rule_whom"), target], [t("effect"), effect]], async () => {
    await api.post(store.path("/visibility"), { subject: subject.value, target: target.value, effect: effect.value });
    onDone();
  });
}

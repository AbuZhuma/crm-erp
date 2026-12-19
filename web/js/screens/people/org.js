// What the people and access screens share: members, positions and roles of the
// workspace (read once per screen and again after a change), and how subjects, scopes
// and atoms are named. IDs are never shown where a name exists.

import * as api from "../../core/api.js";
import { el } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { stepAtomLabel } from "../../core/processes.js";
import { actionAtomLabel, isActionAtom } from "../../core/actions.js";

/** Members, positions and roles, fresh from the server. */
export async function loadOrg(store) {
  const [members, positions, roles] = await Promise.all([api.get(store.path("/members")), api.get(store.path("/positions")), api.get(store.path("/roles"))]);
  return {
    members: new Map(members.map((m) => [m.id, m])),
    positions: new Map(positions.map((p) => [p.id, p])),
    roles: new Map(roles.map((r) => [r.id, r])),
  };
}

export const memberName = (org, id) => org.members.get(id)?.user.username ?? id?.slice(0, 8) ?? "";
export const positionName = (org, id) => org.positions.get(id)?.name ?? id?.slice(0, 8) ?? "";
export const roleName = (org, id) => {
  const r = org.roles.get(id);
  return r ? title(r.title) || r.name || r.id : id;
};

/** Live positions as a flat list in tree order, each with its depth. */
export function positionTree(org) {
  const live = [...org.positions.values()].filter((p) => !p.archived_at);
  const ids = new Set(live.map((p) => p.id));
  const out = [];
  const walk = (parent, depth) => {
    for (const p of live.filter((x) => (parent ? x.parent_id === parent : !x.parent_id || !ids.has(x.parent_id))).sort((a, b) => a.name.localeCompare(b.name))) {
      out.push({ ...p, depth });
      walk(p.id, depth + 1);
    }
  };
  walk(null, 0);
  return out;
}

/** `member:<id>`, `position:<id>` or `subtree:<position>` as words. */
export function subjectLabel(org, subject) {
  const [kind, id] = subject.split(/:(.*)/s);
  if (kind === "member") return memberName(org, id);
  if (kind === "position") return `${t("position")}: ${positionName(org, id)}`;
  if (kind === "subtree") return t("subtree_of", { name: positionName(org, id) });
  return subject;
}

/** `workspace`, `section:<id>`, `collection:<id>` or `field:<collection>:<field>`. */
export function scopeLabel(store, scope) {
  if (scope === "workspace") return t("scope_workspace");
  const [kind, id, field] = scope.split(":");
  if (kind === "section") return `${t("section")}: ${store.sections.get(id)?.name ?? id.slice(0, 8)}`;
  const coll = store.collections.get(id);
  const name = coll?.name ?? id.slice(0, 8);
  if (kind === "collection") return `${t("collection")}: ${name}`;
  const f = store.fieldsOf(id).find((x) => x.id === field);
  return `${t("field")}: ${name} · ${title(f?.title) || field}`;
}

/** Subjects one can give a role or a right to: active members, then positions. */
export function subjectOptions(org) {
  const members = [...org.members.values()].filter((m) => m.status === "active").map((m) => ({ id: `member:${m.id}`, label: m.user.username, hint: m.user.public_id }));
  const positions = positionTree(org).map((p) => ({ id: `position:${p.id}`, label: `${"· ".repeat(p.depth)}${p.name}`, hint: t("position") }));
  return [...members, ...positions];
}

const LEVELS = ["workspace", "section", "collection", "field"];

/**
 * Objects a right can be given on, no narrower than `narrowest` allows (an atom of
 * sections cannot be given on one collection). Fields are listed per collection.
 */
export function scopeOptions(store, narrowest = "field") {
  const depth = LEVELS.indexOf(narrowest);
  const out = [{ id: "workspace", label: t("scope_workspace") }];
  if (depth >= 1) for (const s of store.sections.values()) out.push({ id: `section:${s.id}`, label: `${t("section")}: ${s.name}` });
  if (depth >= 2) {
    for (const c of store.collections.values()) {
      out.push({ id: `collection:${c.id}`, label: `${t("collection")}: ${c.name}` });
      if (depth >= 3) for (const f of store.fieldsOf(c.id)) out.push({ id: `field:${c.id}:${f.id}`, label: `${t("field")}: ${c.name} · ${title(f.title)}` });
    }
  }
  return out;
}

/** Atoms of the platform from the catalog, `{ id, narrowest }`. */
export const atoms = (store) => store.catalog.permissions;
export const atomLabel = (id) => stepAtomLabel(id) ?? actionAtomLabel(id) ?? t(`atom_${id.replace(".", "_")}`);
/** Steps of processes have a group of their own among the rights. */
export const isStepAtom = (id) => id.startsWith("process.");
export { isActionAtom };
export const levelLabel = (level) => t(`level_${level}`);
export { LEVELS };

export const effectBadge = (effect) => el("span", { class: `badge badge-${effect === "deny" ? "deny" : "allow"}` }, effect === "deny" ? t("effect_deny") : t("effect_allow"));

/** A small table: `head` labels, `rows` arrays of cells; `empty` when there are none. */
export function table(head, rows, empty) {
  if (!rows.length) return el("p", { class: "text-muted" }, empty);
  return el("table", { class: "table people-table" }, el("thead", {}, el("tr", {}, head.map((h) => el("th", {}, h)))), el("tbody", {}, rows.map((r) => el("tr", {}, r.map((c) => el("td", c?.cls ? { class: c.cls } : {}, c?.node ?? c))))));
}

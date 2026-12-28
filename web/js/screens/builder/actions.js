// Actions in the builder (docs/023): attach one of the catalog to a table, binding its
// other tables, and detach it. Once attached, its button is in the table's head or in
// its records' panel for everyone with the right to press it.

import * as api from "../../core/api.js";
import { el } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { targetChoices } from "../../core/rules.js";
import { confirmDialog, openDialog } from "../../ui/dialog.js";
import { Select } from "../../ui/select.js";
import { toast } from "../../ui/toast.js";
import { detailTitle } from "./names.js";

/** The choice that makes a new empty table instead of binding one. */
const NEW_TABLE = "new:table";

/** What a target asks for, in words: "Таблица", or "Таблица: Занятие"; the key only tells two alike apart. */
export function targetLabel(store, tg, all) {
  const needs = [tg.requires].flat();
  const text = needs.includes("*") ? t("target_table") : t("target_table_of", { what: needs.map((r) => detailTitle(store, r)).join(", ") });
  const same = (x) => [x.requires].flat().join() === needs.join();
  return all.filter(same).length > 1 ? `${text} (${tg.key})` : text;
}

/** Chosen beforehand only when it cannot be another: one table of this section, or one at all. */
function presetOf(choices, sectionId) {
  const here = choices.filter((c) => c.section_id === sectionId);
  if (here.length === 1) return here[0].id;
  return !here.length && choices.length === 1 ? choices[0].id : null;
}

/**
 * The dialog binding the tables of an action or a widget: this section's tables first, then
 * the others with their section; a target taking any table may get a new empty one. Resolves
 * to `{ targets, made }` (`made`: the tables made here), or null.
 */
export function targetsDialog(b, def, { hint = t("action_targets_hint"), confirm = t("action_attach") } = {}) {
  const { store } = b;
  const all = [...store.collections.values()];
  const selects = def.targets.map((tg) => {
    const choices = targetChoices(all, b.id, tg.requires, (s, r) => store.fits(s, r));
    const where = (c) => (c.section_id === b.id ? t("target_this_section") : (store.sections.get(c.section_id)?.name ?? t("section_hidden")));
    const options = choices.map((c) => ({ id: c.id, label: c.name, hint: where(c) }));
    const fresh = [tg.requires].flat().includes("*");
    if (fresh) options.unshift({ id: NEW_TABLE, label: `+ ${t("collection_new")}`, hint: t("target_new_hint") });
    options.push(...readyOptions(b, tg.requires));
    const name = el("input", { class: "input input-wide", maxlength: "100", placeholder: t("collection_name_hint"), "aria-label": t("name"), hidden: true });
    const select = new Select({ options, value: presetOf(choices, b.id), label: targetLabel(store, tg, def.targets), allowClear: false, empty: options.length ? t("choose") : t("rule_target_none"), onChange: (v) => ((name.hidden = v !== NEW_TABLE), v === NEW_TABLE && name.focus()) });
    const node = el("label", { class: "field" }, el("span", { class: "field-label" }, targetLabel(store, tg, def.targets)), select.node, name);
    return { key: tg.key, select, name, node };
  });
  const error = el("p", { class: "field-error", role: "alert" });
  return openDialog({
    title: title(def.title),
    body: el("div", { class: "form" }, el("p", { class: "text-muted" }, hint), selects.map((s) => s.node), error),
    actions: [
      { label: t("cancel") },
      {
        label: confirm,
        primary: true,
        run: async () => {
          if (selects.some((s) => !s.select.value)) return (error.textContent = t("rule_targets_needed")), false;
          const blank = selects.find((s) => s.select.value === NEW_TABLE && !s.name.value.trim());
          if (blank) return (error.textContent = t("collection_empty_name")), blank.name.focus(), false;
          const targets = {};
          const made = [];
          try {
            for (const s of selects) {
              if (s.select.value !== NEW_TABLE) targets[s.key] = await tableFor(store, b.id, s.select.value, made);
              else {
                const c = await makeTable(store, b.id, s.name.value.trim());
                made.push(c);
                targets[s.key] = c.id;
              }
            }
          } catch (e) {
            return (error.textContent = errorText(e)), false;
          }
          return { targets, made };
        },
      },
    ],
  });
}

/** A name for a new table no other table of the section has: «Новая таблица», «Новая таблица 2»… */
export function freeName(store, sectionId, base) {
  const taken = new Set(store.collectionsIn(sectionId).map((c) => c.name));
  if (!taken.has(base)) return base;
  let n = 2;
  while (taken.has(`${base} ${n}`)) n += 1;
  return `${base} ${n}`;
}

/** A new table of the section from a ready table of a package, named after it. */
export async function makeReady(store, sectionId, schemaId) {
  const name = freeName(store, sectionId, title(store.schemaById(schemaId)?.title) || schemaId);
  const c = await api.post(store.path("/collections"), { section_id: sectionId, schema: schemaId, name });
  store.putCollection(c);
  await store.refreshRights();
  return c;
}

/** The choice making a new ready table of `schemaId` for a target. */
export const READY = "new:ready:";

/**
 * Choices of new ready tables for a target that asks for a kind of table: those the
 * section may take (the builder's palette says which), of the kind asked for.
 */
export function readyOptions(b, requires) {
  if ([requires].flat().includes("*")) return [];
  const { store } = b;
  const offered = Array.isArray(b.items) ? b.items.filter((i) => i.kind === "schema" && i.fits).map((i) => i.id) : [...store.schemas.keys()];
  return offered
    .filter((id) => store.fits(id, requires))
    .map((id) => ({ id: READY + id, label: t("target_new_ready", { name: title(store.schemaById(id)?.title) || id }), hint: t("target_new_ready_hint") }));
}

/** A target's chosen value as a table: a new ready one made first. `made` collects them. */
export async function tableFor(store, sectionId, value, made) {
  if (!value.startsWith(READY)) return value;
  const c = await makeReady(store, sectionId, value.slice(READY.length));
  made.push(c);
  return c.id;
}

/** A new empty table of the section, known to the store at once. */
export async function makeTable(store, sectionId, name) {
  const c = await api.post(store.path("/collections"), { section_id: sectionId, name });
  store.putCollection(c);
  await store.refreshRights();
  return c;
}

/** Attach an action to a collection; with other tables, they are chosen first. */
export async function attachAction(b, c, id) {
  const def = b.store.actionDefs.get(id);
  if (!def) return;
  const answer = def.targets.length ? await targetsDialog(b, def) : { targets: {} };
  if (!answer || typeof answer !== "object") return;
  await (await import("./place.js")).showMade(b, answer.made ?? []);
  try {
    const next = await api.post(b.store.path(`/collections/${c.id}/actions`), { action: id, targets: answer.targets, revision: c.revision });
    b.store.putCollection(next);
    await b.store.refreshRights();
    toast(t("action_attached", { action: title(def.title) }));
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

async function detachAction(b, c, def) {
  const text = t("action_detach_text", { action: title(def.title), name: c.name });
  if (!(await confirmDialog(t("action_detach"), text, { confirm: t("action_detach"), danger: true }))) return;
  try {
    const next = await api.del(b.store.path(`/collections/${c.id}/actions/${encodeURIComponent(def.id)}`), { revision: c.revision });
    b.store.putCollection(next);
    await b.store.refreshRights();
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

/** A collection's actions in its properties, and those of the catalog that fit it. */
export function actionsList(b, c) {
  const { store } = b;
  const attached = new Set((c.actions ?? []).map((a) => a.action));
  const fitting = [...store.actionDefs.values()].filter((d) => !attached.has(d.id) && store.fits(c.schema, d.requires));
  const line = (id, button) => {
    const def = store.actionDefs.get(id);
    const where = def ? el("span", { class: "text-muted" }, t(def.on === "record" ? "action_on_record" : "action_on_table")) : null;
    return el("li", { class: "props-process" }, def ? title(def.title) : id, where, button(def));
  };
  const small = (label, run, ghost) => el("button", { type: "button", class: `btn btn-small${ghost ? " btn-ghost" : ""}`, disabled: !run, onclick: run }, label);
  return [
    el("h4", { class: "props-sub" }, t("buttons")),
    attached.size
      ? el("ul", { class: "props-links" }, [...attached].map((id) => line(id, (def) => small(t("action_detach"), def && (() => detachAction(b, c, def)), true))))
      : el("p", { class: "text-muted" }, fitting.length ? t("actions_none") : t("actions_none_fit")),
    fitting.length ? el("ul", { class: "props-links" }, fitting.map((d) => line(d.id, () => small(t("action_attach"), () => attachAction(b, c, d.id))))) : null,
  ];
}

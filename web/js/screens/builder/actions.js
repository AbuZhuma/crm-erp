// Actions in the builder (docs/023): attach one of the catalog to a table, binding its
// other tables, and detach it. Once attached, its button is in the table's head or in
// its records' panel for everyone with the right to press it.

import * as api from "../../core/api.js";
import { el } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { defaultTargets, targetChoices } from "../../core/rules.js";
import { confirmDialog, openDialog } from "../../ui/dialog.js";
import { Select } from "../../ui/select.js";
import { toast } from "../../ui/toast.js";
import { detailTitle } from "./catalog.js";
import { wikiLink } from "./props.js";

/** The dialog binding the tables of an action or a widget; resolves to the targets, or null. */
export function targetsDialog(b, def, { hint = t("action_targets_hint"), confirm = t("action_attach") } = {}) {
  const { store } = b;
  const all = [...store.collections.values()];
  const selects = def.targets.map((tg) => {
    const choices = targetChoices(all, b.id, tg.requires, (s, r) => store.fits(s, r));
    const options = choices.map((c) => ({ id: c.id, label: c.name, hint: c.section_id === b.id ? title(store.schemaOf(c)?.title) : store.sections.get(c.section_id)?.name ?? t("section_hidden") }));
    const value = defaultTargets({ targets: [tg] }, { [tg.key]: choices })[tg.key];
    const select = new Select({ options, value, label: tg.key, allowClear: false, empty: t("rule_target_none") });
    const label = el("span", { class: "field-label" }, `${tg.key} · ${detailTitle(store, tg.requires)}`);
    return { key: tg.key, select, node: el("label", { class: "field" }, label, select.node) };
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
        run: () => {
          const targets = Object.fromEntries(selects.map((s) => [s.key, s.select.value]));
          if (Object.values(targets).some((v) => !v)) return (error.textContent = t("rule_targets_needed")), false;
          return { targets };
        },
      },
    ],
  });
}

/** Attach an action to a collection; with other tables, they are chosen first. */
export async function attachAction(b, c, id) {
  const def = b.store.actionDefs.get(id);
  if (!def) return;
  const answer = def.targets.length ? await targetsDialog(b, def) : { targets: {} };
  if (!answer || typeof answer !== "object") return;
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
    return el("li", { class: "props-process" }, wikiLink(id, def ? title(def.title) : id), where, button(def));
  };
  const small = (label, run, ghost) => el("button", { type: "button", class: `btn btn-small${ghost ? " btn-ghost" : ""}`, disabled: !run, onclick: run }, label);
  return [
    el("h4", { class: "props-sub" }, t("actions")),
    attached.size
      ? el("ul", { class: "props-links" }, [...attached].map((id) => line(id, (def) => small(t("action_detach"), def && (() => detachAction(b, c, def)), true))))
      : el("p", { class: "text-muted" }, fitting.length ? t("actions_none") : t("actions_none_fit")),
    fitting.length ? el("ul", { class: "props-links" }, fitting.map((d) => line(d.id, () => small(t("action_attach"), () => attachAction(b, c, d.id))))) : null,
  ];
}

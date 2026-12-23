// Sections: create, rename, move (dialog, drag and drop, up and down), archive.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { confirmDialog, openDialog } from "../ui/dialog.js";
import { Select } from "../ui/select.js";
import { toast } from "../ui/toast.js";
import { nameDialog } from "./workspace-dialogs.js";
import { createCollection } from "./collection-dialogs.js";

const label = (text, control) => el("label", { class: "field" }, el("span", { class: "field-label" }, text), control);

/** Read the sections again: a move renumbers the siblings. */
async function reload(app) {
  const { store } = app;
  const all = await api.get(store.path("/sections"));
  store.sections = new Map(all.filter((s) => !s.archived_at).map((s) => [s.id, s]));
  store.emit("sections");
}

/**
 * A new section: empty, or made from a template of the packages (its collections and
 * pages in one command). `template`: chosen beforehand (the builder's catalog).
 */
export async function createSection(app, parentId, { template = null } = {}) {
  const { store } = app;
  const templates = [...store.templates.values()].map((x) => ({ id: x.id, label: title(x.title), hint: x.id }));
  const name = el("input", { class: "input input-wide", maxlength: "100", "aria-label": t("name") });
  const error = el("div", { class: "field-error", role: "alert" });
  const hint = (id) => (name.placeholder = id ? templates.find((x) => x.id === id)?.label ?? "" : "");
  const pick = new Select({ options: templates, value: template, label: t("template"), empty: t("template_none"), onChange: hint });
  hint(template);
  const make = async () => {
    const typed = name.value.trim();
    if (!pick.value && !typed) return (error.textContent = t("v_required")), name.focus(), false;
    try {
      let s;
      if (pick.value) {
        const made = await api.post(store.path("/sections/from-template"), { template: pick.value, parent_id: parentId, ...(typed ? { name: typed } : {}) });
        s = made.section;
        made.collections.forEach((c) => store.collections.set(c.id, c));
        made.pages.forEach((p) => store.pages.set(p.id, p));
        (made.rules ?? []).forEach((r) => store.putRule(r));
      } else {
        s = await api.post(store.path("/sections"), { name: typed, parent_id: parentId });
      }
      store.putSection(s);
      await store.refreshRights();
      app.router.go(`/w/${store.ws.id}/s/${s.id}`);
    } catch (e) {
      error.textContent = errorText(e);
      return false;
    }
  };
  await openDialog({
    title: parentId ? t("section_new_sub") : t("section_new"),
    body: el("div", { class: "form" }, label(t("template"), pick.node), label(t("name"), name), error),
    actions: [{ label: t("cancel") }, { label: t("create"), primary: true, run: make }],
  });
}

async function update(app, id, change) {
  const { store } = app;
  const s = store.sections.get(id);
  try {
    store.putSection(await api.patch(store.path(`/sections/${id}`), { revision: s.revision, ...change }));
    if ("parent_id" in change || "position" in change) {
      await reload(app);
      await store.refreshRights();
    }
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

/** Drag and drop: `zone` is "before", "after" or "inside" the target section. */
export function moveSection(app, id, targetId, zone) {
  const { store } = app;
  const moved = store.sections.get(id);
  const target = store.sections.get(targetId);
  if (!moved || !target) return;
  if (zone === "inside") return update(app, id, { parent_id: targetId });
  const parent = target.parent_id ?? null;
  // The place among the siblings without the moved one, by their order now: the stored
  // positions may still be those from before the last move, until the list is read again.
  const siblings = store.childrenOf(parent).filter((s) => s.id !== id);
  const at = siblings.findIndex((s) => s.id === targetId) + (zone === "after" ? 1 : 0);
  return update(app, id, { parent_id: parent, position: at });
}

function step(app, id, by) {
  const { store } = app;
  const s = store.sections.get(id);
  const siblings = store.childrenOf(s.parent_id ?? null);
  const i = siblings.findIndex((x) => x.id === id);
  const other = siblings[i + by];
  if (other) update(app, id, { position: other.position });
}

async function moveDialog(app, id) {
  const { store } = app;
  const s = store.sections.get(id);
  // Not into itself or its own subsections.
  const inside = new Set([id]);
  for (let grew = true; grew; ) {
    grew = false;
    for (const x of store.sections.values()) if (x.parent_id && inside.has(x.parent_id) && !inside.has(x.id)) inside.add(x.id), (grew = true);
  }
  const options = [...store.sections.values()]
    .filter((x) => !inside.has(x.id) && store.canSection("section.configure", x.id))
    .map((x) => ({ id: x.id, label: x.name }));
  const parent = new Select({ options, value: s.parent_id ?? null, empty: t("section_top"), label: t("section_parent") });
  await openDialog({
    title: t("section_move"),
    body: el("label", { class: "field" }, el("span", { class: "field-label" }, t("section_parent")), parent.node),
    actions: [{ label: t("cancel") }, { label: t("move"), primary: true, run: () => update(app, id, { parent_id: parent.value }) }],
  });
}

async function archive(app, id) {
  const { store } = app;
  const s = store.sections.get(id);
  const ok = await confirmDialog(t("section_archive"), t("section_archive_text", { name: s.name }), { confirm: t("section_archive"), danger: true });
  if (!ok) return;
  try {
    await api.post(store.path(`/sections/${id}/archive`), {});
    await reload(app);
    if (location.pathname.includes(id)) app.router.go(`/w/${store.ws.id}`);
    toast(t("section_archived", { name: s.name }));
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

/** The "⋯" menu of a section in the tree. */
export function sectionMenu(app, id) {
  const { store } = app;
  const s = store.sections.get(id);
  return [
    { label: t("builder"), run: () => app.router.go(`/w/${store.ws.id}/s/${id}/build`) },
    { label: t("collection_new"), run: () => createCollection(app, id) },
    { label: t("section_new_sub"), run: () => createSection(app, id) },
    "-",
    { label: t("rename"), run: () => nameDialog(t("rename"), s.name, (name) => update(app, id, { name })) },
    { label: t("move_up"), run: () => step(app, id, -1) },
    { label: t("move_down"), run: () => step(app, id, 1) },
    { label: t("section_move"), run: () => moveDialog(app, id) },
    "-",
    { label: t("section_archive"), danger: true, run: () => archive(app, id) },
  ];
}

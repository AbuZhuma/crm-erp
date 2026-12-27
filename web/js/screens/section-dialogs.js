// Sections: create (also from a template dropped into the tree), rename, move (dialog,
// drag and drop, up and down), archive. Categories: top-level headings that hold only
// sections (docs/053).

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { confirmDialog, openDialog } from "../ui/dialog.js";
import { Select } from "../ui/select.js";
import { toast } from "../ui/toast.js";
import { nameDialog } from "./workspace-dialogs.js";
import { createCollection } from "./collection-dialogs.js";
import { knownRights } from "../market/api.js";
import { makeBuild } from "../market/make.js";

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
        s = keep(store, await api.post(store.path("/sections/from-template"), { template: pick.value, parent_id: parentId, ...(typed ? { name: typed } : {}) }));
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

/** A new category, last at the top. */
export function createCategory(app) {
  const { store } = app;
  return nameDialog(t("category_new"), "", async (name) => {
    store.putSection(await api.post(store.path("/sections"), { name, kind: "category" }));
    await store.refreshRights();
  });
}

/** What a template made, into the store at once; the section itself is returned. */
function keep(store, made) {
  made.collections.forEach((c) => store.collections.set(c.id, c));
  made.pages.forEach((p) => store.pages.set(p.id, p));
  (made.rules ?? []).forEach((r) => store.putRule(r));
  return made.section;
}

/** The place among the siblings for something put `zone` of `targetId`, by their order now. */
function placeBy(store, targetId, zone, without = null) {
  const target = store.sections.get(targetId);
  if (zone === "inside") return { parent_id: targetId };
  const parent = target.parent_id ?? null;
  // The stored positions may still be those from before the last move, until the list is
  // read again: the order of the siblings is what counts.
  const siblings = store.childrenOf(parent).filter((s) => s.id !== without);
  return { parent_id: parent, position: siblings.findIndex((s) => s.id === targetId) + (zone === "after" ? 1 : 0) };
}

/**
 * A section template dropped into the tree: the section is made right there, named as
 * the template; the person stays where they are and may open it from the notice.
 * `targetId` null puts it last at the top.
 */
export async function placeTemplate(app, template, targetId, zone) {
  const { store } = app;
  if (targetId && !store.sections.has(targetId)) return null;
  try {
    const at = targetId ? placeBy(store, targetId, zone) : { parent_id: null };
    const s = keep(store, await api.post(store.path("/sections/from-template"), { template, ...at }));
    store.putSection(s);
    await reload(app);
    await store.refreshRights();
    toast(t("section_made", { name: s.name }), { action: { label: t("section_open"), run: () => app.router.go(`/w/${store.ws.id}/s/${s.id}`) } });
    return s;
  } catch (e) {
    toast(errorText(e), { kind: "error" });
    return null;
  }
}

export const renameSection = (app, id, name) => update(app, id, { name });

/** Last among the top sections. */
export const moveToTop = (app, id) => update(app, id, { parent_id: null });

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
  return update(app, id, placeBy(store, targetId, zone, id));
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

export async function archiveSection(app, id) {
  const { store } = app;
  const s = store.sections.get(id);
  const cat = s.kind === "category";
  const what = cat ? "category_archive" : "section_archive";
  const ok = await confirmDialog(t(what), t(`${what}_text`, { name: s.name }), { confirm: t(what), danger: true });
  if (!ok) return;
  try {
    await api.post(store.path(`/sections/${id}/archive`), {});
    await reload(app);
    if (location.pathname.includes(id)) app.router.go(`/w/${store.ws.id}`);
    toast(t(cat ? "category_archived" : "section_archived", { name: s.name }));
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

/** The "⋯" menu of a section in the tree. */
export function sectionMenu(app, id) {
  const { store } = app;
  const s = store.sections.get(id);
  if (s.kind === "category") return categoryMenu(app, s);
  return [
    { label: t("builder"), run: () => app.router.go(`/w/${store.ws.id}/s/${id}/build`) },
    { label: t("collection_new"), run: () => createCollection(app, id) },
    { label: t("section_new_sub"), run: () => createSection(app, id) },
    "-",
    { label: t("rename"), run: () => nameDialog(t("rename"), s.name, (name) => update(app, id, { name })) },
    { label: t("move_up"), run: () => step(app, id, -1) },
    { label: t("move_down"), run: () => step(app, id, 1) },
    { label: t("section_move"), run: () => moveDialog(app, id) },
    knownRights()?.publisher ? { label: t("mk_make"), run: () => makeBuild({ from: { workspace: store.ws.id, section: id }, name: s.name }) } : null,
    "-",
    { label: t("section_archive"), danger: true, run: () => archiveSection(app, id) },
  ];
}

/** The "⋯" menu of a category: it holds sections and stands at the top. */
function categoryMenu(app, s) {
  return [
    { label: t("category_section_new"), run: () => createSection(app, s.id) },
    "-",
    { label: t("rename"), run: () => nameDialog(t("rename"), s.name, (name) => update(app, s.id, { name })) },
    { label: t("move_up"), run: () => step(app, s.id, -1) },
    { label: t("move_down"), run: () => step(app, s.id, 1) },
    "-",
    { label: t("category_archive"), danger: true, run: () => archiveSection(app, s.id) },
  ];
}

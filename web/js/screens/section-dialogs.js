// Sections: create (also from a build of the collection dropped into the tree), rename, move (dialog,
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
import * as market from "../market/api.js";
import { knownRights } from "../market/api.js";
import { author } from "../market/card.js";
import { makeBuild } from "../market/make.js";
import { addDataDialog } from "../market/data-install.js";

const label = (text, control) => el("label", { class: "field" }, el("span", { class: "field-label" }, text), control);

/** Read the sections again: a move renumbers the siblings. */
async function reload(app) {
  const { store } = app;
  const all = await api.get(store.path("/sections"));
  store.sections = new Map(all.filter((s) => !s.archived_at).map((s) => [s.id, s]));
  store.emit("sections");
}

/** After an install: what it made, read again; the sections that are new get their pages. */
async function installed(store) {
  const known = new Set(store.sections.keys());
  await Promise.all([store.reloadSections(), store.reloadCollections(), store.reloadRules()]);
  await Promise.all([...store.sections.keys()].filter((id) => !known.has(id)).map((id) => store.reloadPages(id)));
  await store.refreshRights();
}

/** A section build of the collection installed at `at` (`parent`, `position`); the new section is returned. */
async function install(store, build, at, name = "") {
  const done = await market.install(build, { workspace: store.ws.id, ...at, ...(name ? { name } : {}) });
  await installed(store);
  return store.sections.get(done.section) ?? null;
}

/**
 * A new section: empty, or a section build of the collection (docs/074). `build`: chosen
 * beforehand (the structure screen's list).
 */
export async function createSection(app, parentId, { build = null } = {}) {
  const { store } = app;
  const list = await market.sectionBuilds().catch(() => []);
  const builds = list.map((b) => ({ id: b.id, label: title(b.title), hint: author(b) }));
  const name = el("input", { class: "input input-wide", maxlength: "100", autofocus: true, "aria-label": t("name") });
  const error = el("div", { class: "field-error", role: "alert" });
  const hint = (id) => (name.placeholder = id ? builds.find((x) => x.id === id)?.label ?? "" : "");
  const pick = new Select({ options: builds, value: build, label: t("section_from_collection"), empty: t("section_new_empty"), onChange: hint });
  hint(build);
  const make = async () => {
    const typed = name.value.trim();
    if (!pick.value && !typed) return (error.textContent = t("v_required")), name.focus(), false;
    try {
      let s;
      if (pick.value) {
        s = await install(store, pick.value, parentId ? { parent: parentId } : {}, typed);
      } else {
        s = await api.post(store.path("/sections"), { name: typed, parent_id: parentId });
        store.putSection(s);
        await store.refreshRights();
      }
      if (s) app.router.go(`/w/${store.ws.id}/s/${s.id}`);
    } catch (e) {
      error.textContent = errorText(e);
      return false;
    }
  };
  const more = el("p", { class: "text-muted mk-hint" }, builds.length ? "" : `${t("section_collection_empty")} `, el("a", { href: "/market?kind=section" }, t("section_find_market")));
  await openDialog({
    title: parentId ? t("section_new_sub") : t("section_new"),
    body: el("div", { class: "form" }, label(t("name"), name), label(t("section_from_collection"), pick.node), more, error),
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
 * A section build of the collection dropped into the tree (docs/074): installed right
 * there; the person stays where they are and may open it from the notice. `targetId`
 * null puts it last at the top.
 */
export async function placeBuild(app, build, targetId, zone) {
  const { store } = app;
  if (targetId && !store.sections.has(targetId)) return null;
  try {
    const at = targetId ? placeBy(store, targetId, zone) : {};
    const s = await install(store, build, { parent: at.parent_id ?? undefined, position: at.position });
    if (s) toast(t("section_made", { name: s.name }), { action: { label: t("section_open"), run: () => app.router.go(`/w/${store.ws.id}/s/${s.id}`) } });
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
    { label: t("links"), run: () => app.router.go(`/w/${store.ws.id}/s/${id}/links`) },
    { label: t("collection_new"), run: () => createCollection(app, id) },
    { label: t("section_new_sub"), run: () => createSection(app, id) },
    "-",
    { label: t("rename"), run: () => nameDialog(t("rename"), s.name, (name) => update(app, id, { name })) },
    { label: t("move_up"), run: () => step(app, id, -1) },
    { label: t("move_down"), run: () => step(app, id, 1) },
    { label: t("section_move"), run: () => moveDialog(app, id) },
    { label: t("mk_add_data"), run: () => addDataDialog(store.ws.id, id) },
    knownRights()?.publisher ? { label: t("mk_make"), run: () => makeBuild({ from: { workspace: store.ws.id, section: id }, name: s.name }) } : null,
    knownRights()?.publisher ? { label: t("mk_make_data"), run: () => makeBuild({ from: { workspace: store.ws.id, section: id, data: true }, name: s.name, store }) } : null,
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

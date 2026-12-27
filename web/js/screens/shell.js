// The parts of the screen around the work area: the workspace switcher in the top bar
// and the section tree on the left, with its actions. Section templates dragged from the
// builder's palette or the structure screen are dropped into the tree too.

import { el, fill } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { openMenu, menuButton } from "../ui/menu.js";
import { Tree } from "../ui/tree.js";
import { icon } from "../ui/icon.js";
import { archiveWorkspace, copyWorkspace, deleteWorkspace, exportWorkspace, renameWorkspace } from "./workspace-dialogs.js";
import { createCategory, createSection, sectionMenu, moveSection, placeBuild } from "./section-dialogs.js";
import { knownRights } from "../market/api.js";
import { makeBuild } from "../market/make.js";

/** The workspace's own pages, folded under one heading so the sections have the room. */
const SETTINGS = [
  ["/people", "members", "people"],
  ["/positions", "positions", "position"],
  ["/roles", "roles", "role"],
  ["/access", "access", "lock"],
  ["/journal", "journal", "history"],
  ["/trash", "trash", "trash"],
];
const SETTINGS_OPEN = "ws-settings-open";

export class Shell {
  constructor(app) {
    this.app = app;
    const store = app.store;
    this.sidebar = document.getElementById("sidebar");
    this.tree = sectionTree(app, {
      label: t("sections"),
      rowExtra: (it) =>
        store.canSection("section.configure", it.id)
          ? [
              el("button", { type: "button", class: "btn btn-ghost btn-icon btn-small tree-add", title: t(subKey(it)), "aria-label": `${t(subKey(it))}: ${it.label}`, onclick: () => createSection(app, it.id) }, icon("plus")),
              menuButton(t("actions"), () => sectionMenu(app, it.id), "btn btn-ghost btn-icon tree-menu"),
            ]
          : null,
    });
    document.getElementById("ws-switch")?.addEventListener("click", (e) => openMenu(e.currentTarget, this.switcher()));
    // Redrawn on these changes, and by the app after every move to another address.
    for (const ev of ["sections", "mine"]) store.on(ev, () => this.render());
  }

  /** The section tree of the workspace, as `items` for a `Tree`. */
  items() {
    return sectionItems(this.app.store);
  }

  /** The current section from the address. */
  current() {
    return /\/s\/([^/?]+)/.exec(location.pathname)?.[1] ?? null;
  }

  render() {
    const { store } = this.app;
    const base = `/w/${store.ws.id}`;
    const items = this.items();
    this.tree.render(items, this.current());
    const canTop = store.canWorkspace("section.configure") && !store.archived;
    const made = [
      { label: t("section_new"), run: () => createSection(this.app, null) },
      { label: t("category_new"), run: () => createCategory(this.app) },
    ];
    const add = canTop ? menuButton(t("create"), () => made, "btn btn-ghost btn-icon btn-small", icon("plus")) : null;
    const whole = el("a", { class: "btn btn-ghost btn-icon btn-small", href: `${base}/structure`, title: t("structure_title"), "aria-label": t("structure_title") }, icon("folder"));
    fill(
      this.sidebar,
      el("div", { class: "sidebar-head" }, el("span", {}, t("sections")), el("span", { class: "sidebar-head-tools" }, whole, add)),
      items.length ? this.tree.node : el("p", { class: "sidebar-empty text-muted" }, t("no_sections")),
      this.settings(base),
    );
  }

  /** The folded group of the workspace's own pages; open while one of them is shown. */
  settings(base) {
    const here = (path) => location.pathname === `${base}${path}` || location.pathname.startsWith(`${base}${path}/`);
    const inside = SETTINGS.some(([path]) => here(path));
    // Remembered from the person's own clicks only, not from opening it for a page of it.
    const head = el("summary", { class: "sidebar-group-head", onclick: () => localStorage.setItem(SETTINGS_OPEN, group.open ? "0" : "1") }, icon("chevron-down", "sidebar-group-mark"), el("span", {}, t("ws_settings")));
    const group = el(
      "details",
      { class: "sidebar-group", open: inside || localStorage.getItem(SETTINGS_OPEN) === "1" },
      head,
      SETTINGS.map(([path, key, name]) =>
        el("a", { class: `sidebar-item${here(path) ? " is-active" : ""}`, href: `${base}${path}`, "aria-current": here(path) ? "page" : null }, icon(name), el("span", {}, t(key))),
      ),
    );
    return group;
  }

  switcher() {
    const { store } = this.app;
    const items = store.workspaces
      .filter((w) => !w.archived)
      .map((w) => ({ label: w.id === store.ws.id ? `✓ ${w.name}` : w.name, run: () => (location.href = `/w/${w.id}`) }));
    items.push("-", { label: t("all_workspaces"), run: () => (location.href = "/") });
    if (store.canWorkspace("workspace.configure")) items.push({ label: t("ws_rename"), run: () => renameWorkspace(this.app) });
    if (store.canWorkspace("workspace.export")) {
      items.push({ label: t("ws_export"), run: () => exportWorkspace(this.app) });
      if (!store.archived) items.push({ label: t("ws_copy"), run: () => copyWorkspace(this.app) });
      if (knownRights()?.publisher) items.push({ label: t("mk_make"), run: () => makeBuild({ from: { workspace: store.ws.id }, name: store.ws.name }) });
    }
    if (store.mine.owner && !store.archived) items.push({ label: t("ws_archive"), danger: true, run: () => archiveWorkspace(this.app) });
    if (store.mine.owner) items.push({ label: t("ws_delete"), danger: true, run: () => deleteWorkspace(this.app) });
    return items;
  }
}

/** The sections in tree order, as `{ id, parent, label, href }`. */
export function sectionItems(store) {
  const base = `/w/${store.ws.id}`;
  const items = [];
  const walk = (parent) => {
    for (const s of store.childrenOf(parent)) {
      items.push({ id: s.id, parent: parent ?? null, label: s.name, href: `${base}/s/${s.id}`, heading: s.kind === "category" });
      walk(s.id);
    }
  };
  walk(null);
  return items;
}

/** The "+" of a row: a subsection, or a section of the category. */
const subKey = (it) => (it.heading ? "category_section_new" : "section_new_sub");

/** May sections be made somewhere here: at the top, or inside a section one sets up. The server checks the place itself. */
function canPlace(store) {
  if (store.archived) return false;
  return store.canWorkspace("section.configure") || Object.values(store.mine.sections).some((atoms) => atoms.includes("section.configure"));
}

/** A tree of the sections: rows moved by drag and drop, section builds of the collection dropped in. */
export function sectionTree(app, opts) {
  const { store } = app;
  return new Tree({
    onMove: (id, target, zone) => moveSection(app, id, target, zone),
    onPlace: (p, target, zone) => placeBuild(app, p.item.id, target, zone),
    accepts: (p) => p.type === "tree" || (p.type === "palette" && p.item.kind === "build" && canPlace(store)),
    // A category stands at the top level only.
    fits: (p, target, zone) => p.type !== "tree" || store.sections.get(p.id)?.kind !== "category" || (zone !== "inside" && !target?.parent),
    canDrag: (it) => store.canSection("section.configure", it.id),
    ...opts,
  });
}

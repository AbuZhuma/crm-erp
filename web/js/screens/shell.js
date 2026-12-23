// The parts of the screen around the work area: the workspace switcher in the top bar
// and the section tree on the left, with its actions.

import { el, fill } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { openMenu, menuButton } from "../ui/menu.js";
import { Tree } from "../ui/tree.js";
import { icon } from "../ui/icon.js";
import { archiveWorkspace, renameWorkspace } from "./workspace-dialogs.js";
import { createSection, sectionMenu, moveSection } from "./section-dialogs.js";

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
    this.tree = new Tree({
      label: t("sections"),
      onMove: (id, target, zone) => moveSection(app, id, target, zone),
      canDrag: (it) => store.canSection("section.configure", it.id),
      rowExtra: (it) => (store.canSection("section.configure", it.id) ? menuButton(t("actions"), () => sectionMenu(app, it.id), "btn btn-ghost btn-icon tree-menu") : null),
    });
    document.getElementById("ws-switch")?.addEventListener("click", (e) => openMenu(e.currentTarget, this.switcher()));
    // Redrawn on these changes, and by the app after every move to another address.
    for (const ev of ["sections", "mine"]) store.on(ev, () => this.render());
  }

  /** The current section from the address. */
  current() {
    return /\/s\/([^/?]+)/.exec(location.pathname)?.[1] ?? null;
  }

  render() {
    const { store } = this.app;
    const base = `/w/${store.ws.id}`;
    const items = [];
    const walk = (parent) => {
      for (const s of store.childrenOf(parent)) {
        items.push({ id: s.id, parent: parent ?? null, label: s.name, href: `${base}/s/${s.id}` });
        walk(s.id);
      }
    };
    walk(null);
    this.tree.render(items, this.current());
    const canTop = store.canWorkspace("section.configure") && !store.archived;
    const add = canTop ? el("button", { type: "button", class: "btn btn-ghost btn-icon btn-small", title: t("section_new"), "aria-label": t("section_new"), onclick: () => createSection(this.app, null) }, icon("plus")) : null;
    fill(
      this.sidebar,
      el("div", { class: "sidebar-head" }, el("span", {}, t("sections")), add),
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
    if (store.mine.owner && !store.archived) items.push({ label: t("ws_archive"), danger: true, run: () => archiveWorkspace(this.app) });
    return items;
  }
}

// Roles (`/w/{ws}/roles`): sets of atoms that are given to members and positions. Roles of
// packages come from files and are only shown; own roles of the workspace are made here,
// atoms ticked by the level of object they can be given on.

import * as api from "../../core/api.js";
import { el, fill } from "../../core/dom.js";
import { t } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { confirmDialog } from "../../ui/dialog.js";
import { toast } from "../../ui/toast.js";
import { actionList } from "../../ui/action-list.js";
import { LEVELS, atomLabel, atoms, isActionAtom, isStepAtom, levelLabel, loadOrg, roleName } from "./org.js";
import { icon } from "../../ui/icon.js";

const NEW = "new";

export class RolesScreen {
  constructor(app, params, query) {
    this.app = app;
    this.list = el("nav", { class: "split-list", "aria-label": t("roles") });
    this.detail = el("section", { class: "split-detail" });
    fill(app.body, el("div", { class: "split" }, this.list, this.detail));
    this.update(query);
    this.load();
    // Changed by someone else: read again, unless a role is being edited here (saving
    // reads again anyway, and the revision tells whether it changed meanwhile).
    this.off = app.store.on("members", () => this.touched || this.load());
  }

  same() {
    return true;
  }

  update(query) {
    this.chosen = query?.get("r") ?? this.chosen ?? null;
    this.app.setTitle(t("roles"));
    this.draw();
  }

  get store() {
    return this.app.store;
  }

  can() {
    return this.store.canWorkspace("roles.manage") && !this.store.archived;
  }

  async load() {
    try {
      this.org = await loadOrg(this.store);
      this.error = null;
    } catch (e) {
      this.error = errorText(e);
    }
    this.draw();
  }

  choose(id) {
    this.chosen = id;
    this.app.router.setQuery({ r: id === NEW ? null : id });
    this.draw();
  }

  draw() {
    fill(this.app.actions, this.org && this.can() ? el("button", { type: "button", class: "btn btn-primary", onclick: () => this.choose(NEW) }, icon("plus"), t("role")) : null);
    if (this.error) return fill(this.list, el("p", { class: "message message-error" }, this.error));
    if (!this.org) return fill(this.list, el("p", { class: "text-muted" }, t("loading")));
    const roles = [...this.org.roles.values()];
    const item = (r) => el("li", {}, el("button", { type: "button", class: `split-item${r.id === this.chosen ? " is-selected" : ""}`, "aria-current": r.id === this.chosen ? "true" : null, onclick: () => this.choose(r.id) }, el("span", {}, roleName(this.org, r.id)), el("span", { class: "text-muted" }, String(r.permissions.length))));
    const group = (heading, list, empty) => el("section", { class: "split-group" }, el("h3", { class: "bs-title" }, heading), list.length ? el("ul", { class: "split-items" }, list.map(item)) : el("p", { class: "text-muted bs-empty" }, empty));
    const archived = roles.filter((r) => r.source === "workspace" && r.archived_at);
    fill(
      this.list,
      group(t("roles_own"), roles.filter((r) => r.source === "workspace" && !r.archived_at), t("roles_own_none")),
      group(t("roles_package"), roles.filter((r) => r.source === "package"), t("nothing_found")),
      archived.length ? el("details", { class: "split-archived" }, el("summary", {}, t("archived_n", { n: archived.length })), el("ul", { class: "split-items" }, archived.map((r) => el("li", { class: "split-archived-row" }, el("span", {}, r.name), this.can() ? el("button", { type: "button", class: "btn btn-small", onclick: () => this.send(() => api.post(this.store.path(`/roles/${r.id}/restore`), {})) }, t("restore")) : null)))) : null,
    );
    this.drawDetail();
  }

  async send(run, then = null) {
    try {
      const r = await run();
      await this.load();
      then?.(r);
      return r;
    } catch (e) {
      toast(errorText(e), { kind: "error" });
      return null;
    }
  }

  drawDetail() {
    this.touched = false;
    if (!this.org) return fill(this.detail);
    if (this.chosen === NEW && this.can()) return fill(this.detail, this.editor(null));
    const r = this.org.roles.get(this.chosen);
    if (!r || r.archived_at) return fill(this.detail, el("p", { class: "text-muted" }, t("role_choose")));
    if (r.source === "package" || !this.can()) {
      return fill(this.detail, el("h2", { class: "props-title" }, roleName(this.org, r.id)), el("p", { class: "text-muted" }, r.source === "package" ? t("role_from_package", { id: r.id }) : t("role_read_only")), atomGrid(this.store, r.permissions, true).node);
    }
    fill(this.detail, this.editor(r));
  }

  /** Name and atoms of an own role, or of a new one when `r` is null. */
  editor(r) {
    const name = el("input", { class: "input input-wide", value: r?.name ?? "", maxlength: "100", autofocus: true, "aria-label": t("name") });
    const grid = atomGrid(this.store, r?.permissions ?? [], false);
    const error = el("div", { class: "field-error", role: "alert" });
    const save = async () => {
      error.textContent = "";
      try {
        const body = { name: name.value.trim(), permissions: grid.picked() };
        const saved = r ? await api.patch(this.store.path(`/roles/${r.id}`), { revision: r.revision, ...body }) : await api.post(this.store.path("/roles"), body);
        await this.load();
        this.choose(saved.id);
        toast(t("saved"), { kind: "success" });
      } catch (e) {
        error.textContent = errorText(e);
      }
    };
    const archive = async () => {
      if (await confirmDialog(t("role_archive"), t("role_archive_text", { name: r.name }), { confirm: t("role_archive"), danger: true })) this.send(() => api.post(this.store.path(`/roles/${r.id}/archive`), {}), () => this.choose(null));
    };
    return el(
      "div",
      { class: "props", oninput: () => (this.touched = true), onchange: () => (this.touched = true) },
      el("h2", { class: "props-title" }, r ? r.name : t("role_new")),
      el("label", { class: "field" }, el("span", { class: "field-label" }, t("name")), name),
      grid.node,
      error,
      el("div", { class: "props-inline" }, el("button", { type: "button", class: "btn btn-primary", onclick: save }, r ? t("save") : t("create")), r ? null : el("button", { type: "button", class: "btn", onclick: () => this.choose(null) }, t("cancel"))),
      r ? actionList([{ label: t("role_archive"), danger: true, run: archive }]) : null,
    );
  }

  destroy() {
    this.off();
  }
}

/** Atoms as checkboxes in groups by level; `picked()` gives the ticked ones. */
export function atomGrid(store, selected, readOnly) {
  const boxes = [];
  // Steps and actions have long names: their groups take the whole width.
  const own = (a) => isStepAtom(a.id) || isActionAtom(a.id);
  const sets = [
    ...LEVELS.map((level) => [levelLabel(level), atoms(store).filter((a) => a.narrowest === level && !own(a)), ""]),
    [t("level_steps"), atoms(store).filter((a) => isStepAtom(a.id)), " atom-group-wide"],
    [t("level_actions"), atoms(store).filter((a) => isActionAtom(a.id)), " atom-group-wide"],
  ];
  const groups = sets.map(([label, list, wide]) => {
    if (!list.length) return null;
    return el(
      "fieldset",
      { class: `atom-group${wide}` },
      el("legend", { class: "field-label" }, label),
      list.map((a) => {
        const box = el("input", { type: "checkbox", class: "checkbox", checked: selected.includes(a.id), disabled: readOnly });
        boxes.push({ id: a.id, box });
        return el("label", { class: "check-row", title: a.id }, box, el("span", {}, atomLabel(a.id)), el("code", { class: "text-muted atom-id" }, a.id));
      }),
    );
  });
  return { node: el("div", { class: "atom-grid" }, groups), picked: () => boxes.filter((b) => b.box.checked).map((b) => b.id) };
}


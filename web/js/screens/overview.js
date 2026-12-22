// The workspace address without a section: open the first section, or, in an empty
// workspace, say what to do first — a section, or a ready workspace template (docs/023).

import * as api from "../core/api.js";
import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { confirmDialog } from "../ui/dialog.js";
import { toast } from "../ui/toast.js";
import { createSection } from "./section-dialogs.js";

/** Every section of the template in one command; then the first one opens. */
async function useTemplate(app, space) {
  const { store } = app;
  if (!(await confirmDialog(title(space.title), t("space_apply_text", { n: space.sections.length }), { confirm: t("space_apply") }))) return;
  try {
    const made = await api.post(store.path("/template"), { template: space.id });
    for (const m of made.sections) {
      m.collections.forEach((c) => store.collections.set(c.id, c));
      m.pages.forEach((p) => store.pages.set(p.id, p));
      (m.rules ?? []).forEach((r) => store.putRule(r));
    }
    await store.refreshRights();
    await store.reloadSections();
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

function templates(app) {
  const { store } = app;
  const spaces = store.catalog.spaces ?? [];
  if (!spaces.length || !store.canWorkspace("workspace.configure") || store.archived) return null;
  return el(
    "section",
    { class: "space-list" },
    el("h3", {}, t("space_or")),
    spaces.map((s) => el("div", { class: "space-item" }, el("div", {}, el("strong", {}, title(s.title)), el("p", { class: "text-muted" }, title(s.description))), el("button", { type: "button", class: "btn", onclick: () => useTemplate(app, s) }, t("space_apply")))),
  );
}

export class overviewScreen {
  constructor(app) {
    this.app = app;
    this.off = app.store.on("sections", () => this.update());
    this.update();
  }

  same() {
    return true;
  }

  update() {
    const { store } = this.app;
    const first = store.childrenOf(null)[0];
    // After the current screen change has finished, not inside it.
    if (first) return queueMicrotask(() => this.app.router.go(`/w/${store.ws.id}/s/${first.id}`, { replace: true }));
    this.app.setTitle(store.ws.name);
    const canCreate = store.canWorkspace("section.configure") && !store.archived;
    fill(
      this.app.body,
      el(
        "div",
        { class: "empty-state" },
        el("h2", {}, t("ws_empty")),
        el("p", { class: "text-muted" }, canCreate ? t("ws_empty_text") : t("ws_empty_reader")),
        canCreate ? el("button", { type: "button", class: "btn btn-primary", onclick: () => createSection(this.app, null) }, t("section_new")) : null,
        templates(this.app),
      ),
    );
  }

  destroy() {
    this.off();
  }
}

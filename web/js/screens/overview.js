// The workspace address without a section: open the first section, or, in an empty
// workspace, say what to do first.

import { el, fill } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { createSection } from "./section-dialogs.js";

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
      ),
    );
  }

  destroy() {
    this.off();
  }
}

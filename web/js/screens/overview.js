// The workspace address without a section: open the first section, or, in an empty
// workspace, say what to do first: a section, empty or from the collection (docs/074).

import { el, fill } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { createSection } from "./section-dialogs.js";
import { icon } from "../ui/icon.js";
import { emptyState } from "../ui/empty.js";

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
    const start = emptyState({
      icon: "folder",
      title: t("ws_empty"),
      text: canCreate ? t("ws_empty_text") : t("ws_empty_reader"),
      actions: [canCreate ? el("button", { type: "button", class: "btn btn-primary", onclick: () => createSection(this.app, null) }, icon("plus"), t("section_new")) : null],
    });
    fill(this.app.body, start);
  }

  destroy() {
    this.off();
  }
}

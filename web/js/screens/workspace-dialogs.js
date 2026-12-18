// Renaming and archiving the workspace.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { confirmDialog, openDialog } from "../ui/dialog.js";
import { toast } from "../ui/toast.js";

/** A dialog with one text field; `save(name)` returns false to stay open. */
export function nameDialog(title, value, save, label = t("name")) {
  const input = el("input", { class: "input input-wide", value, maxlength: "100", autofocus: true, "aria-label": label });
  const error = el("div", { class: "field-error", role: "alert" });
  return openDialog({
    title,
    body: el("label", { class: "field" }, el("span", { class: "field-label" }, label), input, error),
    actions: [
      { label: t("cancel") },
      {
        label: t("save"),
        primary: true,
        run: async () => {
          try {
            return await save(input.value.trim());
          } catch (e) {
            error.textContent = errorText(e);
            return false;
          }
        },
      },
    ],
  });
}

export async function renameWorkspace(app) {
  const { store } = app;
  await nameDialog(t("ws_rename"), store.ws.name, async (name) => {
    store.ws = await api.patch(store.path(), { name, revision: store.ws.revision });
    document.querySelector(".topbar-switch-name").textContent = store.ws.name;
  });
}

export async function archiveWorkspace(app) {
  const { store } = app;
  const ok = await confirmDialog(t("ws_archive"), t("ws_archive_text", { name: store.ws.name }), { confirm: t("ws_archive"), danger: true });
  if (!ok) return;
  try {
    await api.post(store.path("/archive"), {});
    location.href = "/";
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

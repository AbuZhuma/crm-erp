// Renaming, archiving, deleting, downloading and copying the workspace (docs/046, 060).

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

/** Delete for good (docs/060): the owner only, one confirmation, then home. */
export async function deleteWorkspace(app) {
  const { store } = app;
  const ok = await confirmDialog(t("ws_delete"), t("ws_delete_text", { name: store.ws.name }), { confirm: t("ws_delete_go"), danger: true });
  if (!ok) return;
  try {
    await api.del(store.path(), {});
    location.href = "/";
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

function filesBox() {
  const box = el("input", { type: "checkbox", class: "checkbox", checked: true });
  return { box, node: el("label", { class: "check-row" }, box, el("span", {}, t("ws_export_files"))) };
}

/** The whole workspace as a `.crm` file, with the files of records or without. */
export async function exportWorkspace(app) {
  const { store } = app;
  const files = filesBox();
  await openDialog({
    title: t("ws_export"),
    body: el("div", { class: "dialog-stack" }, el("p", { class: "text-muted" }, t("ws_export_text")), files.node),
    actions: [
      { label: t("cancel") },
      {
        label: t("ws_export_go"),
        primary: true,
        run: () => {
          const a = el("a", { href: `/api/v1${store.path(`/export?files=${files.box.checked}`)}`, download: "", hidden: true });
          document.body.append(a);
          a.click();
          a.remove();
        },
      },
    ],
  });
}

/** A copy of the workspace made on the server; it opens when ready. */
export async function copyWorkspace(app) {
  const { store } = app;
  const input = el("input", { class: "input input-wide", value: t("ws_copy_name", { name: store.ws.name }), maxlength: "100", "aria-label": t("name") });
  const files = filesBox();
  const error = el("div", { class: "field-error", role: "alert" });
  await openDialog({
    title: t("ws_copy"),
    body: el("div", { class: "dialog-stack" }, el("p", { class: "text-muted" }, t("ws_copy_text")), el("label", { class: "field" }, el("span", { class: "field-label" }, t("name")), input), files.node, error),
    actions: [
      { label: t("cancel") },
      {
        label: t("ws_copy_go"),
        primary: true,
        run: async () => {
          try {
            const made = await api.post(store.path("/copy"), { name: input.value.trim(), files: files.box.checked });
            location.href = `/w/${made.workspace.id}`;
          } catch (e) {
            error.textContent = errorText(e);
            return false;
          }
        },
      },
    ],
  });
}

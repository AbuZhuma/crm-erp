// Putting a data package in (docs/079): into a section of one's workspace with the
// package's form and its preview, or picked with its section when the section is
// installed. The server refuses tables that have records; the preview says so first.

import { el, fill } from "../core/dom.js";
import { get } from "../core/api.js";
import { t, title, language } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { openDialog } from "../ui/dialog.js";
import { Select } from "../ui/select.js";
import * as api from "./api.js";
import { dataForm } from "./data-form.js";
import { previewBox } from "./data-preview.js";

const field = (label, control) => el("label", { class: "field" }, el("span", { class: "field-label" }, label), control);

export const formCtx = () => ({ lang: language(), tz: Intl.DateTimeFormat().resolvedOptions().timeZone });

async function workspaces() {
  const list = await get("/workspaces");
  return (list.items ?? list).filter((w) => !w.archived_at).map((w) => ({ id: w.id, label: w.name }));
}

async function sectionsOf(ws) {
  const list = await get(`/workspaces/${ws}/sections`);
  return (list.items ?? list).filter((s) => !s.archived_at && s.kind !== "category").map((s) => ({ id: s.id, label: s.name }));
}

/** A package's form with its preview; `where()` gives `{ workspace, section }` to ask with. */
export function formWithPreview(build, where) {
  const box = previewBox(build.id, language());
  const form = dataForm(build.data?.plan?.form ?? [], formCtx(), () => refresh());
  const refresh = () => {
    const answers = form.answers();
    box.update(answers ? { answers, ...where() } : null);
  };
  return { node: el("div", { class: "dialog-stack" }, form.node, box.node), answers: form.answers, refresh, blocked: box.blocked };
}

/**
 * Install `build` (a data package, read with `api.build`); `at`: `{ workspace, section }`
 * when the place is known (the section's menu).
 */
export async function dataInstallDialog(build, at = null) {
  const error = el("p", { class: "message message-error", hidden: true });
  const fail = (e) => ((error.textContent = errorText(e)), (error.hidden = false), false);
  const body = el("div", { class: "dialog-stack" }, el("p", { class: "text-muted" }, t("mk_install_data_text")));
  let ws = null;
  let sec = null;
  const where = () => (at ? at : { workspace: ws?.value ?? undefined, section: sec?.value ?? undefined });
  const fw = formWithPreview(build, where);
  if (!at) {
    const secBox = el("div");
    const pickSection = async () => {
      fill(secBox);
      sec = null;
      if (!ws.value) return fw.refresh();
      sec = new Select({ options: await sectionsOf(ws.value), label: t("mk_section"), onChange: fw.refresh });
      secBox.append(field(t("mk_section"), sec.node), el("p", { class: "text-muted mk-hint" }, t("mk_data_section_hint")));
      fw.refresh();
    };
    ws = new Select({ options: await workspaces(), label: t("mk_workspace"), onChange: pickSection });
    body.append(field(t("mk_workspace"), ws.node), secBox);
  }
  body.append(fw.node, error);
  fw.refresh();
  const run = async () => {
    error.hidden = true;
    const place = where();
    if (!place.workspace) return fail({ message: t("mk_pick_workspace") });
    if (!place.section) return fail({ message: t("mk_pick_section") });
    const answers = fw.answers();
    if (!answers) return false;
    try {
      const done = await api.install(build.id, { ...place, answers });
      return `/w/${done.workspace}/s/${done.section}`;
    } catch (e) {
      return fail(e);
    }
  };
  const to = await openDialog({ title: t("mk_install_title", { name: title(build.title) }), body, wide: true, actions: [{ label: t("cancel") }, { label: t("mk_install"), primary: true, run }] });
  if (typeof to === "string") location.href = to;
}

/**
 * The packages of a section build to put in with it: a checkbox each, its form and
 * preview under it once checked. `workspace()` names the workspace chosen.
 */
export async function packagePicker(section, workspace) {
  const list = section.packages ?? [];
  if (!list.length) return null;
  const full = await Promise.all(list.map((p) => api.build(p.id)));
  const picked = full.map((b) => {
    const box = el("input", { type: "checkbox", class: "checkbox" });
    const fw = formWithPreview(b, () => ({ workspace: workspace() ?? undefined }));
    const more = el("div", { class: "mk-data-more", hidden: true }, fw.node);
    box.addEventListener("change", () => ((more.hidden = !box.checked), box.checked && fw.refresh()));
    const node = el("div", { class: "mk-data-pick" }, el("label", { class: "check-row" }, box, el("span", {}, title(b.title))), more);
    return { b, box, fw, node };
  });
  return {
    node: el("div", { class: "dialog-stack" }, el("h3", { class: "dialog-subtitle" }, t("mk_packages")), el("p", { class: "text-muted mk-hint" }, t("mk_packages_hint")), picked.map((p) => p.node)),
    refresh: () => picked.filter((p) => p.box.checked).forEach((p) => p.fw.refresh()),
    /** `[{ build, answers }]`, or null while an answer is wrong. */
    choices: () => {
      const out = [];
      for (const p of picked.filter((x) => x.box.checked)) {
        const answers = p.fw.answers();
        if (!answers) return null;
        out.push({ build: p.b.id, answers });
      }
      return out;
    },
  };
}

/** Packages that have their tables in `section` (the preview finds them), the person's collection first. */
async function fitting(at) {
  const [mine, market] = await Promise.all([api.collection().catch(() => []), api.builds([["kind", "data"]]).catch(() => [])]);
  const seen = new Set();
  const list = [...mine.filter((b) => b.kind === "data" && b.status !== "hidden"), ...market].filter((b) => !seen.has(b.id) && seen.add(b.id));
  const checked = await Promise.all(
    list.map(async (b) => {
      try {
        const r = await api.preview(b.id, at);
        return r.problems.some((p) => p.code === "no_table") ? null : b;
      } catch {
        return b;
      }
    }),
  );
  return checked.filter(Boolean);
}

/** «Add data» of a section's menu: a package for its tables, then its form. */
export async function addDataDialog(workspace, section) {
  const at = { workspace, section };
  const list = await fitting(at);
  if (!list.length) {
    await openDialog({ title: t("mk_add_data"), body: el("p", { class: "text-muted" }, t("mk_add_data_none")), actions: [{ label: t("close"), primary: true }] });
    return;
  }
  const pick = new Select({ options: list.map((b) => ({ id: b.id, label: title(b.title), hint: title(b.brief) })), value: list[0].id, allowClear: false, label: t("mk_add_data_pick") });
  const chosen = await openDialog({
    title: t("mk_add_data"),
    body: el("div", { class: "dialog-stack" }, el("p", { class: "text-muted" }, t("mk_add_data_text")), field(t("mk_add_data_pick"), pick.node)),
    actions: [{ label: t("cancel") }, { label: t("mk_add_data_go"), primary: true, run: () => pick.value }],
  });
  if (chosen) await dataInstallDialog(await api.build(chosen), at);
}

// Installing a build (docs/072): a space becomes a new workspace; a section goes into a
// workspace of one's own; blocks go onto a page, with one of one's tables for each table
// the blocks read. The server checks rights and fit; its refusal is shown in the dialog.

import { el, fill } from "../core/dom.js";
import { get } from "../core/api.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { openDialog } from "../ui/dialog.js";
import { Select } from "../ui/select.js";
import * as api from "./api.js";
import { dataInstallDialog, packagePicker } from "./data-install.js";

const field = (label, control) => el("label", { class: "field" }, el("span", { class: "field-label" }, label), control);

async function workspaces() {
  const list = await get("/workspaces");
  return (list.items ?? list).filter((w) => !w.archived_at).map((w) => ({ id: w.id, label: w.name }));
}

/** Pages of a workspace as options, labelled with their section. */
async function pagesOf(ws) {
  const secs = await get(`/workspaces/${ws}/sections`);
  const live = (secs.items ?? secs).filter((s) => !s.archived_at && s.kind !== "category");
  const lists = await Promise.all(live.map((s) => get(`/workspaces/${ws}/sections/${s.id}/pages`).then((p) => [s, p.items ?? p])));
  return lists.flatMap(([s, pages]) => pages.filter((p) => !p.archived_at).map((p) => ({ id: p.id, label: `${s.name} / ${p.name}`, section: s.id })));
}

/** Where to go after the install. */
function target(done) {
  if (done.page) return `/w/${done.workspace}/s/${done.section}?page=${done.page}`;
  if (done.section) return `/w/${done.workspace}/s/${done.section}`;
  return `/w/${done.workspace}`;
}

export async function installDialog(build) {
  if (build.kind === "data") return dataInstallDialog(build);
  const error = el("p", { class: "message message-error", hidden: true });
  const fail = (e) => {
    error.textContent = errorText(e);
    error.hidden = false;
    return false;
  };
  const body = el("div", { class: "dialog-stack" });
  const name = el("input", { class: "input input-wide", value: title(build.title), maxlength: "100" });
  let ws = null;
  let page = null;
  let packs = null;
  const picks = new Map();
  const slots = el("div", { class: "dialog-stack" });

  if (build.kind === "space") {
    body.append(el("p", { class: "text-muted" }, t("mk_install_space_text")), field(t("name"), name));
  } else {
    const options = await workspaces();
    const pageBox = el("div");
    const loadSlots = async () => {
      picks.clear();
      fill(slots);
      if (!page) return;
      try {
        for (const s of await api.fit(build.id, ws.value, page.value)) {
          const opts = s.tables.map((x) => ({ id: x.id, label: x.name }));
          const sel = new Select({ options: opts, value: opts.length === 1 ? opts[0].id : null, label: s.name, empty: opts.length ? t("choose") : t("mk_no_table") , disabled: !opts.length });
          picks.set(s.collection, sel);
          slots.append(field(t("mk_table_for", { name: s.name }), sel.node), el("p", { class: "text-muted mk-hint" }, s.in_section ? t("mk_table_in_section") : t("mk_table_anywhere")));
        }
      } catch (e) {
        fail(e);
      }
    };
    const loadPages = async () => {
      fill(pageBox);
      page = null;
      if (build.kind !== "blocks" || !ws.value) return;
      const opts = await pagesOf(ws.value);
      page = new Select({ options: opts, label: t("mk_page"), empty: opts.length ? t("choose") : t("mk_no_pages"), onChange: loadSlots });
      pageBox.append(field(t("mk_page"), page.node));
    };
    ws = new Select({ options, label: t("mk_workspace"), onChange: () => (loadPages(), packs?.refresh()) });
    body.append(el("p", { class: "text-muted" }, t(`mk_install_${build.kind}_text`)), field(t("mk_workspace"), ws.node));
    if (build.kind === "section") {
      packs = await packagePicker(build, () => ws.value);
      body.append(field(t("name"), name), packs?.node ?? null);
    } else body.append(pageBox, slots);
  }
  body.append(error);

  const run = async () => {
    error.hidden = true;
    const input = {};
    if (build.kind !== "blocks") input.name = name.value.trim();
    if (build.kind !== "space") {
      if (!ws?.value) return fail({ message: t("mk_pick_workspace") });
      input.workspace = ws.value;
    }
    if (packs) {
      const data = packs.choices();
      if (!data) return false;
      if (data.length) input.data = data;
    }
    if (build.kind === "blocks") {
      if (!page?.value) return fail({ message: t("mk_pick_page") });
      input.page = page.value;
      input.targets = Object.fromEntries([...picks].filter(([, s]) => s.value).map(([k, s]) => [k, s.value]));
    }
    try {
      return target(await api.install(build.id, input));
    } catch (e) {
      return fail(e);
    }
  };
  const where = await openDialog({
    title: t("mk_install_title", { name: title(build.title) }),
    body,
    wide: build.kind !== "space",
    actions: [{ label: t("cancel") }, { label: t("mk_install"), primary: true, run }],
  });
  if (typeof where === "string") location.href = where;
}

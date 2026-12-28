// A build's author (or an administrator) describes it, puts it in a direction, publishes
// the draft as the next version, hides it or deletes it (docs/072).

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { openDialog, confirmDialog } from "../ui/dialog.js";
import { Select } from "../ui/select.js";
import { toast } from "../ui/toast.js";
import * as api from "./api.js";
import { nextMonday } from "./data-form.js";

const field = (label, control) => el("label", { class: "field" }, el("span", { class: "field-label" }, label), control);

/** Title, description and direction; resolves to the build as saved, or null. */
export function aboutDialog(build, directions) {
  const input = (v, max) => el("input", { class: "input input-wide", value: v ?? "", maxlength: String(max) });
  const area = (v) => el("textarea", { class: "input input-wide mk-area", rows: "8", maxlength: "20000" }, v ?? "");
  const ru = input(build.title.ru, 120);
  const en = input(build.title.en, 120);
  const dru = area(build.description.ru);
  const den = area(build.description.en);
  const dir = new Select({ options: directions.map((d) => ({ id: d.id, label: title(d.title) })), value: build.category_id, label: t("mk_direction") });
  const error = el("p", { class: "message message-error", hidden: true });
  const body = el(
    "div",
    { class: "dialog-stack" },
    field(t("mk_title_ru"), ru),
    field(t("mk_title_en"), en),
    field(t("mk_direction"), dir.node),
    field(t("mk_description_ru"), dru),
    field(t("mk_description_en"), den),
    el("p", { class: "text-muted mk-hint" }, t("mk_description_hint")),
    error,
  );
  const save = async () => {
    try {
      return await api.about(build.id, {
        title: { ru: ru.value, en: en.value },
        description: { ru: dru.value, en: den.value },
        category: dir.value,
      });
    } catch (e) {
      error.textContent = errorText(e);
      error.hidden = false;
      return false;
    }
  };
  return openDialog({ title: t("mk_edit"), body, wide: true, actions: [{ label: t("cancel") }, { label: t("save"), primary: true, run: save }] });
}

/** A new package's plan to start from: the sample begins this week, nothing asked yet. */
const blankPlan = () => ({ start: nextMonday(new Date(Date.now() - 6 * 86400000)), segments: [{ from: 1, to: 1, mode: "start" }], form: [] });

/** The plan of a data package as JSON (docs/079), checked by the server when saved. */
function planDialog(build) {
  const area = el("textarea", { class: "input input-wide input-mono mk-area mk-plan", rows: "24", spellcheck: "false" }, JSON.stringify(build.data?.plan ?? blankPlan(), null, 2));
  const error = el("p", { class: "message message-error", hidden: true });
  const save = async () => {
    error.hidden = true;
    let body;
    try {
      body = JSON.parse(area.value);
    } catch {
      error.textContent = t("mk_plan_json");
      error.hidden = false;
      return false;
    }
    try {
      return await api.plan(build.id, body);
    } catch (e) {
      error.textContent = e.field ? `${errorText(e)} (${e.field})` : errorText(e);
      error.hidden = false;
      return false;
    }
  };
  const body = el("div", { class: "dialog-stack" }, el("p", { class: "text-muted mk-hint" }, t("mk_plan_hint")), area, error);
  return openDialog({ title: t("mk_plan"), body, wide: true, actions: [{ label: t("cancel") }, { label: t("save"), primary: true, run: save }] });
}

/** The author's panel on the build's page; `reload` draws the page again. */
export function authorPanel(build, directions, reload) {
  const act = (fn, done) => async () => {
    try {
      await fn();
      if (done) toast(done, { kind: "success" });
      reload();
    } catch (e) {
      toast(errorText(e), { kind: "error" });
    }
  };
  const next = build.version + 1;
  const actions = [
    el("button", { type: "button", class: "btn", onclick: async () => { if (await aboutDialog(build, directions)) reload(); } }, t("mk_edit")),
    build.kind === "data" ? el("button", { type: "button", class: "btn", onclick: async () => { if (await planDialog(build)) reload(); } }, t("mk_plan")) : null,
    build.draft_is_new ? el("button", { type: "button", class: "btn btn-primary", onclick: act(() => api.publish(build.id), t("mk_published", { n: next })) }, t("mk_publish", { n: next })) : null,
    build.status === "published" ? el("button", { type: "button", class: "btn", onclick: act(() => api.hide(build.id, true)) }, t("mk_hide")) : null,
    build.status === "hidden" ? el("button", { type: "button", class: "btn", onclick: act(() => api.hide(build.id, false)) }, t("mk_show")) : null,
    el("button", {
      type: "button",
      class: "btn btn-danger",
      onclick: async () => {
        if (!(await confirmDialog(t("mk_delete"), t("mk_delete_text"), { confirm: t("delete"), danger: true }))) return;
        try {
          await api.remove(build.id);
          location.href = "/market/mine";
        } catch (e) {
          toast(errorText(e), { kind: "error" });
        }
      },
    }, t("delete")),
  ];
  const versions = (build.versions ?? []).map((v) => el("li", {}, t("mk_version_line", { n: v.version, at: v.created_at.slice(0, 16).replace("T", " ") })));
  return el(
    "section",
    { class: "panel mk-author" },
    el("h2", { class: "panel-title" }, t("mk_author_panel")),
    el("p", {}, t(`mk_status_${build.status}`), build.version ? ` · ${t("mk_version", { n: build.version })}` : ""),
    el("p", { class: "text-muted mk-hint" }, t("mk_retake_hint")),
    el("div", { class: "props-actions" }, actions),
    versions.length ? el("ul", { class: "mk-versions" }, versions) : null,
  );
}

// «Make a build» from one's workspace, a section or blocks of a page (docs/072): a new
// draft, or the draft of one's build of the same kind taken again. The draft is then
// described and published on its page in the marketplace.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { openDialog } from "../ui/dialog.js";
import { Select } from "../ui/select.js";
import { toast } from "../ui/toast.js";
import * as api from "./api.js";
import { recordPicker } from "./make-data.js";

const field = (label, control) => el("label", { class: "field" }, el("span", { class: "field-label" }, label), control);

/** Checkboxes of a page's blocks, all on. */
function blockPicker(blocks, label) {
  const boxes = blocks.map((b, i) => el("input", { type: "checkbox", class: "checkbox", checked: true, value: String(i) }));
  const node = el("div", { class: "dialog-stack" }, blocks.map((b, i) => el("label", { class: "check-row" }, boxes[i], el("span", {}, label(b, i)))));
  return { node, picked: () => boxes.filter((x) => x.checked).map((x) => Number(x.value)) };
}

/**
 * `from` is what the API takes: `{ workspace, section? , page? }`; `name` the default
 * title; for a page, `blocks` and `blockLabel` let the person pick some. With
 * `from.data` the section's records make a data package; `store` lets the person add
 * records of the workspace's tables.
 */
export async function makeBuild({ from, name, blocks, blockLabel, store }) {
  const kind = from.data ? "data" : from.page ? "blocks" : from.section ? "section" : "space";
  const own = (await api.mine().catch(() => [])).filter((b) => b.kind === kind);
  const titleInput = el("input", { class: "input input-wide", value: name, maxlength: "120" });
  const target = new Select({
    options: [{ id: "", label: t("mk_make_new") }, ...own.map((b) => ({ id: b.id, label: t("mk_make_again", { name: title(b.title) }) }))],
    value: "",
    allowClear: false,
    label: t("mk_make_into"),
    onChange: () => (titleRow.hidden = Boolean(target.value)),
  });
  const titleRow = field(t("mk_title"), titleInput);
  const picker = blocks ? blockPicker(blocks, blockLabel) : null;
  const records = kind === "data" && store ? await recordPicker(store, from.section) : null;
  const error = el("p", { class: "message message-error", hidden: true });
  const body = el(
    "div",
    { class: "dialog-stack" },
    el("p", { class: "text-muted" }, t(`mk_make_${kind}_text`)),
    own.length ? field(t("mk_make_into"), target.node) : null,
    titleRow,
    picker ? field(t("mk_blocks"), picker.node) : null,
    records ? el("div", { class: "field" }, el("span", { class: "field-label" }, t("mk_make_records")), records.node) : null,
    error,
  );
  const run = async () => {
    const source = picker ? { ...from, blocks: picker.picked() } : records ? { ...from, records: records.picked() } : from;
    try {
      const b = target.value ? await api.retake(target.value, source) : await api.create({ from: source, title: { ru: titleInput.value, en: titleInput.value } });
      return b;
    } catch (e) {
      const list = e.details?.problems;
      error.textContent = errorText(e);
      if (Array.isArray(list)) error.append(el("ul", {}, list.slice(0, 8).map((p) => el("li", {}, `«${p.name || p.table}» → «${p.names}»`))));
      error.hidden = false;
      return false;
    }
  };
  const made = await openDialog({ title: t(kind === "data" ? "mk_make_data" : "mk_make"), body, actions: [{ label: t("cancel") }, { label: t("mk_make_go"), primary: true, run }] });
  if (made?.id) toast(t("mk_made"), { kind: "success", ms: 8000, action: { label: t("mk_open"), run: () => (location.href = `/market/b/${made.id}`) } });
}

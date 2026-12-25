// core.file (docs/034): files of a record. Shown as their names; in a card as links
// (a picture opens in our viewer, a PDF in the browser's own, in a tab). The editor,
// with uploads, comes in its own module the first time a form needs it.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { icon } from "../ui/icon.js";

const list = (v) => (Array.isArray(v) ? v : []);

/** The address of a file: to download, or with `inline` to view. */
export const fileUrl = (store, id, inline = false) => `/api/v1${store.path(`/files/${id}`)}${inline ? "?inline=1" : ""}`;

/** "182 KB", "1.2 MB", in the person's language. */
export function formatSize(bytes, lang) {
  const nf = (n, digits) => new Intl.NumberFormat(lang, { maximumFractionDigits: digits }).format(n);
  if (bytes < 1024) return `${nf(bytes, 0)} ${t("size_b")}`;
  if (bytes < 1024 * 1024) return `${nf(bytes / 1024, 0)} ${t("size_kb")}`;
  return `${nf(bytes / 1024 / 1024, 1)} ${t("size_mb")}`;
}

/** A picture in our viewer, with a download link. */
export async function viewImage(store, f) {
  const { openDialog } = await import("../ui/dialog.js");
  const body = el("div", { class: "file-viewer" }, el("img", { src: fileUrl(store, f.id, true), alt: f.name }));
  // Stays open: the person may still be looking at the picture.
  const download = () => (el("a", { href: fileUrl(store, f.id), download: f.name }).click(), false);
  openDialog({ title: f.name, body, wide: true, actions: [{ label: t("file_download"), run: download }, { label: t("close") }] });
}

/** One file as a link: a picture to the viewer, any other file to a tab of its own. */
export function fileLink(store, f) {
  const image = f.type.startsWith("image/");
  const attrs = image
    ? { href: fileUrl(store, f.id, true), class: "file-name", onclick: (e) => (e.preventDefault(), viewImage(store, f)) }
    : { href: fileUrl(store, f.id, true), class: "file-name", target: "_blank", rel: "noopener" };
  return el("a", attrs, f.name);
}

/** Files read-only: each a link with its size and a download link. */
export function fileList(store, files, lang, extra = () => null) {
  return el(
    "ul",
    { class: "file-list" },
    files.map((f) =>
      el(
        "li",
        { class: "file-item" },
        f.type.startsWith("image/") ? el("img", { class: "file-thumb", src: fileUrl(store, f.id, true), alt: "", loading: "lazy" }) : null,
        fileLink(store, f),
        el("span", { class: "file-size text-muted" }, formatSize(f.size, lang)),
        el("a", { class: "file-download", href: fileUrl(store, f.id), download: f.name, "aria-label": `${t("file_download")}: ${f.name}`, title: t("file_download") }, "↓"),
        extra(f),
      ),
    ),
  );
}

export default {
  format: (v) =>
    list(v)
      .map((f) => f.name)
      .join(", "),
  /** In a table: a paper clip and how many, the names on hover. */
  cell: (v) => el("span", { class: "file-cell", title: list(v).map((f) => f.name).join("\n") }, icon("clip"), String(list(v).length)),
  /** What the cell is as wide as, for fitting the column. */
  short: (v) => `## ${list(v).length}`,
  /** Read-only in a card: links rather than text. */
  view: (v, ctx) => (list(v).length ? fileList(ctx.store, list(v), ctx.lang) : null),
  editor(field, value, ctx) {
    let files = list(value);
    let real = null;
    const node = el("div", { class: "file-field" }, fileList(ctx.store, files, ctx.lang));
    import("./file-editor.js")
      .then(({ fileEditor }) => {
        real = fileEditor(field, files, ctx);
        node.replaceWith(real.node);
      })
      .catch(() => node.append(el("p", { class: "field-error" }, t("offline_not_kept"))));
    return {
      get node() {
        return real?.node ?? node;
      },
      get: () => (real ? real.get() : { value: files.length ? files : null }),
      set: (v) => (real ? real.set(v) : (files = list(v))),
      focus: () => (real ? real.focus() : node.focus()),
    };
  },
};

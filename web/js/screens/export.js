// A table as a file (docs/023, docs/032): what the person sees — the filters, the sort
// and the shown columns — as CSV or Excel, or a format of the place's view, such as "for
// Anki". The server builds the file and sends it as a download.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";

function download(path, params) {
  const q = new URLSearchParams(params).toString();
  const a = el("a", { href: `/api/v1${path}${q ? `?${q}` : ""}`, download: "", hidden: true });
  document.body.append(a);
  a.click();
  a.remove();
}

/** Menu items of a table view `cv`: CSV, Excel and the view's own format. */
export function exportItems(cv) {
  const { store } = cv;
  const path = store.path(`/collections/${cv.id}/export`);
  const known = (id) => id.startsWith("@") || cv.fields.some((f) => f.id === id);
  const columns = cv.state.columns.filter((c) => !c.hidden && known(c.id)).map((c) => c.id);
  const shown = [...cv.params(), ["columns", columns.join(",")]];
  const items = [
    { label: t("export_csv"), run: () => download(path, shown) },
    { label: t("export_xlsx"), run: () => download(path, [...shown, ["format", "xlsx"]]) },
  ];
  const format = cv.viewId ? store.views.get(cv.viewId)?.export : null;
  if (format) items.push({ label: t("export_as", { name: title(format.title) }), run: () => download(path, [...cv.params(), ["view", cv.viewId]]) });
  return items;
}

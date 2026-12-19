// Parts of the builder used now and then (the section's scheme, the form editor) are
// loaded the first time they are drawn, so the builder itself opens with less (docs/023).

import { el } from "../../core/dom.js";
import { t } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { toast } from "../../ui/toast.js";

const loaded = new Map();
const loading = new Set();

/**
 * Draw with a part's module: `draw(module)` if it is here; otherwise a short note, while
 * `load()` fetches it and the builder redraws.
 */
export function later(b, key, load, draw) {
  if (loaded.has(key)) return draw(loaded.get(key));
  if (!loading.has(key)) {
    loading.add(key);
    load()
      .then((m) => loaded.set(key, m))
      .catch((e) => toast(errorText(e), { kind: "error" }))
      .finally(() => (loading.delete(key), b.draw()));
  }
  return el("p", { class: "text-muted" }, t("loading"));
}

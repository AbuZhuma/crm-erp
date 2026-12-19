// How a change was made, when not by hand in the interface: through the API, by a rule
// acting for the member who turned it on (docs/021), or by a timed step.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";

/** A badge for the change's `via`, or null for a change made by hand. */
export function viaBadge(store, change) {
  if (change.via === "api") return el("span", { class: "badge" }, t("via_api"));
  if (change.via === "timer") return el("span", { class: "badge badge-auto" }, t("via_timer"));
  if (change.via === "rule") {
    const rule = title(store.ruleDefs.get(change.meta?.rule)?.title) || change.meta?.rule || "";
    return el("span", { class: "badge badge-auto", title: t("via_rule_hint") }, t("via_rule", { rule }));
  }
  return null;
}

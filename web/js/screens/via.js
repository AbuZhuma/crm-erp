// How a change was made, when not by hand in the interface: through the API, by a rule
// acting for the member who turned it on (docs/021), by a timed step, or by an action
// someone pressed (docs/023).

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";

/** A badge for the change's `via`, or null for a change made by hand. */
export function viaBadge(store, change) {
  // Attaching an action names it too, but is not made by it.
  if (change.meta?.action && !change.op?.startsWith("action_")) {
    const action = title(store.actionDefs.get(change.meta.action)?.title) || change.meta.action;
    return el("span", { class: "badge", title: t("via_action_hint") }, t("via_action", { action }));
  }
  if (change.via === "api") return el("span", { class: "badge" }, t("via_api"));
  if (change.via === "timer") return el("span", { class: "badge badge-auto" }, t("via_timer"));
  if (change.via === "rule") {
    const rule = title(store.ruleDefs.get(change.meta?.rule)?.title) || change.meta?.rule || "";
    return el("span", { class: "badge badge-auto", title: t("via_rule_hint") }, t("via_rule", { rule }));
  }
  return null;
}

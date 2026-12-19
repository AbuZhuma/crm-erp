// The connection mark in the top bar: online, connecting, offline. And what the app
// does when the server ends the connection for good.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { toast } from "../ui/toast.js";

/** The mark, placed before the top bar links; it follows the store's "live" event. */
export function liveStatus(store, live) {
  const text = el("span", { class: "live-text" });
  const node = el("span", { class: "live-status", role: "status" }, el("span", { class: "live-dot", "aria-hidden": "true" }), text);
  const draw = (state) => {
    node.className = `live-status live-${state}`;
    text.textContent = t(`live_${state}`);
    node.title = t(`live_${state}_hint`);
  };
  draw(live.state);
  store.on("live", draw);
  const bar = document.querySelector(".topbar");
  bar?.insertBefore(node, bar.querySelector(".topbar-links"));
  return node;
}

/** What happens when the server ends following: unsaved input is never thrown away. */
export function liveHooks(app) {
  const here = () => location.pathname + location.search;
  return {
    onGone: () => toast(t("live_gone"), { kind: "error", action: { label: t("live_to_home"), run: () => location.assign("/") } }),
    onSignedOut: () => toast(t("live_signed_out"), { kind: "error", action: { label: t("live_sign_in"), run: () => location.assign(`/auth/login?next=${encodeURIComponent(here())}`) } }),
    onReset: () => {
      if (!app.panel.dirty) return location.reload();
      toast(t("live_reset"), { kind: "error", action: { label: t("live_reload"), run: () => location.reload() } });
    },
  };
}

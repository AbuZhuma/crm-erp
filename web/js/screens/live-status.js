// The connection mark in the top bar (online, connecting, offline), with "Not sent: N"
// beside it when own changes wait on this device, and "New version · Update" when a
// newer build is ready. And what the app does when the server ends the connection.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { toast } from "../ui/toast.js";
import { confirmDialog } from "../ui/dialog.js";
import { openOutbox } from "./outbox-dialog.js";

function topBarPlace(node) {
  const bar = document.querySelector(".topbar");
  bar?.insertBefore(node, bar.querySelector(".topbar-links"));
}

/** The mark, placed before the top bar links; it follows the store's "live" event. */
export function liveStatus(app) {
  const { store, live } = app;
  const text = el("span", { class: "live-text" });
  const node = el("span", { class: "live-status", role: "status" }, el("span", { class: "live-dot", "aria-hidden": "true" }), text);
  const unsent = el("button", { type: "button", class: "live-unsent", hidden: true, onclick: () => openOutbox(app) });
  const draw = (state) => {
    node.className = `live-status live-${state}`;
    text.textContent = t(`live_${state}`);
    node.title = t(`live_${state}_hint`);
  };
  const count = () => {
    const items = app.outbox?.items ?? [];
    unsent.hidden = items.length === 0;
    unsent.classList.toggle("is-stuck", items.some((i) => i.state !== "queued"));
    unsent.textContent = t("unsent_n", { n: items.length });
    unsent.title = t("unsent_hint");
  };
  draw(live.state);
  count();
  store.on("live", draw);
  store.on("outbox", count);
  topBarPlace(el("span", { class: "live-area" }, node, unsent));
  return node;
}

/** A newer build is ready: offer it; `update()` switches and reloads. */
export function offerUpdate(update) {
  if (document.querySelector(".app-update")) return;
  topBarPlace(el("button", { type: "button", class: "app-update", title: t("app_update_hint"), onclick: update }, t("app_update")));
}

/** Signing out wipes this device; changes not sent yet would go with it, so ask first. */
export function guardSignOut(app) {
  const form = document.querySelector('form[action="/auth/logout"]');
  form?.addEventListener("submit", async (e) => {
    const n = app.outbox?.count ?? 0;
    if (!n) return;
    e.preventDefault();
    if (await confirmDialog(t("signout_unsent_title"), t("signout_unsent_text", { n }), { confirm: t("signout_anyway"), danger: true })) form.submit();
  });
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
    // A deploy restarts the server: after a reconnect, look for a new build.
    onOnline: () => app.worker?.check(),
  };
}

// Invitation links (docs/051): made with positions and roles, shown once, used once
// within 7 days. Open ones are listed under the invitations and can be revoked.

import * as api from "../../core/api.js";
import { el } from "../../core/dom.js";
import { t } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { formatDateTime } from "../../core/format.js";
import { confirmDialog, openDialog } from "../../ui/dialog.js";
import { toast } from "../../ui/toast.js";
import { checkList } from "./member-dialogs.js";
import { positionName, positionTree, roleName } from "./org.js";

/** Open links of the workspace; none for those who may not invite. */
export async function loadLinks(store) {
  if (!store.canWorkspace("members.invite")) return [];
  return api.get(store.path("/invite-links"));
}

export function linkDialog(app, org, onDone) {
  const { store } = app;
  const positions = store.canWorkspace("members.manage") ? checkList(t("positions"), positionTree(org).map((p) => ({ id: p.id, label: p.name, depth: p.depth }))) : null;
  const roles = store.canWorkspace("access.manage") ? checkList(t("invite_roles"), [...org.roles.values()].filter((r) => !r.archived_at).map((r) => ({ id: r.id, label: roleName(org, r.id) }))) : null;
  const error = el("div", { class: "field-error", role: "alert" });
  return openDialog({
    title: t("invite_link"),
    body: el("div", { class: "form" }, el("p", { class: "text-muted" }, t("invite_link_text")), positions?.node, roles?.node, error),
    actions: [
      { label: t("cancel") },
      {
        label: t("invite_link_make"),
        primary: true,
        run: async () => {
          const body = {};
          if (positions) body.positions = positions.picked();
          if (roles) body.roles = roles.picked();
          try {
            const link = await api.post(store.path("/invite-links"), body);
            onDone();
            showLink(link.url);
          } catch (e) {
            error.textContent = errorText(e);
            return false;
          }
        },
      },
    ],
  });
}

/** The address, this once: selected for copying by hand, or copied with the button. */
function showLink(url) {
  const input = el("input", { class: "input input-wide input-mono", readonly: true, value: url, "aria-label": t("invite_link"), onfocus: (e) => e.target.select() });
  const copy = () => {
    navigator.clipboard?.writeText(url).then(() => toast(t("copied"), { kind: "success" }));
    return false;
  };
  return openDialog({
    title: t("invite_link"),
    body: el("div", { class: "form" }, input, el("p", { class: "text-muted" }, t("invite_link_once"))),
    actions: [{ label: t("close") }, { label: t("invite_link_copy"), primary: true, run: copy }],
    onOpen: () => input.select(),
  });
}

/** Open links under the invitations, each with what it gives and until when. */
export function linksSection(app, org, links, onDone) {
  if (!links?.length) return null;
  const { lang, tz } = app.ctx;
  const gives = (l) => [...l.roles.map((r) => roleName(org, r)), ...l.positions.map((p) => positionName(org, p))].join(", ");
  const canRevoke = !app.store.archived;
  return el(
    "section",
    { class: "invite-links" },
    el("h2", { class: "panel-title" }, t("invite_links_open")),
    el(
      "ul",
      { class: "invite-link-list" },
      links.map((l) =>
        el(
          "li",
          { class: "invite-link-row" },
          el("span", {}, `${t("invite_link_until")} ${formatDateTime(l.expires_at, lang, tz)}`),
          el("span", { class: "text-muted" }, gives(l) || t("invite_link_no_rights")),
          canRevoke ? el("button", { type: "button", class: "btn btn-small btn-danger", onclick: () => revokeLink(app, l, onDone) }, t("invite_link_revoke")) : null,
        ),
      ),
    ),
  );
}

async function revokeLink(app, link, onDone) {
  if (!(await confirmDialog(t("invite_link_revoke"), t("invite_link_revoke_text"), { confirm: t("invite_link_revoke"), danger: true }))) return;
  try {
    await api.post(app.store.path(`/invite-links/${link.id}/revoke`), {});
    onDone();
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

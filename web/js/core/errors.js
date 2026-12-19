// A refusal from the API as one line for people, in the interface language. Known codes
// get our own text; anything else shows the server's message.

import { t } from "./i18n.js";

const KNOWN = {
  network: "err_network",
  revision_conflict: "err_conflict",
  locked: "err_locked",
  no_permission: "err_denied",
  read_only_token: "err_denied",
  not_found: "err_not_found",
  archived: "err_archived",
  limit_reached: "err_limit",
  invalid_name: "err_name",
  field_exists: "err_field_exists",
  field_has_data: "err_field_has_data",
  field_has_gaps: "err_field_has_gaps",
  field_managed: "err_field_managed",
  state_forbids_edit: "err_state_forbids_edit",
  transition_blocked: "err_step_blocked",
  wrong_state: "err_wrong_state",
  comment_required: "err_comment_required",
};

export function errorText(err) {
  const key = KNOWN[err?.code];
  if (key) return t(key, err.details ?? undefined);
  return err?.message || t("err_unknown");
}

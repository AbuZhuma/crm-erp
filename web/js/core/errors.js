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
  category_not_empty: "err_category_not_empty",
  invalid_name: "err_name",
  field_exists: "err_field_exists",
  field_has_data: "err_field_has_data",
  field_has_gaps: "err_field_has_gaps",
  option_in_use: "err_option_in_use",
  field_in_use: "err_field_in_use",
  not_own_table: "err_not_own_table",
  type_mismatch: "err_type_mismatch",
  field_managed: "err_field_managed",
  state_forbids_edit: "err_state_forbids_edit",
  transition_blocked: "err_step_blocked",
  wrong_state: "err_wrong_state",
  comment_required: "err_comment_required",
  rule_exists: "err_rule_exists",
  targets_mismatch: "err_targets_mismatch",
  target_does_not_fit: "err_target_does_not_fit",
  invalid_timezone: "err_invalid_timezone",
  member_gone: "err_member_gone",
  no_record: "err_no_record",
  not_in_target: "err_not_in_target",
  loop: "err_rule_loop",
  chain_too_long: "err_chain_too_long",
  action_blocked: "err_action_blocked",
  action_does_not_fit: "err_action_does_not_fit",
  already_attached: "err_already_attached",
  unknown_action: "err_unknown_action",
  wrong_target: "err_wrong_target",
  invalid_member: "err_invalid_member",
  member_not_found: "err_member_not_found",
  metric_does_not_fit: "err_metric_does_not_fit",
  invalid_metric: "err_invalid_metric",
  invalid_range: "err_invalid_range",
  invalid_block: "err_invalid_block",
  deleted: "record_in_trash",
  stale_revision: "err_conflict",
  stopwatch_running: "err_sw_running",
  no_session_table: "err_sw_no_table",
  invalid_duration: "err_sw_duration",
  not_on_day: "err_not_on_day",
  not_publisher: "err_not_publisher",
  names_outside: "err_names_outside",
  target_missing: "err_target_missing",
  no_category: "err_no_category",
  kind_differs: "err_kind_differs",
  not_published: "err_not_published",
};

export function errorText(err) {
  const key = KNOWN[err?.code];
  if (key) return t(key, err.details ?? undefined);
  return err?.message || t("err_unknown");
}

// core.member: a member of the workspace. Shown by name; a member who left keeps the
// value and is shown as such. The picker lists the members who are in the workspace;
// a filter can also say "me".

import { t } from "../core/i18n.js";
import { Select } from "../ui/select.js";

/** `me` is what filters say for "the one who looks". */
function name(store, id) {
  if (id === "me") return t("member_me");
  return store.members.has(id) ? store.memberName(id) : t("member_left");
}

export default {
  format: (v, field, ctx) => name(ctx.store, v),
  editor(field, value, ctx) {
    const { store } = ctx;
    const options = [...store.members.values()].map((m) => ({ id: m.id, label: m.username, hint: m.public_id }));
    if (ctx.filter) options.unshift({ id: "me", label: t("member_me") });
    const s = new Select({ options, value, label: ctx.label, allowClear: !field.required, onChange: () => ctx.onChange?.() });
    if (value && !store.members.has(value)) s.remember({ id: value, label: t("member_left") });
    return { node: s.node, get: () => ({ value: s.value }), set: (v) => s.set(v), focus: () => s.node.focus() };
  },
};

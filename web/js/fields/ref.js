// core.ref: a link to a record of a schema (or of one implementing an interface). The
// picker searches the collections that fit; a value shows the record's title, read once
// and cached.

import * as api from "../core/api.js";
import { t } from "../core/i18n.js";
import { Select } from "../ui/select.js";

const titles = new Map();

/** The title of a record, fetched once per page life. */
export function refTitle(store, id) {
  if (!titles.has(id)) {
    titles.set(
      id,
      api.get(store.path(`/records/${id}`)).then(
        (r) => {
          const f = store.titleField(r.collection_id);
          return (f && r.fields[f.id]) || id.slice(0, 8);
        },
        () => t("ref_hidden"),
      ),
    );
  }
  return titles.get(id);
}

async function search(store, field, q) {
  const out = [];
  for (const c of store.refTargets(field.target)) {
    if (!store.canCollection("records.read", c.id)) continue;
    const tf = store.titleField(c.id);
    const params = [["limit", "20"]];
    if (q && tf) params.push([`f.${tf.id}`, `contains:${q}`]);
    const page = await api.get(store.path(`/collections/${c.id}/records`), params);
    for (const r of page.items) {
      const label = (tf && r.fields[tf.id]) || r.id.slice(0, 8);
      titles.set(r.id, Promise.resolve(label));
      out.push({ id: r.id, label, hint: c.name });
    }
  }
  return out;
}

export default {
  format: (v) => v,
  /** Shown as text once the title arrives. */
  async: (v, ctx) => refTitle(ctx.store, v),
  editor(field, value, ctx) {
    const s = new Select({
      value,
      label: ctx.label,
      load: (q) => search(ctx.store, field, q),
      allowClear: !field.required,
      onChange: () => ctx.onChange?.(),
    });
    if (value) refTitle(ctx.store, value).then((label) => s.remember({ id: value, label }));
    return { node: s.node, get: () => ({ value: s.value }), set: (v) => s.set(v), focus: () => s.node.focus() };
  },
};

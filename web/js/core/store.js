// What the client knows about the open workspace: the boot data from the page, the
// package catalog, and changes made since. Screens read from here and listen for
// changes; they never keep their own copies of sections or collections.

import * as api from "./api.js";

export class Store {
  constructor(boot, catalog) {
    this.version = boot.version;
    this.lang = boot.lang;
    this.user = boot.user;
    this.ws = boot.workspace;
    this.workspaces = boot.workspaces;
    this.mine = boot.mine;
    this.first = boot.first;
    this.catalog = catalog;
    this.sections = new Map(boot.sections.map((s) => [s.id, s]));
    this.collections = new Map(boot.collections.map((c) => [c.id, c]));
    this.members = new Map(boot.members.map((m) => [m.id, m]));
    this.schemas = new Map(catalog.schemas.map((s) => [s.id, s]));
    this.types = new Map(catalog.field_types.map((t) => [t.id, t]));
    this.listeners = new Map();
  }

  /* Events: "sections", "collections", "mine", "workspace" ---------------- */

  on(event, fn) {
    if (!this.listeners.has(event)) this.listeners.set(event, new Set());
    this.listeners.get(event).add(fn);
    return () => this.listeners.get(event).delete(fn);
  }

  emit(event, data) {
    for (const fn of this.listeners.get(event) ?? []) fn(data);
  }

  path(rest = "") {
    return `/workspaces/${this.ws.id}${rest}`;
  }

  /* Rights ------------------------------------------------------------------ */

  canWorkspace(atom) {
    return this.mine.owner || this.mine.workspace.includes(atom);
  }

  canSection(atom, id) {
    return (this.mine.sections[id] ?? []).includes(atom);
  }

  canCollection(atom, id) {
    return (this.mine.collections[id]?.can ?? []).includes(atom);
  }

  get archived() {
    return Boolean(this.ws.archived_at);
  }

  /** Rights change with every section or collection made; read them again. */
  async refreshRights() {
    this.mine = await api.get(this.path("/access/mine"));
    this.emit("mine");
  }

  /* Sections ------------------------------------------------------------------ */

  /** Children of a section (or the top level), by position. Hidden parents count as top. */
  childrenOf(parentId) {
    const shown = (id) => this.sections.has(id);
    return [...this.sections.values()]
      .filter((s) => (parentId ? s.parent_id === parentId : !s.parent_id || !shown(s.parent_id)))
      .sort((a, b) => a.position - b.position);
  }

  putSection(s) {
    if (s.archived_at) this.sections.delete(s.id);
    else this.sections.set(s.id, s);
    this.emit("sections");
  }

  /* Collections ---------------------------------------------------------------- */

  collectionsIn(sectionId) {
    return [...this.collections.values()]
      .filter((c) => c.section_id === sectionId)
      .sort((a, b) => a.position - b.position);
  }

  putCollection(c) {
    if (c.archived_at) this.collections.delete(c.id);
    else this.collections.set(c.id, c);
    this.emit("collections", c);
  }

  schemaOf(collection) {
    return this.schemas.get(collection.schema);
  }

  /**
   * Fields of a collection the caller reads: schema fields, then user fields. Each has
   * `source` ("schema" or "extra"), `write` and `ops` (filter operations of its type).
   */
  fieldsOf(collectionId) {
    const c = this.collections.get(collectionId);
    if (!c) return [];
    const rights = this.mine.collections[collectionId]?.fields ?? {};
    const schema = this.schemaOf(c);
    const list = [
      ...(schema?.fields ?? []).map((f) => ({ ...f, source: "fields" })),
      ...c.fields.map((f) => ({ ...f, source: "extra" })),
    ];
    return list
      .filter((f) => rights[f.id])
      .map((f) => ({ ...f, write: rights[f.id] === "write", ops: this.types.get(f.type)?.ops ?? [] }));
  }

  /** The field a record is called by: the first required text field, else the first text. */
  titleField(collectionId) {
    const text = this.fieldsOf(collectionId).filter((f) => f.type === "core.text");
    return text.find((f) => f.required) ?? text[0] ?? null;
  }

  /** Collections a reference field may point to: of the target schema or implementing it. */
  refTargets(target) {
    return [...this.collections.values()].filter((c) => {
      const s = this.schemas.get(c.schema);
      return s && (s.id === target || s.implements.includes(target));
    });
  }

  /* People --------------------------------------------------------------------- */

  memberName(id) {
    return this.members.get(id)?.username ?? id?.slice(0, 8) ?? "";
  }
}

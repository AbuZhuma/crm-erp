// What the client knows about the open workspace: the boot data from the page, the
// package catalog, and changes made since. Screens read from here and listen for
// changes; they never keep their own copies of sections or collections.

import * as api from "./api.js";
import { processDef, rememberProcess, stateLets, useCatalog } from "./processes.js";
import { useActions } from "./actions.js";
import { ownSchema } from "./own-tables.js";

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
    this.pages = new Map(boot.pages.map((p) => [p.id, p]));
    this.forms = new Map(boot.forms.map((f) => [f.id, f]));
    this.members = new Map(boot.members.map((m) => [m.id, m]));
    this.schemas = new Map(catalog.schemas.map((s) => [s.id, s]));
    this.types = new Map(catalog.field_types.map((t) => [t.id, t]));
    this.views = new Map(catalog.views.map((v) => [v.id, v]));
    this.packageForms = new Map(catalog.forms.map((f) => [f.id, f]));
    this.templates = new Map(catalog.templates.map((t) => [t.id, t]));
    this.ruleDefs = new Map((catalog.rules ?? []).map((r) => [r.id, r]));
    this.actionDefs = useActions(catalog);
    /** Rules turned on in sections, read when a screen first asks (docs/021). */
    this.rules = null;
    useCatalog(catalog);
    for (const c of this.collections.values()) this.rememberOwn(c);
    this.listeners = new Map();
    /** Live edit locks seen in this workspace, by `entity:id` (docs/019). */
    this.locks = new Map();
  }

  /*
   * Events: "sections", "collections", "pages", "forms", "members", "mine", "workspace", "rules",
   * "record" and "record-gone" (with `info` when the change came in real time:
   * `{ live: true, op, actor }`), "live" (the connection's state).
   */

  on(event, fn) {
    if (!this.listeners.has(event)) this.listeners.set(event, new Set());
    this.listeners.get(event).add(fn);
    return () => this.listeners.get(event).delete(fn);
  }

  emit(event, data, info) {
    for (const fn of this.listeners.get(event) ?? []) fn(data, info);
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

  /** Own processes and actions (docs/058) live with their table; their definitions are
   * found by ID like those of the catalog. */
  rememberOwn(c) {
    for (const a of c.processes ?? []) if (a.def?.def) rememberProcess(a.def.def);
    for (const a of c.actions ?? []) if (a.def?.def) this.actionDefs.set(a.action, a.def.def);
  }

  putCollection(c) {
    this.rememberOwn(c);
    if (c.archived_at) this.collections.delete(c.id);
    else this.collections.set(c.id, c);
    this.emit("collections", c);
  }

  /** A collection's schema: of its package, or the structure of an own table (docs/056). */
  schemaOf(collection) {
    return collection.own ? ownSchema(collection) : this.schemas.get(collection.schema);
  }

  /** A schema by ID; an own table's while its collection is here. */
  schemaById(id) {
    const s = this.schemas.get(id);
    if (s) return s;
    const c = [...this.collections.values()].find((x) => x.schema === id);
    return c?.own ? ownSchema(c) : undefined;
  }

  /**
   * The field of a collection that answers an interface field (docs/068): the one with
   * its code, else the one taking it as its role.
   */
  fieldFor(collectionId, code) {
    const c = this.collections.get(collectionId);
    const fields = (c && this.schemaOf(c)?.fields) ?? [];
    return fields.find((f) => f.id === code) ?? fields.find((f) => f.role === code) ?? null;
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
      ...(schema?.fields ?? []).map((f) => ({ ...f, source: "fields", collection: collectionId })),
      ...c.fields.map((f) => ({ ...f, source: "extra", collection: collectionId })),
    ];
    // A state field is changed by steps only.
    const states = new Set(this.processesOf(collectionId).map((p) => p.field));
    return list
      .filter((f) => rights[f.id])
      .map((f) => ({ ...f, write: rights[f.id] === "write" && !(f.source === "fields" && states.has(f.id)), ops: this.types.get(f.type)?.ops ?? [] }));
  }

  /** Processes leading a collection's records (docs/021), as the catalog defines them. */
  processesOf(collectionId) {
    const c = this.collections.get(collectionId);
    return (c?.processes ?? []).map((a) => processDef(a.process)).filter(Boolean);
  }

  canStep(collectionId, atom) {
    return !this.archived && (this.mine.collections[collectionId]?.steps ?? []).includes(atom);
  }

  /** Actions attached to a collection (docs/023), as the catalog defines them. */
  actionsOf(collectionId) {
    const c = this.collections.get(collectionId);
    return (c?.actions ?? []).map((a) => this.actionDefs.get(a.action)).filter(Boolean);
  }

  canAction(collectionId, id) {
    return !this.archived && (this.mine.collections[collectionId]?.actions ?? []).includes(id);
  }

  /** May this field of this record be changed by hand, as its processes' states allow? */
  stateLets(collectionId, record, field) {
    return this.processesOf(collectionId).every((p) => stateLets(p, record?.fields?.[p.field], field.id, field.source));
  }

  /** The field a record is called by: the first required text field, else the first text. */
  titleField(collectionId) {
    const text = this.fieldsOf(collectionId).filter((f) => f.type === "core.text");
    return text.find((f) => f.required) ?? text[0] ?? null;
  }

  /** Collections a reference field may point to: of the target schema or implementing it. */
  refTargets(target) {
    return [...this.collections.values()].filter((c) => {
      const s = this.schemaOf(c);
      return s && (s.id === target || s.implements.includes(target));
    });
  }

  /** Does a collection of schema `schemaId` satisfy `target` (a schema or interface; `*` is any)? */
  fits(schemaId, target) {
    const s = this.schemaById(schemaId);
    return Boolean(s) && (target === "*" || s.id === target || s.implements.includes(target));
  }

  /* Pages and forms -------------------------------------------------------------- */

  pagesIn(sectionId) {
    return [...this.pages.values()]
      .filter((p) => p.section_id === sectionId)
      .sort((a, b) => a.position - b.position);
  }

  putPage(p) {
    if (p.archived_at) this.pages.delete(p.id);
    else this.pages.set(p.id, p);
    this.emit("pages", p);
  }

  /** Pages of a section again: a move renumbers the others. */
  async reloadPages(sectionId) {
    const all = await api.get(this.path(`/sections/${sectionId}/pages`));
    for (const p of [...this.pages.values()]) if (p.section_id === sectionId) this.pages.delete(p.id);
    for (const p of all) if (!p.archived_at) this.pages.set(p.id, p);
    this.emit("pages");
  }

  /** Own forms of a collection. */
  formsOf(collectionId) {
    return [...this.forms.values()].filter((f) => f.collection_id === collectionId);
  }

  putForm(f) {
    if (f.archived_at) this.forms.delete(f.id);
    else this.forms.set(f.id, f);
    this.emit("forms", f);
  }

  /**
   * Groups of a form: a package one or an own one by ID, or the groups a block keeps
   * (docs/070); null for "every field in order".
   */
  formGroups(form) {
    if (Array.isArray(form)) return form;
    return (this.packageForms.get(form) ?? this.forms.get(form))?.groups ?? null;
  }

  /** Own forms of a collection again, as the server has them. */
  async reloadForms(collectionId) {
    const all = await api.get(this.path(`/collections/${collectionId}/forms`));
    for (const f of this.formsOf(collectionId)) this.forms.delete(f.id);
    for (const f of all) if (!f.archived_at) this.forms.set(f.id, f);
    this.emit("forms");
  }

  /** Sections and collections again: a move or an archive also touches others. */
  async reloadSections() {
    const all = await api.get(this.path("/sections"));
    this.sections = new Map(all.filter((s) => !s.archived_at).map((s) => [s.id, s]));
    this.emit("sections");
  }

  async reloadCollections() {
    const all = await api.get(this.path("/collections"));
    this.collections = new Map(all.filter((c) => !c.archived_at).map((c) => [c.id, c]));
    for (const c of this.collections.values()) this.rememberOwn(c);
    this.emit("collections");
  }

  /* Rules ---------------------------------------------------------------------- */

  /** Rules of the sections this member sees; read once, then kept fresh by live changes. */
  async loadRules() {
    if (!this.rules) await this.reloadRules(true);
    return this.rules;
  }

  /** Read again, if some screen read them already; `force` reads in any case. */
  async reloadRules(force = false) {
    if (!this.rules && !force) return;
    const all = await api.get(this.path("/rules"));
    this.rules = new Map(all.map((r) => [r.id, r]));
    for (const r of all) this.rememberRule(r);
    this.emit("rules");
  }

  /** An own rule (docs/058) carries its definition. */
  rememberRule(r) {
    if (r.def?.def) this.ruleDefs.set(r.rule, r.def.def);
  }

  putRule(r) {
    this.rememberRule(r);
    if (!this.rules) return;
    this.rules.set(r.id, r);
    this.emit("rules", r);
  }

  rulesIn(sectionId) {
    return [...(this.rules?.values() ?? [])].filter((r) => r.section_id === sectionId);
  }

  /* Edit locks ------------------------------------------------------------------- */

  setLocks(list) {
    this.locks = new Map(list.map((l) => [`${l.entity}:${l.entity_id}`, l]));
    this.emit("locks");
  }

  /** A lock taken (`held`) or ended, as the server told. */
  noteLock(lock, held) {
    const key = `${lock.entity}:${lock.entity_id}`;
    if (held) this.locks.set(key, lock);
    else if (this.locks.get(key)?.id === lock.id) this.locks.delete(key);
    this.emit("locks", { lock, held });
  }

  /**
   * The lock someone else holds on this object, if any. Run-out locks are announced by
   * the server, so the client clock (which may be off) is never asked.
   */
  lockedByOther(entity, id) {
    const l = this.locks.get(`${entity}:${id}`);
    return l && l.holder !== this.mine.member_id ? l : null;
  }

  /* People --------------------------------------------------------------------- */

  async reloadMembers() {
    const all = await api.get(this.path("/members"));
    const active = all.filter((m) => m.status === "active");
    this.members = new Map(active.map((m) => [m.id, { id: m.id, public_id: m.user.public_id, username: m.user.username, owner: m.owner }]));
    this.emit("members");
  }

  async reloadWorkspace() {
    this.ws = await api.get(this.path(""));
    this.emit("workspace");
  }

  /** Rights as the server sent them; screens redraw only if they changed. */
  setMine(mine) {
    if (JSON.stringify(mine) === JSON.stringify(this.mine)) return;
    this.mine = mine;
    this.emit("mine");
  }

  memberName(id) {
    return this.members.get(id)?.username ?? id?.slice(0, 8) ?? "";
  }
}

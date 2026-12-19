// Changes that came in real time, put into the store. Records arrive whole, as the
// person sees them now, and go straight to the screens. Structure (sections, tables,
// pages, forms, people, rules) is read again: it changes rarely, and a move or an archive
// touches more than the one entry says.
//
// `sort` is pure, so it is tested with `node --test`; `apply` does the reading.

import { get, isOwn } from "./api.js";

const PEOPLE = new Set(["member", "position", "role", "assignment", "grant", "visibility_rule"]);

/**
 * What a `changes` message asks for. `pageSection(id)` finds the section of a known page.
 * Own changes of this tab were already applied when the server answered, so structure
 * is not read again for them; records still go through, the newer revision wins.
 */
export function sort(msg, pageSection = () => null) {
  const out = { records: [], lost: msg.lost ?? [], sections: false, collections: false, members: false, workspace: false, rules: false, pages: new Set(), pageIds: new Set(), forms: new Set() };
  const seen = new Set();
  for (const c of msg.items) {
    if (c.entity === "record") {
      const row = msg.records?.[c.entity_id];
      // Several entries about one record give one row, its state now; the first
      // entry tells whether it is new here.
      if (row && !seen.has(c.entity_id)) {
        seen.add(c.entity_id);
        out.records.push({ row, info: { live: true, op: c.op, actor: c.actor, own: isOwn(c.command_id) } });
      }
      continue;
    }
    if (isOwn(c.command_id)) continue;
    if (c.entity === "section") out.sections = true;
    else if (c.entity === "collection") out.collections = true;
    else if (c.entity === "workspace") out.workspace = true;
    else if (c.entity === "rule") out.rules = true;
    else if (c.entity === "form" && c.collection_id) out.forms.add(c.collection_id);
    else if (c.entity === "page") {
      const sec = pageSection(c.entity_id);
      if (sec) out.pages.add(sec);
      else out.pageIds.add(c.entity_id);
    } else if (PEOPLE.has(c.entity)) out.members = true;
  }
  return out;
}

/** Put a `changes` message into the store. Reading failures leave the old copy. */
export async function apply(store, msg) {
  const todo = sort(msg, (id) => store.pages.get(id)?.section_id ?? null);
  for (const { row, info } of todo.records) store.emit("record", row, info);
  for (const id of todo.lost) store.emit("record-gone", { id, collection_id: null }, { live: true, op: "lost" });
  const jobs = [];
  if (todo.sections) jobs.push(store.reloadSections());
  if (todo.collections) jobs.push(store.reloadCollections());
  if (todo.members) jobs.push(store.reloadMembers());
  if (todo.workspace) jobs.push(store.reloadWorkspace());
  if (todo.rules) jobs.push(store.reloadRules());
  for (const id of todo.forms) jobs.push(store.reloadForms(id));
  for (const sec of todo.pages) jobs.push(store.reloadPages(sec));
  for (const id of todo.pageIds) jobs.push(newPage(store, id));
  const done = await Promise.allSettled(jobs);
  for (const r of done) if (r.status === "rejected") console.warn("live: reading again failed", r.reason);
}

/** A page this tab did not know: find its section, then read the section's pages. */
async function newPage(store, id) {
  try {
    const p = await get(store.path(`/pages/${id}`));
    await store.reloadPages(p.section_id);
  } catch (e) {
    if (e.status !== 404) throw e;
  }
}

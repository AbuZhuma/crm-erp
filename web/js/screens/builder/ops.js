// What the builder changes: pages, their blocks and own forms. Each change is one command
// with the item's revision; the answer goes into the store, the screens follow it.

import * as api from "../../core/api.js";
import { t } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { toast } from "../../ui/toast.js";
import { moveItem } from "../../ui/drag-geometry.js";

/** Run a change; a refusal becomes a toast. Resolves to the result or null. */
async function attempt(run) {
  try {
    return await run();
  } catch (e) {
    toast(errorText(e), { kind: "error" });
    return null;
  }
}

export function createPage(store, sectionId, name, blocks = []) {
  return attempt(async () => {
    const p = await api.post(store.path(`/sections/${sectionId}/pages`), { name, blocks });
    store.putPage(p);
    return p;
  });
}

/** `change`: `{ name?, position?, blocks? }`. A move renumbers the others: read them again. */
export function updatePage(store, page, change) {
  return attempt(async () => {
    const p = await api.patch(store.path(`/pages/${page.id}`), { revision: page.revision, ...change });
    if ("position" in change) await store.reloadPages(page.section_id);
    else store.putPage(p);
    return p;
  });
}

export function archivePage(store, page) {
  return attempt(async () => {
    store.putPage(await api.post(store.path(`/pages/${page.id}/archive`), {}));
    toast(t("page_archived", { name: page.name }));
    return true;
  });
}

/** Replace block `n` of a page, or add it when `n` is past the end; `null` removes it. */
export function setBlock(store, page, n, block) {
  const blocks = [...page.blocks];
  if (block) blocks[n] = block;
  else blocks.splice(n, 1);
  return updatePage(store, page, { blocks });
}

/** Put `block` at place `at` of the page (the end when past it). */
export function insertBlock(store, page, at, block) {
  const blocks = [...page.blocks];
  blocks.splice(Math.min(at, blocks.length), 0, block);
  return updatePage(store, page, { blocks });
}

/** The block at `from` put at place `to` (counted before the move); the page itself when nothing moves. */
export function reorderBlocks(store, page, from, to) {
  const blocks = moveItem(page.blocks, from, to);
  if (blocks.every((blk, i) => blk === page.blocks[i])) return Promise.resolve(page);
  return updatePage(store, page, { blocks });
}

/** Block `n` to another page of the section, at place `at` there: both pages at once. */
export function moveBlockTo(store, page, n, target, at = null) {
  return attempt(async () => {
    const body = { revision: page.revision, to: target.id, to_revision: target.revision, ...(at === null ? {} : { at }) };
    const r = await api.post(store.path(`/pages/${page.id}/blocks/${n}/move`), body);
    store.putPage(r.from);
    store.putPage(r.to);
    return r;
  });
}

/** A new form of a collection: one group with every field, to start from. */
export function createForm(store, collId, name) {
  const fields = store.fieldsOf(collId).map((f) => f.id);
  return attempt(async () => {
    const f = await api.post(store.path(`/collections/${collId}/forms`), { name, groups: [{ title: t("form_main"), columns: 1, fields }] });
    store.putForm(f);
    return f;
  });
}

/** Save a form's name and groups; a refusal is thrown, the editor shows it at its place. */
export async function saveForm(store, form, change) {
  const f = await api.patch(store.path(`/forms/${form.id}`), { revision: form.revision, ...change });
  store.putForm(f);
  return f;
}

export function archiveForm(store, form) {
  return attempt(async () => {
    store.putForm(await api.post(store.path(`/forms/${form.id}/archive`), {}));
    toast(t("form_archived", { name: form.name }));
    return true;
  });
}

/** Attach a process of the catalog to a collection; its records get the first state. */
export function attachProcess(store, c, process) {
  return attempt(async () => {
    const next = await api.post(store.path(`/collections/${c.id}/processes`), { process, revision: c.revision });
    store.putCollection(next);
    await store.refreshRights();
    return next;
  });
}

/** Detach a process: the state field stays as it is, steps are no longer offered. */
export function detachProcess(store, c, process) {
  return attempt(async () => {
    const next = await api.del(store.path(`/collections/${c.id}/processes/${encodeURIComponent(process)}`), { revision: c.revision });
    store.putCollection(next);
    await store.refreshRights();
    return next;
  });
}

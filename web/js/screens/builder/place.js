// What lands where on the page canvas (docs/025, docs/085). «New table» makes an empty
// table and shows it as a block at once; a table of the section that no page shows goes
// back on one; a ready table of a package is made and shown the same way; a widget asks
// for its tables only when there is a choice. Blocks move within a page or to another
// one; a removed block can be brought back. A section shown as its draft page gets that
// page saved first.

import * as api from "../../core/api.js";
import { t, title } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { toast } from "../../ui/toast.js";
import { createCollection } from "../collection-dialogs.js";
import { makeTable } from "./actions.js";
import { createPage, insertBlock, moveBlockTo, reorderBlocks, setBlock } from "./ops.js";
import { isWidget, widgetOf } from "../../core/blocks.js";

/** Palette cards that become blocks of a page. */
export const BLOCK_KINDS = new Set(["new-table", "table", "schema", "widget"]);

/** Put a block at place `at` of `page` (the end by default); without a page, a new «Главная». */
export async function put(b, page, at, block) {
  const { store } = b;
  const now = page && store.pages.get(page.id);
  const end = now ? now.blocks.length : 0;
  const n = at === null || at === undefined ? end : Math.min(at, end);
  const p = now ? await insertBlock(store, now, n, block) : await createPage(store, b.id, t("page_main"), [block]);
  if (p) {
    b.pageId = p.id;
    b.select({ kind: "block", id: p.id, n });
  }
  return p;
}

/** A palette item dropped (or clicked) onto a page; `at` null is its end. */
export async function dropItem(b, item, page, at = null) {
  const target = await b.ensurePage(page);
  if (!target) return null;
  if (item.kind === "new-table") return addNewTable(b, target, at);
  if (item.kind === "table") return showTable(b, b.store.collections.get(item.id), target, at);
  if (item.kind === "schema") return addReadyTable(b, item, target, at);
  if (item.kind === "widget") return (await import("./widgets.js")).addWidget(b, item.id, target, at);
  return null;
}

/** A name for a new table no other table of the section has: «Новая таблица», «Новая таблица 2»… */
function freeName(store, sectionId, base) {
  const taken = new Set(store.collectionsIn(sectionId).map((c) => c.name));
  if (!taken.has(base)) return base;
  let n = 2;
  while (taken.has(`${base} ${n}`)) n += 1;
  return `${base} ${n}`;
}

/** An empty table, shown at once; its settings open with the name ready to be typed. */
async function addNewTable(b, page, at) {
  const { store } = b;
  try {
    const c = await makeTable(store, b.id, freeName(store, b.id, t("collection_new")));
    b.nameNext = c.id;
    return showTable(b, c, page, at);
  } catch (e) {
    toast(errorText(e), { kind: "error" });
    return null;
  }
}

/** A table of the section as a block of the page. */
function showTable(b, c, page, at) {
  const view = c && tableView(b.store, c);
  return view ? put(b, page, at, { view: view.id, collection: c.id }) : null;
}

/** A ready table of a package: made with its name and shown; with starting data to pick, asked first. */
async function addReadyTable(b, item, page, at) {
  const { app, store } = b;
  if (store.catalog.datasets.some((d) => d.schema === item.id)) {
    return createCollection(app, b.id, { schema: item.id, onMade: (c) => showTable(b, c, store.pages.get(page.id) ?? page, at) });
  }
  try {
    const name = freeName(store, b.id, title(store.schemaById(item.id)?.title) || item.id);
    const c = await api.post(store.path("/collections"), { section_id: b.id, schema: item.id, name });
    store.putCollection(c);
    await store.refreshRights();
    return showTable(b, c, store.pages.get(page.id) ?? page, at);
  } catch (e) {
    toast(errorText(e), { kind: "error" });
    return null;
  }
}

/** The view a new table is shown with: a table view of its own package first. */
export function tableView(store, c) {
  const pkg = c.schema.split(".")[0];
  const score = (v) => (v.view_kind === "core.table" ? 0 : 2) + (v.id.startsWith(`${pkg}.`) ? 0 : 1);
  return [...store.views.values()].filter((v) => store.fits(c.schema, v.requires)).sort((x, y) => score(x) - score(y))[0] ?? null;
}

/** A block of `fromId` dropped at place `at` of `page`: moved within it, or over to it. */
export async function dropBlock(b, fromId, n, page, at) {
  const { store } = b;
  if (fromId === "draft") {
    const made = await b.ensurePage();
    if (!made) return;
    fromId = made.id;
    page = made;
  }
  const from = store.pages.get(fromId);
  const to = store.pages.get(page.id);
  if (!from || !to) return;
  if (from.id === to.id) {
    const p = await reorderBlocks(store, from, n, at);
    if (p) b.select({ kind: "block", id: p.id, n: at > n ? at - 1 : at });
    return;
  }
  const r = await moveBlockTo(store, from, n, to, at);
  if (r) {
    b.pageId = to.id;
    b.select({ kind: "block", id: to.id, n: Math.min(at ?? Infinity, r.to.blocks.length - 1) });
    toast(t("block_moved", { name: to.name }));
  }
}

/** A copy of block `n` right after it. */
export async function copyBlock(b, page, n) {
  const target = await b.ensurePage(page);
  return target && put(b, target, n + 1, structuredClone(target.blocks[n]));
}

/** Take block `n` off its page; for ten seconds it can be brought back to its place. */
export async function removeBlock(b, page, n) {
  const { store } = b;
  const now = await b.ensurePage(page);
  const block = now?.blocks[n];
  if (!block) return;
  const p = await setBlock(store, now, n, null);
  if (!p) return;
  b.select({ kind: "page", id: p.id });
  const name = isWidget(block) ? title(widgetOf(store, block)?.title) || block.widget || "" : store.collections.get(block.collection)?.name ?? "";
  toast(t("block_removed", { name }), { ms: 10000, action: { label: t("block_back"), run: () => put(b, store.pages.get(p.id), n, block) } });
}

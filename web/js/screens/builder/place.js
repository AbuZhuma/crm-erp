// What lands where on the page canvas (docs/025). A view from the palette becomes a table
// block over a table of the section, a schema first makes the table, a widget asks for
// its tables only when there is a choice, a form goes onto the table block it fits.
// Blocks move within a page or to another one; a removed block can be brought back.

import { t, title } from "../../core/i18n.js";
import { toast } from "../../ui/toast.js";
import { createCollection } from "../collection-dialogs.js";
import { createPage, insertBlock, moveBlockTo, reorderBlocks, setBlock } from "./ops.js";
import { isWidget, widgetOf } from "../../core/blocks.js";

/** Palette cards that become blocks of a page. */
export const BLOCK_KINDS = new Set(["view", "schema", "widget"]);

/** Put a block at place `at` of `page` (the end by default); without a page, the section's first. */
export async function put(b, page, at, block) {
  const { store } = b;
  const now = page && store.pages.get(page.id);
  const end = now ? now.blocks.length : 0;
  const n = at === null || at === undefined ? end : Math.min(at, end);
  const p = now ? await insertBlock(store, now, n, block) : await createPage(store, b.id, t("page_main"), [block]);
  if (p) b.select({ kind: "block", id: p.id, n });
  return p;
}

/** A palette item dropped (or clicked) onto a page; `at` null is its end. */
export async function dropItem(b, item, page, at = null) {
  if (item.kind === "view") return addView(b, item, page, at);
  if (item.kind === "schema") return addTable(b, item, page, at);
  if (item.kind === "widget") return (await import("./widgets.js")).addWidget(b, item.id, page, at);
  return null;
}

async function addView(b, item, page, at) {
  const collId = item.collections.length === 1 ? item.collections[0] : await b.pickCollection(item.collections);
  return collId ? put(b, page, at, { view: item.id, collection: collId }) : null;
}

/** A schema makes the table first (its name asked as always), then shows it as a table. */
function addTable(b, item, page, at) {
  const { app, store } = b;
  return createCollection(app, b.id, {
    schema: item.id,
    onMade: (c) => {
      const view = tableView(store, c);
      if (view) put(b, page, at, { view: view.id, collection: c.id });
      else b.select({ kind: "collection", id: c.id });
    },
  });
}

/** The view a new table is shown with: a table view of its own package first. */
export function tableView(store, c) {
  const pkg = c.schema.split(".")[0];
  const score = (v) => (v.view_kind === "core.table" ? 0 : 2) + (v.id.startsWith(`${pkg}.`) ? 0 : 1);
  return [...store.views.values()].filter((v) => store.fits(c.schema, v.requires)).sort((x, y) => score(x) - score(y))[0] ?? null;
}

/** A package form onto a table block whose table it fits; null when it does not. */
export function formFits(store, item, block) {
  return Boolean(block && !isWidget(block) && item.kind === "form" && item.collections.includes(block.collection));
}

export async function putForm(b, item, page, n) {
  const p = await setBlock(b.store, page, n, { ...page.blocks[n], form: item.id, groups: undefined });
  if (p) b.select({ kind: "block", id: p.id, n });
}

/** A block of `fromId` dropped at place `at` of `page`: moved within it, or over to it. */
export async function dropBlock(b, fromId, n, page, at) {
  const { store } = b;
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
  return put(b, page, n + 1, structuredClone(page.blocks[n]));
}

/** Take block `n` off its page; for ten seconds it can be brought back to its place. */
export async function removeBlock(b, page, n) {
  const { store } = b;
  const now = store.pages.get(page.id);
  const block = now?.blocks[n];
  if (!block) return;
  const p = await setBlock(store, now, n, null);
  if (!p) return;
  b.select({ kind: "page", id: p.id });
  const name = isWidget(block) ? title(widgetOf(store, block)?.title) || block.widget || "" : store.collections.get(block.collection)?.name ?? "";
  toast(t("block_removed", { name }), { ms: 10000, action: { label: t("block_back"), run: () => put(b, store.pages.get(page.id), n, block) } });
}

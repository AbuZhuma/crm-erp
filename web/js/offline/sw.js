// The service worker (docs/019). Served at `/sw.js` so it covers the whole site; the
// server puts three constants in front of this file: VERSION (the build), STATIC (the
// cache name, which also changes with the files' contents) and ASSETS (every static
// file of this build). A classic script: module workers are not everywhere yet.
//
// - Static files and the scripts' strings and catalog: from the cache, kept per build.
// - Workspace pages and the home page: from the network; without one, the last copy.
// - API reads other than records: the same; records live in IndexedDB (copies.js).
// - Signing out wipes everything personal: pages, API copies, databases.
//
// A new build is downloaded in the background and waits: the page offers
// "New version · Update", since reloading in the middle of work is not done for anyone.
/* global VERSION, STATIC, ASSETS */

const USER_PREFIX = "crm-user-";
const META = "crm-meta";
const DB_PREFIX = "crm-";
const USER_KEY = "/__user";
/** Past this, a page that is slow to come is shown from the device. */
const PAGE_WAIT_MS = 5000;
/** Pages of other workspaces are fetched again in the background after this long. */
const WARM_AFTER_MS = 6 * 3600_000;
const SAVED = "x-crm-saved";

self.addEventListener("install", (e) => {
  e.waitUntil(caches.open(STATIC).then((c) => c.addAll(ASSETS)));
});

self.addEventListener("activate", (e) => {
  e.waitUntil(
    (async () => {
      for (const name of await caches.keys()) {
        if (name.startsWith("crm-static-") && name !== STATIC) await caches.delete(name);
      }
      await self.clients.claim();
      // Kept pages name the old build's files: fetch them again for this one.
      refreshPages().catch(() => {});
    })(),
  );
});

self.addEventListener("message", (e) => {
  const m = e.data ?? {};
  if (m.type === "activate") self.skipWaiting();
  else if (m.type === "version") e.ports[0]?.postMessage(VERSION);
  else if (m.type === "warm") e.waitUntil(warm(m.urls ?? []).catch(() => {}));
});

self.addEventListener("fetch", (e) => {
  const req = e.request;
  if (req.method !== "GET") return;
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return;
  const path = url.pathname;
  if (path.startsWith(`/static/`) || path.startsWith(`/ui/`)) return e.respondWith(fixed(req, path));
  if (req.mode === "navigate") {
    if (path === "/auth/login" && url.searchParams.has("out")) return e.respondWith(wipe().then(() => fetch(req)));
    if (path === "/" || path.startsWith("/w/")) return e.respondWith(page(req, path));
    return;
  }
  // Records and locks change too often to keep; an export is a download; files are not
  // kept on the device (docs/034).
  if (path.startsWith("/api/v1/workspaces/") && !/\/(records|locks|export|files)(\/|$)/.test(path)) {
    e.respondWith(data(req));
  }
});

/** Files of a build never change: the cache first, the network once. */
async function fixed(req, path) {
  const hit = await caches.match(req);
  if (hit) return hit;
  const resp = await fetch(req);
  const ours = path.startsWith(`/static/${VERSION}/`) || path.startsWith(`/ui/${VERSION}/`);
  if (resp.ok && ours) (await caches.open(STATIC)).put(req, resp.clone());
  return resp;
}

/** Where a page is kept: one copy per workspace, whatever screen of it was open. */
function pageKey(path) {
  const ws = /^\/w\/([^/]+)/.exec(path);
  return ws ? `/w/${ws[1]}` : "/";
}

async function userCache() {
  const meta = await caches.open(META);
  const hit = await meta.match(USER_KEY);
  return hit ? caches.open(USER_PREFIX + (await hit.text())) : null;
}

/** A page from the network is kept for the person it was made for. */
async function keepPage(path, resp) {
  const user = resp.headers.get("x-crm-user");
  if (!resp.ok || !user || resp.type !== "basic") return;
  await (await caches.open(META)).put(USER_KEY, new Response(user));
  const headers = new Headers(resp.headers);
  headers.set(SAVED, String(Date.now()));
  const body = await resp.clone().blob();
  await (await caches.open(USER_PREFIX + user)).put(pageKey(path), new Response(body, { status: resp.status, headers }));
}

async function keptPage(path) {
  return (await userCache())?.match(pageKey(path));
}

const OFFLINE_PAGE = `<!doctype html><meta charset="utf-8"><title>CRM</title><p>Нет подключения, а эта страница на устройстве не сохранена.</p><p>No connection, and this page is not kept on this device.</p>`;

async function page(req, path) {
  const network = fetch(req).then(async (resp) => {
    await keepPage(path, resp).catch(() => {});
    return resp;
  });
  const slow = new Promise((resolve) => setTimeout(resolve, PAGE_WAIT_MS));
  try {
    const first = await Promise.race([network, slow.then(() => null)]);
    if (first) return first;
    return (await keptPage(path)) ?? (await network);
  } catch {
    return (await keptPage(path)) ?? new Response(OFFLINE_PAGE, { status: 503, headers: { "Content-Type": "text/html; charset=utf-8" } });
  }
}

/** API reads: the network first; its answer is kept for the time without one. */
async function data(req) {
  try {
    const resp = await fetch(req);
    if (resp.ok) (await userCache())?.put(req, resp.clone());
    return resp;
  } catch {
    const hit = await (await userCache())?.match(req);
    return hit ?? Response.error();
  }
}

/** Pages of the person's other workspaces, so they open without a connection too. */
async function warm(urls) {
  const cache = await userCache();
  for (const url of urls) {
    const hit = await cache?.match(pageKey(url));
    if (hit && Date.now() - Number(hit.headers.get(SAVED)) < WARM_AFTER_MS) continue;
    const resp = await fetch(url, { credentials: "same-origin" });
    await keepPage(url, resp);
  }
}

async function refreshPages() {
  const cache = await userCache();
  if (!cache) return;
  for (const req of await cache.keys()) {
    const path = new URL(req.url).pathname;
    if (path === "/" || path.startsWith("/w/")) await keepPage(path, await fetch(path, { credentials: "same-origin" }));
  }
}

/** Signed out: nothing personal stays on the device. */
async function wipe() {
  for (const name of await caches.keys()) {
    if (name.startsWith(USER_PREFIX) || name === META) await caches.delete(name);
  }
  const dbs = (await indexedDB.databases?.()) ?? [];
  const deletions = dbs
    .filter((d) => d.name?.startsWith(DB_PREFIX))
    .map((d) => new Promise((resolve) => {
      const r = indexedDB.deleteDatabase(d.name);
      r.onsuccess = r.onerror = r.onblocked = resolve;
    }));
  // A tab that holds a database open closes it when asked; do not wait for ever.
  await Promise.race([Promise.all(deletions), new Promise((r) => setTimeout(r, 3000))]);
}

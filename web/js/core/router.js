// Moving between pages of a workspace without reloading (History API). Every address is
// also a real page on the server, so reloading or opening a link directly works too.

/**
 * Routes: `[pattern, handler]`, the pattern a path with `:name` parts, e.g.
 * "/w/:ws/s/:section". The first match wins.
 */
export function match(routes, path) {
  const parts = path.replace(/\/+$/, "").split("/");
  for (const [pattern, handler] of routes) {
    const want = pattern.split("/");
    if (want.length !== parts.length) continue;
    const params = {};
    const ok = want.every((w, i) => {
      if (w.startsWith(":")) {
        params[w.slice(1)] = decodeURIComponent(parts[i]);
        return parts[i] !== "";
      }
      return w === parts[i];
    });
    if (ok) return { handler, params };
  }
  return null;
}

export class Router {
  /** `prefix`: only links under it are handled here; others load as usual. */
  constructor(routes, prefix, onMiss) {
    this.routes = routes;
    this.prefix = prefix;
    this.onMiss = onMiss;
    this.leaving = null;
    /** An address was opened here: "Back" stays in the app. */
    this.moved = false;
    addEventListener("popstate", () => this.run());
    document.addEventListener("click", (e) => this.click(e));
  }

  click(e) {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const a = e.target.closest("a[href]");
    if (!a || a.target || a.hasAttribute("download")) return;
    const url = new URL(a.href, location.href);
    if (url.origin !== location.origin || !url.pathname.startsWith(this.prefix)) return;
    e.preventDefault();
    this.go(url.pathname + url.search);
  }

  /** Open an address; `replace` keeps the history entry. */
  go(url, { replace = false } = {}) {
    if (url === location.pathname + location.search) return this.run();
    history[replace ? "replaceState" : "pushState"](null, "", url);
    if (!replace) this.moved = true;
    return this.run();
  }

  /** Change only the query (`?record=`), no new screen. */
  setQuery(params, { replace = true } = {}) {
    const q = new URLSearchParams(location.search);
    for (const [k, v] of Object.entries(params)) {
      if (v === null || v === undefined || v === "") q.delete(k);
      else q.set(k, v);
    }
    const s = q.toString();
    history[replace ? "replaceState" : "pushState"](null, "", location.pathname + (s ? `?${s}` : ""));
  }

  run() {
    const found = match(this.routes, location.pathname);
    const query = new URLSearchParams(location.search);
    if (!found) return this.onMiss?.();
    return found.handler(found.params, query);
  }
}

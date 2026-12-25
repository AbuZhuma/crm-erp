// Files the server builds (docs/027): a block or a result as CSV, a page as Excel. Asked
// with fetch, so a refusal is a message on screen and not a saved error; the file keeps
// the name the server gives it. Loaded the first time something is downloaded.

import { ApiError } from "./api.js";

const BASE = "/api/v1";
/** The page's link to the file is let go after the browser has taken it. */
const KEEP = 10_000;

function nameOf(resp, fallback) {
  const header = resp.headers.get("Content-Disposition") ?? "";
  const m = /filename\*=UTF-8''([^;]+)/i.exec(header);
  try {
    return m ? decodeURIComponent(m[1]) : fallback;
  } catch {
    return fallback;
  }
}

/** GET `path` with `params`, or POST `body`; saves the answer as a file. */
export async function download(path, { params = [], body, fallback = "export" } = {}) {
  const q = new URLSearchParams(params).toString();
  const init = { method: body ? "POST" : "GET", credentials: "same-origin", headers: {} };
  if (body) {
    init.headers["Content-Type"] = "application/json";
    init.body = JSON.stringify(body);
  }
  let resp;
  try {
    resp = await fetch(`${BASE}${path}${q ? `?${q}` : ""}`, init);
  } catch {
    throw new ApiError(0, null);
  }
  if (!resp.ok) {
    const data = await resp.json().catch(() => null);
    throw new ApiError(resp.status, data);
  }
  const url = URL.createObjectURL(await resp.blob());
  const a = Object.assign(document.createElement("a"), { href: url, download: nameOf(resp, fallback), hidden: true });
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), KEEP);
}

/** The same, with what went wrong told in a toast. */
export async function save(path, options) {
  try {
    await download(path, options);
  } catch (e) {
    const [{ toast }, { errorText }] = await Promise.all([import("../ui/toast.js"), import("./errors.js")]);
    toast(errorText(e), { kind: "error" });
  }
}

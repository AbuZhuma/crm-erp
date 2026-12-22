// Calls to `/api/v1`, the same API external clients use. Every change carries an
// `Idempotency-Key`, so a retry after a dropped connection never makes a duplicate.

import { noteServerDate } from "../offline/ids.js";

const BASE = "/api/v1";

/** An answer that is not 2xx: the server's `{code, message, field, details}`. */
export class ApiError extends Error {
  constructor(status, body) {
    super(body?.message || `HTTP ${status}`);
    this.status = status;
    this.code = body?.code || (status === 0 ? "network" : "unknown");
    this.field = body?.field ?? null;
    this.details = body?.details ?? null;
  }
}

async function send(method, path, body, key) {
  const headers = { Accept: "application/json" };
  if (body !== undefined) headers["Content-Type"] = "application/json";
  if (key) headers["Idempotency-Key"] = key;
  let resp;
  try {
    resp = await fetch(BASE + path, {
      method,
      headers,
      credentials: "same-origin",
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch {
    throw new ApiError(0, null);
  }
  noteServerDate(resp.headers.get("Date"));
  const text = await resp.text();
  const data = text ? JSON.parse(text) : null;
  if (!resp.ok) throw new ApiError(resp.status, data);
  return data;
}

/** GET with query parameters given as `[key, value]` pairs (keys may repeat). */
export function get(path, params = []) {
  const q = new URLSearchParams(params).toString();
  return send("GET", q ? `${path}?${q}` : path);
}

/** Keys of this tab's own recent commands: their changes come back in real time too. */
const own = new Set();
const OWN_MAX = 500;

export function isOwn(key) {
  return Boolean(key) && own.has(key);
}

/**
 * A command: POST, PATCH or DELETE. A network failure is retried once with the same key.
 * `key` is given when a change waiting on the device is sent (again).
 */
export async function command(method, path, body = {}, key = crypto.randomUUID()) {
  own.add(key);
  if (own.size > OWN_MAX) own.delete(own.values().next().value);
  try {
    return await send(method, path, body, key);
  } catch (e) {
    if (e.status !== 0) throw e;
    await new Promise((r) => setTimeout(r, 800));
    return send(method, path, body, key);
  }
}

export const post = (path, body) => command("POST", path, body);
export const patch = (path, body) => command("PATCH", path, body);
export const put = (path, body) => command("PUT", path, body);
export const del = (path, body) => command("DELETE", path, body);

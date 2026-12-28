// The marketplace's API (docs/072), shared by its pages and the workspace's menus.

import { get, post, patch, put, del } from "../core/api.js";

const B = "/market/builds";

export const me = () => get("/market/me");
export const categories = () => get("/market/categories");
export const builds = (params) => get(B, params);
export const build = (id) => get(`${B}/${id}`);
export const mine = (all = false) => get("/market/mine", all ? [["all", "true"]] : []);
export const create = (body) => post(B, body);
export const about = (id, body) => patch(`${B}/${id}`, body);
export const retake = (id, from) => put(`${B}/${id}/content`, { from });
export const publish = (id) => post(`${B}/${id}/publish`, {});
export const hide = (id, hidden) => post(`${B}/${id}/${hidden ? "hide" : "show"}`, {});
export const remove = (id) => del(`${B}/${id}`, {});
export const install = (id, body) => post(`${B}/${id}/install`, body);
export const plan = (id, body) => put(`${B}/${id}/plan`, body);
export const preview = (id, body) => post(`${B}/${id}/preview`, body);
export const fit = (id, ws, page) => get(`${B}/${id}/fit`, [["workspace", ws], ["page", page]]);
export const collection = () => get("/market/collection");
/** Section builds of the collection that may be installed (a hidden one only by its author, so left out). */
export const sectionBuilds = async () => (await collection()).filter((b) => b.kind === "section" && b.status !== "hidden");
export const collect = (id) => put(`/market/collection/${id}`, {});
export const uncollect = (id) => del(`/market/collection/${id}`, {});
export const publishers = () => get("/market/publishers");
export const grant = (user) => put(`/market/publishers/${encodeURIComponent(user)}`, {});
export const revoke = (user) => del(`/market/publishers/${encodeURIComponent(user)}`, {});
export const createCategory = (body) => post("/market/categories", body);
export const updateCategory = (id, body) => patch(`/market/categories/${id}`, body);

/** The caller's rights, asked once per page. */
let rights;
let known = null;
export function myRights() {
  rights ??= me()
    .catch(() => ({ admin: false, publisher: false }))
    .then((r) => (known = r));
  return rights;
}

/** The rights if they came already: menus are built at once. */
export const knownRights = () => known;

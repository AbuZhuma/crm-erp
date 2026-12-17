// API reference page: reads the caller's OpenAPI document and shows it as a tree of
// methods (platform, then workspace → section → collection) and the chosen method.
// All text goes through textContent: nothing from the document is parsed as HTML.

const root = document.getElementById("api-docs");
const t = (key) => root.dataset["t" + key[0].toUpperCase() + key.slice(1)] || key;
const tree = root.querySelector(".api-tree-body");
const detail = root.querySelector(".api-detail");
const METHODS = ["get", "post", "patch", "put", "delete"];

function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === "class") node.className = v;
    else node.setAttribute(k, v);
  }
  for (const c of children) {
    if (c !== null && c !== undefined) node.append(c instanceof Node ? c : String(c));
  }
  return node;
}

/** Follow `$ref` (local only), at most `depth` levels, so the reader sees real fields. */
function resolve(doc, schema, depth = 3) {
  if (!schema || typeof schema !== "object" || depth < 0) return schema;
  if (Array.isArray(schema)) return schema.map((s) => resolve(doc, s, depth));
  if (typeof schema.$ref === "string" && schema.$ref.startsWith("#/")) {
    const target = schema.$ref.slice(2).split("/").reduce((o, k) => (o ? o[k] : undefined), doc);
    return resolve(doc, target, depth - 1);
  }
  const out = {};
  for (const [k, v] of Object.entries(schema)) out[k] = resolve(doc, v, depth);
  return out;
}

function code(value) {
  return el("pre", { class: "api-code" }, JSON.stringify(value, null, 2));
}

function opsByTag(doc) {
  const byTag = new Map();
  for (const [path, item] of Object.entries(doc.paths || {})) {
    for (const method of METHODS) {
      const op = item[method];
      if (!op) continue;
      for (const tag of op.tags || ["platform"]) {
        if (!byTag.has(tag)) byTag.set(tag, []);
        byTag.get(tag).push({ path, method, op });
      }
    }
  }
  return byTag;
}

let active = null;

function opButton(doc, entry) {
  const button = el(
    "button",
    { type: "button", class: "api-op", title: `${entry.method.toUpperCase()} ${entry.path}` },
    el("span", { class: `api-method api-method-${entry.method}` }, entry.method),
    el("span", { class: "api-op-summary" }, entry.op.summary || entry.path),
  );
  button.addEventListener("click", () => {
    if (active) active.classList.remove("is-active");
    active = button;
    button.classList.add("is-active");
    showOp(doc, entry);
  });
  return button;
}

function group(title, children, sub = false) {
  return el("div", { class: sub ? "api-group api-group-sub" : "api-group" }, el("div", { class: "api-group-title" }, title), ...children);
}

function renderTree(doc) {
  const byTag = opsByTag(doc);
  const nodes = [group(t("platform"), (byTag.get("platform") || []).map((e) => opButton(doc, e)))];
  const workspaces = doc["x-crm-tree"] || [];
  let collections = 0;
  for (const ws of workspaces) {
    const sections = ws.sections.map((s) => {
      const colls = s.collections.map((c) => {
        collections += 1;
        return group(c.name, (byTag.get(c.tag) || []).map((e) => opButton(doc, e)), true);
      });
      return group(s.name, colls, true);
    });
    nodes.push(group(ws.name, sections));
  }
  if (collections === 0) nodes.push(el("p", { class: "text-muted" }, t("empty")));
  tree.replaceChildren(...nodes);
}

function paramsTable(params) {
  const head = el("tr", {}, el("th", {}, "name"), el("th", {}, "in"), el("th", {}, "description"));
  const rows = params.map((p) =>
    el(
      "tr",
      {},
      el("td", {}, el("code", {}, p.name), p.required ? el("div", { class: "text-muted" }, t("required")) : null),
      el("td", {}, p.in),
      el("td", {}, p.description || ""),
    ),
  );
  return el("table", { class: "api-table" }, el("thead", {}, head), el("tbody", {}, ...rows));
}

function showOp(doc, { path, method, op }) {
  const parts = [
    el("div", { class: "api-detail-head" }, el("span", { class: `api-method api-method-${method}` }, method), el("span", { class: "api-path" }, path)),
    el("p", {}, op.summary || ""),
  ];
  if (op.parameters && op.parameters.length) parts.push(el("h3", {}, t("parameters")), paramsTable(op.parameters));
  const body = op.requestBody && op.requestBody.content && op.requestBody.content["application/json"];
  if (body) {
    const schema = resolve(doc, body.schema);
    parts.push(el("h3", {}, t("request")), code(schema));
    if (schema && schema.example) parts.push(el("h3", {}, t("example")), code(schema.example));
  }
  parts.push(el("h3", {}, t("responses")));
  for (const [status, r] of Object.entries(op.responses || {})) {
    const resp = resolve(doc, r, 1);
    const content = resp && resp.content && resp.content["application/json"];
    parts.push(el("p", {}, el("strong", {}, status), " ", resp.description || ""));
    if (content) parts.push(code(resolve(doc, content.schema, 2)));
  }
  detail.replaceChildren(...parts);
}

async function load() {
  try {
    const resp = await fetch(root.dataset.src, { credentials: "same-origin", headers: { Accept: "application/json" } });
    if (!resp.ok) throw new Error(String(resp.status));
    renderTree(await resp.json());
  } catch {
    tree.replaceChildren(el("p", { class: "message message-error" }, t("error")));
  }
}

load();

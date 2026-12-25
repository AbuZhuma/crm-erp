// API tokens in the profile (docs/029): made and revoked through the API from the signed-in
// session; a new token is shown once, then the page is read again to list it.

import { use } from "./core/i18n.js";
import { confirmDialog } from "./ui/dialog.js";

const path = "/api/v1/tokens";
const form = document.getElementById("token-form");
const fail = document.getElementById("token-error");

async function call(method, url, body) {
  const r = await fetch(url, {
    method,
    headers: { "content-type": "application/json", "idempotency-key": crypto.randomUUID() },
    body: body ? JSON.stringify(body) : undefined,
  });
  if (r.status === 204) return null;
  const data = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(data.message || String(r.status));
  return data;
}

function showError(e) {
  fail.textContent = form.dataset.error.replace("{}", e.message);
  fail.hidden = false;
}

form?.addEventListener("submit", async (ev) => {
  ev.preventDefault();
  fail.hidden = true;
  const f = new FormData(form);
  const body = { name: String(f.get("name")).trim(), read_only: f.get("read_only") === "on" };
  if (f.get("workspace")) body.workspaces = [String(f.get("workspace"))];
  if (f.get("days")) body.expires_in_days = Number(f.get("days"));
  const button = form.querySelector("button[type=submit]");
  button.disabled = true;
  try {
    const made = await call("POST", path, body);
    document.getElementById("token-secret").textContent = made.token;
    document.getElementById("token-new").hidden = false;
    form.reset();
  } catch (e) {
    showError(e);
  } finally {
    button.disabled = false;
  }
});

document.getElementById("token-copy")?.addEventListener("click", async (ev) => {
  await navigator.clipboard.writeText(document.getElementById("token-secret").textContent);
  ev.currentTarget.textContent = ev.currentTarget.dataset.done;
});

const list = document.querySelector(".token-list");
list?.addEventListener("click", async (ev) => {
  const b = ev.target.closest(".token-revoke");
  if (!b) return;
  const { ask, title, cancel } = list.dataset;
  // The page has no interface strings loaded: the dialog's buttons come from the page.
  use(document.documentElement.lang || "ru", { cancel });
  if (!(await confirmDialog(title, ask, { confirm: title, danger: true }))) return;
  b.disabled = true;
  try {
    await call("DELETE", `${path}/${encodeURIComponent(b.dataset.id)}`);
    b.closest(".token-row").remove();
  } catch (e) {
    b.disabled = false;
    showError(e);
  }
});

// The editor of a file field (docs/034): pick files or drop them here; each is uploaded
// at once (`POST /files`) with a line of progress, and the field keeps the uploaded
// files' descriptions. Saving the record attaches them. Without a connection, uploads
// wait: the editor says so.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { fileList } from "./file.js";

const KINDS = { pdf: ["application/pdf"], image: ["image/png", "image/jpeg", "image/webp"], png: ["image/png"], jpeg: ["image/jpeg"], webp: ["image/webp"] };
const MAX = 10;

/** Types a file input offers for the field's `accept`. */
export function acceptOf(field) {
  const kinds = field.accept?.length ? field.accept : ["pdf", "image"];
  return [...new Set(kinds.flatMap((k) => KINDS[k] ?? []))].join(",");
}

/** Upload one file with progress; resolves to `{ id, name, size, type }`. */
function upload(store, file, onProgress) {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    xhr.open("POST", `/api/v1${store.path("/files")}`);
    xhr.setRequestHeader("Accept", "application/json");
    xhr.upload.onprogress = (e) => e.lengthComputable && onProgress(e.loaded / e.total);
    xhr.onload = () => {
      let body = null;
      try {
        body = JSON.parse(xhr.responseText);
      } catch {
        // An answer without JSON: the status says enough.
      }
      if (xhr.status >= 200 && xhr.status < 300) resolve(body);
      else reject(new Error(body?.message || `HTTP ${xhr.status}`));
    };
    xhr.onerror = () => reject(new Error(t("file_offline")));
    const form = new FormData();
    form.append("file", file, file.name);
    xhr.send(form);
  });
}

export function fileEditor(field, value, ctx) {
  const { store, lang } = ctx;
  const most = field.multiple ? MAX : 1;
  let files = [...value];
  let busy = 0;
  const shown = el("div", { class: "file-shown" });
  const progress = el("div", { class: "file-progress" });
  const note = el("p", { class: "file-note text-muted", role: "status" });
  const input = el("input", { type: "file", class: "file-input", accept: acceptOf(field), multiple: field.multiple || null, tabindex: "-1", "aria-hidden": "true" });
  const pick = el("button", { type: "button", class: "btn btn-small", "aria-label": `${t("file_pick")}: ${ctx.label ?? ""}`, onclick: () => input.click() }, t("file_pick"));
  const zone = el("div", { class: "file-zone" }, pick, el("span", { class: "text-muted" }, t("file_drop")), input);
  const node = el("div", { class: "file-field" }, shown, progress, zone, note);

  const draw = () => {
    const remove = (f) => el("button", { type: "button", class: "btn btn-ghost btn-icon file-remove", "aria-label": t("file_remove", { name: f.name }), title: t("file_remove", { name: f.name }), onclick: () => ((files = files.filter((x) => x.id !== f.id)), draw(), ctx.onChange?.()) }, "×");
    shown.replaceChildren(files.length ? fileList(store, files, lang, remove) : "");
    zone.hidden = files.length >= most && most > 1;
  };

  const add = async (picked) => {
    note.textContent = "";
    if (!navigator.onLine) return (note.textContent = t("file_offline"));
    const room = most === 1 ? 1 : most - files.length;
    const take = [...picked].slice(0, Math.max(0, room));
    if (picked.length > take.length) note.textContent = t("file_too_many", { n: most });
    for (const file of take) {
      const bar = el("progress", { max: "1", value: "0" });
      const line = el("div", { class: "file-uploading" }, el("span", {}, file.name), bar);
      progress.append(line);
      busy++;
      try {
        const got = await upload(store, file, (p) => (bar.value = p));
        files = most === 1 ? [got] : [...files, got];
        draw();
        ctx.onChange?.();
      } catch (e) {
        note.textContent = `${file.name}: ${e.message}`;
      } finally {
        busy--;
        line.remove();
      }
    }
  };

  input.addEventListener("change", () => {
    add(input.files);
    input.value = "";
  });
  zone.addEventListener("dragover", (e) => {
    e.preventDefault();
    zone.classList.add("is-over");
  });
  zone.addEventListener("dragleave", () => zone.classList.remove("is-over"));
  zone.addEventListener("drop", (e) => {
    e.preventDefault();
    zone.classList.remove("is-over");
    add(e.dataTransfer.files);
  });
  draw();
  return {
    node,
    get: () => (busy ? { error: "file_uploading" } : { value: files.length ? files : null }),
    set: (v) => ((files = Array.isArray(v) ? [...v] : []), draw()),
    focus: () => pick.focus(),
  };
}

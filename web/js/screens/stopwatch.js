// The stopwatch in the top bar of a workspace (docs/027): always in sight while it runs,
// on every screen. Its start is kept on the server; other tabs and devices learn of a
// change over the live connection. The dialogs load on first use.

import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { get, del } from "../core/api.js";
import { errorText } from "../core/errors.js";
import { tick } from "../core/clock.js";
import { icon } from "../ui/icon.js";
import { toast } from "../ui/toast.js";

const dialogs = () => import("./stopwatch-dialogs.js");

export class StopwatchBar {
  constructor(app) {
    this.app = app;
    this.ws = app.store.ws.id;
    this.path = `/workspaces/${this.ws}/stopwatch`;
    this.node = document.getElementById("stopwatch");
    this.here = null;
    // Another workspace's, as the page showed it: a link there.
    const n = this.node;
    this.other = n?.dataset.ws && n.dataset.ws !== this.ws ? { ws: n.dataset.ws, label: n.querySelector(".stopwatch-label")?.textContent ?? "", started: Number(n.dataset.started), skew: Number(n.dataset.now) - Date.now() } : null;
    this.stopTick = null;
    if (!this.node) return;
    app.store.on("stopwatch", (msg) => this.told(msg));
    app.store.on("live", (state) => state === "online" && this.refresh());
    this.refresh();
  }

  /** What the server has now: the page may be an offline copy. */
  async refresh() {
    try {
      const r = await get(this.path);
      this.set(r.stopwatch);
    } catch {
      // Offline: the page's own face stays until the connection is back.
      if (!this.drawn) this.bind();
    }
  }

  /** A change from another tab or device. */
  told(msg) {
    if (msg.workspace === this.ws) return this.set(msg.stopwatch);
    const sw = msg.stopwatch;
    this.other = sw ? { ws: msg.workspace, label: title(sw.label), started: Date.parse(sw.started_at), skew: Date.parse(sw.now) - Date.now() } : this.other?.ws === msg.workspace ? null : this.other;
    this.draw();
  }

  set(sw) {
    this.here = sw ?? null;
    if (sw) this.skew = Date.parse(sw.now) - Date.now();
    this.draw();
  }

  /** How long the running one has run, by the server's clock. */
  seconds() {
    return Math.max(0, Math.floor((Date.now() + this.skew - Date.parse(this.here.started_at)) / 1000));
  }

  label() {
    return title(this.here?.label) || t("sw_start");
  }

  /** The page's own markup, before the server answered: only the buttons work. */
  bind() {
    this.node.querySelector(".stopwatch-start")?.addEventListener("click", () => this.openStart());
  }

  draw() {
    this.drawn = true;
    this.stopTick?.();
    this.stopTick = null;
    const n = this.node;
    n.classList.remove("is-long");
    const sw = this.here;
    const shown = sw ? { label: this.label(), started: Date.parse(sw.started_at), skew: this.skew } : this.other;
    n.classList.toggle("is-running", Boolean(shown));
    if (!shown) {
      n.dataset.ws = "";
      return fill(n, this.button("play", t("sw_start"), "stopwatch-start", () => this.openStart()));
    }
    n.dataset.ws = sw ? this.ws : shown.ws;
    const time = el("span", { class: "stopwatch-time" });
    const parts = [el("span", { class: "stopwatch-dot", "aria-hidden": "true" }), el("span", { class: "stopwatch-label" }, shown.label), time];
    const face = sw
      ? el("button", { type: "button", class: "stopwatch-face", title: t("sw_panel"), onclick: () => this.openPanel() }, parts)
      : el("a", { class: "stopwatch-face", href: `/w/${shown.ws}`, title: t("sw_elsewhere") }, parts);
    fill(n, face, sw ? this.button("stop", t("sw_stop"), "stopwatch-stop", () => this.openStop()) : null);
    this.stopTick = tick(time, shown.started, shown.skew, () => n.classList.add("is-long"));
  }

  button(name, label, cls, onclick) {
    return el("button", { type: "button", class: `stopwatch-btn ${cls}`, onclick }, icon(name), label);
  }

  /** Start at a task; a running one is stopped first, in its dialog. */
  async start(input) {
    if (this.here) {
      toast(t("sw_running"));
      return this.openStop();
    }
    const d = await dialogs();
    return d.startNow(this, input);
  }

  async openStart() {
    (await dialogs()).startDialog(this);
  }

  async openStop() {
    if (this.here) (await dialogs()).stopDialog(this);
  }

  async openPanel() {
    if (this.here) (await dialogs()).panelDialog(this);
  }

  async discard() {
    try {
      await del(this.path);
      this.set(null);
      toast(t("sw_discarded"));
    } catch (e) {
      toast(errorText(e), { kind: "error" });
    }
  }
}

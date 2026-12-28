// The stopwatch in the top bar of a workspace (docs/027, 083): it appears when a lesson
// or a task starts and stays in sight on every screen; one click pauses or runs it
// again, finishes it — the session is written at once — or throws it away with «Undo».
// It is kept on the server; other tabs and devices learn of a change over the live
// connection.

import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { get, del, post } from "../core/api.js";
import { errorText } from "../core/errors.js";
import { clockText, tick } from "../core/clock.js";
import { formatDuration } from "../core/format.js";
import { durationUnits } from "../fields/number.js";
import { icon } from "../ui/icon.js";
import { toast } from "../ui/toast.js";
import { recordPath } from "./record-link.js";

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
    // A lesson's page shows its own buttons while it runs.
    this.app.store.emit("stopwatch-here", this.here);
  }

  /** How long the running one has run, by the server's clock. */
  seconds() {
    const sw = this.here;
    const until = sw.paused_at ? Date.parse(sw.paused_at) : Date.now() + this.skew;
    return Math.max(0, Math.floor((until - Date.parse(sw.started_at) - (sw.paused_ms ?? 0)) / 1000));
  }

  label() {
    return title(this.here?.label) || t("sw_lesson");
  }

  /** The page's own markup, before the server answered: it only shows the time. */
  bind() {}

  draw() {
    this.drawn = true;
    this.stopTick?.();
    this.stopTick = null;
    const n = this.node;
    n.classList.remove("is-long");
    const sw = this.here;
    const shown = sw ? { label: this.label(), started: Date.parse(sw.started_at) + (sw.paused_ms ?? 0), skew: this.skew } : this.other;
    n.classList.toggle("is-running", Boolean(shown));
    n.classList.toggle("is-paused", Boolean(sw?.paused_at));
    if (!shown) {
      n.dataset.ws = "";
      return fill(n);
    }
    n.dataset.ws = sw ? this.ws : shown.ws;
    const time = el("span", { class: "stopwatch-time" });
    const parts = [el("span", { class: "stopwatch-dot", "aria-hidden": "true" }), el("span", { class: "stopwatch-label" }, shown.label), time];
    const face = sw ? this.face(sw, parts) : el("a", { class: "stopwatch-face", href: `/w/${shown.ws}`, title: t("sw_elsewhere") }, parts);
    if (!sw) {
      fill(n, face);
      this.stopTick = tick(time, shown.started, shown.skew, () => n.classList.add("is-long"));
      return;
    }
    const paused = Boolean(sw.paused_at);
    fill(
      n,
      face,
      paused ? this.button("play", t("sw_resume"), "stopwatch-resume", () => this.step("resume")) : this.button("pause", t("sw_pause"), "stopwatch-pause", () => this.step("pause")),
      this.button("check", t("sw_finish"), "stopwatch-finish", () => this.finish(sw.topic ? { close: true } : {}), true),
      this.button("close", t("sw_discard"), "stopwatch-discard", () => this.discard()),
    );
    if (paused) time.textContent = clockText(this.seconds());
    else this.stopTick = tick(time, shown.started, shown.skew, () => n.classList.add("is-long"));
  }

  /** A lesson's stopwatch opens its topic's page; any other only shows. */
  face(sw, parts) {
    const href = sw.topic && recordPath(this.app.store, sw.topic.collection, sw.topic.id);
    if (!href) return el("span", { class: "stopwatch-face" }, parts);
    return el("a", { class: "stopwatch-face", href, title: t("sw_open_lesson") }, parts);
  }

  /** A button of the bar; only «Finish» carries its word, the others an icon and a hint. */
  button(name, label, cls, onclick, wide = false) {
    const b = el("button", { type: "button", class: `stopwatch-btn ${cls}`, title: label, "aria-label": label }, icon(name), wide ? label : null);
    b.addEventListener("click", async () => {
      b.disabled = true;
      try {
        await onclick();
      } finally {
        b.disabled = false;
      }
    });
    return b;
  }

  /** Start at a task or a lesson; one already running is finished first. */
  async start(input) {
    if (this.here) await this.finish();
    if (this.here) return false;
    try {
      this.set(await post(this.path, input));
      return true;
    } catch (e) {
      toast(errorText(e), { kind: "error" });
      return false;
    }
  }

  /** Pause, or run again. */
  async step(what) {
    try {
      this.set(await post(`${this.path}/${what}`, { revision: this.here.revision }));
    } catch (e) {
      toast(errorText(e), { kind: "error" });
      this.refresh();
    }
  }

  /** The session is written with the time it ran; nothing is asked. */
  async finish(extra = {}) {
    const ran = this.seconds();
    if (ran < 60) {
      toast(t("sw_short"));
      return null;
    }
    try {
      const out = await post(`${this.path}/stop`, { revision: this.here.revision, ...extra });
      this.set(null);
      const time = formatDuration(ran - (ran % 60), durationUnits());
      toast(out.closed ? t("sw_saved_lesson", { time }) : t("sw_saved", { time }), { kind: "success" });
      this.app.store.emit("stopwatch-done", out);
      return out;
    } catch (e) {
      toast(errorText(e), { kind: "error" });
      this.refresh();
      return null;
    }
  }

  /** Thrown away at once; «Undo» puts the same one back. */
  async discard() {
    try {
      const { stopwatch: was } = await del(this.path);
      this.set(null);
      toast(t("sw_discarded"), { ms: 8000, action: { label: t("sw_undo"), run: () => this.restore(was) } });
    } catch (e) {
      toast(errorText(e), { kind: "error" });
    }
  }

  async restore(was) {
    const { task_id, collection_id, fields, started_at, paused_at, paused_ms } = was;
    try {
      this.set(await post(`${this.path}/restore`, { task_id, collection_id, fields, started_at, paused_at, paused_ms }));
    } catch (e) {
      toast(errorText(e), { kind: "error" });
    }
  }
}

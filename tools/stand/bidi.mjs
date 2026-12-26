// A small WebDriver BiDi client for headless Firefox (docs/041): open pages, run
// scripts, set cookies, press keys, take screenshots, collect console errors. Firefox
// profiles go to ~/.cache/crm-stand/ff and are removed on close.
import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";

const PROFILES = process.env.CRM_STAND_FF ?? `${homedir()}/.cache/crm-stand/ff`;
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function value(r) {
  if (!r) return null;
  if (["string", "number", "boolean"].includes(r.type)) return r.value;
  if (r.type === "undefined" || r.type === "null") return null;
  return r;
}

export async function launch({ port = 9333, width = 1440, height = 900 } = {}) {
  mkdirSync(PROFILES, { recursive: true });
  const prof = mkdtempSync(`${PROFILES}/profile-`);
  writeFileSync(`${prof}/user.js`, ['user_pref("browser.shell.checkDefaultBrowser", false);', 'user_pref("datareporting.policy.dataSubmissionEnabled", false);', 'user_pref("toolkit.telemetry.reportingpolicy.firstRun", false);', 'user_pref("browser.aboutwelcome.enabled", false);', 'user_pref("browser.startup.homepage", "about:blank");', 'user_pref("browser.startup.page", 0);'].join("\n"));
  const ff = spawn("firefox", ["--headless", "--no-remote", "--profile", prof, `--remote-debugging-port=${port}`, `--width=${width}`, `--height=${height}`], { stdio: "ignore", detached: false });
  let ws;
  for (let i = 0; i < 100; i++) {
    try {
      ws = new WebSocket(`ws://127.0.0.1:${port}/session`);
      await new Promise((ok, bad) => ((ws.onopen = ok), (ws.onerror = bad)));
      break;
    } catch {
      ws = null;
      await sleep(200);
    }
  }
  if (!ws) throw new Error("no BiDi socket");
  let id = 0;
  const waiting = new Map();
  const errors = [];
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id && waiting.has(msg.id)) {
      const { ok, bad } = waiting.get(msg.id);
      waiting.delete(msg.id);
      if (msg.type === "error") bad(new Error(`${msg.error}: ${msg.message}`));
      else ok(msg.result);
    } else if (msg.method === "log.entryAdded") {
      const e = msg.params;
      if (e.level === "error") errors.push(e.text);
    }
  };
  const send = (method, params = {}) =>
    new Promise((ok, bad) => {
      const n = ++id;
      waiting.set(n, { ok, bad });
      ws.send(JSON.stringify({ id: n, method, params }));
    });
  await send("session.new", { capabilities: {} });
  await send("session.subscribe", { events: ["log.entryAdded"] });
  const tree = await send("browsingContext.getTree", {});
  const context = tree.contexts[0].context;
  await send("browsingContext.setViewport", { context, viewport: { width, height } });
  return {
    errors,
    async go(url) {
      await send("browsingContext.navigate", { context, url, wait: "complete" });
    },
    async eval(expression) {
      const r = await send("script.evaluate", { expression, target: { context }, awaitPromise: true, resultOwnership: "none" });
      if (r.type === "exception") throw new Error(r.exceptionDetails?.text ?? "exception");
      return value(r.result);
    },
    async cookie(name, val, domain) {
      await send("storage.setCookie", { cookie: { name, value: { type: "string", value: val }, domain, path: "/" } });
    },
    /** Real pointer input: a list of BiDi pointer actions (pointerMove, pointerDown, pause…). */
    async pointer(actions) {
      await send("input.performActions", { context, actions: [{ type: "pointer", id: "mouse", parameters: { pointerType: "mouse" }, actions }] });
    },
    /** Real keys: values such as "\uE00C" (Esc). */
    async keys(values) {
      const actions = values.flatMap((value) => [{ type: "keyDown", value }, { type: "keyUp", value }]);
      await send("input.performActions", { context, actions: [{ type: "key", id: "kbd", actions }] });
    },
    /** Keys held together, such as Alt with an arrow: all go down, then up in reverse. */
    async chord(values) {
      const actions = [...values.map((value) => ({ type: "keyDown", value })), ...values.slice().reverse().map((value) => ({ type: "keyUp", value }))];
      await send("input.performActions", { context, actions: [{ type: "key", id: "kbd", actions }] });
    },
    /** Drag with the mouse from one point to another in small steps. */
    async drag(from, to, { steps = 8, hold = 0 } = {}) {
      const moves = [];
      for (let i = 1; i <= steps; i++) moves.push({ type: "pointerMove", x: Math.round(from.x + ((to.x - from.x) * i) / steps), y: Math.round(from.y + ((to.y - from.y) * i) / steps), duration: 30 });
      await this.pointer([{ type: "pointerMove", x: Math.round(from.x), y: Math.round(from.y) }, { type: "pointerDown", button: 0 }, ...moves, ...(hold ? [{ type: "pause", duration: hold }] : []), { type: "pointerUp", button: 0 }]);
    },
    /** Give a file input files from disk, as a person picking them would. */
    async setFiles(expression, files) {
      const r = await send("script.evaluate", { expression, target: { context }, awaitPromise: false, resultOwnership: "none" });
      await send("input.setFiles", { context, element: { sharedId: r.result.sharedId }, files });
    },
    async shot(path) {
      const r = await send("browsingContext.captureScreenshot", { context, origin: "document" });
      writeFileSync(path, Buffer.from(r.data, "base64"));
    },
    async close() {
      try {
        await send("session.end", {});
      } catch {}
      ws.close();
      ff.kill();
      setTimeout(() => rmSync(prof, { recursive: true, force: true }), 500);
    },
  };
}

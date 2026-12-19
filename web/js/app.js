// The workspace application. The server drew the shell and put the starting data into
// the page; here the strings and the catalog are loaded (cached for good per version),
// then the screen for the address is drawn, and later ones without reloading.

import * as i18n from "./core/i18n.js";
import { Store } from "./core/store.js";
import { Router } from "./core/router.js";
import { el, fill } from "./core/dom.js";
import { Shell } from "./screens/shell.js";
import { RecordPanel } from "./screens/record-panel.js";
import { overviewScreen } from "./screens/overview.js";
import { SectionScreen } from "./screens/section.js";
import { BuilderScreen } from "./screens/builder/builder.js";
import { trashScreen } from "./screens/trash.js";
import { MembersScreen } from "./screens/people/members.js";
import { PositionsScreen } from "./screens/people/positions.js";
import { RolesScreen } from "./screens/people/roles.js";
import { AccessScreen } from "./screens/people/access.js";
import { ExplainScreen } from "./screens/people/explain.js";
import { JournalScreen } from "./screens/people/journal.js";
import { Live } from "./core/live.js";
import { Locks } from "./core/locks.js";
import { guardSignOut, liveHooks, liveStatus, offerUpdate } from "./screens/live-status.js";
import { openDb, startOffline } from "./offline/start.js";
import { registerWorker } from "./offline/register.js";

const boot = JSON.parse(document.getElementById("boot").textContent);

async function catalog() {
  const resp = await fetch(`/ui/${boot.version}/catalog`, { credentials: "same-origin" });
  return resp.json();
}

const [, cat, db] = await Promise.all([i18n.load(boot.version, boot.lang), catalog(), openDb(boot)]);
const store = new Store(boot, cat);
const { copies, outbox } = await startOffline(store, db);

const app = {
  store,
  ctx: { store, lang: boot.lang, tz: boot.user.timezone },
  title: document.getElementById("page-title"),
  actions: document.getElementById("page-actions"),
  body: document.getElementById("page-body"),
  screen: null,
  setTitle(text) {
    this.title.textContent = text;
    document.title = `${text} · ${document.title.split(" · ").at(-1)}`;
  },
};

app.copies = copies;
app.outbox = outbox;
app.locks = new Locks(store);
addEventListener("pagehide", () => app.locks.leaveAll());
app.panel = new RecordPanel(app, document.getElementById("detail"));
app.shell = new Shell(app);

/** Each route draws a screen; a screen is reused when only the query changed. */
function show(Kind, params, query) {
  if (app.screen?.kind === Kind && app.screen.same?.(params)) app.screen.update(query);
  else {
    app.screen?.destroy?.();
    fill(app.actions);
    fill(app.body);
    app.screen = new Kind(app, params, query);
    app.screen.kind = Kind;
  }
  app.shell.render();
}

const ws = `/w/${store.ws.id}`;
app.router = new Router(
  [
    ["/w/:ws", (p, q) => show(overviewScreen, p, q)],
    ["/w/:ws/s/:section", (p, q) => show(SectionScreen, p, q)],
    ["/w/:ws/s/:section/build", (p, q) => show(BuilderScreen, p, q)],
    ["/w/:ws/trash", (p, q) => show(trashScreen, p, q)],
    ["/w/:ws/people", (p, q) => show(MembersScreen, p, q)],
    ["/w/:ws/positions", (p, q) => show(PositionsScreen, p, q)],
    ["/w/:ws/roles", (p, q) => show(RolesScreen, p, q)],
    ["/w/:ws/access", (p, q) => show(AccessScreen, p, q)],
    ["/w/:ws/access/explain", (p, q) => show(ExplainScreen, p, q)],
    ["/w/:ws/journal", (p, q) => show(JournalScreen, p, q)],
  ],
  ws,
  () => {
    app.screen?.destroy?.();
    app.screen = null;
    fill(app.actions);
    app.setTitle(i18n.t("not_found"));
    fill(app.body, el("p", { class: "message message-warning" }, i18n.t("not_found_text")));
  },
);

app.router.run();

// Real time starts after the first screen, so it never delays it.
app.live = new Live(store, liveHooks(app), { copies, outbox });
liveStatus(app);
app.live.start();
guardSignOut(app);
registerWorker({
  version: boot.version,
  offer: (update) => offerUpdate(update),
  warm: store.workspaces.map((w) => `/w/${w.id}`),
}).then((worker) => (app.worker = worker));

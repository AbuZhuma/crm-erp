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
import { Live } from "./core/live.js";
import { Locks } from "./core/locks.js";
import { guardSignOut, liveHooks, liveStatus, offerUpdate } from "./screens/live-status.js";
import { openDb, startOffline } from "./offline/start.js";
import { styles } from "./ui/styles.js";
import { registerWorker } from "./offline/register.js";
import { StopwatchBar } from "./screens/stopwatch.js";
import { myRights } from "./market/api.js";

const boot = JSON.parse(document.getElementById("boot").textContent);

async function catalog() {
  const resp = await fetch(`/ui/${boot.version}/catalog`, { credentials: "same-origin" });
  return resp.json();
}

const [, cat, db] = await Promise.all([i18n.load(boot.version, boot.lang), catalog(), openDb(boot)]);
// Whether «make a build» shows in the menus (docs/072); offline it stays hidden.
myRights();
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
app.stopwatch = new StopwatchBar(app);

// Which route was asked for last: a rare screen still loading is not shown once another
// was asked for meanwhile.
let asked = 0;

/** Each route draws a screen; a screen is reused when only the query changed. */
function show(Kind, params, query) {
  asked += 1;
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

/**
 * A route to a rare screen: its module, and the styles named in `css`, are loaded the
 * first time it is opened, so the sections' tables open with less (docs/023, 025).
 */
function lazy(load, name, css = []) {
  let Kind = null;
  return async (params, query) => {
    const mine = ++asked;
    // The side panel marks where the person is at once, not after the module comes.
    app.shell.render();
    try {
      if (!Kind) {
        const [module] = await Promise.all([load(), styles(...css)]);
        Kind = module[name];
      }
    } catch {
      if (mine === asked) fill(app.body, el("p", { class: "message message-error" }, i18n.t("err_network")));
      return;
    }
    if (mine === asked) show(Kind, params, query);
  };
}

const ws = `/w/${store.ws.id}`;
app.router = new Router(
  [
    ["/w/:ws", (p, q) => show(overviewScreen, p, q)],
    ["/w/:ws/s/:section", (p, q) => show(SectionScreen, p, q)],
    ["/w/:ws/s/:section/r/:record", lazy(() => import("./screens/record-page.js"), "RecordPage", ["record-page"])],
    ["/w/:ws/s/:section/build", lazy(() => import("./screens/builder/builder.js"), "BuilderScreen", ["builder", "builder-canvas"])],
    ["/w/:ws/s/:section/links", lazy(() => import("./screens/links/links.js"), "LinksScreen", ["builder", "links"])],
    ["/w/:ws/structure", lazy(() => import("./screens/structure.js"), "StructureScreen", ["structure"])],
    ["/w/:ws/trash", lazy(() => import("./screens/trash.js"), "trashScreen")],
    // The analytics screen is gone (docs/036): its old address opens the workspace.
    ["/w/:ws/analytics", () => app.router.go(ws, { replace: true })],
    ["/w/:ws/people", lazy(() => import("./screens/people/members.js"), "MembersScreen")],
    ["/w/:ws/positions", lazy(() => import("./screens/people/positions.js"), "PositionsScreen")],
    ["/w/:ws/roles", lazy(() => import("./screens/people/roles.js"), "RolesScreen")],
    ["/w/:ws/access", lazy(() => import("./screens/people/access.js"), "AccessScreen")],
    ["/w/:ws/access/explain", lazy(() => import("./screens/people/explain.js"), "ExplainScreen")],
    ["/w/:ws/journal", lazy(() => import("./screens/people/journal.js"), "JournalScreen")],
  ],
  ws,
  () => {
    asked += 1;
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

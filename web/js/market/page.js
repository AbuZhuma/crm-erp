// The marketplace's pages (docs/072): the server gives one page; this draws its view.

import { load } from "../core/i18n.js";
import { el, fill } from "../core/dom.js";
import { errorText } from "../core/errors.js";
import { showList } from "./list.js";
import { showBuild } from "./build.js";
import { showCollection } from "./collection.js";
import { showMine } from "./mine.js";
import { showAdmin } from "./admin.js";

const root = document.getElementById("market");
const VIEWS = {
  list: () => showList(root),
  build: () => showBuild(root, root.dataset.id),
  collection: () => showCollection(root),
  mine: () => showMine(root),
  admin: () => showAdmin(root),
};

async function start() {
  await load(root.dataset.version, root.dataset.lang);
  try {
    await (VIEWS[root.dataset.view] ?? VIEWS.list)();
  } catch (e) {
    fill(root, el("p", { class: "message message-error" }, errorText(e)));
  }
}

start();

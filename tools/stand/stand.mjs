// Helpers for check scenarios on the stand (docs/041): a signed-in headless Firefox and
// the ids seed.py made. A scenario:
//
//   import { open } from "./stand.mjs";
//   const s = await open({ width: 1280, height: 800 });
//   try {
//     await s.go(`/w/${s.env.workspaces.funding}`);
//     await s.click(`document.querySelector(".sidebar a")`);
//     await s.shot("funding");            // ~/.cache/crm-stand/shots/funding.png
//   } finally {
//     await s.done();                     // prints console errors, closes Firefox
//   }
import { mkdirSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { launch, sleep } from "./bidi.mjs";

export { sleep };

const DIR = process.env.CRM_STAND_DIR ?? `${homedir()}/.cache/crm-stand`;

export async function open({ width = 1280, height = 800, lang = "ru", port = 9300 + Math.floor(Math.random() * 600) } = {}) {
  const env = JSON.parse(readFileSync(`${DIR}/env.json`, "utf8"));
  const host = new URL(env.base).hostname;
  const b = await launch({ port, width, height });
  await b.go(`${env.base}/healthz`);
  await b.cookie("crm_sid", env.cookie, host);
  await b.go(`${env.base}/lang/${lang}`);
  b.errors.length = 0; // only errors of the stand's own pages count
  const shots = `${DIR}/shots`;
  mkdirSync(shots, { recursive: true });

  return {
    env,
    browser: b,
    eval: (js) => b.eval(js),
    keys: (values) => b.keys(values),
    /** Open a path of the stand and give the client a moment to draw. */
    async go(path, wait = 1200) {
      await b.go(env.base + path);
      await sleep(wait);
    },
    /** A real mouse click in the middle of the element the expression gives. */
    async click(js, wait = 400) {
      const at = await b.eval(`(() => { const e = ${js}; if (!e) return null; e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect(); return (r.x + r.width / 2) + "," + (r.y + r.height / 2); })()`);
      if (!at) throw new Error(`nothing to click: ${js}`);
      const [x, y] = at.split(",").map((n) => Math.round(Number(n)));
      await b.pointer([{ type: "pointerMove", x, y }, { type: "pointerDown", button: 0 }, { type: "pointerUp", button: 0 }]);
      await sleep(wait);
    },
    /** Type text into whatever has focus. */
    async type(text) {
      await b.keys([...text]);
    },
    /** A screenshot of the whole page; returns its path. */
    async shot(name) {
      const path = `${shots}/${name}.png`;
      await b.shot(path);
      return path;
    },
    async done() {
      if (b.errors.length) console.log("console errors:", b.errors);
      else console.log("console errors: none");
      await b.close();
    },
  };
}

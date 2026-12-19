// The service worker of the site (sw.js): registered once, then checked for a new build
// every 30 minutes and after every reconnect (a deploy restarts the server). A new
// build of the same version as this page takes over quietly; one newer than the page
// waits until the person presses "Update", since a reload in the middle of work loses
// what is being typed.

const CHECK_MS = 30 * 60_000;

/** The build of a waiting worker, asked through a message channel. */
function versionOf(worker) {
  return new Promise((resolve) => {
    const ch = new MessageChannel();
    ch.port1.onmessage = (e) => resolve(e.data);
    worker.postMessage({ type: "version" }, [ch.port2]);
    setTimeout(() => resolve(null), 3000);
  });
}

/**
 * `version`: this page's build; `offer(update)`: show "New version · Update", where
 * `update()` switches to it and reloads. `warm`: workspace pages to keep for offline.
 * Resolves to `{ check() }`, or null where service workers are not available.
 */
export async function registerWorker({ version, offer, warm }) {
  if (!("serviceWorker" in navigator)) return null;
  let reg;
  try {
    reg = await navigator.serviceWorker.register("/sw.js", { scope: "/" });
  } catch (e) {
    console.warn("offline: no service worker", e);
    return null;
  }
  const waiting = async (worker) => {
    if (!navigator.serviceWorker.controller) return;
    if ((await versionOf(worker)) === version) return worker.postMessage({ type: "activate" });
    offer(() => {
      navigator.serviceWorker.addEventListener("controllerchange", () => location.reload(), { once: true });
      worker.postMessage({ type: "activate" });
    });
  };
  if (reg.waiting) waiting(reg.waiting);
  reg.addEventListener("updatefound", () => {
    const worker = reg.installing;
    worker?.addEventListener("statechange", () => worker.state === "installed" && waiting(worker));
  });
  const check = () => reg.update().catch(() => {});
  setInterval(check, CHECK_MS);
  navigator.serviceWorker.ready.then((r) => r.active?.postMessage({ type: "warm", urls: warm }));
  return { check };
}

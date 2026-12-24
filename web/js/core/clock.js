// The stopwatch's face (docs/027): "00:42:15", ticking by the server's clock, so a
// computer whose clock is wrong still shows the right time. Shared by the workspace and
// the pages outside it.

/** Seconds as "HH:MM:SS"; past a day the hours go on. */
export function clockText(seconds) {
  const s = Math.max(0, Math.floor(seconds));
  const two = (n) => String(n).padStart(2, "0");
  return `${two(Math.floor(s / 3600))}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
}

/** Past this a stopwatch is likely forgotten: the face says so, the stop warns. */
export const LONG_SECONDS = 4 * 3600;

/**
 * Tick `face` (the time) every second from `startedMs`; `skew` is the server's clock
 * minus this one. Calls `onLong` once the time passes four hours. Returns a stop function.
 */
export function tick(face, startedMs, skew, onLong) {
  let long = false;
  const step = () => {
    const secs = (Date.now() + skew - startedMs) / 1000;
    face.textContent = clockText(secs);
    if (!long && secs >= LONG_SECONDS) {
      long = true;
      onLong?.();
    }
  };
  step();
  const id = setInterval(step, 1000);
  return () => clearInterval(id);
}

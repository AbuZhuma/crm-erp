// «Сегодня» (docs/023): the day its blocks show, read once for all of them on the page.
// The day a person picked is kept in the address (`?day=`); without it, it is their
// today. A mark goes to the server, which finds or makes the one report of a task on a
// day. Blocks that leave tables out (`skip`) filter what they draw.

import * as api from "../core/api.js";
import { styles } from "../ui/styles.js";

/** Blocks asking within this time share one answer. */
const FRESH = 500;
const DAY = 86_400_000;
let cached = null;
const watchers = new Set();

export const pickedDay = () => new URLSearchParams(location.search).get("day");

/** The day's data, shared by the blocks of the page. */
export function read(w) {
  const { store } = w.app;
  const day = pickedDay();
  const key = `${store.ws.id}|${day ?? ""}`;
  const stale = cached && cached.done && Date.now() - cached.at > FRESH;
  if (!cached || cached.key !== key || stale) {
    const promise = api.get(store.path("/today"), day ? [["day", day]] : []);
    const entry = { key, at: Date.now(), promise, done: false };
    cached = entry;
    promise.then(
      () => Object.assign(entry, { done: true, at: Date.now() }),
      () => cached === entry && (cached = null),
    );
  }
  return cached.promise;
}

/** Read the day again at the next ask: something changed. */
export function forget() {
  cached = null;
}

/** Show another day in every block; today drops `?day=`. */
export function setDay(app, day, today) {
  app.router.setQuery({ day: day === today ? null : day });
  forget();
  for (const fn of watchers) fn();
}

/** The block draws again when the day changes; once per drawing. */
export function watch(w) {
  const fn = () => w.reload();
  watchers.add(fn);
  w.onDestroy(() => watchers.delete(fn));
  // A session written by the stopwatch counts in every block of the day.
  const off = w.app.store.on("stopwatch-done", () => {
    forget();
    w.reload();
  });
  w.onDestroy(off);
  styles("today");
}

/** Items of tables the block does not leave out. */
export const shown = (w, list) => list.filter((i) => !(w.block.skip ?? []).includes(i.collection));

/** `YYYY-MM-DD` moved by `n` days. */
export function addDays(iso, n) {
  const d = new Date(Date.UTC(+iso.slice(0, 4), +iso.slice(5, 7) - 1, +iso.slice(8, 10)) + n * DAY);
  return d.toISOString().slice(0, 10);
}

/** Days from `from` to `to`. */
export const daysBetween = (from, to) => Math.round((Date.parse(to) - Date.parse(from)) / DAY);

/** The report of `task` on `day` with `fields`; every block reads the day again. */
export async function mark(w, task, day, fields) {
  const r = await api.put(w.app.store.path("/today/report"), { task: task.record.id, day, fields });
  forget();
  for (const fn of watchers) fn();
  return r;
}

/** The value of a field of a record from the day's answer. */
export const value = (record, id) => record.fields?.[id] ?? record.extra?.[id] ?? null;

/** A record's value of an interface field by code or by role (docs/068). */
export function roleValue(store, item, code) {
  const f = store.fieldFor(item.collection, code);
  return f ? value(item.record, f.id) : null;
}

/** The table name with its section, when names repeat across sections. */
export function tableName(store, collId) {
  const c = store.collections.get(collId);
  if (!c) return "";
  const sec = store.sections.get(c.section_id);
  return sec && sec.name !== c.name ? `${sec.name} · ${c.name}` : c.name;
}

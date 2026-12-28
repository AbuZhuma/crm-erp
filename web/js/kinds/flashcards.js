// Flashcards (docs/078): the cards of today one by one — the front, «Show answer» (space),
// the back and the example, then «Forgot», «Remember», «Easy» (1, 2, 3). The queue of the
// day lives in the block while the page is open, so the reload an answer causes does not
// throw the person back; a forgotten card comes again at the end of it.

import * as api from "../core/api.js";
import { el, fill } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { formatDate } from "../core/format.js";
import { errorText } from "../core/errors.js";
import { toast } from "../ui/toast.js";
import { styles } from "../ui/styles.js";

const ANSWERS = [
  { id: "again", key: "1", label: "cards_again" },
  { id: "good", key: "2", label: "cards_good" },
  { id: "easy", key: "3", label: "cards_easy" },
];

/** The session of the day: what is left to show, whether the back is open. */
function session(w, data) {
  const s = w.state;
  if (s.day !== data.today || !s.queue?.length) {
    s.day = data.today;
    s.queue = [...data.cards];
    s.open = false;
  }
  return s;
}

function counts(data) {
  const parts = [t("cards_due_n", { n: data.due }), t("cards_new_n", { n: data.new_left }), t("cards_known_n", { n: data.known, total: data.total })];
  return el("p", { class: "cards-counts text-muted" }, parts.join(" · "));
}

function finished(w, data) {
  const { lang } = w.app.ctx;
  const next = data.next_due ? t("cards_next", { date: formatDate(data.next_due, lang) }) : null;
  return el("div", { class: "cards-done" }, el("p", {}, t("cards_done")), next ? el("p", { class: "text-muted" }, next) : null);
}

async function answer(w, s, card, choice, redraw) {
  if (s.busy) return;
  s.busy = true;
  try {
    const path = w.app.store.path(`/flashcards/${card.id}/answer`);
    const saved = await api.post(path, { answer: choice, revision: card.revision });
    s.queue.shift();
    if (choice === "again") s.queue.push({ ...card, ...saved });
    s.open = false;
  } catch (e) {
    toast(errorText(e), { kind: "error" });
    // Changed elsewhere: the day's queue is read again.
    if (e.status === 409) s.queue = [];
  } finally {
    s.busy = false;
    redraw();
  }
}

function cardNode(w, s, card, canAnswer, redraw) {
  const show = () => ((s.open = true), redraw());
  const face = el("div", { class: "cards-card" }, el("p", { class: "cards-front" }, card.front ?? "—"));
  if (s.open) {
    face.append(el("p", { class: "cards-back" }, card.back ?? "—"));
    if (card.example) face.append(el("p", { class: "cards-example text-muted" }, card.example));
  }
  const buttons = !s.open
    ? [el("button", { type: "button", class: "btn btn-primary", onclick: show }, t("cards_show"), el("kbd", {}, t("cards_space")))]
    : ANSWERS.map((a) => el("button", { type: "button", class: `btn${a.id === "good" ? " btn-primary" : ""}`, disabled: !canAnswer, onclick: () => answer(w, s, card, a.id, redraw) }, t(a.label), el("kbd", {}, a.key)));
  return [face, el("div", { class: "cards-actions" }, buttons), canAnswer ? null : el("p", { class: "text-muted" }, t("cards_read_only"))];
}

/** Keys of the block: space opens the back, 1–3 answer; not while typing elsewhere. */
function keys(w, s, canAnswer, redraw) {
  const onKey = (e) => {
    if (e.target.closest?.("input, textarea, select, [contenteditable], dialog") || e.ctrlKey || e.metaKey || e.altKey) return;
    const card = s.queue[0];
    if (!card || !w.node?.isConnected) return;
    if (!s.open && (e.key === " " || e.key === "Enter")) {
      e.preventDefault();
      s.open = true;
      redraw();
      return;
    }
    const a = s.open && canAnswer && ANSWERS.find((x) => x.key === e.key);
    if (a) {
      e.preventDefault();
      answer(w, s, card, a.id, redraw);
    }
  };
  document.addEventListener("keydown", onKey);
  w.onDestroy(() => document.removeEventListener("keydown", onKey));
}

export async function load(w) {
  const [data] = await Promise.all([w.data(w.params()), styles("cards")]);
  return data;
}

export function draw(w, data) {
  const s = session(w, data);
  const canAnswer = w.app.store.canCollection("records.update", data.collection) && !w.app.store.archived;
  // The block keeps its node, so a reload after an answer does not move the focus.
  w.node = s.node ??= el("div", { class: "cards" });
  const redraw = () => fill(s.node, counts(data), s.queue.length ? cardNode(w, s, s.queue[0], canAnswer, redraw) : finished(w, data));
  redraw();
  keys(w, s, canAnswer, redraw);
  return s.node;
}

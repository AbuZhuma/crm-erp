// Search on the wiki index (docs/040, docs/066): hides the details that do not match, then
// empty groups, and shows the found counts in the group list. «/» puts the cursor in the
// search, Esc clears it. Without this module the page shows everything.

import { matchesWords } from "./core/text-match.js";

const input = document.querySelector(".wiki-search");
const none = document.querySelector(".wiki-none");
const groups = [...document.querySelectorAll(".wiki-group")];
const navLinks = new Map([...document.querySelectorAll(".wiki-nav-list a")].map((a) => [a.dataset.group, a]));

function apply(query) {
  let found = 0;
  for (const group of groups) {
    // A query that names the group itself shows all of it.
    const whole = query.trim() !== "" && matchesWords(group.querySelector(".wiki-group-title").textContent, query);
    let inGroup = 0;
    for (const li of group.querySelectorAll(".wiki-list li")) {
      const hit = whole || matchesWords(li.textContent, query);
      li.hidden = !hit;
      if (hit) inGroup++;
    }
    group.hidden = inGroup === 0;
    found += inGroup;
    const link = navLinks.get(group.dataset.group);
    if (link) {
      const count = link.querySelector(".wiki-count");
      count.textContent = query.trim() ? inGroup : count.dataset.total;
      link.classList.toggle("is-empty", inGroup === 0);
    }
  }
  none.hidden = found > 0;
}

function typing(target) {
  return target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));
}

if (input) {
  input.hidden = false;
  input.addEventListener("input", () => apply(input.value));
  input.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && input.value) {
      input.value = "";
      apply("");
    }
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "/" && !e.ctrlKey && !e.metaKey && !e.altKey && !typing(e.target)) {
      e.preventDefault();
      input.focus();
    }
  });
  // The browser may restore the text after «back»: show the list for it.
  if (input.value) apply(input.value);
}

// Search on the wiki index (docs/040): hides the details that do not match, then empty
// groups and packages, and shows the found counts in the package list. «/» puts the
// cursor in the search, Esc clears it. Without this module the page shows everything.

import { matchesWords } from "./core/text-match.js";

const input = document.querySelector(".wiki-search");
const none = document.querySelector(".wiki-none");
const packages = [...document.querySelectorAll(".wiki-package")];
const navLinks = new Map([...document.querySelectorAll(".wiki-nav-list a")].map((a) => [a.dataset.package, a]));

function apply(query) {
  let found = 0;
  for (const pkg of packages) {
    // A query that names the package itself shows all of it.
    const whole = query.trim() !== "" && matchesWords(pkg.querySelector(".wiki-package-title").textContent + " " + pkg.dataset.package, query);
    let inPackage = 0;
    for (const group of pkg.querySelectorAll(".wiki-group")) {
      let inGroup = 0;
      for (const li of group.querySelectorAll(".wiki-list li")) {
        const hit = whole || matchesWords(li.textContent, query);
        li.hidden = !hit;
        if (hit) inGroup++;
      }
      group.hidden = inGroup === 0;
      inPackage += inGroup;
    }
    pkg.hidden = inPackage === 0 && !whole;
    found += inPackage;
    const link = navLinks.get(pkg.dataset.package);
    if (link) {
      const count = link.querySelector(".wiki-count");
      count.textContent = query.trim() ? inPackage : count.dataset.total;
      link.classList.toggle("is-empty", inPackage === 0);
    }
  }
  none.hidden = found > 0 || packages.some((p) => !p.hidden);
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

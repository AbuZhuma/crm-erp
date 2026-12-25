// The report builder as a block of a page (docs/036): no data of its own; it asks the
// metrics API itself. Drawn once: when records change the block draws again, and the
// builder keeps what is chosen and counts again instead of starting over.

import { Explorer } from "../screens/explorer.js";
import { styles } from "../ui/styles.js";

/** Its look comes before it is drawn; it reads nothing as a block. */
export const load = () => styles("analytics").then(() => null);

export function draw(w) {
  if (w.state.explorer) {
    w.state.explorer.refresh();
    return w.state.explorer.node;
  }
  const page = w.page?.id ?? "page";
  const explorer = new Explorer(w.app, `${page}:${w.n ?? 0}`);
  w.state.explorer = explorer;
  w.onGone(() => explorer.destroy());
  return explorer.node;
}

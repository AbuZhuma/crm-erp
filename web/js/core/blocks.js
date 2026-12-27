// What a page block shows (docs/070): a widget or view settings it keeps itself, or a
// ready one of the catalog by ID, as blocks saved before name them.

/** Is the block a widget: one of the catalog by ID, or one kept whole? */
export const isWidget = (block) => Boolean(block?.widget || block?.def);

/** The widget a block shows, shaped as the catalog's widgets are. */
export function widgetOf(store, block) {
  const d = block?.def;
  if (!d) return store.catalog.widgets.find((w) => w.id === block?.widget) ?? null;
  return {
    id: null,
    title: d.title,
    widget_kind: d.kind,
    targets: d.targets ?? [],
    series: d.series ?? [],
    lines: d.lines ?? [],
    source: d.source ?? null,
    chart: d.chart ?? "line",
    ratio: d.ratio ?? null,
    transform: d.transform ?? null,
    metrics: d.metrics ?? [],
  };
}

/** A metric a widget's series names: kept with the widget, else of the catalog. */
export function metricOf(store, def, id) {
  return def?.metrics?.find((m) => m.id === id) ?? store.catalog.metrics.find((m) => m.id === id) ?? null;
}

/** The view of a view block with the block's own status field and CSV format over it. */
export function viewOf(store, block) {
  const view = store.views.get(block?.view);
  if (!view) return null;
  return { ...view, badge: block.badge ?? view.badge ?? null, export: block.export ?? view.export ?? null };
}

/** The form a block opens records with: groups it keeps, else a form's ID, else none. */
export const formOf = (block) => block?.groups ?? block?.form ?? null;

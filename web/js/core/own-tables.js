/**
 * Own tables (docs/056): a structure made in the interface. It reads as a schema of its
 * own, named like the collection, implementing nothing.
 */
export function ownSchema(c) {
  return { id: c.schema, package: "own", title: { ru: c.name, en: c.name }, implements: c.own.implements ?? [], fields: c.own.fields };
}

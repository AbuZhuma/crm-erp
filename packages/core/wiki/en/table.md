# Table

A view kind: records as rows, fields as columns. Columns can be sorted, resized and reordered, and values edited right in a cell. Only visible rows are in the DOM, so the table stays fast with tens of thousands of records.

A view of this kind sets `columns` (fields and the `@owner`, `@created_at`, `@updated_at` columns), `sort` and default `filters`.

# Notebook

A view kind: one long text of every record of a table, one after another, parted by a
choice field.

First come cards: the options of «Group by», each with how many texts are written. A card
opens the feed: that option's written texts one after another, the records listed on the left, a
click scrolling to the text. Texts are changed right in the feed and save by themselves,
like the notebook on a record's page. «+ Record» adds a record with the option chosen.

Settings of the block:

- `text` — which long text it shows; without it, the field with the «Notebook» option,
  else the first long text;
- `group_by` — the choice field it is parted by; without it, the first choice field;
- `sort` — the order of the feed; without it, the first required text.

A notebook block may show a table of another section of the same workspace.

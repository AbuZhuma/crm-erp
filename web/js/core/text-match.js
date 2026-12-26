// Text search by words (docs/040): every word of the query is somewhere in the text,
// case and «ё» aside, in any order.

/** Lower case, «ё» as «е», runs of spaces as one. */
export function fold(text) {
  return String(text ?? "")
    .toLocaleLowerCase()
    .replaceAll("ё", "е")
    .replace(/\s+/g, " ")
    .trim();
}

/** Whether each word of `query` is in `text`; an empty query matches everything. */
export function matchesWords(text, query) {
  const hay = fold(text);
  return fold(query)
    .split(" ")
    .filter(Boolean)
    .every((word) => hay.includes(word));
}

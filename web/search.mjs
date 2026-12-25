// Rank subsequence matches, preferring contiguous and early characters.
export function score(label, query) {
  const text = label.toLowerCase();
  const needle = query.trim().toLowerCase();
  if (!needle) return 0;
  let position = -1;
  let points = 0;
  for (const char of needle) {
    const next = text.indexOf(char, position + 1);
    if (next < 0) return null;
    points += next === position + 1 ? 5 : 0;
    points -= next - position - 1;
    position = next;
  }
  return points;
}

// Query prefix → entry kind reported by the backend.
const KIND_PREFIXES = {
  img: "image",
  image: "image",
  code: "code",
  url: "url",
  link: "url",
  text: "text",
};

// "code: fetch" → { kind: "code", text: "fetch" }. Unknown prefixes are search text.
export function parseQuery(query) {
  const match = /^\s*([a-z]+):\s*/i.exec(query);
  const kind = match && KIND_PREFIXES[match[1].toLowerCase()];
  return kind
    ? { kind, text: query.slice(match[0].length) }
    : { kind: null, text: query };
}

// Ranks below every label match, so text found in an image comes last.
const OCR_RANK = -1e9;

// Every query word appears in the OCR text. A fuzzy subsequence would match
// almost any query against a screenful of text, so OCR needs whole words.
function ocrMatches(ocr, text) {
  if (!ocr) return false;
  const words = text.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const haystack = ocr.toLowerCase();
  return words.length > 0 && words.every((word) => haystack.includes(word));
}

function rank(entry, text) {
  const label = score(entry.label, text);
  if (label !== null) return label;
  return ocrMatches(entry.ocr, text) ? OCR_RANK : null;
}

// Equal matches: newest copy first. Entries without a copy time come last.
function byNewest(a, b) {
  const known = (entry) => Number.isFinite(entry.copiedAt);
  if (known(a) && known(b)) return b.copiedAt - a.copiedAt;
  return known(b) - known(a);
}

export function filterEntries(entries, query) {
  const { kind, text } = parseQuery(query);
  // With no search text the list keeps history order (newest first).
  const searching = text.trim() !== "";
  return entries
    .filter((entry) => !kind || entry.kind === kind)
    .map((entry, index) => ({ entry, index, rank: rank(entry, text) }))
    .filter(({ rank }) => rank !== null)
    .sort(
      (a, b) =>
        b.rank - a.rank ||
        (searching && byNewest(a.entry, b.entry)) ||
        a.index - b.index,
    )
    .map(({ entry }) => entry);
}

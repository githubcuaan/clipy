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
  return kind ? { kind, text: query.slice(match[0].length) } : { kind: null, text: query };
}

export function filterEntries(entries, query) {
  const { kind, text } = parseQuery(query);
  return entries
    .filter((entry) => !kind || entry.kind === kind)
    .map((entry, index) => ({ entry, index, rank: score(entry.label, text) }))
    .filter(({ rank }) => rank !== null)
    .sort((a, b) => b.rank - a.rank || a.index - b.index)
    .map(({ entry }) => entry);
}

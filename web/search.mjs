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

export function filterEntries(entries, query) {
  return entries.map((entry, index) => ({
    entry, index, rank: score(entry.label, query),
  })).filter(({ rank }) => rank !== null)
    .sort((a, b) => b.rank - a.rank || a.index - b.index)
    .map(({ entry }) => entry);
}

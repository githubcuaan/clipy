// Split highlighted tokens into lines so each can get a line number.
export function splitLines(tokens) {
  const lines = [[]];
  for (const token of tokens) {
    token.text.split("\n").forEach((part, index) => {
      if (index > 0) lines.push([]);
      if (part) lines[lines.length - 1].push({ text: part, kind: token.kind });
    });
  }
  if (lines.length > 1 && lines[lines.length - 1].length === 0) lines.pop();
  return lines;
}

function plural(count, word) {
  return `${count} ${word}${count === 1 ? "" : "s"}`;
}

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

export function renderPreview(container, label, result, meta) {
  label.textContent = "";
  if (meta) meta.textContent = "";
  if (result.kind === "code") {
    label.textContent = result.language;
    if (meta) meta.textContent = `${plural(result.lines, "line")} · ${plural(result.chars, "char")}`;
    container.replaceChildren(...splitLines(result.tokens).map((parts, index) => {
      const content = element("span", "line-content");
      content.append(...parts.map((token) =>
        element("span", token.kind ? `syntax-${token.kind}` : "", token.text)));
      const row = element("div", "code-line");
      row.append(element("span", "line-number", String(index + 1)), content);
      return row;
    }));
  } else if (result.kind === "image") {
    label.textContent = "image";
    const image = document.createElement("img");
    image.src = result.src;
    image.alt = "Clipboard image";
    image.onload = () => {
      if (meta) meta.textContent = `${image.naturalWidth}×${image.naturalHeight}`;
    };
    container.replaceChildren(image);
  } else {
    label.textContent = "text";
    if (meta) meta.textContent = `${plural(result.lines, "line")} · ${plural(result.chars, "char")}`;
    container.textContent = result.content;
  }
}

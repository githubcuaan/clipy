export function renderPreview(container, label, result) {
  label.textContent = "";
  if (result.kind === "code") {
    label.textContent = result.language;
    container.replaceChildren(...result.tokens.map((token) => {
      const span = document.createElement("span");
      span.textContent = token.text;
      if (token.kind) span.className = `syntax-${token.kind}`;
      return span;
    }));
  } else if (result.kind === "image") {
    const image = document.createElement("img");
    image.src = result.src;
    image.alt = "Clipboard image";
    container.replaceChildren(image);
  } else {
    container.textContent = result.content;
  }
}

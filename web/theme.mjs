// CSS variable -> Caelestia scheme color. Variables missing from the scheme keep their defaults.
// Code and syntax highlighting colors are deliberately absent: they stay Catppuccin.
const VARIABLES = {
  "--bg": "surface",
  "--line": "outlineVariant",
  "--row": "surfaceContainerHigh",
  "--row-hover": "surfaceContainer",
  "--kbd-bg": "surfaceContainerLow",
  "--text": "onSurface",
  "--text-soft": "onSurfaceVariant",
  "--dim": "onSurfaceVariant",
  "--faint": "outline",
  "--accent": "primary",
  "--danger": "error",
};

// CSS variable -> [scheme color, alpha] for translucent tints.
const TINTS = {
  "--accent-soft": ["primary", 0.14],
  "--danger-soft": ["error", 0.12],
};

const HEX = /^[0-9a-f]{6}$/i;

function rgba(hex, alpha) {
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16));
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

export function applyScheme(root, colours) {
  if (!root?.style || !colours || typeof colours !== "object") return;
  const valid = (name) => (HEX.test(colours[name] ?? "") ? colours[name] : null);
  for (const [variable, name] of Object.entries(VARIABLES)) {
    const hex = valid(name);
    if (hex) root.style.setProperty(variable, `#${hex}`);
  }
  for (const [variable, [name, alpha]] of Object.entries(TINTS)) {
    const hex = valid(name);
    if (hex) root.style.setProperty(variable, rgba(hex, alpha));
  }
}

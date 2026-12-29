// Looks: the CSS of an in-page Download button for each site, shaped like that site's own buttons, in its light or
// dark mode, and of the overlay on any other page's video (ADR-0035). The overlay and the tips are Scrappy's own: they
// have the app's look, with its colors written out, as iro-ui isn't on the page. It lives in the button's shadow root,
// so the page can't restyle it.

// ── Types ─────────────────────────────────
/** Which site's buttons it copies; `overlay` floats over a video. */
export type Look = "youtube" | "shorts" | "soundcloud" | "x" | "clip" | "overlay";

// ── Constants ─────────────────────────────
/** Shared by every look: a reset, the icon, the spinner and the tip that shows a state's reason. */
const BASE = `
:host { all: initial; position: relative; display: inline-flex; vertical-align: middle; }
button {
  all: unset; box-sizing: border-box; display: inline-flex; align-items: center; justify-content: center; gap: 6px;
  cursor: pointer; white-space: nowrap; transition: background-color 0.15s, color 0.15s;
}
button:focus-visible { outline: 2px solid currentColor; outline-offset: 2px; }
svg { flex: none; width: 20px; height: 20px; fill: none; stroke: currentColor; stroke-width: 2;
  stroke-linecap: round; stroke-linejoin: round; }
[data-state="idle"] svg { stroke-width: 3.15; }
.dim { opacity: 0.4; }
[data-state="sending"] svg { animation: spin 0.9s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }
.tip {
  position: absolute; bottom: calc(100% + 6px); left: 50%; z-index: 1; width: max-content; max-width: 260px;
  padding: 4px 8px; border-radius: 8px; border: 1px solid var(--tip-line); background: var(--tip); color: var(--tip-ink);
  box-shadow: 0 2px 6px rgb(0 0 0 / 0.08), 0 12px 28px -8px rgb(0 0 0 / 0.24);
  font: 450 12px/1.5 "Segoe UI Variable Text", system-ui, sans-serif; white-space: normal; transform: translateX(-50%);
  opacity: 0; pointer-events: none; transition: opacity 0.15s;
}
:host(:hover) .tip, button:focus-visible + .tip { opacity: 1; }
`;
/** The tip's colors: clean's floating surface, its line and its text. */
const TIP = {
  light: ":host { --tip: rgb(255 255 255); --tip-line: rgb(237 237 237); --tip-ink: rgb(23 23 23); }",
  dark: ":host { --tip: rgb(32 32 32); --tip-line: rgb(54 54 54); --tip-ink: rgb(237 237 237); }",
};

/** A round button with its word under it, in a column of them beside a video. */
const column = (size: number, icon: number) => `
  button { flex-direction: column; gap: 4px; width: ${size}px; font: 400 12px/18px Roboto, Inter, Arial, sans-serif;
    color: var(--ink); }
  svg { box-sizing: border-box; width: ${size}px; height: ${size}px; padding: ${(size - icon) / 2}px; border-radius: 50%;
    background: var(--fill); }
  button:hover svg { background: var(--hover); }`;

const LOOKS: Record<Look, { light: string; dark: string; shape: string }> = {
  youtube: {
    shape: `:host { margin-left: 8px; }
      button { height: 36px; padding: 0 16px 0 12px; border-radius: 18px; font: 500 14px Roboto, Arial, sans-serif;
        background: var(--fill); color: var(--ink); }
      button:hover { background: var(--hover); }`,
    light: ":host { --fill: rgb(0 0 0 / 0.05); --hover: rgb(0 0 0 / 0.1); --ink: rgb(15 15 15); }",
    dark: ":host { --fill: rgb(255 255 255 / 0.1); --hover: rgb(255 255 255 / 0.2); --ink: rgb(241 241 241); }",
  },
  shorts: {
    shape: `:host { margin-top: 12px; } ${column(48, 24)}`,
    light: ":host { --fill: rgb(0 0 0 / 0.05); --hover: rgb(0 0 0 / 0.1); --ink: rgb(15 15 15); }",
    dark: ":host { --fill: rgb(255 255 255 / 0.1); --hover: rgb(255 255 255 / 0.2); --ink: rgb(241 241 241); }",
  },
  soundcloud: {
    shape: `:host { margin-right: 8px; }
      button { height: 32px; padding: 6px 12px; border-radius: 4px;
        font: 600 14px system-ui, -apple-system, "Segoe UI", Roboto, sans-serif; background: var(--fill); color: var(--ink); }
      button:hover { background: var(--hover); }
      svg { width: 16px; height: 16px; }`,
    light: ":host { --fill: rgb(242 242 242); --hover: rgb(229 229 229); --ink: rgb(18 18 18); }",
    dark: ":host { --fill: rgb(48 48 48); --hover: rgb(64 64 64); --ink: rgb(255 255 255); }",
  },
  x: {
    shape: `button { width: 36px; height: 36px; border-radius: 9999px; color: var(--ink); }
      button:hover { background: rgb(29 155 240 / 0.1); color: rgb(29 155 240); }
      svg { width: 19px; height: 19px; }
      .label { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }`,
    light: ":host { --ink: rgb(83 100 113); }",
    dark: ":host { --ink: rgb(113 118 123); }",
  },
  clip: {
    shape: column(40, 20),
    light: ":host { --fill: rgb(0 0 0 / 0.05); --hover: rgb(0 0 0 / 0.1); --ink: rgb(14 14 16); }",
    dark: ":host { --fill: rgb(83 83 95 / 0.38); --hover: rgb(83 83 95 / 0.55); --ink: rgb(239 239 241); }",
  },
  overlay: {
    // The app's graphite button, with a thin light edge that keeps it apart from a dark picture.
    shape: `button { height: 32px; padding: 0 14px 0 12px; border-radius: 16px; background: rgb(51 51 51 / 0.92);
        color: rgb(255 255 255); font: 500 13px "Segoe UI Variable Text", system-ui, -apple-system, sans-serif;
        box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.14), 0 1px 3px rgb(0 0 0 / 0.3); }
      button:hover { background: rgb(72 72 72 / 0.96); }
      svg { width: 16px; height: 16px; }
      .tip { top: calc(100% + 6px); bottom: auto; left: auto; right: 0; transform: none; }`,
    light: "",
    dark: "",
  },
};

// ── Public API ────────────────────────────
/** The CSS for one look, light or dark. */
export function lookCss(look: Look, dark: boolean): string {
  const { shape, light, dark: darkColors } = LOOKS[look];
  return BASE + (dark ? TIP.dark : TIP.light) + shape + (dark ? darkColors : light);
}

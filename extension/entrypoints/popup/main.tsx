// Entry: loads iro-ui's clean style, the app's own, and mounts the popup inside IroRoot, light or dark as the browser is.

import "iro-ui/styles/clean.css";
import "./popup.css";
import { IroRoot } from "iro-ui";
import { StrictMode, useSyncExternalStore } from "react";
import { createRoot } from "react-dom/client";
import { Popup } from "./Popup";

// ── Constants ─────────────────────────────
const DARK = window.matchMedia("(prefers-color-scheme: dark)");

// ── Private helpers ───────────────────────
function onThemeChange(changed: () => void) {
  DARK.addEventListener("change", changed);
  return () => DARK.removeEventListener("change", changed);
}

function Themed() {
  const dark = useSyncExternalStore(onThemeChange, () => DARK.matches);
  return (
    <IroRoot styleName="clean" theme={dark ? "dark" : "light"} className="popup">
      <Popup />
    </IroRoot>
  );
}

// ── Setup ─────────────────────────────────
createRoot(document.getElementById("root") as HTMLElement).render(
  <StrictMode>
    <Themed />
  </StrictMode>,
);

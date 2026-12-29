// Twitch: a Download button under Share beside a clip, sending the clip's link (ADR-0035, ADR-0049).

import { postLink } from "./posts";
import type { Site } from "./site";

// ── Constants ─────────────────────────────
// Twitch names its buttons for its own numbers: the same in every language.
const SHARE = "[data-a-target='clip-feed-share-button']";
const MORE = "[data-a-target='clip-feed-more-button']";

// ── Private helpers ───────────────────────
/** What holds `share` in the column of buttons, a few wrappers up: the last one without the button below it. */
function columnItem(share: Element): Element | null {
  let item = share;
  while (item.parentElement && !item.parentElement.querySelector(MORE)) item = item.parentElement;
  return item.parentElement && item;
}

// ── Public API ────────────────────────────
export const twitch: Site = {
  look: "clip",
  covers: (host) => host === "twitch.tv" || host.endsWith(".twitch.tv"),
  dark: () => document.documentElement.classList.contains("tw-root--theme-dark"),
  places: () => {
    const share = document.querySelector(SHARE);
    const anchor = share && columnItem(share);
    const url = postLink(location.href);
    return anchor && url ? [{ anchor, put: "after", url, title: null }] : [];
  },
};

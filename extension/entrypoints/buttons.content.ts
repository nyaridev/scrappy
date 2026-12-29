// Buttons: adds Download buttons to pages (ADR-0035, ADR-0049). A supported site (`lib/sites/`) gets them in its own
// places and look, kept up as the page changes without reloading; every site, and every frame in it, gets the overlay on
// the videos that have none.

import { makeButton, type PageButton } from "../lib/buttons/button";
import { watchVideos } from "../lib/buttons/overlay";
import { SITES } from "../lib/sites";
import type { Site } from "../lib/sites/site";

// ── Constants ─────────────────────────────
/** A busy page changes many times a second: places are looked for again at most this often. */
const SETTLE_MS = 400;

// ── Private helpers ───────────────────────
/** Puts the site's buttons in their places. Returns whether one of them that shows sends `url`. */
function watchSite(site: Site): (url: string) => boolean {
  // Each anchor's buttons, by format: an anchor can hold MP4 and MP3.
  const placed = new WeakMap<Element, Map<string, PageButton>>();
  let links = new Map<HTMLElement, string | null>();
  let waiting = 0;

  function update() {
    waiting = 0;
    const dark = site.dark();
    const now = new Map<HTMLElement, string | null>();
    for (const { anchor, put, look, url, title, format } of site.places()) {
      const buttons = placed.get(anchor) ?? new Map<string, PageButton>();
      placed.set(anchor, buttons);
      let button = buttons.get(format?.preset ?? "");
      if (button?.host.isConnected) button.aim({ url, title, format });
      else {
        button = makeButton(look ?? site.look, dark, { url, title, format });
        buttons.set(format?.preset ?? "", button);
        if (put === "append") anchor.append(button.host);
        else if (put === "before") anchor.before(button.host);
        else anchor.after(button.host);
      }
      now.set(button.host, url);
    }
    links = now;
  }

  new MutationObserver(() => {
    if (!waiting) waiting = window.setTimeout(update, SETTLE_MS);
  }).observe(document.body, { childList: true, subtree: true });
  update();
  return (url) => [...links].some(([host, link]) => link === url && host.getClientRects().length > 0);
}

export default defineContentScript({
  matches: ["<all_urls>"],
  runAt: "document_idle",
  allFrames: true,
  main() {
    // A site's own places are on its pages, not in its players on others.
    const site = window === window.top ? SITES.find((one) => one.covers(location.hostname)) : undefined;
    watchVideos(site ? watchSite(site) : () => false);
  },
});

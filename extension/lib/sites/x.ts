// X: a Download button before Share on each post that holds a video, sending the post's link (ADR-0035). It finds the
// buttons by role and test id, which outlast X's class names and are the same in every language.

import { postLink } from "./posts";
import { darkBackground, type Place, type Site } from "./site";

// ── Public API ────────────────────────────
export const x: Site = {
  look: "x",
  covers: (host) => ["x.com", "twitter.com", "mobile.x.com", "mobile.twitter.com"].includes(host),
  dark: darkBackground,
  places: () => {
    const places: Place[] = [];
    for (const post of document.querySelectorAll("article")) {
      if (!post.querySelector("video")) continue;
      // Reply is the first of the post's buttons, and Share the last.
      const row = post.querySelector("[data-testid='reply']")?.closest("[role='group']");
      const share = [...(row?.querySelectorAll("button[aria-label]") ?? [])].at(-1);
      const url = [...post.querySelectorAll<HTMLAnchorElement>("a[href*='/status/']")]
        .map((link) => postLink(link.href))
        .find(Boolean);
      if (share && url) places.push({ anchor: share, put: "before", url, title: null });
    }
    return places;
  },
};

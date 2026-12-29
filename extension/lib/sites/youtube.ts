// YouTube: MP4 and MP3 buttons at the end of a video's action row (Like, Share…): a watch or live page's, a Short's
// beside it, and YouTube Music's player bar. They send the video's own link, so a video opened from a playlist downloads
// alone (ADR-0035, ADR-0043, ADR-0049).

import type { Look } from "../buttons/looks";
import { postLink } from "./posts";
import type { Site } from "./site";

// ── Constants ─────────────────────────────
/** Each kind of page's action row, and the look its buttons have when it's not a row of pills. */
const ROWS: { path: RegExp; row: string; look?: Look }[] = [
  { path: /^\/shorts\//, row: "reel-action-bar-view-model", look: "shorts" },
  { path: /^\/(?:watch|live)\b/, row: "ytd-watch-metadata #top-level-buttons-computed" },
  { path: /^\/watch\b/, row: "ytmusic-player-bar .middle-controls-buttons" },
];
/** The app's presets the two buttons send. */
const FORMATS = [
  { label: "MP4", preset: "editor-mp4" },
  { label: "MP3", preset: "mp3" },
];

// ── Public API ────────────────────────────
export const youtube: Site = {
  look: "youtube",
  covers: (host) => host === "youtube.com" || host.endsWith(".youtube.com"),
  // YouTube Music is always dark.
  dark: () => document.documentElement.hasAttribute("dark") || location.hostname === "music.youtube.com",
  places: () => {
    const url = postLink(location.href);
    if (!url) return [];
    const title = document.querySelector("ytd-watch-metadata h1")?.textContent?.trim() || null;
    return ROWS.filter(({ path }) => path.test(location.pathname)).flatMap(({ row, look }) =>
      [...document.querySelectorAll(row)].flatMap((anchor) =>
        FORMATS.map((format) => ({ anchor, put: "append" as const, look, url, title, format })),
      ),
    );
  },
};

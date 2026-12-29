# ADR-0049: A button on every video, sending its own page

**Status:** Accepted
**Date:** 2026-12-29
**Amends:** ADR-0035 (where buttons go, and the overlay), ADR-0042 (embeds)

## Context

Trying the extension on real sites showed videos without a button, or with one that sends the wrong thing:

- A site with a file in `lib/sites/` got its named places and nothing else. YouTube Shorts, `/live/` links, previews and
  YouTube Music had no button, and Twitch clips lost theirs when Twitch changed its page.
- X's and Twitch's buttons were found by an English label ("Share"), so not in another language.
- Players inside a web component (archive.org, Reddit) weren't seen, and of players in another site's frame only
  YouTube's.
- In a feed, the overlay sent the page (the feed) or the tab's best stream, which may be another post's. On Facebook it
  sent a file link that soon expires.

## Decision

- **The overlay runs on every site.** Where a site's own button for the same video shows, the overlay stays away. A site
  whose markup changed still has a button over its videos.
- **The script runs in every frame,** so any embedded player gets the overlay inside its own frame. The special case for
  YouTube's frames goes.
- **Videos in web components are found** through the shadow roots under the pointer.
- **A video's own page is sent when the site has one.** `lib/sites/posts.ts` lists, per site, what a post's link looks
  like (`/shorts/<id>`, `/reel/<id>`), for the sites yt-dlp or gallery-dl reads. The link is the one around the video, else the only one in its post, else the
  page's. Where several posts surround a `blob:` video and none is told apart, it gets no button: the wrong video is
  worse than none.
- **The button moves aside** when a player has its own controls in that corner: to the left one, else lower.
- **For any other site** it's as before: the video's file, else the background script asks the app about the page, now
  first about the frame's own. A file goes with the headers the page loaded it with.
- **Shorts, live pages and YouTube Music have MP4 and MP3** in their own rows, as the watch page does.
- **Places are found without words:** by element names, test ids and link shapes, never by a label a language changes.

## Options considered

- **A file per site for the missing ones:** native-looking buttons, but each breaks on its own, and it never covers
  "any other site".
- **Asking the app which link is a video:** it knows the sites, but not which of a feed's links belongs to the video
  under the pointer.

## Consequences

- **Easier:** a new site needs one line in `posts.ts`, or nothing.
- **Harder:** `posts.ts` holds link shapes of about 20 sites. They change rarely, and on a missing one the app is asked
  about the page.
- **Cost:** the script loads in every frame. It adds one pointer listener there, and builds its button only once the
  pointer is on a video.
- **Rules:** `extension.md`.

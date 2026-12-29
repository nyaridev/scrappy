// Posts: what the link of one video, reel or post looks like on the sites that have a page for each, and which of them a
// video on the page belongs to (ADR-0049). A feed's own link would send the feed, or another post's video.

// ── Types ─────────────────────────────────
interface Posts {
  /** The sites' domains; their subdomains count too. */
  hosts: string[];
  /** The start of a post's path and query. */
  path: RegExp;
  /** The link to send, when it isn't that start on the same site. */
  link?: (match: RegExpMatchArray) => string;
  /** The post a box around a video names in another way, where a feed has no links to its posts. */
  named?: (box: Element) => string | null;
}

// ── Constants ─────────────────────────────
/** Only sites whose posts yt-dlp or gallery-dl reads: of any other (Threads), the video's file is the better link. */
const POSTS: Posts[] = [
  {
    hosts: ["youtube.com", "youtube-nocookie.com"],
    // `embed/videoseries` is a playlist's player, as long as an id.
    path: /^\/(?:watch\?(?:.*&)?v=|shorts\/|live\/|embed\/(?!videoseries))([\w-]{11})(?![\w-])/,
    link: ([, id]) => `https://www.youtube.com/watch?v=${id}`,
  },
  { hosts: ["instagram.com"], path: /^(?:\/[\w.]+)?\/(?:p|reel|reels|tv)\/[\w-]{5,}/ },
  {
    hosts: ["tiktok.com"],
    path: /^\/@[\w.-]*\/video\/\d+/,
    // TikTok finds a video by its number alone.
    named: ({ id }) => {
      const [, video] = id.match(/^xgwrapper-\d+-(\d+)$/) ?? [];
      return video ? `https://www.tiktok.com/@/video/${video}` : null;
    },
  },
  {
    hosts: ["facebook.com"],
    path: /^\/(?:reel\/\d+|watch\/?\?(?:.*&)?v=(\d+)|[^/?]+\/videos\/(?:[^/?]+\/)?\d+)/,
    link: ([start, id]) => `https://www.facebook.com${id ? `/watch/?v=${id}` : start}`,
  },
  {
    hosts: ["x.com", "twitter.com"],
    path: /^\/\w+\/status\/\d+/,
    link: ([start]) => `https://x.com${start}`,
  },
  { hosts: ["reddit.com"], path: /^\/(?:r|user)\/[\w-]+\/comments\/\w+/ },
  { hosts: ["bsky.app"], path: /^\/profile\/[^/]+\/post\/\w+/ },
  { hosts: ["twitch.tv"], path: /^\/(?:videos\/\d+|\w+\/clip\/[\w-]+)/ },
  { hosts: ["kick.com"], path: /^\/[\w-]+\/(?:videos\/[\w-]{8,}|clips\/\w+)/ },
  // A video that only plays in other pages has only this link, and an unlisted one its `h`.
  { hosts: ["player.vimeo.com"], path: /^\/video\/\d+(?:\?(?:.*&)?h=\w+)?/ },
  { hosts: ["vimeo.com"], path: /^\/\d{5,}(?:\/\w+)?/ },
  {
    hosts: ["dailymotion.com"],
    path: /^\/(?:embed\/)?video\/(\w+)/,
    link: ([, id]) => `https://www.dailymotion.com/video/${id}`,
  },
  { hosts: ["pinterest.com", "pinterest.co.uk", "pinterest.de", "pinterest.fr"], path: /^\/pin\/(?!create)[\w-]+/ },
  { hosts: ["tumblr.com"], path: /^\/(?:post|[\w-]+)\/\d{8,}/ },
  { hosts: ["linkedin.com"], path: /^\/(?:feed\/update\/urn:li:\w+:\d+|posts\/[\w-]+)/ },
  {
    hosts: ["bilibili.com"],
    path: /^\/(?:en\/)?video\/((?:BV|av)\w+)/,
    link: ([, id]) => `https://www.bilibili.com/video/${id}`,
  },
  { hosts: ["rumble.com"], path: /^\/(?:v\w+-[\w.-]+\.html|embed\/\w+)/ },
  { hosts: ["9gag.com"], path: /^\/gag\/\w+/ },
  { hosts: ["vk.com", "vkvideo.ru"], path: /^\/(?:video|clip)-?\d+_\d+/ },
];
/** On a post's own page, a link belongs to the video when it's in a box at most this much larger than the video. */
const OWN_BOX = 1.3;

// ── Private helpers ───────────────────────
function postsOf(host: string): Posts | undefined {
  return POSTS.find(({ hosts }) => hosts.some((one) => host === one || host.endsWith(`.${one}`)));
}

/** The element around `element`, also out of a web component. */
function around(element: Element): Element | null {
  const root = element.getRootNode();
  return element.parentElement ?? (root instanceof ShadowRoot ? root.host : null);
}

function areaOf(element: Element): number {
  const box = element.getBoundingClientRect();
  return box.width * box.height;
}

// ── Public API ────────────────────────────
/** The post `href` leads to, always written the same way; `null` for any other link. */
export function postLink(href: string): string | null {
  const url = URL.canParse(href) ? new URL(href) : null;
  const posts = url && postsOf(url.hostname);
  const match = posts ? `${url.pathname}${url.search}`.match(posts.path) : null;
  if (!url || !posts || !match) return null;
  return posts.link ? posts.link(match) : `${url.origin}${match[0]}`;
}

/** The post `video` belongs to: the link around it, else the only post linked near it, else the page's own; `null` when
 * there's none, and `several` when it can't be told which one it is. Links to other sites' posts don't count: most of
 * them share the page there. */
export function postOf(video: Element): string | "several" | null {
  const posts = postsOf(location.hostname);
  if (!posts) return null;
  const page = postLink(location.href);
  // An embedded player is that one post, whatever it links to.
  if (page && window !== window.top) return page;
  const own = (link: HTMLAnchorElement) => (postsOf(link.hostname) === posts ? postLink(link.href) : null);
  const most = page ? areaOf(video) * OWN_BOX : Number.POSITIVE_INFINITY;
  for (let box: Element | null = video; box && box !== document.body; box = around(box)) {
    const named = posts.named?.(box) ?? (box instanceof HTMLAnchorElement ? own(box) : null);
    if (named) return named;
    if (areaOf(box) > most) continue;
    const links = new Set(
      [...box.querySelectorAll<HTMLAnchorElement>("a[href]")].map(own).filter((link) => link !== null),
    );
    if (links.size === 1) return [...links][0] ?? null;
    // Several posts: from here on out it can't be told which is the video's.
    if (links.size > 1) return page ?? "several";
  }
  return page;
}

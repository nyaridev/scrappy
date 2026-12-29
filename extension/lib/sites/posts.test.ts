import { describe, expect, it } from "vitest";
import { postLink } from "./posts";

describe("postLink", () => {
  it("writes every link to one YouTube video the same way", () => {
    const watch = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
    for (const link of [
      "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL123&index=2",
      "https://www.youtube.com/watch?app=desktop&v=dQw4w9WgXcQ",
      "https://www.youtube.com/shorts/dQw4w9WgXcQ?feature=share",
      "https://www.youtube.com/live/dQw4w9WgXcQ",
      "https://music.youtube.com/watch?v=dQw4w9WgXcQ&cbrd=1",
      "https://m.youtube.com/watch?v=dQw4w9WgXcQ",
      "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?autoplay=1",
    ])
      expect(postLink(link)).toBe(watch);
  });

  it("leaves out what follows a post's link", () => {
    const links: [string, string][] = [
      ["https://www.instagram.com/nasa/reel/DhgAGfrB7ln/?hl=en", "https://www.instagram.com/nasa/reel/DhgAGfrB7ln"],
      ["https://www.instagram.com/p/DhgAGfrB7ln/liked_by/", "https://www.instagram.com/p/DhgAGfrB7ln"],
      [
        "https://www.tiktok.com/@a.b/video/6748451240264420610?q=1",
        "https://www.tiktok.com/@a.b/video/6748451240264420610",
      ],
      [
        "https://www.facebook.com/watch/?ref=x&v=10153231379946729",
        "https://www.facebook.com/watch/?v=10153231379946729",
      ],
      [
        "https://www.facebook.com/facebook/videos/a-name/123456/",
        "https://www.facebook.com/facebook/videos/a-name/123456",
      ],
      ["https://twitter.com/NASA/status/123/video/1", "https://x.com/NASA/status/123"],
      ["https://www.reddit.com/r/aww/comments/1abc/a_cat/", "https://www.reddit.com/r/aww/comments/1abc"],
      ["https://www.twitch.tv/twitch/clip/Crispy-nPl?filter=clips", "https://www.twitch.tv/twitch/clip/Crispy-nPl"],
      ["https://www.bilibili.com/en/video/BV13x41117TL/", "https://www.bilibili.com/video/BV13x41117TL"],
      ["https://geo.dailymotion.com/embed/video/x5kesuj", "https://www.dailymotion.com/video/x5kesuj"],
      ["https://player.vimeo.com/video/76979871?autoplay=1", "https://player.vimeo.com/video/76979871"],
      ["https://player.vimeo.com/video/76979871?h=ab12&dnt=1", "https://player.vimeo.com/video/76979871?h=ab12"],
    ];
    for (const [link, post] of links) expect(postLink(link)).toBe(post);
  });

  it("refuses feeds, profiles, playlists and other sites", () => {
    for (const link of [
      "https://www.youtube.com/",
      "https://www.youtube.com/@YouTube/shorts",
      "https://www.youtube.com/playlist?list=PL123",
      "https://www.youtube.com/embed/videoseries?list=PL123",
      "https://www.instagram.com/reels/",
      "https://www.tiktok.com/@tiktok",
      "https://x.com/home",
      "https://www.pinterest.com/pin/create/button/?url=x",
      "https://example.com/watch?v=dQw4w9WgXcQ",
      "https://notyoutube.com/watch?v=dQw4w9WgXcQ",
      "javascript:void(0)",
      "",
    ])
      expect(postLink(link)).toBeNull();
  });
});

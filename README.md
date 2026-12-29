<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/banner-dark.png" />
    <img src="assets/brand/banner-light.png" width="100%" alt="Scrappy: keep videos, images and sites from the web" />
  </picture>
</p>

<p align="center">
  <a href="https://github.com/nyaridev/scrappy/releases/latest"><b>Download</b></a> ·
  <a href="#install">Install</a> ·
  <a href="#use">Use</a> ·
  <a href="#browser-extension">Extension</a> ·
  <a href="#develop">Develop</a>
</p>

- Scrappy is a desktop app for Windows, macOS and Linux that saves videos, audio, images and whole sites from the web.
- Everything goes into one folder you pick, as ordinary files, with a gallery to search and play them.
- A browser extension adds a Download button to videos on YouTube, X, SoundCloud, Twitch and other sites.
- There's no account and no tracking.

For example, paste the link of a YouTube playlist into **Download**. Scrappy lists its videos, you tick the ones you want and
pick `MP4 (H.264)`, and they land in your library, ready to play in the **Gallery**.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/app-dark.png" />
    <img src="docs/assets/app-light.png" width="100%" alt="The Gallery: saved videos, images and audio with folders, types and tags" />
  </picture>
</p>

## Install

1. Download the file for your system from the [latest release](https://github.com/nyaridev/scrappy/releases/latest):

   | System | File |
   | --- | --- |
   | Windows 10 or 11 | `-setup.exe` |
   | macOS 13 or newer | `.dmg` |
   | Linux, with a Vulkan or OpenGL driver | `.AppImage` or `.deb` |

2. Open it. The app isn't signed by Microsoft or Apple, so the first time your system asks:
   - **Windows:** choose **More info**, then **Run anyway**.
   - **macOS:** allow it in **System Settings → Privacy & Security**.
3. Choose **Create a library** and pick a folder for everything you save.
4. Let it download its tools: yt-dlp, Deno, gallery-dl and FFmpeg. Scrappy keeps them up to date.

## Use

| Page | What it does |
| --- | --- |
| **Download** | Saves video and audio from a link: one video, a playlist or a profile |
| **Grab** | Lists every video, stream, image and file on a page and the pages it links to, and saves the ones you pick |
| **Scrape** | Copies a site or a single page to read offline, and saves the images and videos you pick from it |
| **Hunt** | Finds images by topic across the web |
| **Gallery** | Shows your library. Search it, find videos by tag, remove duplicates, and blur or hide NSFW files |

## Browser extension

It works in Chrome, Brave, Edge and Firefox. Its button sends a video to the app, and its popup lists a page's videos and
images to pick from.

**In Chrome, Brave or Edge:**

1. In Scrappy, open **Settings → Browser** and choose **Connect browsers**.
2. Choose **Download extension**. Scrappy opens the folder it's in.
3. On your browser's extensions page, turn on **Developer mode**, choose **Load unpacked** and pick that folder.

**In Firefox,** connect the browsers the same way, then load the `-firefox.zip` from the
[latest release](https://github.com/nyaridev/scrappy/releases/latest) as a temporary add-on. Firefox drops it when it closes,
so load it again after a restart.

## Develop

1. Install [Rust](https://rustup.rs), Node 22.18 or newer, and [pnpm](https://pnpm.io).
2. Run `pnpm install`.
3. Run `start-dev.bat` on Windows, or `cargo run -p scrappy`, to build and open the app.

| Command | What |
| --- | --- |
| `pnpm check` | Formats, lints and every test |
| `pnpm smoke` | Checks the real app out of sight, on Windows |
| `pnpm -C extension build` | The extension, in `extension/.output/` |
| `build.bat` | The Windows installer and the extension, in `release/`. Needs [NSIS](https://nsis.sourceforge.io) |

More is in [AGENTS.md](AGENTS.md) and the [decisions](docs/adr/README.md).

## License

[MIT](LICENSE). The NSFW check uses a [model by Marqo](crates/scrappy-nsfw/README.md) under the Apache License 2.0.

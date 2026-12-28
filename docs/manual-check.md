# Manual check

Everything Scrappy does, as one list. `python -B scripts/check.py` and `scripts/smoke.py` cover the logic and the
window's life; this covers how it looks and feels, and what needs the web, a browser or an installer. Run the part a
change touches, and all of it before a release.

Use the real app on data of its own: `cargo run -- --data-dir C:/path/to/test`, with an empty library folder.

## 1. Setup

- [ ] With no library the window shows "Scrappy" with "Create a library" and "Use an existing one". Both open the
      system's folder dialog.
- [ ] A folder for a new library is asked about first, with a line more when it isn't empty. One that's a library already
      is offered as it is. An existing library opens right away; a folder that isn't one offers to create it there.
- [ ] A library folder that's gone says "Library not found" with its path, and a folder that can't be used says so.
- [ ] While a tool is missing, "Download tools" lists yt-dlp, Deno, gallery-dl and FFmpeg with what each is for.
      Download shows each one's progress; Cancel, Skip, Continue and Try again work.

## 2. Window

- [ ] The header is the title bar: the mark and name (Home) at the left, the six views in the window's middle, Downloads,
      Settings and the window buttons at the right. Its empty parts, beside the views too, move the window; a
      double-click maximizes; a side snaps it. In a narrow window the views show without their icons.
- [ ] The mark behind the view's name glides to the next one on a click, an arrow key and a pick from the header's menu.
      In Downloads and Settings none has it.
- [ ] A right click on the header opens the app's own menu: Maximize or Restore down, Minimize, the views, Close, and Quit
      Scrappy while "Close to tray" is on.
- [ ] Corners are round, square when maximized or snapped, with no other line around the window. Every edge resizes it
      smoothly, and what's inside keeps to the edge.
- [ ] It opens, closes and minimizes with its effect, from the X, Alt+F4, the taskbar and the tray. With motion reduced
      in the system it doesn't move.
- [ ] Light and dark follow the system, or the choice in Settings, dialogs and menus too.
- [ ] A view keeps its fields, results and scroll while another shows.
- [ ] A right click on a text field offers Cut, Copy, Paste and Select all; on a selected path or error, Copy.
- [ ] Every control works with the keyboard and has a name for a screen reader.
- [ ] A new version shows a strip under the header with both versions and how many downloads a restart stops: Update and
      restart shows the progress or the error; Later hides it until the next start.

## 3. Home

- [ ] The library's files and size, today, the last 7 and 30 days; up to 4 running downloads, each with Stop, only while
      there are any; the 8 latest as tiles; downloads per day over 30 days; types by size; the 6 top sites. An empty
      library says "No downloads yet" and has a button to Download.
- [ ] A tile opens its file, its button shows it in the folder, a right click offers both. Gallery opens the Gallery.
- [ ] The numbers follow a download that finishes.

## 4. Download

- [ ] Paste a link; Enter or the arrow checks it. A video shows its picture, title, channel, length, site and "About" its
      size, which follows the preset and quality. Enter again downloads it.
- [ ] Preset (video and audio) and Quality start on what Settings names.
- [ ] A playlist or channel lists from its first videos and grows; Stop keeps what it has. A channel's Videos, Shorts and
      the rest are cards with a switch each. Amount takes the first N. "Just this video" checks the one in the link.
- [ ] A card opens the picker: search, sort (7 ways), length, All / Picked / Not picked, Select all and none for what
      shows, 100 a page. Dropped videos aren't downloaded.
- [ ] The ten latest downloads show below; "All downloads" opens Downloads.

## 5. Grab

- [ ] Scan a page: depth 1 to 10, the smallest size, and optionally "Download as found" with kinds, most files and removing
      duplicates. Finds arrive while it scans; Stop keeps them.
- [ ] Finds as a grid or a list, by kind with counts, sorted four ways, paged; each shows its picture, name, size and
      state. Select one, all or none, then download. Remove duplicates works on what's picked.
- [ ] A right click on a find offers the same as its buttons, and Copy link.
- [ ] A page sent with the extension's "Grab all" opens here.

## 6. Scrape

- [ ] Mirror site: depth, pages and delay; the counts run; Stop works; the folder and the first page open.
- [ ] Its images and videos list while it runs, to pick and save with a largest video size.
- [ ] Save page saves one page and opens it.

## 7. Hunt

- [ ] Topic, pack, engines and sites, image kinds with what each means, limits per source, and removing duplicates.
- [ ] Each source shows its state, results read and images saved; a failure says why. Stop works. Find duplicates opens on
      the hunt's folder.
- [ ] Edit packs: rename, add and remove sites, switch one off, any site, hide from the list, create and delete your own.
      A pack that can't be read says so.

## 8. Gallery

- [ ] Everything in the library folder as tiles, more as you scroll, following the folder live. Search runs as you type;
      type and sort (four ways) work; the count follows.
- [ ] The folder sidebar opens, closes and picks folders, with their counts. A right click opens a folder, or deletes a
      downloaded one after asking.
- [ ] A right click on a tile: Open, Show in folder, Delete (asks, for good).
- [ ] Scrolling stays smooth over thousands of files.
- [ ] The viewer shows pictures whole, and plays videos and audio. ← and → go through the files, Escape or a click beside
      the file closes it. Its bar has the name, its place in the list, Open in app, Show in folder and Close.
- [ ] The player: play and pause (Space, K, a click), the seek bar with times, ±10 s (J, L), one frame back or on (, .),
      volume (↑ ↓) and mute (M), kept after a restart, speed 0.25× to 2×, loop, full screen (F, a double-click), Home and
      End. Its controls hide while a video plays and the pointer rests. A file that can't play says so.
- [ ] Leaving the Gallery stops the video; coming back shows the same file.
- [ ] Find duplicates: pictures, audio or both, how alike (three steps), the groups with the best copy marked, pick what
      goes, move it to the trash after asking. Stop works.
- [ ] Copies of a sound: why the best one is, and each plays, pauses and seeks there, one at a time. Another version of a
      song isn't among them.

## 9. Downloads

- [ ] Every download, newest first, 50 a page, by where it came from. Each shows its picture, title, preset or types, state,
      progress, size and saved path; a note shows in orange.
- [ ] Stop, Show in folder, Remove and Clear all; a right click adds Open and Copy link.

## 10. Settings

- [ ] Library: the folder with Copy; Use another folder; Move library with its progress, Stop, and where the old one is.
- [ ] Downloads: how many at once, speed limit, proxy (a wrong one says why); starting preset and quality; the file name
      with its example; subtitles, languages and auto-generated ones; embedding metadata, thumbnail and chapters.
- [ ] Tools: each one's version and state, Download or Update, and updating yt-dlp at start.
- [ ] Browser: remembered sign-ins with Forget; Connect and Disconnect browsers; the extension's files.
- [ ] Views: what Grab, Scrape and Hunt start with, engines, the packs folder, and how alike duplicates are.
- [ ] App: theme, liquid background, the system's title bar (after a restart), version and system, Check now, Check for
      updates, Start with Windows, Close to tray.

## 11. Tray and one copy

- [ ] The tray icon shows the window on a click; its menu has Open Scrappy, Downloads, Settings and Quit Scrappy, in
      the app's look on Windows.
- [ ] On Windows, switching the taskbar between light and dark in the system's settings turns the tray icon and the
      window's taskbar button black or white, without a restart.
- [ ] Closing keeps Scrappy in the tray, or quits it, as Settings says. Hidden, it uses no GPU and next to no CPU.
- [ ] A second start brings the first one forward.
- [ ] Signed in with "Start with Windows" on, it starts in the tray (minimized when "Close to tray" is off).

## 12. Extension

- [ ] After Connect browsers, the popup reads the page, sends its video, images and "Grab all", shares a sign-in, and starts
      Scrappy when it isn't running. The buttons on YouTube, SoundCloud, X and Twitch work.

## 13. Installers and updates

- [ ] `build.bat` makes `release\Scrappy_<version>_x64-setup.exe`. It asks for no administrator, offers "Start Scrappy with
      Windows", and installs over 1.0.3 in the same folder, with one entry in Settings → Apps.
- [ ] From an installed 1.0.3, Update and restart brings the native version, with the library, settings, downloads,
      sign-ins, browser connection and start choice as they were.
- [ ] Uninstalling removes the program and its start entry, and leaves the data and the library.
- [ ] macOS: the window buttons sit in the header, the menu-bar icon works, an update replaces the app. Linux: the AppImage
      and the `.deb` start, show the tray icon and update.

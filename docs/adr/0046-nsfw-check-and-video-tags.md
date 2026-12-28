# ADR-0046: Scrappy checks for NSFW files itself, and keeps a video's tags

**Status:** Accepted
**Date:** 2026-12-28
**Amends:** ADR-0004 (the catalog also knows files that weren't downloaded), ADR-0015 (the Gallery can leave files out)

## Context

The Gallery and Home show everything in the library, also what shouldn't be seen over a shoulder. Sites mark some of it
as for adults, most don't. A video could only be found by its name or folder, while its site often gives it tags.

## Decision

- **A model on this computer looks at each picture,** and at six frames of each video: Marqo's
  `nsfw-image-detection-384`, a small vision transformer. Nothing is sent anywhere. For a video the second highest frame
  counts, so one odd frame doesn't decide. A site's own mark counts too, and what the user says wins over both.
- **NSFW files are blurred, hidden or shown,** in the Gallery and on Home. It starts with blurred: a wrong guess then
  costs a click, not a file that seems gone. A blurred picture is made blurred off the window, which never holds the clear
  one. With "Show" nothing is checked.
- **It works in the background, newest first,** on one core and resting as long as it works. A file is checked again when
  its size or date changes. Until it's checked it shows as it is, unless its site marked it.
- **The model is in the program,** rounded to 8 bits (6 MB instead of 22; on 63 pictures the answers moved by 0.2 points
  of 100 on average). Its code is `crates/scrappy-nsfw`, without dependencies: a crate of its own, as it has to be built
  for speed. Its license, Apache 2.0, goes with every package.
- **A video keeps the tags and categories its site gives it,** as it's downloaded. The Gallery filters by one, and its
  search finds them.
- **The catalog has a table for each,** `nsfw` and `tags`, by path: the Gallery also has files Scrappy didn't download.

## Options considered

- **Mirage** (Cactus), which also describes pictures: found 2 of 15 art nudes where Marqo's found 11, took far longer, and
  its tags were wrong or of no use for 4 of 9 videos. It needs an engine of its own in the program.
- **An ONNX library:** adds more to the program than the model does, for one fixed model of 300 lines.
- **Hide from the start:** files the model is wrong about would look lost.

## Consequences

- **Easier:** the Gallery can be open with others around.
- **Harder:** another model means another `pack.py` and other code.
- **Not covered:** the model misses some (4 of 15 art nudes, a mural and a painting among them) and flags some swimwear. Videos
  downloaded before this have no tags. Search results, finds, the Downloads list and the duplicates aren't covered.
- **Rules:** `overview.md`, `core.md`.

# ADR-0047: The duplicate finder compares audio too, by the sound itself

**Status:** Accepted
**Date:** 2026-12-28
**Amends:** ADR-0009 (duplicate removal covered pictures only)

## Context

Find duplicates compared pictures. A library also gets the same song twice: as MP3 and as Opus, with other tags or
another name, with a second of silence before it. Another version of a song (live, a remix, sped up, an instrumental, a
clean version with a word muted) can be nearly the same and mustn't go to the trash as a copy.

## Decision

- **Two files are copies when their sound matches from start to end,** whatever their format, bitrate, volume, tags,
  name, or the silence around it. When it's unsure, they aren't: a copy that isn't found costs space, a version that's
  taken for a copy costs the file.
- **Each file is heard once.** FFmpeg decodes it to one channel at 11 kHz, and the catalog keeps where its sound starts
  and ends, its loudness over 64 parts, and its bands. That rules out most pairs without reading them again.
- **What's left is compared sample by sample,** put in line to the sample. Each moment is split in 8 bands from 60 Hz to
  4 kHz. The worst moment decides, not the average: an edit is in one place. Three limits: how well the worst moment
  matches, how far a band's level strays, and how far the worst moment is under what's usual in those two files. The last
  tells a muted word from a poor encoder.
- **A file joins a group only when it's the same as the one that's kept,** never through a third file.
- **The best copy** is a lossless one, then the one with the most of the sound kept (an Opus or AAC bitrate counts for
  more than an MP3's), then the longest, then the largest; of two equal lossless ones, the smaller. The page says which of
  these it was. Each copy can be played there.
- **Nothing is heard or compared twice.** The catalog keeps both results until a file's size or date changes. Four files
  at once, as a job with progress and Stop; what was heard until then is kept.
- **After a hunt or a grab only pictures' copies are removed,** as before. Audio goes only from the page, after asking.

## Options considered

- **Chromaprint fingerprints** (in many FFmpeg builds, or as a library): made to find a song's name. They match an
  instrumental or a clean version to its original, which is what mustn't happen here.
- **Comparing the loudness and bands alone:** fast, but a softer voice or a muted word looks the same.
- **A library that decodes audio:** FFmpeg is here already and reads more formats.

`rustfft` (MIT or Apache 2.0) does the transforms. It was in the build already, through `image_hasher`.

## Consequences

- **Easier:** copies of music and recordings go the way copies of pictures do.
- **Harder:** the limits were set on generated songs. On those no other version passed at any of the three steps, down to
  a voice muted for 0.15 seconds; real music may need them tuned.
- **Not covered:** copies under about 64 kbps are mostly left out, as are sounds under a second. A lossless file made from
  an MP3 counts as lossless. Without FFmpeg audio is left out, and the page says so. Videos aren't compared.
- **Rules:** `core.md`.

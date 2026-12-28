//! Marks: what the catalog keeps of a file besides its download (ADR-0046): how likely it's NSFW, its site's own mark and
//! the user's, and a video's tags. By path, as the Gallery also has files that weren't downloaded.

// ── Imports ───────────────────────────────
use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::catalog;
use super::disk::DiskFile;
use super::sounds::drop_sounds;

// ── Constants ─────────────────────────────
/// A file's most tags, and a tag's most characters: some videos carry hundreds, or whole sentences.
const MOST_TAGS: usize = 30;
const LONGEST_TAG: usize = 40;

// ── Types ─────────────────────────────────
/// What the Gallery and Home do with NSFW files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NsfwShow {
    /// As any other; nothing is checked.
    Show,
    #[default]
    Blur,
    Hide,
}

/// How likely a file has to be NSFW to count as it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NsfwStrictness {
    Relaxed,
    #[default]
    Normal,
    Strict,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NsfwOptions {
    pub show: NsfwShow,
    pub strictness: NsfwStrictness,
}

/// What's known of one file.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Mark {
    /// The size and date it had when it was checked; none before.
    checked: Option<(i64, i64)>,
    /// From 0 to 1; none when it couldn't be read.
    score: Option<f32>,
    /// Its site says it's for adults.
    site: bool,
    /// What the user said, which wins.
    mine: Option<bool>,
}

// ── Private helpers ───────────────────────
fn read(e: rusqlite::Error) -> String {
    format!("Can't read the library catalog: {e}")
}

fn write(e: rusqlite::Error) -> String {
    format!("Can't update the library catalog: {e}")
}

fn signed(bytes: u64) -> i64 {
    i64::try_from(bytes).unwrap_or(i64::MAX)
}

/// The tags as they're kept: lowercase, without `#`, each once.
fn clean(tags: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for tag in tags {
        let tag = tag.trim_start_matches('#').split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        if !tag.is_empty() && tag.chars().count() <= LONGEST_TAG && !kept.contains(&tag) {
            kept.push(tag);
        }
    }
    kept.truncate(MOST_TAGS);
    kept
}

impl NsfwStrictness {
    /// The score that counts. On 63 public pictures no everyday one got 0.5, and one got 0.2 (ADR-0046).
    fn least(self) -> f32 {
        match self {
            NsfwStrictness::Relaxed => 0.8,
            NsfwStrictness::Normal => 0.5,
            NsfwStrictness::Strict => 0.2,
        }
    }
}

impl Mark {
    /// The mark in a row, from its column `at`: size, date, score, site, mine.
    pub(super) fn from_row(row: &Row<'_>, at: usize) -> rusqlite::Result<Mark> {
        let (bytes, modified): (Option<i64>, Option<i64>) = (row.get(at)?, row.get(at + 1)?);
        Ok(Mark {
            checked: bytes.zip(modified),
            score: row.get(at + 2)?,
            site: row.get::<_, Option<bool>>(at + 3)?.unwrap_or_default(),
            mine: row.get(at + 4)?,
        })
    }

    pub(super) fn nsfw(&self, strictness: NsfwStrictness) -> bool {
        self.mine.unwrap_or(self.site || self.score.is_some_and(|score| score >= strictness.least()))
    }
}

/// Every mark, by path.
pub(super) fn marks(connection: &Connection) -> Result<HashMap<String, Mark>, String> {
    let mut statement =
        connection.prepare("SELECT path, size_bytes, modified, score, site, mine FROM nsfw").map_err(read)?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, Mark::from_row(row, 1)?))).map_err(read)?;
    rows.collect::<Result<_, _>>().map_err(read)
}

/// Every file's tags, by path.
pub(super) fn tags(connection: &Connection) -> Result<HashMap<String, Vec<String>>, String> {
    let mut statement = connection.prepare("SELECT path, tag FROM tags ORDER BY path, tag").map_err(read)?;
    let mut all: HashMap<String, Vec<String>> = HashMap::new();
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).map_err(read)?;
    for row in rows {
        let (path, tag): (String, String) = row.map_err(read)?;
        all.entry(path).or_default().push(tag);
    }
    Ok(all)
}

/// Drops what's kept of the file at `path`, or of every file in it when it's a folder.
pub(super) fn drop_marks(connection: &Connection, path: &str) -> rusqlite::Result<()> {
    for table in ["nsfw", "tags"] {
        let sql = format!("DELETE FROM {table} WHERE path = ?1 OR substr(path, 1, length(?2)) = ?2");
        connection.execute(&sql, params![path, format!("{path}/")])?;
    }
    drop_sounds(connection, path)
}

// ── Public API ────────────────────────────
/// Keeps what a site says of the file at `path`: that it's for `adults`, and its tags, in place of those it had.
pub fn describe(root: &Path, path: &str, adults: bool, tags: &[String]) -> Result<(), String> {
    let mut connection = catalog::open(root)?;
    let transaction = connection.transaction().map_err(write)?;
    transaction.execute("DELETE FROM tags WHERE path = ?1", params![path]).map_err(write)?;
    for tag in clean(tags) {
        transaction.execute("INSERT INTO tags (path, tag) VALUES (?1, ?2)", params![path, tag]).map_err(write)?;
    }
    transaction
        .execute(
            "INSERT INTO nsfw (path, site) VALUES (?1, ?2) ON CONFLICT (path) DO UPDATE SET site = excluded.site",
            params![path, adults],
        )
        .map_err(write)?;
    transaction.commit().map_err(write)
}

/// Keeps what the user says of a file: that it is NSFW, or that it isn't.
pub fn mark_nsfw(root: &Path, path: &str, nsfw: bool) -> Result<(), String> {
    let sql = "INSERT INTO nsfw (path, mine) VALUES (?1, ?2) ON CONFLICT (path) DO UPDATE SET mine = excluded.mine";
    catalog::open(root)?.execute(sql, params![path, nsfw]).map_err(write)?;
    Ok(())
}

/// The `files` that weren't checked as they are now, newest first.
pub fn unchecked(root: &Path, files: &[DiskFile]) -> Result<Vec<DiskFile>, String> {
    let marks = marks(&catalog::open(root)?)?;
    let checked = |file: &DiskFile| {
        marks.get(&file.path).and_then(|mark| mark.checked) == Some((signed(file.bytes), file.modified))
    };
    let mut left: Vec<DiskFile> = files.iter().filter(|file| !checked(file)).cloned().collect();
    left.sort_by_key(|file| std::cmp::Reverse(file.modified));
    Ok(left)
}

/// Keeps how likely each file is NSFW, from 0 to 1; `None` for one that can't be read.
pub fn set_scores(root: &Path, scores: &[(DiskFile, Option<f32>)]) -> Result<(), String> {
    let mut connection = catalog::open(root)?;
    let transaction = connection.transaction().map_err(write)?;
    for (file, score) in scores {
        transaction
            .execute(
                "INSERT INTO nsfw (path, size_bytes, modified, score) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (path)
                 DO UPDATE SET size_bytes = excluded.size_bytes, modified = excluded.modified, score = excluded.score",
                params![file.path, signed(file.bytes), file.modified, score],
            )
            .map_err(write)?;
    }
    transaction.commit().map_err(write)
}

/// How likely the file at `path` is NSFW, once it's checked.
pub fn score(root: &Path, path: &str) -> Result<Option<f32>, String> {
    let row = catalog::open(root)?
        .query_row("SELECT score FROM nsfw WHERE path = ?1", params![path], |row| row.get(0))
        .optional();
    Ok(row.map_err(read)?.flatten())
}

#[cfg(test)]
mod tests {
    use super::{
        Mark, NsfwStrictness, clean, describe, drop_marks, mark_nsfw, marks, score, set_scores, tags, unchecked,
    };
    use crate::library::catalog;
    use crate::library::disk::DiskFile;

    fn file(path: &str, bytes: u64, modified: i64) -> DiskFile {
        DiskFile { path: path.into(), bytes, modified }
    }

    #[test]
    fn the_user_wins_over_the_site_and_the_site_over_the_score() {
        let mark = |score, site, mine| Mark { checked: None, score, site, mine };
        for (mark, [relaxed, normal, strict]) in [
            (mark(None, false, None), [false; 3]),
            (mark(Some(0.9), false, None), [true; 3]),
            (mark(Some(0.6), false, None), [false, true, true]),
            (mark(Some(0.3), false, None), [false, false, true]),
            (mark(Some(0.0), true, None), [true; 3]),
            (mark(Some(0.9), true, Some(false)), [false; 3]),
            (mark(None, false, Some(true)), [true; 3]),
        ] {
            assert_eq!(mark.nsfw(NsfwStrictness::Relaxed), relaxed, "{mark:?}");
            assert_eq!(mark.nsfw(NsfwStrictness::Normal), normal, "{mark:?}");
            assert_eq!(mark.nsfw(NsfwStrictness::Strict), strict, "{mark:?}");
        }
    }

    #[test]
    fn tidies_tags() {
        let long = "x".repeat(41);
        let tags = ["#Cats", " me  at the\nzoo ", "cats", "", "Kraków", &long].map(String::from);
        assert_eq!(clean(&tags), ["cats", "me at the zoo", "kraków"]);
        let many: Vec<String> = (0..100).map(|n| n.to_string()).collect();
        assert_eq!(clean(&many).len(), 30);
    }

    #[test]
    fn keeps_each_mark_apart_and_drops_them_together() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join(".scrappy")).unwrap();
        let (cat, dog) = (file("Videos/a/cat.mp4", 10, 100), file("Images/dog.png", 20, 200));
        let files = [cat.clone(), dog.clone()];
        assert_eq!(unchecked(root, &files).unwrap(), [dog.clone(), cat.clone()], "the newest first");

        describe(root, &cat.path, true, &["Cats".into(), "zoo".into()]).unwrap();
        mark_nsfw(root, &cat.path, false).unwrap();
        assert_eq!(unchecked(root, &files).unwrap().len(), 2, "neither of these is a check");
        set_scores(root, &[(cat.clone(), Some(0.75)), (dog.clone(), None)]).unwrap();
        assert!(unchecked(root, &files).unwrap().is_empty(), "one that can't be read isn't tried again");
        assert_eq!(score(root, &cat.path).unwrap(), Some(0.75));
        let changed = file("Videos/a/cat.mp4", 11, 100);
        assert_eq!(unchecked(root, std::slice::from_ref(&changed)).unwrap(), [changed]);

        let connection = catalog::open(root).unwrap();
        let mark = marks(&connection).unwrap().remove(&cat.path).unwrap();
        assert_eq!((mark.score, mark.site, mark.mine), (Some(0.75), true, Some(false)));
        assert_eq!(tags(&connection).unwrap()[&cat.path], ["cats", "zoo"]);
        // Downloaded again: its site's word is new, the user's stays.
        describe(root, &cat.path, false, &["lions".into()]).unwrap();
        let mark = marks(&connection).unwrap().remove(&cat.path).unwrap();
        assert_eq!((mark.site, mark.mine), (false, Some(false)));
        assert_eq!(tags(&connection).unwrap()[&cat.path], ["lions"]);

        drop_marks(&connection, "Videos/a").unwrap();
        assert!(tags(&connection).unwrap().is_empty());
        assert_eq!(marks(&connection).unwrap().into_keys().collect::<Vec<_>>(), [dog.path]);
    }
}

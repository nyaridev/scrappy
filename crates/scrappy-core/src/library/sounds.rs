//! Sounds: what the catalog keeps for the duplicate finder of each audio file, and of each two that were compared
//! (ADR-0047), so files that didn't change aren't read again. What's kept of a file is `dedupe`'s own text.

// ── Imports ───────────────────────────────
use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, params};

use super::catalog;
use super::disk::DiskFile;

// ── Types ─────────────────────────────────
/// What two files came to when they were compared (the catalog's worst, stray and dip), by their paths, the lower one first.
pub type SoundPairs = HashMap<(String, String), [f32; 3]>;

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

// ── Public API ────────────────────────────
/// What's kept of each of `files` as it is now, by path; one that changed since has nothing.
pub fn sounds(root: &Path, files: &[DiskFile]) -> Result<HashMap<String, String>, String> {
    let connection = catalog::open(root)?;
    let mut statement = connection.prepare("SELECT path, size_bytes, modified, heard FROM sounds").map_err(read)?;
    let rows =
        statement.query_map([], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?, row.get(3)?)))).map_err(read)?;
    let mut kept: HashMap<String, (i64, i64, String)> = rows.collect::<Result<_, _>>().map_err(read)?;
    let current = files.iter().filter_map(|file| {
        let (bytes, modified, heard) = kept.remove(&file.path)?;
        ((bytes, modified) == (signed(file.bytes), file.modified)).then(|| (file.path.clone(), heard))
    });
    Ok(current.collect())
}

/// Keeps what was heard of each file, and drops what it came to with others: it may be another recording now.
pub fn set_sounds(root: &Path, heard: &[(DiskFile, String)]) -> Result<(), String> {
    let mut connection = catalog::open(root)?;
    let transaction = connection.transaction().map_err(write)?;
    for (file, heard) in heard {
        transaction.execute("DELETE FROM sound_pairs WHERE a = ?1 OR b = ?1", params![file.path]).map_err(write)?;
        transaction
            .execute(
                "INSERT OR REPLACE INTO sounds (path, size_bytes, modified, heard) VALUES (?1, ?2, ?3, ?4)",
                params![file.path, signed(file.bytes), file.modified, heard],
            )
            .map_err(write)?;
    }
    transaction.commit().map_err(write)
}

/// Every two files that were compared.
pub fn sound_pairs(root: &Path) -> Result<SoundPairs, String> {
    let connection = catalog::open(root)?;
    let mut statement = connection.prepare("SELECT a, b, worst, stray, dip FROM sound_pairs").map_err(read)?;
    let rows = statement
        .query_map([], |row| Ok(((row.get(0)?, row.get(1)?), [row.get(2)?, row.get(3)?, row.get(4)?])))
        .map_err(read)?;
    rows.collect::<Result<_, _>>().map_err(read)
}

/// Keeps what two files came to.
pub fn set_sound_pairs(root: &Path, pairs: &SoundPairs) -> Result<(), String> {
    let mut connection = catalog::open(root)?;
    let transaction = connection.transaction().map_err(write)?;
    for ((a, b), [worst, stray, dip]) in pairs {
        transaction
            .execute(
                "INSERT OR REPLACE INTO sound_pairs (a, b, worst, stray, dip) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![a, b, worst, stray, dip],
            )
            .map_err(write)?;
    }
    transaction.commit().map_err(write)
}

/// Drops what's kept of the file at `path`, or of every file in it when it's a folder.
pub(super) fn drop_sounds(connection: &Connection, path: &str) -> rusqlite::Result<()> {
    for (table, column) in [("sounds", "path"), ("sound_pairs", "a"), ("sound_pairs", "b")] {
        let sql = format!("DELETE FROM {table} WHERE {column} = ?1 OR substr({column}, 1, length(?2)) = ?2");
        connection.execute(&sql, params![path, format!("{path}/")])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{SoundPairs, drop_sounds, set_sound_pairs, set_sounds, sound_pairs, sounds};
    use crate::library::catalog;
    use crate::library::disk::DiskFile;

    #[test]
    fn a_changed_file_is_heard_and_compared_again() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join(".scrappy")).unwrap();
        let file = |path: &str, bytes| DiskFile { path: path.into(), bytes, modified: 7 };
        let (a, b, c) = (file("Audio/a.mp3", 1), file("Audio/b.mp3", 2), file("Audio/old/c.mp3", 3));
        let files = [a.clone(), b.clone(), c.clone()];
        set_sounds(root, &files.clone().map(|file| (file.clone(), format!("of {}", file.path)))).unwrap();
        let pair = |a: &DiskFile, b: &DiskFile| (a.path.clone(), b.path.clone());
        set_sound_pairs(root, &SoundPairs::from([(pair(&a, &b), [0.9, 1.0, 0.1]), (pair(&b, &c), [0.1, 5.0, 0.2])]))
            .unwrap();
        assert_eq!(sounds(root, &files).unwrap()[&a.path], "of Audio/a.mp3");
        assert_eq!(sound_pairs(root).unwrap()[&pair(&a, &b)], [0.9, 1.0, 0.1]);

        let changed = file("Audio/a.mp3", 9);
        assert!(!sounds(root, std::slice::from_ref(&changed)).unwrap().contains_key(&a.path));
        set_sounds(root, &[(changed, "new".into())]).unwrap();
        assert_eq!(sound_pairs(root).unwrap().into_keys().collect::<Vec<_>>(), [pair(&b, &c)]);

        drop_sounds(&catalog::open(root).unwrap(), "Audio/old").unwrap();
        assert_eq!(sounds(root, &files).unwrap().into_keys().collect::<Vec<_>>(), [b.path], "a changed, c went");
        assert!(sound_pairs(root).unwrap().is_empty());
    }
}

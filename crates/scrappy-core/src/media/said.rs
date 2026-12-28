//! Said: what a site says of a file, from yt-dlp's and gallery-dl's details: whether it's for adults, and a video's
//! tags and categories (ADR-0046).

// ── Imports ───────────────────────────────
use serde::Deserialize;
use serde_json::Value;

// ── Constants ─────────────────────────────
/// The age sites name for adults.
const ADULT: f64 = 18.0;
/// Before the details gallery-dl prints after each file.
const MARK: &str = "SCRAPPYSAID ";
/// What gallery-dl prints for one: the fields its sites mark adult posts with (`rating` on image boards and Pixiv,
/// `sensitive` on X, `over_18` on Reddit, `is_mature` on DeviantArt), then the tags.
pub(super) const PRINT: &str = "after:SCRAPPYSAID [{rating!j},{sensitive!j},{over_18!j},{nsfw!j},{is_mature!j},\
                                {hashtags!j},{tags!j}]";
/// How sites write that something is for adults, where it isn't yes or no.
const RATINGS: [&str; 6] = ["e", "explicit", "r-18", "r-18g", "nsfw", "adult"];

// ── Types ─────────────────────────────────
/// The part of yt-dlp's JSON this reads. Sites leave any of it out, or put something else there, which must not stop
/// a download.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub(super) struct Said {
    age_limit: Value,
    tags: Value,
    categories: Value,
}

// ── Public API ────────────────────────────
impl Said {
    /// What yt-dlp's `json` for a video says.
    pub(super) fn read(json: &str) -> Said {
        serde_json::from_str(json).unwrap_or_default()
    }

    /// What gallery-dl's `line` says, when it's one of `PRINT`'s.
    pub(super) fn read_line(line: &str) -> Option<Said> {
        let values: Vec<Value> = serde_json::from_str(line.strip_prefix(MARK)?).unwrap_or_default();
        let adult = |value: &Value| match value {
            Value::Bool(yes) => *yes,
            Value::String(text) => RATINGS.contains(&text.to_lowercase().as_str()),
            _ => false,
        };
        let tags = values.iter().filter_map(Value::as_array).flatten().cloned().collect();
        let age_limit = if values.iter().any(adult) { ADULT.into() } else { Value::Null };
        Some(Said { age_limit, tags, categories: Value::Null })
    }

    pub(super) fn adults(&self) -> bool {
        self.age_limit.as_f64().is_some_and(|age| age >= ADULT)
    }

    /// Its categories, then its tags.
    pub(super) fn tags(&self) -> Vec<String> {
        let all = [&self.categories, &self.tags].into_iter().filter_map(Value::as_array).flatten();
        all.filter_map(Value::as_str).map(String::from).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{MARK, PRINT, Said};

    #[test]
    fn reads_yt_dlp() {
        let json = r#"{"age_limit": 18, "tags": ["zoo"], "categories": ["Music"]}"#;
        let said = Said::read(json);
        assert!(said.adults());
        assert_eq!(said.tags(), ["Music", "zoo"]);
        for odd in [r#"{"age_limit": null, "tags": null}"#, r#"{"age_limit": "x", "tags": [null, 3]}"#, "{}", "["] {
            let said = Said::read(odd);
            assert!(!said.adults() && said.tags().is_empty(), "{odd}");
        }
    }

    #[test]
    fn reads_gallery_dl() {
        assert!(PRINT.contains(MARK));
        let read = |line: &str| Said::read_line(line).unwrap();
        // X: marked, with hashtags. A board: rated by a letter. Nothing said.
        let said = read(r#"SCRAPPYSAID [null,true,null,null,null,["Cats","zoo"],null]"#);
        assert!(said.adults());
        assert_eq!(said.tags(), ["Cats", "zoo"]);
        assert!(read(r#"SCRAPPYSAID ["e",null,null,null,null,null,"one two"]"#).adults());
        for quiet in [r#"["s",false,null,null,null,[],[]]"#, r#"["General",null,null,null,null,null,null]"#, "broken"] {
            let said = read(&format!("{MARK}{quiet}"));
            assert!(!said.adults() && said.tags().is_empty(), "{quiet}");
        }
        assert_eq!(Said::read_line("C:/Library/Social/a.jpg"), None);
    }
}

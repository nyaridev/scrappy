//! Filters: the picker's search, sort, length and picked filters over a list of videos.

// ── Imports ───────────────────────────────
use std::cmp::Ordering;
use std::collections::HashSet;

use scrappy_core::media::ListEntry;

// ── Constants ─────────────────────────────
pub const SORTS: [(Sort, &str); 7] = [
    (Sort::List, "List order"),
    (Sort::Reverse, "Reversed"),
    (Sort::MostViewed, "Most viewed"),
    (Sort::LeastViewed, "Least viewed"),
    (Sort::Longest, "Longest"),
    (Sort::Shortest, "Shortest"),
    (Sort::Title, "Title A–Z"),
];
/// YouTube's own lengths, in seconds.
pub const LENGTHS: [(Length, &str, f64, f64); 4] = [
    (Length::Any, "Any length", 0.0, f64::INFINITY),
    (Length::Short, "Under 4 min", 0.0, 240.0),
    (Length::Medium, "4–20 min", 240.0, 1200.0),
    (Length::Long, "Over 20 min", 1200.0, f64::INFINITY),
];
pub const SHOWS: [(Show, &str); 3] = [(Show::All, "All"), (Show::Picked, "Picked"), (Show::Dropped, "Not picked")];

// ── Types ─────────────────────────────────
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    List,
    Reverse,
    MostViewed,
    LeastViewed,
    Longest,
    Shortest,
    Title,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Length {
    #[default]
    Any,
    Short,
    Medium,
    Long,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Show {
    #[default]
    All,
    Picked,
    Dropped,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub sort: Sort,
    pub length: Length,
    pub show: Show,
}

// ── Private helpers ───────────────────────
/// Those without a number go last, whichever way it's sorted.
fn by<T: PartialOrd>(a: Option<T>, b: Option<T>, most_first: bool) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => {
            let order = a.partial_cmp(&b).unwrap_or(Ordering::Equal);
            if most_first { order.reverse() } else { order }
        }
        (a, b) => a.is_none().cmp(&b.is_none()),
    }
}

/// A title in parts, its numbers as numbers: "Part 2" comes before "Part 10".
fn natural(title: &str) -> Vec<(u64, String)> {
    let lower = title.to_lowercase();
    let mut parts = vec![(0_u64, String::new())];
    let mut in_number = false;
    for c in lower.chars() {
        let digit = c.to_digit(10).map(u64::from);
        if digit.is_some() && !in_number {
            parts.push((0, String::new()));
        }
        in_number = digit.is_some();
        let last = parts.last_mut().expect("it starts with one");
        match digit {
            Some(digit) => last.0 = last.0.saturating_mul(10).saturating_add(digit),
            None => last.1.push(c),
        }
    }
    parts
}

// ── Public API ────────────────────────────
impl Filter {
    /// Whether it leaves any out, with this search; the sort doesn't.
    pub fn narrows(self, search: &str) -> bool {
        !search.trim().is_empty() || self.length != Length::Any || self.show != Show::All
    }

    /// The places in `entries` of those it lets through, in its order; `off` has the links that aren't picked.
    pub fn shown(self, entries: &[ListEntry], search: &str, off: &HashSet<String>) -> Vec<usize> {
        let search = search.trim().to_lowercase();
        let (_, _, least, most) = LENGTHS[self.length as usize];
        let fits = |entry: &ListEntry| {
            let length = entry.duration.is_some_and(|seconds| seconds >= least && seconds < most);
            (search.is_empty() || entry.title.to_lowercase().contains(&search))
                && (self.length == Length::Any || length)
                && (self.show == Show::All || (self.show == Show::Picked) != off.contains(&entry.url))
        };
        let mut shown: Vec<usize> = (0..entries.len()).filter(|i| fits(&entries[*i])).collect();
        match self.sort {
            Sort::List => {}
            Sort::Reverse => shown.reverse(),
            Sort::MostViewed | Sort::LeastViewed => {
                shown.sort_by(|a, b| by(entries[*a].views, entries[*b].views, self.sort == Sort::MostViewed));
            }
            Sort::Longest | Sort::Shortest => {
                shown.sort_by(|a, b| by(entries[*a].duration, entries[*b].duration, self.sort == Sort::Longest));
            }
            Sort::Title => shown.sort_by_cached_key(|i| natural(&entries[*i].title)),
        }
        shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str, duration: Option<f64>, views: Option<u64>) -> ListEntry {
        ListEntry { url: title.into(), title: title.into(), duration, views, tall: false }
    }

    fn list() -> Vec<ListEntry> {
        vec![
            entry("Part 10", Some(100.0), Some(5)),
            entry("part 2", Some(1300.0), None),
            entry("Trailer", None, Some(900)),
            entry("Part 1", Some(240.0), Some(50)),
        ]
    }

    #[test]
    fn sorts_with_the_missing_numbers_last() {
        let sorted = |sort| Filter { sort, ..Filter::default() }.shown(&list(), "", &HashSet::new());
        assert_eq!(sorted(Sort::List), [0, 1, 2, 3]);
        assert_eq!(sorted(Sort::Reverse), [3, 2, 1, 0]);
        assert_eq!(sorted(Sort::MostViewed), [2, 3, 0, 1]);
        assert_eq!(sorted(Sort::LeastViewed), [0, 3, 2, 1]);
        assert_eq!(sorted(Sort::Longest), [1, 3, 0, 2]);
        assert_eq!(sorted(Sort::Shortest), [0, 3, 1, 2]);
        assert_eq!(sorted(Sort::Title), [3, 1, 0, 2]);
    }

    #[test]
    fn filters_by_title_length_and_what_is_picked() {
        let off = HashSet::from(["Part 1".to_string()]);
        let shown = |filter: Filter, search| filter.shown(&list(), search, &off);
        assert_eq!(shown(Filter::default(), " PART "), [0, 1, 3]);
        assert_eq!(shown(Filter { length: Length::Medium, ..Filter::default() }, ""), [3]);
        assert_eq!(shown(Filter { show: Show::Picked, ..Filter::default() }, ""), [0, 1, 2]);
        assert_eq!(shown(Filter { show: Show::Dropped, ..Filter::default() }, ""), [3]);
        assert!(!Filter { sort: Sort::Title, ..Filter::default() }.narrows(" "));
        assert!(Filter::default().narrows("a"));
    }
}

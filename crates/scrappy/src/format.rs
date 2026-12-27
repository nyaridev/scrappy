//! Format: numbers and dates, written for people.

// ── Imports ───────────────────────────────
use iro_ui::rune::LocalTime;

// ── Constants ─────────────────────────────
const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

// ── Private helpers ───────────────────────
/// Days from 0001-01-01, which was a Monday.
fn day_number(year: i32, month: u32, day: u32) -> i64 {
    let months = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let before = i64::from(year - 1);
    let years = before * 365 + before / 4 - before / 100 + before / 400;
    years + months[(month.clamp(1, 12) - 1) as usize] + i64::from(leap && month > 2) + i64::from(day) - 1
}

// ── Public API ────────────────────────────
/// `45_600_000` → `45.6 MB`: decimal units, one decimal from MB up.
pub fn bytes(bytes: u64) -> String {
    let (mut value, mut unit) = (bytes as f64, 0);
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit >= 2 { format!("{value:.1} {}", UNITS[unit]) } else { format!("{} {}", value.round(), UNITS[unit]) }
}

/// `12345` → `12,345`.
pub fn number(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// `1 file`, `40 files`, and `50+ files` when there are `more`.
pub fn count(n: u64, noun: &str, more: bool) -> String {
    let (plus, s) = (if more { "+" } else { "" }, if n == 1 && !more { "" } else { "s" });
    format!("{}{plus} {noun}{s}", number(n))
}

/// `18000` → `18K views`.
pub fn views(views: u64) -> String {
    let short = match views {
        0..1000 => views.to_string(),
        _ => {
            let (value, unit) = match views {
                ..=999_949 => (views as f64 / 1e3, "K"),
                999_950..=999_949_999 => (views as f64 / 1e6, "M"),
                _ => (views as f64 / 1e9, "B"),
            };
            format!("{}{unit}", format!("{value:.1}").trim_end_matches(".0"))
        }
    };
    format!("{short} {}", if views == 1 { "view" } else { "views" })
}

/// `19` → `0:19`, `3725` → `1:02:05`.
pub fn duration(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    let (h, m, s) = (total / 3600, total % 3600 / 60, total % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// When something happened, both in Unix seconds: the time today, "Yesterday", the weekday this week, else the date.
pub fn when(at: i64, now: i64, clock_24: bool) -> String {
    let [then, now] = [at, now].map(|seconds| LocalTime::at(seconds * 1000));
    let day = |t: &LocalTime| day_number(t.year, t.month, t.day);
    match day(&now) - day(&then) {
        ..=0 if clock_24 => format!("{:02}:{:02}", then.hour, then.minute),
        ..=0 => {
            let half = if then.hour < 12 { "AM" } else { "PM" };
            format!("{:02}:{:02} {half}", (then.hour + 11) % 12 + 1, then.minute)
        }
        1 => "Yesterday".into(),
        2..7 => WEEKDAYS[day(&then).rem_euclid(7) as usize].into(),
        _ => format!("{} {} {}", then.day, MONTHS[(then.month - 1) as usize], then.year),
    }
}

/// `2026-11-10` → `10 Nov`.
pub fn day(day: &str) -> String {
    let mut parts = day.split('-').skip(1).map(|part| part.parse::<usize>().unwrap_or(1));
    let (month, date) = (parts.next().unwrap_or(1), parts.next().unwrap_or(1));
    format!("{date} {}", MONTHS[month.clamp(1, 12) - 1])
}

/// A tool's version without build details: `n9.0.2-39-g7adf…` → `n9.0.2`, `N-118858-g740d…-20250318` → `N-118858`
/// (FFmpeg master builds have no version number).
pub fn short_version(version: &str) -> String {
    let parts: Vec<&str> = version.trim().split(|c: char| "-:_".contains(c) || c.is_whitespace()).collect();
    let enough = if parts[0].contains(|c: char| c.is_ascii_digit()) { 1 } else { 2 };
    parts[..enough.min(parts.len())].join("-")
}

/// The parts there are, a dot between them.
pub fn facts(parts: impl IntoIterator<Item = Option<String>>) -> String {
    parts.into_iter().flatten().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// The time now, in Unix seconds.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_numbers_for_people() {
        assert_eq!([bytes(999), bytes(45_600), bytes(45_600_000)], ["999 B", "46 KB", "45.6 MB"]);
        assert_eq!([number(7), number(12_345), number(1_000_000)], ["7", "12,345", "1,000,000"]);
        assert_eq!([count(1, "file", false), count(40, "file", false)], ["1 file", "40 files"]);
        assert_eq!(count(50, "file", true), "50+ files");
        assert_eq!([views(1), views(18_000), views(1_250_000)], ["1 view", "18K views", "1.2M views"]);
        assert_eq!([duration(19.0), duration(3725.4)], ["0:19", "1:02:05"]);
    }

    #[test]
    fn writes_dates_by_how_long_ago() {
        let now = 1_795_953_600; // An evening in November 2026, in any time zone still that day or the next.
        let days = |n: i64| when(now - n * 86_400, now, true);
        assert!(days(0).contains(':'));
        assert_eq!(days(1), "Yesterday");
        assert!(WEEKDAYS.contains(&days(3).as_str()));
        assert!(days(30).ends_with("2026"));
        // 1 January 2024 was a Monday, 29 February 2024 a Thursday.
        assert_eq!(day_number(2024, 1, 1).rem_euclid(7), 0);
        assert_eq!(day_number(2024, 2, 29).rem_euclid(7), 3);
        assert_eq!(day_number(2024, 3, 1) - day_number(2024, 2, 29), 1);
        assert_eq!(day("2026-11-03"), "3 Nov");
    }

    #[test]
    fn shortens_versions() {
        let short = ["n9.0.2-39-g7adf", "7.1-full_build", "N-118858-g740d-20250318", "2026.01.02"].map(short_version);
        assert_eq!(short, ["n9.0.2", "7.1", "N-118858", "2026.01.02"]);
    }
}

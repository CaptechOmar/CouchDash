//! Human-readable sizes, speeds and dates.
use std::sync::OnceLock;
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};

static LOCAL: OnceLock<UtcOffset> = OnceLock::new();

/// Call once at startup, before threads exist (the local offset is not readable later).
pub fn init_local_offset() {
    let _ = LOCAL.set(UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC));
}

pub fn local_offset() -> UtcOffset {
    *LOCAL.get().unwrap_or(&UtcOffset::UTC)
}

pub fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc().to_offset(local_offset())
}

pub fn bytes(value: f64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut v = value.max(0.);
    let mut unit = 0;
    while v >= 1024. && unit < UNITS.len() - 1 {
        v /= 1024.;
        unit += 1;
    }
    if unit == 0 {
        format!("{v:.0} B")
    } else if v >= 100. {
        format!("{v:.0} {}", UNITS[unit])
    } else {
        format!("{v:.1} {}", UNITS[unit])
    }
}

pub fn speed(bytes_per_second: f64) -> String {
    format!("{}/s", bytes(bytes_per_second))
}

pub fn parse(value: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(value, &Rfc3339)
        .ok()
        .map(|d| d.to_offset(local_offset()))
}

const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub fn weekday(date: time::Date) -> &'static str {
    DAYS[date.weekday().number_days_from_monday() as usize]
}

pub fn short_date(date: time::Date) -> String {
    format!(
        "{} {}",
        date.day(),
        MONTHS[u8::from(date.month()) as usize - 1]
    )
}

/// "Today 20:00", "Tomorrow 21:30", "Tue 21:00" within a week, else "12 Mar 2026".
pub fn when(value: &str, now: OffsetDateTime) -> String {
    let Some(at) = parse(value) else {
        return String::new();
    };
    let days = (at.date() - now.date()).whole_days();
    let clock = format!("{:02}:{:02}", at.hour(), at.minute());
    match days {
        0 => format!("Today {clock}"),
        1 => format!("Tomorrow {clock}"),
        -1 => format!("Yesterday {clock}"),
        2..=6 => format!("{} {clock}", weekday(at.date())),
        _ => format!("{} {}", short_date(at.date()), at.year()),
    }
}

/// "3 h ago", "2 d ago" for history entries.
pub fn ago(value: &str, now: OffsetDateTime) -> String {
    let Some(at) = parse(value) else {
        return String::new();
    };
    ago_seconds((now - at).whole_seconds())
}

pub fn ago_seconds(seconds: i64) -> String {
    match seconds {
        s if s < 60 => "just now".into(),
        s if s < 3600 => format!("{} min ago", s / 60),
        s if s < 86_400 => format!("{} h ago", s / 3600),
        s if s < 86_400 * 60 => format!("{} d ago", s / 86_400),
        s => format!("{} mo ago", s / (86_400 * 30)),
    }
}

/// RFC 3339 for API date ranges.
pub fn rfc3339(at: OffsetDateTime) -> String {
    at.to_offset(UtcOffset::UTC)
        .format(&Rfc3339)
        .unwrap_or_default()
}

pub fn runtime(minutes: i64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// "2024 · 12A": a year (or any first part) and an age rating, leaving out whichever is empty.
pub fn year_rated(year: impl std::fmt::Display, rating: &str) -> String {
    let year = year.to_string();
    let year = if year == "0" { String::new() } else { year };
    match (year.is_empty(), rating.trim().is_empty()) {
        (_, true) => year,
        (true, false) => rating.trim().to_owned(),
        (false, false) => format!("{year} · {}", rating.trim()),
    }
}

/// "2009 as Logan": a year and the character played (either may be missing).
pub fn year_as(year: impl std::fmt::Display, role: &str) -> String {
    let year = year.to_string();
    let year = if year == "0" { String::new() } else { year };
    match (year.is_empty(), role.trim().is_empty()) {
        (_, true) => year,
        (true, false) => format!("as {}", role.trim()),
        (false, false) => format!("{year} as {}", role.trim()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn years_and_roles_join() {
        assert_eq!(year_as("2009", "Logan"), "2009 as Logan");
        assert_eq!(year_as("0", "Logan"), "as Logan");
        assert_eq!(year_as("2009", " "), "2009");
    }
    use time::macros::datetime;

    #[test]
    fn sizes_read_naturally() {
        assert_eq!(bytes(0.), "0 B");
        assert_eq!(bytes(1536.), "1.5 KB");
        assert_eq!(bytes(337.7 * 1024. * 1024. * 1024.), "338 GB");
        assert_eq!(speed(2. * 1024. * 1024.), "2.0 MB/s");
    }

    #[test]
    fn dates_are_relative_to_now() {
        let now = datetime!(2026-11-27 12:00 UTC);
        assert_eq!(when("2026-11-27T20:00:00Z", now), "Today 20:00");
        assert_eq!(when("2026-11-28T01:30:00Z", now), "Tomorrow 01:30");
        assert_eq!(when("2026-11-30T09:00:00Z", now), "Mon 09:00");
        assert_eq!(when("2027-03-12T09:00:00Z", now), "12 Mar 2027");
        assert_eq!(ago("2026-11-27T09:00:00Z", now), "3 h ago");
        assert_eq!(runtime(135), "2 h 15 min");
    }

    #[test]
    fn year_and_rating_leave_out_empty_parts() {
        assert_eq!(year_rated(2024, "12A"), "2024 · 12A");
        assert_eq!(year_rated(2024, " "), "2024");
        assert_eq!(year_rated(0, "PG"), "PG");
        assert_eq!(year_rated("", ""), "");
    }
}

//! A tiny civil date, so the policy table can carry its check date without a date crate.

use std::fmt;

/// A calendar date (proleptic Gregorian).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ymd {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl Ymd {
    pub const fn new(year: i32, month: u8, day: u8) -> Self {
        Self { year, month, day }
    }

    /// Current UTC calendar date from the system clock.
    pub fn today_utc() -> Self {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Self::from_days_since_epoch(i64::try_from(secs / 86_400).unwrap_or(0))
    }

    /// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
    pub fn days_since_epoch(self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let m = i64::from(self.month);
        let mp = if m > 2 { m - 3 } else { m + 9 };
        let doy = (153 * mp + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// The date `days` after 1970-01-01 (Howard Hinnant's `civil_from_days`).
    pub fn from_days_since_epoch(days: i64) -> Self {
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        Self {
            year: i32::try_from(year).unwrap_or(i32::MAX),
            month: u8::try_from(month).unwrap_or(1),
            day: u8::try_from(day).unwrap_or(1),
        }
    }

    /// Whole days from `self` to `later` (negative if `later` is earlier).
    pub fn days_until(self, later: Ymd) -> i64 {
        later.days_since_epoch() - self.days_since_epoch()
    }

    /// Parses exactly `YYYY-MM-DD` (ASCII digits) into a real date; anything else is `None`.
    pub fn parse(s: &str) -> Option<Ymd> {
        let b = s.as_bytes();
        let shape_ok = b.len() == 10
            && b.iter().enumerate().all(|(i, c)| {
                if i == 4 || i == 7 {
                    *c == b'-'
                } else {
                    c.is_ascii_digit()
                }
            });
        if !shape_ok {
            return None;
        }
        // The shape check above made every byte ASCII, so these slices sit on char boundaries.
        let year = s[0..4].parse::<i32>().ok()?;
        let month = s[5..7].parse::<u8>().ok()?;
        let day = s[8..10].parse::<u8>().ok()?;
        let date = Ymd::new(year, month, day);
        // A date outside the calendar (February 30, month 13) does not survive the round trip.
        (Ymd::from_days_since_epoch(date.days_since_epoch()) == date).then_some(date)
    }
}

/// Formats seconds since the Unix epoch as an RFC 3339 UTC timestamp, like
/// `2026-12-21T16:40:02Z`.
pub fn rfc3339_utc(unix_secs: i64) -> String {
    let days = unix_secs.div_euclid(86_400);
    let secs = unix_secs.rem_euclid(86_400);
    let d = Ymd::from_days_since_epoch(days);
    format!(
        "{d}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

impl fmt::Display for Ymd {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_is_zero() {
        assert_eq!(Ymd::new(1970, 1, 1).days_since_epoch(), 0);
    }

    #[test]
    fn counts_days_across_years() {
        let a = Ymd::new(2026, 12, 21);
        assert_eq!(a.days_until(Ymd::new(2027, 3, 21)), 90);
        assert_eq!(a.days_until(Ymd::new(2026, 12, 20)), -1);
        assert_eq!(Ymd::new(2024, 2, 28).days_until(Ymd::new(2024, 3, 1)), 2);
    }

    #[test]
    fn round_trips_days() {
        for days in [-1_000_000, -1, 0, 1, 19_000, 20_808, 2_000_000] {
            assert_eq!(Ymd::from_days_since_epoch(days).days_since_epoch(), days);
        }
        assert_eq!(Ymd::from_days_since_epoch(20_808), Ymd::new(2026, 12, 21));
    }

    #[test]
    fn formats_rfc3339() {
        assert_eq!(rfc3339_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339_utc(1_797_871_202), "2026-12-21T16:40:02Z");
    }

    #[test]
    fn displays_iso() {
        assert_eq!(Ymd::new(2026, 1, 5).to_string(), "2026-01-05");
    }

    #[test]
    fn parses_strict_iso() {
        assert_eq!(Ymd::parse("2026-12-21"), Some(Ymd::new(2026, 12, 21)));
        assert_eq!(Ymd::parse("2026-02-30"), None);
        assert_eq!(Ymd::parse("2026-13-01"), None);
        assert_eq!(Ymd::parse("26-12-21"), None);
        assert_eq!(Ymd::parse("2026-12-21x"), None);
        assert_eq!(Ymd::parse(""), None);
    }

    #[test]
    fn parse_rejects_non_ascii_without_panic() {
        assert_eq!(Ymd::parse("２０２６-12-21"), None);
        assert_eq!(Ymd::parse("é"), None);
    }
}

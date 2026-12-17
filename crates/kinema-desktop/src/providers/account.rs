//! Account details returned by a debrid credential check. Only validated, bounded
//! values leave this module; account details are personal and never logged.
use std::fmt;

/// The longest username shown for an account, in characters.
pub const MAX_USERNAME_CHARS: usize = 64;
/// Premium dates further than this from now are treated as unknown.
const MAX_PREMIUM_SECS: u64 = 100 * 365 * 24 * 60 * 60;

/// What a successful credential check learned about the account. `premium_until`
/// is `None` for free or expired accounts and when the service gave no usable date.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct AccountInfo {
    /// Trimmed, printable, at most [`MAX_USERNAME_CHARS`] characters.
    pub username: Option<String>,
    /// Unix seconds; always in the future when the check ran.
    pub premium_until: Option<u64>,
}
impl fmt::Debug for AccountInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountInfo")
            .field("username", &self.username.as_ref().map(|_| "[REDACTED]"))
            .field("premium", &self.premium_until.is_some())
            .finish()
    }
}

/// A display-safe username, or `None` when the value is unusable.
pub fn username(raw: &str) -> Option<String> {
    let name = raw.trim();
    (!name.is_empty()
        && name.chars().count() <= MAX_USERNAME_CHARS
        && !name.chars().any(char::is_control))
    .then(|| name.to_owned())
}

/// `until` when it is a sane premium end after `now`; otherwise `None`.
pub fn premium_until(until: u64, now: u64) -> Option<u64> {
    (until > now && until - now <= MAX_PREMIUM_SECS).then_some(until)
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Parses an ISO-8601 / RFC 3339 date-time (`2032-06-06T04:42:42.000Z`, an offset
/// such as `+01:00`, or no zone meaning UTC) to Unix seconds. Strict: anything
/// else is `None`.
pub fn parse_iso8601(text: &str) -> Option<u64> {
    let text = text.trim();
    if !text.is_ascii() || text.len() < 19 || text.len() > 40 {
        return None;
    }
    let bytes = text.as_bytes();
    let digits = |range: std::ops::Range<usize>| -> Option<u64> {
        let part = text.get(range)?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    if bytes[4] != b'-' || bytes[7] != b'-' || !matches!(bytes[10], b'T' | b't' | b' ') {
        return None;
    }
    if bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    let (year, month, day) = (digits(0..4)?, digits(5..7)?, digits(8..10)?);
    let (hour, minute, second) = (digits(11..13)?, digits(14..16)?, digits(17..19)?);
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || day == 0
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let mut rest = &text[19..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let end = fraction
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(fraction.len());
        if end == 0 || end > 9 {
            return None;
        }
        rest = &fraction[end..];
    }
    let offset: i64 = match rest {
        "" | "Z" | "z" => 0,
        zone => {
            let sign = match zone.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let zone = &zone[1..];
            if zone.len() != 5 || zone.as_bytes()[2] != b':' {
                return None;
            }
            let hours: i64 = zone[..2].parse().ok()?;
            let minutes: i64 = zone[3..].parse().ok()?;
            if hours > 23 || minutes > 59 || !zone[..2].bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            sign * (hours * 3600 + minutes * 60)
        }
    };
    let days = days_from_civil(year as i64, month as i64, day as i64);
    let local = days * 86_400 + (hour * 3600 + minute * 60 + second.min(59)) as i64;
    u64::try_from(local - offset).ok()
}
fn days_in_month(year: u64, month: u64) -> u64 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_dates_parse_strictly_to_unix_seconds() {
        assert_eq!(parse_iso8601("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_iso8601("2032-06-06T04:42:42.000Z"),
            Some(1_970_109_762)
        );
        assert_eq!(parse_iso8601("2000-02-29T00:00:00Z"), Some(951_782_400));
        assert_eq!(
            parse_iso8601("2032-06-06T05:42:42+01:00"),
            parse_iso8601("2032-06-06T04:42:42Z")
        );
        assert_eq!(
            parse_iso8601("2032-06-06T04:42:42"),
            parse_iso8601("2032-06-06T04:42:42Z")
        );
        for bad in [
            "",
            "2032-06-06",
            "2032-13-01T00:00:00Z",
            "2031-02-29T00:00:00Z",
            "2032-06-06T24:00:00Z",
            "2032-06-06T04:42:42.Z",
            "2032-06-06T04:42:42+1:00",
            "2032-06-06T04:42:42 UTC",
            "1969-12-31T23:59:59Z",
            "+2032-06-06T04:42:42Z",
            "２０３２-06-06T04:42:42Z",
            "2032-06-06T04:42:42.0000000000Z",
        ] {
            assert_eq!(parse_iso8601(bad), None, "{bad}");
        }
    }

    #[test]
    fn usernames_are_trimmed_printable_and_bounded() {
        assert_eq!(username("  tlm \n"), Some("tlm".into()));
        assert_eq!(username("José"), Some("José".into()));
        assert_eq!(username(""), None);
        assert_eq!(username("   "), None);
        assert_eq!(username("a\u{7}b"), None);
        assert_eq!(username("line\nbreak"), None);
        assert_eq!(
            username(&"x".repeat(MAX_USERNAME_CHARS)),
            Some("x".repeat(64))
        );
        assert_eq!(username(&"x".repeat(MAX_USERNAME_CHARS + 1)), None);
    }

    #[test]
    fn premium_dates_must_be_future_and_sane() {
        let now = 1_800_000_000;
        assert_eq!(premium_until(now + 60, now), Some(now + 60));
        assert_eq!(premium_until(now, now), None);
        assert_eq!(premium_until(now - 1, now), None);
        assert_eq!(premium_until(0, now), None);
        assert_eq!(premium_until(u64::MAX, now), None);
    }

    #[test]
    fn debug_never_shows_the_username() {
        let info = AccountInfo {
            username: Some("private-user".into()),
            premium_until: Some(1),
        };
        assert!(!format!("{info:?}").contains("private-user"));
    }
}

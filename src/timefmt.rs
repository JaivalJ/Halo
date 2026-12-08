use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Parses "YYYY-MM-DDTHH:MM:SS[.frac](Z|±HH:MM)" into unix seconds.
pub fn parse_iso(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let num = |a: usize, z: usize| -> Option<i64> { s.get(a..z)?.parse().ok() };
    let (y, mo, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (h, mi, se) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    let mut i = 19;
    if b.get(i) == Some(&b'.') {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    }
    let offset = match b.get(i) {
        None | Some(b'Z') | Some(b'z') => 0,
        Some(&c) if c == b'+' || c == b'-' => {
            let o = num(i + 1, i + 3)? * 3600 + num(i + 4, i + 6)? * 60;
            if c == b'-' { -o } else { o }
        }
        _ => return None,
    };
    Some(days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + se - offset)
}

// Howard Hinnant's days-from-civil algorithm.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// First day of the UTC month containing this timestamp.
pub fn utc_month_start(timestamp: i64) -> (i64, String) {
    let days = timestamp.div_euclid(86400);
    let shifted_days = days + 719468;
    let era = shifted_days.div_euclid(146097);
    let day_of_era = shifted_days.rem_euclid(146097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * day_of_year + 2) / 153;
    let month = if march_month < 10 { march_month + 3 } else { march_month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (days_from_civil(year, month, 1) * 86400, format!("{year:04}-{month:02}-01T00:00:00Z"))
}

/// "4h 17m", "5d 3h", "12m".
pub fn countdown(secs: i64) -> String {
    if secs <= 0 {
        return "now".into();
    }
    let m = (secs + 59) / 60;
    let (d, h, mm) = (m / 1440, (m % 1440) / 60, m % 60);
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {mm}m")
    } else {
        format!("{mm}m")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_reporting_month_at_utc_midnight() {
        for (timestamp, month) in [
            ("2026-12-31T23:59:59Z", "2026-12-01T00:00:00Z"),
            ("2027-01-01T00:00:00Z", "2027-01-01T00:00:00Z"),
            ("2024-02-29T23:00:00Z", "2024-02-01T00:00:00Z"),
            ("2024-03-01T00:00:00Z", "2024-03-01T00:00:00Z"),
        ] {
            assert_eq!(utc_month_start(parse_iso(timestamp).unwrap()), (parse_iso(month).unwrap(), month.into()));
        }
    }

    #[test]
    fn parses_iso() {
        assert_eq!(parse_iso("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso("2026-11-23T22:30:00.227291+00:00"), Some(1795473000));
        assert_eq!(parse_iso("2026-11-23T23:30:00+01:00"), Some(1795473000));
    }

    #[test]
    fn formats_countdown() {
        assert_eq!(countdown(0), "now");
        assert_eq!(countdown(600), "10m");
        assert_eq!(countdown(4 * 3600 + 17 * 60), "4h 17m");
        assert_eq!(countdown(5 * 86400 + 3 * 3600), "5d 3h");
    }
}

//! Tiny date helpers, so the example needs no date library.
//!
//! A day is counted as "days since 1970-01-01". Subtracting two such numbers
//! gives the number of nights between them.

/// Longest stay we accept.
pub const MAX_NIGHTS: i64 = 30;

/// Parse `YYYY-MM-DD` into days since 1970-01-01 (None if invalid).
pub fn parse(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let y: i64 = s[0..4].parse().ok()?;
    let m: i64 = s[5..7].parse().ok()?;
    let d: i64 = s[8..10].parse().ok()?;
    if !s
        .bytes()
        .enumerate()
        .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    {
        return None;
    }
    if !(1..=12).contains(&m) || d < 1 || d > days_in_month(y, m) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if is_leap(y) {
                29
            } else {
                28
            }
        }
    }
}

/// Classic "days from civil" algorithm (public domain, Howard Hinnant).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Today, as days since 1970-01-01.
pub fn today() -> i64 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (secs / 86_400) as i64
}

/// Check a stay and return its number of nights.
pub fn nights(check_in: &str, check_out: &str, today: i64) -> Result<i64, String> {
    let a = parse(check_in).ok_or("check_in must be a real date like 2031-03-10")?;
    let b = parse(check_out).ok_or("check_out must be a real date like 2031-03-13")?;
    if a < today {
        return Err("check_in cannot be in the past".into());
    }
    let n = b - a;
    if n < 1 {
        return Err("check_out must be after check_in".into());
    }
    if n > MAX_NIGHTS {
        return Err(format!("a stay can be at most {MAX_NIGHTS} nights"));
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_dates_only() {
        assert_eq!(parse("1970-01-01"), Some(0));
        assert_eq!(parse("2000-03-01"), Some(11_017));
        for bad in [
            "2031-02-29",
            "2031-13-01",
            "2031-00-10",
            "2031-1-10",
            "abcd-ef-gh",
            "2031-03-1x",
            "",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert!(parse("2032-02-29").is_some()); // leap year
    }

    #[test]
    fn stay_rules() {
        let today = parse("2031-03-01").unwrap();
        assert_eq!(nights("2031-03-10", "2031-03-13", today), Ok(3));
        assert!(nights("2031-02-28", "2031-03-02", today).is_err()); // past
        assert!(nights("2031-03-10", "2031-03-10", today).is_err()); // zero nights
        assert!(nights("2031-03-10", "2031-03-09", today).is_err()); // backwards
        assert!(nights("2031-03-10", "2031-05-10", today).is_err()); // too long
    }
}

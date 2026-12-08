//! Days as `YYYY-MM-DD`, which sort and compare as text.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn today() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    from_days((seconds / 86400) as i64)
}

/// The same day some years earlier. 29 February becomes 28 February.
pub fn years_before(day: &str, years: u32) -> String {
    let year: i64 = day[..4].parse().unwrap_or(1970);
    let rest = if &day[4..] == "-02-29" {
        "-02-28"
    } else {
        &day[4..]
    };
    format!("{:04}{rest}", (year - i64::from(years)).max(0))
}

/// The day in a GitHub timestamp such as `2024-01-25T10:11:12Z`.
pub fn day_of(timestamp: &str) -> Option<String> {
    let day = timestamp.get(..10)?;
    let is_day = day.bytes().enumerate().all(|(i, b)| match i {
        4 | 7 => b == b'-',
        _ => b.is_ascii_digit(),
    });
    is_day.then(|| day.to_string())
}

// Howard Hinnant's civil_from_days.
fn from_days(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days() {
        assert_eq!(from_days(0), "1970-01-01");
        assert_eq!(from_days(11_016), "2000-02-29");
        assert_eq!(from_days(20_795), "2026-12-08");
        assert_eq!(years_before("2024-02-29", 1), "2023-02-28");
        assert_eq!(years_before("2026-12-08", 4), "2022-12-08");
        assert_eq!(
            day_of("2024-01-25T10:11:12Z").as_deref(),
            Some("2024-01-25")
        );
        assert_eq!(day_of("soon"), None);
        assert_eq!(day_of("not-a-date-at-all"), None);
    }
}

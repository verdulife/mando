//! Timestamps for `/api/status`.
//!
//! The admin panel only needs the server's idea of "now" as a readable string,
//! which is not worth a date crate: the conversion from Unix time to a civil
//! date is a closed formula (Howard Hinnant's `civil_from_days`).

use std::time::{SystemTime, UNIX_EPOCH};

/// `now` as an ISO 8601 UTC timestamp with milliseconds, e.g.
/// `2026-12-05T11:20:54.720Z`.
#[must_use]
pub fn iso8601_utc(now: SystemTime) -> String {
    let elapsed = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let millis = elapsed.as_millis();
    let seconds = millis / 1000;
    let milliseconds = millis % 1000;
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let second_of_day = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = second_of_day / 3_600;
    let minute = (second_of_day % 3_600) / 60;
    let second = second_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milliseconds:03}Z")
}

/// Gregorian date of the day `days` after the Unix epoch.
///
/// Shifts the epoch to 0000-03-01 so every 400-year era starts on a leap-year
/// boundary, which makes the leap rules plain integer arithmetic.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted / 146_097
    } else {
        (shifted - 146_096) / 146_097
    };
    let day_of_era = shifted - era * 146_097; // [0, 146096]
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365; // [0, 399]
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100); // [0, 365]
    let month_index = (5 * day_of_year + 2) / 153; // [0, 11], March = 0
    let day = day_of_year - (153 * month_index + 2) / 5 + 1; // [1, 31]
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(seconds: u64) -> String {
        iso8601_utc(UNIX_EPOCH + Duration::from_secs(seconds))
    }

    fn at_millis(millis: u64) -> String {
        iso8601_utc(UNIX_EPOCH + Duration::from_millis(millis))
    }

    #[test]
    fn the_epoch_itself_is_the_start_of_1970() {
        assert_eq!(at(0), "1970-01-01T00:00:00.000Z");
    }

    #[test]
    fn known_epoch_values_map_to_their_civil_dates() {
        assert_eq!(at(951_782_400), "2000-02-29T00:00:00.000Z"); // leap day
        assert_eq!(at(1_000_000_000), "2001-09-09T01:46:40.000Z");
        assert_eq!(at(1_234_567_890), "2009-02-13T23:31:30.000Z");
        assert_eq!(at(1_704_067_200), "2024-01-01T00:00:00.000Z");
        assert_eq!(at(1_735_689_599), "2024-12-31T23:59:59.000Z");
        assert_eq!(at(1_735_689_600), "2025-01-01T00:00:00.000Z");
        assert_eq!(at(1_709_164_800), "2024-02-29T00:00:00.000Z"); // leap day
    }

    #[test]
    fn milliseconds_are_kept_with_three_digits() {
        assert_eq!(at_millis(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(at_millis(1), "1970-01-01T00:00:00.001Z");
        assert_eq!(at_millis(720), "1970-01-01T00:00:00.720Z");
        assert_eq!(at_millis(1_766_642_454_720), "2025-12-25T06:00:54.720Z");
        assert_eq!(at_millis(1_735_689_599_999), "2024-12-31T23:59:59.999Z");
    }

    #[test]
    fn the_shape_is_fixed_width_iso8601_with_a_zulu_suffix() {
        let stamp = at(1_704_067_200);
        assert_eq!(stamp.len(), 24, "{stamp}");
        assert!(stamp.ends_with('Z'), "{stamp}");
        assert_eq!(&stamp[4..5], "-");
        assert_eq!(&stamp[7..8], "-");
        assert_eq!(&stamp[10..11], "T");
        assert_eq!(&stamp[19..20], ".");
        assert!(stamp[20..23].bytes().all(|byte| byte.is_ascii_digit()));
        for stamp in [at(0), at(1_735_689_599), at(u64::from(u32::MAX))] {
            assert_eq!(stamp.len(), 24, "{stamp}");
            assert_eq!(&stamp[10..11], "T", "{stamp}");
            assert_eq!(&stamp[19..20], ".", "{stamp}");
            assert!(stamp.ends_with('Z'), "{stamp}");
        }
    }

    #[test]
    fn a_clock_before_the_epoch_does_not_panic() {
        let before = UNIX_EPOCH - Duration::from_secs(1);
        assert_eq!(iso8601_utc(before), "1970-01-01T00:00:00.000Z");
    }
}

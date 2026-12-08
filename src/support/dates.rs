use time::{Date, Duration, Month, OffsetDateTime, Time, UtcOffset};

/// Today's date in Europe/Amsterdam as `YYYY-MM-DD`, for a unix timestamp. Uses the EU summer
/// time rule: CEST from the last Sunday of March 01:00 UTC to the last Sunday of October
/// 01:00 UTC.
pub(crate) fn amsterdam_date(now: i64) -> String {
    let utc = OffsetDateTime::from_unix_timestamp(now).unwrap_or(OffsetDateTime::UNIX_EPOCH);
    let year = utc.year();
    let summer = match (
        transition(year, Month::March),
        transition(year, Month::October),
    ) {
        (Some(start), Some(end)) => utc >= start && utc < end,
        _ => false,
    };
    let hours = if summer { 2 } else { 1 };
    let local = UtcOffset::from_hms(hours, 0, 0).map_or(utc, |offset| utc.to_offset(offset));

    format_date(local.date())
}

fn transition(year: i32, month: Month) -> Option<OffsetDateTime> {
    let last = Date::from_calendar_date(year, month, 31).ok()?;
    let sunday = last - Duration::days(i64::from(last.weekday().number_days_from_sunday()));

    Some(sunday.with_time(Time::from_hms(1, 0, 0).ok()?).assume_utc())
}

fn format_date(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

/// Checks that `value` is a real calendar date written as `YYYY-MM-DD`.
pub(crate) fn is_valid_date(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    let [year, month, day] = parts.as_slice() else {
        return false;
    };
    let digits = |text: &str, length: usize| {
        text.len() == length && text.bytes().all(|b| b.is_ascii_digit())
    };
    if !(digits(year, 4) && digits(month, 2) && digits(day, 2)) {
        return false;
    }
    let (Ok(year), Ok(month), Ok(day)) = (year.parse(), month.parse::<u8>(), day.parse()) else {
        return false;
    };

    Month::try_from(month).is_ok_and(|month| Date::from_calendar_date(year, month, day).is_ok())
}

#[cfg(test)]
mod tests {
    use super::{amsterdam_date, is_valid_date};

    #[test]
    fn it_uses_summer_time_in_september() {
        assert_eq!(amsterdam_date(1_789_387_200), "2026-09-14");
        assert_eq!(amsterdam_date(1_789_423_199), "2026-09-14");
        assert_eq!(amsterdam_date(1_789_423_200), "2026-09-15");
    }

    #[test]
    fn it_uses_winter_time_in_november() {
        assert_eq!(amsterdam_date(1_795_564_800 - 3_601), "2026-11-24");
        assert_eq!(amsterdam_date(1_795_564_800 - 3_600), "2026-11-25");
    }

    #[test]
    fn it_switches_at_the_last_sunday_of_march() {
        assert_eq!(amsterdam_date(1_774_746_000 - 1), "2026-03-29");
        assert_eq!(amsterdam_date(1_774_746_000 - 9_000), "2026-03-28");
        assert_eq!(amsterdam_date(1_774_746_000 + 75_599), "2026-03-29");
        assert_eq!(amsterdam_date(1_774_746_000 + 75_600), "2026-03-30");
    }

    #[test]
    fn it_switches_at_the_last_sunday_of_october() {
        assert_eq!(amsterdam_date(1_792_890_000 - 1), "2026-10-25");
        assert_eq!(amsterdam_date(1_792_890_000 + 79_199), "2026-10-25");
        assert_eq!(amsterdam_date(1_792_890_000 + 79_200), "2026-10-26");
    }

    #[test]
    fn it_validates_dates() {
        for ok in ["2026-09-14", "2024-02-29"] {
            assert!(is_valid_date(ok), "{ok}");
        }
        for bad in [
            "2026-9-14",
            "2026-02-30",
            "2026-13-01",
            "26-09-14",
            "2026-09-14 ",
            "",
            "2026/09/14",
            "2026-09-1a",
        ] {
            assert!(!is_valid_date(bad), "{bad}");
        }
    }
}

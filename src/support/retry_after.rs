use time::{Date, Month, PrimitiveDateTime, Time, Weekday};

/// Parses a `Retry-After` header value: seconds or an RFC 7231 HTTP date resolved against `now`
/// (unix seconds). Returns `None` for anything else.
pub(crate) fn parse_retry_after(header: &str, now: i64) -> Option<u64> {
    if !header.is_empty() && header.bytes().all(|b| b.is_ascii_digit()) {
        return Some(header.parse::<u64>().unwrap_or(u64::MAX));
    }

    let at = parse_http_date(header)?;

    Some(u64::try_from(at.saturating_sub(now)).unwrap_or(0))
}

fn parse_http_date(value: &str) -> Option<i64> {
    let (day_name, rest) = value.split_once(", ")?;
    let mut parts = rest.split(' ');
    let (day, month, year, clock, zone) = (
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?,
    );
    if parts.next().is_some() || zone != "GMT" {
        return None;
    }

    let date = Date::from_calendar_date(
        fixed_number(year, 4)?.try_into().ok()?,
        month_from_name(month)?,
        fixed_number(day, 2)?.try_into().ok()?,
    )
    .ok()?;
    if weekday_name(date.weekday()) != day_name {
        return None;
    }

    let mut clock_parts = clock.split(':');
    let (hour, minute, second) = (
        clock_parts.next()?,
        clock_parts.next()?,
        clock_parts.next()?,
    );
    if clock_parts.next().is_some() {
        return None;
    }
    let time = Time::from_hms(
        fixed_number(hour, 2)?.try_into().ok()?,
        fixed_number(minute, 2)?.try_into().ok()?,
        fixed_number(second, 2)?.try_into().ok()?,
    )
    .ok()?;

    Some(
        PrimitiveDateTime::new(date, time)
            .assume_utc()
            .unix_timestamp(),
    )
}

fn fixed_number(text: &str, digits: usize) -> Option<u32> {
    if text.len() != digits || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }

    text.parse().ok()
}

fn month_from_name(name: &str) -> Option<Month> {
    Some(match name {
        "Jan" => Month::January,
        "Feb" => Month::February,
        "Mar" => Month::March,
        "Apr" => Month::April,
        "May" => Month::May,
        "Jun" => Month::June,
        "Jul" => Month::July,
        "Aug" => Month::August,
        "Sep" => Month::September,
        "Oct" => Month::October,
        "Nov" => Month::November,
        "Dec" => Month::December,
        _ => return None,
    })
}

const fn weekday_name(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "Mon",
        Weekday::Tuesday => "Tue",
        Weekday::Wednesday => "Wed",
        Weekday::Thursday => "Thu",
        Weekday::Friday => "Fri",
        Weekday::Saturday => "Sat",
        Weekday::Sunday => "Sun",
    }
}

#[cfg(test)]
mod tests {
    use super::parse_retry_after;

    #[test]
    fn it_parses_seconds() {
        assert_eq!(parse_retry_after("120", 0), Some(120));
        assert_eq!(parse_retry_after("0", 0), Some(0));
        assert_eq!(
            parse_retry_after("99999999999999999999999", 0),
            Some(u64::MAX)
        );
    }

    #[test]
    fn it_parses_http_dates_relative_to_now() {
        let now = 1_789_387_200;

        assert_eq!(
            parse_retry_after("Mon, 14 Sep 2026 12:02:00 GMT", now),
            Some(120)
        );
        assert_eq!(
            parse_retry_after("Mon, 14 Sep 2026 11:00:00 GMT", now),
            Some(0)
        );
    }

    #[test]
    fn it_rejects_everything_else() {
        for header in [
            "",
            "-1",
            "1.5",
            " 12",
            "Tue, 14 Sep 2026 12:02:00 GMT",
            "Mon, 14 Sep 2026 12:02:00 UTC",
            "Mon, 4 Sep 2026 12:02:00 GMT",
            "Mon, 14 Sep 2026 25:02:00 GMT",
            "Mon, 14 Foo 2026 12:02:00 GMT",
            "Mon, 14 Sep 2026 12:02:00 GMT extra",
            "Mon, 14 Sep 2026 12:02 GMT",
            "Mon, 14 Sep 2026 12:02:00:00 GMT",
            "soon",
        ] {
            assert_eq!(parse_retry_after(header, 0), None, "{header}");
        }
    }

    proptest::proptest! {
        #[test]
        fn it_never_panics(header in "\\PC*", now in proptest::num::i64::ANY) {
            let _ = parse_retry_after(&header, now);
        }

        #[test]
        fn it_reads_every_digit_string_as_seconds(seconds in 0_u64..1_000_000_000) {
            proptest::prop_assert_eq!(parse_retry_after(&seconds.to_string(), 0), Some(seconds));
        }
    }
}

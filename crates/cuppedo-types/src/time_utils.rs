use jiff::Timestamp;
use jiff::tz::TimeZone;
use thiserror::Error;
use time::OffsetDateTime;

/// Errors raised when converting timestamps into IANA timezones via `jiff`.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TimeError {
    #[error("unknown or invalid IANA timezone '{0}'")]
    InvalidTimezone(String),
    #[error("timestamp out of supported range: {0}")]
    OutOfRange(String),
}

/// Compute the calendar year (used as `sequences.fiscal_year`) of a UTC [`OffsetDateTime`]
/// in a legal entity's IANA timezone (e.g. `Europe/Paris`) using `jiff`.
///
/// This guarantees DST-safe Jan 1st rollovers without depending on `chrono`.
pub fn fiscal_year_for_timestamp(
    utc_timestamp: OffsetDateTime,
    iana_timezone: &str,
) -> Result<i16, TimeError> {
    let tz = TimeZone::get(iana_timezone)
        .map_err(|_| TimeError::InvalidTimezone(iana_timezone.to_owned()))?;
    let ts = Timestamp::new(
        utc_timestamp.unix_timestamp(),
        utc_timestamp.nanosecond() as i32,
    )
    .map_err(|err| TimeError::OutOfRange(err.to_string()))?;
    let dt = tz.to_datetime(ts);
    Ok(dt.year())
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn paris_jan_first_rollover_crosses_year_boundary_at_2300_utc() {
        // 2026-12-31 22:59:59 UTC is 2026-12-31 23:59:59 CET (still 2026 in Europe/Paris).
        let before_midnight = datetime!(2026-12-31 22:59:59 UTC);
        assert_eq!(
            fiscal_year_for_timestamp(before_midnight, "Europe/Paris").unwrap(),
            2026
        );

        // 2026-12-31 23:00:00 UTC is 2027-01-01 00:00:00 CET (already 2027 in Europe/Paris).
        let after_midnight = datetime!(2026-12-31 23:00:00 UTC);
        assert_eq!(
            fiscal_year_for_timestamp(after_midnight, "Europe/Paris").unwrap(),
            2027
        );
    }

    #[test]
    fn rejects_invalid_iana_timezone() {
        let now = datetime!(2026-06-15 12:00:00 UTC);
        assert!(fiscal_year_for_timestamp(now, "Invalid/Zone").is_err());
    }
}

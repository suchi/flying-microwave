//! Seasonal themes (plan 0011): which theme a local date has, and what the
//! LED clock shows on its days.
//!
//! The date is passed in, so the themes are tested with any day of the year.

use crate::clock::{ClockFormat, LocalDate, LocalTime, led_mask, year_mask};

/// A seasonal theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    /// January 1 to 3: the clocks show the year now and then (F-02, E-3).
    NewYear,
}

/// A day of the year as (month, day).
type MonthDay = (u8, u8);

/// The days of each theme (F-01): the theme, its first day and its last day,
/// both included, within one year.
const PERIODS: [(Theme, MonthDay, MonthDay); 1] = [(Theme::NewYear, (1, 1), (1, 3))];

/// The theme of the local date `date`, or none when `theme.seasonal` is off,
/// the date is unknown, or no theme has that day (F-01, F-03).
pub fn theme_for(date: Option<LocalDate>, seasonal: bool) -> Option<Theme> {
    let d = date.filter(|_| seasonal)?;
    if !(1..=12).contains(&d.month) || !(1..=31).contains(&d.day) {
        return None;
    }
    let day = (d.month, d.day);
    PERIODS
        .iter()
        .find(|(_, first, last)| (*first..=*last).contains(&day))
        .map(|&(theme, _, _)| theme)
}

/// The lit segments of the LED clock: the time as [`led_mask`] shows it, or,
/// during the New Year theme, the year for the last five seconds of every
/// ten (F-02). A clock that is off or has no time stays dark.
pub fn clock_mask(
    time: Option<LocalTime>,
    date: Option<LocalDate>,
    format: ClockFormat,
    enabled: bool,
    seasonal: bool,
) -> u32 {
    let mask = led_mask(time, format, enabled);
    match (time, date, theme_for(date, seasonal)) {
        (Some(t), Some(d), Some(Theme::NewYear)) if mask != 0 && t.second % 10 >= 5 => {
            year_mask(d.year)
        }
        _ => mask,
    }
}

/// Whether the local date `date` is the reversed day of plan 0014 (E-06):
/// April 1, when `extras.surprises` is on. It does not depend on
/// `theme.seasonal`, which the user sees; this one is a surprise.
pub fn reversed_day(date: Option<LocalDate>, surprises: bool) -> bool {
    surprises && date.is_some_and(|d| (d.month, d.day) == (4, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(year: u16, month: u8, day: u8) -> Option<LocalDate> {
        Some(LocalDate { year, month, day })
    }

    #[test]
    fn the_reversed_day_is_april_first_with_the_surprises() {
        assert!(reversed_day(on(2027, 4, 1), true));
        for date in [on(2027, 3, 31), on(2027, 4, 2), on(2027, 1, 4), None] {
            assert!(!reversed_day(date, true), "{date:?}");
        }
        assert!(!reversed_day(on(2027, 4, 1), false));
    }

    fn at(hour: u8, minute: u8, second: u8) -> Option<LocalTime> {
        Some(LocalTime {
            hour,
            minute,
            second,
        })
    }

    #[test]
    fn new_year_runs_from_january_1_to_3() {
        assert_eq!(theme_for(on(2026, 12, 31), true), None);
        assert_eq!(theme_for(on(2027, 1, 1), true), Some(Theme::NewYear));
        assert_eq!(theme_for(on(2027, 1, 2), true), Some(Theme::NewYear));
        assert_eq!(theme_for(on(2027, 1, 3), true), Some(Theme::NewYear));
        assert_eq!(theme_for(on(2027, 1, 4), true), None);
        // Not a day-of-year rule: February 1 to 3 has no theme.
        assert_eq!(theme_for(on(2027, 2, 1), true), None);
        // A leap year has the same days.
        assert_eq!(theme_for(on(2028, 1, 1), true), Some(Theme::NewYear));
        assert_eq!(theme_for(on(2028, 2, 29), true), None);
    }

    #[test]
    fn no_theme_when_seasonal_is_off_or_the_date_is_unknown() {
        assert_eq!(theme_for(on(2027, 1, 1), false), None);
        assert_eq!(theme_for(None, true), None);
        // Dates the system should never give have no theme.
        assert_eq!(theme_for(on(2027, 0, 1), true), None);
        assert_eq!(theme_for(on(2027, 1, 0), true), None);
        assert_eq!(theme_for(on(2027, 13, 1), true), None);
    }

    #[test]
    fn outside_the_theme_the_clock_shows_the_time() {
        for second in [0, 4, 5, 9, 59] {
            for date in [on(2026, 12, 31), on(2027, 1, 4), None] {
                assert_eq!(
                    clock_mask(at(10, 30, second), date, ClockFormat::H24, true, true),
                    led_mask(at(10, 30, second), ClockFormat::H24, true),
                );
            }
        }
    }

    #[test]
    fn new_year_shows_the_year_for_five_seconds_of_ten() {
        let mask = |second| {
            clock_mask(
                at(0, 0, second),
                on(2027, 1, 1),
                ClockFormat::H24,
                true,
                true,
            )
        };
        let time = |second| led_mask(at(0, 0, second), ClockFormat::H24, true);
        assert_eq!(mask(0), time(0));
        assert_eq!(mask(4), time(4));
        assert_eq!(mask(5), year_mask(2027));
        assert_eq!(mask(9), year_mask(2027));
        assert_eq!(mask(10), time(10));
        assert_eq!(mask(55), year_mask(2027));
        assert_eq!(mask(59), year_mask(2027));
        // A leap second shows the time.
        assert_eq!(mask(60), time(60));
        // The last day of the theme, in 12 hours.
        assert_eq!(
            clock_mask(at(23, 59, 7), on(2027, 1, 3), ClockFormat::H12, true, true),
            year_mask(2027),
        );
    }

    #[test]
    fn the_year_has_four_digits_without_colon_or_pm() {
        let m = clock_mask(at(13, 0, 6), on(2027, 1, 2), ClockFormat::H12, true, true);
        assert_eq!(m, year_mask(2027));
        assert_ne!(m, 0);
        assert_eq!(m & (1 << crate::clock::COLON_BIT), 0);
        assert_eq!(m & (1 << crate::clock::PM_BIT), 0);
    }

    #[test]
    fn seasonal_off_keeps_the_time() {
        for second in [4, 5, 9, 10] {
            assert_eq!(
                clock_mask(
                    at(0, 0, second),
                    on(2027, 1, 1),
                    ClockFormat::H24,
                    true,
                    false
                ),
                led_mask(at(0, 0, second), ClockFormat::H24, true),
            );
        }
    }

    #[test]
    fn a_clock_that_is_off_or_has_no_time_stays_dark() {
        assert_eq!(
            clock_mask(at(0, 0, 5), on(2027, 1, 1), ClockFormat::H24, false, true),
            0
        );
        assert_eq!(
            clock_mask(None, on(2027, 1, 1), ClockFormat::H24, true, true),
            0
        );
        // A time the system should never give is not replaced by the year.
        assert_eq!(
            clock_mask(at(24, 0, 5), on(2027, 1, 1), ClockFormat::H24, true, true),
            0
        );
    }
}

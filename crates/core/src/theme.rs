//! Seasonal themes (plan 0011): which theme a local date has, and what the
//! LED clock shows on its days.
//!
//! The date is passed in, so the themes are tested with any day of the year.

use crate::clock::{ClockFormat, LocalDate, LocalTime, led_mask, number_mask, year_mask};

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

/// Whether `time` of `date` is in the countdown of New Year's Eve (plan
/// 0016, T-05 and D-7): from 23:59:00 on December 31 to 0:00:04 on January
/// 1, with `theme.seasonal`.
pub(crate) fn countdown(time: Option<LocalTime>, date: Option<LocalDate>, seasonal: bool) -> bool {
    let (Some(t), Some(d)) = (time, date.filter(|_| seasonal)) else {
        return false;
    };
    match (d.month, d.day) {
        (12, 31) => (t.hour, t.minute) == (23, 59) && t.second <= 60,
        (1, 1) => (t.hour, t.minute) == (0, 0) && t.second < 5,
        _ => false,
    }
}

/// Whether `time` is in a repdigit minute (plan 0016, T-10 and D-6): the
/// four digits of the hours and the minutes, in 24 hours, are all the same
/// (11:11, 22:22) or go up by one (12:34, 23:45). Hours of one digit (0:00,
/// 1:23) are not judged. A hidden surprise: only with `extras.surprises`.
pub(crate) fn repdigit_minute(time: Option<LocalTime>, surprises: bool) -> bool {
    let Some(t) = time.filter(|_| surprises) else {
        return false;
    };
    if !(10..=23).contains(&t.hour) || t.minute > 59 {
        return false;
    }
    let d = [t.hour / 10, t.hour % 10, t.minute / 10, t.minute % 10];
    d.windows(2).all(|p| p[1] == p[0]) || d.windows(2).all(|p| p[1] == p[0] + 1)
}

/// The lit segments of the LED clock: the time as [`led_mask`] shows it, or,
/// during the New Year theme, the year for the last five seconds of every
/// ten (F-02). In the last minute of the year it shows the seconds left to
/// midnight, and `End` for the first five seconds of the new year (plan
/// 0016, T-05). A clock that is off or has no time stays dark.
pub fn clock_mask(
    time: Option<LocalTime>,
    date: Option<LocalDate>,
    format: ClockFormat,
    enabled: bool,
    seasonal: bool,
) -> u32 {
    let mask = led_mask(time, format, enabled);
    if mask != 0
        && countdown(time, date, seasonal)
        && let Some(t) = time
    {
        return if t.hour == 23 {
            number_mask(60 - u32::from(t.second.min(59)))
        } else {
            crate::clock::END_MASK
        };
    }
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
    fn repdigit_minutes_need_the_surprises() {
        for (hour, minute) in [(11, 11), (22, 22), (12, 34), (23, 45)] {
            assert!(
                repdigit_minute(at(hour, minute, 0), true),
                "{hour}:{minute}"
            );
            assert!(repdigit_minute(at(hour, minute, 59), true));
            assert!(!repdigit_minute(at(hour, minute, 0), false));
        }
        // 0:00 is left out, and three digits (1:23, 1:11) are not judged
        // (plan 0016, D-6).
        for (hour, minute) in [
            (0, 0),
            (1, 23),
            (1, 11),
            (2, 34),
            (11, 12),
            (11, 10),
            (13, 45),
            (12, 33),
            (21, 0),
            (10, 0),
            (23, 59),
        ] {
            assert!(
                !repdigit_minute(at(hour, minute, 0), true),
                "{hour}:{minute}"
            );
        }
        assert!(!repdigit_minute(None, true));
        assert!(!repdigit_minute(at(24, 0, 0), true));
    }

    #[test]
    fn the_last_minute_of_the_year_counts_down_the_seconds_to_midnight() {
        let eve = on(2026, 12, 31);
        let mask = |second, format| clock_mask(at(23, 59, second), eve, format, true, true);
        for format in [ClockFormat::H24, ClockFormat::H12] {
            assert_eq!(mask(0, format), number_mask(60), "{format:?}");
            assert_eq!(mask(1, format), number_mask(59));
            assert_eq!(mask(50, format), number_mask(10));
            assert_eq!(mask(51, format), number_mask(9));
            assert_eq!(mask(59, format), number_mask(1));
            // A leap second still shows one.
            assert_eq!(mask(60, format), number_mask(1));
        }
        // On the right digits, without the colon or the PM dot (D-7).
        let digit = |mask: u32, d| (mask >> crate::clock::segment_bit(d, 0)) & 0x7f;
        let sixty = mask(0, ClockFormat::H12);
        assert_eq!((digit(sixty, 0), digit(sixty, 1)), (0, 0));
        assert_ne!(digit(sixty, 2), 0);
        assert_eq!(sixty & (1 << crate::clock::COLON_BIT), 0);
        assert_eq!(sixty & (1 << crate::clock::PM_BIT), 0);
        let one = mask(59, ClockFormat::H24);
        assert_eq!((digit(one, 0), digit(one, 1), digit(one, 2)), (0, 0, 0));
        assert_ne!(digit(one, 3), 0);
        // Not a minute before, nor on another day.
        assert_eq!(
            clock_mask(at(23, 58, 59), eve, ClockFormat::H24, true, true),
            led_mask(at(23, 58, 59), ClockFormat::H24, true),
        );
        assert_eq!(
            clock_mask(
                at(23, 59, 0),
                on(2026, 12, 30),
                ClockFormat::H24,
                true,
                true
            ),
            led_mask(at(23, 59, 0), ClockFormat::H24, true),
        );
    }

    #[test]
    fn midnight_of_new_year_shows_end_for_five_seconds() {
        let day = on(2027, 1, 1);
        let mask = |second| clock_mask(at(0, 0, second), day, ClockFormat::H24, true, true);
        for second in 0..5 {
            assert_eq!(mask(second), crate::clock::END_MASK, "{second}");
        }
        // Then the New Year theme (plan 0011).
        assert_eq!(mask(5), year_mask(2027));
        assert_eq!(mask(10), led_mask(at(0, 0, 10), ClockFormat::H24, true));
        assert_eq!(
            clock_mask(at(0, 1, 0), day, ClockFormat::H24, true, true),
            led_mask(at(0, 1, 0), ClockFormat::H24, true),
        );
    }

    #[test]
    fn the_countdown_needs_the_seasonal_themes_and_a_lit_clock() {
        for (time, date) in [
            (at(23, 59, 30), on(2026, 12, 31)),
            (at(0, 0, 2), on(2027, 1, 1)),
        ] {
            assert_eq!(
                clock_mask(time, date, ClockFormat::H24, true, false),
                led_mask(time, ClockFormat::H24, true),
            );
            assert_eq!(clock_mask(time, date, ClockFormat::H24, false, true), 0);
            assert!(countdown(time, date, true), "{time:?}");
            assert!(!countdown(time, date, false), "{time:?}");
        }
        assert!(!countdown(at(23, 58, 59), on(2026, 12, 31), true));
        assert!(!countdown(at(0, 0, 5), on(2027, 1, 1), true));
        assert!(!countdown(at(23, 59, 30), None, true));
        assert!(!countdown(None, on(2026, 12, 31), true));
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
        // At 0:01, as 0:00:00 to 0:00:04 shows `End` (plan 0016, D-7).
        let mask = |second| {
            clock_mask(
                at(0, 1, second),
                on(2027, 1, 1),
                ClockFormat::H24,
                true,
                true,
            )
        };
        let time = |second| led_mask(at(0, 1, second), ClockFormat::H24, true);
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

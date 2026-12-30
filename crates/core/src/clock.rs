//! The LED clock on the microwaves (plan 0005, F-06 and D-16): which
//! segments of the seven-segment display are lit for a local time, and for
//! the countdown timer and its `End` (plan 0010, F-03 and F-04).
//!
//! The renderer draws every segment unlit and lights the ones whose bit is
//! set in the mask, so the display needs no new texture when the time
//! changes. The local time is passed in, so the display is tested with any
//! time of day.

/// `clock.format`: how the hours are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClockFormat {
    /// `"24h"`: 00:00 to 23:59, with a leading zero.
    #[default]
    H24,
    /// `"12h"`: 1:00 to 12:59, without a leading zero; afternoon is shown by
    /// the PM dot.
    H12,
}

impl ClockFormat {
    /// The value in the settings file.
    pub fn name(self) -> &'static str {
        match self {
            ClockFormat::H24 => "24h",
            ClockFormat::H12 => "12h",
        }
    }

    /// The format of a value in the settings file; values are exact.
    pub fn from_name(name: &str) -> Option<Self> {
        [ClockFormat::H24, ClockFormat::H12]
            .into_iter()
            .find(|f| f.name() == name)
    }
}

/// `clock.mode`: what the LED displays show (plan 0010, F-05 and E-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClockMode {
    /// `"clock"`: every microwave shows the local time.
    Clock,
    /// `"timer"`: every microwave shows a countdown timer.
    Timer,
    /// `"mixed"`: each microwave shows the time or a timer, half and half,
    /// drawn each time it appears.
    #[default]
    Mixed,
}

impl ClockMode {
    /// Every choice, in the order the settings window lists them.
    pub const ALL: [ClockMode; 3] = [ClockMode::Clock, ClockMode::Timer, ClockMode::Mixed];

    /// The value in the settings file.
    pub fn name(self) -> &'static str {
        match self {
            ClockMode::Clock => "clock",
            ClockMode::Timer => "timer",
            ClockMode::Mixed => "mixed",
        }
    }

    /// The mode of a value in the settings file; values are exact.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == name)
    }
}

/// A local time of day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    /// 0 to 23.
    pub hour: u8,
    /// 0 to 59.
    pub minute: u8,
    /// 0 to 59 (a leap second, 60, is accepted).
    pub second: u8,
}

/// A local calendar date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalDate {
    /// The year, such as 2027.
    pub year: u16,
    /// 1 to 12.
    pub month: u8,
    /// 1 to 31.
    pub day: u8,
}

/// A day of the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

/// The weekday of `date` in the Gregorian calendar (plan 0016, D-2), or
/// none for a date that does not exist (such as February 29 of a common
/// year), which the system should never give.
pub fn weekday(date: LocalDate) -> Option<Weekday> {
    let LocalDate { year, month, day } = date;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=days_in_month).contains(&day) {
        return None;
    }
    // Days since 1970-01-01 (a Thursday), counting the years from March so
    // that the leap day is the last day of a year (H. Hinnant,
    // "chrono-Compatible Low-Level Date Algorithms", days_from_civil).
    let (month, day) = (i64::from(month), i64::from(day));
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    const FROM_THURSDAY: [Weekday; 7] = [
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
        Weekday::Sunday,
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
    ];
    Some(FROM_THURSDAY[days.rem_euclid(7) as usize])
}

/// Number of digits on the display.
pub const DIGITS: u32 = 4;
/// Segments of one digit: a (top), b (upper right), c (lower right),
/// d (bottom), e (lower left), f (upper left), g (middle).
pub const SEGMENTS: u32 = 7;
/// Bit of the colon (both dots) in the mask.
pub const COLON_BIT: u32 = DIGITS * SEGMENTS;
/// Bit of the PM dot in the mask.
pub const PM_BIT: u32 = COLON_BIT + 1;
// The mask is one u32 (and one WGSL u32).
const _: () = assert!(PM_BIT < 32);

/// Bit of segment `segment` (0 to 6, a to g) of digit `digit` (0 to 3, from
/// the left).
pub const fn segment_bit(digit: u32, segment: u32) -> u32 {
    digit * SEGMENTS + segment
}

/// Lit segments of each digit, bit 0 = a .. bit 6 = g.
const DIGIT_SEGMENTS: [u8; 10] = [
    0b011_1111, // 0: a b c d e f
    0b000_0110, // 1: b c
    0b101_1011, // 2: a b d e g
    0b100_1111, // 3: a b c d g
    0b110_0110, // 4: b c f g
    0b110_1101, // 5: a c d f g
    0b111_1101, // 6: a c d e f g
    0b000_0111, // 7: a b c
    0b111_1111, // 8: all
    0b110_1111, // 9: a b c d f g
];

/// The lit segments for `time`, or nothing lit when the clock is off or the
/// time is unknown (all segments are then drawn unlit).
///
/// The colon is lit during even seconds, so it blinks once a second (below
/// the three flashes a second of guideline G-3).
pub fn led_mask(time: Option<LocalTime>, format: ClockFormat, enabled: bool) -> u32 {
    let Some(t) = time.filter(|_| enabled) else {
        return 0;
    };
    if t.hour > 23 || t.minute > 59 || t.second > 60 {
        return 0;
    }
    let (hour, pm) = match format {
        ClockFormat::H24 => (t.hour, false),
        ClockFormat::H12 => (
            if t.hour % 12 == 0 { 12 } else { t.hour % 12 },
            t.hour >= 12,
        ),
    };
    let tens = match (format, hour / 10) {
        // 12 hours: no leading zero.
        (ClockFormat::H12, 0) => None,
        (_, d) => Some(d),
    };
    let shown = [
        tens,
        Some(hour % 10),
        Some(t.minute / 10),
        Some(t.minute % 10),
    ];
    let mut mask = 0;
    for (digit, value) in (0..).zip(shown) {
        if let Some(v) = value {
            mask |= u32::from(DIGIT_SEGMENTS[usize::from(v)]) << segment_bit(digit, 0);
        }
    }
    if t.second % 2 == 0 {
        mask |= 1 << COLON_BIT;
    }
    if pm {
        mask |= 1 << PM_BIT;
    }
    mask
}

/// The lit segments for the year `year` on the four digits (plan 0011,
/// F-02), without the colon or the PM dot, or nothing lit when the year does
/// not have four digits (1000 to 9999).
pub fn year_mask(year: u16) -> u32 {
    if !(1000..=9999).contains(&year) {
        return 0;
    }
    let shown = [year / 1000, year / 100 % 10, year / 10 % 10, year % 10];
    let mut mask = 0;
    for (digit, value) in (0..).zip(shown) {
        mask |= u32::from(DIGIT_SEGMENTS[usize::from(value)]) << segment_bit(digit, 0);
    }
    mask
}

/// The lit segments for the number `n` on the right digits, without leading
/// zeros, the colon or the PM dot (the seconds left of plan 0016, D-7), or
/// nothing lit for more than four digits.
pub(crate) fn number_mask(n: u32) -> u32 {
    if n > 9999 {
        return 0;
    }
    let mut mask = 0;
    let mut rest = n;
    for digit in (0..DIGITS).rev() {
        mask |= u32::from(DIGIT_SEGMENTS[(rest % 10) as usize]) << segment_bit(digit, 0);
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    mask
}

/// What the LED display of one microwave shows (plan 0010, F-03 to F-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Led {
    /// Nothing is lit (`clock.enabled` is off, or a food item).
    Off,
    /// The local time ([`led_mask`]).
    Clock,
    /// The countdown timer with this many whole seconds left, rounded up.
    Timer { seconds: u32 },
    /// The timer reached zero: `End` is shown for a moment.
    End,
    /// `Chn` (the chime), on every lit display at once (plan 0014, E-16).
    Chn,
    /// `HI`, when two microwaves pass close by (plan 0015, O-20).
    Hi,
    /// `HOT`, on a microwave that stays overheated (plan 0015, E-08).
    Hot,
}

impl Led {
    /// The lit segments of this display, given the mask of the local time
    /// (`clock`, from [`led_mask`]) that every clock shows.
    pub fn mask(self, clock: u32) -> u32 {
        match self {
            Led::Off => 0,
            Led::Clock => clock,
            Led::Timer { seconds } => timer_mask(seconds),
            Led::End => END_MASK,
            Led::Chn => CHN_MASK,
            Led::Hi => HI_MASK,
            Led::Hot => HOT_MASK,
        }
    }
}

/// Longest time the timer display holds: 99:59.
const TIMER_MAX_SECONDS: u32 = 99 * 60 + 59;

/// The lit segments for a timer with `seconds` left: minutes and seconds,
/// `m:ss`, right-aligned like a microwave timer (`0:05`). The colon is lit
/// all the time; more than 99:59 is shown as 99:59.
pub fn timer_mask(seconds: u32) -> u32 {
    let seconds = seconds.min(TIMER_MAX_SECONDS);
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    let shown = [
        // No leading zero for the minutes.
        Some(minutes / 10).filter(|&d| d > 0),
        Some(minutes % 10),
        Some(seconds / 10),
        Some(seconds % 10),
    ];
    let mut mask = 1 << COLON_BIT;
    for (digit, value) in (0..).zip(shown) {
        if let Some(v) = value {
            mask |= u32::from(DIGIT_SEGMENTS[v as usize]) << segment_bit(digit, 0);
        }
    }
    mask
}

/// Segments of the letters of `End`: E (a d e f g), n (c e g) and
/// d (b c d e g).
const END_LETTERS: [u8; 3] = [0b111_1001, 0b101_0100, 0b101_1110];

/// The lit segments of `End`, shown when a timer reaches zero: on the three
/// right digits, where the timer shows its numbers, without the colon.
pub const END_MASK: u32 = (END_LETTERS[0] as u32) << segment_bit(1, 0)
    | (END_LETTERS[1] as u32) << segment_bit(2, 0)
    | (END_LETTERS[2] as u32) << segment_bit(3, 0);

/// Segments of the letters of `Chn`: C (a d e f), h (c e f g) and n
/// (c e g).
const CHN_LETTERS: [u8; 3] = [0b011_1001, 0b111_0100, 0b101_0100];

/// The lit segments of `Chn` (plan 0014, E-16): on the three right digits,
/// as `End`.
pub const CHN_MASK: u32 = (CHN_LETTERS[0] as u32) << segment_bit(1, 0)
    | (CHN_LETTERS[1] as u32) << segment_bit(2, 0)
    | (CHN_LETTERS[2] as u32) << segment_bit(3, 0);

/// Segments of the letters H (b c e f g), I (e f), O (a b c d e f) and t
/// (d e f g) (plan 0015, D-3).
const H: u8 = 0b111_0110;
const I: u8 = 0b011_0000;
const O: u8 = 0b011_1111;
const T: u8 = 0b111_1000;

/// The lit segments of `HI` (plan 0015, O-20): on the two right digits.
pub const HI_MASK: u32 = (H as u32) << segment_bit(2, 0) | (I as u32) << segment_bit(3, 0);

/// The lit segments of `HOT` (plan 0015, E-08): on the three right digits,
/// as `End`.
pub const HOT_MASK: u32 = (H as u32) << segment_bit(1, 0)
    | (O as u32) << segment_bit(2, 0)
    | (T as u32) << segment_bit(3, 0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weekdays_of_known_dates() {
        let on = |year, month, day| weekday(LocalDate { year, month, day });
        assert_eq!(on(1970, 1, 1), Some(Weekday::Thursday));
        assert_eq!(on(2000, 1, 1), Some(Weekday::Saturday));
        assert_eq!(on(2000, 2, 29), Some(Weekday::Tuesday));
        assert_eq!(on(2024, 2, 29), Some(Weekday::Thursday));
        assert_eq!(on(2026, 12, 27), Some(Weekday::Sunday));
        assert_eq!(on(2026, 12, 28), Some(Weekday::Monday));
        assert_eq!(on(2027, 1, 1), Some(Weekday::Friday));
        assert_eq!(on(2027, 3, 1), Some(Weekday::Monday));
        assert_eq!(on(2100, 3, 1), Some(Weekday::Monday));
        // Seven days later is the same weekday, across months and years.
        assert_eq!(on(2026, 12, 25), Some(Weekday::Friday));
        assert_eq!(on(2027, 1, 1), on(2026, 12, 25));
    }

    #[test]
    fn dates_the_system_should_never_give_have_no_weekday() {
        let on = |year, month, day| weekday(LocalDate { year, month, day });
        assert_eq!(on(2027, 0, 1), None);
        assert_eq!(on(2027, 13, 1), None);
        assert_eq!(on(2027, 1, 0), None);
        assert_eq!(on(2027, 1, 32), None);
        assert_eq!(on(2027, 2, 29), None);
        assert_eq!(on(2027, 4, 31), None);
        assert_eq!(on(2028, 2, 29), Some(Weekday::Tuesday));
        assert_eq!(on(2027, 255, 255), None);
    }

    #[test]
    fn numbers_are_lit_on_the_right_digits_without_leading_zeros() {
        let segments = |mask: u32, digit| (mask >> segment_bit(digit, 0)) & 0x7f;
        let d = |n: usize| u32::from(DIGIT_SEGMENTS[n]);
        assert_eq!(
            [0, 1, 2, 3].map(|k| segments(number_mask(60), k)),
            [0, 0, d(6), d(0)]
        );
        assert_eq!(
            [0, 1, 2, 3].map(|k| segments(number_mask(1), k)),
            [0, 0, 0, d(1)]
        );
        assert_eq!(
            [0, 1, 2, 3].map(|k| segments(number_mask(0), k)),
            [0, 0, 0, d(0)]
        );
        assert_eq!(
            [0, 1, 2, 3].map(|k| segments(number_mask(2027), k)),
            [d(2), d(0), d(2), d(7)]
        );
        assert_eq!(number_mask(10_000), 0);
        assert_eq!(number_mask(60) & (1 << COLON_BIT | 1 << PM_BIT), 0);
    }

    #[test]
    fn chn_is_lit_on_the_three_right_digits() {
        let segments = |digit| (CHN_MASK >> segment_bit(digit, 0)) & 0x7f;
        assert_eq!(segments(0), 0);
        assert_eq!(segments(1), 0b011_1001);
        assert_eq!(segments(2), 0b111_0100);
        assert_eq!(segments(3), 0b101_0100);
        assert_eq!(Led::Chn.mask(0), CHN_MASK);
        assert_ne!(CHN_MASK, END_MASK);
    }

    #[test]
    fn hi_and_hot_are_lit_on_the_right_digits() {
        let segments = |mask: u32, digit| (mask >> segment_bit(digit, 0)) & 0x7f;
        // HI (plan 0015, D-3): H (b c e f g) and I (e f).
        assert_eq!(
            [0, 1, 2, 3].map(|d| segments(HI_MASK, d)),
            [0, 0, 0b111_0110, 0b011_0000]
        );
        // HOT: H, O (a b c d e f) and t (d e f g).
        assert_eq!(
            [0, 1, 2, 3].map(|d| segments(HOT_MASK, d)),
            [0, 0b111_0110, 0b011_1111, 0b111_1000]
        );
        assert_eq!(Led::Hi.mask(0), HI_MASK);
        assert_eq!(Led::Hot.mask(0), HOT_MASK);
        assert_eq!(HI_MASK & (1 << COLON_BIT), 0);
        assert_eq!(HOT_MASK & (1 << COLON_BIT), 0);
    }

    fn at(hour: u8, minute: u8, second: u8) -> Option<LocalTime> {
        Some(LocalTime {
            hour,
            minute,
            second,
        })
    }

    /// The digit shown at position `digit`, or `None` when it is blank.
    fn shown(mask: u32, digit: u32) -> Option<u8> {
        let bits = (mask >> segment_bit(digit, 0)) & 0x7f;
        if bits == 0 {
            return None;
        }
        let found = DIGIT_SEGMENTS.iter().position(|&s| u32::from(s) == bits);
        Some(found.expect("a digit pattern") as u8)
    }

    fn digits(mask: u32) -> [Option<u8>; 4] {
        [0, 1, 2, 3].map(|d| shown(mask, d))
    }

    #[test]
    fn digit_patterns_are_distinct_and_seven_bits() {
        for (i, a) in DIGIT_SEGMENTS.iter().enumerate() {
            assert!(*a < 0x80);
            for b in &DIGIT_SEGMENTS[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn twenty_four_hours_have_leading_zeros() {
        let m = led_mask(at(9, 5, 0), ClockFormat::H24, true);
        assert_eq!(digits(m), [Some(0), Some(9), Some(0), Some(5)]);
        assert_eq!(m & (1 << PM_BIT), 0);
        let m = led_mask(at(23, 59, 0), ClockFormat::H24, true);
        assert_eq!(digits(m), [Some(2), Some(3), Some(5), Some(9)]);
        assert_eq!(m & (1 << PM_BIT), 0, "no PM dot in 24 hours");
        let m = led_mask(at(0, 0, 0), ClockFormat::H24, true);
        assert_eq!(digits(m), [Some(0), Some(0), Some(0), Some(0)]);
    }

    #[test]
    fn twelve_hours_drop_the_leading_zero_and_show_pm() {
        let cases = [
            (0, [Some(1), Some(2)], false),
            (9, [None, Some(9)], false),
            (11, [Some(1), Some(1)], false),
            (12, [Some(1), Some(2)], true),
            (13, [None, Some(1)], true),
            (23, [Some(1), Some(1)], true),
        ];
        for (hour, hours, pm) in cases {
            let m = led_mask(at(hour, 7, 0), ClockFormat::H12, true);
            assert_eq!(digits(m)[..2], hours, "hour {hour}");
            assert_eq!(digits(m)[2..], [Some(0), Some(7)], "hour {hour}");
            assert_eq!(m & (1 << PM_BIT) != 0, pm, "hour {hour}");
        }
    }

    #[test]
    fn colon_blinks_once_a_second() {
        let lit = |s| led_mask(at(10, 30, s), ClockFormat::H24, true) & (1 << COLON_BIT) != 0;
        assert!(lit(0));
        assert!(!lit(1));
        assert!(lit(58));
        assert!(!lit(59));
        // The digits do not change within the minute.
        let a = led_mask(at(10, 30, 0), ClockFormat::H24, true) & !(1 << COLON_BIT);
        let b = led_mask(at(10, 30, 59), ClockFormat::H24, true) & !(1 << COLON_BIT);
        assert_eq!(a, b);
    }

    #[test]
    fn nothing_is_lit_when_off_or_unknown() {
        assert_eq!(led_mask(at(12, 34, 0), ClockFormat::H24, false), 0);
        assert_eq!(led_mask(None, ClockFormat::H24, true), 0);
        assert_eq!(led_mask(None, ClockFormat::H12, false), 0);
    }

    #[test]
    fn out_of_range_times_light_nothing() {
        // A time the system should never give is not drawn as nonsense.
        assert_eq!(led_mask(at(24, 0, 0), ClockFormat::H24, true), 0);
        assert_eq!(led_mask(at(12, 60, 0), ClockFormat::H24, true), 0);
        // A leap second keeps the display.
        let m = led_mask(at(23, 59, 60), ClockFormat::H24, true);
        assert_eq!(digits(m), [Some(2), Some(3), Some(5), Some(9)]);
    }

    #[test]
    fn format_names_are_exact() {
        assert_eq!(ClockFormat::from_name("24h"), Some(ClockFormat::H24));
        assert_eq!(ClockFormat::from_name("12h"), Some(ClockFormat::H12));
        assert_eq!(ClockFormat::from_name("12H"), None);
        assert_eq!(ClockFormat::default(), ClockFormat::H24);
    }

    #[test]
    fn timer_shows_minutes_and_seconds_with_a_steady_colon() {
        let m = timer_mask(5);
        assert_eq!(digits(m), [None, Some(0), Some(0), Some(5)]);
        assert_ne!(m & (1 << COLON_BIT), 0, "the colon is steady");
        assert_eq!(m & (1 << PM_BIT), 0);
        assert_eq!(digits(timer_mask(8)), [None, Some(0), Some(0), Some(8)]);
        assert_eq!(digits(timer_mask(0)), [None, Some(0), Some(0), Some(0)]);
        assert_eq!(digits(timer_mask(75)), [None, Some(1), Some(1), Some(5)]);
        assert_eq!(
            digits(timer_mask(600)),
            [Some(1), Some(0), Some(0), Some(0)]
        );
        // More than the display holds shows 99:59.
        assert_eq!(timer_mask(100 * 60), timer_mask(99 * 60 + 59));
    }

    #[test]
    fn end_lights_e_n_d_on_the_right_without_the_colon() {
        let segments = |digit| (END_MASK >> segment_bit(digit, 0)) & 0x7f;
        assert_eq!(segments(0), 0);
        // E: a d e f g; n: c e g; d: b c d e g.
        assert_eq!(segments(1), 0b111_1001);
        assert_eq!(segments(2), 0b101_0100);
        assert_eq!(segments(3), 0b101_1110);
        assert_eq!(END_MASK & (1 << COLON_BIT), 0);
        assert_eq!(END_MASK & (1 << PM_BIT), 0);
        // Not mistaken for a number.
        for digit in 1..4 {
            assert!(!DIGIT_SEGMENTS.contains(&(segments(digit) as u8)));
        }
    }

    #[test]
    fn year_shows_four_digits_without_colon_or_pm() {
        let m = year_mask(2027);
        assert_eq!(digits(m), [Some(2), Some(0), Some(2), Some(7)]);
        assert_eq!(m & (1 << COLON_BIT), 0);
        assert_eq!(m & (1 << PM_BIT), 0);
        assert_eq!(
            digits(year_mask(1000)),
            [Some(1), Some(0), Some(0), Some(0)]
        );
        assert_eq!(
            digits(year_mask(9999)),
            [Some(9), Some(9), Some(9), Some(9)]
        );
    }

    #[test]
    fn years_without_four_digits_light_nothing() {
        assert_eq!(year_mask(0), 0);
        assert_eq!(year_mask(999), 0);
        assert_eq!(year_mask(10000), 0);
        assert_eq!(year_mask(u16::MAX), 0);
    }

    #[test]
    fn each_display_lights_its_own_segments() {
        let clock = led_mask(at(10, 30, 0), ClockFormat::H24, true);
        assert_eq!(Led::Off.mask(clock), 0);
        assert_eq!(Led::Clock.mask(clock), clock);
        assert_eq!(Led::Timer { seconds: 3 }.mask(clock), timer_mask(3));
        assert_eq!(Led::End.mask(clock), END_MASK);
        // A clock that is off or unknown does not change the timer.
        assert_eq!(Led::Timer { seconds: 3 }.mask(0), timer_mask(3));
    }

    #[test]
    fn mode_names_are_exact_and_mixed_is_the_default() {
        assert_eq!(ClockMode::from_name("clock"), Some(ClockMode::Clock));
        assert_eq!(ClockMode::from_name("timer"), Some(ClockMode::Timer));
        assert_eq!(ClockMode::from_name("mixed"), Some(ClockMode::Mixed));
        assert_eq!(ClockMode::from_name("Mixed"), None);
        assert_eq!(ClockMode::default(), ClockMode::Mixed);
        for mode in ClockMode::ALL {
            assert_eq!(ClockMode::from_name(mode.name()), Some(mode));
        }
    }
}

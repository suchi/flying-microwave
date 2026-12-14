//! The background color by the time of day (plan 0010, F-01 and F-02), and
//! how bright the body is by the same times (plan 0012).
//!
//! A few times of day have a color, and the colors in between are linear
//! interpolations of the two around them, so the background changes slowly
//! (guideline G-3). Every color is dark (guideline G-5). The local time is
//! passed in, so any time of day is tested.

use crate::clock::LocalTime;

/// The background of the night, and of every time when the change is off or
/// the time is unknown (`#060812`, the background before v0.5.0).
pub const NIGHT_RGB: [u8; 3] = [6, 8, 18];
/// The background at dawn: a little purple.
pub const DAWN_RGB: [u8; 3] = [40, 22, 50];
/// The background of the day: still dark (G-5).
pub const DAY_RGB: [u8; 3] = [22, 38, 58];
/// The background at dusk: a little orange.
pub const DUSK_RGB: [u8; 3] = [56, 30, 20];
/// No component of any background is above this (G-5).
pub const MAX_COMPONENT: u8 = 60;

/// How bright the body, the door and the food are at night, against the day
/// (plan 0012, F-01 and E-2). The inside, the turntable and the LED keep
/// their light.
pub const NIGHT_BODY_LIGHT: f32 = 0.35;
/// How bright they are at dawn and at dusk: between the night and the day.
const TWILIGHT_BODY_LIGHT: f32 = 0.7;

/// Seconds in a day.
const DAY_SECONDS: u32 = 24 * 60 * 60;

const fn hm(hour: u32, minute: u32) -> u32 {
    (hour * 60 + minute) * 60
}

/// The color of each time of day (seconds after midnight, in order). From the
/// last time to the first, the colors wrap around midnight. Each change takes
/// at least 90 minutes, so a minute changes a component by at most 1 (G-3).
const KEYS: [(u32, [u8; 3]); 6] = [
    (hm(4, 30), NIGHT_RGB),
    (hm(6, 0), DAWN_RGB),
    (hm(8, 0), DAY_RGB),
    (hm(16, 30), DAY_RGB),
    (hm(18, 0), DUSK_RGB),
    (hm(19, 30), NIGHT_RGB),
];

/// The two times of `keys` (seconds after midnight, in order) around
/// `seconds` (below [`DAY_SECONDS`]), wrapping around midnight, with their
/// values and how far `seconds` is from the first to the second (0 to 1).
/// `None` when `keys` is empty.
fn around<T: Copy>(keys: &[(u32, T)], seconds: u32) -> Option<(T, T, f64)> {
    let (&first, &last) = (keys.first()?, keys.last()?);
    let day = i64::from(DAY_SECONDS);
    let at = |(time, value): (u32, T)| (i64::from(time), value);
    let (from, to) = match keys.iter().rposition(|&(time, _)| time <= seconds) {
        // After the last time: towards the first time of the next day.
        Some(i) => (
            at(keys[i]),
            keys.get(i + 1)
                .copied()
                .map_or((i64::from(first.0) + day, first.1), at),
        ),
        // Before the first time: from the last time of the previous day.
        None => ((i64::from(last.0) - day, last.1), at(first)),
    };
    let span = to.0 - from.0;
    if span <= 0 {
        return Some((from.1, from.1, 0.0));
    }
    let t = (i64::from(seconds) - from.0) as f64 / span as f64;
    Some((from.1, to.1, t))
}

/// How bright the body is at each time of day: the same times as [`KEYS`]
/// (plan 0012, F-02), so it darkens with the background.
const LIGHT_KEYS: [(u32, f32); 6] = [
    (hm(4, 30), NIGHT_BODY_LIGHT),
    (hm(6, 0), TWILIGHT_BODY_LIGHT),
    (hm(8, 0), 1.0),
    (hm(16, 30), 1.0),
    (hm(18, 0), TWILIGHT_BODY_LIGHT),
    (hm(19, 30), NIGHT_BODY_LIGHT),
];

/// The color at `seconds` after midnight (below [`DAY_SECONDS`]), from the
/// colors at the times of `keys` (seconds after midnight, in order): a linear
/// interpolation of the two times around it, wrapping around midnight.
fn interpolate(keys: &[(u32, [u8; 3])], seconds: u32) -> [u8; 3] {
    let Some((from, to, t)) = around(keys, seconds) else {
        return NIGHT_RGB;
    };
    let mix = |a: u8, b: u8| {
        let v = f64::from(a) + (f64::from(b) - f64::from(a)) * t;
        // Always within 0 to 255: between two u8 values.
        v.round().clamp(0.0, 255.0) as u8
    };
    [
        mix(from[0], to[0]),
        mix(from[1], to[1]),
        mix(from[2], to[2]),
    ]
}

/// Seconds after midnight of `time` (below [`DAY_SECONDS`]), or `None` when
/// the change is off (`background.time_of_day`), the time is unknown or the
/// values are not a time.
fn seconds_of(time: Option<LocalTime>, enabled: bool) -> Option<u32> {
    let t = time.filter(|_| enabled)?;
    if t.hour > 23 || t.minute > 59 || t.second > 60 {
        return None;
    }
    let seconds = hm(u32::from(t.hour), u32::from(t.minute)) + u32::from(t.second);
    // A leap second at 23:59:60 is midnight.
    Some(seconds % DAY_SECONDS)
}

/// The background color for `time`, or [`NIGHT_RGB`] when the change is off
/// (`background.time_of_day`) or the time is unknown.
pub fn background_rgb(time: Option<LocalTime>, enabled: bool) -> [u8; 3] {
    seconds_of(time, enabled).map_or(NIGHT_RGB, |seconds| interpolate(&KEYS, seconds))
}

/// How bright the body, the door and the food are at `time`, against the
/// day: [`NIGHT_BODY_LIGHT`] at night, 1.0 in the day and in between at dawn
/// and dusk (plan 0012). 1.0 when the change is off
/// (`background.time_of_day`, E-1) or the time is unknown.
pub fn body_light(time: Option<LocalTime>, enabled: bool) -> f32 {
    seconds_of(time, enabled)
        .and_then(|seconds| around(&LIGHT_KEYS, seconds))
        .map_or(1.0, |(from, to, t)| {
            (f64::from(from) + (f64::from(to) - f64::from(from)) * t) as f32
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hour: u8, minute: u8) -> Option<LocalTime> {
        Some(LocalTime {
            hour,
            minute,
            second: 0,
        })
    }

    /// Every minute of the day, from 00:00 to 23:59.
    fn every_minute() -> impl Iterator<Item = (u8, u8)> {
        (0..24).flat_map(|h| (0..60).map(move |m| (h, m)))
    }

    fn largest_step(a: [u8; 3], b: [u8; 3]) -> u8 {
        (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)
    }

    #[test]
    fn each_time_of_day_has_its_color() {
        assert_eq!(background_rgb(at(2, 0), true), NIGHT_RGB);
        assert_eq!(background_rgb(at(6, 0), true), DAWN_RGB);
        assert_eq!(background_rgb(at(12, 0), true), DAY_RGB);
        assert_eq!(background_rgb(at(18, 0), true), DUSK_RGB);
        assert_eq!(background_rgb(at(22, 0), true), NIGHT_RGB);
    }

    #[test]
    fn the_night_is_the_background_before_v0_5_0() {
        assert_eq!(NIGHT_RGB, [0x06, 0x08, 0x12]);
    }

    #[test]
    fn dawn_is_purplish_and_dusk_is_orange() {
        // Dawn: more red and blue than green. Dusk: red over green over blue.
        let [r, g, b] = DAWN_RGB;
        assert!(r > g && b > g, "{DAWN_RGB:?}");
        let [r, g, b] = DUSK_RGB;
        assert!(r > g && g > b, "{DUSK_RGB:?}");
    }

    #[test]
    fn colors_in_between_are_interpolated() {
        // Halfway between two times of day, each component is halfway.
        let keys = [(0, [0, 0, 0]), (100, [10, 20, 31])];
        assert_eq!(interpolate(&keys, 50), [5, 10, 16]);
        assert_eq!(interpolate(&keys, 0), [0, 0, 0]);
        assert_eq!(interpolate(&keys, 100), [10, 20, 31]);
        // And in the real table: between dawn and the day.
        let middle = background_rgb(at(7, 0), true);
        for i in 0..3 {
            let (lo, hi) = (DAWN_RGB[i].min(DAY_RGB[i]), DAWN_RGB[i].max(DAY_RGB[i]));
            assert!((lo..=hi).contains(&middle[i]), "{middle:?}");
        }
        assert_ne!(middle, DAWN_RGB);
        assert_ne!(middle, DAY_RGB);
    }

    #[test]
    fn interpolation_wraps_around_midnight() {
        // A table whose last time is before midnight and first time after:
        // midnight is halfway between them.
        let day = 24 * 60 * 60;
        let keys = [(3600, [40, 40, 40]), (day - 3600, [0, 0, 0])];
        assert_eq!(interpolate(&keys, 0), [20, 20, 20]);
        assert_eq!(interpolate(&keys, day - 1800), [10, 10, 10]);
        assert_eq!(interpolate(&keys, 1800), [30, 30, 30]);
    }

    #[test]
    fn the_colors_meet_at_midnight() {
        let before = background_rgb(at(23, 59), true);
        let after = background_rgb(at(0, 0), true);
        assert!(largest_step(before, after) <= 1, "{before:?} {after:?}");
    }

    #[test]
    fn every_minute_is_dark() {
        for (h, m) in every_minute() {
            let c = background_rgb(at(h, m), true);
            assert!(c.iter().all(|&v| v <= MAX_COMPONENT), "{h}:{m} {c:?}");
        }
    }

    #[test]
    fn the_color_changes_slowly() {
        let mut previous = background_rgb(at(23, 59), true);
        for (h, m) in every_minute() {
            let c = background_rgb(at(h, m), true);
            assert!(largest_step(previous, c) <= 1, "{h}:{m} {previous:?} {c:?}");
            previous = c;
        }
    }

    #[test]
    fn the_color_changes_over_the_day() {
        let colors: std::collections::HashSet<_> = every_minute()
            .map(|(h, m)| background_rgb(at(h, m), true))
            .collect();
        assert!(colors.len() > 20, "{}", colors.len());
    }

    #[test]
    fn off_or_unknown_time_is_the_night() {
        assert_eq!(background_rgb(at(12, 0), false), NIGHT_RGB);
        assert_eq!(background_rgb(None, true), NIGHT_RGB);
        assert_eq!(background_rgb(None, false), NIGHT_RGB);
        // Values that are not a time (win::local_time passes 255 on).
        assert_eq!(background_rgb(at(24, 0), true), NIGHT_RGB);
        assert_eq!(background_rgb(at(12, 255), true), NIGHT_RGB);
    }

    #[test]
    fn seconds_move_the_color_within_a_minute() {
        let t = |second| {
            background_rgb(
                Some(LocalTime {
                    hour: 6,
                    minute: 30,
                    second,
                }),
                true,
            )
        };
        assert!(largest_step(t(0), t(59)) <= 1);
        // A leap second is accepted, as by the clock.
        assert!(largest_step(t(59), t(60)) <= 1);
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn the_body_is_dark_at_night_and_full_in_the_day() {
        assert!(close(body_light(at(2, 0), true), NIGHT_BODY_LIGHT));
        assert!(close(body_light(at(22, 0), true), NIGHT_BODY_LIGHT));
        assert!(close(body_light(at(12, 0), true), 1.0));
    }

    #[test]
    fn the_night_body_is_35_percent() {
        assert!(close(NIGHT_BODY_LIGHT, 0.35));
    }

    #[test]
    fn the_body_light_at_each_boundary() {
        assert!(close(body_light(at(4, 30), true), NIGHT_BODY_LIGHT));
        assert!(close(body_light(at(6, 0), true), 0.7));
        assert!(close(body_light(at(8, 0), true), 1.0));
        assert!(close(body_light(at(16, 30), true), 1.0));
        assert!(close(body_light(at(18, 0), true), 0.7));
        assert!(close(body_light(at(19, 30), true), NIGHT_BODY_LIGHT));
    }

    #[test]
    fn the_body_light_in_between_is_interpolated() {
        // Halfway from dawn (0.7) to the day (1.0).
        assert!(close(body_light(at(7, 0), true), 0.85));
        // Halfway from the night (0.35) to dawn (0.7).
        assert!(close(body_light(at(5, 15), true), 0.525));
        // Halfway from dusk (0.7) to the night (0.35).
        assert!(close(body_light(at(18, 45), true), 0.525));
    }

    #[test]
    fn the_body_light_meets_at_midnight() {
        assert_eq!(body_light(at(23, 59), true), body_light(at(0, 0), true));
    }

    #[test]
    fn the_body_light_changes_slowly() {
        let mut previous = body_light(at(23, 59), true);
        for (h, m) in every_minute() {
            let l = body_light(at(h, m), true);
            assert!((NIGHT_BODY_LIGHT..=1.0).contains(&l), "{h}:{m} {l}");
            assert!((l - previous).abs() < 0.01, "{h}:{m} {previous} {l}");
            previous = l;
        }
    }

    #[test]
    fn off_or_unknown_time_is_the_full_body_light() {
        assert_eq!(body_light(at(2, 0), false), 1.0);
        assert_eq!(body_light(None, true), 1.0);
        assert_eq!(body_light(None, false), 1.0);
        assert_eq!(body_light(at(24, 0), true), 1.0);
        assert_eq!(body_light(at(2, 255), true), 1.0);
    }
}

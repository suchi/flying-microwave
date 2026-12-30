//! The settings model, its defaults and the validation rules
//! (docs/design/settings.md; plan 0004, F-01).
//!
//! Reading never fails: whatever the file holds, the result is a usable
//! [`Config`], and each problem only falls back for the item it concerns.
//! Every row of the validation table in the settings specification is a test
//! below. File access is not done here (`storage` in the app crate does it).

use std::ops::RangeInclusive;

use serde::Serialize;
use toml::{Table, Value};

use crate::clock::{ClockFormat, ClockMode};
use crate::flight::Style;
use crate::sim::SimParams;

/// The `schema_version` this version writes.
pub const SCHEMA_VERSION: i64 = 4;
/// Files larger than this are not read at all (SEC-4).
pub const MAX_FILE_BYTES: usize = 64 * 1024;

/// `flight.count`.
pub const COUNT_RANGE: RangeInclusive<u32> = 1..=50;
/// `flight.food_count`.
pub const FOOD_COUNT_RANGE: RangeInclusive<u32> = 0..=30;
/// `flight.speed`.
pub const SPEED_RANGE: RangeInclusive<f64> = 0.25..=3.0;
/// `flight.scale`.
pub const SCALE_RANGE: RangeInclusive<f64> = 0.5..=2.0;

/// Every setting read from the settings file.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Config {
    /// The `[flight]` table.
    pub flight: Flight,
    /// The `[display]` table.
    pub display: Display,
    /// The `[input]` table.
    pub input: Input,
    /// The `[clock]` table (from v0.3.0).
    pub clock: Clock,
    /// The `[background]` table (from v0.5.0).
    pub background: Background,
    /// The `[theme]` table (from v0.5.0).
    pub theme: Theme,
    /// The `[extras]` table (from v0.5.0-alpha.5).
    pub extras: Extras,
}

/// The `[extras]` table (plan 0014, D-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extras {
    /// `extras.surprises`: the rare surprises of plan 0014; off, none of
    /// them happens.
    pub surprises: bool,
}

impl Default for Extras {
    fn default() -> Self {
        Self { surprises: true }
    }
}

/// The `[theme]` table: seasonal themes (plan 0011, F-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// `theme.seasonal`: the themes of the seasons, of some days of the year
    /// and of the time of day and the weekday (`core::theme`, plan 0016,
    /// D-10); off, none of them happens.
    pub seasonal: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Self { seasonal: true }
    }
}

/// The `[background]` table: the color behind the flyers (plan 0010, F-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Background {
    /// `background.time_of_day`: change the color with the time of day
    /// (`core::sky`); off, the night color all day.
    pub time_of_day: bool,
}

impl Default for Background {
    fn default() -> Self {
        Self { time_of_day: true }
    }
}

/// The `[clock]` table: the LED clock on the microwaves (plan 0005, F-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    /// `clock.enabled`: show the local time on the LED display.
    pub enabled: bool,
    /// `clock.format`: 24 or 12 hours.
    pub format: ClockFormat,
    /// `clock.mode`: the time, a countdown timer, or both on different
    /// microwaves (from v0.5.0; plan 0010, E-1).
    pub mode: ClockMode,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            enabled: true,
            format: ClockFormat::H24,
            mode: ClockMode::Mixed,
        }
    }
}

/// The `[flight]` table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flight {
    /// `flight.count`: number of microwaves, in [`COUNT_RANGE`].
    pub count: u32,
    /// `flight.speed`: speed multiplier, finite and in [`SPEED_RANGE`].
    pub speed: f64,
    /// `flight.scale`: size multiplier, finite and in [`SCALE_RANGE`].
    pub scale: f64,
    /// `flight.style`: how the microwaves are oriented (from v0.3.0).
    pub style: Style,
    /// `flight.food_count`: number of food items flying besides the
    /// microwaves, in [`FOOD_COUNT_RANGE`] (from v0.3.0).
    pub food_count: u32,
}

impl Default for Flight {
    fn default() -> Self {
        Self {
            count: 12,
            speed: 1.0,
            scale: 1.0,
            style: Style::Tumbling,
            food_count: 4,
        }
    }
}

/// The `[display]` table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Display {
    /// `display.max_fps`.
    pub max_fps: MaxFps,
    /// `display.monitors`.
    pub monitors: Monitors,
    /// `display.one_space`: with every monitor showing the animation, the
    /// monitors make one space the flyers cross (plan 0009, D-2).
    pub one_space: bool,
}

impl Default for Display {
    fn default() -> Self {
        Display {
            max_fps: MaxFps::default(),
            monitors: Monitors::default(),
            one_space: true,
        }
    }
}

/// The `[input]` table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Input {
    /// `input.exit_sensitivity`.
    pub exit_sensitivity: ExitSensitivity,
}

/// `display.max_fps`: the frame rate limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaxFps {
    /// `0`: as fast as the monitor refreshes.
    MatchMonitor,
    /// `30`.
    Fps30,
    /// `60`.
    #[default]
    Fps60,
    /// `120`.
    Fps120,
}

impl MaxFps {
    /// Every choice, in the order the settings window lists them.
    pub const ALL: [MaxFps; 4] = [
        MaxFps::MatchMonitor,
        MaxFps::Fps30,
        MaxFps::Fps60,
        MaxFps::Fps120,
    ];

    /// The value in the file (0 means "match the monitor").
    pub fn value(self) -> u32 {
        match self {
            MaxFps::MatchMonitor => 0,
            MaxFps::Fps30 => 30,
            MaxFps::Fps60 => 60,
            MaxFps::Fps120 => 120,
        }
    }

    fn from_value(value: i64) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|m| i64::from(m.value()) == value)
    }
}

/// `display.monitors`: where the animation is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Monitors {
    /// `"all"`.
    #[default]
    All,
    /// `"primary"`: the other monitors are only covered in black.
    Primary,
}

impl Monitors {
    /// The value in the file.
    pub fn name(self) -> &'static str {
        match self {
            Monitors::All => "all",
            Monitors::Primary => "primary",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        [Monitors::All, Monitors::Primary]
            .into_iter()
            .find(|m| m.name() == name)
    }
}

/// `input.exit_sensitivity`: how far the cursor must move to end `/s`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExitSensitivity {
    /// `"low"`.
    Low,
    /// `"medium"`.
    #[default]
    Medium,
    /// `"high"`.
    High,
}

impl ExitSensitivity {
    /// Every choice, from the least to the most sensitive.
    pub const ALL: [ExitSensitivity; 3] = [
        ExitSensitivity::Low,
        ExitSensitivity::Medium,
        ExitSensitivity::High,
    ];

    /// The value in the file.
    pub fn name(self) -> &'static str {
        match self {
            ExitSensitivity::Low => "low",
            ExitSensitivity::Medium => "medium",
            ExitSensitivity::High => "high",
        }
    }

    /// The cursor travel that ends the screensaver, in physical pixels
    /// (values of the settings specification, checked on hardware in plan
    /// 0004, D-16).
    pub fn threshold_px(self) -> u32 {
        match self {
            ExitSensitivity::Low => 48,
            ExitSensitivity::Medium => 16,
            ExitSensitivity::High => 4,
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }
}

impl Config {
    /// The simulation parameters for these settings.
    pub fn sim_params(&self) -> SimParams {
        SimParams {
            count: self.flight.count,
            speed: self.flight.speed as f32,
            scale: self.flight.scale as f32,
            food_count: self.flight.food_count,
            clock_enabled: self.clock.enabled,
            clock_mode: self.clock.mode,
            surprises: self.extras.surprises,
            seasonal: self.theme.seasonal,
            preview: false,
        }
    }
}

/// Where the settings came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The file does not exist: every item is its default.
    Missing,
    /// The file could not be read (the reason is from the system).
    Unreadable(String),
    /// The file is larger than [`MAX_FILE_BYTES`] and was not read.
    TooLarge,
    /// The file is not valid TOML (or not UTF-8).
    NotToml,
    /// The file was read; [`Loaded::notes`] lists the items that fell back.
    File,
}

/// The settings that were read, and what happened while reading them.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    /// The settings to use.
    pub config: Config,
    /// Where they came from.
    pub source: Source,
    /// The file's `schema_version` when it is newer than [`SCHEMA_VERSION`]:
    /// writing back must be confirmed by the user first.
    pub newer_schema: Option<i64>,
    /// One line per item that was clamped or fell back, for the diagnostic
    /// log. Lines name the key, never the value (which could be anything).
    pub notes: Vec<String>,
}

impl Loaded {
    fn defaults(source: Source) -> Self {
        Self {
            config: Config::default(),
            source,
            newer_schema: None,
            notes: Vec::new(),
        }
    }

    /// The result when the file does not exist.
    pub fn missing() -> Self {
        Self::defaults(Source::Missing)
    }

    /// The result when the file exists but cannot be read.
    pub fn unreadable(reason: impl Into<String>) -> Self {
        Self::defaults(Source::Unreadable(reason.into()))
    }

    /// Validates the contents of a settings file.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        if bytes.len() > MAX_FILE_BYTES {
            return Self::defaults(Source::TooLarge);
        }
        let Ok(text) = std::str::from_utf8(bytes) else {
            return Self::defaults(Source::NotToml);
        };
        let Ok(table) = text.parse::<Table>() else {
            return Self::defaults(Source::NotToml);
        };
        let mut reader = Reader { notes: Vec::new() };
        let newer_schema = reader.schema_version(table.get("schema_version"));
        let flight = reader.table(&table, "flight");
        let display = reader.table(&table, "display");
        let input = reader.table(&table, "input");
        let clock = reader.table(&table, "clock");
        let background = reader.table(&table, "background");
        let theme = reader.table(&table, "theme");
        let extras = reader.table(&table, "extras");
        let defaults = Config::default();
        let config = Config {
            flight: Flight {
                count: reader.integer(flight, "flight.count", COUNT_RANGE, defaults.flight.count),
                speed: reader.float(flight, "flight.speed", SPEED_RANGE, defaults.flight.speed),
                scale: reader.float(flight, "flight.scale", SCALE_RANGE, defaults.flight.scale),
                style: reader.choice(
                    flight,
                    "flight.style",
                    |v| v.as_str().and_then(Style::from_name),
                    defaults.flight.style,
                ),
                food_count: reader.integer(
                    flight,
                    "flight.food_count",
                    FOOD_COUNT_RANGE,
                    defaults.flight.food_count,
                ),
            },
            display: Display {
                max_fps: reader.choice(
                    display,
                    "display.max_fps",
                    |v| v.as_integer().and_then(MaxFps::from_value),
                    defaults.display.max_fps,
                ),
                monitors: reader.choice(
                    display,
                    "display.monitors",
                    |v| v.as_str().and_then(Monitors::from_name),
                    defaults.display.monitors,
                ),
                one_space: reader.choice(
                    display,
                    "display.one_space",
                    Value::as_bool,
                    defaults.display.one_space,
                ),
            },
            input: Input {
                exit_sensitivity: reader.choice(
                    input,
                    "input.exit_sensitivity",
                    |v| v.as_str().and_then(ExitSensitivity::from_name),
                    defaults.input.exit_sensitivity,
                ),
            },
            clock: Clock {
                enabled: reader.choice(
                    clock,
                    "clock.enabled",
                    Value::as_bool,
                    defaults.clock.enabled,
                ),
                format: reader.choice(
                    clock,
                    "clock.format",
                    |v| v.as_str().and_then(ClockFormat::from_name),
                    defaults.clock.format,
                ),
                mode: reader.choice(
                    clock,
                    "clock.mode",
                    |v| v.as_str().and_then(ClockMode::from_name),
                    defaults.clock.mode,
                ),
            },
            background: Background {
                time_of_day: reader.choice(
                    background,
                    "background.time_of_day",
                    Value::as_bool,
                    defaults.background.time_of_day,
                ),
            },
            theme: Theme {
                seasonal: reader.choice(
                    theme,
                    "theme.seasonal",
                    Value::as_bool,
                    defaults.theme.seasonal,
                ),
            },
            extras: Extras {
                surprises: reader.choice(
                    extras,
                    "extras.surprises",
                    Value::as_bool,
                    defaults.extras.surprises,
                ),
            },
        };
        Self {
            config,
            source: Source::File,
            newer_schema,
            notes: reader.notes,
        }
    }
}

/// Reads the items of a parsed file and records every fallback.
struct Reader {
    notes: Vec<String>,
}

/// The last part of a dotted key (`flight.count` to `count`).
fn leaf(key: &str) -> &str {
    key.rsplit('.').next().unwrap_or(key)
}

impl Reader {
    fn note(&mut self, key: &str, what: &str) {
        self.notes.push(format!("{key}: {what}"));
    }

    /// Returns the version when it is newer than [`SCHEMA_VERSION`].
    fn schema_version(&mut self, value: Option<&Value>) -> Option<i64> {
        match value {
            None => None,
            Some(Value::Integer(v)) if *v > SCHEMA_VERSION => Some(*v),
            Some(Value::Integer(v)) if *v >= 1 => None,
            // Why: decided in ADR-0024 (E-3): a
            // non-integer or non-positive version is read as the current one.
            Some(_) => {
                self.note("schema_version", "not a positive integer; read as 1");
                None
            }
        }
    }

    /// The table `name`, or `None` when it is missing or not a table.
    fn table<'a>(&mut self, root: &'a Table, name: &str) -> Option<&'a Table> {
        match root.get(name) {
            None => None,
            Some(Value::Table(table)) => Some(table),
            Some(_) => {
                self.note(name, "not a table; using the defaults");
                None
            }
        }
    }

    fn integer(
        &mut self,
        table: Option<&Table>,
        key: &str,
        range: RangeInclusive<u32>,
        default: u32,
    ) -> u32 {
        match table.and_then(|t| t.get(leaf(key))) {
            None => default,
            Some(Value::Integer(v)) => {
                let clamped = (*v).clamp(i64::from(*range.start()), i64::from(*range.end()));
                if clamped != *v {
                    self.note(key, "out of range; clamped");
                }
                // Always succeeds: the range is within u32.
                u32::try_from(clamped).unwrap_or(default)
            }
            Some(_) => {
                self.note(key, "not an integer; using the default");
                default
            }
        }
    }

    fn float(
        &mut self,
        table: Option<&Table>,
        key: &str,
        range: RangeInclusive<f64>,
        default: f64,
    ) -> f64 {
        let value = match table.and_then(|t| t.get(leaf(key))) {
            None => return default,
            Some(Value::Float(v)) => *v,
            // An integer is accepted where a float is expected.
            Some(Value::Integer(v)) => *v as f64,
            Some(_) => {
                self.note(key, "not a number; using the default");
                return default;
            }
        };
        // Checked before clamping: a NaN would stay NaN.
        if !value.is_finite() {
            self.note(key, "not finite; using the default");
            return default;
        }
        let clamped = value.clamp(*range.start(), *range.end());
        if clamped != value {
            self.note(key, "out of range; clamped");
        }
        clamped
    }

    fn choice<T>(
        &mut self,
        table: Option<&Table>,
        key: &str,
        read: impl FnOnce(&Value) -> Option<T>,
        default: T,
    ) -> T {
        let Some(value) = table.and_then(|t| t.get(leaf(key))) else {
            return default;
        };
        read(value).unwrap_or_else(|| {
            self.note(key, "not one of the choices; using the default");
            default
        })
    }
}

/// The layout of a written file (the field order is the order in the file).
#[derive(Serialize)]
struct FileV1 {
    schema_version: i64,
    flight: FlightV1,
    display: DisplayV1,
    input: InputV1,
    clock: ClockV1,
    background: BackgroundV1,
    theme: ThemeV1,
    extras: ExtrasV1,
}

#[derive(Serialize)]
struct ExtrasV1 {
    surprises: bool,
}

#[derive(Serialize)]
struct ThemeV1 {
    seasonal: bool,
}

#[derive(Serialize)]
struct BackgroundV1 {
    time_of_day: bool,
}

#[derive(Serialize)]
struct ClockV1 {
    enabled: bool,
    format: &'static str,
    mode: &'static str,
}

#[derive(Serialize)]
struct FlightV1 {
    count: u32,
    speed: f64,
    scale: f64,
    style: &'static str,
    food_count: u32,
}

#[derive(Serialize)]
struct DisplayV1 {
    max_fps: u32,
    monitors: &'static str,
    one_space: bool,
}

#[derive(Serialize)]
struct InputV1 {
    exit_sensitivity: &'static str,
}

/// The text of a settings file for `config`.
///
/// Why: decided in ADR-0024 (E-3). Only the known items
/// are written, with [`SCHEMA_VERSION`]; unknown keys and comments of the
/// file being replaced are lost.
pub fn to_toml(config: &Config) -> String {
    let file = FileV1 {
        schema_version: SCHEMA_VERSION,
        flight: FlightV1 {
            count: config.flight.count,
            speed: config.flight.speed,
            scale: config.flight.scale,
            style: config.flight.style.name(),
            food_count: config.flight.food_count,
        },
        display: DisplayV1 {
            max_fps: config.display.max_fps.value(),
            monitors: config.display.monitors.name(),
            one_space: config.display.one_space,
        },
        input: InputV1 {
            exit_sensitivity: config.input.exit_sensitivity.name(),
        },
        clock: ClockV1 {
            enabled: config.clock.enabled,
            format: config.clock.format.name(),
            mode: config.clock.mode.name(),
        },
        background: BackgroundV1 {
            time_of_day: config.background.time_of_day,
        },
        theme: ThemeV1 {
            seasonal: config.theme.seasonal,
        },
        extras: ExtrasV1 {
            surprises: config.extras.surprises,
        },
    };
    // Why the fallback: serializing plain numbers and strings does not fail,
    // and an empty file would still read back as the defaults.
    toml::to_string(&file).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str) -> Loaded {
        Loaded::from_bytes(text.as_bytes())
    }

    fn config(text: &str) -> Config {
        load(text).config
    }

    fn flight(text: &str) -> Flight {
        config(text).flight
    }

    // The defaults are the ones of the settings specification.

    #[test]
    fn defaults_match_the_specification() {
        let c = Config::default();
        assert_eq!(c.flight.count, 12);
        assert_eq!(c.flight.speed, 1.0);
        assert_eq!(c.flight.scale, 1.0);
        assert_eq!(c.flight.style, Style::Tumbling);
        assert_eq!(c.flight.food_count, 4);
        assert_eq!(c.display.max_fps.value(), 60);
        assert_eq!(c.display.monitors, Monitors::All);
        assert!(c.display.one_space);
        assert_eq!(c.input.exit_sensitivity, ExitSensitivity::Medium);
        assert!(c.clock.enabled);
        assert_eq!(c.clock.format, ClockFormat::H24);
        assert_eq!(c.clock.mode, ClockMode::Mixed);
        assert!(c.background.time_of_day);
        assert!(c.theme.seasonal);
    }

    // Row: the file does not exist.

    #[test]
    fn a_missing_file_gives_the_defaults() {
        let loaded = Loaded::missing();
        assert_eq!(loaded.config, Config::default());
        assert_eq!(loaded.source, Source::Missing);
        assert_eq!(loaded.newer_schema, None);
    }

    #[test]
    fn an_unreadable_file_gives_the_defaults() {
        let loaded = Loaded::unreadable("access denied");
        assert_eq!(loaded.config, Config::default());
        assert_eq!(
            loaded.source,
            Source::Unreadable("access denied".to_owned())
        );
    }

    // Row: the file is too large.

    #[test]
    fn a_file_over_the_limit_is_not_read() {
        let mut text = b"[flight]\ncount = 3\n".to_vec();
        text.resize(MAX_FILE_BYTES + 1, b' ');
        let loaded = Loaded::from_bytes(&text);
        assert_eq!(loaded.config, Config::default());
        assert_eq!(loaded.source, Source::TooLarge);
    }

    #[test]
    fn a_file_at_the_limit_is_read() {
        let mut text = b"[flight]\ncount = 3\n".to_vec();
        text.resize(MAX_FILE_BYTES, b' ');
        let loaded = Loaded::from_bytes(&text);
        assert_eq!(loaded.source, Source::File);
        assert_eq!(loaded.config.flight.count, 3);
    }

    // Row: the file is not TOML.

    #[test]
    fn a_file_that_is_not_toml_gives_the_defaults() {
        for text in [
            "[flight\ncount = 3",
            "count = = 3",
            "\u{0}\u{1}",
            "[flight]\ncount = 3\ncount = 4",
        ] {
            let loaded = load(text);
            assert_eq!(loaded.config, Config::default(), "text {text:?}");
            assert_eq!(loaded.source, Source::NotToml, "text {text:?}");
        }
    }

    #[test]
    fn a_file_that_is_not_utf8_gives_the_defaults() {
        let loaded = Loaded::from_bytes(b"[flight]\ncount = 3 # \xff\n");
        assert_eq!(loaded.config, Config::default());
        assert_eq!(loaded.source, Source::NotToml);
    }

    #[test]
    fn an_empty_file_gives_the_defaults() {
        let loaded = load("");
        assert_eq!(loaded.config, Config::default());
        assert_eq!(loaded.source, Source::File);
        assert!(loaded.notes.is_empty());
    }

    #[test]
    fn valid_values_are_used() {
        let c = config(
            "schema_version = 2\n\
             [flight]\ncount = 30\nspeed = 2.5\nscale = 0.75\nstyle = \"level\"\nfood_count = 0\n\
             [display]\nmax_fps = 0\nmonitors = \"primary\"\none_space = false\n\
             [input]\nexit_sensitivity = \"high\"\n\
             [clock]\nenabled = false\nformat = \"12h\"\nmode = \"timer\"\n\
             [background]\ntime_of_day = false\n\
             [theme]\nseasonal = false\n\
             [extras]\nsurprises = false\n",
        );
        assert_eq!(
            c,
            Config {
                flight: Flight {
                    count: 30,
                    speed: 2.5,
                    scale: 0.75,
                    style: Style::Level,
                    food_count: 0,
                },
                display: Display {
                    max_fps: MaxFps::MatchMonitor,
                    monitors: Monitors::Primary,
                    one_space: false,
                },
                input: Input {
                    exit_sensitivity: ExitSensitivity::High
                },
                clock: Clock {
                    enabled: false,
                    format: ClockFormat::H12,
                    mode: ClockMode::Timer,
                },
                background: Background { time_of_day: false },
                theme: Theme { seasonal: false },
                extras: Extras { surprises: false },
            }
        );
    }

    #[test]
    fn every_choice_is_read() {
        for (value, fps) in [
            (0, MaxFps::MatchMonitor),
            (30, MaxFps::Fps30),
            (60, MaxFps::Fps60),
            (120, MaxFps::Fps120),
        ] {
            assert_eq!(
                config(&format!("[display]\nmax_fps = {value}"))
                    .display
                    .max_fps,
                fps
            );
        }
        for s in ExitSensitivity::ALL {
            let text = format!("[input]\nexit_sensitivity = \"{}\"", s.name());
            assert_eq!(config(&text).input.exit_sensitivity, s);
        }
    }

    // Row: out-of-range numbers are clamped.

    #[test]
    fn out_of_range_numbers_are_clamped() {
        assert_eq!(flight("[flight]\ncount = 0").count, 1);
        assert_eq!(flight("[flight]\ncount = -5").count, 1);
        assert_eq!(flight("[flight]\ncount = 51").count, 50);
        assert_eq!(flight("[flight]\ncount = 9223372036854775807").count, 50);
        assert_eq!(flight("[flight]\nspeed = 0.1").speed, 0.25);
        assert_eq!(flight("[flight]\nspeed = 3.5").speed, 3.0);
        assert_eq!(flight("[flight]\nspeed = -1e300").speed, 0.25);
        assert_eq!(flight("[flight]\nscale = 0.0").scale, 0.5);
        assert_eq!(flight("[flight]\nscale = 1e300").scale, 2.0);
    }

    #[test]
    fn a_clamped_item_is_noted_by_its_key() {
        let loaded = load("[flight]\ncount = 99");
        assert_eq!(loaded.notes.len(), 1);
        assert!(
            loaded.notes[0].starts_with("flight.count"),
            "{:?}",
            loaded.notes
        );
    }

    // Row: non-finite floats fall back for that item only.

    #[test]
    fn non_finite_floats_fall_back_for_that_item_only() {
        for value in ["nan", "+nan", "-nan", "inf", "+inf", "-inf"] {
            let f = flight(&format!(
                "[flight]\ncount = 7\nspeed = {value}\nscale = {value}"
            ));
            assert_eq!(f.speed, 1.0, "value {value}");
            assert_eq!(f.scale, 1.0, "value {value}");
            assert_eq!(f.count, 7, "value {value}");
        }
    }

    // Row: an integer in a float item is accepted.

    #[test]
    fn an_integer_in_a_float_item_is_accepted() {
        assert_eq!(flight("[flight]\nspeed = 2").speed, 2.0);
        assert_eq!(flight("[flight]\nscale = 1").scale, 1.0);
        assert_eq!(flight("[flight]\nscale = 5").scale, 2.0);
        assert_eq!(flight("[flight]\nspeed = 0").speed, 0.25);
    }

    // Row: a float in an integer item falls back for that item.

    #[test]
    fn a_float_in_an_integer_item_falls_back() {
        let f = flight("[flight]\ncount = 3.0\nspeed = 2.0");
        assert_eq!(f.count, 12);
        assert_eq!(f.speed, 2.0);
        assert_eq!(
            config("[display]\nmax_fps = 30.0").display.max_fps,
            MaxFps::Fps60
        );
    }

    // Row: values that are not a choice, and other type mismatches.

    #[test]
    fn values_that_are_not_a_choice_fall_back() {
        assert_eq!(
            config("[display]\nmax_fps = 45").display.max_fps,
            MaxFps::Fps60
        );
        assert_eq!(
            config("[display]\nmax_fps = -60").display.max_fps,
            MaxFps::Fps60
        );
        assert_eq!(
            config("[display]\nmonitors = \"left\"").display.monitors,
            Monitors::All
        );
        // Choices are exact: case and spaces matter.
        assert_eq!(
            config("[display]\nmonitors = \"Primary\"").display.monitors,
            Monitors::All
        );
        assert_eq!(
            config("[input]\nexit_sensitivity = \"high \"")
                .input
                .exit_sensitivity,
            ExitSensitivity::Medium
        );
    }

    #[test]
    fn flight_style_is_read_and_falls_back_to_tumbling() {
        assert_eq!(
            flight("[flight]\nstyle = \"tumbling\"").style,
            Style::Tumbling
        );
        assert_eq!(flight("[flight]\nstyle = \"level\"").style, Style::Level);
        // Choices are exact, and other types fall back with a note.
        for text in [
            "[flight]\nstyle = \"Level\"",
            "[flight]\nstyle = \"spin\"",
            "[flight]\nstyle = 1",
            "[flight]\nstyle = true",
        ] {
            let loaded = load(text);
            assert_eq!(loaded.config.flight.style, Style::Tumbling, "{text}");
            assert!(!loaded.notes.is_empty(), "{text}");
        }
        // A file of v0.2.0 has no style: the default, without a note.
        let loaded = load("schema_version = 1\n[flight]\ncount = 3");
        assert_eq!(loaded.config.flight.style, Style::Tumbling);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
    }

    #[test]
    fn food_count_is_read_within_its_range() {
        assert_eq!(flight("[flight]\nfood_count = 30").food_count, 30);
        assert_eq!(flight("[flight]\nfood_count = 0").food_count, 0);
        // Out of range is clamped; other types fall back to the default
        // (the validation rules of the settings specification).
        for (text, want) in [
            ("[flight]\nfood_count = 31", 30),
            ("[flight]\nfood_count = -1", 0),
            ("[flight]\nfood_count = 2.0", 4),
            ("[flight]\nfood_count = \"4\"", 4),
        ] {
            let loaded = load(text);
            assert_eq!(loaded.config.flight.food_count, want, "{text}");
            assert!(!loaded.notes.is_empty(), "{text}");
        }
        assert_eq!(FOOD_COUNT_RANGE, 0..=30);
    }

    #[test]
    fn clock_settings_are_read_and_fall_back() {
        assert!(!config("[clock]\nenabled = false").clock.enabled);
        assert_eq!(
            config("[clock]\nformat = \"12h\"").clock.format,
            ClockFormat::H12
        );
        for mode in ClockMode::ALL {
            let text = format!("[clock]\nmode = \"{}\"", mode.name());
            assert_eq!(config(&text).clock.mode, mode, "{text}");
        }
        for text in [
            "[clock]\nmode = \"Timer\"",
            "[clock]\nmode = \"both\"",
            "[clock]\nmode = 1",
            "[clock]\nenabled = \"false\"",
            "[clock]\nenabled = 0",
            "[clock]\nformat = \"12H\"",
            "[clock]\nformat = 12",
            "clock = true",
        ] {
            let loaded = load(text);
            assert_eq!(loaded.config.clock, Clock::default(), "{text}");
            assert!(!loaded.notes.is_empty(), "{text}");
        }
        // A file of v0.4.0 has no clock.mode: mixed, without a note.
        let loaded = load("schema_version = 3\n[clock]\nenabled = true\nformat = \"12h\"");
        assert_eq!(loaded.config.clock.mode, ClockMode::Mixed);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        // A file of v0.2.0 has no [clock]: the defaults, without a note.
        let loaded = load("schema_version = 1\n[flight]\ncount = 3");
        assert_eq!(loaded.config.clock, Clock::default());
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
    }

    #[test]
    fn background_settings_are_read_and_fall_back() {
        assert!(
            !config("[background]\ntime_of_day = false")
                .background
                .time_of_day
        );
        assert!(
            config("[background]\ntime_of_day = true")
                .background
                .time_of_day
        );
        for text in [
            "[background]\ntime_of_day = \"false\"",
            "[background]\ntime_of_day = 0",
            "background = false",
        ] {
            let loaded = load(text);
            assert_eq!(loaded.config.background, Background::default(), "{text}");
            assert!(!loaded.notes.is_empty(), "{text}");
        }
        // A file of v0.4.0 has no [background]: the default, without a note.
        let loaded = load("schema_version = 3\n[display]\none_space = false");
        assert_eq!(loaded.config.background, Background::default());
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
    }

    #[test]
    fn extras_settings_are_read_and_fall_back() {
        assert!(!config("[extras]\nsurprises = false").extras.surprises);
        assert!(config("[extras]\nsurprises = true").extras.surprises);
        for text in ["[extras]\nsurprises = 1", "extras = false"] {
            let loaded = load(text);
            assert_eq!(loaded.config.extras, Extras::default(), "{text}");
            assert!(!loaded.notes.is_empty(), "{text}");
        }
        // A file of v0.5.0-alpha.4 has no [extras]: the default, without a
        // note.
        let loaded = load("schema_version = 4\n[theme]\nseasonal = false");
        assert!(loaded.config.extras.surprises);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
    }

    #[test]
    fn theme_settings_are_read_and_fall_back() {
        assert!(!config("[theme]\nseasonal = false").theme.seasonal);
        assert!(config("[theme]\nseasonal = true").theme.seasonal);
        for text in [
            "[theme]\nseasonal = \"false\"",
            "[theme]\nseasonal = 0",
            "theme = false",
        ] {
            let loaded = load(text);
            assert_eq!(loaded.config.theme, Theme::default(), "{text}");
            assert!(!loaded.notes.is_empty(), "{text}");
        }
        // A file of v0.5.0-alpha.1 has no [theme]: the default, without a
        // note.
        let loaded = load("schema_version = 4\n[background]\ntime_of_day = false");
        assert_eq!(loaded.config.theme, Theme::default());
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
    }

    #[test]
    fn other_type_mismatches_fall_back() {
        assert_eq!(flight("[flight]\ncount = \"12\"").count, 12);
        assert_eq!(flight("[flight]\ncount = \"3\"").count, 12);
        assert_eq!(flight("[flight]\nspeed = true").speed, 1.0);
        assert_eq!(flight("[flight]\nscale = [1.5]").scale, 1.0);
        assert_eq!(
            config("[display]\nmax_fps = \"30\"").display.max_fps,
            MaxFps::Fps60
        );
        assert_eq!(
            config("[display]\nmonitors = 1").display.monitors,
            Monitors::All
        );
        assert!(config("[display]\none_space = \"no\"").display.one_space);
        assert_eq!(
            config("[input]\nexit_sensitivity = { level = \"high\" }")
                .input
                .exit_sensitivity,
            ExitSensitivity::Medium
        );
        assert_eq!(flight("[flight]\ncount = 1979-05-27").count, 12);
    }

    #[test]
    fn a_table_of_the_wrong_type_falls_back_for_its_items() {
        let c = config("flight = 3\ndisplay = \"all\"\n[input]\nexit_sensitivity = \"low\"");
        assert_eq!(c.flight, Flight::default());
        assert_eq!(c.display, Display::default());
        assert_eq!(c.input.exit_sensitivity, ExitSensitivity::Low);
    }

    #[test]
    fn one_bad_item_keeps_the_others() {
        let c = config(
            "[flight]\ncount = \"many\"\nspeed = 1.5\nscale = nan\n\
             [display]\nmax_fps = 120\nmonitors = 2\n",
        );
        assert_eq!(c.flight.count, 12);
        assert_eq!(c.flight.speed, 1.5);
        assert_eq!(c.flight.scale, 1.0);
        assert_eq!(c.display.max_fps, MaxFps::Fps120);
        assert_eq!(c.display.monitors, Monitors::All);
    }

    // Row: unknown keys are ignored.

    #[test]
    fn unknown_keys_are_ignored() {
        let loaded = load(
            "palette = \"night\"\n\
             [flight]\ncount = 5\nfood_count = 4\n\
             [clock]\nenabled = true\n",
        );
        assert_eq!(loaded.source, Source::File);
        assert_eq!(loaded.config.flight.count, 5);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
    }

    // Row: a newer schema_version.

    #[test]
    fn a_newer_schema_uses_the_readable_items_and_asks_before_writing() {
        let loaded = load("schema_version = 5\n[flight]\ncount = 9\nwings = 2\n");
        assert_eq!(loaded.config.flight.count, 9);
        assert_eq!(loaded.newer_schema, Some(5));
    }

    #[test]
    fn the_current_or_no_schema_version_needs_no_confirmation() {
        // Why 4: v0.5.0 added background.time_of_day (ADR-0027, plan 0010
        // E-1); files of v0.4.0 are 3, of v0.3.0 are 2 and of v0.2.0 are 1.
        assert_eq!(SCHEMA_VERSION, 4);
        assert_eq!(load("schema_version = 4").newer_schema, None);
        assert_eq!(load("schema_version = 3").newer_schema, None);
        assert_eq!(load("schema_version = 2").newer_schema, None);
        assert_eq!(load("schema_version = 1").newer_schema, None);
        assert_eq!(load("[flight]\ncount = 3").newer_schema, None);
    }

    #[test]
    fn an_invalid_schema_version_is_read_as_the_current_one() {
        // Why: decided in ADR-0024 (E-3).
        for text in [
            "schema_version = 0",
            "schema_version = -1",
            "schema_version = \"2\"",
            "schema_version = 2.0",
        ] {
            let loaded = load(&format!("{text}\n[flight]\ncount = 3"));
            assert_eq!(loaded.newer_schema, None, "{text}");
            assert_eq!(loaded.config.flight.count, 3, "{text}");
        }
    }

    // Writing.

    #[test]
    fn the_defaults_are_written_as_in_the_specification() {
        assert_eq!(
            to_toml(&Config::default()),
            "schema_version = 4\n\
             \n\
             [flight]\n\
             count = 12\n\
             speed = 1.0\n\
             scale = 1.0\n\
             style = \"tumbling\"\n\
             food_count = 4\n\
             \n\
             [display]\n\
             max_fps = 60\n\
             monitors = \"all\"\n\
             one_space = true\n\
             \n\
             [input]\n\
             exit_sensitivity = \"medium\"\n\
             \n\
             [clock]\n\
             enabled = true\n\
             format = \"24h\"\n\
             mode = \"mixed\"\n\
             \n\
             [background]\n\
             time_of_day = true\n\
             \n\
             [theme]\n\
             seasonal = true\n\
             \n\
             [extras]\n\
             surprises = true\n"
        );
    }

    #[test]
    fn written_settings_read_back_unchanged() {
        let c = Config {
            flight: Flight {
                count: 50,
                speed: 0.25,
                scale: 1.35,
                style: Style::Level,
                food_count: 30,
            },
            display: Display {
                max_fps: MaxFps::MatchMonitor,
                monitors: Monitors::Primary,
                one_space: false,
            },
            input: Input {
                exit_sensitivity: ExitSensitivity::Low,
            },
            clock: Clock {
                enabled: false,
                format: ClockFormat::H12,
                mode: ClockMode::Clock,
            },
            background: Background { time_of_day: false },
            theme: Theme { seasonal: false },
            extras: Extras { surprises: false },
        };
        let loaded = load(&to_toml(&c));
        assert_eq!(loaded.config, c);
        assert_eq!(loaded.source, Source::File);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
    }

    // Uses of the settings.

    #[test]
    fn sensitivity_maps_to_the_specified_thresholds() {
        assert_eq!(ExitSensitivity::Low.threshold_px(), 48);
        assert_eq!(ExitSensitivity::Medium.threshold_px(), 16);
        assert_eq!(ExitSensitivity::High.threshold_px(), 4);
    }

    #[test]
    fn flight_settings_become_the_simulation_parameters() {
        let c = config(
            "[flight]\ncount = 20\nspeed = 2.5\nscale = 0.5\nfood_count = 7\n\
             [clock]\nenabled = false\nmode = \"timer\"\n\
             [extras]\nsurprises = false\n\
             [theme]\nseasonal = false",
        );
        assert_eq!(
            c.sim_params(),
            SimParams {
                count: 20,
                speed: 2.5,
                scale: 0.5,
                food_count: 7,
                clock_enabled: false,
                clock_mode: ClockMode::Timer,
                surprises: false,
                seasonal: false,
                preview: false,
            }
        );
        assert_eq!(Config::default().sim_params(), SimParams::default());
    }
}

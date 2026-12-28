//! 3D flight of the microwaves (plan 0005, F-02 to F-04 and F-08; ADR-0026).
//!
//! Coordinates: view space of [`crate::space`]. The camera is at the origin
//! and looks along -z, y is up. The unit is the body height (the body is
//! [`BODY_SIZE`] at `scale` 1.0). Each flyer keeps its distance from the
//! camera (its depth along -z) and flies from the upper right to the lower
//! left (left 2, down 1, as in v0.2.0), at the same speed whatever its depth,
//! so farther flyers look smaller and slower (F-08).
//!
//! Each microwave carries what its LED display shows: the clock, or a
//! countdown timer that shows `End` at zero and lets one food item burst out
//! forward, which is removed once it leaves the view (plan 0010, T-06).
//!
//! The world advances in fixed steps of [`TIME_STEP`] (from [`crate::sim`]),
//! at most [`MAX_ELAPSED`] per call, and rendering interpolates between the
//! previous and the current step, so motion stays smooth at any display
//! refresh rate.
//!
//! The look values below are the starting values set with the spike
//! (ADR-0026, "見た目の値"). The maintainer found them fine in motion with
//! `v0.3.0-alpha.4` (plan 0005, E-1, task 10-3); the change of brightness by
//! rotation is checked on a directly connected monitor with `v0.3.0-alpha.5`.

use std::f32::consts::TAU;
use std::ops::RangeInclusive;
use std::time::Duration;

use std::f32::consts::FRAC_PI_2;

use crate::clock::{ClockMode, Led, LocalDate, LocalTime, Weekday};
use crate::rng::Rng;
use crate::sim::{MAX_ELAPSED, SimParams, TIME_STEP};
use crate::space::{Mat4, Quat, Vec3};

/// Size of the body box (width, height, depth) at `scale` 1.0, in body
/// heights: the proportions of the SVG art (ADR-0026).
pub const BODY_SIZE: Vec3 = Vec3::new(1.5, 1.0, 1.3125);

/// Radius of a sphere around the body center that holds the whole
/// microwave at `scale` 1.0, the open door included.
///
/// Why 1.75: the corners of the body box are 1.115 from the center, and the
/// free edge of the door opened 70 degrees reaches about 1.70 (its thickness
/// included) with the door of the renderer's mesh
/// (`crates/app/src/model.rs`). A flyer only leaves the frustum once this
/// sphere is fully outside, so the mesh must stay within it; the renderer
/// checks that in its tests
/// (`model::tests::whole_microwave_stays_within_the_bounding_radius`).
pub const BOUNDING_RADIUS: f32 = 1.75;

// Why: the values from here to `LEVEL_ROLL_DEG` are the starting values of
// the spike (plan 0005, E-1; ADR-0026), except the speed factor, which keeps
// the v0.2.0 range (plan 0005, task 5). The maintainer found them fine in
// motion with `v0.3.0-alpha.4` (plan 0005, E-1, task 10-3).

/// Vertical field of view in degrees.
pub(crate) const FOV_Y_DEG: f32 = 40.0;
/// Near and far clip planes in body heights.
pub(crate) const NEAR: f32 = 1.0;
pub(crate) const FAR: f32 = 100.0;
/// Range of the flyer depths (distance from the camera along -z).
const DEPTH_RANGE: (f32, f32) = (10.0, 26.0);
/// Flight speed in body heights per second at `speed` 1.0, for every depth.
const FLIGHT_SPEED: f32 = 2.4;
/// Range of the random per-flyer speed factor (the same as v0.2.0).
const SPEED_FACTOR_RANGE: (f32, f32) = (0.8, 1.2);
/// Range of the random tumbling speed in radians per second. Like the door
/// flaps, the tumbling does not follow `flight.speed`, so how fast the
/// shading of the faces changes depends on this range alone (guideline G-3).
const SPIN_RANGE: (f32, f32) = (0.35, 0.9);
/// Range of the random per-flyer door flap rate (flaps per second); the
/// same as v0.2.0 and well below the three flashes a second of guideline G-3.
const FLAP_RATE_RANGE: (f32, f32) = (1.2, 1.8);
/// Widest door opening in degrees (the same as v0.2.0).
const MAX_DOOR_DEG: f32 = 70.0;
/// Turntable speed in turns per second.
const TURNTABLE_RATE: f32 = 0.1;
/// The orientation of the Level style, in degrees: seen from the upper right
/// like the v0.2.0 sprite, tilted 8 degrees nose (left) down.
const LEVEL_YAW_DEG: f32 = -30.0;
const LEVEL_PITCH_DEG: f32 = 20.0;
const LEVEL_ROLL_DEG: f32 = 8.0;

/// Simulation steps in one second of the timer (plan 0010, F-03): the
/// timer counts the fixed steps, not the wall clock, so it pauses with the
/// simulation. 120 steps of [`TIME_STEP`] are one second within 1 µs.
const STEPS_PER_SECOND: u32 = (1_000_000_000 / TIME_STEP.as_nanos()) as u32;
/// Steps that `End` is shown when a timer reaches zero: about one second
/// (plan 0010, F-04).
const END_STEPS: u32 = STEPS_PER_SECOND;
/// Range of the timer's starting value in whole seconds, drawn each time a
/// microwave appears and each time its timer starts again (plan 0010, E-2).
const TIMER_SECONDS: RangeInclusive<u32> = 3..=8;
/// Speed of a food item that bursts out of a microwave, relative to that
/// microwave: forward, a little faster, so that it leaves the microwave
/// behind.
const BURST_SPEED_FACTOR: f32 = 1.5;

/// Flight direction (left 2, down 1) normalized: (-2, -1, 0) / sqrt(5).
const DIRECTION: Vec3 = Vec3::new(-0.894_427_2, -0.447_213_6, 0.0);

/// The body color of the gold microwave (plan 0014, E-01): after the
/// colors of the shapes, below [`crate::sim::BODY_COLORS`].
pub const GOLD: u8 = 5;
/// The chance that a microwave that appears again is gold (plan 0014, D-2).
const GOLD_CHANCE: f32 = 1.0 / 400.0;
/// E-08: the chance that a microwave with a lit display shows `HOT` (plan
/// 0015, D-2).
const HOT_CHANCE: f32 = 1.0 / 150.0;
/// The chance that a microwave that appears again brings a small follower
/// (O-21), and its size.
const FOLLOWER_CHANCE: f32 = 1.0 / 15.0;
const FOLLOWER_SIZE: f32 = 0.5;
/// How far behind its lead a follower flies, in body heights.
const FOLLOWER_GAP: f32 = 2.2;
/// The food line (O-25): how many items, and how far apart.
const FOOD_LINE: usize = 6;
const FOOD_LINE_GAP: f32 = 2.5;
/// The giant (O-27): its size and speed factor.
const GIANT_SIZE: f32 = 5.0;
const GIANT_SPEED: f32 = 0.4;
/// The light on the bodies at the darkest of a silhouette (O-28).
const SILHOUETTE_LIGHT: f32 = 0.05;
/// How fast the heading turns around on the reversed day, per second.
const HEADING_RATE: f32 = 2.0;
/// Seconds an orbit takes to turn the flyers in and out (plan 0015, D-1).
const ORBIT_EDGE: f32 = 2.0;
/// Seconds a mirror takes to turn the flyers over and back (plan 0015, D-1).
const MIRROR_EDGE: f32 = 2.0;
/// How far the camera comes closer during a dolly, and in how many seconds
/// (plan 0015, D-1).
const DOLLY: f32 = 3.0;
const DOLLY_EDGE: f32 = 4.0;
/// How far the camera goes back during a pull-back, and in how many seconds
/// (plan 0016, D-8).
const PULL: f32 = 1.0;
const PULL_EDGE: f32 = 6.0;
/// E-09: how many times a minute a microwave crosses the preview on
/// average, and its speed factor (plan 0016, D-9).
const HELLO_RATE: f32 = 1.0;
const HELLO_SPEED: f32 = 0.5;
/// Seconds an alignment takes to turn the flyers in and out (plan 0015,
/// D-1).
const ALIGN_EDGE: f32 = 2.0;
/// A formation (E-04): how many microwaves, and how far apart its rows and
/// sides are, in body heights (plan 0015, D-1).
const FORMATION: usize = 5;
const FORMATION_GAP: f32 = 2.5;
/// O-22: the chance that a microwave that brings no follower comes with
/// another on top, and how far up it rides, in body heights (plan 0015,
/// D-2).
const STACK_CHANCE: f32 = 1.0 / 20.0;
const STACK_GAP: f32 = 1.0;
/// Steps the one on top of a stack takes to slide into place.
const STACK_LAG_STEPS: u32 = STEPS_PER_SECOND;
/// O-20: how close two microwaves come, on the view in body heights and in
/// depth, to say `HI`, for how long, and how long until they can again
/// (plan 0015, D-2).
const GREET_NEAR: f32 = 3.0;
const GREET_DEPTH: f32 = 3.0;
const GREET_STEPS: u32 = 2 * STEPS_PER_SECOND;
const GREET_COOL_STEPS: u32 = 20 * STEPS_PER_SECOND;
/// T-15: how fast everything flies on a Monday, and in how many seconds the
/// pace turns when the date changes (plan 0016, D-4).
const MONDAY_PACE: f32 = 0.85;
const MONDAY_EDGE: f32 = 2.0;
/// T-07: after how many steps of the simulation everything keeps warm, in
/// how many seconds it turns, and how fast and how bright it is then (plan
/// 0016, D-5).
const WARM_AFTER_STEPS: u32 = 2 * 60 * 60 * STEPS_PER_SECOND;
const WARM_EDGE: f32 = 30.0;
const WARM_PACE: f32 = 0.8;
const WARM_LIGHT: f32 = 0.85;

/// A show of plan 0014: something that happens to the whole view for a
/// while, one at a time (D-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShowKind {
    /// E-15: everything stops, flies back for a moment and turns again.
    Reverse,
    /// E-16: every lit LED shows `Chn` at once.
    Chn,
    /// O-25: a line of food without a microwave.
    FoodLine,
    /// O-27: a giant microwave far away.
    Giant,
    /// O-18: everything draws one big loop.
    Loop,
    /// O-28: the bodies turn into silhouettes.
    Silhouette,
    /// O-18, the rest (plan 0015): everything circles the center of the
    /// view for a while.
    Orbit,
    /// O-28, the rest (plan 0015): every other flyer flies mirrored left
    /// for right, so that the flow is symmetric.
    Mirror,
    /// O-26 (plan 0015): the camera comes closer and goes back.
    Dolly,
    /// O-17 (plan 0015): every tumbling flyer turns to the same facing for
    /// a while.
    Align,
    /// E-04 (plan 0015): five microwaves pass in a V.
    Formation,
    /// O-26, the rest (plan 0016): the camera goes back and returns.
    PullBack,
}

impl ShowKind {
    /// Whether `extras.surprises` turns this show off (D-1).
    fn is_surprise(self) -> bool {
        matches!(
            self,
            ShowKind::Reverse | ShowKind::Chn | ShowKind::Formation
        )
    }

    /// Whether the show brings flyers and lasts until they have passed
    /// (D-3).
    fn brings_flyers(self) -> bool {
        matches!(
            self,
            ShowKind::FoodLine | ShowKind::Giant | ShowKind::Formation
        )
    }
}

/// Each show, how often it comes (times a minute on average) and how long
/// it lasts in seconds; 0 brings flyers and lasts until they have crossed
/// the view (plan 0014, D-2 and D-3).
const SHOWS: [(ShowKind, f32, f32); 12] = [
    (ShowKind::Reverse, 1.0 / 12.0, 4.0),
    (ShowKind::Chn, 1.0 / 8.0, 2.0),
    (ShowKind::FoodLine, 1.0 / 6.0, 0.0),
    (ShowKind::Giant, 1.0 / 7.0, 0.0),
    (ShowKind::Loop, 1.0 / 10.0, 12.0),
    (ShowKind::Silhouette, 1.0 / 12.0, 10.0),
    (ShowKind::Orbit, 1.0 / 10.0, 12.0),
    (ShowKind::Mirror, 1.0 / 10.0, 12.0),
    (ShowKind::Dolly, 1.0 / 8.0, 12.0),
    (ShowKind::Align, 1.0 / 8.0, 10.0),
    (ShowKind::Formation, 1.0 / 10.0, 0.0),
    (ShowKind::PullBack, 1.0 / 10.0, 16.0),
];

/// The running show and how far it is.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Show {
    kind: ShowKind,
    step: u32,
    steps: u32,
}

impl Show {
    /// Seconds since the show started.
    fn seconds(self) -> f32 {
        self.step as f32 / STEPS_PER_SECOND as f32
    }

    /// How far the show has turned things, from 0 to 1: up over the first
    /// `edge` seconds and down over the last `edge` of its length, with
    /// smoothstep (plan 0015, D-1).
    fn ramp(self, edge: f32) -> f32 {
        let length = self.steps as f32 / STEPS_PER_SECOND as f32;
        let t = self.seconds();
        let x = (t.min(length - t) / edge).clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    }
}

/// How the flyers are oriented (plan 0005, D-4 and D-10): the setting
/// `flight.style` (D-15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    /// Each flyer tumbles about its own random axis at its own speed (the
    /// default of the product, F-02).
    #[default]
    Tumbling,
    /// Every flyer shows the same sides, as in v0.2.0: one orientation for
    /// all, turned toward the line of sight of each flyer.
    Level,
}

impl Style {
    /// The value in the settings file.
    pub fn name(self) -> &'static str {
        match self {
            Style::Tumbling => "tumbling",
            Style::Level => "level",
        }
    }

    /// The style of a value in the settings file; values are exact.
    pub fn from_name(name: &str) -> Option<Self> {
        [Style::Tumbling, Style::Level]
            .into_iter()
            .find(|s| s.name() == name)
    }
}

/// What a flyer is (plan 0005, F-07 and D-17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Microwave,
    Food(Food),
}

/// The food that flies besides the microwaves (plan 0005, D-16 (1)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Food {
    /// A frozen boxed meal.
    Bento,
    /// A bag of microwave popcorn.
    Popcorn,
    /// A mug of a drink being warmed up.
    Mug,
    /// A steamed bun.
    Bun,
}

impl Food {
    pub const ALL: [Food; 4] = [Food::Bento, Food::Popcorn, Food::Mug, Food::Bun];
}

/// The shape of a microwave (plan 0013, E-1; ADR-0033).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// The box of [`BODY_SIZE`] with an LED panel.
    Standard,
    /// A smaller box with an LED panel.
    Compact,
    /// A taller oven range with a handle and a large LED.
    Oven,
    /// An old model with two dials and no LED.
    Dial,
}

impl Shape {
    pub const ALL: [Shape; 4] = [Shape::Standard, Shape::Compact, Shape::Oven, Shape::Dial];

    /// The body colors of this shape, below [`crate::sim::BODY_COLORS`] (plan
    /// 0013, E-6):
    /// silver 0, graphite 1, white 2, mint 3 and cream 4.
    pub fn colors(self) -> &'static [u8] {
        match self {
            Shape::Standard | Shape::Compact => &[0, 1, 2, 3],
            Shape::Oven => &[2, 1],
            Shape::Dial => &[4],
        }
    }
}

/// The shape and the body color of a microwave from one random draw below
/// 2^32: half are standard and the rest share the other shapes equally
/// (plan 0013, E-2), each in one of its colors.
fn shape_and_color(pick: u64) -> (Shape, u8) {
    let shape = match pick % 6 {
        0..=2 => Shape::Standard,
        3 => Shape::Compact,
        4 => Shape::Oven,
        _ => Shape::Dial,
    };
    let colors = shape.colors();
    (shape, colors[((pick / 6) % colors.len() as u64) as usize])
}

/// The weights of the kinds of food in [`Food::ALL`] (bento, popcorn, mug
/// and bun) at the local time `time` of `date` (plan 0016, D-3): one each,
/// but the mug in the morning, the bento at noon and the bun at night weigh
/// 3, and on a Friday night the popcorn weighs 4 instead (T-03 and T-08).
/// Without `theme.seasonal` or the time, one each (D-10).
fn food_weights(time: Option<LocalTime>, date: Option<LocalDate>, seasonal: bool) -> [u64; 4] {
    let Some(t) = time.filter(|_| seasonal) else {
        return [1, 1, 1, 1];
    };
    let friday = date.and_then(crate::clock::weekday) == Some(Weekday::Friday);
    match t.hour {
        5..=9 => [1, 1, 3, 1],
        11..=13 => [3, 1, 1, 1],
        18..=23 if friday => [1, 4, 1, 1],
        18..=23 => [1, 1, 1, 3],
        _ => [1, 1, 1, 1],
    }
}

/// The food of one random draw `pick` by the `weights` of [`Food::ALL`]: with
/// one each, the food of `pick % 4`, as before plan 0016 (N-02).
fn food_of(pick: u64, weights: [u64; 4]) -> Food {
    let mut u = pick % weights.iter().sum::<u64>();
    for (food, weight) in Food::ALL.into_iter().zip(weights) {
        if u < weight {
            return food;
        }
        u -= weight;
    }
    Food::Bun
}

/// Where and how to draw one flyer, interpolated for the current frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlyerInstance {
    /// Center of the body in view space.
    pub position: Vec3,
    /// Orientation of the body (a unit quaternion).
    pub orientation: Quat,
    /// Size multiplier of the body: the body is [`BODY_SIZE`] times this.
    pub scale: f32,
    /// Door opening angle in radians, from 0 (closed) to 70 degrees.
    pub door_angle: f32,
    /// Turntable phase in turns, in `[0, 1)`; the angle is `TAU` times this.
    pub turntable_phase: f32,
    /// Body color, one of the colors of `shape` (used by the microwaves only).
    pub color: u8,
    /// Shape of the microwave; always [`Shape::Standard`] for food, which
    /// does not use it.
    pub shape: Shape,
    /// A microwave or a food item. Food has no door and no turntable; its
    /// door angle and turntable phase are not used.
    pub kind: Kind,
    /// What the LED display shows; always [`Led::Off`] for food.
    pub led: Led,
}

/// The projection matrix of the camera for a screen of the given `aspect`
/// (width / height). An aspect that is not finite or not positive is
/// replaced by 1.0, as in [`World::new`].
pub fn projection(aspect: f32) -> Mat4 {
    Mat4::perspective(FOV_Y_DEG.to_radians(), valid_aspect(aspect), NEAR, FAR)
}

/// Door opening angle in radians for a flap phase in `[0, 1)`.
///
/// The door is closed at phase 0, opens smoothly to 70 degrees at phase 0.5
/// and closes again: the same shape as the door of the v0.2.0 sprite
/// (ADR-0023).
pub fn door_angle(flap: f32) -> f32 {
    let open = (1.0 - (TAU * flap).cos()) / 2.0;
    MAX_DOOR_DEG.to_radians() * open
}

/// `aspect` if it is finite and positive, 1.0 otherwise (for example from a
/// minimized window with zero height).
fn valid_aspect(aspect: f32) -> f32 {
    if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        1.0
    }
}

/// One flyer: the previous and the current step state, and what stays the
/// same until it respawns. Phases are in turns, in `[0, 1)`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Flyer {
    prev_position: Vec3,
    position: Vec3,
    velocity: Vec3,
    /// Tumbling axis (a unit vector).
    axis: Vec3,
    /// Tumbling speed in turns per second.
    spin_rate: f32,
    prev_spin: f32,
    spin: f32,
    /// Orientation at spin phase 0.
    initial: Quat,
    prev_flap: f32,
    flap: f32,
    /// Flaps per second.
    flap_rate: f32,
    prev_turntable: f32,
    turntable: f32,
    color: u8,
    shape: Shape,
    kind: Kind,
    display: Display,
    /// A food item that burst out of a microwave: it is removed, not
    /// respawned, when it leaves the view (plan 0010, N-02). The followers,
    /// the food line and the giant of plan 0014 are temporary too.
    temporary: bool,
    /// Size multiplier of this flyer on top of the world's: 1 except for
    /// the followers and the giant (plan 0014).
    size: f32,
    /// Brought by a show (the food line, the giant): the show lasts until
    /// every such flyer has left (D-3).
    show: bool,
    /// Flies mirrored left for right while a mirror runs (plan 0015, O-28).
    mirror: bool,
    /// Steps left showing `HI`, and then steps until it can again (plan
    /// 0015, O-20).
    greet: u32,
    greet_cool: u32,
    /// Whether `spin` has wrapped an odd number of times: the quaternion of
    /// a full turn is the negative of the start, so this keeps the
    /// orientation of the spin continuous as a quaternion (plan 0015, O-17).
    spin_odd: bool,
    /// The one on top of a stack: drawn on the up of its own body, which
    /// moves, turns and looks as the one below (plan 0015, O-22 and D-6).
    stacked: bool,
    /// How far behind its place the one on top starts, and the steps left
    /// until it is in place.
    lag: Vec3,
    lag_steps: u32,
    /// Shows `HOT` over its display until it leaves; the clock or the timer
    /// runs on beneath, but no food bursts out (plan 0015, E-08 and D-6).
    hot: bool,
    /// The sign of the shared facing to turn toward during an alignment,
    /// fixed when the alignment starts or the flyer appears, so that the
    /// turn never jumps (plan 0015, O-17).
    align_sign: f32,
    /// E-09: crosses the preview and shows `HI` until it leaves (plan
    /// 0016, D-9).
    hello: bool,
}

/// The LED display of a flyer, counted in steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Display {
    Off,
    Clock,
    /// Steps left until the timer reaches zero.
    Timer(u32),
    /// Steps left showing `End`.
    End(u32),
}

impl Display {
    /// What the LED shows: the timer in whole seconds, rounded up, so that
    /// it shows `0:01` in its last second and never `0:00`.
    fn led(self) -> Led {
        match self {
            Display::Off => Led::Off,
            Display::Clock => Led::Clock,
            Display::Timer(steps) => Led::Timer {
                seconds: steps.div_ceil(STEPS_PER_SECOND),
            },
            Display::End(_) => Led::End,
        }
    }
}

/// The simulated world: a set of flyers that cross the view.
#[derive(Debug, Clone)]
pub struct World {
    rng: Rng,
    style: Style,
    /// Half width and half height of the view at depth 1.
    tan_x: f32,
    tan_y: f32,
    /// How far past the left and the bottom edge of the view (along x and
    /// y) the center of a flyer can be while its bounding sphere still
    /// touches the view. See [`World::half_extents`].
    margin_x: f32,
    margin_y: f32,
    scale: f32,
    /// Flight speed before the per-flyer factor.
    speed: f32,
    /// What the LED displays show; `None` when `clock.enabled` is off.
    clock: Option<ClockMode>,
    flyers: Vec<Flyer>,
    accumulator: Duration,
    /// The draws of plan 0014 (the shows, gold, the followers): another
    /// sequence than `rng`, so that the flyers are drawn as before (N-02).
    events: Rng,
    /// `extras.surprises` (D-1).
    surprises: bool,
    /// The running show, if any (D-3).
    show: Option<Show>,
    /// Steps until the next show starts.
    next_show: u32,
    /// Whether the caller asks for the reversed day (E-06).
    reversed: bool,
    /// The heading: 1 forward, -1 reversed; it turns around smoothly.
    heading: f32,
    /// `theme.seasonal` (plan 0016, D-10).
    seasonal: bool,
    /// The local date and time the caller told last (plan 0016, D-1).
    date: Option<LocalDate>,
    time: Option<LocalTime>,
    /// The pace of Monday, from [`MONDAY_PACE`] to 1 (T-15), and how far
    /// everything keeps warm, from 0 to 1 (T-07).
    monday: f32,
    warm: f32,
    /// Steps since the world was created (T-07).
    age: u32,
    /// Whether the world is drawn in the preview, and the steps until a
    /// microwave crosses it next (plan 0016, E-09).
    preview: bool,
    next_hello: u32,
}

impl World {
    /// Creates a world of `params.count` microwaves and `params.food_count`
    /// food items, spread over the view. The microwaves come first.
    ///
    /// `aspect` is the screen width divided by its height; a value that is
    /// not finite or not positive is replaced by 1.0. `params.speed` and
    /// `params.scale` multiply the flight speed and the size; callers pass
    /// finite, positive values (`core::config` validates them).
    pub fn new(seed: u64, aspect: f32, params: SimParams, style: Style) -> Self {
        let tan_y = (FOV_Y_DEG.to_radians() / 2.0).tan();
        Self::with_view(seed, tan_y * valid_aspect(aspect), tan_y, params, style)
    }

    /// Creates a world like [`World::new`] for a view whose half width and
    /// half height at depth 1 are `tan_x` and `tan_y` (for one space over
    /// several monitors, `core::span::Space::half_tan`). Callers pass finite,
    /// positive values.
    pub fn with_view(seed: u64, tan_x: f32, tan_y: f32, params: SimParams, style: Style) -> Self {
        // The bounding sphere is fully outside the left plane of the view
        // once its center is farther than the radius from that plane. At
        // depth d the plane is at x = -d * tan_x, and the radius measured
        // along x is radius / cos = radius * sqrt(1 + tan_x^2). The same
        // holds for the bottom plane with tan_y.
        let radius = BOUNDING_RADIUS * params.scale;
        let mut world = Self {
            rng: Rng::new(seed),
            style,
            tan_x,
            tan_y,
            margin_x: radius * (1.0 + tan_x * tan_x).sqrt(),
            margin_y: radius * (1.0 + tan_y * tan_y).sqrt(),
            scale: params.scale,
            speed: FLIGHT_SPEED * params.speed,
            clock: params.clock_enabled.then_some(params.clock_mode),
            flyers: Vec::new(),
            accumulator: Duration::ZERO,
            events: Rng::new(seed ^ 0x5DEE_CE66_D1CE_4E5B),
            surprises: params.surprises,
            show: None,
            next_show: 0,
            reversed: false,
            heading: 1.0,
            seasonal: params.seasonal,
            date: None,
            time: None,
            monday: 1.0,
            warm: 0.0,
            age: 0,
            preview: params.preview,
            next_hello: 0,
        };
        world.next_show = world.show_gap();
        // Only the preview draws it, so that the shows elsewhere are drawn
        // as before.
        if world.preview {
            world.next_hello = world.hello_gap();
        }
        // Start in the state the respawn keeps (see `respawn`): depths spread
        // evenly over the range, flyers spread evenly over the view.
        let food = (0..params.count)
            .map(|_| false)
            .chain((0..params.food_count).map(|_| true));
        world.flyers = food
            .map(|food| {
                let depth = world.rng.range_f32(DEPTH_RANGE.0, DEPTH_RANGE.1);
                let (hx, hy) = world.half_extents(depth);
                let x = world.rng.range_f32(-hx, hx);
                let y = world.rng.range_f32(-hy, hy);
                world.spawn(Vec3::new(x, y, -depth), food)
            })
            .collect();
        world
    }

    /// Advances the simulation by `elapsed` wall-clock time.
    ///
    /// `elapsed` is clamped to [`MAX_ELAPSED`]. The simulation runs a whole
    /// number of [`TIME_STEP`]s; the remainder is kept for the next call.
    pub fn advance(&mut self, elapsed: Duration) {
        self.accumulator += elapsed.min(MAX_ELAPSED);
        while self.accumulator >= TIME_STEP {
            self.step();
            self.accumulator -= TIME_STEP;
        }
    }

    /// Returns the flyers to draw, interpolated between the last two steps.
    pub fn instances(&self) -> Vec<FlyerInstance> {
        let alpha = self.alpha();
        let level = level_orientation();
        // O-26: the camera comes closer, so everything is drawn nearer; the
        // flyers themselves stay where they are (plan 0015, D-1).
        let dolly = DOLLY * self.ramp_of(ShowKind::Dolly, DOLLY_EDGE);
        // The rest of O-26: the camera goes back (plan 0016, D-8).
        let pull = self.pull();
        let align = self.ramp_of(ShowKind::Align, ALIGN_EDGE);
        // T-10 and T-05: every lit display shows the clock, whose mask the
        // caller makes; the timers run on beneath (plan 0016, D-6 and D-7).
        let clock = crate::theme::repdigit_minute(self.time, self.surprises)
            || crate::theme::countdown(self.time, self.date, self.seasonal);
        let mut out = Vec::with_capacity(self.flyers.len());
        for f in &self.flyers {
            let instance = {
                let mut position = f.prev_position + (f.position - f.prev_position).scale(alpha);
                position.z += dolly - pull;
                let orientation = match self.style {
                    Style::Tumbling => {
                        let own = spun(f, alpha);
                        // O-17: toward the facing of the Level style.
                        if align > 0.0 {
                            nlerp(own, toward(position) * level, align, f.align_sign)
                        } else {
                            own
                        }
                    }
                    Style::Level => toward(position) * level,
                };
                let chn = self.show.is_some_and(|s| s.kind == ShowKind::Chn);
                let led = if f.hello {
                    Led::Hi
                } else if clock && f.display != Display::Off {
                    Led::Clock
                } else if chn && f.display != Display::Off {
                    Led::Chn
                } else if f.greet > 0 {
                    Led::Hi
                } else if f.hot && f.display != Display::Off {
                    Led::Hot
                } else {
                    f.display.led()
                };
                FlyerInstance {
                    position,
                    orientation,
                    scale: self.scale * f.size,
                    door_angle: door_angle(interpolate_phase(f.prev_flap, f.flap, alpha)),
                    turntable_phase: interpolate_phase(f.prev_turntable, f.turntable, alpha),
                    color: f.color,
                    shape: f.shape,
                    kind: f.kind,
                    led,
                }
            };
            if f.stacked {
                // O-22: on the up of the body below, turning with it, after
                // sliding in from behind (plan 0015, D-6).
                let up = Vec3::new(0.0, STACK_GAP * instance.scale, 0.0);
                let left = (f.lag_steps as f32 - alpha).max(0.0) / STACK_LAG_STEPS as f32;
                let behind = left * left * (3.0 - 2.0 * left);
                out.push(FlyerInstance {
                    position: instance.position
                        + instance.orientation.rotate(up)
                        + f.lag.scale(behind),
                    ..instance
                });
            } else {
                out.push(instance);
            }
        }
        out
    }

    /// Interpolation factor in `[0, 1)`: how far the accumulator is into the next step.
    fn alpha(&self) -> f32 {
        (self.accumulator.as_secs_f64() / TIME_STEP.as_secs_f64()) as f32
    }

    /// Runs one fixed step: moves every flyer, runs the timers, respawns
    /// the flyers that left the view and removes the burst food that left
    /// it.
    fn step(&mut self) {
        let dt = TIME_STEP.as_secs_f32();
        self.run_pace(dt);
        self.run_shows(dt);
        self.run_hello();
        // Where food bursts out this step: the position and the velocity of
        // each microwave whose timer reached zero.
        let mut bursts = Vec::new();
        let mut left = 0;
        for i in 0..self.flyers.len() {
            let moving = self.moving(&self.flyers[i]);
            let f = &mut self.flyers[i];
            f.prev_position = f.position;
            f.position = f.position + moving.scale(dt);
            f.prev_spin = f.spin;
            f.spin = wrap_phase(f.spin + f.spin_rate * dt);
            if f.spin < f.prev_spin {
                f.spin_odd = !f.spin_odd;
            }
            f.prev_flap = f.flap;
            f.flap = wrap_phase(f.flap + f.flap_rate * dt);
            f.prev_turntable = f.turntable;
            f.turntable = wrap_phase(f.turntable + TURNTABLE_RATE * dt);
            f.greet = f.greet.saturating_sub(1);
            f.lag_steps = f.lag_steps.saturating_sub(1);
            f.greet_cool = f.greet_cool.saturating_sub(1);
            match f.display {
                Display::Timer(steps) if steps <= 1 => {
                    f.display = Display::End(END_STEPS);
                    // The one on top of a stack does not burst a second food.
                    bursts.push((
                        f.position,
                        f.velocity,
                        f.temporary,
                        f.size,
                        f.hot || f.stacked,
                    ));
                }
                Display::Timer(steps) => f.display = Display::Timer(steps - 1),
                Display::End(steps) if steps <= 1 => {
                    // A temporary microwave draws from the sequence of the
                    // shows, so the flyers that keep flying are drawn as
                    // before (N-02).
                    let rng = if f.temporary {
                        &mut self.events
                    } else {
                        &mut self.rng
                    };
                    f.display = Display::Timer(Self::timer_steps(rng));
                }
                Display::End(steps) => f.display = Display::End(steps - 1),
                Display::Off | Display::Clock => {}
            }
            // Flyers leave through the left and the bottom of the view, or
            // the right and the top when they fly back.
            let temporary = f.temporary;
            let food = matches!(f.kind, Kind::Food(_));
            if self.gone(&self.flyers[i], moving) {
                if temporary {
                    left += 1;
                } else {
                    let mirror = self.flyers[i].mirror;
                    self.flyers[i] = self.respawn_as(food, mirror);
                }
            }
        }
        if left > 0 {
            let mut flyers = std::mem::take(&mut self.flyers);
            flyers.retain(|f| !(f.temporary && self.gone(f, self.moving(f))));
            self.flyers = flyers;
        }
        if self.ramp_of(ShowKind::Align, ALIGN_EDGE) >= 1.0 {
            // While fully aligned the sign does not show: choose the shorter
            // way back to the spin (plan 0015, O-17).
            let level = level_orientation();
            for f in &mut self.flyers {
                f.align_sign = side(spun(f, 1.0), toward(f.position) * level);
            }
        }
        self.sync_stacks();
        self.greet();
        for (position, velocity, temporary, size, hot) in bursts {
            let mut food = if temporary {
                self.spawn_extra(position, true)
            } else {
                self.spawn(position, true)
            };
            if hot {
                // E-08: nothing bursts out, but the food is drawn all the
                // same so that the flyers are drawn as before (plan 0015,
                // D-6).
                continue;
            }
            food.velocity = velocity.scale(BURST_SPEED_FACTOR);
            food.temporary = true;
            // As large as the microwave it burst out of.
            food.size = size;
            self.flyers.push(food);
        }
    }

    /// Keeps the one on top of each stack as one with the one below: the
    /// mark of a mirror and the display, whose timer the two draw again
    /// from different sequences (plan 0015, D-6). The one below is the kept
    /// flyer at the same place moving the same way; when it has been put
    /// back, the one on top is leaving and keeps its own.
    fn sync_stacks(&mut self) {
        for i in 0..self.flyers.len() {
            if !self.flyers[i].stacked {
                continue;
            }
            let top = self.flyers[i];
            let low = self
                .flyers
                .iter()
                .find(|f| !f.temporary && f.position == top.position && f.velocity == top.velocity);
            if let Some(low) = low.copied() {
                let f = &mut self.flyers[i];
                f.mirror = low.mirror;
                f.display = low.display;
                f.hot = low.hot;
            }
        }
    }

    /// O-20: two microwaves with a lit display that come close and move
    /// closer show `HI` for a while; a microwave that showed it waits before
    /// it can again (counted from the start).
    /// `HOT` stays until its microwave leaves (E-08).
    fn greet(&mut self) {
        let can = |f: &Flyer| {
            f.kind == Kind::Microwave && f.display != Display::Off && !f.hot && f.greet_cool == 0
        };
        let near = GREET_NEAR * self.scale;
        // Sorted by x, so that only the flyers within `near` along x are
        // compared: a few each, even among thousands.
        let mut order: Vec<usize> = (0..self.flyers.len())
            .filter(|&i| can(&self.flyers[i]))
            .collect();
        order.sort_by(|&a, &b| {
            self.flyers[a]
                .position
                .x
                .total_cmp(&self.flyers[b].position.x)
        });
        // Coming closer in the flow, not as an orbit turns each by where it
        // is: two that fly side by side stay apart (plan 0015, D-6).
        let moving: Vec<Vec3> = order.iter().map(|&i| self.flow(&self.flyers[i])).collect();
        let mut met = Vec::new();
        for (n, &i) in order.iter().enumerate() {
            let a = self.flyers[i].position;
            for (m, &j) in order.iter().enumerate().skip(n + 1) {
                let d = self.flyers[j].position - a;
                if d.x >= near {
                    break;
                }
                // Coming closer on the view: not two that fly side by side
                // (plan 0015, D-6).
                let v = moving[m] - moving[n];
                let closing = d.x * v.x + d.y * v.y < 0.0;
                if closing && d.x.hypot(d.y) < near && d.z.abs() < GREET_DEPTH {
                    met.extend([i, j]);
                }
            }
        }
        for k in met {
            self.flyers[k].greet = GREET_STEPS;
            self.flyers[k].greet_cool = GREET_COOL_STEPS;
        }
    }

    /// Whether `f`, moving at `moving`, has left the view. A mirrored flyer
    /// (plan 0015, O-28) leaves on the side it moves toward; every other
    /// flyer on the side the whole flow moves toward, as in plan 0014, so
    /// that one a loop or an orbit turns right or up flies on and comes
    /// back as it turns, rather than being put back at the edge it would
    /// leave again at once.
    fn gone(&self, f: &Flyer, moving: Vec3) -> bool {
        let toward = if f.mirror {
            moving
        } else if self.motion().0 >= 0.0 {
            DIRECTION
        } else {
            DIRECTION.scale(-1.0)
        };
        // A stack reaches out by the one on top.
        let reach = if f.stacked {
            f.size * (1.0 + STACK_GAP / BOUNDING_RADIUS)
        } else {
            f.size
        };
        self.outside_moving(f.position, reach, toward)
    }

    /// Whether a flyer of `size` centered at `p` and moving at `moving` has
    /// left the view through a side it moves toward: through the left when
    /// it moves left (or not at all), the right when it moves right, and so
    /// for the bottom and the top.
    ///
    /// While the camera is pulled back, the view is that of a flyer farther
    /// by the pull (plan 0016, D-8).
    fn outside_moving(&self, p: Vec3, size: f32, moving: Vec3) -> bool {
        let (hx, hy) = self.extents(-p.z + self.pull(), size);
        let x = if moving.x > 0.0 { p.x > hx } else { p.x < -hx };
        let y = if moving.y > 0.0 { p.y > hy } else { p.y < -hy };
        x || y
    }

    /// A new timer in steps: a whole number of seconds in [`TIMER_SECONDS`].
    fn timer_steps(rng: &mut Rng) -> u32 {
        let (low, high) = (*TIMER_SECONDS.start(), *TIMER_SECONDS.end());
        // The top bits, as in `spawn`.
        let pick = (rng.next_u64() >> 32) % u64::from(high - low + 1);
        (low + pick as u32) * STEPS_PER_SECOND
    }

    /// The LED display of a microwave that appears now (plan 0010, F-05):
    /// in the mixed mode, a timer or the clock, half and half.
    fn new_display(&mut self) -> Display {
        let timer = match self.clock {
            None => return Display::Off,
            Some(ClockMode::Clock) => false,
            Some(ClockMode::Timer) => true,
            Some(ClockMode::Mixed) => self.rng.next_f32() < 0.5,
        };
        if timer {
            Display::Timer(Self::timer_steps(&mut self.rng))
        } else {
            Display::Clock
        }
    }

    /// Half width and half height of the area where a flyer at `depth` can
    /// touch the view: its center is within `[-x, x]` and `[-y, y]`.
    fn half_extents(&self, depth: f32) -> (f32, f32) {
        self.extents(depth, 1.0)
    }

    /// [`World::half_extents`] for a flyer of `size` times the bounding
    /// sphere.
    fn extents(&self, depth: f32, size: f32) -> (f32, f32) {
        (
            depth * self.tan_x + self.margin_x * size,
            depth * self.tan_y + self.margin_y * size,
        )
    }

    /// [`World::respawn_as`] for a flyer that is not mirrored.
    #[cfg(test)]
    fn respawn(&mut self, food: bool) -> Flyer {
        self.respawn_as(food, false)
    }

    /// A new flyer that enters the view at the top or the right.
    ///
    /// Within one depth this is the respawn of the 2D simulation of v0.2.0
    /// (ADR-0023): the entry line
    /// runs along the top of the area of [`World::half_extents`] from the
    /// top-left to the top-right corner, then down its right side. The
    /// flyer crosses the top at rate 1 (down) and the right side at rate 2
    /// (left), so each part is weighted by that rate. This keeps the flyers
    /// spread evenly over the view at that depth.
    ///
    /// The depth is drawn so that the depths of the flyers whose sphere can
    /// touch the view (the view at that depth plus the margin of the sphere)
    /// stay spread evenly over [`DEPTH_RANGE`], as they start in
    /// [`World::new`]. The margin is the same at every depth, so among the
    /// flyers whose center is in the view, far ones are more common (about
    /// 1 to 1.3 to 1.4 between the nearest and the farthest quarter at
    /// `scale` 1.0, depending on the aspect ratio).
    /// A flyer at depth d stays in the view for a time proportional to
    /// area / entry line = 4 hx hy / (2 hx + 4 hy), so the depth is drawn
    /// with a weight proportional to the inverse, 1 / hy + 2 / hx (by
    /// rejection). The weight falls as the depth grows, and hx and hy grow
    /// at most in proportion to the depth, so at least DEPTH_RANGE.0 /
    /// DEPTH_RANGE.1 (about 0.38) of the draws are accepted.
    ///
    /// A flyer that flies mirrored during a mirror (plan 0015, O-28) enters
    /// at the top or the left while it is turned over, and its follower
    /// flies mirrored too.
    fn respawn_as(&mut self, food: bool, mirror: bool) -> Flyer {
        let weight = |(hx, hy): (f32, f32)| 1.0 / hy + 2.0 / hx;
        let most = weight(self.half_extents(DEPTH_RANGE.0));
        let depth = loop {
            let depth = self.rng.range_f32(DEPTH_RANGE.0, DEPTH_RANGE.1);
            if self.rng.next_f32() * most < weight(self.half_extents(depth)) {
                break depth;
            }
        };
        // The depth is drawn as before; the flyer enters from outside the
        // view seen from where the camera is pulled back to (plan 0016, D-8).
        let (hx, hy) = self.extents(depth + self.pull(), 1.0);
        let top = 2.0 * hx;
        let right = 2.0 * hy;
        let u = self.rng.range_f32(0.0, top + 2.0 * right);
        let (x, y) = if u < top {
            (u - hx, hy)
        } else {
            (hx, hy - (u - top) / 2.0)
        };
        // Flying back, flyers enter at the bottom or the left (D-4).
        let back = if self.motion().0 < 0.0 { -1.0 } else { 1.0 };
        let over = if mirror && self.ramp_of(ShowKind::Mirror, MIRROR_EDGE) > 0.5 {
            -1.0
        } else {
            1.0
        };
        let mut flyer = self.spawn(Vec3::new(over * back * x, back * y, -depth), food);
        flyer.mirror = mirror;
        if !food && self.events.next_f32() < FOLLOWER_CHANCE {
            // O-21: a small microwave behind, at the same depth and speed.
            let v = flyer.velocity.normalized();
            let ahead = Vec3::new(over * v.x, v.y, v.z);
            let behind = flyer.position + ahead.scale(-back * FOLLOWER_GAP * self.scale);
            let mut follower = self.spawn_extra(behind, false);
            follower.velocity = flyer.velocity;
            follower.size = FOLLOWER_SIZE;
            follower.mirror = mirror;
            self.flyers.push(follower);
        } else if !food && self.events.next_f32() < STACK_CHANCE {
            // O-22: a temporary twin that moves, turns and looks as this one
            // and is drawn on its top (see `instances`). It slides in from
            // behind, so that it enters from outside the view too: the
            // edges are crossed at 1 / sqrt(5) of the speed at the least.
            let mut top = self.spawn_extra(flyer.position, false);
            let temporary = top.temporary;
            top = Flyer {
                temporary,
                stacked: true,
                mirror,
                ..flyer
            };
            let v = flyer.velocity.normalized();
            let ahead = Vec3::new(over * v.x, v.y, v.z);
            top.lag = ahead.scale(-back * STACK_GAP * self.scale * 5.0_f32.sqrt());
            top.lag_steps = STACK_LAG_STEPS;
            self.flyers.push(top);
        }
        flyer
    }

    /// A new flyer at `position` with fresh random motion and looks: a
    /// microwave, or a food item of a random kind when `food` is set.
    fn spawn(&mut self, position: Vec3, food: bool) -> Flyer {
        let rng = &mut self.rng;
        let factor = rng.range_f32(SPEED_FACTOR_RANGE.0, SPEED_FACTOR_RANGE.1);
        let axis = random_unit_vector(rng);
        let spin_rate = rng.range_f32(SPIN_RANGE.0, SPIN_RANGE.1) / TAU;
        let initial = random_orientation(rng);
        let flap = rng.next_f32();
        let flap_rate = rng.range_f32(FLAP_RATE_RANGE.0, FLAP_RATE_RANGE.1);
        let turntable = rng.next_f32();
        // The top bits, as in `Rng::next_f32`; the shapes, their colors and
        // the kinds of food are far below 2^32. One draw picks them all.
        let pick = rng.next_u64() >> 32;
        let (shape, color) = shape_and_color(pick);
        let (kind, shape) = if food {
            // The same draw, mapped by the time of day (plan 0016, N-02).
            let weights = food_weights(self.time, self.date, self.seasonal);
            (Kind::Food(food_of(pick, weights)), Shape::Standard)
        } else {
            (Kind::Microwave, shape)
        };
        // E-01, from the other sequence so that the draws above stay.
        let color = if !food && self.surprises && self.events.next_f32() < GOLD_CHANCE {
            GOLD
        } else {
            color
        };
        let display = if food {
            Display::Off
        } else {
            // Drawn for every microwave so that the draws do not depend on
            // the shape. The dial shape has no LED and no hidden timer
            // either (plan 0013, E-3 and E-9).
            let display = self.new_display();
            if shape == Shape::Dial {
                Display::Off
            } else {
                display
            }
        };
        // E-08, from the other sequence as E-01.
        let hot = display != Display::Off && self.surprises && self.events.next_f32() < HOT_CHANCE;
        let align_sign = side(initial, toward(position) * level_orientation());
        Flyer {
            // The previous state equals the new one so that interpolation
            // never draws a streak across the view or a jump of a phase.
            prev_position: position,
            position,
            velocity: DIRECTION.scale(self.speed * factor),
            axis,
            spin_rate,
            prev_spin: 0.0,
            spin: 0.0,
            initial,
            prev_flap: flap,
            flap,
            flap_rate,
            prev_turntable: turntable,
            turntable,
            color,
            shape,
            kind,
            display,
            temporary: false,
            size: 1.0,
            show: false,
            mirror: false,
            greet: 0,
            greet_cool: 0,
            spin_odd: false,
            stacked: false,
            lag: Vec3::new(0.0, 0.0, 0.0),
            lag_steps: 0,
            hot,
            align_sign,
            hello: false,
        }
    }

    /// A temporary flyer at `position` drawn from the sequence of the shows,
    /// so that the flyers that keep flying are drawn as before (N-02).
    fn spawn_extra(&mut self, position: Vec3, food: bool) -> Flyer {
        let seed = self.events.next_u64();
        let kept = std::mem::replace(&mut self.rng, Rng::new(seed));
        let mut flyer = self.spawn(position, food);
        self.rng = kept;
        flyer.temporary = true;
        flyer
    }

    /// Tells the world the local date, before it is advanced: on the
    /// reversed day (E-06, [`crate::theme::reversed_day`]), everything
    /// turns around and flies to the right and up.
    pub fn set_date(&mut self, date: Option<LocalDate>) {
        let on = crate::theme::reversed_day(date, self.surprises);
        self.set_reversed(on);
        // A date given while the world knows none (at the start, or after
        // `None`) is not a change of the date: the pace of Monday is that of
        // the day at once (plan 0016, D-4).
        let first = self.date.is_none();
        self.date = date;
        if first {
            self.monday = self.monday_target();
        }
    }

    /// Tells the world the local time of day, with [`World::set_date`]
    /// before it is advanced (plan 0016, D-1): the food that appears
    /// follows the time of day and the weekday (T-03 and T-08).
    pub fn set_time(&mut self, time: Option<LocalTime>) {
        self.time = time;
    }

    /// Asks for the reversed day or not; it also needs `extras.surprises`.
    fn set_reversed(&mut self, on: bool) {
        self.reversed = on;
    }

    /// Turns the pace of Monday toward the date and keeps warm after two
    /// hours, once a step (plan 0016, D-4 and D-5), with `theme.seasonal`.
    fn run_pace(&mut self, dt: f32) {
        self.age = self.age.saturating_add(1);
        let target = self.monday_target();
        let turn = (1.0 - MONDAY_PACE) / MONDAY_EDGE * dt;
        self.monday = if self.monday < target {
            (self.monday + turn).min(target)
        } else {
            (self.monday - turn).max(target)
        };
        if self.seasonal && self.age >= WARM_AFTER_STEPS {
            self.warm = (self.warm + dt / WARM_EDGE).min(1.0);
        }
    }

    /// The pace of Monday for the date: [`MONDAY_PACE`] on a Monday with
    /// `theme.seasonal`, else 1 (plan 0016, D-4).
    fn monday_target(&self) -> f32 {
        let monday =
            self.seasonal && self.date.and_then(crate::clock::weekday) == Some(Weekday::Monday);
        if monday { MONDAY_PACE } else { 1.0 }
    }

    /// How fast everything flies against its own speed: slower on a Monday
    /// and when it keeps warm, the two multiplied (plan 0016, D-5).
    fn pace(&self) -> f32 {
        self.monday * (1.0 - (1.0 - WARM_PACE) * self.warm)
    }

    /// How much light falls on the bodies and the food, from 0 to 1: below
    /// 1 during a silhouette (O-28) and when everything keeps warm (plan
    /// 0016, T-07), the two multiplied. Callers multiply the light of the
    /// time of day by it; the light inside and the LEDs stay as they are.
    pub fn light(&self) -> f32 {
        let warm = 1.0 - (1.0 - WARM_LIGHT) * self.warm;
        warm * self.silhouette()
    }

    /// The light of a silhouette (O-28), 1 when none runs.
    fn silhouette(&self) -> f32 {
        let Some(show) = self.show.filter(|s| s.kind == ShowKind::Silhouette) else {
            return 1.0;
        };
        let t = show.seconds();
        let dark = if t < 2.0 {
            t / 2.0
        } else if t < 8.0 {
            1.0
        } else {
            (10.0 - t) / 2.0
        };
        1.0 - (1.0 - SILHOUETTE_LIGHT) * dark.clamp(0.0, 1.0)
    }

    /// How the flyers move now: a factor on their velocity (1 forward, -1
    /// back) and the angle in radians their heading is turned by, about the
    /// line of sight.
    fn motion(&self) -> (f32, f32) {
        let mut sign = self.heading;
        let mut angle = 0.0;
        if let Some(show) = self.show {
            let t = show.seconds();
            match show.kind {
                ShowKind::Reverse => {
                    // Slows to a stop in one second, flies back for two and
                    // returns in one (D-2), without a jerk at the joins.
                    sign *= if t < 1.0 {
                        (FRAC_PI_2 * t).cos()
                    } else if t < 3.0 {
                        -(FRAC_PI_2 * (t - 1.0)).sin()
                    } else {
                        (FRAC_PI_2 * (t - 3.0)).sin()
                    };
                }
                ShowKind::Loop => {
                    let x = (t / 12.0).clamp(0.0, 1.0);
                    angle = TAU * x * x * (3.0 - 2.0 * x);
                }
                _ => {}
            }
        }
        (sign, angle)
    }

    /// The velocity of `f` this step: its own, turned by the running show.
    fn moving(&self, f: &Flyer) -> Vec3 {
        let v = self.flow(f);
        self.orbit(f, v)
    }

    /// [`World::moving`] but for an orbit, which turns each flyer by where
    /// it is: two that fly side by side keep the same flow.
    fn flow(&self, f: &Flyer) -> Vec3 {
        let (sign, angle) = self.motion();
        let (cos, sin) = (angle.cos(), angle.sin());
        let mut v = f.velocity;
        if f.mirror {
            // O-28: left for right, turned over smoothly (plan 0015, D-1).
            v.x *= 1.0 - 2.0 * self.ramp_of(ShowKind::Mirror, MIRROR_EDGE);
        }
        Vec3::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos, v.z).scale(sign * self.pace())
    }

    /// `v` of `f` turned toward its circle while an orbit runs.
    fn orbit(&self, f: &Flyer, mut v: Vec3) -> Vec3 {
        if let Some(show) = self.show.filter(|s| s.kind == ShowKind::Orbit) {
            // O-18: toward the circle about the center, counterclockwise,
            // at the same speed (plan 0015, D-1).
            let w = show.ramp(ORBIT_EDGE);
            let r = Vec3::new(f.position.x, f.position.y, 0.0);
            let speed = v.length();
            if w > 0.0 && r.length() > 1e-3 && speed > 0.0 {
                let around = Vec3::new(-r.y, r.x, 0.0).normalized().scale(speed);
                let blend = v.scale(1.0 - w) + around.scale(w);
                v = if blend.length() > 1e-6 {
                    blend.normalized().scale(speed)
                } else {
                    around
                };
            }
        }
        v
    }

    /// E-09: in the preview, now and then one microwave crosses the middle
    /// of the view slowly, showing `HI` (plan 0016, D-9). Not one of the
    /// shows, so it may come during one; one at a time. A hidden surprise:
    /// only with `extras.surprises`, and with a lit display.
    fn run_hello(&mut self) {
        if !(self.preview && self.surprises && self.clock.is_some()) {
            return;
        }
        if self.next_hello > 0 {
            self.next_hello -= 1;
            return;
        }
        if self.flyers.iter().any(|f| f.hello) {
            return;
        }
        let depth = (DEPTH_RANGE.0 + DEPTH_RANGE.1) / 2.0;
        let (hx, _) = self.extents(depth + self.pull(), 1.0);
        let back = if self.motion().0 < 0.0 { -1.0 } else { 1.0 };
        let mut f = self.spawn_extra(Vec3::new(back * hx, 0.0, -depth), false);
        if f.shape == Shape::Dial {
            // The dial shape has no LED.
            f.shape = Shape::Standard;
            f.color = Shape::Standard.colors()[0];
        }
        f.velocity = Vec3::new(-self.speed * HELLO_SPEED, 0.0, 0.0);
        // The clock, so that no timer bursts food out of it.
        f.display = Display::Clock;
        f.hot = false;
        f.hello = true;
        self.flyers.push(f);
        self.next_hello = self.hello_gap();
    }

    /// Steps until the next crossing of the preview: uniform up to twice
    /// the average gap, as [`World::show_gap`].
    fn hello_gap(&mut self) -> u32 {
        let mean = 60.0 * STEPS_PER_SECOND as f32 / HELLO_RATE;
        self.events.range_f32(0.0, 2.0 * mean) as u32
    }

    /// How far the camera is pulled back now (plan 0016, D-8).
    fn pull(&self) -> f32 {
        PULL * self.ramp_of(ShowKind::PullBack, PULL_EDGE)
    }

    /// [`Show::ramp`] of the running show if it is `kind`, else 0.
    fn ramp_of(&self, kind: ShowKind, edge: f32) -> f32 {
        self.show
            .filter(|s| s.kind == kind)
            .map_or(0.0, |s| s.ramp(edge))
    }

    /// Runs the schedule of the shows and turns the heading for the
    /// reversed day, once a step.
    fn run_shows(&mut self, dt: f32) {
        let target = if self.reversed && self.surprises {
            -1.0
        } else {
            1.0
        };
        let turn = HEADING_RATE * dt;
        self.heading = if self.heading < target {
            (self.heading + turn).min(target)
        } else {
            (self.heading - turn).max(target)
        };
        match self.show {
            Some(mut show) => {
                show.step = show.step.saturating_add(1);
                let over = if show.kind.brings_flyers() {
                    !self.flyers.iter().any(|f| f.show)
                } else {
                    show.step >= show.steps
                };
                if over {
                    for f in &mut self.flyers {
                        f.mirror = false;
                    }
                    self.show = None;
                    self.next_show = self.show_gap();
                } else {
                    self.show = Some(show);
                }
            }
            None if self.next_show == 0 => {
                let kind = self.pick_show();
                self.start_show(kind);
            }
            None => self.next_show -= 1,
        }
    }

    /// The shows that may come: all of them, or only those that are not
    /// surprises when `extras.surprises` is off.
    fn shows(&self) -> impl Iterator<Item = &'static (ShowKind, f32, f32)> {
        let surprises = self.surprises;
        // The Level style already flies with the same facing (D-1).
        let level = self.style == Style::Level;
        SHOWS
            .iter()
            .filter(move |s| surprises || !s.0.is_surprise())
            .filter(move |s| !(level && s.0 == ShowKind::Align))
    }

    /// A show drawn by how often each comes.
    fn pick_show(&mut self) -> ShowKind {
        let total: f32 = self.shows().map(|s| s.1).sum();
        let mut u = self.events.next_f32() * total;
        let mut last = ShowKind::FoodLine;
        for &(kind, rate, _) in self.shows() {
            if u < rate {
                return kind;
            }
            u -= rate;
            last = kind;
        }
        last
    }

    /// Steps until the next show: uniform up to twice the average gap, so
    /// that the shows come at their rates on average.
    fn show_gap(&mut self) -> u32 {
        let total: f32 = self.shows().map(|s| s.1).sum();
        let mean = 60.0 * STEPS_PER_SECOND as f32 / total;
        self.events.range_f32(0.0, 2.0 * mean) as u32
    }

    /// Starts `kind` now.
    fn start_show(&mut self, kind: ShowKind) {
        let seconds = SHOWS.iter().find(|s| s.0 == kind).map_or(0.0, |s| s.2);
        let back = if self.motion().0 < 0.0 { -1.0 } else { 1.0 };
        match kind {
            ShowKind::FoodLine => {
                let depth = self.events.range_f32(DEPTH_RANGE.0, DEPTH_RANGE.1);
                let start = self.entry(depth, 1.0);
                let velocity = DIRECTION.scale(self.speed);
                for k in 0..FOOD_LINE {
                    let gap = DIRECTION.scale(-back * FOOD_LINE_GAP * self.scale * k as f32);
                    let mut food = self.spawn_extra(start + gap, true);
                    food.velocity = velocity;
                    food.show = true;
                    self.flyers.push(food);
                }
            }
            ShowKind::Giant => {
                // Behind every other flyer: the near side of its bounding
                // sphere beyond the far side of theirs (D-2).
                let radius = BOUNDING_RADIUS * self.scale;
                let depth = DEPTH_RANGE.1 + radius * (GIANT_SIZE + 1.0);
                let start = self.entry(depth, GIANT_SIZE);
                let mut giant = self.spawn_extra(start, false);
                giant.velocity = DIRECTION.scale(self.speed * GIANT_SPEED);
                giant.size = GIANT_SIZE;
                giant.show = true;
                self.flyers.push(giant);
            }
            ShowKind::Formation => {
                // E-04: a lead and rows of two behind it, one on each side.
                let depth = self.events.range_f32(DEPTH_RANGE.0, DEPTH_RANGE.1);
                let lead = self.entry(depth, 1.0);
                let velocity = DIRECTION.scale(self.speed);
                let side = Vec3::new(-DIRECTION.y, DIRECTION.x, 0.0);
                let gap = FORMATION_GAP * self.scale;
                for k in 0..FORMATION {
                    let row = k.div_ceil(2) as f32;
                    let sign = if k % 2 == 1 { 1.0 } else { -1.0 };
                    let at =
                        lead + DIRECTION.scale(-back * row * gap) + side.scale(sign * row * gap);
                    let mut microwave = self.spawn_extra(at, false);
                    microwave.velocity = velocity;
                    microwave.show = true;
                    self.flyers.push(microwave);
                }
            }
            ShowKind::Align => {
                let level = level_orientation();
                for f in &mut self.flyers {
                    f.align_sign = side(spun(f, 1.0), toward(f.position) * level);
                }
            }
            ShowKind::Mirror => {
                // Every other flyer that keeps flying (plan 0015, D-1).
                let mut odd = false;
                for f in self.flyers.iter_mut().filter(|f| !f.temporary) {
                    f.mirror = odd;
                    odd = !odd;
                }
                // The one on top of a stack with the one below (D-6).
                self.sync_stacks();
            }
            _ => {}
        }
        // The food line and the giant have no length: they last until
        // their flyers have passed.
        let steps = (seconds * STEPS_PER_SECOND as f32) as u32;
        self.show = Some(Show {
            kind,
            step: 0,
            steps,
        });
    }

    /// A point where a flyer of `size` at `depth` enters: on the right side
    /// of the view, from its upper part (the left side when flying back).
    fn entry(&mut self, depth: f32, size: f32) -> Vec3 {
        let (hx, hy) = self.extents(depth, size);
        let y = self.events.range_f32(-0.2 * hy, 0.8 * hy);
        let back = if self.motion().0 < 0.0 { -1.0 } else { 1.0 };
        Vec3::new(back * hx, back * y, -depth)
    }
}

/// The orientation of the spin of `f`, `alpha` of the way through the step,
/// continuous as a quaternion (see `Flyer::spin_odd`).
fn spun(f: &Flyer, alpha: f32) -> Quat {
    let spin = interpolate_phase(f.prev_spin, f.spin, alpha);
    let q = Quat::from_axis_angle(f.axis, TAU * spin) * f.initial;
    // Not wrapped yet at `alpha` although it wrapped by the end of the step.
    let before_wrap = f.spin < f.prev_spin && spin >= f.prev_spin;
    if f.spin_odd != before_wrap {
        Quat {
            w: -q.w,
            x: -q.x,
            y: -q.y,
            z: -q.z,
        }
    } else {
        q
    }
}

/// The sign that puts `b` on the side of `a`: the shorter way between them.
fn side(a: Quat, b: Quat) -> f32 {
    if a.w * b.w + a.x * b.x + a.y * b.y + a.z * b.z < 0.0 {
        -1.0
    } else {
        1.0
    }
}

/// The orientation `t` of the way from `a` to `sign` times `b` (0 is `a`,
/// 1 is `b`): normalized linear interpolation, smooth enough for the slow
/// turn of an alignment. The sign is fixed by the caller, as choosing it
/// again each step would jump where the two are a right angle apart.
fn nlerp(a: Quat, b: Quat, t: f32, sign: f32) -> Quat {
    let s = sign * t;
    let u = 1.0 - t;
    Quat {
        w: u * a.w + s * b.w,
        x: u * a.x + s * b.x,
        y: u * a.y + s * b.y,
        z: u * a.z + s * b.z,
    }
    .normalized()
}

/// The orientation of the Level style before the correction toward the
/// line of sight: yaw first, then pitch, then roll.
fn level_orientation() -> Quat {
    Quat::rotation_z(LEVEL_ROLL_DEG.to_radians())
        * Quat::rotation_x(LEVEL_PITCH_DEG.to_radians())
        * Quat::rotation_y(LEVEL_YAW_DEG.to_radians())
}

/// The rotation that takes the view direction (-z) to the direction from
/// the camera to `position`, about the axis perpendicular to both.
///
/// Applied after the Level orientation, it shows the camera the same sides
/// of a flyer wherever it is on the screen (plan 0005, D-10).
fn toward(position: Vec3) -> Quat {
    let forward = Vec3::new(0.0, 0.0, -1.0);
    let dir = position.normalized();
    let axis = forward.cross(dir);
    let sin = axis.length();
    // Why: flyers are always in front of the camera (depth 10 or more), so
    // `dir` is never opposite to `forward`; only the screen center, where
    // no rotation is needed, has no axis.
    if sin < 1e-6 {
        return Quat::IDENTITY;
    }
    let angle = sin.atan2(forward.dot(dir));
    Quat::from_axis_angle(axis.scale(1.0 / sin), angle)
}

/// A uniformly distributed unit vector.
fn random_unit_vector(rng: &mut Rng) -> Vec3 {
    let z = rng.range_f32(-1.0, 1.0);
    let a = rng.range_f32(0.0, TAU);
    let r = (1.0 - z * z).max(0.0).sqrt();
    Vec3::new(r * a.cos(), r * a.sin(), z)
}

/// A uniformly distributed orientation (K. Shoemake, "Uniform random
/// rotations", Graphics Gems III).
fn random_orientation(rng: &mut Rng) -> Quat {
    let u = rng.next_f32();
    let a = TAU * rng.next_f32();
    let b = TAU * rng.next_f32();
    let (r1, r2) = ((1.0 - u).sqrt(), u.sqrt());
    Quat {
        w: r2 * b.cos(),
        x: r1 * a.sin(),
        y: r1 * a.cos(),
        z: r2 * b.sin(),
    }
}

/// Wraps a phase into `[0, 1)`.
fn wrap_phase(phase: f32) -> f32 {
    let wrapped = phase - phase.floor();
    // Why: a tiny negative phase gives 1.0 after rounding; keep it below 1.
    if wrapped >= 1.0 { 0.0 } else { wrapped }
}

/// The phase `alpha` of the way from `from` to `to`, moving forward across
/// the wrap. Phases only move forward, by less than one turn a step.
fn interpolate_phase(from: f32, to: f32, alpha: f32) -> f32 {
    let forward = if to >= from {
        to - from
    } else {
        to + 1.0 - from
    };
    wrap_phase(from + forward * alpha)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::BODY_COLORS;

    const ASPECT: f32 = 16.0 / 9.0;
    const EPS: f32 = 1e-4;

    /// Parameters with clocks only, so that no food bursts out of a timer.
    fn with_food(count: u32, food_count: u32) -> SimParams {
        SimParams {
            count,
            food_count,
            clock_mode: ClockMode::Clock,
            ..SimParams::default()
        }
    }

    /// The microwaves and the food items that keep flying (not the
    /// temporary ones).
    fn kinds(w: &World) -> (usize, usize) {
        let kept = w.flyers.iter().filter(|f| !f.temporary);
        let food = kept
            .clone()
            .filter(|f| matches!(f.kind, Kind::Food(_)))
            .count();
        (kept.count() - food, food)
    }

    /// How many flyers keep flying (not the temporary ones).
    fn kept(w: &World) -> usize {
        w.flyers.iter().filter(|f| !f.temporary).count()
    }

    #[test]
    fn a_view_from_the_aspect_is_the_world_of_that_aspect() {
        let tan_y = (FOV_Y_DEG.to_radians() / 2.0).tan();
        let mut from_aspect = World::new(5, ASPECT, with_food(4, 2), Style::Tumbling);
        let mut from_view =
            World::with_view(5, tan_y * ASPECT, tan_y, with_food(4, 2), Style::Tumbling);
        assert_eq!(from_aspect.instances(), from_view.instances());
        from_aspect.advance(Duration::from_secs(3));
        from_view.advance(Duration::from_secs(3));
        assert_eq!(from_aspect.instances(), from_view.instances());
    }

    #[test]
    fn a_wider_view_spreads_the_flyers_wider() {
        let tan_y = (FOV_Y_DEG.to_radians() / 2.0).tan();
        let wide = World::with_view(
            9,
            4.0 * tan_y * ASPECT,
            tan_y,
            with_food(40, 0),
            Style::Level,
        );
        let max_x = wide
            .instances()
            .iter()
            .map(|i| (i.position.x / -i.position.z).abs())
            .fold(0.0_f32, f32::max);
        // Some flyer is farther out than the edge of a view of one screen.
        assert!(max_x > tan_y * ASPECT, "{max_x}");
    }

    #[test]
    fn microwaves_come_first_then_the_food() {
        let w = World::new(3, ASPECT, with_food(3, 5), Style::Tumbling);
        let order: Vec<Kind> = w.instances().iter().map(|i| i.kind).collect();
        assert_eq!(order.len(), 8);
        assert!(order[..3].iter().all(|k| *k == Kind::Microwave));
        assert!(order[3..].iter().all(|k| matches!(k, Kind::Food(_))));
        let none = World::new(3, ASPECT, with_food(3, 0), Style::Tumbling);
        assert_eq!(kinds(&none), (3, 0));
    }

    #[test]
    fn food_stays_food_when_it_enters_again() {
        let mut w = World::new(17, ASPECT, with_food(6, 9), Style::Tumbling);
        for _ in 0..3000 {
            w.advance(Duration::from_millis(100));
            assert_eq!(kinds(&w), (6, 9));
        }
    }

    #[test]
    fn every_kind_of_food_flies() {
        let w = World::new(23, ASPECT, with_food(1, 30), Style::Tumbling);
        for food in Food::ALL {
            assert!(
                w.instances().iter().any(|i| i.kind == Kind::Food(food)),
                "{food:?}"
            );
        }
    }

    #[test]
    fn level_food_faces_the_same_way_as_the_microwaves() {
        let mut w = World::new(31, ASPECT, with_food(4, 4), Style::Level);
        w.advance(Duration::from_millis(500));
        for i in w.instances() {
            let want = toward(i.position) * level_orientation();
            let d = (i.orientation.rotate(Vec3::new(1.0, 0.0, 0.0))
                - want.rotate(Vec3::new(1.0, 0.0, 0.0)))
            .length();
            assert!(d < 1e-4, "{:?}", i.kind);
        }
    }

    /// Parameters of `count` microwaves with clocks only and no food.
    fn params(count: u32) -> SimParams {
        SimParams {
            count,
            food_count: 0,
            clock_mode: ClockMode::Clock,
            ..SimParams::default()
        }
    }

    fn world(seed: u64) -> World {
        World::new(seed, ASPECT, SimParams::default(), Style::Tumbling)
    }

    fn close(a: Vec3, b: Vec3, eps: f32) -> bool {
        (a - b).length() < eps
    }

    fn conjugate(q: Quat) -> Quat {
        Quat {
            w: q.w,
            x: -q.x,
            y: -q.y,
            z: -q.z,
        }
    }

    /// The angle in radians of the rotation from `a` to `b`.
    fn angle_between(a: Quat, b: Quat) -> f32 {
        let r = b * conjugate(a);
        // Why atan2: acos loses precision near 1 in f32.
        let sin = Vec3::new(r.x, r.y, r.z).length();
        2.0 * sin.atan2(r.w.abs())
    }

    fn ndc(m: &Mat4, p: Vec3) -> Vec3 {
        let [x, y, z, w] = m.transform(p);
        Vec3::new(x / w, y / w, z / w)
    }

    fn depth_of(p: Vec3) -> f32 {
        -p.z
    }

    /// A flyer at `position` with no streak, flying at the given speed factor.
    fn flyer_at(position: Vec3, speed_factor: f32) -> Flyer {
        Flyer {
            prev_position: position,
            position,
            velocity: DIRECTION.scale(FLIGHT_SPEED * speed_factor),
            axis: Vec3::new(0.0, 1.0, 0.0),
            spin_rate: 0.5 / TAU,
            prev_spin: 0.0,
            spin: 0.0,
            initial: Quat::IDENTITY,
            prev_flap: 0.0,
            flap: 0.0,
            flap_rate: 1.5,
            prev_turntable: 0.0,
            turntable: 0.0,
            color: 0,
            shape: Shape::Standard,
            kind: Kind::Microwave,
            display: Display::Clock,
            temporary: false,
            size: 1.0,
            show: false,
            mirror: false,
            greet: 0,
            greet_cool: 0,
            spin_odd: false,
            stacked: false,
            lag: Vec3::new(0.0, 0.0, 0.0),
            lag_steps: 0,
            hot: false,
            align_sign: 1.0,
            hello: false,
        }
    }

    /// A one-flyer world whose only flyer is `flyer`.
    fn world_with(seed: u64, style: Style, flyer: Flyer) -> World {
        let mut w = World::new(seed, ASPECT, params(1), style);
        w.flyers[0] = flyer;
        w
    }

    // --- Camera -----------------------------------------------------------

    #[test]
    fn direction_is_normalized_left_two_down_one() {
        assert!((DIRECTION.length() - 1.0).abs() < 1e-6);
        assert!((DIRECTION.x / DIRECTION.y - 2.0).abs() < 1e-6);
        const { assert!(DIRECTION.x < 0.0 && DIRECTION.z == 0.0) };
    }

    #[test]
    fn projection_uses_the_field_of_view_and_the_clip_planes() {
        let p = projection(ASPECT);
        let d = 20.0;
        let half_h = d * (FOV_Y_DEG.to_radians() / 2.0).tan();
        let corner = ndc(&p, Vec3::new(half_h * ASPECT, half_h, -d));
        assert!((corner.x - 1.0).abs() < EPS, "{corner:?}");
        assert!((corner.y - 1.0).abs() < EPS, "{corner:?}");
        assert!(ndc(&p, Vec3::new(0.0, 0.0, -NEAR)).z.abs() < 1e-6);
        assert!((ndc(&p, Vec3::new(0.0, 0.0, -FAR)).z - 1.0).abs() < 1e-6);
    }

    #[test]
    fn projection_replaces_an_invalid_aspect_with_one() {
        for aspect in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(projection(aspect), projection(1.0), "aspect = {aspect}");
        }
    }

    #[test]
    fn farther_flyers_look_smaller_and_slower() {
        // F-08: the same size and speed in view space look smaller and
        // slower on the screen the farther they are.
        let p = projection(ASPECT);
        let near = DEPTH_RANGE.0;
        let far = DEPTH_RANGE.1;
        let on_screen = |d: f32, offset: Vec3| {
            let a = ndc(&p, Vec3::new(0.0, 0.0, -d));
            let b = ndc(&p, Vec3::new(0.0, 0.0, -d) + offset);
            (b - a).length()
        };
        let width = Vec3::new(BODY_SIZE.x, 0.0, 0.0);
        let one_second = DIRECTION.scale(FLIGHT_SPEED);
        assert!(on_screen(near, width) > on_screen(far, width));
        assert!(on_screen(near, one_second) > on_screen(far, one_second));
    }

    // --- Door and turntable -----------------------------------------------

    #[test]
    fn door_is_closed_at_zero_and_widest_at_half() {
        let max = MAX_DOOR_DEG.to_radians();
        assert_eq!(door_angle(0.0), 0.0);
        assert!((door_angle(0.5) - max).abs() < 1e-6);
        assert!((door_angle(0.25) - max / 2.0).abs() < 1e-6);
        assert!(door_angle(0.999).abs() < 1e-3, "continuous across the wrap");
    }

    #[test]
    fn door_angle_stays_between_zero_and_seventy_degrees() {
        for i in 0..1000 {
            let a = door_angle(i as f32 / 1000.0);
            assert!((0.0..=70.0_f32.to_radians() + 1e-6).contains(&a), "{a}");
        }
    }

    #[test]
    fn instances_have_a_door_angle_a_turntable_phase_and_a_body_color() {
        let mut w = World::new(29, ASPECT, params(200), Style::Tumbling);
        for _ in 0..50 {
            w.advance(Duration::from_millis(37));
            for i in w.instances() {
                assert!(
                    (0.0..=MAX_DOOR_DEG.to_radians() + 1e-6).contains(&i.door_angle),
                    "door = {}",
                    i.door_angle
                );
                assert!((0.0..1.0).contains(&i.turntable_phase));
                assert!(i.color < BODY_COLORS, "color = {}", i.color);
            }
        }
    }

    #[test]
    fn half_the_microwaves_are_standard_and_the_rest_share_the_new_shapes() {
        let mut count = [0u32; 4];
        for pick in 0..6000 {
            let (shape, _) = shape_and_color(pick);
            count[Shape::ALL.iter().position(|&s| s == shape).expect("listed")] += 1;
        }
        assert_eq!(count, [3000, 1000, 1000, 1000]);
    }

    #[test]
    fn each_shape_takes_every_one_of_its_colors_and_no_other() {
        for shape in Shape::ALL {
            let colors = shape.colors();
            assert!(!colors.is_empty(), "{shape:?}");
            let mut seen = vec![false; colors.len()];
            for pick in 0..6000 {
                let (s, color) = shape_and_color(pick);
                if s != shape {
                    continue;
                }
                let k = colors.iter().position(|&c| c == color);
                seen[k.unwrap_or_else(|| panic!("{shape:?} in color {color}"))] = true;
            }
            assert!(seen.iter().all(|&s| s), "{shape:?}: {seen:?}");
        }
    }

    #[test]
    fn shapes_take_the_colors_of_e6() {
        // Plan 0013, E-6: silver 0, graphite 1, white 2, mint 3, cream 4.
        assert_eq!(Shape::Standard.colors(), &[0, 1, 2, 3]);
        assert_eq!(Shape::Compact.colors(), &[0, 1, 2, 3]);
        assert_eq!(Shape::Oven.colors(), &[2, 1]);
        assert_eq!(Shape::Dial.colors(), &[4]);
        for shape in Shape::ALL {
            assert!(shape.colors().iter().all(|&c| c < BODY_COLORS));
        }
    }

    #[test]
    fn every_shape_flies() {
        let w = World::new(31, ASPECT, params(200), Style::Tumbling);
        for shape in Shape::ALL {
            let n = w
                .instances()
                .iter()
                .filter(|i| i.kind == Kind::Microwave && i.shape == shape)
                .count();
            assert!(n > 0, "{shape:?}");
        }
        for i in w.instances() {
            assert!(i.shape.colors().contains(&i.color), "{i:?}");
        }
    }

    #[test]
    fn dial_microwaves_show_nothing_and_never_burst() {
        // Plan 0013, E-3 and E-9: no LED, so no clock and no hidden timer.
        for mode in ClockMode::ALL {
            let mut w = World::new(97, ASPECT, timers(400, mode), Style::Tumbling);
            let mut dials = 0;
            for _ in 0..400 {
                let f = w.respawn(false);
                if f.shape == Shape::Dial {
                    dials += 1;
                    assert_eq!(f.display, Display::Off, "{mode:?}");
                }
            }
            for f in &w.flyers {
                if f.shape == Shape::Dial {
                    assert_eq!(f.display, Display::Off, "{mode:?}");
                } else if f.kind == Kind::Microwave {
                    assert_ne!(f.display, Display::Off, "{mode:?}");
                }
            }
            assert!(dials > 30, "{dials}");
        }
    }

    #[test]
    fn food_has_the_standard_shape() {
        let p = SimParams {
            food_count: 100,
            ..params(10)
        };
        let w = World::new(31, ASPECT, p, Style::Tumbling);
        let food: Vec<_> = w
            .instances()
            .into_iter()
            .filter(|i| matches!(i.kind, Kind::Food(_)))
            .collect();
        assert!(!food.is_empty());
        assert!(food.iter().all(|i| i.shape == Shape::Standard));
    }

    // Plan 0014: the shows, the gold microwave, the followers and the
    // reversed day.

    /// A world of the default parameters whose own shows never start.
    fn show_world(seed: u64) -> World {
        let mut w = World::new(seed, ASPECT, SimParams::default(), Style::Tumbling);
        w.next_show = u32::MAX;
        w
    }

    #[test]
    fn shows_are_picked_by_their_rates_and_surprises_only_when_on() {
        let mut w = show_world(3);
        let mut seen = [0u32; SHOWS.len()];
        for _ in 0..60_000 {
            let kind = w.pick_show();
            seen[SHOWS.iter().position(|s| s.0 == kind).unwrap()] += 1;
        }
        let total: f32 = SHOWS.iter().map(|s| s.1).sum();
        for (i, (kind, rate, _)) in SHOWS.iter().enumerate() {
            let share = seen[i] as f32 / 60_000.0;
            assert!((share - rate / total).abs() < 0.01, "{kind:?}: {share}");
        }
        let mut off = World::new(
            3,
            ASPECT,
            SimParams {
                surprises: false,
                ..SimParams::default()
            },
            Style::Tumbling,
        );
        for _ in 0..10_000 {
            let kind = off.pick_show();
            assert!(!kind.is_surprise(), "{kind:?}");
        }
    }

    #[test]
    fn the_gap_between_shows_averages_the_inverse_of_the_total_rate() {
        let mut w = show_world(5);
        let n = 20_000;
        let sum: f64 = (0..n).map(|_| f64::from(w.show_gap())).sum();
        let mean_minutes = sum / f64::from(n) / f64::from(STEPS_PER_SECOND) / 60.0;
        let total: f32 = SHOWS.iter().map(|s| s.1).sum();
        let expected = 1.0 / f64::from(total);
        assert!(
            (mean_minutes / expected - 1.0).abs() < 0.03,
            "{mean_minutes}"
        );
    }

    #[test]
    fn shows_start_one_at_a_time_and_end() {
        let mut w = World::new(7, ASPECT, SimParams::default(), Style::Tumbling);
        let mut started = 0;
        let mut last = None;
        for _ in 0..(STEPS_PER_SECOND * 60 * 120) {
            w.step();
            let now = w.show.map(|s| s.kind);
            if now.is_some() && now != last {
                started += 1;
            }
            last = now;
        }
        // About 1.1 shows a minute between the shows, which themselves
        // last some seconds (the food line and the giant until they have
        // passed): about 0.9 a minute over two hours.
        assert!((80..140).contains(&started), "{started}");
    }

    #[test]
    fn a_reversal_stops_the_flyers_turns_them_back_and_restores_them() {
        let mut w = show_world(11);
        w.start_show(ShowKind::Reverse);
        let x0: Vec<f32> = w.flyers.iter().map(|f| f.position.x).collect();
        run_steps(&mut w, STEPS_PER_SECOND * 2);
        // At the middle of the hold the flyers move right and up.
        let before: Vec<Vec3> = w.flyers.iter().map(|f| f.position).collect();
        w.step();
        for (f, b) in w.flyers.iter().zip(&before) {
            if !f.temporary && f.prev_position == *b {
                assert!(f.position.x > b.x && f.position.y > b.y, "{f:?}");
            }
        }
        run_steps(&mut w, STEPS_PER_SECOND * 3);
        assert!(w.show.is_none());
        assert!((w.motion().0 - 1.0).abs() < 1e-6);
        assert_eq!(x0.len(), 16);
        assert_eq!(w.flyers.iter().filter(|f| !f.temporary).count(), 16);
    }

    #[test]
    fn a_reversed_day_flies_right_and_up_and_enters_at_the_left_or_the_bottom() {
        let mut w = show_world(13);
        w.set_date(Some(LocalDate {
            year: 2027,
            month: 4,
            day: 1,
        }));
        run_steps(&mut w, STEPS_PER_SECOND * 2);
        assert!((w.motion().0 + 1.0).abs() < 1e-6);
        for _ in 0..200 {
            let f = w.respawn(false);
            let (hx, hy) = w.extents(-f.position.z, 1.0);
            assert!(
                (f.position.x + hx).abs() < 1e-3 || (f.position.y + hy).abs() < 1e-3,
                "{f:?}"
            );
        }
        run_steps(&mut w, STEPS_PER_SECOND * 120);
        assert_eq!(w.flyers.iter().filter(|f| !f.temporary).count(), 16);
        // A loop or an orbit lets a flyer fly on past an edge it enters
        // through; with no more shows, every flyer comes back in.
        w.next_show = u32::MAX;
        run_steps(&mut w, STEPS_PER_SECOND * 30);
        for f in &w.flyers {
            let (hx, hy) = w.extents(-f.position.z, f.size);
            assert!(f.position.x.abs() <= hx + 0.1 && f.position.y.abs() <= hy + 0.1);
        }
        w.set_reversed(false);
        run_steps(&mut w, STEPS_PER_SECOND * 2);
        assert!((w.motion().0 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_reversed_day_needs_the_surprises() {
        let mut w = World::new(
            13,
            ASPECT,
            SimParams {
                surprises: false,
                ..SimParams::default()
            },
            Style::Tumbling,
        );
        w.set_reversed(true);
        run_steps(&mut w, STEPS_PER_SECOND * 2);
        assert!((w.motion().0 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_loop_turns_the_heading_once_around_and_back() {
        let mut w = show_world(17);
        w.start_show(ShowKind::Loop);
        let mut most = 0.0f32;
        for _ in 0..(STEPS_PER_SECOND * 12) {
            w.step();
            most = most.max(w.motion().1);
        }
        assert!((most - TAU).abs() < 0.01, "{most}");
        w.step();
        assert!(w.show.is_none());
        assert_eq!(w.motion(), (1.0, 0.0));
    }

    #[test]
    fn chn_shows_on_every_lit_led_for_about_two_seconds() {
        let mut w = World::new(19, ASPECT, timers(200, ClockMode::Mixed), Style::Tumbling);
        w.next_show = u32::MAX;
        w.start_show(ShowKind::Chn);
        run_steps(&mut w, STEPS_PER_SECOND);
        for i in w.instances() {
            if i.kind == Kind::Microwave && i.shape != Shape::Dial {
                assert_eq!(i.led, Led::Chn);
            } else {
                assert_eq!(i.led, Led::Off);
            }
        }
        run_steps(&mut w, STEPS_PER_SECOND * 2);
        assert!(w.instances().iter().all(|i| i.led != Led::Chn));
        let mut dark = World::new(
            19,
            ASPECT,
            SimParams {
                clock_enabled: false,
                ..timers(50, ClockMode::Mixed)
            },
            Style::Tumbling,
        );
        dark.start_show(ShowKind::Chn);
        dark.step();
        assert!(dark.instances().iter().all(|i| i.led == Led::Off));
    }

    #[test]
    fn a_silhouette_darkens_the_bodies_and_brings_them_back() {
        let mut w = show_world(23);
        assert_eq!(w.light(), 1.0);
        w.start_show(ShowKind::Silhouette);
        run_steps(&mut w, STEPS_PER_SECOND * 5);
        assert!(w.light() < 0.06, "{}", w.light());
        run_steps(&mut w, STEPS_PER_SECOND * 6);
        assert!(w.show.is_none());
        assert_eq!(w.light(), 1.0);
    }

    #[test]
    fn a_food_line_and_a_giant_pass_as_temporary_flyers() {
        let mut w = show_world(29);
        let n = w.flyers.len();
        w.start_show(ShowKind::FoodLine);
        let line: Vec<&Flyer> = w.flyers[n..].iter().collect();
        assert_eq!(line.len(), FOOD_LINE);
        assert!(
            line.iter()
                .all(|f| f.temporary && matches!(f.kind, Kind::Food(_)))
        );
        assert!(line.windows(2).all(|p| p[0].velocity == p[1].velocity));
        let mut w = show_world(29);
        w.start_show(ShowKind::Giant);
        let giant = w.flyers.last().unwrap();
        assert!(giant.temporary && giant.kind == Kind::Microwave);
        assert_eq!(giant.size, GIANT_SIZE);
        // Behind every other flyer (D-2): its body starts beyond the
        // farthest of them, at every size of the setting, and ends before
        // the far plane.
        for scale in [0.5, 1.0, 2.0] {
            let mut w = World::new(
                29,
                ASPECT,
                SimParams {
                    scale,
                    ..SimParams::default()
                },
                Style::Tumbling,
            );
            w.next_show = u32::MAX;
            w.start_show(ShowKind::Giant);
            let depth = -w.flyers.last().unwrap().position.z;
            let radius = BOUNDING_RADIUS * w.scale;
            assert!(
                depth - radius * GIANT_SIZE >= DEPTH_RANGE.1 + radius - 1e-3,
                "{scale}: {depth}"
            );
            assert!(
                depth - radius * GIANT_SIZE < DEPTH_RANGE.1 + radius + 0.1,
                "{scale}: {depth}"
            );
            assert!(depth + radius * GIANT_SIZE < FAR, "{scale}: {depth}");
        }
        // Temporary flyers leave and are removed; then the show ends.
        let mut steps = 0;
        while w.show.is_some() {
            w.step();
            steps += 1;
            assert!(steps < STEPS_PER_SECOND * 600);
        }
        assert!(w.flyers.iter().all(|f| !f.show));
    }

    #[test]
    fn some_microwaves_bring_a_small_follower() {
        let mut w = show_world(31);
        let n = w.flyers.len();
        let mut followers = 0;
        for _ in 0..3000 {
            let len = w.flyers.len();
            let lead = w.respawn(false);
            if w.flyers.len() > len && w.flyers[len].size == FOLLOWER_SIZE {
                followers += 1;
                let f = w.flyers.last().unwrap();
                assert!(f.temporary && f.kind == Kind::Microwave);
                assert_eq!(f.size, FOLLOWER_SIZE);
                assert_eq!(f.velocity, lead.velocity);
                assert_eq!(f.position.z, lead.position.z);
            }
            w.flyers.truncate(n);
        }
        assert!((140..270).contains(&followers), "{followers}");
        // Food never brings one.
        for _ in 0..500 {
            w.respawn(true);
        }
        assert_eq!(w.flyers.len(), n);
    }

    #[test]
    fn a_follower_flies_behind_its_lead_both_ways() {
        for heading in [1.0, -1.0] {
            let mut w = show_world(43);
            w.heading = heading;
            let n = w.flyers.len();
            let mut seen = 0;
            for _ in 0..1000 {
                let lead = w.respawn(false);
                if w.flyers.len() > n && w.flyers[n].size == FOLLOWER_SIZE {
                    let f = w.flyers.last().unwrap();
                    let d = f.position - lead.position;
                    // Behind: against the way the lead moves now.
                    let moving = lead.velocity.scale(heading);
                    let along = d.x * moving.x + d.y * moving.y + d.z * moving.z;
                    assert!(along < 0.0, "{heading}: {d:?}");
                    seen += 1;
                }
                w.flyers.truncate(n);
            }
            assert!(seen > 20, "{seen}");
        }
    }

    #[test]
    fn a_food_line_and_a_giant_enter_at_the_right_from_its_upper_part_or_at_the_left() {
        let mut w = show_world(47);
        for (depth, size) in [(DEPTH_RANGE.0, 1.0), (DEPTH_RANGE.1, GIANT_SIZE)] {
            let (hx, hy) = w.extents(depth, size);
            for _ in 0..500 {
                let p = w.entry(depth, size);
                assert!((p.x - hx).abs() < 1e-4, "{p:?}");
                // From 40% to 90% of the height, from the bottom (D-2-2).
                let up = (p.y + hy) / (2.0 * hy);
                assert!((0.4..=0.9).contains(&up), "{up}");
            }
        }
        // Flying back, at the left, from 10% to 60% of the height: the
        // point reflection of the above (D-2-2).
        w.heading = -1.0;
        let (hx, hy) = w.extents(DEPTH_RANGE.0, 1.0);
        for _ in 0..500 {
            let p = w.entry(DEPTH_RANGE.0, 1.0);
            assert!((p.x + hx).abs() < 1e-4, "{p:?}");
            let up = (p.y + hy) / (2.0 * hy);
            assert!((0.1..=0.6).contains(&up), "{up}");
        }
    }

    #[test]
    fn a_food_line_or_a_giant_lasts_until_it_has_passed() {
        for kind in [ShowKind::FoodLine, ShowKind::Giant, ShowKind::Formation] {
            let mut w = show_world(53);
            w.start_show(kind);
            w.next_show = 0;
            assert_eq!(w.show.map(|s| s.kind), Some(kind));
            let mut steps = 0;
            while w.flyers.iter().any(|f| f.show) {
                w.step();
                assert_eq!(w.show.map(|s| s.kind), Some(kind), "{kind:?}");
                steps += 1;
                assert!(steps < STEPS_PER_SECOND * 600, "{kind:?}");
            }
            w.step();
            assert!(w.show.is_none(), "{kind:?}");
        }
    }

    #[test]
    fn no_show_starts_while_another_is_on_screen() {
        let mut w = World::new(59, ASPECT, SimParams::default(), Style::Tumbling);
        let mut starts = 0;
        for _ in 0..(STEPS_PER_SECOND * 60 * 240) {
            let before = w.show;
            let passing = w.flyers.iter().any(|f| f.show);
            w.step();
            if w.show.is_some() && w.show.map(|s| s.step) == Some(0) {
                starts += 1;
                assert!(before.is_none() && !passing, "{before:?}");
            }
        }
        assert!(starts > 100, "{starts}");
    }

    #[test]
    fn temporary_microwaves_do_not_change_the_draws_of_the_flyers() {
        let kept = |extra: bool| {
            let mut w = World::new(61, ASPECT, timers(8, ClockMode::Timer), Style::Tumbling);
            w.next_show = u32::MAX;
            if extra {
                let p = w.entry(DEPTH_RANGE.0, FOLLOWER_SIZE);
                let mut f = w.spawn_extra(p, false);
                f.display = Display::Timer(STEPS_PER_SECOND);
                f.size = FOLLOWER_SIZE;
                w.flyers.push(f);
            } else {
                // The same draw from the sequence of the shows.
                w.events.next_u64();
                w.events.range_f32(0.0, 1.0);
            }
            run_steps(&mut w, STEPS_PER_SECOND * 600);
            w.flyers
                .iter()
                .filter(|f| !f.temporary)
                .map(|f| (f.position, f.axis, f.display))
                .collect::<Vec<_>>()
        };
        assert_eq!(kept(true), kept(false));
    }

    #[test]
    fn food_bursts_out_of_a_temporary_microwave_at_its_size() {
        let mut w = World::new(67, ASPECT, timers(1, ClockMode::Clock), Style::Tumbling);
        w.next_show = u32::MAX;
        let p = w.entry(DEPTH_RANGE.0, FOLLOWER_SIZE);
        let mut f = w.spawn_extra(p, false);
        f.display = Display::Timer(1);
        f.size = FOLLOWER_SIZE;
        w.flyers.push(f);
        w.step();
        let food = w.flyers.last().unwrap();
        assert!(matches!(food.kind, Kind::Food(_)) && food.temporary);
        assert_eq!(food.size, FOLLOWER_SIZE);
    }

    #[test]
    fn a_reversal_takes_one_second_to_stop_two_back_and_one_to_return() {
        let mut w = show_world(71);
        w.start_show(ShowKind::Reverse);
        let at = |w: &mut World, seconds: f32| {
            w.show.as_mut().unwrap().step = (seconds * STEPS_PER_SECOND as f32) as u32;
            w.motion().0
        };
        assert!((at(&mut w, 0.0) - 1.0).abs() < 1e-3);
        assert!(at(&mut w, 0.5) > 0.5);
        assert!(at(&mut w, 1.0).abs() < 1e-3);
        assert!((at(&mut w, 2.0) + 1.0).abs() < 1e-3);
        for t in [1.25, 1.5, 2.5, 2.75] {
            assert!(at(&mut w, t) < 0.0, "{t}");
        }
        assert!(at(&mut w, 3.0).abs() < 1e-3);
        assert!(at(&mut w, 3.5) > 0.5);
        assert!((at(&mut w, 3.999) - 1.0).abs() < 1e-3);
    }

    // Plan 0015.

    /// Sets the running show to `kind`, `seconds` into it.
    fn at_show(w: &mut World, kind: ShowKind, seconds: f32) {
        w.start_show(kind);
        w.show.as_mut().unwrap().step = (seconds * STEPS_PER_SECOND as f32) as u32;
    }

    #[test]
    fn an_orbit_turns_everything_around_the_center_and_back() {
        let mut w = show_world(73);
        for f in &mut w.flyers {
            assert_eq!(w_moving_free(f), f.velocity);
        }
        at_show(&mut w, ShowKind::Orbit, 6.0);
        for f in w.flyers.clone() {
            let v = w.moving(&f);
            let r = Vec3::new(f.position.x, f.position.y, 0.0);
            // Along the circle about the center, counterclockwise, at the
            // same speed (D-1).
            assert!(
                v.dot(r).abs() < 1e-3 * r.length() * v.length(),
                "{v:?} {r:?}"
            );
            assert!(r.cross(v).z > 0.0, "{v:?} {r:?}");
            assert!((v.length() - f.velocity.length()).abs() < 1e-4);
        }
        at_show(&mut w, ShowKind::Orbit, 1.0);
        let f = w.flyers[0];
        let half = w.moving(&f);
        assert!(half != f.velocity && (half.length() - f.velocity.length()).abs() < 1e-4);
        let mut w = show_world(73);
        w.start_show(ShowKind::Orbit);
        run_steps(&mut w, STEPS_PER_SECOND * 13);
        assert!(w.show.is_none());
        let f = w.flyers[0];
        assert_eq!(w.moving(&f), f.velocity);
    }

    /// The velocity of a flyer when no show runs.
    fn w_moving_free(f: &Flyer) -> Vec3 {
        show_world(73).moving(f)
    }

    #[test]
    fn a_mirror_turns_every_other_flyer_left_for_right_and_back() {
        let mut w = show_world(83);
        at_show(&mut w, ShowKind::Mirror, 6.0);
        let kept: Vec<Flyer> = w.flyers.iter().filter(|f| !f.temporary).copied().collect();
        let mirrored = kept.iter().filter(|f| f.mirror).count();
        assert_eq!(mirrored, kept.len() / 2);
        for (i, f) in kept.iter().enumerate() {
            assert_eq!(f.mirror, i % 2 == 1);
            let v = w.moving(f);
            let x = if f.mirror {
                -f.velocity.x
            } else {
                f.velocity.x
            };
            assert!(
                (v.x - x).abs() < 1e-5 && (v.y - f.velocity.y).abs() < 1e-5,
                "{v:?}"
            );
        }
        // A mirrored flyer that comes back enters at the top or the left.
        for _ in 0..200 {
            let f = w.respawn_as(false, true);
            let (hx, hy) = w.half_extents(-f.position.z);
            assert!(f.mirror);
            let top = (f.position.y - hy).abs() < 1e-4;
            let left = (f.position.x + hx).abs() < 1e-4;
            assert!(top || left, "{:?}", f.position);
            w.flyers.truncate(kept.len());
        }
        // Then everything turns back and the marks are gone.
        let mut w = show_world(83);
        w.start_show(ShowKind::Mirror);
        run_steps(&mut w, STEPS_PER_SECOND * 13);
        assert!(w.show.is_none());
        assert!(w.flyers.iter().all(|f| !f.mirror));
    }

    #[test]
    fn a_mirrored_flyer_that_leaves_comes_back_mirrored() {
        let mut w = show_world(89);
        at_show(&mut w, ShowKind::Mirror, 3.0);
        let i = w.flyers.iter().position(|f| f.mirror).unwrap();
        let (hx, _) = w.half_extents(-w.flyers[i].position.z);
        w.flyers[i].position.x = hx + 0.01;
        w.flyers[i].position.y = 0.0;
        w.step();
        let f = w.flyers[i];
        assert!(f.mirror);
        assert!(f.position.x < hx, "{:?}", f.position);
    }

    #[test]
    fn a_dolly_brings_the_camera_closer_and_back_without_moving_the_flyers() {
        let mut w = show_world(97);
        let z = |w: &World| {
            w.instances()
                .iter()
                .map(|i| i.position.z)
                .collect::<Vec<_>>()
        };
        let before = z(&w);
        let at = |w: &mut World, t: f32| {
            at_show(w, ShowKind::Dolly, t);
            z(w)
        };
        for (a, b) in at(&mut w, 6.0).iter().zip(&before) {
            assert!((a - b - DOLLY).abs() < 1e-4, "{a} {b}");
        }
        for (a, b) in at(&mut w, 2.0).iter().zip(&before) {
            assert!(a - b > 0.0 && a - b < DOLLY, "{a} {b}");
        }
        for (a, b) in at(&mut w, 0.0).iter().zip(&before) {
            assert!((a - b).abs() < 1e-6);
        }
        assert_eq!(DOLLY, 3.0);
        const { assert!(DEPTH_RANGE.0 - DOLLY > NEAR + BOUNDING_RADIUS * 2.0) };
    }

    #[test]
    fn an_alignment_turns_every_tumbling_flyer_to_the_same_facing_and_back() {
        let mut w = show_world(101);
        let facing = |i: &FlyerInstance| toward(i.position) * level_orientation();
        at_show(&mut w, ShowKind::Align, 5.0);
        for i in w.instances() {
            assert!(angle_between(i.orientation, facing(&i)) < 1e-3, "{i:?}");
        }
        at_show(&mut w, ShowKind::Align, 0.0);
        assert!(
            w.instances()
                .iter()
                .any(|i| angle_between(i.orientation, facing(i)) > 0.1)
        );
        // The Level style already flies with the same facing: no alignment.
        let mut level = World::new(101, ASPECT, SimParams::default(), Style::Level);
        for _ in 0..5000 {
            assert_ne!(level.pick_show(), ShowKind::Align);
        }
    }

    #[test]
    fn a_formation_flies_five_microwaves_in_a_v() {
        let mut w = show_world(103);
        let n = w.flyers.len();
        w.start_show(ShowKind::Formation);
        let v: Vec<Flyer> = w.flyers[n..].to_vec();
        assert_eq!(v.len(), FORMATION);
        assert!(ShowKind::Formation.is_surprise());
        let lead = v[0];
        let ahead = lead.velocity.normalized();
        let side = Vec3::new(-ahead.y, ahead.x, 0.0);
        for (k, f) in v.iter().enumerate() {
            assert!(f.temporary && f.show && f.kind == Kind::Microwave);
            assert_eq!(f.velocity, lead.velocity);
            assert_eq!(f.position.z, lead.position.z);
            let d = f.position - lead.position;
            // Rows of two behind the lead, one on each side (D-1).
            let row = k.div_ceil(2) as f32;
            let gap = FORMATION_GAP * w.scale;
            assert!((d.dot(ahead) + row * gap).abs() < 1e-3, "{k}: {d:?}");
            assert!((d.dot(side).abs() - row * gap).abs() < 1e-3, "{k}: {d:?}");
        }
        assert!(v[1].position.dot(side) != v[2].position.dot(side));
    }

    #[test]
    fn some_microwaves_come_with_another_on_top() {
        let mut w = show_world(107);
        let n = w.flyers.len();
        let mut stacks = 0;
        for _ in 0..4000 {
            let lead = w.respawn(false);
            assert!(w.flyers.len() <= n + 1, "a follower or a stack, not both");
            if w.flyers.len() > n && w.flyers[n].stacked {
                stacks += 1;
                let f = w.flyers[n];
                assert!(f.temporary && !lead.stacked && !f.show);
                // A twin of the one below (D-6).
                assert_eq!((f.position, f.velocity), (lead.position, lead.velocity));
                assert_eq!(
                    (f.axis, f.spin_rate, f.spin),
                    (lead.axis, lead.spin_rate, lead.spin)
                );
                assert_eq!(
                    (f.initial, f.spin_odd, f.align_sign),
                    (lead.initial, lead.spin_odd, lead.align_sign)
                );
                assert_eq!(
                    (f.color, f.shape, f.kind),
                    (lead.color, lead.shape, lead.kind)
                );
                assert_eq!((f.display, f.hot), (lead.display, lead.hot));
                // It slides in from behind, from outside the view.
                assert!(f.lag.dot(lead.velocity) < 0.0);
                assert_eq!(f.lag_steps, STACK_LAG_STEPS);
            }
            w.flyers.truncate(n);
        }
        // 1/20 of the microwaves that bring no follower (D-2).
        assert!((130..250).contains(&stacks), "{stacks}");
        for _ in 0..500 {
            w.respawn(true);
        }
        assert_eq!(w.flyers.len(), n);
    }

    #[test]
    fn a_stack_is_drawn_as_one_body_on_top_of_the_other() {
        for style in [Style::Tumbling, Style::Level] {
            let low = flyer_at(Vec3::new(0.0, 0.0, -15.0), 1.0);
            let mut w = world_with(137, style, low);
            w.next_show = u32::MAX;
            let mut top = low;
            top.temporary = true;
            top.stacked = true;
            top.lag = Vec3::new(2.0, 1.0, 0.0);
            top.lag_steps = STACK_LAG_STEPS;
            w.flyers.push(top);
            let offset = |w: &World| {
                let i = w.instances();
                assert_eq!(i.len(), 2);
                assert_eq!(i[1].orientation, i[0].orientation);
                let up = i[0]
                    .orientation
                    .rotate(Vec3::new(0.0, STACK_GAP * i[0].scale, 0.0));
                i[1].position - i[0].position - up
            };
            // Behind at first, then in place on the up of the body below,
            // turning with it (D-6).
            assert!(close(offset(&w), top.lag, 1e-4), "{style:?}");
            run_steps(&mut w, STACK_LAG_STEPS / 2);
            let half = offset(&w);
            assert!(half.length() > 0.1 && half.length() < top.lag.length() - 0.1);
            run_steps(&mut w, STACK_LAG_STEPS / 2);
            for _ in 0..30 {
                assert!(
                    close(offset(&w), Vec3::new(0.0, 0.0, 0.0), 1e-4),
                    "{style:?}"
                );
                run_steps(&mut w, 7);
            }
        }
    }

    #[test]
    fn a_rare_microwave_stays_hot_and_needs_the_surprises() {
        let count = |surprises: bool, clock_enabled: bool| {
            let mut w = World::new(
                109,
                ASPECT,
                SimParams {
                    surprises,
                    clock_enabled,
                    ..SimParams::default()
                },
                Style::Tumbling,
            );
            let n = w.flyers.len();
            let (mut hot, mut lit) = (0, 0);
            for _ in 0..30_000 {
                let f = w.respawn(false);
                if f.display != Display::Off {
                    lit += 1;
                }
                if f.hot {
                    hot += 1;
                }
                w.flyers.truncate(n);
            }
            (hot, lit)
        };
        let (hot, lit) = count(true, true);
        // 1/150 of the lit microwaves (D-2).
        let share = hot as f32 / lit as f32;
        assert!((0.004..0.010).contains(&share), "{hot} / {lit}");
        assert_eq!(count(false, true).0, 0);
        assert_eq!(count(true, false).0, 0);
        // It shows HOT until it leaves; the timer runs on beneath, but no
        // food bursts out (D-6).
        let mut f = flyer_at(Vec3::new(0.0, 0.0, -15.0), 0.01);
        f.display = Display::Timer(STEPS_PER_SECOND);
        f.hot = true;
        let mut w = world_with(113, Style::Tumbling, f);
        w.next_show = u32::MAX;
        run_steps(&mut w, STEPS_PER_SECOND * 20);
        assert_eq!(w.flyers.len(), 1);
        assert_eq!(w.instances()[0].led, Led::Hot);
    }

    #[test]
    fn two_microwaves_that_pass_close_say_hi() {
        // The second one comes slowly closer from the right (D-6).
        let pair = |a: Vec3, b: Vec3, second: Display| {
            let mut w = world_with(127, Style::Tumbling, flyer_at(a, 0.0));
            w.next_show = u32::MAX;
            let mut f = flyer_at(b, 0.0);
            f.display = second;
            f.velocity = Vec3::new(-0.01, 0.0, 0.0);
            w.flyers.push(f);
            w
        };
        let leds = |w: &World| w.instances().iter().map(|i| i.led).collect::<Vec<_>>();
        let z = -15.0;
        let near = 2.9 * show_world(1).scale;
        let mut w = pair(
            Vec3::new(0.0, 0.0, z),
            Vec3::new(near, 0.0, z - 2.9),
            Display::Clock,
        );
        w.step();
        assert_eq!(leds(&w), [Led::Hi, Led::Hi]);
        run_steps(&mut w, STEPS_PER_SECOND * 2);
        assert_eq!(leds(&w), [Led::Clock, Led::Clock]);
        // Not again for 20 seconds, still close.
        run_steps(&mut w, STEPS_PER_SECOND * 17);
        assert_eq!(leds(&w), [Led::Clock, Led::Clock]);
        run_steps(&mut w, STEPS_PER_SECOND * 2);
        assert_eq!(leds(&w), [Led::Hi, Led::Hi]);
        // Too far apart, on the view or in depth.
        let far = 3.1 * show_world(1).scale;
        for b in [Vec3::new(far, 0.0, z), Vec3::new(1.0, 0.0, z - 3.1)] {
            let mut w = pair(Vec3::new(0.0, 0.0, z), b, Display::Clock);
            w.step();
            assert_eq!(leds(&w), [Led::Clock, Led::Clock], "{b:?}");
        }
        // Only lit displays, and `HOT` stays until it leaves (E-08).
        for (other, hot) in [(Display::Off, false), (Display::Clock, true)] {
            let mut w = pair(Vec3::new(0.0, 0.0, z), Vec3::new(1.0, 0.0, z), other);
            w.flyers[1].hot = hot;
            w.step();
            assert_eq!(leds(&w)[0], Led::Clock, "{other:?} {hot}");
        }
        // Not two that fly side by side, as a follower, a stack or a
        // formation, nor two that move apart (D-6).
        for v in [Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.01, 0.0, 0.0)] {
            let mut w = pair(
                Vec3::new(0.0, 0.0, z),
                Vec3::new(1.0, 0.0, z),
                Display::Clock,
            );
            w.flyers[1].velocity = v;
            w.step();
            assert_eq!(leds(&w), [Led::Clock, Led::Clock], "{v:?}");
        }
    }

    #[test]
    fn an_alignment_turns_every_flyer_smoothly() {
        // A flyer turns by at most 0.9 / 120 radians a step on its own. The
        // turn toward the shared facing, up to half a turn in two seconds,
        // adds some more, but never a jump (it was up to pi before).
        let mut most: f32 = 0.0;
        for seed in 0..20 {
            let mut w = World::new(seed, ASPECT, SimParams::default(), Style::Tumbling);
            w.next_show = u32::MAX;
            w.start_show(ShowKind::Align);
            let mut before = w.instances();
            for _ in 0..STEPS_PER_SECOND * 11 {
                w.step();
                let now = w.instances();
                for (a, b) in before.iter().zip(&now) {
                    // Skip the flyers that were just put back at an edge.
                    if close(a.position, b.position, 0.5) {
                        most = most.max(angle_between(a.orientation, b.orientation));
                    }
                }
                before = now;
            }
        }
        assert!(most < 0.1, "{most}");
    }

    #[test]
    fn a_loop_or_an_orbit_does_not_put_back_a_flyer_past_the_right() {
        // As in plan 0014: a flyer that a loop or an orbit turns right or up
        // flies on past the edge and comes back as it turns, rather than
        // being put back at the edge it would leave again.
        for kind in [ShowKind::Loop, ShowKind::Orbit] {
            let z = -15.0;
            let mut w = world_with(131, Style::Tumbling, flyer_at(Vec3::new(0.0, 0.0, z), 1.0));
            at_show(&mut w, kind, 5.0);
            let (hx, _) = w.half_extents(-z);
            // Below the center, where an orbit moves it right too.
            w.flyers[0].position = Vec3::new(hx + 0.5, -2.0, z);
            // Turned so that it moves right now.
            if w.moving(&w.flyers[0]).x <= 0.0 {
                w.flyers[0].velocity = w.flyers[0].velocity.scale(-1.0);
            }
            assert!(w.moving(&w.flyers[0]).x > 0.0);
            let before = w.flyers[0];
            w.step();
            let f = w.flyers[0];
            assert_eq!(f.axis, before.axis, "{kind:?}: put back");
        }
    }

    /// A world with `low` and the one on top of it as a stack.
    fn stack_world(seed: u64, low: Flyer) -> World {
        let mut w = world_with(seed, Style::Tumbling, low);
        w.next_show = u32::MAX;
        let mut top = low;
        top.temporary = true;
        top.stacked = true;
        w.flyers.push(top);
        w
    }

    #[test]
    fn a_stack_stays_one_through_a_mirror_and_its_timers() {
        // The one below is mirrored as the first kept flyer is not; put a
        // kept flyer before it.
        let mut low = flyer_at(Vec3::new(0.0, 0.0, -15.0), 0.01);
        low.display = Display::Timer(STEPS_PER_SECOND);
        let mut w = stack_world(139, low);
        let first = flyer_at(Vec3::new(5.0, 3.0, -20.0), 1.0);
        w.flyers.insert(0, first);
        w.start_show(ShowKind::Mirror);
        assert!(w.flyers[1].mirror);
        for _ in 0..12 * 4 {
            run_steps(&mut w, STEPS_PER_SECOND / 4);
            let (low, top) = (w.flyers[1], w.flyers[2]);
            assert_eq!(top.position, low.position);
            assert_eq!((top.mirror, top.display), (low.mirror, low.display));
        }
    }

    #[test]
    fn two_that_fly_side_by_side_say_no_hi_in_an_orbit() {
        let mut said = 0;
        for k in 0..200 {
            let angle = k as f32 * 0.31;
            let r = 2.0 + (k % 7) as f32;
            let at = Vec3::new(r * angle.cos(), r * angle.sin(), -15.0);
            let mut w = world_with(149, Style::Tumbling, flyer_at(at, 1.0));
            w.next_show = u32::MAX;
            let mut follower = w.flyers[0];
            follower.temporary = true;
            follower.position = at + DIRECTION.scale(FOLLOWER_GAP * w.scale);
            w.flyers.push(follower);
            at_show(&mut w, ShowKind::Orbit, 6.0);
            w.step();
            said += usize::from(w.flyers[0].greet > 0);
        }
        assert_eq!(said, 0);
    }

    #[test]
    fn hot_draws_as_much_as_a_timer() {
        let run = |hot: bool| {
            let mut f = flyer_at(Vec3::new(0.0, 0.0, -15.0), 0.01);
            f.display = Display::Timer(STEPS_PER_SECOND);
            f.hot = hot;
            let mut w = world_with(151, Style::Tumbling, f);
            w.next_show = u32::MAX;
            run_steps(&mut w, STEPS_PER_SECOND * 3);
            (w.rng.next_u64(), w.events.next_u64(), w.flyers[0].display)
        };
        assert_eq!(run(true), run(false));
    }

    #[test]
    fn a_flyer_leaves_the_view_on_the_side_it_moves_toward() {
        let w = show_world(79);
        let (hx, hy) = w.extents(DEPTH_RANGE.0, 1.0);
        let z = -DEPTH_RANGE.0;
        let right = Vec3::new(1.0, 0.0, 0.0);
        let up = Vec3::new(0.0, 1.0, 0.0);
        assert!(w.outside_moving(Vec3::new(hx + 0.1, 0.0, z), 1.0, right));
        assert!(!w.outside_moving(Vec3::new(-hx - 0.1, 0.0, z), 1.0, right));
        assert!(w.outside_moving(Vec3::new(0.0, hy + 0.1, z), 1.0, up));
        assert!(w.outside_moving(Vec3::new(-hx - 0.1, 0.0, z), 1.0, DIRECTION));
        assert!(!w.outside_moving(Vec3::new(hx + 0.1, 0.0, z), 1.0, DIRECTION));
    }

    #[test]
    fn gold_microwaves_are_rare_and_need_the_surprises() {
        let count = |surprises: bool| {
            let mut w = World::new(
                37,
                ASPECT,
                SimParams {
                    surprises,
                    ..SimParams::default()
                },
                Style::Tumbling,
            );
            let n = w.flyers.len();
            let mut gold = 0;
            for _ in 0..40_000 {
                if w.respawn(false).color == GOLD {
                    gold += 1;
                }
                w.flyers.truncate(n);
            }
            gold
        };
        let on = count(true);
        assert!((70..135).contains(&on), "{on}");
        assert_eq!(count(false), 0);
        const { assert!(GOLD < BODY_COLORS) };
    }

    #[test]
    fn the_shows_do_not_change_the_draws_of_the_flyers() {
        let looks = |surprises: bool| {
            let mut w = World::new(
                41,
                ASPECT,
                SimParams {
                    surprises,
                    ..SimParams::default()
                },
                Style::Tumbling,
            );
            let n = w.flyers.len();
            (0..300)
                .map(|_| {
                    let f = w.respawn(false);
                    w.flyers.truncate(n);
                    (f.position, f.axis, f.shape, f.velocity)
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(looks(true), looks(false));
    }

    // Plan 0016.

    fn date(year: u16, month: u8, day: u8) -> Option<LocalDate> {
        Some(LocalDate { year, month, day })
    }

    fn time(hour: u8, minute: u8, second: u8) -> Option<LocalTime> {
        Some(LocalTime {
            hour,
            minute,
            second,
        })
    }

    /// A Wednesday and a Friday (plan 0016, D-3).
    const WEDNESDAY: (u16, u8, u8) = (2027, 1, 6);
    const FRIDAY: (u16, u8, u8) = (2027, 1, 8);

    /// The share of each food in `Food::ALL` among `n` food items drawn by
    /// `w`, and the next draw of `w.rng` after them.
    fn food_shares(w: &mut World, n: u32) -> ([f32; 4], u64) {
        let mut seen = [0u32; 4];
        for _ in 0..n {
            let f = w.spawn(Vec3::new(0.0, 0.0, -15.0), true);
            let Kind::Food(food) = f.kind else {
                panic!("{f:?}")
            };
            seen[Food::ALL.iter().position(|&k| k == food).unwrap()] += 1;
        }
        (seen.map(|c| c as f32 / n as f32), w.rng.next_u64())
    }

    fn timed_world(seasonal: bool, day: (u16, u8, u8), at: Option<LocalTime>) -> World {
        let mut w = World::new(
            211,
            ASPECT,
            SimParams {
                seasonal,
                ..SimParams::default()
            },
            Style::Tumbling,
        );
        w.next_show = u32::MAX;
        w.set_date(date(day.0, day.1, day.2));
        w.set_time(at);
        w
    }

    #[test]
    fn the_food_weights_follow_the_time_of_day_and_friday_night() {
        // Bento, popcorn, mug and bun (plan 0016, D-3).
        let weights = |day: (u16, u8, u8), hour, minute| {
            food_weights(time(hour, minute, 0), date(day.0, day.1, day.2), true)
        };
        let plain = [1, 1, 1, 1];
        let morning = [1, 1, 3, 1];
        let noon = [3, 1, 1, 1];
        let night = [1, 1, 1, 3];
        let friday_night = [1, 4, 1, 1];
        for (hour, minute, want) in [
            (0, 0, plain),
            (4, 59, plain),
            (5, 0, morning),
            (9, 59, morning),
            (10, 0, plain),
            (10, 59, plain),
            (11, 0, noon),
            (13, 59, noon),
            (14, 0, plain),
            (17, 59, plain),
            (18, 0, night),
            (23, 59, night),
        ] {
            assert_eq!(weights(WEDNESDAY, hour, minute), want, "{hour}:{minute}");
        }
        assert_eq!(weights(FRIDAY, 18, 0), friday_night);
        assert_eq!(weights(FRIDAY, 23, 59), friday_night);
        // Friday morning and noon are as on other days.
        assert_eq!(weights(FRIDAY, 7, 0), morning);
        assert_eq!(weights(FRIDAY, 12, 0), noon);
        // Saturday night is a night as on other days.
        assert_eq!(weights((2027, 1, 9), 20, 0), night);
        // No theme without `theme.seasonal`, the time or, for Friday, the
        // date.
        let (y, m, d) = WEDNESDAY;
        assert_eq!(food_weights(time(7, 0, 0), date(y, m, d), false), plain);
        assert_eq!(food_weights(None, date(y, m, d), true), plain);
        assert_eq!(food_weights(time(20, 0, 0), None, true), night);
        assert_eq!(food_weights(time(24, 0, 0), date(y, m, d), true), plain);
    }

    #[test]
    fn more_mugs_in_the_morning_bentos_at_noon_and_buns_at_night() {
        let n = 20_000;
        for (hour, most) in [(7, Food::Mug), (12, Food::Bento), (20, Food::Bun)] {
            let mut w = timed_world(true, WEDNESDAY, time(hour, 0, 0));
            let (shares, _) = food_shares(&mut w, n);
            for (food, share) in Food::ALL.iter().zip(shares) {
                let want = if *food == most { 0.5 } else { 1.0 / 6.0 };
                assert!((share - want).abs() < 0.02, "{hour}: {food:?} {share}");
            }
        }
        // Friday night: popcorn, 4 of 7.
        let mut w = timed_world(true, FRIDAY, time(21, 0, 0));
        let (shares, _) = food_shares(&mut w, n);
        assert!((shares[1] - 4.0 / 7.0).abs() < 0.02, "{shares:?}");
    }

    #[test]
    fn the_time_of_day_does_not_change_the_draws_of_the_flyers() {
        // N-02: the same draws, only the table that maps them changes.
        let (plain, after) = food_shares(&mut timed_world(true, WEDNESDAY, None), 2000);
        for at in [time(7, 0, 0), time(12, 0, 0), time(20, 0, 0)] {
            let mut w = timed_world(true, FRIDAY, at);
            let (_, next) = food_shares(&mut w, 2000);
            assert_eq!(next, after, "{at:?}");
        }
        // Outside the times, and with `theme.seasonal` off, the food is the
        // same as before.
        let foods = |mut w: World| {
            (0..500)
                .map(|_| w.spawn(Vec3::new(0.0, 0.0, -15.0), true).kind)
                .collect::<Vec<_>>()
        };
        let before = foods(timed_world(true, WEDNESDAY, None));
        assert_eq!(foods(timed_world(true, WEDNESDAY, time(15, 0, 0))), before);
        assert_eq!(foods(timed_world(false, WEDNESDAY, time(7, 0, 0))), before);
        assert_eq!(foods(timed_world(false, FRIDAY, time(20, 0, 0))), before);
        assert!((plain.iter().sum::<f32>() - 1.0).abs() < 1e-4);
    }

    /// How fast the first flyer of `w` moves now against its own speed.
    fn pace_of(w: &World) -> f32 {
        let f = w.flyers[0];
        w.moving(&f).length() / f.velocity.length()
    }

    const MONDAY: (u16, u8, u8) = (2026, 12, 28);

    #[test]
    fn on_monday_everything_flies_a_little_slower_all_day() {
        // Started on a Monday, it is slower from the start: the first date
        // the world is told is not a change of the date (plan 0016, D-4).
        let mut w = timed_world(true, MONDAY, time(9, 0, 0));
        assert!((pace_of(&w) - 0.85).abs() < 1e-4, "{}", pace_of(&w));
        run_steps(&mut w, 1);
        assert!((pace_of(&w) - 0.85).abs() < 1e-4, "{}", pace_of(&w));
        run_steps(&mut w, STEPS_PER_SECOND);
        assert!((pace_of(&w) - 0.85).abs() < 1e-4, "{}", pace_of(&w));
        w.set_time(time(23, 59, 59));
        run_steps(&mut w, STEPS_PER_SECOND);
        assert!((pace_of(&w) - 0.85).abs() < 1e-4);
        // The next day it turns back in two seconds.
        w.set_date(date(2026, 12, 29));
        w.set_time(time(0, 0, 0));
        run_steps(&mut w, STEPS_PER_SECOND);
        let back = pace_of(&w);
        assert!(back > 0.85 + 0.01 && back < 1.0 - 0.01, "{back}");
        run_steps(&mut w, STEPS_PER_SECOND);
        assert!((pace_of(&w) - 1.0).abs() < 1e-4);
        // From a Sunday into a Monday, it turns smoothly over two seconds.
        let mut w = timed_world(true, (2026, 12, 27), time(23, 59, 59));
        run_steps(&mut w, STEPS_PER_SECOND);
        assert!((pace_of(&w) - 1.0).abs() < 1e-6, "{}", pace_of(&w));
        w.set_date(date(MONDAY.0, MONDAY.1, MONDAY.2));
        w.set_time(time(0, 0, 0));
        run_steps(&mut w, STEPS_PER_SECOND);
        let half = pace_of(&w);
        assert!(half < 1.0 - 0.01 && half > 0.85 + 0.01, "{half}");
        run_steps(&mut w, STEPS_PER_SECOND);
        assert!((pace_of(&w) - 0.85).abs() < 1e-4, "{}", pace_of(&w));
        // Not on other days, nor with `theme.seasonal` off (D-10).
        for (seasonal, day) in [(true, WEDNESDAY), (true, FRIDAY), (false, MONDAY)] {
            let mut w = timed_world(seasonal, day, time(12, 0, 0));
            run_steps(&mut w, STEPS_PER_SECOND * 3);
            assert!((pace_of(&w) - 1.0).abs() < 1e-6, "{seasonal} {day:?}");
        }
    }

    #[test]
    fn after_two_hours_everything_keeps_warm() {
        let mut w = timed_world(true, WEDNESDAY, time(12, 0, 0));
        // Just before two hours.
        w.age = WARM_AFTER_STEPS - STEPS_PER_SECOND;
        run_steps(&mut w, STEPS_PER_SECOND - 1);
        assert_eq!((pace_of(&w), w.light()), (1.0, 1.0));
        // Then it turns over 30 seconds (plan 0016, D-5).
        run_steps(&mut w, STEPS_PER_SECOND * 15);
        let (pace, light) = (pace_of(&w), w.light());
        assert!(pace < 0.99 && pace > 0.81, "{pace}");
        assert!(light < 0.99 && light > 0.86, "{light}");
        run_steps(&mut w, STEPS_PER_SECOND * 16);
        assert!((pace_of(&w) - 0.8).abs() < 1e-4, "{}", pace_of(&w));
        assert!((w.light() - 0.85).abs() < 1e-4, "{}", w.light());
        // It stays warm.
        run_steps(&mut w, STEPS_PER_SECOND * 60);
        assert!((pace_of(&w) - 0.8).abs() < 1e-4);
        // A silhouette darkens it further.
        w.start_show(ShowKind::Silhouette);
        run_steps(&mut w, STEPS_PER_SECOND * 5);
        assert!((w.light() - 0.85 * SILHOUETTE_LIGHT).abs() < 1e-4);
        // On a Monday the two multiply.
        let mut w = timed_world(true, MONDAY, time(12, 0, 0));
        w.age = WARM_AFTER_STEPS;
        run_steps(&mut w, STEPS_PER_SECOND * 31);
        assert!((pace_of(&w) - 0.85 * 0.8).abs() < 1e-4, "{}", pace_of(&w));
        // Not with `theme.seasonal` off (D-10).
        let mut w = timed_world(false, WEDNESDAY, time(12, 0, 0));
        w.age = WARM_AFTER_STEPS;
        run_steps(&mut w, STEPS_PER_SECOND * 31);
        assert_eq!((pace_of(&w), w.light()), (1.0, 1.0));
    }

    #[test]
    fn two_hours_are_counted_in_steps_of_the_simulation() {
        assert_eq!(WARM_AFTER_STEPS, 2 * 60 * 60 * STEPS_PER_SECOND);
        let mut w = timed_world(true, WEDNESDAY, time(12, 0, 0));
        run_steps(&mut w, 10);
        assert_eq!(w.age, 10);
    }

    /// What the microwaves with a lit display show, in a world of timers
    /// and clocks at `at` on `day`.
    fn lit_leds(
        seasonal: bool,
        surprises: bool,
        day: (u16, u8, u8),
        at: Option<LocalTime>,
    ) -> Vec<Led> {
        let mut w = World::new(
            223,
            ASPECT,
            SimParams {
                seasonal,
                surprises,
                ..timers(100, ClockMode::Mixed)
            },
            Style::Tumbling,
        );
        w.next_show = u32::MAX;
        w.set_date(date(day.0, day.1, day.2));
        w.set_time(at);
        w.step();
        w.instances()
            .iter()
            .filter(|i| i.kind == Kind::Microwave && i.shape != Shape::Dial)
            .map(|i| i.led)
            .collect()
    }

    #[test]
    fn in_a_repdigit_minute_every_lit_led_shows_the_time() {
        let before = lit_leds(true, true, WEDNESDAY, time(11, 10, 59));
        assert!(before.iter().any(|l| matches!(l, Led::Timer { .. })));
        for at in [
            time(11, 11, 0),
            time(22, 22, 30),
            time(12, 34, 59),
            time(23, 45, 0),
        ] {
            let leds = lit_leds(true, true, WEDNESDAY, at);
            assert!(leds.iter().all(|&l| l == Led::Clock), "{at:?}");
            assert_eq!(leds.len(), before.len());
        }
        // A hidden surprise: not without `extras.surprises` (D-10), but
        // whatever `theme.seasonal` is.
        let off = lit_leds(true, false, WEDNESDAY, time(11, 11, 0));
        assert!(off.iter().any(|l| matches!(l, Led::Timer { .. })));
        let seasonal_off = lit_leds(false, true, WEDNESDAY, time(11, 11, 0));
        assert!(seasonal_off.iter().all(|&l| l == Led::Clock));
        // Over `Chn`, `HI` and `HOT` too.
        let mut f = flyer_at(Vec3::new(0.0, 0.0, -15.0), 0.01);
        f.hot = true;
        let mut w = world_with(227, Style::Tumbling, f);
        w.next_show = u32::MAX;
        w.set_time(time(22, 22, 0));
        assert_eq!(w.instances()[0].led, Led::Clock);
        w.flyers[0].hot = false;
        w.flyers[0].greet = GREET_STEPS;
        assert_eq!(w.instances()[0].led, Led::Clock);
        w.start_show(ShowKind::Chn);
        assert_eq!(w.instances()[0].led, Led::Clock);
        w.set_time(time(22, 23, 0));
        assert_eq!(w.instances()[0].led, Led::Chn);
    }

    #[test]
    fn in_the_countdown_every_lit_led_shows_the_clock() {
        // The clock shows the seconds left and then `End` (theme::clock_mask).
        for (day, at) in [
            ((2026, 12, 31), time(23, 59, 0)),
            ((2027, 1, 1), time(0, 0, 4)),
        ] {
            let leds = lit_leds(true, true, day, at);
            assert!(leds.iter().all(|&l| l == Led::Clock), "{at:?}");
            // Not without `theme.seasonal` (D-10), even with the surprises.
            let off = lit_leds(false, true, day, at);
            assert!(off.iter().any(|l| matches!(l, Led::Timer { .. })), "{at:?}");
        }
        let after = lit_leds(true, true, (2027, 1, 1), time(0, 0, 5));
        assert!(after.iter().any(|l| matches!(l, Led::Timer { .. })));
    }

    #[test]
    fn the_timers_run_on_beneath_the_time() {
        // D-6 and D-7: the same timers and the same draws as without it.
        let run = |day: Option<LocalDate>, at: Option<LocalTime>| {
            let mut w = World::new(229, ASPECT, timers(20, ClockMode::Timer), Style::Tumbling);
            w.next_show = u32::MAX;
            w.set_date(day);
            w.set_time(at);
            run_steps(&mut w, STEPS_PER_SECOND * 20);
            let displays: Vec<Display> = w.flyers.iter().map(|f| f.display).collect();
            (
                displays,
                w.flyers.len(),
                w.rng.next_u64(),
                w.events.next_u64(),
            )
        };
        let eve = date(2026, 12, 31);
        let plain = run(eve, time(15, 0, 0));
        assert_eq!(run(eve, time(23, 59, 0)), plain);
        // A repdigit minute, on a day the world is not told.
        assert_eq!(run(None, time(12, 34, 0)), run(None, time(15, 0, 0)));
        let params = timers(20, ClockMode::Timer);
        assert!(crate::theme::countdown(
            time(23, 59, 0),
            eve,
            params.seasonal
        ));
        assert!(crate::theme::repdigit_minute(
            time(12, 34, 0),
            params.surprises
        ));
    }

    #[test]
    fn a_pull_back_takes_the_camera_back_and_returns_without_moving_the_flyers() {
        let mut w = show_world(233);
        let z = |w: &World| {
            w.instances()
                .iter()
                .map(|i| i.position.z)
                .collect::<Vec<_>>()
        };
        let before = z(&w);
        let at = |w: &mut World, t: f32| {
            at_show(w, ShowKind::PullBack, t);
            z(w)
        };
        // Back by 1 over 6 seconds, held 4 and back in 6 (plan 0016, D-8).
        for t in [6.0, 8.0, 10.0] {
            for (a, b) in at(&mut w, t).iter().zip(&before) {
                assert!((b - a - PULL).abs() < 1e-4, "{t}: {a} {b}");
            }
        }
        for t in [3.0, 13.0] {
            for (a, b) in at(&mut w, t).iter().zip(&before) {
                assert!(b - a > 0.0 && b - a < PULL, "{t}: {a} {b}");
            }
        }
        for (a, b) in at(&mut w, 0.0).iter().zip(&before) {
            assert!((a - b).abs() < 1e-6);
        }
        assert_eq!((PULL, PULL_EDGE), (1.0, 6.0));
        assert!(!ShowKind::PullBack.is_surprise());
        let (_, rate, seconds) = SHOWS.iter().find(|s| s.0 == ShowKind::PullBack).unwrap();
        assert_eq!((*rate, *seconds), (1.0 / 10.0, 16.0));
        let mut w = show_world(233);
        w.start_show(ShowKind::PullBack);
        run_steps(&mut w, STEPS_PER_SECOND * 17);
        assert!(w.show.is_none());
        assert_eq!(kept(&w), before.len());
    }

    #[test]
    fn a_pull_back_widens_the_view_where_flyers_leave_and_enter() {
        let mut w = show_world(239);
        let depth = 15.0;
        let (hx, hy) = w.extents(depth, 1.0);
        let (wide_x, wide_y) = w.extents(depth + PULL, 1.0);
        // Past the left edge of the view, but still seen from farther back.
        let mut f = flyer_at(Vec3::new(-(hx + wide_x) / 2.0, 0.0, -depth), 1.0);
        assert!(w.gone(&f, DIRECTION));
        at_show(&mut w, ShowKind::PullBack, 8.0);
        assert!(!w.gone(&f, DIRECTION));
        f.position.x = -wide_x - 0.01;
        assert!(w.gone(&f, DIRECTION));
        // Flyers come back from outside the wider view.
        let n = w.flyers.len();
        for _ in 0..200 {
            let f = w.respawn(false);
            let (ex, ey) = w.extents(-f.position.z + PULL, 1.0);
            let top = (f.position.y - ey).abs() < 1e-3;
            let right = (f.position.x - ex).abs() < 1e-3;
            assert!(top || right, "{:?}", f.position);
            w.flyers.truncate(n);
        }
        assert!(wide_x > hx && wide_y > hy);
    }

    #[test]
    fn a_pull_back_does_not_change_the_draws_of_the_flyers() {
        let draws = |pull: bool| {
            let mut w = show_world(241);
            if pull {
                at_show(&mut w, ShowKind::PullBack, 8.0);
            }
            let n = w.flyers.len();
            for _ in 0..300 {
                w.respawn(false);
                w.flyers.truncate(n);
            }
            w.rng.next_u64()
        };
        assert_eq!(draws(true), draws(false));
    }

    /// The flyers drawn in the view: those in the band along its top and
    /// right, `band` of its half width and half height wide, and those
    /// inside it.
    fn drawn_in_bands(w: &World, band: f32) -> (u32, u32) {
        let (mut outer, mut inner) = (0, 0);
        for i in w.instances() {
            let depth = -i.position.z;
            let u = i.position.x / (depth * w.tan_x);
            let v = i.position.y / (depth * w.tan_y);
            if u.abs() > 1.0 || v.abs() > 1.0 {
                continue;
            }
            if u > 1.0 - band || v > 1.0 - band {
                outer += 1;
            } else {
                inner += 1;
            }
        }
        (outer, inner)
    }

    #[test]
    fn a_pull_back_keeps_the_flyers_spread_over_the_view() {
        // Plan 0016, D-8: the band the camera brings into the view along the
        // top and the right is not left empty, and the view inside it does
        // not thin out after the camera returns. The flyers drawn in each,
        // over every two seconds from the start of the show until ten
        // seconds after it, against the ten seconds before it.
        let band = 0.1;
        let (_, _, seconds) = *SHOWS.iter().find(|s| s.0 == ShowKind::PullBack).unwrap();
        let windows = (seconds as usize + 10) / 2;
        let mut before = [0.0f32; 2];
        let mut during = vec![[0.0f32; 2]; windows];
        let count = |w: &World, into: &mut [f32; 2], seconds: u32| {
            let (outer, inner) = drawn_in_bands(w, band);
            into[0] += outer as f32 / seconds as f32;
            into[1] += inner as f32 / seconds as f32;
        };
        for seed in [251, 257, 263, 269] {
            let mut w = World::new(
                seed,
                ASPECT,
                SimParams {
                    count: 300,
                    food_count: 100,
                    ..SimParams::default()
                },
                Style::Tumbling,
            );
            w.next_show = u32::MAX;
            run_steps(&mut w, STEPS_PER_SECOND * 30);
            for _ in 0..10 * 4 {
                run_steps(&mut w, STEPS_PER_SECOND / 4);
                count(&w, &mut before, 10 * 4);
            }
            w.start_show(ShowKind::PullBack);
            for window in &mut during {
                for _ in 0..2 * 4 {
                    for _ in 0..STEPS_PER_SECOND / 4 {
                        run_steps(&mut w, 1);
                        // No other show after it.
                        if w.show.is_none() {
                            w.next_show = u32::MAX;
                        }
                    }
                    count(&w, window, 2 * 4);
                }
            }
            assert!(w.show.is_none());
        }
        let least = |k: usize| {
            during
                .iter()
                .map(|window| window[k] / before[k])
                .fold(f32::INFINITY, f32::min)
        };
        let (outer, inner) = (least(0), least(1));
        assert!(outer > 0.85, "the band, {outer} of before");
        assert!(inner > 0.9, "inside, {inner} of before");
        assert!(before[0] > 50.0 && before[1] > 500.0, "{before:?}");
    }

    /// A world of the preview whose own shows never start.
    fn preview_world(seed: u64, params: SimParams) -> World {
        let mut w = World::new(
            seed,
            ASPECT,
            SimParams {
                preview: true,
                ..params
            },
            Style::Tumbling,
        );
        w.next_show = u32::MAX;
        w
    }

    fn hellos(w: &World) -> Vec<Flyer> {
        w.flyers.iter().filter(|f| f.hello).copied().collect()
    }

    #[test]
    fn in_the_preview_a_microwave_crosses_the_middle_slowly_saying_hi() {
        let mut w = preview_world(251, SimParams::default());
        w.next_hello = 0;
        w.step();
        let h = hellos(&w);
        assert_eq!(h.len(), 1);
        let f = h[0];
        assert!(f.temporary && !f.show && f.kind == Kind::Microwave);
        assert_ne!(f.shape, Shape::Dial);
        // At the height of the middle, half the speed, across (D-9).
        let depth = (DEPTH_RANGE.0 + DEPTH_RANGE.1) / 2.0;
        assert_eq!((f.position.y, f.position.z), (0.0, -depth));
        assert!(close(f.velocity, Vec3::new(-0.5 * w.speed, 0.0, 0.0), 1e-5));
        let (hx, _) = w.extents(depth, 1.0);
        assert!(f.position.x > hx - 0.1, "{:?}", f.position);
        // It says `HI` while it is in the view, then it is gone.
        let mut steps = 0;
        while !hellos(&w).is_empty() {
            let i = w.flyers.iter().position(|f| f.hello).unwrap();
            assert_eq!(w.instances()[i].led, Led::Hi);
            w.step();
            steps += 1;
            assert!(steps < STEPS_PER_SECOND * 60, "{steps}");
        }
        let width = 2.0 * hx / (0.5 * w.speed);
        let seconds = steps as f32 / STEPS_PER_SECOND as f32;
        assert!((seconds - width).abs() < 1.0, "{seconds} {width}");
        // Over a running show too: it is not one of the shows.
        let mut w = preview_world(251, SimParams::default());
        w.start_show(ShowKind::Dolly);
        w.next_hello = 0;
        w.step();
        assert_eq!(hellos(&w).len(), 1);
        assert_eq!(w.show.map(|s| s.kind), Some(ShowKind::Dolly));
    }

    #[test]
    fn the_preview_has_one_crossing_a_minute_on_average() {
        let mut w = preview_world(257, SimParams::default());
        let mut came = 0;
        let mut most = 0;
        let mut before = 0;
        for _ in 0..STEPS_PER_SECOND * 60 * 60 {
            w.step();
            let now = hellos(&w).len();
            if now > before {
                came += 1;
            }
            most = most.max(now);
            before = now;
        }
        // One at a time; about one a minute, waiting while one crosses.
        assert_eq!(most, 1);
        assert!((35..75).contains(&came), "{came}");
    }

    #[test]
    fn the_crossing_needs_the_preview_the_surprises_and_a_lit_clock() {
        let never = |mut w: World| {
            for _ in 0..STEPS_PER_SECOND * 60 * 10 {
                w.step();
                assert!(hellos(&w).is_empty());
            }
        };
        never(show_world(263));
        never(preview_world(
            263,
            SimParams {
                surprises: false,
                ..SimParams::default()
            },
        ));
        never(preview_world(
            263,
            SimParams {
                clock_enabled: false,
                ..SimParams::default()
            },
        ));
    }

    #[test]
    fn every_body_color_is_used() {
        let w = World::new(31, ASPECT, params(200), Style::Tumbling);
        let mut seen = [false; BODY_COLORS as usize];
        for i in w.instances() {
            seen[usize::from(i.color)] = true;
        }
        // Gold is rare (plan 0014, E-01); every other color is seen.
        assert!(
            seen[..usize::from(GOLD)].iter().all(|&s| s),
            "colors seen: {seen:?}"
        );
    }

    #[test]
    fn flap_rate_stays_well_below_three_per_second() {
        let w = World::new(37, ASPECT, params(500), Style::Tumbling);
        for f in &w.flyers {
            assert!(
                (FLAP_RATE_RANGE.0..FLAP_RATE_RANGE.1).contains(&f.flap_rate),
                "rate = {}",
                f.flap_rate
            );
        }
        assert!(FLAP_RATE_RANGE.0 > 0.0 && FLAP_RATE_RANGE.1 <= 2.0);
    }

    #[test]
    fn flap_and_turntable_advance_by_their_rates_and_wrap() {
        let mut f = flyer_at(Vec3::new(0.0, 0.0, -15.0), 1.0);
        f.flap_rate = 1.5;
        f.prev_flap = 0.995;
        f.flap = 0.995;
        f.prev_turntable = 0.9995;
        f.turntable = 0.9995;
        let mut w = world_with(1, Style::Tumbling, f);
        w.advance(TIME_STEP);
        let f = w.flyers[0];
        let dt = TIME_STEP.as_secs_f32();
        assert_eq!(f.prev_flap, 0.995);
        assert!(
            (f.flap - (0.995 + 1.5 * dt - 1.0)).abs() < 1e-6,
            "{}",
            f.flap
        );
        assert!(
            (f.turntable - (0.9995 + TURNTABLE_RATE * dt - 1.0)).abs() < 1e-6,
            "{}",
            f.turntable
        );
    }

    #[test]
    fn phases_interpolate_across_the_wrap() {
        let mut f = flyer_at(Vec3::new(0.0, 0.0, -15.0), 1.0);
        f.flap_rate = 1.5;
        f.prev_flap = 0.99;
        f.flap = 0.99;
        f.prev_turntable = 0.9999;
        f.turntable = 0.9999;
        let mut w = world_with(1, Style::Tumbling, f);
        // One step across the wrap, then half a step more.
        w.advance(TIME_STEP + TIME_STEP / 2);
        let f = w.flyers[0];
        let i = w.instances()[0];
        let halfway = |from: f32, to: f32| {
            let h = from + (to + 1.0 - from) / 2.0;
            h - h.floor()
        };
        let flap = halfway(f.prev_flap, f.flap);
        assert!((i.door_angle - door_angle(flap)).abs() < 1e-4);
        let turntable = halfway(f.prev_turntable, f.turntable);
        assert!(
            (i.turntable_phase - turntable).abs() < 1e-4,
            "{} vs {turntable}",
            i.turntable_phase
        );
    }

    // --- Counts, seeds and steps --------------------------------------------

    #[test]
    fn count_gives_that_many_instances() {
        for count in [0, 1, 5, 12, 100] {
            let mut w = World::new(1, ASPECT, params(count), Style::Tumbling);
            assert_eq!(w.instances().len(), count as usize);
            w.advance(Duration::from_secs(1));
            // Followers and stacks come and go on top of the count.
            assert_eq!(kept(&w), count as usize);
        }
    }

    #[test]
    fn same_seed_and_same_advances_give_identical_instances() {
        for style in [Style::Tumbling, Style::Level] {
            let mut a = World::new(21, ASPECT, SimParams::default(), style);
            let mut b = World::new(21, ASPECT, SimParams::default(), style);
            for ms in [3, 16, 40, 7, 250, 1, 90] {
                a.advance(Duration::from_millis(ms));
                b.advance(Duration::from_millis(ms));
                assert_eq!(a.instances(), b.instances());
            }
        }
    }

    #[test]
    fn different_seeds_give_different_instances() {
        assert_ne!(world(1).instances(), world(2).instances());
    }

    #[test]
    fn style_changes_only_the_orientation() {
        let mut a = World::new(5, ASPECT, SimParams::default(), Style::Tumbling);
        let mut b = World::new(5, ASPECT, SimParams::default(), Style::Level);
        for _ in 0..100 {
            a.advance(Duration::from_millis(50));
            b.advance(Duration::from_millis(50));
            for (x, y) in a.instances().iter().zip(b.instances()) {
                assert_eq!(x.position, y.position);
                assert_eq!(x.door_angle, y.door_angle);
                assert_eq!(x.color, y.color);
                assert_eq!(x.shape, y.shape);
            }
        }
    }

    #[test]
    fn elapsed_is_clamped_to_max_elapsed() {
        let mut long = world(9);
        let mut max = world(9);
        long.advance(Duration::from_secs(10));
        max.advance(MAX_ELAPSED);
        assert_eq!(long.flyers, max.flyers);
        assert_eq!(long.accumulator, max.accumulator);
        assert_eq!(long.rng.next_u64(), max.rng.next_u64());
        assert_eq!(long.instances(), max.instances());
    }

    #[test]
    fn advance_runs_exactly_three_steps_for_three_time_steps() {
        let mut f = flyer_at(Vec3::new(1.0, 2.0, -15.0), 1.0);
        f.spin_rate = 0.1;
        let mut w = world_with(17, Style::Tumbling, f);
        w.advance(TIME_STEP * 3);
        assert_eq!(w.accumulator, Duration::ZERO);
        let dt = TIME_STEP.as_secs_f32();
        let g = w.flyers[0];
        assert!(close(
            g.position,
            f.position + f.velocity.scale(3.0 * dt),
            1e-6
        ));
        assert!(close(
            g.prev_position,
            f.position + f.velocity.scale(2.0 * dt),
            1e-6
        ));
        assert!((g.spin - 3.0 * 0.1 * dt).abs() < 1e-6);
    }

    #[test]
    fn remainder_below_one_step_is_carried_over() {
        let mut w = world(17);
        let start = w.flyers.clone();
        w.advance(TIME_STEP - Duration::from_nanos(1));
        assert_eq!(w.flyers, start);
        assert_eq!(w.accumulator, TIME_STEP - Duration::from_nanos(1));
        w.advance(Duration::from_nanos(6));
        assert_eq!(w.accumulator, Duration::from_nanos(5));
        assert_ne!(w.flyers, start);
    }

    #[test]
    fn interpolation_factor_stays_below_one() {
        let mut w = world(13);
        w.advance(TIME_STEP - Duration::from_nanos(1));
        let alpha = w.alpha();
        assert!((0.0..1.0).contains(&alpha), "alpha = {alpha}");
        assert!(alpha > 0.999);
    }

    #[test]
    fn instances_interpolate_halfway_after_one_and_a_half_steps() {
        let f = flyer_at(Vec3::new(1.0, 2.0, -15.0), 1.0);
        let mut w = world_with(13, Style::Tumbling, f);
        w.advance(TIME_STEP + TIME_STEP / 2);
        let g = w.flyers[0];
        let i = w.instances()[0];
        assert_ne!(g.prev_position, g.position);
        let mid = (g.prev_position + g.position).scale(0.5);
        assert!(close(i.position, mid, 1e-6));
        let spin = (g.prev_spin + g.spin) / 2.0;
        let want = Quat::from_axis_angle(g.axis, TAU * spin) * g.initial;
        assert!(angle_between(i.orientation, want) < 1e-3);
    }

    // --- Flight -------------------------------------------------------------

    #[test]
    fn initial_flyers_start_inside_the_view_area_without_streak() {
        let w = World::new(3, ASPECT, params(500), Style::Tumbling);
        for f in &w.flyers {
            let d = depth_of(f.position);
            assert!((DEPTH_RANGE.0..=DEPTH_RANGE.1).contains(&d), "depth {d}");
            let (hx, hy) = w.half_extents(d);
            assert!(f.position.x.abs() <= hx && f.position.y.abs() <= hy);
            assert_eq!(f.prev_position, f.position);
        }
        for (f, i) in w.flyers.iter().zip(w.instances()) {
            assert_eq!(i.position, f.position);
        }
    }

    #[test]
    fn velocity_points_left_and_down_at_the_same_speed_for_every_depth() {
        for speed in [1.0, 0.25, 3.0] {
            let p = SimParams {
                count: 500,
                speed,
                scale: 1.0,
                food_count: 0,
                clock_mode: ClockMode::Clock,
                ..SimParams::default()
            };
            let w = World::new(5, ASPECT, p, Style::Tumbling);
            for f in &w.flyers {
                let v = f.velocity;
                assert_eq!(v.z, 0.0, "the depth stays the same");
                assert!(v.x < 0.0 && v.y < 0.0);
                assert!((v.x / v.y - 2.0).abs() < 1e-4);
                // The speed does not depend on the depth (F-08).
                let s = v.length() / (FLIGHT_SPEED * speed);
                assert!(
                    (SPEED_FACTOR_RANGE.0 - 1e-5..=SPEED_FACTOR_RANGE.1 + 1e-5).contains(&s),
                    "factor = {s}"
                );
            }
        }
    }

    #[test]
    fn scale_multiplies_the_body_size() {
        for scale in [0.5, 1.0, 2.0] {
            let p = SimParams {
                count: 20,
                speed: 1.0,
                scale,
                food_count: 0,
                clock_mode: ClockMode::Clock,
                ..SimParams::default()
            };
            let w = World::new(5, ASPECT, p, Style::Tumbling);
            for i in w.instances() {
                assert_eq!(i.scale, scale);
            }
        }
    }

    #[test]
    fn advance_moves_every_flyer_left_and_down_at_its_depth() {
        // A flyer at the right edge of the area cannot leave it within 0.1 s.
        let mut w = World::new(7, ASPECT, params(1), Style::Tumbling);
        let (hx, _) = w.half_extents(15.0);
        w.flyers[0] = flyer_at(Vec3::new(hx, 0.0, -15.0), 1.1);
        // Whole steps only, so both instances lag the state by one step.
        w.advance(TIME_STEP);
        let before = w.instances()[0];
        w.advance(TIME_STEP * 12);
        let after = w.instances()[0];
        let moved = after.position - before.position;
        assert!(
            moved.x < 0.0 && moved.y < 0.0 && moved.z == 0.0,
            "{moved:?}"
        );
        assert!((moved.x / moved.y - 2.0).abs() < 1e-3, "{moved:?}");
        let want = FLIGHT_SPEED * 1.1 * 12.0 * TIME_STEP.as_secs_f32();
        assert!((moved.length() - want).abs() < 1e-4 * want, "{moved:?}");
    }

    #[test]
    fn flyer_that_is_not_fully_outside_is_kept() {
        let mut w = World::new(1, ASPECT, params(1), Style::Tumbling);
        let (hx, hy) = w.half_extents(12.0);
        for start in [
            Vec3::new(-hx + 0.05, 0.0, -12.0),
            Vec3::new(0.0, -hy + 0.05, -12.0),
        ] {
            w.flyers[0] = flyer_at(start, 1.0);
            w.advance(TIME_STEP);
            let f = w.flyers[0];
            assert_eq!(f.prev_position, start);
            assert_eq!(f.velocity, flyer_at(start, 1.0).velocity);
        }
    }

    #[test]
    fn the_area_ends_where_the_bounding_sphere_leaves_the_view() {
        // At the edge of the area, the bounding sphere touches the left or
        // the bottom plane of the view from outside, for every size.
        let tan_y = (FOV_Y_DEG.to_radians() / 2.0).tan();
        let tan_x = tan_y * ASPECT;
        // Inward normals of the left and the bottom planes.
        let left = Vec3::new(1.0, 0.0, -tan_x).normalized();
        let bottom = Vec3::new(0.0, 1.0, -tan_y).normalized();
        for scale in [0.5, 1.0, 2.0] {
            let p = SimParams {
                count: 1,
                speed: 1.0,
                scale,
                food_count: 0,
                clock_mode: ClockMode::Clock,
                ..SimParams::default()
            };
            let w = World::new(1, ASPECT, p, Style::Tumbling);
            let radius = BOUNDING_RADIUS * scale;
            for d in [DEPTH_RANGE.0, 17.0, DEPTH_RANGE.1] {
                let (hx, hy) = w.half_extents(d);
                let distance = left.dot(Vec3::new(-hx, 0.0, -d));
                assert!((distance + radius).abs() < 1e-4, "{distance} {radius}");
                let distance = bottom.dot(Vec3::new(0.0, -hy, -d));
                assert!((distance + radius).abs() < 1e-4, "{distance} {radius}");
            }
        }
    }

    #[test]
    fn flyer_whose_center_left_the_view_is_kept_while_its_body_is_seen() {
        let tan_y = (FOV_Y_DEG.to_radians() / 2.0).tan();
        let d = 12.0;
        let edge_x = -d * tan_y * ASPECT;
        let edge_y = -d * tan_y;
        let mut w = World::new(1, ASPECT, params(1), Style::Tumbling);
        // Half the bounding radius past the left or the bottom edge.
        for start in [
            Vec3::new(edge_x - BOUNDING_RADIUS / 2.0, 0.0, -d),
            Vec3::new(0.0, edge_y - BOUNDING_RADIUS / 2.0, -d),
        ] {
            w.flyers[0] = flyer_at(start, 1.0);
            w.advance(TIME_STEP);
            assert_eq!(w.flyers[0].prev_position, start, "kept");
        }
    }

    #[test]
    fn respawn_enters_at_the_top_or_the_right_without_streak() {
        let (mut tops, mut rights) = (0, 0);
        for seed in 0..64 {
            let mut w = World::new(seed, ASPECT, params(1), Style::Tumbling);
            let (hx, hy) = w.half_extents(18.0);
            // Just inside the left or the bottom edge; the first step takes
            // it fully outside. The factor 0.5 is below the respawn range, so
            // an in-range speed afterwards proves that a new one was drawn.
            for exiting in [
                Vec3::new(-hx + 1e-4, 0.0, -18.0),
                Vec3::new(0.0, -hy + 1e-4, -18.0),
            ] {
                for quarter in 0..4 {
                    w.flyers[0] = flyer_at(exiting, 0.5);
                    w.accumulator = Duration::ZERO;
                    w.advance(TIME_STEP + TIME_STEP * quarter / 4);
                    let f = w.flyers[0];
                    let d = depth_of(f.position);
                    assert!((DEPTH_RANGE.0..=DEPTH_RANGE.1).contains(&d), "depth {d}");
                    let (hx, hy) = w.half_extents(d);
                    let p = f.position;
                    if (p.y - hy).abs() < 1e-4 && p.x.abs() <= hx + 1e-4 {
                        tops += 1;
                    } else if (p.x - hx).abs() < 1e-4 && p.y.abs() <= hy + 1e-4 {
                        rights += 1;
                    } else {
                        panic!("not on the entry line: {p:?}, {hx}, {hy}");
                    }
                    assert_eq!(f.prev_position, f.position, "no streak");
                    let s = f.velocity.length() / FLIGHT_SPEED;
                    assert!((0.8 - 1e-5..=1.2 + 1e-5).contains(&s), "factor {s}");
                    // The drawn instance is the spawn point at every
                    // interpolation factor, and the phases do not jump.
                    let i = w.instances()[0];
                    assert_eq!(i.position, f.position);
                    assert_eq!((f.prev_spin, f.prev_flap), (f.spin, f.flap));
                    assert_eq!(f.prev_turntable, f.turntable);
                }
            }
        }
        assert!(tops > 0 && rights > 0, "tops = {tops}, rights = {rights}");
    }

    #[test]
    fn respawn_tracks_cover_the_view_evenly_at_every_depth() {
        // Along the flight direction (-2, -1) the value x - 2y stays the
        // same, so it names the track of a flyer. At depth d the tracks that
        // touch the view run from the top-left corner (-hx, hy) to the
        // bottom-right corner (hx, -hy) of the area. Normalized to [-1, 1],
        // they must be spread evenly, at near and far depths alike. The
        // shows, which turn the flyers, stay off.
        let mut w = World::new(7, ASPECT, params(1), Style::Tumbling);
        w.next_show = u32::MAX;
        let mut bins = [[0_u32; 8]; 2];
        for _ in 0..40_000 {
            w.flyers[0] = flyer_at(Vec3::new(-1000.0, 0.0, -15.0), 1.0);
            w.accumulator = Duration::ZERO;
            w.advance(TIME_STEP);
            let p = w.flyers[0].position;
            let d = depth_of(p);
            let (hx, hy) = w.half_extents(d);
            let track = (p.x - 2.0 * p.y) / (hx + 2.0 * hy);
            assert!((-1.0 - 1e-4..=1.0 + 1e-4).contains(&track), "{track}");
            let half = usize::from(d > (DEPTH_RANGE.0 + DEPTH_RANGE.1) / 2.0);
            let i = (((track + 1.0) / 2.0) * 8.0) as usize;
            bins[half][i.min(7)] += 1;
        }
        for half in bins {
            let total: u32 = half.iter().sum();
            for &n in &half {
                let share = n as f32 / total as f32;
                assert!((0.105..=0.145).contains(&share), "{half:?}");
            }
        }
    }

    #[test]
    fn flyers_stay_spread_evenly_over_the_view_and_the_depths() {
        // After every flyer has been replaced, the depths are still spread
        // evenly over the range and the flyers evenly over the view: the
        // respawn keeps the state the world started with.
        let p = SimParams {
            count: 2000,
            speed: 3.0,
            scale: 1.0,
            food_count: 0,
            clock_mode: ClockMode::Clock,
            ..SimParams::default()
        };
        let mut w = World::new(41, ASPECT, p, Style::Tumbling);
        // The longest crossing (the far corner at depth 26, factor 0.8) is
        // about 50 units: 22 s at speed 1.0, 7.3 s at speed 3.0. Run 24 s.
        for _ in 0..240 {
            w.advance(Duration::from_millis(100));
        }
        let (lo, hi) = DEPTH_RANGE;
        let mut depth_bins = [0_u32; 4];
        let mut x_bins = [0_u32; 4];
        let mut y_bins = [0_u32; 4];
        let bin = |v: f32| ((v * 4.0) as usize).min(3);
        for f in w.flyers.iter().filter(|f| !f.temporary) {
            let d = depth_of(f.position);
            let (hx, hy) = w.half_extents(d);
            depth_bins[bin((d - lo) / (hi - lo))] += 1;
            x_bins[bin((f.position.x / hx + 1.0) / 2.0)] += 1;
            y_bins[bin((f.position.y / hy + 1.0) / 2.0)] += 1;
        }
        for bins in [depth_bins, x_bins, y_bins] {
            for &n in &bins {
                assert!(
                    (420..=580).contains(&n),
                    "{depth_bins:?} {x_bins:?} {y_bins:?}"
                );
            }
        }
    }

    #[test]
    fn invalid_aspect_gives_finite_instances() {
        for aspect in [0.0, -1.0, -0.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut w = World::new(23, aspect, SimParams::default(), Style::Level);
            let mut valid = World::new(23, 1.0, SimParams::default(), Style::Level);
            for _ in 0..200 {
                w.advance(Duration::from_millis(16));
                valid.advance(Duration::from_millis(16));
            }
            assert_eq!(w.instances(), valid.instances(), "aspect = {aspect}");
        }
    }

    // --- Orientation ----------------------------------------------------------

    #[test]
    fn tumbling_axes_are_unit_vectors_and_speeds_are_in_range() {
        let w = World::new(43, ASPECT, params(500), Style::Tumbling);
        let mut axes_differ = false;
        for f in &w.flyers {
            assert!((f.axis.length() - 1.0).abs() < 1e-4);
            let rad = f.spin_rate * TAU;
            assert!(
                (SPIN_RANGE.0 - 1e-5..=SPIN_RANGE.1 + 1e-5).contains(&rad),
                "spin = {rad}"
            );
            axes_differ |= !close(f.axis, w.flyers[0].axis, 0.1);
        }
        assert!(axes_differ);
    }

    #[test]
    fn tumbling_turns_at_the_flyer_spin_rate() {
        for seed in 0..16 {
            let mut w = World::new(seed, ASPECT, params(1), Style::Tumbling);
            // Keep the drawn axis, speed and start; fly from the middle so
            // the flyer cannot leave the view within the test.
            let drawn = w.flyers[0];
            let mut f = flyer_at(Vec3::new(0.0, 0.0, -15.0), 1.0);
            f.axis = drawn.axis;
            f.spin_rate = drawn.spin_rate;
            f.initial = drawn.initial;
            w.flyers[0] = f;
            // Whole steps only, so both instances lag the state by one step.
            w.advance(TIME_STEP);
            let before = w.instances()[0].orientation;
            w.advance(TIME_STEP * 24);
            let after = w.instances()[0].orientation;
            let rad_per_s = angle_between(before, after) / (24.0 * TIME_STEP.as_secs_f32());
            assert!(
                (rad_per_s - drawn.spin_rate * TAU).abs() < 1e-2,
                "{rad_per_s} vs {}",
                drawn.spin_rate * TAU
            );
            assert!((SPIN_RANGE.0 - 1e-2..=SPIN_RANGE.1 + 1e-2).contains(&rad_per_s));
        }
    }

    #[test]
    fn orientations_are_unit_quaternions() {
        for style in [Style::Tumbling, Style::Level] {
            let mut w = World::new(47, ASPECT, params(100), style);
            for _ in 0..30 {
                w.advance(Duration::from_millis(97));
                for i in w.instances() {
                    let q = i.orientation;
                    let n = q.w * q.w + q.x * q.x + q.y * q.y + q.z * q.z;
                    assert!((n - 1.0).abs() < 1e-4, "{q:?}");
                }
            }
        }
    }

    /// The orientation of the Level style before the correction.
    fn level() -> Quat {
        Quat::rotation_z(LEVEL_ROLL_DEG.to_radians())
            * Quat::rotation_x(LEVEL_PITCH_DEG.to_radians())
            * Quat::rotation_y(LEVEL_YAW_DEG.to_radians())
    }

    #[test]
    fn level_at_the_screen_center_is_the_level_orientation() {
        let f = flyer_at(Vec3::new(0.0, 0.0, -15.0), 1.0);
        let w = world_with(1, Style::Level, f);
        let q = w.instances()[0].orientation;
        assert!(angle_between(q, level()) < 1e-4, "{q:?}");
    }

    #[test]
    fn level_shows_the_same_sides_wherever_the_flyer_is() {
        // Seen from the flyer, the camera must be in the same direction of
        // its own (body) frame at every position on the screen: then the same
        // sides face the camera, as at the screen center.
        let want = conjugate(level()).rotate(Vec3::new(0.0, 0.0, 1.0));
        let mut w = World::new(53, ASPECT, params(300), Style::Level);
        let mut checked = 0;
        for _ in 0..20 {
            w.advance(Duration::from_millis(250));
            for (i, f) in w.instances().iter().zip(&w.flyers) {
                // The one on top of a stack turns as one body with the one
                // below it (plan 0015, D-6), off by its height.
                if f.stacked {
                    checked += 1;
                    continue;
                }
                let to_camera = i.position.scale(-1.0).normalized();
                let seen = conjugate(i.orientation).rotate(to_camera);
                assert!(close(seen, want, 1e-4), "{seen:?} vs {want:?}");
                checked += 1;
            }
        }
        // The temporary flyers of plan 0014 are checked too.
        assert!(checked >= 300 * 20, "{checked}");
        // Without the correction the sides would differ off the center.
        let corner = Vec3::new(10.0, 6.0, -15.0).scale(-1.0).normalized();
        assert!(!close(conjugate(level()).rotate(corner), want, 1e-2));
    }

    // --- LED displays and timers (plan 0010, T-06) -----------------------

    fn timers(count: u32, mode: ClockMode) -> SimParams {
        SimParams {
            count,
            food_count: 0,
            clock_mode: mode,
            ..SimParams::default()
        }
    }

    /// `params` without the hidden extras, whose `HOT` (plan 0015, E-08)
    /// shows over a clock now and then.
    fn plain(params: SimParams) -> SimParams {
        SimParams {
            surprises: false,
            ..params
        }
    }

    /// Runs `n` fixed steps.
    fn run_steps(w: &mut World, n: u32) {
        for _ in 0..n {
            w.advance(TIME_STEP);
        }
    }

    fn leds(w: &World) -> Vec<Led> {
        w.instances().iter().map(|i| i.led).collect()
    }

    /// A one-microwave world whose microwave is at the upper right of the
    /// view at depth 20, flying at speed factor 1, with a timer of
    /// `seconds`: it stays in the view for more than eight seconds.
    fn timer_world(seconds: u32) -> World {
        let mut f = flyer_at(Vec3::new(10.0, 5.0, -20.0), 1.0);
        f.display = Display::Timer(seconds * STEPS_PER_SECOND);
        let mut w = World::new(61, ASPECT, timers(1, ClockMode::Timer), Style::Tumbling);
        w.flyers[0] = f;
        w
    }

    #[test]
    fn a_second_is_a_whole_number_of_steps() {
        assert_eq!(STEPS_PER_SECOND, 120);
        let second = TIME_STEP * STEPS_PER_SECOND;
        assert!(second.abs_diff(Duration::from_secs(1)) < Duration::from_micros(1));
    }

    #[test]
    fn timer_counts_down_once_a_second_of_simulation() {
        let mut w = timer_world(5);
        assert_eq!(leds(&w), [Led::Timer { seconds: 5 }]);
        run_steps(&mut w, STEPS_PER_SECOND - 1);
        assert_eq!(leds(&w), [Led::Timer { seconds: 5 }]);
        run_steps(&mut w, 1);
        assert_eq!(leds(&w), [Led::Timer { seconds: 4 }]);
        run_steps(&mut w, 3 * STEPS_PER_SECOND);
        assert_eq!(leds(&w), [Led::Timer { seconds: 1 }]);
    }

    #[test]
    fn at_zero_end_is_shown_and_one_food_item_bursts_forward() {
        let mut w = timer_world(3);
        run_steps(&mut w, 3 * STEPS_PER_SECOND - 1);
        assert_eq!(leds(&w), [Led::Timer { seconds: 1 }]);
        assert_eq!(w.flyers.len(), 1);
        run_steps(&mut w, 1);
        let at_zero = w.flyers[0].position;
        assert_eq!(leds(&w)[0], Led::End);
        assert_eq!(w.flyers.len(), 2, "one food item bursts out");
        let food = w.flyers[1];
        assert!(matches!(food.kind, Kind::Food(_)));
        assert!(food.temporary);
        assert_eq!(food.display, Display::Off);
        assert!(close(food.position, at_zero, EPS), "from the microwave");
        assert_eq!(food.prev_position, food.position, "without a streak");
        // Forward (the flight direction), a little faster.
        let v = w.flyers[0].velocity;
        assert!(close(food.velocity, v.scale(BURST_SPEED_FACTOR), EPS));
        const { assert!(BURST_SPEED_FACTOR > 1.0 && BURST_SPEED_FACTOR <= 2.0) };
        // Food has no LED display.
        assert_eq!(w.instances()[1].led, Led::Off);
        // End stays for about one second, with no other burst.
        run_steps(&mut w, END_STEPS - 1);
        assert_eq!(leds(&w)[0], Led::End);
        assert_eq!(w.flyers.len(), 2);
        run_steps(&mut w, 1);
        let Led::Timer { seconds } = leds(&w)[0] else {
            panic!("{:?}", leds(&w));
        };
        assert!(TIMER_SECONDS.contains(&seconds), "{seconds}");
        assert_eq!(w.flyers.len(), 2);
    }

    #[test]
    fn end_lasts_about_one_second() {
        assert_eq!(END_STEPS, STEPS_PER_SECOND);
    }

    #[test]
    fn burst_food_is_removed_when_it_leaves_the_view() {
        let mut w = timer_world(3);
        run_steps(&mut w, 3 * STEPS_PER_SECOND);
        assert_eq!(w.flyers.len(), 2);
        // Stop the microwave timer so that no other food bursts out.
        w.flyers[0].display = Display::Clock;
        w.flyers[0].velocity = Vec3::new(0.0, 0.0, 0.0);
        let mut steps = 0;
        while w.flyers.len() == 2 {
            run_steps(&mut w, 1);
            steps += 1;
            assert!(steps < 30 * STEPS_PER_SECOND, "the food never left");
        }
        // It left through the left or the bottom and did not come back.
        assert_eq!(kinds(&w), (1, 0));
        run_steps(&mut w, 30 * STEPS_PER_SECOND);
        assert_eq!(kinds(&w), (1, 0));
    }

    #[test]
    fn burst_food_does_not_change_the_food_that_keeps_flying() {
        let p = SimParams {
            count: 10,
            food_count: 5,
            clock_mode: ClockMode::Timer,
            ..SimParams::default()
        };
        let mut w = World::new(67, ASPECT, p, Style::Tumbling);
        let mut burst = false;
        for _ in 0..600 {
            w.advance(Duration::from_millis(100));
            let lasting = w.flyers.iter().filter(|f| !f.temporary).count();
            let food = w
                .flyers
                .iter()
                .filter(|f| !f.temporary && matches!(f.kind, Kind::Food(_)))
                .count();
            assert_eq!((lasting, food), (15, 5));
            burst |= w.flyers.iter().any(|f| f.temporary);
        }
        assert!(burst, "some food burst out in a minute");
    }

    #[test]
    fn burst_food_does_not_pile_up() {
        // N-02: with the most microwaves, all timers, for ten minutes.
        let mut w = World::new(71, ASPECT, timers(50, ClockMode::Timer), Style::Tumbling);
        let mut most = 0;
        for _ in 0..6000 {
            w.advance(Duration::from_millis(100));
            most = most.max(w.flyers.len());
        }
        // Each microwave bursts at most once every four seconds, and burst
        // food crosses the view in well under twenty seconds.
        assert!(most < 50 + 50 * 5, "{most}");
        assert!(most > 50, "{most}");
    }

    #[test]
    fn timer_mode_gives_every_microwave_a_timer_of_three_to_eight_seconds() {
        let mut w = World::new(73, ASPECT, timers(500, ClockMode::Timer), Style::Tumbling);
        let mut seen = [false; 9];
        let mut check = |f: &Flyer| {
            // The dial shape has no LED (plan 0013, E-3 and E-9).
            if f.shape == Shape::Dial {
                return;
            }
            let Display::Timer(steps) = f.display else {
                panic!("{:?}", f.display);
            };
            // Whole seconds.
            assert_eq!(steps % STEPS_PER_SECOND, 0, "{steps}");
            let seconds = steps / STEPS_PER_SECOND;
            assert!(TIMER_SECONDS.contains(&seconds), "{seconds}");
            seen[seconds as usize] = true;
        };
        for f in &w.flyers {
            check(f);
        }
        // A microwave that appears again gets a new timer.
        for _ in 0..500 {
            check(&w.respawn(false));
        }
        assert_eq!(
            seen,
            [false, false, false, true, true, true, true, true, true]
        );
    }

    #[test]
    fn clock_mode_shows_the_clock_on_every_microwave() {
        let mut w = World::new(
            79,
            ASPECT,
            plain(timers(50, ClockMode::Clock)),
            Style::Tumbling,
        );
        // No show of plan 0014: no food line, no `Chn`.
        w.next_show = u32::MAX;
        for _ in 0..200 {
            w.advance(Duration::from_millis(100));
            for (i, f) in w.instances().iter().zip(&w.flyers) {
                let led = if i.shape == Shape::Dial {
                    Led::Off
                } else if f.greet > 0 {
                    // Two that pass close say `HI` (plan 0015, O-20).
                    Led::Hi
                } else {
                    Led::Clock
                };
                assert_eq!(i.led, led);
            }
            // The followers of plan 0014 come and go; nothing bursts.
            assert_eq!(kept(&w), 50, "no burst without timers");
            assert!(w.flyers.iter().all(|f| f.kind == Kind::Microwave));
        }
    }

    #[test]
    fn mixed_mode_gives_half_of_the_microwaves_a_timer() {
        let share = |w: &World| {
            // The dial shape has no LED (plan 0013, E-3 and E-9).
            let microwaves = w
                .flyers
                .iter()
                .filter(|f| f.kind == Kind::Microwave && f.shape != Shape::Dial);
            let (mut clocks, mut timers) = (0, 0);
            for f in microwaves {
                match f.display {
                    Display::Clock => clocks += 1,
                    Display::Timer(_) | Display::End(_) => timers += 1,
                    Display::Off => panic!("a dark display"),
                }
            }
            f64::from(timers) / f64::from(clocks + timers)
        };
        let mut w = World::new(83, ASPECT, timers(2000, ClockMode::Mixed), Style::Tumbling);
        let at_start = share(&w);
        assert!((0.47..0.53).contains(&at_start), "{at_start}");
        // Drawn again each time a microwave appears.
        for _ in 0..600 {
            w.advance(Duration::from_millis(100));
        }
        let later = share(&w);
        assert!((0.47..0.53).contains(&later), "{later}");
    }

    #[test]
    fn mixed_is_drawn_again_when_a_microwave_appears() {
        let mut w = World::new(89, ASPECT, timers(1, ClockMode::Mixed), Style::Tumbling);
        let mut clocks = 0;
        let mut timers = 0;
        // A sixth are dial microwaves, which have no LED (plan 0013, E-3 and
        // E-9): about 400 of the 480 have a display.
        for _ in 0..480 {
            w.flyers[0] = w.respawn(false);
            if w.flyers[0].shape == Shape::Dial {
                continue;
            }
            match w.flyers[0].display {
                Display::Clock => clocks += 1,
                Display::Timer(_) => timers += 1,
                other => panic!("{other:?}"),
            }
        }
        assert!(clocks > 150 && timers > 150, "{clocks} {timers}");
    }

    #[test]
    fn with_the_clock_off_every_display_is_dark_and_nothing_bursts() {
        for mode in ClockMode::ALL {
            let p = SimParams {
                count: 30,
                food_count: 3,
                clock_enabled: false,
                clock_mode: mode,
                ..SimParams::default()
            };
            let mut w = World::new(97, ASPECT, p, Style::Tumbling);
            for _ in 0..300 {
                w.advance(Duration::from_millis(100));
                assert!(leds(&w).iter().all(|l| *l == Led::Off), "{mode:?}");
                assert_eq!(kept(&w), 33, "{mode:?}");
                let food = w.flyers.iter().filter(|f| matches!(f.kind, Kind::Food(_)));
                assert!(food.filter(|f| f.temporary).all(|f| f.size == 1.0));
            }
        }
    }

    #[test]
    fn food_has_no_display() {
        let p = SimParams {
            count: 5,
            food_count: 20,
            clock_mode: ClockMode::Timer,
            ..SimParams::default()
        };
        let w = World::new(101, ASPECT, p, Style::Tumbling);
        for i in w.instances() {
            if matches!(i.kind, Kind::Food(_)) {
                assert_eq!(i.led, Led::Off);
            }
        }
    }
}

//! The 3D microwave (ADR-0026): the face images on the SVG sheets of
//! `assets/sprites/`, the hand-written meshes (the body box with an opening
//! in the front and a lit cavity behind it, the door, the turntable, and the
//! food that flies besides the microwaves), the model matrices of one flyer
//! and the light.
//!
//! Everything here has no platform dependency and is tested on every host.
//! Model units are body heights, as in `core::flight`: the body is
//! [`BODY_SIZE`] at scale 1.0 and centered on the origin, its front faces +z.
//! Every quad is wound counterclockwise seen from the side its normal
//! points to, so back faces can be culled.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
use std::ops::Range;

use flying_microwave_core::clock;
use flying_microwave_core::flight::{FlyerInstance, Food, Kind, Shape};
use flying_microwave_core::sim::BODY_COLORS;
use flying_microwave_core::space::{Mat4, Quat, Vec3};

/// The body sheet of each shape, in the order of [`Shape::ALL`]. The
/// standard shape uses the silver sheet; the body color of every sheet is
/// replaced when rasterized and applied when drawing (ADR-0033).
pub const BODY_SVGS: [&str; Shape::ALL.len()] = [
    include_str!("../../../assets/sprites/microwave-body-silver.svg"),
    include_str!("../../../assets/sprites/microwave-compact.svg"),
    include_str!("../../../assets/sprites/microwave-oven.svg"),
    include_str!("../../../assets/sprites/microwave-dial.svg"),
];

/// The color applied to the body, in the order of [`FlyerInstance::color`]:
/// silver, graphite, white, mint, cream (8-bit RGB; plan 0013, E-6 and
/// E-8) and gold (plan 0014, E-01). The faces show it at the top of their gradient and 0.77 of it at
/// the bottom ([`NEUTRAL_GRADIENT`]).
pub const TINTS: [[u8; 3]; BODY_COLORS as usize] = [
    [172, 179, 194],
    [76, 82, 97],
    [242, 246, 253],
    [158, 233, 219],
    [244, 234, 208],
    [232, 190, 72],
];

/// The gray at the bottom of the neutral body gradient (0.77 of white).
#[cfg(test)]
const NEUTRAL_BOTTOM: u8 = 196;

/// The body gradient of the neutral rendering and of the black one. The
/// difference of the two is how much of the body color shows (ADR-0033).
pub const NEUTRAL_GRADIENT: &str = r##"<linearGradient id="body" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#c4c4c4"/></linearGradient>"##;
pub const BLACK_GRADIENT: &str = r##"<linearGradient id="body" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#000000"/><stop offset="1" stop-color="#000000"/></linearGradient>"##;

/// `svg` with its body gradient (the element `<linearGradient id="body"`)
/// replaced by `gradient`.
pub fn with_body_gradient(svg: &str, gradient: &str) -> Result<String, String> {
    let start = svg
        .find(r#"<linearGradient id="body""#)
        .ok_or("no body gradient")?;
    let end = start
        + svg[start..]
            .find("</linearGradient>")
            .ok_or("an unclosed body gradient")?
        + "</linearGradient>".len();
    Ok(format!("{}{gradient}{}", &svg[..start], &svg[end..]))
}

/// The door sheet of the standard shape: outside, inside and edges.
pub const DOOR_SVG: &str = include_str!("../../../assets/sprites/microwave-door.svg");
/// The interior sheet: cavity walls and turntable.
pub const INTERIOR_SVG: &str = include_str!("../../../assets/sprites/microwave-interior.svg");
/// The LED window.
pub const LED_SVG: &str = include_str!("../../../assets/sprites/microwave-led.svg");
/// The food (plan 0005, D-17). One SVG unit is one pixel of the atlas.
pub const FOOD_SVG: &str = include_str!("../../../assets/sprites/food.svg");

/// SVG units of the body sheets per model unit (the standard front is 240 x
/// 160).
const SVG_PER_UNIT: f32 = 160.0;

/// The measures of one shape in SVG units of its sheet (plan 0013, E-1).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Geometry {
    /// Body size: width, height and depth.
    body: [f32; 3],
    /// The door on the front image: left, top, width, height.
    door: [f32; 4],
    /// The opening of the cavity behind the door, on the front image.
    opening: [f32; 4],
    /// The LED window on the front image, with the proportions of
    /// [`LED_SIZE`]; none on the dial shape.
    led: Option<[f32; 4]>,
    /// The dials on the front image: center x, center y and radius.
    knobs: &'static [[f32; 3]],
}

/// The measures of `shape`. The new shapes are those of
/// `assets/sprites/microwave-<shape>.svg`.
fn geometry(shape: Shape) -> Geometry {
    match shape {
        Shape::Standard => Geometry {
            body: [240.0, 160.0, 210.0],
            door: [10.0, 10.0, 156.0, 140.0],
            opening: [24.0, 24.0, 128.0, 112.0],
            led: Some([178.0, 18.0, 48.0, 22.0]),
            knobs: &[],
        },
        Shape::Compact => Geometry {
            body: [200.0, 130.0, 170.0],
            door: [8.0, 8.0, 130.0, 114.0],
            opening: [20.0, 20.0, 106.0, 90.0],
            led: Some([148.0, 14.0, 40.0, 40.0 * 22.0 / 48.0]),
            knobs: &[],
        },
        Shape::Oven => Geometry {
            body: [248.0, 176.0, 216.0],
            door: [10.0, 10.0, 150.0, 156.0],
            opening: [24.0, 24.0, 122.0, 128.0],
            led: Some([172.0, 18.0, 62.0, 62.0 * 22.0 / 48.0]),
            knobs: &[],
        },
        Shape::Dial => Geometry {
            body: [230.0, 150.0, 200.0],
            door: [10.0, 10.0, 146.0, 130.0],
            opening: [22.0, 22.0, 122.0, 106.0],
            led: None,
            knobs: &[[192.0, 50.0, 15.0], [192.0, 100.0, 15.0]],
        },
    }
}

/// Where the faces of `shape` are on their sheets: front, back, right
/// side, left side, top, bottom, door outside and door inside (left, top,
/// width, height in SVG units). The doors of the standard shape are on
/// [`DOOR_SVG`]; those of the others on their body sheet, laid out as
/// `microwave-<shape>.svg` is: the front, back and right side in a row,
/// the left side, top and bottom below, and the doors below them.
fn sheet_rects(shape: Shape) -> [[f32; 4]; 8] {
    if shape == Shape::Standard {
        return [
            [0.0, 0.0, 240.0, 160.0],
            [250.0, 0.0, 240.0, 160.0],
            [500.0, 0.0, 210.0, 160.0],
            [0.0, 220.0, 210.0, 160.0],
            [220.0, 220.0, 240.0, 210.0],
            [470.0, 220.0, 240.0, 210.0],
            [0.0, 0.0, 156.0, 140.0],
            [160.0, 0.0, 156.0, 140.0],
        ];
    }
    let g = geometry(shape);
    let [w, h, d] = g.body;
    let [_, _, dw, dh] = g.door;
    let y2 = h + 10.0;
    let y3 = y2 + h.max(d) + 10.0;
    [
        [0.0, 0.0, w, h],
        [w + 10.0, 0.0, w, h],
        [2.0 * w + 20.0, 0.0, d, h],
        [0.0, y2, d, h],
        [d + 10.0, y2, w, d],
        [d + w + 20.0, y2, w, d],
        [0.0, y3, dw, dh],
        [dw + 10.0, y3, dw, dh],
    ]
}

/// Where the dial face and the dial side are on the dial sheet.
fn knob_rects() -> [[f32; 4]; 2] {
    let [_, y3, dw, _] = sheet_rects(Shape::Dial)[6];
    [
        [2.0 * dw + 20.0, y3, 32.0, 32.0],
        [2.0 * dw + 62.0, y3, 8.0, 8.0],
    ]
}

/// Depth of a dial in front of the front face, in model units.
const KNOB_DEPTH: f32 = 0.035;
/// Segments around a dial.
const KNOB_SEGMENTS: usize = 24;
/// Texels per SVG unit of the body and door faces (512 per model unit).
const TEXELS_PER_SVG: f32 = 3.2;
/// Texels per SVG unit of the left side, the top and the bottom.
///
/// Why 3/8 of the other faces: decided by the maintainer (plan 0005, D-16
/// (3)). These faces have little detail; the atlas grows by about 6 MB
/// (4096 x 1920 instead of 4096 x 1632, mipmaps included), against about
/// 13 MB at half and 37 MB at the same texels.
const LOW_TEXELS_PER_SVG: f32 = TEXELS_PER_SVG * 0.375;
/// Texels per SVG unit of the LED window (its segments are thin).
const LED_TEXELS_PER_SVG: f32 = 8.0;
/// Door thickness in model units.
const DOOR_THICKNESS: f32 = 0.045;
/// How far the LED quad sits in front of the front face (against z-fighting).
const LED_OFFSET: f32 = 0.003;

/// One LED segment: left, top, width and height on the LED image (SVG
/// units of `microwave-led.svg`), and its bit in the mask of `core::clock`.
pub type Segment = ([f32; 4], u32);

/// Rectangles of the segments a to g of a digit whose left edge is `x0`
/// (the same as the unlit segments of `microwave-led.svg`).
const fn digit_rects(x0: f32) -> [[f32; 4]; 7] {
    const Y0: f32 = 4.0;
    [
        [x0 + 1.0, Y0, 6.0, 2.0],
        [x0 + 6.0, Y0 + 2.0, 2.0, 5.0],
        [x0 + 6.0, Y0 + 7.0, 2.0, 5.0],
        [x0 + 1.0, Y0 + 12.0, 6.0, 2.0],
        [x0, Y0 + 7.0, 2.0, 5.0],
        [x0, Y0 + 2.0, 2.0, 5.0],
        [x0 + 1.0, Y0 + 6.0, 6.0, 2.0],
    ]
}

/// Left edges of the four digits on the LED image.
const DIGIT_X: [f32; clock::DIGITS as usize] = [3.0, 13.0, 27.0, 37.0];

/// Size of the LED image in its SVG units: the LED window shows all of it,
/// scaled to the LED rectangle of each shape.
pub const LED_SIZE: [f32; 2] = [48.0, 22.0];
/// Color of a lit LED segment (8-bit RGB; the same as the unlit segments of
/// `microwave-led.svg`, which are drawn at 8% opacity).
pub const LED_LIT_RGB: [u8; 3] = [0x5e, 0xe7, 0xdf];
/// Number of LED segments (the size of the arrays in `mesh.wgsl`).
pub const LED_SEGMENT_COUNT: usize = 31;

/// Every LED segment that can be lit: the digits, the two dots of the
/// colon and the PM dot. The shader lights the pixels of the LED window
/// that lie on a segment whose bit is set (plan 0005, D-16).
pub fn led_segments() -> Vec<Segment> {
    let mut out = Vec::new();
    for (digit, x0) in (0..).zip(DIGIT_X) {
        for (segment, rect) in (0..).zip(digit_rects(x0)) {
            out.push((rect, clock::segment_bit(digit, segment)));
        }
    }
    out.push(([23.0, 7.5, 2.0, 2.0], clock::COLON_BIT));
    out.push(([23.0, 12.5, 2.0, 2.0], clock::COLON_BIT));
    out.push(([0.5, 16.0, 2.0, 2.0], clock::PM_BIT));
    out
}
/// Wall thickness behind the cavity.
const CAVITY_BACK_WALL: f32 = 0.1;
/// Segments of the turntable disc.
const TURNTABLE_SEGMENTS: u32 = 48;

/// Sizes of the food in body heights (plan 0005, D-17 (3)): width, height
/// and depth.
const BENTO_SIZE: [f32; 3] = [0.55, 0.18, 0.4];
const POPCORN_SIZE: [f32; 3] = [0.45, 0.6, 0.12];
/// The cup of the mug: radius and height. Its handle is on the right.
const MUG_RADIUS: f32 = 0.18;
const MUG_HEIGHT: f32 = 0.4;
/// The dome of the bun: radius and height.
const BUN_RADIUS: f32 = 0.25;
const BUN_HEIGHT: f32 = 0.22;
/// Segments around the mug and the bun.
const ROUND_SEGMENTS: usize = 32;
/// Rings of the dome of the bun under its side image and under its top.
const BUN_SIDE_RINGS: usize = 4;
const BUN_TOP_RINGS: usize = 4;
/// Latitude of the dome where the side image of the bun meets the top.
const BUN_SIDE_TOP: f32 = FRAC_PI_4;

/// Brightness of the unlit parts: they ignore the scene light. 0 means
/// "lit by the scene light".
const EMIT_CEILING: f32 = 1.0;
const EMIT_FLOOR: f32 = 0.9;
const EMIT_BACK: f32 = 0.8;
const EMIT_SIDES: f32 = 0.7;
const EMIT_TURNTABLE: f32 = 0.95;
const EMIT_LED: f32 = 1.0;

/// Brightness of a lit face: `AMBIENT + DIFFUSE * (0.5 + 0.5 * cos)` of the
/// angle to the light, so it stays within 0.55..1.00 whatever the
/// orientation (guideline G-3; ADR-0026), in the day. Both are scaled by the
/// body light of the time of day ([`light_params`], plan 0012; 0.35 at
/// night, 0.7 at dawn and dusk).
pub const AMBIENT: f32 = 0.55;
pub const DIFFUSE: f32 = 0.45;

/// The ambient and diffuse strengths for the shader (`params` of `Globals`
/// in `mesh.wgsl`) at `body_light` (`core::sky::body_light`): the lit faces
/// (the body, the door and the food) darken, and the emissive ones (the
/// inside, the turntable and the LED) keep their light (plan 0012, F-01).
pub fn light_params(body_light: f32) -> [f32; 2] {
    [AMBIENT * body_light, DIFFUSE * body_light]
}

/// Unit vector toward the light in view space: from the upper left, in front.
pub fn light_dir() -> Vec3 {
    Vec3::new(-0.35, 0.8, 0.5).normalized()
}

/// An SVG document that holds face images.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sheet {
    /// The body of a shape (and the doors of the shapes but the standard).
    Body(Shape),
    /// The door of the standard shape.
    Door,
    Interior,
    Led,
    Food,
}

impl Sheet {
    pub fn svg(self) -> &'static str {
        match self {
            Sheet::Body(shape) => BODY_SVGS[shape_index(shape)],
            Sheet::Door => DOOR_SVG,
            Sheet::Interior => INTERIOR_SVG,
            Sheet::Led => LED_SVG,
            Sheet::Food => FOOD_SVG,
        }
    }
}

/// Position of `shape` in [`Shape::ALL`].
pub fn shape_index(shape: Shape) -> usize {
    match shape {
        Shape::Standard => 0,
        Shape::Compact => 1,
        Shape::Oven => 2,
        Shape::Dial => 3,
    }
}

/// Every sheet, each once.
pub fn sheets() -> Vec<Sheet> {
    Shape::ALL
        .map(Sheet::Body)
        .into_iter()
        .chain([Sheet::Door, Sheet::Interior, Sheet::Led, Sheet::Food])
        .collect()
}

/// One face image: where it is on its sheet and its size in the atlas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceImage {
    pub sheet: Sheet,
    /// Left, top, width and height on the sheet, in SVG units.
    pub rect: [f32; 4],
    /// Size in pixels.
    pub width: u32,
    pub height: u32,
}

/// The face images of the atlas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Front(Shape),
    Back(Shape),
    /// The right side.
    Side(Shape),
    /// The left side.
    Left(Shape),
    Top(Shape),
    Bottom(Shape),
    DoorOuter(Shape),
    DoorInner(Shape),
    DoorEdge,
    Cavity,
    Turntable,
    Led,
    /// The face and the side of a dial of the dial shape.
    Knob,
    KnobSide,
    /// The boxed meal: the top seen through the lid, the four sides and the
    /// bottom.
    BentoTop,
    BentoSide,
    BentoBottom,
    /// The popcorn bag: front, back and the four edges.
    PopcornFront,
    PopcornBack,
    PopcornEdge,
    /// The mug: the side around it, the drink seen from above, the handle
    /// and the bottom.
    MugSide,
    MugInside,
    MugHandle,
    MugBottom,
    /// The steamed bun: the side around the dome, the top and the bottom.
    BunSide,
    BunTop,
    BunBottom,
}

/// The faces of the food, in the order of [`Face::all`].
pub const FOOD_FACES: [Face; 13] = [
    Face::BentoTop,
    Face::BentoSide,
    Face::BentoBottom,
    Face::PopcornFront,
    Face::PopcornBack,
    Face::PopcornEdge,
    Face::MugSide,
    Face::MugInside,
    Face::MugHandle,
    Face::MugBottom,
    Face::BunSide,
    Face::BunTop,
    Face::BunBottom,
];

/// The faces of one shape, in the order of [`sheet_rects`].
const SHAPE_FACES: [fn(Shape) -> Face; 8] = [
    Face::Front,
    Face::Back,
    Face::Side,
    Face::Left,
    Face::Top,
    Face::Bottom,
    Face::DoorOuter,
    Face::DoorInner,
];

/// The faces shared by every shape, in the order of [`Face::all`].
const SHARED_FACES: [Face; 6] = [
    Face::DoorEdge,
    Face::Cavity,
    Face::Turntable,
    Face::Led,
    Face::Knob,
    Face::KnobSide,
];

/// Number of face images.
#[cfg(test)]
pub const FACE_COUNT: usize =
    SHAPE_FACES.len() * Shape::ALL.len() + SHARED_FACES.len() + FOOD_FACES.len();

/// Whether a face shows the body color (ADR-0033): the six faces of the
/// body box of every shape.
pub fn is_tinted(face: Face) -> bool {
    matches!(
        face,
        Face::Front(_)
            | Face::Back(_)
            | Face::Side(_)
            | Face::Left(_)
            | Face::Top(_)
            | Face::Bottom(_)
    )
}

impl Face {
    /// Every face, in the order of [`Face::index`]: the faces of each shape,
    /// shape after shape, then the shared faces and the food.
    pub fn all() -> Vec<Face> {
        Shape::ALL
            .into_iter()
            .flat_map(|shape| SHAPE_FACES.map(|face| face(shape)))
            .chain(SHARED_FACES)
            .chain(FOOD_FACES)
            .collect()
    }

    /// The faces of one food.
    #[cfg(test)]
    pub fn food(food: Food) -> &'static [Face] {
        match food {
            Food::Bento => &FOOD_FACES[0..3],
            Food::Popcorn => &FOOD_FACES[3..6],
            Food::Mug => &FOOD_FACES[6..10],
            Food::Bun => &FOOD_FACES[10..13],
        }
    }

    /// The shape of a face of one shape, and its position in [`SHAPE_FACES`].
    fn of_shape(self) -> Option<(Shape, usize)> {
        let (shape, k) = match self {
            Face::Front(s) => (s, 0),
            Face::Back(s) => (s, 1),
            Face::Side(s) => (s, 2),
            Face::Left(s) => (s, 3),
            Face::Top(s) => (s, 4),
            Face::Bottom(s) => (s, 5),
            Face::DoorOuter(s) => (s, 6),
            Face::DoorInner(s) => (s, 7),
            _ => return None,
        };
        Some((shape, k))
    }

    /// Position in [`Face::all`] and in the atlas cells.
    pub fn index(self) -> usize {
        let shaped = SHAPE_FACES.len() * Shape::ALL.len();
        if let Some((shape, k)) = self.of_shape() {
            return SHAPE_FACES.len() * shape_index(shape) + k;
        }
        if let Some(k) = SHARED_FACES.iter().position(|&f| f == self) {
            return shaped + k;
        }
        let k = FOOD_FACES.iter().position(|&f| f == self);
        shaped + SHARED_FACES.len() + k.expect("every other face is food")
    }

    /// Where the image is on its sheet and how large it is rasterized.
    /// The positions are those of the comments in the SVG files.
    pub fn image(self) -> FaceImage {
        let px = |units: f32| (units * TEXELS_PER_SVG).round() as u32;
        let low = |units: f32| (units * LOW_TEXELS_PER_SVG).round() as u32;
        let [lw, lh] = LED_SIZE;
        let image = |sheet: Sheet, rect: [f32; 4], width: u32, height: u32| FaceImage {
            sheet,
            rect,
            width,
            height,
        };
        if let Some((shape, k)) = self.of_shape() {
            let rect = sheet_rects(shape)[k];
            let [_, _, w, h] = rect;
            let sheet = match (shape, k) {
                (Shape::Standard, 6 | 7) => Sheet::Door,
                _ => Sheet::Body(shape),
            };
            // The left side, the top and the bottom have little detail.
            return if (3..=5).contains(&k) {
                image(sheet, rect, low(w), low(h))
            } else {
                image(sheet, rect, px(w), px(h))
            };
        }
        let [knob, knob_side] = knob_rects();
        match self {
            Face::DoorEdge => image(Sheet::Door, [320.0, 0.0, 10.0, 10.0], 16, 16),
            Face::Cavity => image(Sheet::Interior, [0.0, 0.0, 128.0, 128.0], 128, 128),
            Face::Turntable => image(Sheet::Interior, [140.0, 0.0, 256.0, 256.0], 256, 256),
            Face::Led => image(
                Sheet::Led,
                [0.0, 0.0, lw, lh],
                (lw * LED_TEXELS_PER_SVG) as u32,
                (lh * LED_TEXELS_PER_SVG) as u32,
            ),
            Face::Knob => image(Sheet::Body(Shape::Dial), knob, px(32.0), px(32.0)),
            Face::KnobSide => image(Sheet::Body(Shape::Dial), knob_side, 16, 16),
            // One SVG unit of the food sheet is one pixel (plan 0005, D-17).
            food => {
                let rect = match food {
                    Face::BentoTop => [0.0, 0.0, 256.0, 192.0],
                    Face::BentoSide => [266.0, 0.0, 256.0, 64.0],
                    Face::BentoBottom => [532.0, 0.0, 64.0, 64.0],
                    Face::PopcornFront => [0.0, 202.0, 192.0, 256.0],
                    Face::PopcornBack => [202.0, 202.0, 192.0, 256.0],
                    Face::PopcornEdge => [404.0, 202.0, 32.0, 32.0],
                    Face::MugSide => [446.0, 202.0, 256.0, 128.0],
                    Face::MugInside => [446.0, 340.0, 128.0, 128.0],
                    Face::MugHandle => [584.0, 340.0, 16.0, 16.0],
                    Face::MugBottom => [610.0, 340.0, 64.0, 64.0],
                    Face::BunSide => [0.0, 478.0, 256.0, 96.0],
                    Face::BunTop => [266.0, 478.0, 128.0, 128.0],
                    _ => [404.0, 478.0, 64.0, 64.0],
                };
                image(Sheet::Food, rect, rect[2] as u32, rect[3] as u32)
            }
        }
    }
}

/// A rectangle in texture coordinates: u0, v0 (top left), u1, v1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UvRect {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
}

impl UvRect {
    /// The part of this rectangle between the fractions `fx0..fx1` across
    /// and `fy0..fy1` down.
    fn sub(&self, fx0: f32, fy0: f32, fx1: f32, fy1: f32) -> UvRect {
        let du = self.u1 - self.u0;
        let dv = self.v1 - self.v0;
        UvRect {
            u0: self.u0 + du * fx0,
            v0: self.v0 + dv * fy0,
            u1: self.u0 + du * fx1,
            v1: self.v0 + dv * fy1,
        }
    }
}

/// One mesh vertex as the vertex shader takes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// Brightness of an unlit part, or 0 for a part lit by the scene light.
    pub emissive: f32,
    /// [`FLAG_LED`] on the LED window, whose lit segments the shader
    /// draws; [`FLAG_TINT`] on the faces that show the body color.
    pub flags: u32,
}

/// The vertex is on the LED window.
pub const FLAG_LED: u32 = 1;
/// The vertex is on a face that shows the body color (ADR-0033).
pub const FLAG_TINT: u32 = 2;

/// Bytes of one [`Vertex`] in the vertex buffer (nine `f32` and a `u32`).
pub const VERTEX_BYTES: u64 = 40;

impl Vertex {
    /// Appends the vertex, in the order of the shader's locations.
    pub fn write_to(&self, out: &mut Vec<u8>) {
        for v in self
            .pos
            .iter()
            .chain(&self.normal)
            .chain(&self.uv)
            .chain([&self.emissive])
        {
            out.extend_from_slice(&v.to_ne_bytes());
        }
        out.extend_from_slice(&self.flags.to_ne_bytes());
    }
}

/// Every mesh, in one vertex and one index list.
#[derive(Debug, Clone, PartialEq)]
pub struct Meshes {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// The body of each shape, in the order of [`Shape::ALL`].
    pub body: [Range<u32>; Shape::ALL.len()],
    /// The door of each shape in hinge coordinates (see [`matrices`]).
    pub door: [Range<u32>; Shape::ALL.len()],
    /// The turntable: a disc of radius 1 facing +y.
    pub turntable: Range<u32>,
    /// The food, in the order of [`Food::ALL`], centered on the origin like
    /// the body and drawn with its matrix.
    pub food: [Range<u32>; Food::ALL.len()],
}

/// Half extents of the body of `shape` in model units.
fn half_extents(shape: Shape) -> Vec3 {
    let [w, h, d] = geometry(shape).body;
    Vec3::new(w, h, d).scale(0.5 / SVG_PER_UNIT)
}

/// A point of the front image of `shape` (SVG units, y down) on the front
/// plane.
fn front_point(shape: Shape, sx: f32, sy: f32) -> (f32, f32) {
    let e = half_extents(shape);
    (-e.x + sx / SVG_PER_UNIT, e.y - sy / SVG_PER_UNIT)
}

/// The hinge axis of the door of `shape`: x and z of the vertical line.
fn hinge(shape: Shape) -> Vec3 {
    let [dx, dy, _, dh] = geometry(shape).door;
    let (x, _) = front_point(shape, dx, 0.0);
    let (_, y) = front_point(shape, 0.0, dy + dh / 2.0);
    Vec3::new(x, y, half_extents(shape).z)
}

/// The cavity of `shape`: x0, y0 (bottom), x1, y1 (top), front z, back z.
fn cavity_box(shape: Shape) -> (f32, f32, f32, f32, f32, f32) {
    let [ox, oy, ow, oh] = geometry(shape).opening;
    let (x0, y1) = front_point(shape, ox, oy);
    let (x1, y0) = front_point(shape, ox + ow, oy + oh);
    let e = half_extents(shape);
    (x0, y0, x1, y1, e.z, -e.z + CAVITY_BACK_WALL)
}

/// Center of the turntable of `shape` in body coordinates, and its radius.
fn turntable_place(shape: Shape) -> (Vec3, f32) {
    let (x0, y0, x1, _, zf, zb) = cavity_box(shape);
    let center = Vec3::new((x0 + x1) / 2.0, y0 + 0.03, (zf + zb) / 2.0);
    let radius = (x1 - x0).min(zf - zb) / 2.0 * 0.85;
    (center, radius)
}

struct Builder {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    /// The flags of the vertices added by [`Builder::corners`] and
    /// [`Builder::vertex`].
    flags: u32,
}

impl Builder {
    /// A quad from its bottom-left corner and its right and up edges, with
    /// the image `uv` upright on it. The normal is `right x up`.
    fn quad(&mut self, bl: Vec3, right: Vec3, up: Vec3, uv: UvRect, emissive: f32) {
        self.corners([bl, bl + right, bl + right + up, bl + up], uv, emissive);
    }

    /// A quad from its corners: bottom left, bottom right, top right and top
    /// left, with the image `uv` upright on it. Neighboring quads pass the
    /// same corner values, so that their shared edges match exactly.
    fn corners(&mut self, [bl, br, tr, tl]: [Vec3; 4], uv: UvRect, emissive: f32) {
        let normal = (br - bl).cross(tl - bl).normalized();
        let base = self.vertices.len() as u32;
        let corners = [
            (bl, [uv.u0, uv.v1]),
            (br, [uv.u1, uv.v1]),
            (tr, [uv.u1, uv.v0]),
            (tl, [uv.u0, uv.v0]),
        ];
        for (p, uv) in corners {
            self.vertices.push(Vertex {
                pos: [p.x, p.y, p.z],
                normal: [normal.x, normal.y, normal.z],
                uv,
                emissive,
                flags: self.flags,
            });
        }
        self.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// A face split into a grid of quads: `us` are the cuts from the left to
    /// the right of its image, `vs` from the bottom to the top, and `at(u, v)`
    /// is the point. The image `uv` spans the whole face. The quad at `skip`
    /// is left out (the opening in the front).
    fn grid(
        &mut self,
        us: &[f32],
        vs: &[f32],
        at: impl Fn(f32, f32) -> Vec3,
        uv: UvRect,
        skip: Option<(usize, usize)>,
    ) {
        let (u_first, u_last) = (us[0], us[us.len() - 1]);
        let (v_first, v_last) = (vs[0], vs[vs.len() - 1]);
        let fx = |u: f32| (u - u_first) / (u_last - u_first);
        // Image fractions grow downward, the cuts upward.
        let fy = |v: f32| (v_last - v) / (v_last - v_first);
        for i in 0..us.len() - 1 {
            for j in 0..vs.len() - 1 {
                if skip == Some((i, j)) {
                    continue;
                }
                let (u0, u1, v0, v1) = (us[i], us[i + 1], vs[j], vs[j + 1]);
                let part = uv.sub(fx(u0), fy(v1), fx(u1), fy(v0));
                self.corners([at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)], part, 0.0);
            }
        }
    }

    fn mark(&self) -> u32 {
        self.indices.len() as u32
    }

    /// Appends a vertex lit by the scene light and returns its index.
    fn vertex(&mut self, p: &RoundPoint) -> u32 {
        let (pos, n) = (p.pos, p.normal);
        self.vertices.push(Vertex {
            pos: [pos.x, pos.y, pos.z],
            normal: [n.x, n.y, n.z],
            uv: p.uv,
            emissive: 0.0,
            flags: self.flags,
        });
        (self.vertices.len() - 1) as u32
    }

    /// A box from its smallest and largest corners, with the images of its
    /// front, back, right, left, top and bottom placed as on the body.
    /// Corners are passed as the same values to every face that meets them.
    fn cuboid(&mut self, lo: Vec3, hi: Vec3, faces: [UvRect; 6]) {
        let [front, back, right, left, top, bottom] = faces;
        let (x0, y0, z0) = (lo.x, lo.y, lo.z);
        let (x1, y1, z1) = (hi.x, hi.y, hi.z);
        let p = Vec3::new;
        let quads = [
            (
                [p(x0, y0, z1), p(x1, y0, z1), p(x1, y1, z1), p(x0, y1, z1)],
                front,
            ),
            (
                [p(x1, y0, z0), p(x0, y0, z0), p(x0, y1, z0), p(x1, y1, z0)],
                back,
            ),
            (
                [p(x1, y0, z1), p(x1, y0, z0), p(x1, y1, z0), p(x1, y1, z1)],
                right,
            ),
            (
                [p(x0, y0, z0), p(x0, y0, z1), p(x0, y1, z1), p(x0, y1, z0)],
                left,
            ),
            (
                [p(x0, y1, z1), p(x1, y1, z1), p(x1, y1, z0), p(x0, y1, z0)],
                top,
            ),
            (
                [p(x0, y0, z0), p(x1, y0, z0), p(x1, y0, z1), p(x0, y0, z1)],
                bottom,
            ),
        ];
        for (corners, uv) in quads {
            self.corners(corners, uv, 0.0);
        }
    }

    /// The band between two rings around the y axis, `upper` above `lower`,
    /// facing out.
    fn band(&mut self, lower: &[RoundPoint], upper: &[RoundPoint]) {
        for i in 0..ROUND_SEGMENTS {
            let base = self.vertices.len() as u32;
            for p in [&lower[i], &lower[i + 1], &upper[i + 1], &upper[i]] {
                self.vertex(p);
            }
            self.indices
                .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    /// Triangles from `center` to every segment of `rim`, facing up (+y,
    /// or outward when the center is above the rim) or down.
    fn fan(&mut self, center: &RoundPoint, rim: &[RoundPoint], up: bool) {
        for i in 0..ROUND_SEGMENTS {
            let c = self.vertex(center);
            let a = self.vertex(&rim[i]);
            let b = self.vertex(&rim[i + 1]);
            self.indices.extend(if up { [c, a, b] } else { [c, b, a] });
        }
    }
}

/// A vertex of a round food.
struct RoundPoint {
    pos: Vec3,
    normal: Vec3,
    uv: [f32; 2],
}

/// A ring of `ROUND_SEGMENTS + 1` points around the y axis at radius `r`
/// and height `y`. Point `i` is at the angle `TAU * i / ROUND_SEGMENTS - PI`
/// from the front (+z) toward the right (+x), so that the seam of a side
/// image is at the back. The last point is the first again (the same
/// position, bit for bit), with the u of the right edge of a side image.
/// `normal(sin, cos)` and `uv(i, pos)` give the rest of each point.
fn ring(
    r: f32,
    y: f32,
    normal: impl Fn(f32, f32) -> Vec3,
    uv: impl Fn(usize, Vec3) -> [f32; 2],
) -> Vec<RoundPoint> {
    (0..=ROUND_SEGMENTS)
        .map(|i| {
            let angle = TAU * (i % ROUND_SEGMENTS) as f32 / ROUND_SEGMENTS as f32 - PI;
            let (s, c) = angle.sin_cos();
            let pos = Vec3::new(r * s, y, r * c);
            RoundPoint {
                pos,
                normal: normal(s, c),
                uv: uv(i, pos),
            }
        })
        .collect()
}

/// Where a point of a disc of radius `r` lies on an image seen from above
/// (image up toward the back, -z) or from below (image up toward the front).
fn disc_uv(uv: UvRect, r: f32, from_above: bool) -> impl Fn(usize, Vec3) -> [f32; 2] {
    move |_, p| {
        let fy = if from_above {
            0.5 + 0.5 * p.z / r
        } else {
            0.5 - 0.5 * p.z / r
        };
        let fx = 0.5 + 0.5 * p.x / r;
        [uv.u0 + (uv.u1 - uv.u0) * fx, uv.v0 + (uv.v1 - uv.v0) * fy]
    }
}

/// Where point `i` of a ring lies on a side image wrapped around, at the
/// fraction `fy` from its bottom edge to its top edge.
fn side_uv(uv: UvRect, fy: f32) -> impl Fn(usize, Vec3) -> [f32; 2] {
    move |i, _| {
        let fx = i as f32 / ROUND_SEGMENTS as f32;
        [uv.u0 + (uv.u1 - uv.u0) * fx, uv.v1 + (uv.v0 - uv.v1) * fy]
    }
}

/// The center of a disc at height `y`.
fn disc_center(y: f32, up: bool, uv: UvRect) -> RoundPoint {
    RoundPoint {
        pos: Vec3::new(0.0, y, 0.0),
        normal: if up { Y } else { Y.scale(-1.0) },
        uv: [(uv.u0 + uv.u1) / 2.0, (uv.v0 + uv.v1) / 2.0],
    }
}

/// Builds every mesh. `uvs[face.index()]` is the atlas cell of each face.
pub fn build(uvs: &[UvRect]) -> Meshes {
    let mut b = Builder {
        vertices: Vec::new(),
        indices: Vec::new(),
        flags: 0,
    };
    let body = Shape::ALL.map(|shape| {
        let start = b.mark();
        body(&mut b, uvs, shape);
        start..b.mark()
    });
    let door = Shape::ALL.map(|shape| {
        let start = b.mark();
        door(&mut b, uvs, shape);
        start..b.mark()
    });
    let start = b.mark();
    turntable(&mut b, uvs[Face::Turntable.index()]);
    let turntable = start..b.mark();
    let food = Food::ALL.map(|kind| {
        let start = b.mark();
        food(&mut b, uvs, kind);
        start..b.mark()
    });
    Meshes {
        vertices: b.vertices,
        indices: b.indices,
        body,
        door,
        turntable,
        food,
    }
}

const X: Vec3 = Vec3::new(1.0, 0.0, 0.0);
const Y: Vec3 = Vec3::new(0.0, 1.0, 0.0);
const Z: Vec3 = Vec3::new(0.0, 0.0, 1.0);

fn body(b: &mut Builder, uvs: &[UvRect], shape: Shape) {
    let uv = |face: Face| uvs[face.index()];
    let g = geometry(shape);
    let e = half_extents(shape);
    // Every face of the box is cut where the opening of the front is, so
    // that neighboring faces share all their edge vertices (no T-junctions,
    // which can leave one-pixel cracks).
    let (x0, y0, x1, y1, zf, zb) = cavity_box(shape);
    let xs = [-e.x, x0, x1, e.x];
    let ys = [-e.y, y0, y1, e.y];
    let back_xs = [e.x, x1, x0, -e.x];
    let (front_zs, back_zs) = ([e.z, -e.z], [-e.z, e.z]);
    // The faces of the box show the body color.
    b.flags = FLAG_TINT;
    // The front, without its middle quad (the opening).
    let front = uv(Face::Front(shape));
    b.grid(&xs, &ys, |x, y| Vec3::new(x, y, e.z), front, Some((1, 1)));
    // The back, seen from behind; the right side, its left edge at the front.
    let back = uv(Face::Back(shape));
    b.grid(&back_xs, &ys, |x, y| Vec3::new(x, y, -e.z), back, None);
    let side = uv(Face::Side(shape));
    b.grid(&front_zs, &ys, |z, y| Vec3::new(e.x, y, z), side, None);
    // The left side, its right edge at the front; the top, its bottom edge at
    // the front; the bottom (seen from below), its top edge at the front.
    let left = uv(Face::Left(shape));
    b.grid(&back_zs, &ys, |z, y| Vec3::new(-e.x, y, z), left, None);
    let top = uv(Face::Top(shape));
    b.grid(&xs, &front_zs, |x, z| Vec3::new(x, e.y, z), top, None);
    let bottom = uv(Face::Bottom(shape));
    b.grid(&xs, &back_zs, |x, z| Vec3::new(x, -e.y, z), bottom, None);
    b.flags = 0;

    // The LED window, unlit, just in front of the panel. The shader lights
    // its segments from the clock mask.
    if let Some([lx, ly, lw, lh]) = g.led {
        let (lx0, ly1) = front_point(shape, lx, ly);
        let (lx1, ly0) = front_point(shape, lx + lw, ly + lh);
        b.flags = FLAG_LED;
        b.quad(
            Vec3::new(lx0, ly0, e.z + LED_OFFSET),
            X.scale(lx1 - lx0),
            Y.scale(ly1 - ly0),
            uv(Face::Led),
            EMIT_LED,
        );
        b.flags = 0;
    }
    for &[cx, cy, r] in g.knobs {
        let (x, y) = front_point(shape, cx, cy);
        knob(b, uvs, Vec3::new(x, y, e.z), r / SVG_PER_UNIT);
    }

    // The cavity, with its faces turned inward. Its front edges are the
    // edges of the opening.
    let glow = uv(Face::Cavity);
    let p = Vec3::new;
    let walls = [
        // Back, floor, ceiling, left and right.
        (
            [p(x0, y0, zb), p(x1, y0, zb), p(x1, y1, zb), p(x0, y1, zb)],
            EMIT_BACK,
        ),
        (
            [p(x0, y0, zf), p(x1, y0, zf), p(x1, y0, zb), p(x0, y0, zb)],
            EMIT_FLOOR,
        ),
        (
            [p(x0, y1, zb), p(x1, y1, zb), p(x1, y1, zf), p(x0, y1, zf)],
            EMIT_CEILING,
        ),
        (
            [p(x0, y0, zf), p(x0, y0, zb), p(x0, y1, zb), p(x0, y1, zf)],
            EMIT_SIDES,
        ),
        (
            [p(x1, y0, zb), p(x1, y0, zf), p(x1, y1, zf), p(x1, y1, zb)],
            EMIT_SIDES,
        ),
    ];
    for (corners, emissive) in walls {
        b.corners(corners, glow, emissive);
    }
}

/// A dial: a short cylinder of radius `r` standing on the front face at
/// `base`, its face toward +z. Lit by the scene light, not tinted.
fn knob(b: &mut Builder, uvs: &[UvRect], base: Vec3, r: f32) {
    let (face, side) = (uvs[Face::Knob.index()], uvs[Face::KnobSide.index()]);
    let side_uv = [(side.u0 + side.u1) / 2.0, (side.v0 + side.v1) / 2.0];
    let front = base + Z.scale(KNOB_DEPTH);
    let n = KNOB_SEGMENTS;
    // The rim: point i at the angle TAU * i / n from +x toward +y.
    let rim: Vec<(f32, f32)> = (0..n)
        .map(|i| (TAU * i as f32 / n as f32).sin_cos())
        .map(|(s, c)| (c, s))
        .collect();
    let mut push = |pos: Vec3, normal: Vec3, uv: [f32; 2]| {
        b.vertices.push(Vertex {
            pos: [pos.x, pos.y, pos.z],
            normal: [normal.x, normal.y, normal.z],
            uv,
            emissive: 0.0,
            flags: 0,
        });
        (b.vertices.len() - 1) as u32
    };
    // The side, facing out.
    let mut side_quads = Vec::new();
    for i in 0..n {
        let (c0, s0) = rim[i];
        let (c1, s1) = rim[(i + 1) % n];
        let out = Vec3::new(c0 + c1, s0 + s1, 0.0).normalized();
        let at = |c: f32, s: f32, z: Vec3| z + Vec3::new(c * r, s * r, 0.0);
        let q = [
            push(at(c0, s0, base), out, side_uv),
            push(at(c1, s1, base), out, side_uv),
            push(at(c1, s1, front), out, side_uv),
            push(at(c0, s0, front), out, side_uv),
        ];
        side_quads.push(q);
    }
    // The face: a fan with the image upright (image up is +y).
    let at = |fu: f32, fv: f32| {
        [
            face.u0 + (face.u1 - face.u0) * fu,
            face.v0 + (face.v1 - face.v0) * fv,
        ]
    };
    let center = push(front, Z, at(0.5, 0.5));
    let ring: Vec<u32> = rim
        .iter()
        .map(|&(c, s)| {
            push(
                front + Vec3::new(c * r, s * r, 0.0),
                Z,
                at(0.5 + 0.5 * c, 0.5 - 0.5 * s),
            )
        })
        .collect();
    for [a, bb, c, d] in side_quads {
        b.indices.extend([a, bb, c, a, c, d]);
    }
    for i in 0..n {
        b.indices.extend([center, ring[i], ring[(i + 1) % n]]);
    }
}

/// The door of `shape` in hinge coordinates: the hinge axis is the y axis,
/// the closed door lies in x 0..width, z 0..thickness, centered on y = 0.
fn door(b: &mut Builder, uvs: &[UvRect], shape: Shape) {
    let uv = |face: Face| uvs[face.index()];
    let [_, _, dw, dh] = geometry(shape).door;
    let (w, h, th) = (dw / SVG_PER_UNIT, dh / SVG_PER_UNIT, DOOR_THICKNESS);
    let hh = h / 2.0;
    let edge = uv(Face::DoorEdge);
    b.quad(
        Vec3::new(0.0, -hh, th),
        X.scale(w),
        Y.scale(h),
        uv(Face::DoorOuter(shape)),
        0.0,
    );
    b.quad(
        Vec3::new(w, -hh, 0.0),
        X.scale(-w),
        Y.scale(h),
        uv(Face::DoorInner(shape)),
        0.0,
    );
    b.quad(Vec3::new(0.0, -hh, 0.0), Z.scale(th), Y.scale(h), edge, 0.0);
    b.quad(Vec3::new(w, -hh, th), Z.scale(-th), Y.scale(h), edge, 0.0);
    b.quad(Vec3::new(0.0, hh, th), X.scale(w), Z.scale(-th), edge, 0.0);
    b.quad(Vec3::new(0.0, -hh, 0.0), X.scale(w), Z.scale(th), edge, 0.0);
}

/// The turntable: a disc of radius 1 around the origin, facing +y.
fn turntable(b: &mut Builder, uv: UvRect) {
    let at = |fu: f32, fv: f32| [uv.u0 + (uv.u1 - uv.u0) * fu, uv.v0 + (uv.v1 - uv.v0) * fv];
    let base = b.vertices.len() as u32;
    let vertex = |pos: [f32; 3], uv: [f32; 2]| Vertex {
        pos,
        normal: [0.0, 1.0, 0.0],
        uv,
        emissive: EMIT_TURNTABLE,
        flags: 0,
    };
    b.vertices.push(vertex([0.0, 0.0, 0.0], at(0.5, 0.5)));
    for i in 0..TURNTABLE_SEGMENTS {
        let (s, c) = (TAU * i as f32 / TURNTABLE_SEGMENTS as f32).sin_cos();
        // Seen from above, image up is -z.
        b.vertices
            .push(vertex([c, 0.0, -s], at(0.5 + 0.5 * c, 0.5 - 0.5 * s)));
    }
    for i in 0..TURNTABLE_SEGMENTS {
        let next = (i + 1) % TURNTABLE_SEGMENTS;
        b.indices.extend([base, base + 1 + i, base + 1 + next]);
    }
}

/// One food, centered on the origin (plan 0005, D-17): the boxed meal and
/// the popcorn bag are boxes, the mug a cylinder with a handle, the bun a
/// flattened half sphere.
fn food(b: &mut Builder, uvs: &[UvRect], food: Food) {
    let uv = |face: Face| uvs[face.index()];
    let half = |[w, h, d]: [f32; 3]| Vec3::new(w, h, d).scale(0.5);
    match food {
        Food::Bento => {
            let (e, side) = (half(BENTO_SIZE), uv(Face::BentoSide));
            let faces = [
                side,
                side,
                side,
                side,
                uv(Face::BentoTop),
                uv(Face::BentoBottom),
            ];
            b.cuboid(e.scale(-1.0), e, faces);
        }
        Food::Popcorn => {
            let (e, edge) = (half(POPCORN_SIZE), uv(Face::PopcornEdge));
            let faces = [
                uv(Face::PopcornFront),
                uv(Face::PopcornBack),
                edge,
                edge,
                edge,
                edge,
            ];
            b.cuboid(e.scale(-1.0), e, faces);
        }
        Food::Mug => mug(b, uvs),
        Food::Bun => bun(b, uvs),
    }
}

fn mug(b: &mut Builder, uvs: &[UvRect]) {
    let uv = |face: Face| uvs[face.index()];
    let (r, hh) = (MUG_RADIUS, MUG_HEIGHT / 2.0);
    let side = uv(Face::MugSide);
    let out = |s: f32, c: f32| Vec3::new(s, 0.0, c);
    b.band(
        &ring(r, -hh, out, side_uv(side, 0.0)),
        &ring(r, hh, out, side_uv(side, 1.0)),
    );
    for (y, up, face) in [(hh, true, Face::MugInside), (-hh, false, Face::MugBottom)] {
        let normal = move |_: f32, _: f32| if up { Y } else { Y.scale(-1.0) };
        let rim = ring(r, y, normal, disc_uv(uv(face), r, up));
        b.fan(&disc_center(y, up, uv(face)), &rim, up);
    }
    // The handle: two arms from inside the cup to a bar on the right. The
    // arms end inside the bar and are a little thinner, so that no faces of
    // the boxes lie on the same plane (no z-fighting).
    let handle = [uv(Face::MugHandle); 6];
    let p = Vec3::new;
    b.cuboid(p(0.23, -0.12, -0.02), p(0.27, 0.12, 0.02), handle);
    for (y0, y1) in [(0.075, 0.115), (-0.115, -0.075)] {
        b.cuboid(p(0.16, y0, -0.018), p(0.25, y1, 0.018), handle);
    }
}

fn bun(b: &mut Builder, uvs: &[UvRect]) {
    let uv = |face: Face| uvs[face.index()];
    let (a, h) = (BUN_RADIUS, BUN_HEIGHT);
    let side = uv(Face::BunSide);
    let cap = a * BUN_SIDE_TOP.cos();
    // Rings of the dome from the base (latitude 0) up to the last one below
    // the top; the normals are those of the ellipsoid.
    let rings: Vec<Vec<RoundPoint>> = (0..BUN_SIDE_RINGS + BUN_TOP_RINGS)
        .map(|j| {
            let lat = if j <= BUN_SIDE_RINGS {
                BUN_SIDE_TOP * j as f32 / BUN_SIDE_RINGS as f32
            } else {
                let k = (j - BUN_SIDE_RINGS) as f32 / BUN_TOP_RINGS as f32;
                BUN_SIDE_TOP + (FRAC_PI_2 - BUN_SIDE_TOP) * k
            };
            let (sl, cl) = lat.sin_cos();
            let normal =
                move |s: f32, c: f32| Vec3::new(cl * s / a, sl / h, cl * c / a).normalized();
            ring(a * cl, -h / 2.0 + h * sl, normal, move |i, p| {
                if j < BUN_SIDE_RINGS {
                    side_uv(side, j as f32 / BUN_SIDE_RINGS as f32)(i, p)
                } else {
                    disc_uv(uv(Face::BunTop), cap, true)(i, p)
                }
            })
        })
        .collect();
    for j in 0..rings.len() - 1 {
        if j + 1 == BUN_SIDE_RINGS {
            // The last band of the side ends on the ring where the top
            // starts: the same positions with the side image's top edge.
            let edge: Vec<RoundPoint> = rings[j + 1]
                .iter()
                .enumerate()
                .map(|(i, p)| RoundPoint {
                    pos: p.pos,
                    normal: p.normal,
                    uv: side_uv(side, 1.0)(i, p.pos),
                })
                .collect();
            b.band(&rings[j], &edge);
        } else {
            b.band(&rings[j], &rings[j + 1]);
        }
    }
    let top = RoundPoint {
        pos: Vec3::new(0.0, h / 2.0, 0.0),
        normal: Y,
        uv: disc_uv(uv(Face::BunTop), cap, true)(0, Vec3::new(0.0, 0.0, 0.0)),
    };
    b.fan(&top, &rings[rings.len() - 1], true);
    let bottom = uv(Face::BunBottom);
    let down = |_: f32, _: f32| Y.scale(-1.0);
    let rim = ring(a, -h / 2.0, down, disc_uv(bottom, a, false));
    b.fan(&disc_center(-h / 2.0, false, bottom), &rim, false);
}

/// The model matrices of one flyer: the body, the door and the turntable.
pub fn matrices(flyer: &FlyerInstance) -> [Mat4; 3] {
    let body = Mat4::translation(flyer.position)
        * flyer.orientation.normalized().to_mat4()
        * Mat4::uniform_scale(flyer.scale);
    // Negative about y swings the free edge toward +z (out of the front).
    let door = body
        * Mat4::translation(hinge(flyer.shape))
        * Quat::rotation_y(-flyer.door_angle).to_mat4();
    let (center, radius) = turntable_place(flyer.shape);
    let turntable = body
        * Mat4::translation(center)
        * Quat::rotation_y(TAU * flyer.turntable_phase).to_mat4()
        * Mat4::uniform_scale(radius);
    [body, door, turntable]
}

/// Bytes of one flyer in the instance buffer: three instances (the body,
/// the door and the turntable), each a model matrix, the LED mask and the
/// body color.
pub const INSTANCE_BYTES: u64 = 3 * (64 + 4 + 4);

/// The body color of `flyer` as the shader unpacks it (`unpack4x8unorm`):
/// red in the lowest byte, then green and blue, and an opaque alpha.
pub fn packed_tint(flyer: &FlyerInstance) -> u32 {
    let [r, g, b] = TINTS[usize::from(flyer.color) % TINTS.len()];
    u32::from_le_bytes([r, g, b, 255])
}

/// Appends the model matrices of `flyer`, column by column, each followed
/// by the lit segments of its LED display (plan 0010, T-06) and its body
/// color (ADR-0033). `clock` is the mask of the local time
/// (`core::clock::led_mask`), shown by the microwaves whose display is the
/// clock. Only the LED window uses the mask and only the faces of the body
/// box use the color; the other instances carry them to keep one layout.
pub fn write_instance(flyer: &FlyerInstance, clock: u32, out: &mut Vec<u8>) {
    let led = flyer.led.mask(clock);
    let tint = packed_tint(flyer);
    for m in matrices(flyer) {
        for column in m.0 {
            for v in column {
                out.extend_from_slice(&v.to_ne_bytes());
            }
        }
        out.extend_from_slice(&led.to_ne_bytes());
        out.extend_from_slice(&tint.to_ne_bytes());
    }
}

/// The order in which to draw the door glass: back to front (the farthest
/// door first), so that the translucent windows blend correctly. Only the
/// microwaves have doors.
pub fn glass_order(flyers: &[FlyerInstance]) -> Vec<usize> {
    let depth = |f: &FlyerInstance| matrices(f)[1].transform(Vec3::new(0.0, 0.0, 0.0))[2];
    let mut order: Vec<usize> = (0..flyers.len())
        .filter(|&i| flyers[i].kind == Kind::Microwave)
        .collect();
    order.sort_by(|&a, &b| depth(&flyers[a]).total_cmp(&depth(&flyers[b])));
    order
}

#[cfg(test)]
mod tests {
    use flying_microwave_core::clock::Led;
    use flying_microwave_core::flight::{
        BODY_SIZE, BOUNDING_RADIUS, Food, Kind, Shape, door_angle,
    };

    use super::*;

    fn unit_uvs() -> Vec<UvRect> {
        vec![
            UvRect {
                u0: 0.0,
                v0: 0.0,
                u1: 1.0,
                v1: 1.0,
            };
            FACE_COUNT
        ]
    }

    fn flyer(door_angle: f32) -> FlyerInstance {
        FlyerInstance {
            position: Vec3::new(0.0, 0.0, 0.0),
            orientation: Quat::rotation_y(0.0),
            scale: 1.0,
            door_angle,
            turntable_phase: 0.0,
            color: 0,
            shape: Shape::Standard,
            kind: Kind::Microwave,
            led: Led::Off,
        }
    }

    fn point(m: &Mat4, v: &Vertex) -> Vec3 {
        let [x, y, z, _] = m.transform(Vec3::new(v.pos[0], v.pos[1], v.pos[2]));
        Vec3::new(x, y, z)
    }

    fn vertices_of<'a>(m: &'a Meshes, range: &Range<u32>) -> impl Iterator<Item = &'a Vertex> {
        m.indices[range.start as usize..range.end as usize]
            .iter()
            .map(|&i| &m.vertices[i as usize])
    }

    #[test]
    fn faces_are_listed_once_in_index_order() {
        let all = Face::all();
        assert_eq!(all.len(), FACE_COUNT);
        for (i, face) in all.iter().enumerate() {
            assert_eq!(face.index(), i, "{face:?}");
        }
    }

    #[test]
    fn body_matches_the_flight_body_size() {
        let e = half_extents(Shape::Standard).scale(2.0);
        assert!((e - BODY_SIZE).length() < 1e-6, "{e:?} != {BODY_SIZE:?}");
    }

    /// The width and height of the viewBox of an SVG document.
    fn view_box(svg: &str) -> (f32, f32) {
        let start = svg.find("viewBox=\"").expect("a viewBox") + 9;
        let end = start + svg[start..].find('"').expect("closing quote");
        let numbers: Vec<f32> = svg[start..end]
            .split(' ')
            .map(|n| n.parse().expect("a number"))
            .collect();
        assert_eq!(numbers[..2], [0.0, 0.0]);
        (numbers[2], numbers[3])
    }

    #[test]
    fn faces_lie_on_their_sheets_without_touching() {
        let all = Face::all();
        for (i, a) in all.iter().enumerate() {
            let img = a.image();
            let [x, y, w, h] = img.rect;
            let (sw, sh) = view_box(img.sheet.svg());
            assert!(x >= 0.0 && y >= 0.0 && x + w <= sw && y + h <= sh, "{a:?}");
            assert!(img.width > 0 && img.height > 0, "{a:?}");
            // Each image keeps the proportions of its rectangle.
            let ratio = (img.width as f32 / img.height as f32) / (w / h);
            assert!((ratio - 1.0).abs() < 0.01, "{a:?}: {ratio}");
            for b in &all[i + 1..] {
                let other = b.image();
                if other.sheet != img.sheet {
                    continue;
                }
                let [ox, oy, ow, oh] = other.rect;
                let apart = x + w < ox || ox + ow < x || y + h < oy || oy + oh < y;
                assert!(apart, "{a:?} and {b:?} touch");
            }
        }
    }

    #[test]
    fn sheets_need_no_fonts_and_load_nothing() {
        // resvg is built without text and image support (crates/app/Cargo.toml).
        for sheet in sheets() {
            let svg = sheet.svg();
            assert!(svg.contains("<svg"), "{sheet:?} is not an SVG");
            for banned in ["<text", "<image", "href", "<script", "<foreignObject"] {
                assert!(!svg.contains(banned), "{banned} in {sheet:?}");
            }
        }
    }

    /// The sheets of the four colors of the standard shape, kept for the
    /// banner and the icon (`scripts/icon/make_art.py`); the product draws
    /// the silver one with the colors of [`TINTS`].
    const COLOR_SVGS: [&str; 4] = [
        include_str!("../../../assets/sprites/microwave-body-silver.svg"),
        include_str!("../../../assets/sprites/microwave-body-graphite.svg"),
        include_str!("../../../assets/sprites/microwave-body-white.svg"),
        include_str!("../../../assets/sprites/microwave-body-mint.svg"),
    ];

    #[test]
    fn color_sheets_differ_only_in_color() {
        let strip = |svg: &str| {
            svg.lines()
                .filter(|l| !l.contains("stop-color") && !l.contains("<!--"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        for svg in &COLOR_SVGS[1..] {
            assert_eq!(strip(svg), strip(COLOR_SVGS[0]));
            assert_ne!(*svg, COLOR_SVGS[0]);
        }
        assert_eq!(BODY_SVGS[0], COLOR_SVGS[0]);
    }

    /// The top and bottom colors of the body gradient of `svg`.
    fn body_stops(svg: &str) -> [[u8; 3]; 2] {
        let start = svg
            .find(r#"<linearGradient id="body""#)
            .expect("a body gradient");
        let end = start + svg[start..].find("</linearGradient>").expect("closed");
        let colors: Vec<[u8; 3]> = svg[start..end]
            .split("stop-color=\"#")
            .skip(1)
            .map(|rest| {
                let hex = |i: usize| u8::from_str_radix(&rest[i..i + 2], 16).expect("hex");
                [hex(0), hex(2), hex(4)]
            })
            .collect();
        [colors[0], colors[1]]
    }

    #[test]
    fn tints_draw_the_gradients_of_the_color_sheets() {
        // Plan 0013, E-8: a tint times the neutral gradient is near the
        // gradient each color had (within 15 of 255 at the top and the
        // bottom).
        assert_eq!(
            body_stops(NEUTRAL_GRADIENT),
            [[255; 3], [NEUTRAL_BOTTOM; 3]]
        );
        let bottom = f32::from(NEUTRAL_BOTTOM) / 255.0;
        for (svg, tint) in COLOR_SVGS.iter().zip(TINTS) {
            let [top_color, bottom_color] = body_stops(svg);
            for k in 0..3 {
                let t = f32::from(tint[k]);
                assert!((t - f32::from(top_color[k])).abs() <= 15.0, "{tint:?}");
                assert!(
                    (t * bottom - f32::from(bottom_color[k])).abs() <= 15.0,
                    "{tint:?}"
                );
            }
        }
        assert_eq!(body_stops(BLACK_GRADIENT), [[0; 3]; 2]);
    }

    #[test]
    fn body_gradient_is_replaced_and_nothing_else() {
        for svg in BODY_SVGS {
            assert_eq!(svg.matches(r#"<linearGradient id="body""#).count(), 1);
            for gradient in [NEUTRAL_GRADIENT, BLACK_GRADIENT] {
                let out = with_body_gradient(svg, gradient).expect("replaced");
                assert_eq!(out.matches(gradient).count(), 1);
                assert_eq!(
                    out.matches("<linearGradient").count(),
                    svg.matches("<linearGradient").count()
                );
                assert_eq!(out.replace(gradient, ""), {
                    let start = svg.find(r#"<linearGradient id="body""#).expect("start");
                    let end = start + svg[start..].find("</linearGradient>").expect("end") + 17;
                    format!("{}{}", &svg[..start], &svg[end..])
                });
            }
        }
        assert!(with_body_gradient("<svg/>", NEUTRAL_GRADIENT).is_err());
    }

    #[test]
    fn shape_sheets_name_their_faces_where_they_are() {
        // The comments of the sheets of the new shapes give each face's size
        // and position, as model.rs places them (assets/sprites/README.md).
        for shape in [Shape::Compact, Shape::Oven, Shape::Dial] {
            let svg = Sheet::Body(shape).svg();
            let mut rects = sheet_rects(shape).to_vec();
            if shape == Shape::Dial {
                rects.extend(knob_rects());
            }
            for [x, y, w, h] in rects {
                let note = format!("{w} x {h} at ({x}, {y})");
                assert!(svg.contains(&note), "{shape:?}: {note}");
            }
        }
    }

    #[test]
    fn every_triangle_faces_its_normal() {
        let m = build(&unit_uvs());
        for tri in m.indices.chunks(3) {
            let p = |i: u32| {
                let v = m.vertices[i as usize].pos;
                Vec3::new(v[0], v[1], v[2])
            };
            let n = m.vertices[tri[0] as usize].normal;
            let face = (p(tri[1]) - p(tri[0])).cross(p(tri[2]) - p(tri[0]));
            assert!(
                face.dot(Vec3::new(n[0], n[1], n[2])) > 0.0,
                "triangle {tri:?}"
            );
        }
    }

    #[test]
    fn body_mesh_has_no_t_junctions() {
        // Review of plan 0005, task 6: a vertex in the middle of another
        // triangle's edge can leave one-pixel cracks when rasterized, which
        // show the background through the body without multisampling.
        let m = build(&unit_uvs());
        for range in &m.body {
            assert_no_t_junctions(&m, range);
        }
    }

    fn assert_no_t_junctions(m: &Meshes, range: &Range<u32>) {
        let tris: Vec<[Vec3; 3]> = m.indices[range.start as usize..range.end as usize]
            .chunks(3)
            .map(|t| {
                t.iter()
                    .map(|&i| {
                        let p = m.vertices[i as usize].pos;
                        Vec3::new(p[0], p[1], p[2])
                    })
                    .collect::<Vec<_>>()
                    .try_into()
                    .expect("three corners")
            })
            .collect();
        let points: Vec<Vec3> = tris.iter().flatten().copied().collect();
        // Corners that meet are the same values, bit for bit.
        for (i, &a) in points.iter().enumerate() {
            for &c in &points[i + 1..] {
                if (a - c).length() < 1e-5 {
                    assert_eq!(a, c, "corners that nearly meet");
                }
            }
        }
        for t in &tris {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let ab = b - a;
                for &p in &points {
                    let s = (p - a).dot(ab) / ab.dot(ab);
                    let off = (a + ab.scale(s) - p).length();
                    let inside = s > 1e-4 && s < 1.0 - 1e-4;
                    assert!(!(inside && off < 1e-5), "{p:?} on the edge {a:?}-{b:?}");
                }
            }
        }
    }

    #[test]
    fn led_segments_light_every_bit_and_match_the_unlit_ones() {
        let segments = led_segments();
        for bit in 0..=clock::PM_BIT {
            assert!(segments.iter().any(|&(_, b)| b == bit), "bit {bit}");
        }
        // The unlit segments of the image are the same rectangles.
        let unlit: Vec<[f32; 4]> = LED_SVG
            .lines()
            .filter(|l| l.contains("opacity=\"0.08\""))
            .map(|l| {
                let attr = |name: &str| {
                    let start = l.find(&format!(" {name}=\"")).expect(name) + name.len() + 3;
                    let end = start + l[start..].find('"').expect("quote");
                    l[start..end].parse::<f32>().expect("a number")
                };
                [attr("x"), attr("y"), attr("width"), attr("height")]
            })
            .collect();
        assert_eq!(unlit.len(), segments.len());
        for (rect, bit) in &segments {
            assert!(
                unlit.contains(rect),
                "bit {bit}: {rect:?} is not in the image"
            );
        }
    }

    #[test]
    fn only_the_led_window_is_marked_for_the_clock() {
        let uvs: Vec<UvRect> = (0..FACE_COUNT)
            .map(|i| UvRect {
                u0: i as f32,
                v0: 0.0,
                u1: i as f32 + 1.0,
                v1: 1.0,
            })
            .collect();
        let m = build(&uvs);
        let led = Face::Led.index() as f32;
        let marked: Vec<&Vertex> = m
            .vertices
            .iter()
            .filter(|v| v.flags & FLAG_LED != 0)
            .collect();
        // One quad per shape with an LED, with the LED image on it.
        let with_led = Shape::ALL
            .iter()
            .filter(|&&s| geometry(s).led.is_some())
            .count();
        assert_eq!(with_led, 3);
        assert_eq!(marked.len(), 4 * with_led);
        for v in marked {
            assert_eq!(v.flags, FLAG_LED);
            assert!((led..=led + 1.0).contains(&v.uv[0]), "{v:?}");
            assert_eq!(v.emissive, EMIT_LED);
        }
    }

    #[test]
    fn only_the_faces_of_the_body_box_take_the_body_color() {
        let uvs: Vec<UvRect> = (0..FACE_COUNT)
            // Cells apart, so that no u is on two cells.
            .map(|i| UvRect {
                u0: 2.0 * i as f32,
                v0: 0.0,
                u1: 2.0 * i as f32 + 1.0,
                v1: 1.0,
            })
            .collect();
        let m = build(&uvs);
        let tinted: Vec<f32> = Face::all()
            .into_iter()
            .filter(|&f| is_tinted(f))
            .map(|f| 2.0 * f.index() as f32)
            .collect();
        assert_eq!(tinted.len(), 6 * Shape::ALL.len());
        for v in &m.vertices {
            let on_box = tinted.iter().any(|&c| (c..=c + 1.0).contains(&v.uv[0]));
            assert_eq!(v.flags & FLAG_TINT != 0, on_box, "{v:?}");
            if on_box {
                assert_eq!((v.flags, v.emissive), (FLAG_TINT, 0.0), "{v:?}");
            }
        }
    }

    #[test]
    fn shader_arrays_hold_every_segment() {
        assert_eq!(led_segments().len(), LED_SEGMENT_COUNT);
        // The arrays and the loop of the shader use these constants.
        let shader = include_str!("mesh.wgsl");
        let count = format!("const LED_SEGMENTS: u32 = {LED_SEGMENT_COUNT}u;");
        assert!(shader.contains(&count), "mesh.wgsl declares {count}");
        let vectors = format!(
            "const LED_BIT_VECTORS: u32 = {}u;",
            LED_SEGMENT_COUNT.div_ceil(4)
        );
        assert!(shader.contains(&vectors), "mesh.wgsl declares {vectors}");
        for used in [
            "array<vec4<f32>, LED_SEGMENTS>",
            "array<vec4<u32>, LED_BIT_VECTORS>",
            "i < LED_SEGMENTS;",
        ] {
            assert!(shader.contains(used), "mesh.wgsl uses {used}");
        }
        assert_eq!(LED_SIZE, [48.0, 22.0]);
    }

    #[test]
    fn meshes_cover_every_index_once() {
        let m = build(&unit_uvs());
        let mut ranges: Vec<Range<u32>> = m.body.to_vec();
        ranges.extend(m.food.iter().cloned());
        ranges.extend(m.door.iter().cloned());
        ranges.push(m.turntable.clone());
        ranges.sort_by_key(|r| r.start);
        let mut next = 0;
        for r in ranges {
            assert_eq!(r.start, next);
            assert!(r.end > r.start);
            next = r.end;
        }
        assert_eq!(next as usize, m.indices.len());
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
    }

    #[test]
    fn body_and_door_meshes_use_the_faces_of_their_shape() {
        let uvs: Vec<UvRect> = (0..FACE_COUNT)
            .map(|i| UvRect {
                u0: i as f32,
                v0: 0.0,
                u1: i as f32 + 1.0,
                v1: 1.0,
            })
            .collect();
        let m = build(&uvs);
        for shape in Shape::ALL {
            let mut own = vec![
                Face::Front(shape),
                Face::Back(shape),
                Face::Side(shape),
                Face::Left(shape),
                Face::Top(shape),
                Face::Bottom(shape),
                Face::Cavity,
            ];
            if geometry(shape).led.is_some() {
                own.push(Face::Led);
            }
            if !geometry(shape).knobs.is_empty() {
                own.extend([Face::Knob, Face::KnobSide]);
            }
            let door = [
                Face::DoorOuter(shape),
                Face::DoorInner(shape),
                Face::DoorEdge,
            ];
            let i = shape_index(shape);
            for (range, faces) in [(&m.body[i], own.as_slice()), (&m.door[i], &door[..])] {
                let cells: Vec<f32> = faces.iter().map(|f| f.index() as f32).collect();
                let mut used = vec![false; cells.len()];
                for v in vertices_of(&m, range) {
                    // Cell i spans u from i to i + 1.
                    let k = cells.iter().position(|&c| (c..=c + 1.0).contains(&v.uv[0]));
                    used[k.unwrap_or_else(|| panic!("{shape:?}: uv {:?}", v.uv))] = true;
                }
                assert!(used.iter().all(|&u| u), "{shape:?}: {faces:?} {used:?}");
            }
        }
    }

    #[test]
    fn shape_and_face_lists_agree() {
        for (i, shape) in Shape::ALL.into_iter().enumerate() {
            assert_eq!(shape_index(shape), i);
            assert_eq!(Sheet::Body(shape).svg(), BODY_SVGS[i]);
            // The LED keeps the proportions of its image.
            if let Some([_, _, w, h]) = geometry(shape).led {
                assert!(
                    (w / h - LED_SIZE[0] / LED_SIZE[1]).abs() < 1e-4,
                    "{shape:?}"
                );
            }
            // The door and the opening lie on the front, the opening within
            // the door.
            let g = geometry(shape);
            let [bw, bh, _] = g.body;
            let [dx, dy, dw, dh] = g.door;
            let [ox, oy, ow, oh] = g.opening;
            assert!(
                dx >= 0.0 && dy >= 0.0 && dx + dw <= bw && dy + dh <= bh,
                "{shape:?}"
            );
            assert!(
                ox > dx && oy > dy && ox + ow < dx + dw && oy + oh < dy + dh,
                "{shape:?}"
            );
        }
    }

    #[test]
    fn whole_microwave_stays_within_the_bounding_radius() {
        // core::flight treats a flyer as gone once a sphere of this radius
        // is outside the view, so no part may reach beyond it (plan 0005,
        // D-12): the door at every angle up to the widest, its thickness
        // and the LED quad included.
        let m = build(&unit_uvs());
        for shape in Shape::ALL {
            let farthest = farthest_point(&m, shape);
            assert!(farthest <= BOUNDING_RADIUS, "{shape:?}: {farthest}");
            if shape == Shape::Standard {
                // The open door reaches near the radius, so the radius is
                // not loose.
                assert!(farthest > 1.6, "{farthest}");
            }
        }
    }

    /// The farthest point of a microwave of `shape` from its center, at
    /// every door angle.
    fn farthest_point(m: &Meshes, shape: Shape) -> f32 {
        let mut farthest = 0.0f32;
        // The widest opening is where core::flight puts it (flap phase 0.5),
        // so the test follows a change of that angle.
        let widest = door_angle(0.5);
        assert!(widest >= door_angle(0.25) && widest > 1.0, "{widest}");
        for step in 0..=70 {
            let mut f = flyer(widest * step as f32 / 70.0);
            f.shape = shape;
            let [body, door, turntable] = matrices(&f);
            let i = shape_index(shape);
            let parts = [
                (body, &m.body[i]),
                (door, &m.door[i]),
                (turntable, &m.turntable),
            ];
            for (matrix, range) in parts {
                for v in vertices_of(m, range) {
                    farthest = farthest.max(point(&matrix, v).length());
                }
            }
        }
        farthest
    }

    #[test]
    fn bounding_radius_scales_with_the_flyer() {
        let m = build(&unit_uvs());
        for shape in Shape::ALL {
            let mut f = flyer(door_angle(0.5));
            f.shape = shape;
            f.scale = 2.5;
            f.orientation = Quat::from_axis_angle(Vec3::new(1.0, 2.0, 3.0).normalized(), 1.0);
            f.position = Vec3::new(3.0, -1.0, -15.0);
            let [_, door, _] = matrices(&f);
            for v in vertices_of(&m, &m.door[shape_index(shape)]) {
                let d = (point(&door, v) - f.position).length();
                assert!(d <= BOUNDING_RADIUS * f.scale, "{shape:?}: {d}");
            }
        }
    }

    #[test]
    fn closed_door_covers_the_front_and_hinge_stays_put() {
        let m = build(&unit_uvs());
        for shape in Shape::ALL {
            let e = half_extents(shape);
            let at = |angle: f32| {
                let mut f = flyer(angle);
                f.shape = shape;
                matrices(&f)[1]
            };
            let closed = at(0.0);
            for v in vertices_of(&m, &m.door[shape_index(shape)]) {
                let p = point(&closed, v);
                // In front of the front face, within its outline.
                assert!(p.z >= e.z - 1e-6 && p.z <= e.z + DOOR_THICKNESS + 1e-6);
                assert!(p.x.abs() <= e.x && p.y.abs() <= e.y, "{shape:?}: {p:?}");
            }
            let open = at(1.0);
            let on_hinge = Vec3::new(0.0, 0.3, 0.0);
            let [a, b] = [closed, open].map(|m| {
                let [x, y, z, _] = m.transform(on_hinge);
                Vec3::new(x, y, z)
            });
            assert!((a - b).length() < 1e-6);
            // Opening swings the free edge out of the front (+z).
            let free = Vec3::new(geometry(shape).door[2] / SVG_PER_UNIT, 0.0, 0.0);
            let [x, _, z, _] = open.transform(free);
            assert!(z > e.z + 0.5 && x < e.x, "{shape:?}: {x}, {z}");
        }
    }

    #[test]
    fn turntable_turns_inside_the_cavity() {
        let m = build(&unit_uvs());
        for shape in Shape::ALL {
            let (x0, y0, x1, y1, zf, zb) = cavity_box(shape);
            for phase in [0.0, 0.3, 0.77] {
                let mut f = flyer(0.0);
                f.shape = shape;
                f.turntable_phase = phase;
                let tt = matrices(&f)[2];
                for v in vertices_of(&m, &m.turntable) {
                    let p = point(&tt, v);
                    assert!((x0..=x1).contains(&p.x), "{shape:?}: {p:?}");
                    assert!((y0..=y1).contains(&p.y), "{shape:?}: {p:?}");
                    assert!((zb..=zf).contains(&p.z), "{shape:?}: {p:?}");
                }
            }
        }
    }

    #[test]
    fn dials_stand_on_the_front_of_the_dial_shape() {
        let uvs: Vec<UvRect> = (0..FACE_COUNT)
            .map(|i| UvRect {
                u0: i as f32,
                v0: 0.0,
                u1: i as f32 + 1.0,
                v1: 1.0,
            })
            .collect();
        let m = build(&uvs);
        let e = half_extents(Shape::Dial);
        let knob = [Face::Knob.index() as f32, Face::KnobSide.index() as f32];
        let points: Vec<Vec3> = vertices_of(&m, &m.body[shape_index(Shape::Dial)])
            .filter(|v| knob.iter().any(|&c| (c..=c + 1.0).contains(&v.uv[0])))
            .map(|v| Vec3::new(v.pos[0], v.pos[1], v.pos[2]))
            .collect();
        assert!(!points.is_empty());
        for p in points {
            assert!(p.z >= e.z - 1e-6 && p.z <= e.z + KNOB_DEPTH + 1e-6, "{p:?}");
            assert!(p.x.abs() <= e.x && p.y.abs() <= e.y, "{p:?}");
        }
    }

    #[test]
    fn lit_brightness_stays_within_the_g3_range() {
        for i in 0..=100 {
            let cos = -1.0 + 2.0 * i as f32 / 100.0;
            let k = AMBIENT + DIFFUSE * (0.5 + 0.5 * cos);
            assert!((0.55 - 1e-6..=1.0 + 1e-6).contains(&k), "{k}");
        }
        assert!((light_dir().length() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn light_params_scale_ambient_and_diffuse_by_the_body_light() {
        assert_eq!(light_params(1.0), [AMBIENT, DIFFUSE]);
        let [ambient, diffuse] = light_params(0.35);
        assert!((ambient - AMBIENT * 0.35).abs() < 1e-6, "{ambient}");
        assert!((diffuse - DIFFUSE * 0.35).abs() < 1e-6, "{diffuse}");
        // The same ratio: a turn changes the brightness by the same share.
        assert!((ambient / diffuse - AMBIENT / DIFFUSE).abs() < 1e-5);
    }

    /// The words of one written instance.
    fn instance_words(f: &FlyerInstance, clock: u32) -> Vec<[u8; 4]> {
        let mut bytes = Vec::new();
        write_instance(f, clock, &mut bytes);
        assert_eq!(bytes.len() as u64, INSTANCE_BYTES);
        let (chunks, rest) = bytes.as_chunks::<4>();
        assert!(rest.is_empty());
        chunks.to_vec()
    }

    #[test]
    fn instance_is_three_matrices_column_by_column_each_with_the_led_and_tint() {
        let mut f = flyer(0.5);
        f.position = Vec3::new(1.0, 2.0, -12.0);
        let words = instance_words(&f, 0);
        // Each of the three instances is a matrix (16 floats), the LED mask
        // and the body color (one u32 each).
        assert_eq!(INSTANCE_BYTES, 3 * (16 + 2) * 4);
        let floats = |at: usize| -> Vec<f32> {
            words[at..at + 4]
                .iter()
                .map(|&b| f32::from_ne_bytes(b))
                .collect()
        };
        // The translation of the body matrix is its fourth column.
        assert_eq!(floats(12), [1.0, 2.0, -12.0, 1.0]);
        let [_, door, turntable] = matrices(&f);
        assert_eq!(floats(18), door.0[0]);
        assert_eq!(floats(36), turntable.0[0]);
    }

    #[test]
    fn each_microwave_carries_its_body_color() {
        for color in 0..BODY_COLORS {
            let mut f = flyer(0.0);
            f.color = color;
            let words = instance_words(&f, 0);
            let [r, g, b] = TINTS[usize::from(color)];
            for at in [17, 35, 53] {
                // unpack4x8unorm reads red from the lowest byte.
                assert_eq!(u32::from_ne_bytes(words[at]).to_le_bytes(), [r, g, b, 255]);
            }
        }
    }

    #[test]
    fn each_microwave_lights_its_own_led() {
        let clock = clock::led_mask(
            Some(clock::LocalTime {
                hour: 10,
                minute: 30,
                second: 0,
            }),
            clock::ClockFormat::H24,
            true,
        );
        let mask = |led: Led| {
            let mut f = flyer(0.0);
            f.led = led;
            let words = instance_words(&f, clock);
            let masks: Vec<u32> = [16, 34, 52]
                .map(|at| u32::from_ne_bytes(words[at]))
                .to_vec();
            assert!(masks.iter().all(|&m| m == masks[0]), "{masks:?}");
            masks[0]
        };
        assert_eq!(mask(Led::Off), 0);
        assert_eq!(mask(Led::Clock), clock);
        assert_eq!(mask(Led::Timer { seconds: 5 }), clock::timer_mask(5));
        assert_eq!(mask(Led::End), clock::END_MASK);
    }

    #[test]
    fn the_shader_takes_the_led_from_the_instance() {
        let shader = include_str!("mesh.wgsl");
        assert!(shader.contains("@location(9) led_mask: u32,"));
        assert!(shader.contains("in.led_mask >> bit"));
        // The body color, on the faces flagged for it (ADR-0033).
        assert!(shader.contains("@location(10) tint: u32,"));
        assert!(shader.contains("texel.rgb + texel.a * in.tint"));
        for (name, value) in [("FLAG_LED", FLAG_LED), ("FLAG_TINT", FLAG_TINT)] {
            assert!(
                shader.contains(&format!("const {name}: u32 = {value}u;")),
                "{name}"
            );
        }
        assert!(!shader.contains("globals.led."), "no LED mask for all");
    }

    #[test]
    fn glass_is_drawn_from_the_farthest_door() {
        let at = |z: f32| {
            let mut f = flyer(0.0);
            f.position = Vec3::new(0.0, 0.0, z);
            f
        };
        let flyers = [at(-12.0), at(-25.0), at(-10.0), at(-18.0)];
        assert_eq!(glass_order(&flyers), vec![1, 3, 0, 2]);
        assert!(glass_order(&[]).is_empty());
    }

    #[test]
    fn food_has_no_glass() {
        // Food has no door (plan 0005, D-17): only the microwaves are in the
        // order, still back to front.
        let at = |z: f32, kind: Kind| {
            let mut f = flyer(0.0);
            f.position = Vec3::new(0.0, 0.0, z);
            f.kind = kind;
            f
        };
        let flyers = [
            at(-12.0, Kind::Microwave),
            at(-30.0, Kind::Food(Food::Mug)),
            at(-25.0, Kind::Microwave),
            at(-5.0, Kind::Food(Food::Bento)),
        ];
        assert_eq!(glass_order(&flyers), vec![2, 0]);
    }

    /// The corners of the triangles of `range`.
    fn points_of(m: &Meshes, range: &Range<u32>) -> Vec<Vec3> {
        vertices_of(m, range)
            .map(|v| Vec3::new(v.pos[0], v.pos[1], v.pos[2]))
            .collect()
    }

    /// The smallest and largest x, y and z of `points`.
    fn bounds(points: &[Vec3]) -> (Vec3, Vec3) {
        let mut lo = Vec3::new(f32::MAX, f32::MAX, f32::MAX);
        let mut hi = Vec3::new(f32::MIN, f32::MIN, f32::MIN);
        for p in points {
            lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
        (lo, hi)
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn food_has_the_sizes_of_d17() {
        // Plan 0005, D-17 (3): width, height and depth in body heights,
        // centered on the origin like the body.
        let m = build(&unit_uvs());
        let sizes = [
            (Food::Bento, [0.55, 0.18, 0.4]),
            (Food::Popcorn, [0.45, 0.6, 0.12]),
            (Food::Bun, [0.5, 0.22, 0.5]),
        ];
        for (food, [w, h, d]) in sizes {
            let (lo, hi) = bounds(&points_of(&m, &m.food[food as usize]));
            for (a, b) in [(lo.x, -w / 2.0), (hi.x, w / 2.0), (lo.y, -h / 2.0)] {
                assert!(near(a, b), "{food:?}: {lo:?} {hi:?}");
            }
            for (a, b) in [(hi.y, h / 2.0), (lo.z, -d / 2.0), (hi.z, d / 2.0)] {
                assert!(near(a, b), "{food:?}: {lo:?} {hi:?}");
            }
        }
        // The mug: diameter 0.36 and height 0.4 around the y axis, with the
        // handle on the right (+x).
        let (lo, hi) = bounds(&points_of(&m, &m.food[Food::Mug as usize]));
        for (a, b) in [
            (lo.x, -0.18),
            (lo.y, -0.2),
            (hi.y, 0.2),
            (lo.z, -0.18),
            (hi.z, 0.18),
        ] {
            assert!(near(a, b), "mug: {lo:?} {hi:?}");
        }
        assert!(hi.x > 0.2 && hi.x < 0.3, "mug handle: {hi:?}");
    }

    #[test]
    fn food_meshes_are_closed() {
        // Every edge is shared with one triangle in the other direction,
        // at the same corner values bit for bit: no cracks, no T-junctions
        // and no hole where the seam of a round side meets itself.
        let m = build(&unit_uvs());
        for food in Food::ALL {
            let range = &m.food[food as usize];
            let key = |i: u32| m.vertices[i as usize].pos.map(f32::to_bits);
            let mut edges: Vec<([u32; 3], [u32; 3])> = Vec::new();
            for t in m.indices[range.start as usize..range.end as usize].chunks(3) {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    edges.push((key(a), key(b)));
                }
            }
            for &(a, b) in &edges {
                assert_ne!(a, b, "{food:?}: an edge of no length");
                let twins = edges.iter().filter(|&&e| e == (b, a)).count();
                let same = edges.iter().filter(|&&e| e == (a, b)).count();
                assert_eq!((twins, same), (1, 1), "{food:?}: {a:?}-{b:?}");
            }
        }
    }

    #[test]
    fn food_meshes_use_their_own_faces() {
        let uvs: Vec<UvRect> = (0..FACE_COUNT)
            .map(|i| UvRect {
                u0: i as f32,
                v0: 0.0,
                u1: i as f32 + 1.0,
                v1: 1.0,
            })
            .collect();
        let m = build(&uvs);
        for food in Food::ALL {
            let own: Vec<f32> = Face::food(food).iter().map(|f| f.index() as f32).collect();
            let mut used = vec![false; own.len()];
            for v in vertices_of(&m, &m.food[food as usize]) {
                let k = own.iter().position(|&c| (c..=c + 1.0).contains(&v.uv[0]));
                let k = k.unwrap_or_else(|| panic!("{food:?}: uv {:?}", v.uv));
                used[k] = true;
                // Food is lit by the scene light and has no clock.
                assert_eq!((v.emissive, v.flags), (0.0, 0), "{food:?}");
            }
            assert!(used.iter().all(|&u| u), "{food:?}: {used:?}");
        }
    }

    #[test]
    fn food_stays_within_the_bounding_radius() {
        // core::flight uses the radius of the microwave for the food too
        // (plan 0005, D-17), so the food stays well inside it.
        let m = build(&unit_uvs());
        for food in Food::ALL {
            for p in points_of(&m, &m.food[food as usize]) {
                assert!(p.length() < BOUNDING_RADIUS / 2.0, "{food:?}: {p:?}");
            }
        }
    }
}

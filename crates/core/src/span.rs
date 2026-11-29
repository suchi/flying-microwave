//! One space over several monitors (plan 0009, D-1, D-4, F-09, F-10).
//!
//! The space is the rectangle that bounds every monitor, in physical pixels.
//! One camera looks at it; each monitor draws the part of the view that
//! falls on it, with an off-center projection, so a flyer that crosses the
//! edge between two monitors goes on in the next one.

use crate::flight;
use crate::monitors::Area;
use crate::space::Mat4;

/// The space over a set of monitors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Space {
    bounds: Area,
    /// Tangent of the view angle per physical pixel, set by the primary
    /// monitor so that a flyer looks as large as on its own monitor.
    tan_per_pixel: f32,
    /// Area of the union of the monitors over the area of the primary one.
    count_factor: f32,
}

impl Space {
    /// The space over `monitors`, sized by the monitor at `primary`.
    ///
    /// Returns `None` when `primary` is not in `monitors` or the primary
    /// monitor has no area.
    pub fn new(monitors: &[Area], primary: usize) -> Option<Space> {
        let main = monitors.get(primary)?;
        if main.width == 0 || main.height == 0 {
            return None;
        }
        let left = monitors.iter().map(|m| i64::from(m.x)).min()?;
        let top = monitors.iter().map(|m| i64::from(m.y)).min()?;
        let right = monitors.iter().map(right_edge).max()?;
        let bottom = monitors.iter().map(bottom_edge).max()?;
        let bounds = Area {
            x: i32::try_from(left).ok()?,
            y: i32::try_from(top).ok()?,
            width: u32::try_from(right - left).ok()?,
            height: u32::try_from(bottom - top).ok()?,
        };
        let main_area = f64::from(main.width) * f64::from(main.height);
        Some(Space {
            bounds,
            tan_per_pixel: (flight::FOV_Y_DEG.to_radians() / 2.0).tan()
                / (main.height as f32 / 2.0),
            count_factor: (union_area(monitors) as f64 / main_area) as f32,
        })
    }

    /// The rectangle that bounds every monitor.
    pub fn bounds(&self) -> Area {
        self.bounds
    }

    /// Half the width and half the height of the whole view at depth 1, for
    /// [`flight::World::with_view`].
    pub fn half_tan(&self) -> (f32, f32) {
        (
            self.tan_per_pixel * self.bounds.width as f32 / 2.0,
            self.tan_per_pixel * self.bounds.height as f32 / 2.0,
        )
    }

    /// `count` scaled by the area of the monitors (plan 0009, D-1): the
    /// count is per primary monitor, and the gaps between monitors and
    /// monitors that show the same place count once.
    pub fn scaled(&self, count: u32) -> u32 {
        (f64::from(count) * f64::from(self.count_factor)).round() as u32
    }

    /// The projection of the part of the view that falls on `monitor`.
    pub fn projection(&self, monitor: Area) -> Mat4 {
        // Edges of the monitor in pixels from the center of the space; y
        // grows downward on the desktop and upward in the view.
        let center_x = f64::from(self.bounds.x) + f64::from(self.bounds.width) / 2.0;
        let center_y = f64::from(self.bounds.y) + f64::from(self.bounds.height) / 2.0;
        let scale = f64::from(flight::NEAR * self.tan_per_pixel);
        let at = |pixels: f64| (pixels * scale) as f32;
        Mat4::frustum(
            at(f64::from(monitor.x) - center_x),
            at(right_edge(&monitor) as f64 - center_x),
            at(center_y - bottom_edge(&monitor) as f64),
            at(center_y - f64::from(monitor.y)),
            flight::NEAR,
            flight::FAR,
        )
    }
}

/// The monitor areas for [`Space::new`] and the position of the primary
/// one among them, from the area of each animated window and whether it is
/// on the primary monitor. Without the primary monitor among them (it is
/// not known, or its window could not be made), the first one sizes the
/// space.
pub fn layout(monitors: &[(Area, bool)]) -> (Vec<Area>, usize) {
    let areas = monitors.iter().map(|(area, _)| *area).collect();
    let primary = monitors
        .iter()
        .position(|(_, primary)| *primary)
        .unwrap_or(0);
    (areas, primary)
}

fn right_edge(m: &Area) -> i64 {
    i64::from(m.x) + i64::from(m.width)
}

fn bottom_edge(m: &Area) -> i64 {
    i64::from(m.y) + i64::from(m.height)
}

/// Area in pixels covered by at least one of `monitors`.
fn union_area(monitors: &[Area]) -> i64 {
    let mut xs: Vec<i64> = monitors
        .iter()
        .flat_map(|m| [i64::from(m.x), right_edge(m)])
        .collect();
    let mut ys: Vec<i64> = monitors
        .iter()
        .flat_map(|m| [i64::from(m.y), bottom_edge(m)])
        .collect();
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    let mut total = 0;
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            let covered = monitors.iter().any(|m| {
                i64::from(m.x) <= x[0]
                    && x[1] <= right_edge(m)
                    && i64::from(m.y) <= y[0]
                    && y[1] <= bottom_edge(m)
            });
            if covered {
                total += (x[1] - x[0]) * (y[1] - y[0]);
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::Vec3;

    const EPS: f32 = 1e-4;

    fn area(x: i32, y: i32, width: u32, height: u32) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    fn ndc(m: &Mat4, p: Vec3) -> Vec3 {
        let [x, y, z, w] = m.transform(p);
        Vec3::new(x / w, y / w, z / w)
    }

    fn assert_same_matrix(a: &Mat4, b: &Mat4) {
        for (ca, cb) in a.0.iter().zip(b.0.iter()) {
            for (x, y) in ca.iter().zip(cb.iter()) {
                assert!((x - y).abs() < EPS, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn there_is_no_space_without_the_primary_monitor() {
        assert_eq!(Space::new(&[], 0), None);
        assert_eq!(Space::new(&[area(0, 0, 1920, 1080)], 1), None);
        assert_eq!(Space::new(&[area(0, 0, 0, 1080)], 0), None);
    }

    #[test]
    fn one_monitor_is_the_view_of_its_own() {
        let m = area(0, 0, 1920, 1080);
        let space = Space::new(&[m], 0).expect("space");
        assert_eq!(space.bounds(), m);
        assert_eq!(space.scaled(14), 14);
        assert_same_matrix(&space.projection(m), &flight::projection(1920.0 / 1080.0));
        let tan_y = (flight::FOV_Y_DEG.to_radians() / 2.0).tan();
        let (hx, hy) = space.half_tan();
        assert!((hy - tan_y).abs() < EPS && (hx - tan_y * 1920.0 / 1080.0).abs() < EPS);
    }

    #[test]
    fn monitors_side_by_side_double_the_width_and_the_count() {
        let left = area(0, 0, 1920, 1080);
        let right = area(1920, 0, 1920, 1080);
        let space = Space::new(&[left, right], 0).expect("space");
        assert_eq!(space.bounds(), area(0, 0, 3840, 1080));
        assert_eq!(space.scaled(14), 28);
        let tan_y = (flight::FOV_Y_DEG.to_radians() / 2.0).tan();
        let (hx, hy) = space.half_tan();
        assert!((hy - tan_y).abs() < EPS);
        assert!((hx - 2.0 * tan_y * 1920.0 / 1080.0).abs() < EPS);
    }

    #[test]
    fn the_edge_between_two_monitors_is_the_same_place_on_both() {
        let left = area(0, 0, 1920, 1080);
        let right = area(1920, 0, 1920, 1080);
        let space = Space::new(&[left, right], 0).expect("space");
        // The center of the space at some depth: the right edge of the left
        // monitor and the left edge of the right one.
        let p = Vec3::new(0.0, 0.3, -20.0);
        let on_left = ndc(&space.projection(left), p);
        let on_right = ndc(&space.projection(right), p);
        assert!((on_left.x - 1.0).abs() < EPS, "{on_left:?}");
        assert!((on_right.x + 1.0).abs() < EPS, "{on_right:?}");
        assert!((on_left.y - on_right.y).abs() < EPS);
    }

    #[test]
    fn monitors_stacked_keep_the_size_of_a_flyer() {
        let top = area(0, 0, 1920, 1080);
        let bottom = area(0, 1080, 1920, 1080);
        let space = Space::new(&[top, bottom], 0).expect("space");
        let tan_y = (flight::FOV_Y_DEG.to_radians() / 2.0).tan();
        let (_, hy) = space.half_tan();
        assert!((hy - 2.0 * tan_y).abs() < EPS);
        // A segment at the center of the top monitor has the same size on
        // screen as on a monitor of its own.
        let own = flight::projection(1920.0 / 1080.0);
        let width = |m: &Mat4, center: Vec3| {
            ndc(m, center + Vec3::new(0.5, 0.0, 0.0)).x
                - ndc(m, center - Vec3::new(0.5, 0.0, 0.0)).x
        };
        let d = 20.0;
        let top_center = Vec3::new(0.0, d * tan_y, -d);
        let on_top = width(&space.projection(top), top_center);
        let alone = width(&own, Vec3::new(0.0, 0.0, -d));
        assert!((on_top - alone).abs() < EPS, "{on_top} {alone}");
    }

    #[test]
    fn the_count_follows_the_area_of_the_monitors() {
        let primary = area(0, 0, 1920, 1080);
        // A smaller second monitor.
        let small = Space::new(&[primary, area(1920, 0, 1280, 1024)], 0).expect("space");
        let factor = (1920.0 * 1080.0 + 1280.0 * 1024.0) / (1920.0 * 1080.0);
        assert_eq!(small.scaled(14), (14.0_f32 * factor).round() as u32);
        // A gap between monitors of different heights does not count.
        let offset = Space::new(&[primary, area(1920, 500, 1920, 1080)], 0).expect("space");
        assert_eq!(offset.bounds(), area(0, 0, 3840, 1580));
        assert_eq!(offset.scaled(14), 28);
        // A monitor that shows the same place counts once.
        let mirrored = Space::new(&[primary, primary], 0).expect("space");
        assert_eq!(mirrored.scaled(14), 14);
        // Overlapping monitors count their union.
        let half = Space::new(&[primary, area(960, 0, 1920, 1080)], 0).expect("space");
        assert_eq!(half.scaled(14), 21);
        assert_eq!(half.scaled(0), 0);
    }

    #[test]
    fn the_primary_monitor_need_not_be_first_or_at_the_origin() {
        let left = area(-1280, 0, 1280, 1024);
        let primary = area(0, 0, 1920, 1080);
        let space = Space::new(&[left, primary], 1).expect("space");
        assert_eq!(space.bounds(), area(-1280, 0, 3200, 1080));
        let tan_y = (flight::FOV_Y_DEG.to_radians() / 2.0).tan();
        let (_, hy) = space.half_tan();
        assert!((hy - tan_y).abs() < EPS);
    }

    #[test]
    fn the_edge_between_stacked_monitors_is_the_same_place_on_both() {
        let top = area(0, 0, 1920, 1080);
        let bottom = area(0, 1080, 1920, 1080);
        let space = Space::new(&[top, bottom], 0).expect("space");
        let p = Vec3::new(0.4, 0.0, -20.0);
        let on_top = ndc(&space.projection(top), p);
        let on_bottom = ndc(&space.projection(bottom), p);
        assert!((on_top.y + 1.0).abs() < EPS, "{on_top:?}");
        assert!((on_bottom.y - 1.0).abs() < EPS, "{on_bottom:?}");
        assert!((on_top.x - on_bottom.x).abs() < EPS);
    }

    #[test]
    fn the_layout_lists_the_monitors_and_finds_the_primary_one() {
        let a = area(-1280, 0, 1280, 1024);
        let b = area(0, 0, 1920, 1080);
        assert_eq!(layout(&[(a, false), (b, true)]), (vec![a, b], 1));
        assert_eq!(layout(&[(b, true), (a, false)]), (vec![b, a], 0));
        // Without the primary monitor among them, the first one sizes the space.
        assert_eq!(layout(&[(a, false), (b, false)]), (vec![a, b], 0));
        assert_eq!(layout(&[]), (vec![], 0));
    }
}

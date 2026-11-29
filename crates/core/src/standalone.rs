//! Decisions of the standalone app (ADR-0012, plan 0009: F-01, F-03, F-04,
//! D-3) that do not depend on the platform: where the window opens, what a
//! key does and when the cursor shows.

use std::time::Duration;

use crate::monitors::Area;

/// The size the window opens with (F-01), when it fits the work area.
pub const WINDOW_SIZE: (u32, u32) = (1280, 720);

/// How long the cursor shows in fullscreen after the mouse moved (F-04).
pub const CURSOR_SHOWN: Duration = Duration::from_secs(3);

/// The window or the fullscreen view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Windowed,
    Fullscreen,
}

/// The keys the app acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    F11,
    Escape,
    /// `S`: opens the settings (D-3).
    S,
    Other,
}

/// What a key asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    None,
    ToFullscreen,
    ToWindowed,
    /// Opens the settings; in fullscreen the view goes back to the window
    /// first, so that the settings are not hidden behind it.
    OpenSettings {
        leave_fullscreen: bool,
    },
}

/// The window the app opens with: [`WINDOW_SIZE`] in the middle of `work`
/// (the work area of the primary monitor), made smaller with the same
/// aspect when it does not fit.
pub fn initial_window(work: Area) -> Area {
    let (w, h) = (u64::from(WINDOW_SIZE.0), u64::from(WINDOW_SIZE.1));
    let (avail_w, avail_h) = (u64::from(work.width), u64::from(work.height));
    // Integer arithmetic, so that a size that fits exactly is not rounded off.
    let (width, height) = if avail_w >= w && avail_h >= h {
        (w, h)
    } else if avail_w * h <= avail_h * w {
        (avail_w, avail_w * h / w)
    } else {
        (avail_h * w / h, avail_h)
    };
    // `width` and `height` are at most the work area, so they fit in u32
    // and the offsets in i64.
    let x = i64::from(work.x) + (avail_w - width) as i64 / 2;
    let y = i64::from(work.y) + (avail_h - height) as i64 / 2;
    Area {
        x: i32::try_from(x).unwrap_or(work.x),
        y: i32::try_from(y).unwrap_or(work.y),
        width: width as u32,
        height: height as u32,
    }
}

/// What `key` does in `view`; `settings_open` tells whether the settings
/// the app started are still open.
pub fn action(view: View, key: Key, settings_open: bool) -> Action {
    match (key, view) {
        (Key::F11, View::Windowed) => Action::ToFullscreen,
        (Key::F11, View::Fullscreen) | (Key::Escape, View::Fullscreen) => Action::ToWindowed,
        (Key::S, _) if !settings_open => Action::OpenSettings {
            leave_fullscreen: view == View::Fullscreen,
        },
        _ => Action::None,
    }
}

/// When the cursor shows (F-04): always in the window, and in fullscreen
/// only for [`CURSOR_SHOWN`] after the mouse moved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cursor {
    moved_at: Option<Duration>,
}

impl Cursor {
    /// The mouse moved at `now` (time since a fixed start).
    pub fn moved(&mut self, now: Duration) {
        self.moved_at = Some(now);
    }

    /// Whether the cursor shows at `now` in `view`.
    pub fn visible(&self, now: Duration, view: View) -> bool {
        match view {
            View::Windowed => true,
            View::Fullscreen => self
                .moved_at
                .is_some_and(|at| now.saturating_sub(at) < CURSOR_SHOWN),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: i32, y: i32, width: u32, height: u32) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn the_window_opens_in_the_middle_of_the_work_area() {
        assert_eq!(
            initial_window(area(0, 0, 1920, 1040)),
            area(320, 160, 1280, 720)
        );
        // A primary monitor that is not at the origin.
        assert_eq!(
            initial_window(area(-1920, 100, 1920, 1040)),
            area(-1600, 260, 1280, 720)
        );
    }

    #[test]
    fn a_small_work_area_gets_a_smaller_window_of_the_same_aspect() {
        // 1024 / 1280 = 0.8 is smaller than 700 / 720.
        assert_eq!(
            initial_window(area(0, 0, 1024, 700)),
            area(0, 62, 1024, 576)
        );
        // The height decides: 540 / 720 = 0.75.
        assert_eq!(
            initial_window(area(0, 0, 1920, 540)),
            area(480, 0, 960, 540)
        );
    }

    #[test]
    fn f11_switches_the_view() {
        assert_eq!(
            action(View::Windowed, Key::F11, false),
            Action::ToFullscreen
        );
        assert_eq!(
            action(View::Fullscreen, Key::F11, false),
            Action::ToWindowed
        );
    }

    #[test]
    fn escape_only_leaves_fullscreen() {
        assert_eq!(
            action(View::Fullscreen, Key::Escape, false),
            Action::ToWindowed
        );
        assert_eq!(action(View::Windowed, Key::Escape, false), Action::None);
    }

    #[test]
    fn s_opens_the_settings_once() {
        assert_eq!(
            action(View::Windowed, Key::S, false),
            Action::OpenSettings {
                leave_fullscreen: false
            }
        );
        assert_eq!(
            action(View::Fullscreen, Key::S, false),
            Action::OpenSettings {
                leave_fullscreen: true
            }
        );
        assert_eq!(action(View::Windowed, Key::S, true), Action::None);
        assert_eq!(action(View::Fullscreen, Key::S, true), Action::None);
    }

    #[test]
    fn other_keys_do_nothing() {
        assert_eq!(action(View::Windowed, Key::Other, false), Action::None);
        assert_eq!(action(View::Fullscreen, Key::Other, false), Action::None);
    }

    #[test]
    fn the_cursor_always_shows_in_the_window() {
        let cursor = Cursor::default();
        assert!(cursor.visible(Duration::from_secs(100), View::Windowed));
    }

    #[test]
    fn the_cursor_shows_in_fullscreen_only_after_a_move() {
        let mut cursor = Cursor::default();
        let t = Duration::from_secs(10);
        assert!(!cursor.visible(t, View::Fullscreen));
        cursor.moved(t);
        assert!(cursor.visible(t, View::Fullscreen));
        assert!(cursor.visible(
            t + CURSOR_SHOWN - Duration::from_millis(1),
            View::Fullscreen
        ));
        assert!(!cursor.visible(t + CURSOR_SHOWN, View::Fullscreen));
    }
}

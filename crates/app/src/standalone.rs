//! `--window`, `--fullscreen` and `.exe` without arguments: the standalone
//! app (ADR-0032, which keeps the modes of ADR-0012; plan 0009, task 4).
//!
//! One window shows the flying microwaves with the settings of the settings
//! file (F-06); nothing is written to it. Input does not end the app;
//! closing the window does (F-05). F11 switches between the window and
//! fullscreen, Esc leaves fullscreen and S opens the settings (F-03, D-3);
//! the decisions are in `core::standalone`. In fullscreen the display stays
//! on and the cursor hides until the mouse moves (F-04). Whether the
//! screensaver is kept from starting too is not known yet (see
//! `win::keep_display_on`).

use std::process::{Child, Command};
use std::sync::Arc;
use std::time::{Duration, Instant};

use flying_microwave_core::config::Config;
use flying_microwave_core::flight::World;
use flying_microwave_core::pacing::{FramePacer, Pace};
use flying_microwave_core::sky;
use flying_microwave_core::standalone::{self as decide, Action, Cursor, Key, View};
use flying_microwave_core::theme;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as WinitKey, NamedKey};
use winit::window::{Fullscreen, Window, WindowId};

use crate::diag;
use crate::gpu_limit::{self, AfterRun};
use crate::log::log;
use crate::render::{self, Frame, Gpu, Target};
use crate::saver::{aspect_of, retry_delay, seed};
use crate::storage::Startup;
use crate::win;

/// Same limit as `/s` and `/p`.
const GPU_INIT_TIMEOUT: Duration = Duration::from_secs(15);
/// How often the settings started with S are checked for having closed.
const SETTINGS_CHECK_INTERVAL: Duration = Duration::from_millis(500);
/// How often the cursor visibility is decided again in fullscreen.
const CURSOR_CHECK_INTERVAL: Duration = Duration::from_millis(250);

const EXIT_OK: i32 = 0;
const EXIT_EVENT_LOOP_FAILED: i32 = 1;
/// The window or the GPU could not be set up (F-07).
const EXIT_INIT_FAILED: i32 = 4;
/// Same code as `/s` and `/p` use for a GPU initialization that does not finish.
const EXIT_GPU_INIT_TIMEOUT: u32 = 6;

// UI text is English (AGENTS.md, language rules).
const GPU_FAILED: &str = "Flying Microwave could not start the graphics on this computer.";
const GPU_TIMED_OUT: &str =
    "Flying Microwave could not start the graphics in time on this computer.";

struct StandaloneApp {
    started: Instant,
    config: Config,
    /// The view to open with: `--fullscreen` starts in fullscreen.
    start_fullscreen: bool,
    window: Option<Arc<Window>>,
    world: Option<World>,
    aspect: f32,
    pacer: Option<FramePacer>,
    gpu: Option<Gpu>,
    target: Option<Target>,
    view: View,
    cursor: Cursor,
    cursor_shown: bool,
    /// The settings started with S, while they are open.
    settings: Option<Child>,
    next_settings_check: Option<Instant>,
    last_frame: Option<Instant>,
    retry_at: Option<Instant>,
    frames: u64,
    stats: diag::FrameStats,
    exiting: bool,
    exit_code: i32,
}

/// Runs the standalone app and returns the process exit code.
pub fn run(fullscreen: bool) -> i32 {
    let startup = Startup::load();
    log!("{}", startup.summary());
    for note in &startup.loaded.notes {
        log!("config: {note}");
    }
    let config = startup.loaded.config;
    log!("settings: {config:?}");
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(e) => {
            log!("standalone: EventLoop::new failed: {e}");
            return EXIT_EVENT_LOOP_FAILED;
        }
    };
    let mut app = StandaloneApp {
        started: Instant::now(),
        config,
        start_fullscreen: fullscreen,
        window: None,
        world: None,
        aspect: 1.0,
        pacer: None,
        gpu: None,
        target: None,
        view: View::Windowed,
        cursor: Cursor::default(),
        cursor_shown: true,
        settings: None,
        next_settings_check: None,
        last_frame: None,
        retry_at: None,
        frames: 0,
        stats: diag::FrameStats::default(),
        exiting: false,
        exit_code: EXIT_OK,
    };
    if let Err(e) = event_loop.run_app(&mut app) {
        log!("standalone: event loop returned an error: {e}");
        return EXIT_EVENT_LOOP_FAILED;
    }
    log!("standalone ended: {} frames", app.frames);
    app.exit_code
}

impl StandaloneApp {
    fn finish(&mut self, event_loop: &ActiveEventLoop, code: i32, reason: &str) {
        if self.exiting {
            return;
        }
        self.exiting = true;
        self.exit_code = code;
        log!("standalone exit: {reason} (exit code {code})");
        event_loop.exit();
    }

    /// Creates the window, the simulation and the GPU resources.
    fn setup(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let (width, height) = decide::WINDOW_SIZE;
        // Hidden until it is placed: the size of the title bar and the
        // borders is known only once the window exists (review R-3).
        let attributes = Window::default_attributes()
            .with_title("Flying Microwave")
            .with_visible(false)
            .with_inner_size(PhysicalSize::new(width, height));
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|e| format!("create_window failed: {e}"))?,
        );
        let work = event_loop
            .primary_monitor()
            .as_ref()
            .and_then(win::monitor_work_area);
        if let Some(work) = work {
            // Onto the primary monitor first: moving there from a monitor
            // with another scale resizes the window (WM_DPICHANGED), so the
            // frame is measured where the window stays (review RR-1).
            window.set_outer_position(PhysicalPosition::new(work.x, work.y));
            let (outer, inner) = (window.outer_size(), window.inner_size());
            let frame = (
                outer.width.saturating_sub(inner.width),
                outer.height.saturating_sub(inner.height),
            );
            let place = decide::initial_window(work, frame);
            log!("standalone: work area {work:?}, frame {frame:?}, window {place:?}");
            let _ = window.request_inner_size(PhysicalSize::new(place.inner.0, place.inner.1));
            window.set_outer_position(PhysicalPosition::new(place.x, place.y));
        } else {
            log!("standalone: work area unknown, window {width}x{height}");
        }
        window.set_visible(true);
        let inner = window.inner_size();
        let aspect = aspect_of(inner);
        let world = World::new(
            seed(0),
            aspect,
            self.config.sim_params(),
            self.config.flight.style,
        );
        self.pacer = Some(self.new_pacer(&window));
        let watchdog = render::Watchdog::start_with_message(
            GPU_INIT_TIMEOUT,
            EXIT_GPU_INIT_TIMEOUT,
            GPU_TIMED_OUT,
        );
        let result = render::guarded("GPU initialization", || {
            let instance = render::create_instance();
            let surface = render::create_surface(&instance, &window)?;
            let gpu = render::request_gpu(&instance, &surface)?;
            let target = Target::new(&gpu, surface, inner)?;
            Ok((gpu, target))
        });
        if gpu_limit::after_run(watchdog.disarm()) == AfterRun::WaitForExit {
            // As in the settings (plan 0005, D-1 (3)): the timer thread is
            // showing its message and ends the process; going on would
            // draw behind that message, and returning would take it away.
            log!("standalone: waiting for the GPU initialization limit to end the process");
            loop {
                std::thread::park();
            }
        }
        let (gpu, target) = result?;
        self.window = Some(window);
        self.world = Some(world);
        self.aspect = aspect;
        self.gpu = Some(gpu);
        self.target = Some(target);
        if self.start_fullscreen {
            self.set_view(View::Fullscreen);
        }
        Ok(())
    }

    fn new_pacer(&self, window: &Window) -> FramePacer {
        let refresh = window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz());
        let pacer = FramePacer::new(self.config.display.max_fps.value(), refresh);
        log!("standalone: frame rate limited {}", pacer.limits());
        pacer
    }

    /// Switches between the window and fullscreen (F-03, F-04).
    fn set_view(&mut self, view: View) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        if view == self.view {
            return;
        }
        self.view = view;
        match view {
            View::Fullscreen => {
                // Borderless on the monitor the window is on (ADR-0032).
                window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                win::keep_display_on(true);
            }
            View::Windowed => {
                window.set_fullscreen(None);
                win::keep_display_on(false);
            }
        }
        log!("standalone: view {view:?}");
        self.update_cursor();
    }

    fn update_cursor(&mut self) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let shown = self.cursor.visible(self.started.elapsed(), self.view);
        if shown != self.cursor_shown {
            self.cursor_shown = shown;
            window.set_cursor_visible(shown);
        }
    }

    fn on_key(&mut self, key: Key) {
        match decide::action(self.view, key, self.settings.is_some()) {
            Action::None => {}
            Action::ToFullscreen => self.set_view(View::Fullscreen),
            Action::ToWindowed => self.set_view(View::Windowed),
            Action::OpenSettings { leave_fullscreen } => {
                if leave_fullscreen {
                    self.set_view(View::Windowed);
                }
                self.open_settings();
            }
        }
    }

    /// D-3: the settings dialog of this executable, as another process.
    fn open_settings(&mut self) {
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(e) => {
                log!("standalone: the executable path is unknown: {e}");
                return;
            }
        };
        match Command::new(&exe).arg("--settings").spawn() {
            Ok(child) => {
                log!("standalone: settings opened (process {})", child.id());
                self.settings = Some(child);
                self.next_settings_check = Some(Instant::now() + SETTINGS_CHECK_INTERVAL);
            }
            Err(e) => log!("standalone: the settings could not be opened: {e}"),
        }
    }

    /// When the settings closed, reads the settings file again and applies it.
    fn check_settings(&mut self, now: Instant) {
        let Some(child) = self.settings.as_mut() else {
            return;
        };
        if self.next_settings_check.is_some_and(|at| at > now) {
            return;
        }
        self.next_settings_check = Some(now + SETTINGS_CHECK_INTERVAL);
        match child.try_wait() {
            Ok(None) => {}
            Ok(Some(status)) => {
                log!("standalone: settings closed ({status})");
                self.settings = None;
                self.next_settings_check = None;
                self.reload_settings();
            }
            Err(e) => {
                log!("standalone: the settings process could not be checked: {e}");
                self.settings = None;
                self.next_settings_check = None;
            }
        }
    }

    fn reload_settings(&mut self) {
        let startup = Startup::load();
        log!("{}", startup.summary());
        for note in &startup.loaded.notes {
            log!("config: {note}");
        }
        self.config = startup.loaded.config;
        log!("settings: {:?}", self.config);
        if let Some(window) = self.window.clone() {
            self.pacer = Some(self.new_pacer(&window));
        }
        self.world = Some(World::new(
            seed(0),
            self.aspect,
            self.config.sim_params(),
            self.config.flight.style,
        ));
        self.last_frame = None;
        self.retry_at = None;
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn redraw(&mut self) {
        let (time, date) = win::local_now();
        let local = Some(time);
        let clock_mask = theme::clock_mask(
            local,
            Some(date),
            self.config.clock.format,
            self.config.clock.enabled,
            self.config.theme.seasonal,
        );
        let background = sky::background_rgb(local, self.config.background.time_of_day);
        let body_light = sky::body_light(local, self.config.background.time_of_day);
        let (Some(window), Some(world), Some(gpu), Some(target)) = (
            self.window.as_ref(),
            self.world.as_mut(),
            self.gpu.as_ref(),
            self.target.as_mut(),
        ) else {
            return;
        };
        let now = Instant::now();
        // display.max_fps: skip this frame and draw at the given time.
        if let Some(pacer) = self.pacer.as_mut()
            && let Pace::WaitUntil(at) = pacer.poll(now - self.started)
        {
            self.retry_at = Some(self.started + at);
            return;
        }
        world.set_date(Some(date));
        world.set_time(local);
        if let Some(last) = self.last_frame {
            world.advance(now - last);
        }
        self.last_frame = Some(now);
        let signal_wait = match &self.pacer {
            Some(pacer) => pacer.frame_period(),
            None => FramePacer::new(self.config.display.max_fps.value(), None).frame_period(),
        };
        let attempts = self.stats.attempted();
        let frame = target.draw(
            gpu,
            &world.instances(),
            clock_mask,
            background,
            body_light * world.light(),
            signal_wait,
        );
        if let Some(took) = target
            .timings()
            .acquire
            .filter(|&took| self.stats.slow_acquire(took))
        {
            log!(
                "standalone: surface texture took {:.0} ms (draw attempt #{attempts})",
                diag::ms(took)
            );
        }
        match frame {
            Frame::Presented => {
                self.frames += 1;
                if self.frames == 1 {
                    log!("standalone: first frame presented");
                }
                window.request_redraw();
            }
            Frame::Skipped(skip) => self.retry_at = Some(now + retry_delay(skip)),
        }
    }
}

/// The key of a winit key press, for `core::standalone::action`.
fn key_of(key: &WinitKey) -> Key {
    match key {
        WinitKey::Named(NamedKey::F11) => Key::F11,
        WinitKey::Named(NamedKey::Escape) => Key::Escape,
        WinitKey::Character(c) if c.eq_ignore_ascii_case("s") => Key::S,
        _ => Key::Other,
    }
}

impl ApplicationHandler for StandaloneApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() || self.exiting {
            return;
        }
        match self.setup(event_loop) {
            Ok(()) => {
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            Err(e) => {
                log!("standalone: setup failed: {e}");
                win::error_box(GPU_FAILED, "Flying Microwave");
                self.finish(event_loop, EXIT_INIT_FAILED, "setup failed");
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            // F-05: only closing the window ends the app.
            WindowEvent::CloseRequested => self.finish(event_loop, EXIT_OK, "window closed"),
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::Resized(size) => {
                if let (Some(target), Some(gpu)) = (self.target.as_mut(), self.gpu.as_ref()) {
                    target.resize(gpu, size);
                }
                // Same rule as `/s` and `/p`: a new world when the aspect changes.
                let aspect = aspect_of(size);
                if size.height > 0 && (aspect - self.aspect).abs() > 1e-3 {
                    self.world = Some(World::new(
                        seed(0),
                        aspect,
                        self.config.sim_params(),
                        self.config.flight.style,
                    ));
                    self.aspect = aspect;
                    self.last_frame = None;
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                self.on_key(key_of(&event.logical_key));
            }
            WindowEvent::CursorMoved { .. } => {
                self.cursor.moved(self.started.elapsed());
                self.update_cursor();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.exiting {
            return;
        }
        let now = Instant::now();
        self.check_settings(now);
        self.update_cursor();
        let mut wake: Option<Instant> = self.next_settings_check;
        if self.view == View::Fullscreen && self.cursor_shown {
            let at = now + CURSOR_CHECK_INTERVAL;
            wake = Some(wake.map_or(at, |w| w.min(at)));
        }
        if let Some(at) = self.retry_at {
            if at <= now {
                self.retry_at = None;
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            } else {
                wake = Some(wake.map_or(at, |w| w.min(at)));
            }
        }
        event_loop.set_control_flow(match wake {
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        win::keep_display_on(false);
        // Why (ADR-0029): as in `/s` and `/p`, the OS takes these back when
        // the process ends.
        std::mem::forget(self.target.take());
        std::mem::forget(self.gpu.take());
        std::mem::forget(self.window.take());
        log!("standalone cleanup: surface, GPU and window left to the process exit");
    }
}

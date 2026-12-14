//! Single-window software presentation. Windows does not need to load an OpenGL
//! driver to browse archives. Repaints follow input, egui timers or worker events.
use crate::Rove;
use egui::{Context, ViewportBuilder, ViewportId};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use std::{
    error::Error,
    num::NonZeroU32,
    rc::Rc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, OwnedDisplayHandle},
    window::{Window, WindowId},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Desktop {
    screen: Option<Screen>,
    display: softbuffer::Context<OwnedDisplayHandle>,
    context: Context,
    next_paint: Option<Instant>,
    error: Option<Box<dyn Error>>,
}

struct Screen {
    surface: softbuffer::Surface<OwnedDisplayHandle, Rc<Window>>,
    input: egui_winit::State,
    window: Rc<Window>,
    renderer: EguiSoftwareRender,
    app: Rove,
    first: bool,
    last_paint: Option<Instant>,
}

impl Screen {
    fn create(desktop: &Desktop, events: &ActiveEventLoop) -> Result<Self> {
        let context = &desktop.context;
        let viewport = ViewportBuilder::default()
            .with_title("Rove  •  Archive manager")
            .with_inner_size([1000., 690.])
            .with_min_inner_size([820., 555.])
            .with_drag_and_drop(true)
            .with_icon(crate::icon())
            .with_visible(false);
        let window = Rc::new(egui_winit::create_window(context, events, &viewport)?);
        let surface = softbuffer::Surface::new(&desktop.display, window.clone())?;
        let input = egui_winit::State::new(
            context.clone(),
            ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            window.theme(),
            None,
        );
        context.set_theme(match window.theme() {
            Some(winit::window::Theme::Light) => egui::Theme::Light,
            _ => egui::Theme::Dark,
        });
        Ok(Self {
            surface,
            input,
            window,
            app: Rove::new(context),
            renderer: EguiSoftwareRender::new(ColorFieldOrder::Bgra).with_caching(false),
            first: true,
            last_paint: None,
        })
    }

    fn paint(&mut self, context: &Context) -> Result<()> {
        let size = self.window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            // Minimized. The next resize will schedule a full repaint.
            return Ok(());
        };
        self.last_paint = Some(Instant::now());
        let mut raw = self.input.take_egui_input(&self.window);
        egui_winit::update_viewport_info(
            raw.viewports.entry(ViewportId::ROOT).or_default(),
            context,
            &self.window,
            self.first,
        );
        let output = context.run_ui(raw, |ui| self.app.update(ui));
        self.input
            .handle_platform_output(&self.window, output.platform_output);
        let shapes = context.tessellate(output.shapes, output.pixels_per_point);
        self.surface.resize(width, height)?;
        let mut pixels = self.surface.buffer_mut()?;
        pixels.fill(0);
        self.renderer.render(
            &mut BufferMutRef::new(
                bytemuck::cast_slice_mut(&mut pixels),
                width.get() as usize,
                height.get() as usize,
            ),
            &shapes,
            &output.textures_delta,
            output.pixels_per_point,
        );
        self.window.pre_present_notify();
        pixels.present()?;
        if self.first {
            self.first = false;
            self.window.set_visible(true);
        }
        Ok(())
    }
}

impl Desktop {
    fn stop(&mut self, events: &ActiveEventLoop) {
        if let Some(screen) = &mut self.screen
            && let Some(worker) = &screen.app.worker
        {
            // Keep the process alive even if the window is minimized until the
            // worker has closed handles and discarded any temporary files.
            screen.app.closing = true;
            worker.cancel();
        } else {
            events.exit();
        }
    }
}

impl ApplicationHandler<Instant> for Desktop {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        match Screen::create(self, events) {
            Ok(mut screen) => {
                if let Err(error) = screen.paint(&self.context) {
                    self.error = Some(error);
                }
                self.screen = Some(screen);
                if self.error.is_some() {
                    self.stop(events);
                }
            }
            Err(error) => {
                self.error = Some(error);
                events.exit();
            }
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, when: Instant) {
        self.next_paint = Some(self.next_paint.map_or(when, |prev| prev.min(when)));
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        if id != screen.window.id() {
            return;
        }
        match event {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => self.stop(events),
            WindowEvent::RedrawRequested if !screen.app.closing => {
                self.next_paint = None;
                if let Err(error) = screen.paint(&self.context) {
                    self.error = Some(error);
                    self.stop(events);
                }
            }
            _ => {
                if screen.input.on_window_event(&screen.window, &event).repaint {
                    screen.window.request_redraw();
                }
            }
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        let now = Instant::now();
        if screen.app.closing {
            if screen.app.worker.as_ref().and_then(|w| w.take()).is_some()
                || screen.app.worker.is_none()
            {
                events.exit();
            } else {
                events.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(100)));
            }
            return;
        }
        // No GPU swap interval. Keep continuous animation from monopolizing a
        // core, but let native input events request immediate feedback.
        let Some(mut next) = self.next_paint else {
            events.set_control_flow(ControlFlow::Wait);
            return;
        };
        if let Some(last) = screen.last_paint {
            next = next.max(
                last + Duration::from_millis(if screen.app.worker.is_some() { 33 } else { 16 }),
            );
        }
        if next <= now {
            self.next_paint = None;
            screen.window.request_redraw();
            events.set_control_flow(ControlFlow::Wait);
        } else {
            events.set_control_flow(ControlFlow::WaitUntil(next));
        }
    }
}

pub fn run() -> Result<()> {
    let events = EventLoop::<Instant>::with_user_event().build()?;
    let context = Context::default();
    let proxy = events.create_proxy();
    context.set_request_repaint_callback(move |request| {
        if let Some(when) = Instant::now().checked_add(request.delay) {
            let _ = proxy.send_event(when);
        }
    });
    let mut desktop = Desktop {
        screen: None,
        display: softbuffer::Context::new(events.owned_display_handle())?,
        context,
        next_paint: None,
        error: None,
    };
    events.run_app(&mut desktop)?;
    match desktop.error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

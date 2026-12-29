//! The window: winit for the window itself, OpenGL through glutin, egui on top. After the
//! runner of Mochi (GPL-3.0), which goes back to Maia by yappologistic.
//!
//! Nothing is drawn unless something asked for it, and then only the part that changed
//! (`damage.rs`), where the system can tell which picture a buffer still holds.

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui_glow::glow::{self, HasContext as _};
use glutin::context::NotCurrentGlContext as _;
use glutin::display::{GetGlDisplay as _, GlDisplay as _};
use glutin::prelude::GlSurface as _;
use glutin::surface::{Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface};
use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::raw_window_handle::{HasDisplayHandle as _, HasWindowHandle as _, RawDisplayHandle};
use winit::window::{Window, WindowId};

use crate::app::App;
use crate::damage::Damage;
use crate::glass;

#[cfg(target_os = "linux")]
const APP_ID: &str = "io.github.bardiat94.Lyrivo";

type Fault = Box<dyn std::error::Error>;
type Start = Box<dyn FnOnce(&egui::Context) -> App>;

pub fn run(size: [f32; 2], start: impl FnOnce(&egui::Context) -> App + 'static) -> Result<(), Fault> {
    let events = EventLoop::<Duration>::with_user_event().build()?;
    let mut r = Runner {
        size,
        start: Some(Box::new(start)),
        proxy: events.create_proxy(),
        ctx: egui::Context::default(),
        parts: None,
        repaint_at: None,
        covered: false,
        fault: None,
    };
    events.run_app(&mut r)?;
    r.fault.map_or(Ok(()), Err)
}

/// The order is the order things are dropped in: the surface and the context have to go
/// before the window they draw into.
struct Parts {
    app: App,
    painter: egui_glow::Painter,
    input: egui_winit::State,
    viewport: egui::ViewportInfo,
    damage: Damage,
    /// On Wayland the compositor says when to draw; waiting in the swap would freeze a
    /// window that is out of sight.
    wayland: bool,
    shown: bool,
    gl: Arc<glow::Context>,
    surface: Surface<WindowSurface>,
    context: glutin::context::PossiblyCurrentContext,
    window: Window,
}

struct Runner {
    size: [f32; 2],
    start: Option<Start>,
    proxy: EventLoopProxy<Duration>,
    ctx: egui::Context,
    parts: Option<Parts>,
    repaint_at: Option<Instant>,
    /// Nobody can see the window: nothing is drawn.
    covered: bool,
    fault: Option<Fault>,
}

/// The icon for X11 and Windows. Wayland and macOS take it from how the app is installed.
fn icon() -> Option<winit::window::Icon> {
    let img = image::load_from_memory(include_bytes!("../assets/icon/64.png")).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    winit::window::Icon::from_rgba(img.into_raw(), w, h).ok()
}

fn attributes(size: [f32; 2]) -> winit::window::WindowAttributes {
    let a = Window::default_attributes()
        .with_title("Lyrivo")
        .with_window_icon(icon())
        .with_inner_size(winit::dpi::LogicalSize::new(size[0], size[1]))
        .with_min_inner_size(winit::dpi::LogicalSize::new(760.0, 480.0))
        // macOS keeps its frame for the three buttons; the page is drawn under it.
        .with_decorations(cfg!(target_os = "macos"))
        // Linux shows the window with its first picture in it.
        .with_visible(!cfg!(target_os = "linux"));
    #[cfg(target_os = "linux")]
    let a = {
        use winit::platform::{wayland, x11};
        #[cfg(not(feature = "demo"))]
        let id = APP_ID.to_owned();
        #[cfg(feature = "demo")]
        let id = std::env::var("LYRIVO_APP_ID").unwrap_or(APP_ID.to_owned());
        let a = wayland::WindowAttributesExtWayland::with_name(a, id.as_str(), "lyrivo");
        x11::WindowAttributesExtX11::with_name(a, id.as_str(), "lyrivo")
    };
    #[cfg(target_os = "macos")]
    let a = {
        use winit::platform::macos::WindowAttributesExtMacOS as _;
        a.with_titlebar_transparent(true).with_title_hidden(true).with_fullsize_content_view(true)
    };
    a
}

impl Parts {
    fn paint(&mut self, plan: &crate::damage::Plan, size: [u32; 2], ppp: f32, tex: &mut egui::TexturesDelta) {
        let runs = self.damage.runs(plan);
        let [r, g, b] = crate::theme::rgb(self.app.look.crust);
        for (id, parts) in tex.set.drain() {
            for part in parts {
                self.painter.set_texture(id, &part);
            }
        }
        unsafe {
            match plan.draw.map(|d| pixels(d, size, ppp)) {
                Some([x, y, w, h]) => {
                    self.gl.enable(glow::SCISSOR_TEST);
                    self.gl.scissor(x, y, w, h);
                }
                None => self.gl.disable(glow::SCISSOR_TEST),
            }
            self.gl.clear_color(r, g, b, 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT);
        }
        for (same, shapes) in &runs {
            glass::same_below(*same);
            self.painter.paint_primitives(size, ppp, shapes);
        }
        for id in tex.free.drain() {
            self.painter.free_texture(id);
        }
    }

    /// Tells the compositor what is new, so that it does not put the whole window
    /// together again either.
    fn show(&self, new: Option<egui::Rect>, size: [u32; 2], ppp: f32) -> Result<(), glutin::error::Error> {
        #[cfg(target_os = "linux")]
        if let (Some(new), Surface::Egl(s), glutin::context::PossiblyCurrentContext::Egl(c)) = (new, &self.surface, &self.context) {
            let [x, y, w, h] = pixels(new, size, ppp);
            // An empty list would mean the whole window.
            return s.swap_buffers_with_damage(c, &[glutin::surface::Rect::new(x, y, w.max(1), h.max(1))]);
        }
        let _ = (new, size, ppp);
        self.surface.swap_buffers(&self.context)
    }
}

/// Left, bottom, width and height in the graphics card's pixels.
fn pixels(r: egui::Rect, [w, h]: [u32; 2], ppp: f32) -> [i32; 4] {
    if !r.is_positive() {
        return [0; 4];
    }
    let at = |v: f32, most: u32| ((v * ppp).round() as i32).clamp(0, most as i32);
    let (x0, x1, y0, y1) = (at(r.left(), w), at(r.right(), w), at(r.top(), h), at(r.bottom(), h));
    [x0, h as i32 - y1, x1 - x0, y1 - y0]
}

impl Runner {
    fn open(&mut self, el: &ActiveEventLoop) -> Result<Parts, Fault> {
        #[allow(unused_mut)]
        let mut attrs = attributes(self.size);
        #[cfg(target_os = "linux")]
        {
            // The click that started the app lets its window come forward.
            use winit::platform::startup_notify::{
                EventLoopExtStartupNotify as _, WindowAttributesExtStartupNotify as _, reset_activation_token_env,
            };
            if let Some(t) = el.read_token_from_env() {
                attrs = attrs.with_activation_token(t);
            }
            reset_activation_token_env();
        }
        let template = glutin::config::ConfigTemplateBuilder::new()
            .prefer_hardware_accelerated(None)
            .with_depth_size(0)
            .with_stencil_size(0)
            .with_transparency(false);
        let (window, config) = glutin_winit::DisplayBuilder::new()
            .with_preference(glutin_winit::ApiPreference::FallbackEgl)
            .with_window_attributes(Some(attrs.clone()))
            // glutin's own function, which has no way to say no.
            .build(el, template, |mut all| all.next().expect("no usable OpenGL configuration"))?;
        let display = config.display();
        let raw = window.as_ref().and_then(|w| w.window_handle().ok()).map(|h| h.as_raw());
        let full = glutin::context::ContextAttributesBuilder::new().build(raw);
        let gles = glutin::context::ContextAttributesBuilder::new()
            .with_context_api(glutin::context::ContextApi::Gles(None))
            .build(raw);
        let context = unsafe { display.create_context(&config, &full).or_else(|_| display.create_context(&config, &gles)) }?;
        let window = match window {
            Some(w) => w,
            None => glutin_winit::finalize_window(el, attrs, &config)?,
        };
        let (w, h) = whole(window.inner_size());
        let surface = SurfaceAttributesBuilder::<WindowSurface>::new().build(window.window_handle()?.as_raw(), w, h);
        let surface = unsafe { display.create_window_surface(&config, &surface) }?;
        let context = context.make_current(&surface)?;
        let wayland = window.display_handle().is_ok_and(|h| matches!(h.as_raw(), RawDisplayHandle::Wayland(_)));
        let wait = if wayland { SwapInterval::DontWait } else { SwapInterval::Wait(NonZeroU32::MIN) };
        if let Err(e) = surface.set_swap_interval(&context, wait) {
            log::warn!("swap interval: {e}");
        }
        let gl = Arc::new(unsafe { glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s)) });

        let painter = egui_glow::Painter::new(gl.clone(), "", None, false)?;
        let scale = window.scale_factor() as f32;
        let most = painter.max_texture_side();
        let input =
            egui_winit::State::new(self.ctx.clone(), egui::ViewportId::ROOT, el, Some(scale), el.system_theme(), Some(most));
        let proxy = self.proxy.clone();
        self.ctx.set_request_repaint_callback(move |info| {
            let _ = proxy.send_event(info.delay);
        });
        let mut viewport = egui::ViewportInfo::default();
        egui_winit::update_viewport_info(&mut viewport, &self.ctx, &window, true);
        let start = self.start.take().ok_or("the window was opened twice")?;
        let app = start(&self.ctx);
        window.request_redraw();
        Ok(Parts { app, painter, input, viewport, damage: Damage::default(), wayland, shown: false, gl, surface, context, window })
    }

    fn draw(&mut self, el: &ActiveEventLoop) {
        let Some(p) = self.parts.as_mut() else { return };
        if self.covered && p.shown {
            return;
        }
        let begun = Instant::now();
        egui_winit::update_viewport_info(&mut p.viewport, &self.ctx, &p.window, false);
        let mut input = p.input.take_egui_input(&p.window);
        input.viewports.insert(egui::ViewportId::ROOT, p.viewport.clone());
        let mut out = self.ctx.run_ui(input, |ui| p.app.frame(ui));
        for (_, v) in out.viewport_output {
            egui_winit::process_viewport_commands(&self.ctx, &mut p.viewport, v.commands, &p.window, &mut Default::default());
        }
        let close = p.viewport.events.iter().any(|e| matches!(e, egui::ViewportEvent::Close)) || p.app.quit;
        p.viewport.events.clear();
        p.input.handle_platform_output(&p.window, out.platform_output);

        let size: [u32; 2] = p.window.inner_size().into();
        let ppp = out.pixels_per_point;
        let shapes = self.ctx.tessellate(out.shapes, ppp);
        // macOS and Windows never know the age: there everything is drawn each time.
        let age = if p.shown { p.surface.buffer_age() } else { 0 };
        let plan = p.damage.plan(shapes, &out.textures_delta, size, ppp, age);
        p.paint(&plan, size, ppp, &mut out.textures_delta);
        #[cfg(feature = "demo")]
        if p.app.demo.check {
            let part = p.painter.read_screen_rgba(size);
            let whole = crate::damage::Plan { draw: None, new: None, same_below: vec![false; plan.same_below.len()] };
            p.paint(&whole, size, ppp, &mut Default::default());
            p.app.demo.compare(&part, &p.painter.read_screen_rgba(size), plan.draw.is_some());
        }
        #[cfg(feature = "demo")]
        if p.app.demo.flat_out() {
            // The same picture again and again, so that the card runs at its full clock.
            const ROUNDS: u32 = 200;
            let whole = crate::damage::Plan { draw: None, new: None, same_below: vec![false; plan.same_below.len()] };
            let mut t = Instant::now();
            for k in 0..ROUNDS + 40 {
                if k == 40 {
                    unsafe { p.gl.finish() };
                    t = Instant::now();
                }
                p.paint(&whole, size, ppp, &mut Default::default());
                unsafe { p.gl.flush() };
            }
            unsafe { p.gl.finish() };
            println!("{:.2} ms for one whole picture of {}x{}", t.elapsed().as_secs_f64() * 1000.0 / ROUNDS as f64, size[0], size[1]);
            p.app.quit = true;
            self.redraw_soon();
            return;
        }
        p.app.painted(&p.painter, size, begun);
        if p.wayland {
            p.window.pre_present_notify();
        }
        if let Err(e) = p.show(plan.new, size, ppp) {
            log::warn!("not shown: {e}");
        }
        if !p.shown {
            p.window.set_visible(true);
            p.shown = true;
        }
        if close {
            self.close(el);
        }
    }

    fn close(&mut self, el: &ActiveEventLoop) {
        if let Some(mut p) = self.parts.take() {
            p.window.set_visible(false);
            p.app.close();
            p.painter.destroy();
            drop(p);
        }
        el.exit();
    }

    fn wait(&self, el: &ActiveEventLoop) {
        if self.repaint_at.is_none() {
            crate::memory::idle();
        }
        el.set_control_flow(self.repaint_at.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn redraw_soon(&self) {
        if let Some(p) = &self.parts {
            p.window.request_redraw();
        }
    }
}

fn whole(s: winit::dpi::PhysicalSize<u32>) -> (NonZeroU32, NonZeroU32) {
    (NonZeroU32::new(s.width).unwrap_or(NonZeroU32::MIN), NonZeroU32::new(s.height).unwrap_or(NonZeroU32::MIN))
}

impl ApplicationHandler<Duration> for Runner {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.parts.is_some() {
            return;
        }
        match self.open(el) {
            Ok(p) => self.parts = Some(p),
            Err(e) => {
                self.fault = Some(e);
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match &event {
            WindowEvent::CloseRequested => return self.close(el),
            WindowEvent::RedrawRequested => {
                self.repaint_at = None;
                self.draw(el);
                return self.wait(el);
            }
            WindowEvent::Occluded(covered) => {
                self.covered = *covered;
                self.redraw_soon();
            }
            _ => {}
        }
        let Some(p) = self.parts.as_mut() else { return };
        if let WindowEvent::Resized(s) = event {
            let (w, h) = whole(s);
            p.surface.resize(&p.context, w, h);
            p.window.request_redraw();
        }
        if p.input.on_window_event(&p.window, &event).repaint {
            p.window.request_redraw();
        }
    }

    /// egui, or another thread through it, wants a new picture after this long.
    fn user_event(&mut self, el: &ActiveEventLoop, after: Duration) {
        if after.is_zero() {
            self.redraw_soon();
        } else if let Some(t) = Instant::now().checked_add(after) {
            self.repaint_at = Some(self.repaint_at.map_or(t, |c| c.min(t)));
            self.wait(el);
        }
    }

    fn new_events(&mut self, el: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause {
            self.repaint_at = None;
            self.redraw_soon();
            self.wait(el);
        }
    }

    /// Quit in the menu of macOS ends the program without asking the window.
    fn exiting(&mut self, el: &ActiveEventLoop) {
        self.close(el);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_window_has_an_icon() {
        assert!(super::icon().is_some());
    }
}

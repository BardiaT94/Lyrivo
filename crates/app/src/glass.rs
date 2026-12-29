//! The glass, drawn on the graphics card inside egui's own frame.
//!
//! Two jobs. [`Room`] draws the window's background with the side and the page on it in one
//! go: each pixel is worked out once, from the small soft picture `light.rs` made.
//! [`Pane`] is a panel that floats over things that move (the bar, later menus and the
//! lyrics sheet): it takes what is drawn so far under it, blurs that at an eighth of the
//! size, and draws itself over it.
//!
//! Where the card can't (OpenGL before 3.0), [`works`] says so and the app draws plain
//! panels, as it does with the glass off.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use egui::{Color32, Rect, Shape};
use egui_glow::glow::{self, HasContext as _};
use lyrivo_core::light::{BOOST, SIDE};

use crate::theme::rgb;

static BROKEN: AtomicBool = AtomicBool::new(false);

pub fn works() -> bool {
    !BROKEN.load(Relaxed)
}

/// Whether what lies under the glass drawn next is as it was in the last picture: then the
/// blur made for that one is used again. Set while painting, on the window's thread.
static SAME_BELOW: AtomicBool = AtomicBool::new(false);

pub fn same_below(same: bool) {
    SAME_BELOW.store(same, Relaxed);
}

/// A shape that stays the same one until what it shows changes, for `damage.rs` to see.
pub struct Kept<T>(Option<(T, Rect, Shape)>);

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Kept(None)
    }
}

impl<T: PartialEq + Clone> Kept<T> {
    pub fn shape(&mut self, screen: Rect, now: T, make: impl FnOnce(Rect, T) -> Shape) -> Shape {
        match &self.0 {
            Some((old, area, shape)) if *old == now && *area == screen => shape.clone(),
            _ => {
                let shape = make(screen, now.clone());
                self.0 = Some((now, screen, shape.clone()));
                shape
            }
        }
    }
}

/// The small picture the background is made from.
#[derive(Clone)]
pub struct Baked {
    /// Different for every picture: the card gets each one once.
    pub id: u64,
    /// `light::over`.
    pub pixels: Arc<Vec<[f32; 3]>>,
}

impl PartialEq for Baked {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// One panel: where, how round, and `cover` of its own color over what is behind.
#[derive(Clone, Copy, PartialEq)]
pub struct Plate {
    pub rect: Rect,
    pub radius: f32,
    pub color: Color32,
    pub cover: f32,
}

/// The fine line around a panel and the light along its top edge.
#[derive(Clone, Copy, PartialEq)]
pub struct Rim {
    pub color: Color32,
    pub ring: f32,
    pub shine: f32,
}

#[derive(Clone, PartialEq)]
pub struct Room {
    pub from: Baked,
    pub to: Baked,
    /// 0 shows `from`, 1 shows `to`.
    pub at: f32,
    pub side: Plate,
    pub page: Plate,
    pub rim: Rim,
}

#[derive(Clone, PartialEq)]
pub struct Pane {
    /// Panels drawn in the same frame need different slots.
    pub slot: usize,
    pub plate: Plate,
    pub rim: Rim,
    /// In points.
    pub blur: f32,
    pub dark: bool,
    /// See `Look::limit`.
    pub limit: f32,
    /// How dark the shadow under it is.
    pub shadow: f32,
}

impl Pane {
    /// All it draws on and all it blurs, in points: the shadow goes 46 below.
    fn reach(&self) -> Rect {
        self.plate.rect.expand((self.blur * 2.0).max(46.0))
    }
}

const SLOTS: usize = 3;

pub fn room(screen: Rect, r: Room) -> Shape {
    call(screen, move |gpu, gl, info, _| gpu.room(gl, info, &r))
}

pub fn pane(screen: Rect, p: Pane) -> Shape {
    call(p.reach().intersect(screen), move |gpu, gl, info, target| gpu.pane(gl, info, target, &p))
}

static GPU: Mutex<Option<Gpu>> = Mutex::new(None);

/// The window goes, and what was made on the card for it with it. Windows only hides it.
#[cfg(not(windows))]
pub fn forget() {
    *GPU.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn call(
    area: Rect,
    f: impl Fn(&mut Gpu, &glow::Context, &egui::PaintCallbackInfo, Option<glow::Framebuffer>) + Send + Sync + 'static,
) -> Shape {
    let run = move |info: egui::PaintCallbackInfo, painter: &egui_glow::Painter| {
        if !works() {
            return;
        }
        let gl = painter.gl();
        let mut gpu = GPU.lock().unwrap_or_else(|e| e.into_inner());
        if gpu.is_none() {
            match Gpu::new(gl) {
                Ok(g) => *gpu = Some(g),
                Err(e) => {
                    log::warn!("no glass: {e}");
                    BROKEN.store(true, Relaxed);
                    return;
                }
            }
        }
        if let Some(gpu) = gpu.as_mut() {
            f(gpu, gl, &info, painter.intermediate_fbo());
        }
    };
    Shape::Callback(egui::PaintCallback { rect: area, callback: Arc::new(egui_glow::CallbackFn::new(run)) })
}

struct Program {
    id: glow::Program,
    names: std::collections::HashMap<&'static str, glow::UniformLocation>,
}

impl Program {
    fn new(gl: &glow::Context, head: &str, vert: &str, frag: &str, uniforms: &[&'static str]) -> Result<Program, String> {
        unsafe {
            let id = gl.create_program()?;
            for (kind, body) in [(glow::VERTEX_SHADER, vert), (glow::FRAGMENT_SHADER, frag)] {
                let s = gl.create_shader(kind)?;
                gl.shader_source(s, &format!("{head}{body}"));
                gl.compile_shader(s);
                if !gl.get_shader_compile_status(s) {
                    return Err(gl.get_shader_info_log(s));
                }
                gl.attach_shader(id, s);
                gl.delete_shader(s);
            }
            gl.link_program(id);
            if !gl.get_program_link_status(id) {
                return Err(gl.get_program_info_log(id));
            }
            let names = uniforms.iter().filter_map(|n| Some((*n, gl.get_uniform_location(id, n)?))).collect();
            Ok(Program { id, names })
        }
    }

    fn set(&self, gl: &glow::Context, name: &str, v: &[f32]) {
        let at = self.names.get(name);
        unsafe {
            match v {
                [a] => gl.uniform_1_f32(at, *a),
                [a, b] => gl.uniform_2_f32(at, *a, *b),
                [a, b, c] => gl.uniform_3_f32(at, *a, *b, *c),
                [a, b, c, d] => gl.uniform_4_f32(at, *a, *b, *c, *d),
                _ => debug_assert!(false, "{name}"),
            }
        }
    }

    fn sampler(&self, gl: &glow::Context, name: &str, unit: i32) {
        unsafe { gl.uniform_1_i32(self.names.get(name), unit) }
    }

    fn plate(&self, gl: &glow::Context, [area, radius, color]: [&str; 3], p: &Plate, ppp: f32) {
        let r = p.rect;
        self.set(gl, area, &[r.left(), r.top(), r.right(), r.bottom()].map(|v| v * ppp));
        self.set(gl, radius, &[p.radius * ppp]);
        let [r, g, b] = rgb(p.color);
        self.set(gl, color, &[r, g, b, p.cover]);
    }

    fn rim(&self, gl: &glow::Context, r: &Rim) {
        let [x, y, z] = rgb(r.color);
        self.set(gl, "u_ring", &[x, y, z, r.ring]);
        self.set(gl, "u_shine", &[r.shine]);
    }
}

#[derive(Clone, Copy)]
struct Target {
    tex: glow::Texture,
    fbo: glow::Framebuffer,
}

/// What a floating panel is blurred through: half, a quarter and an eighth of its size,
/// then the two directions of the blur.
struct Steps {
    size: [i32; 2],
    halves: [Target; 3],
    soft: [Target; 2],
}

struct Gpu {
    room: Program,
    soften: Program,
    pane: Program,
    /// Nothing is in it; the shaders make their corners themselves. Core OpenGL wants one bound.
    vao: glow::VertexArray,
    light: [(u64, glow::Texture); 2],
    steps: [Option<Steps>; SLOTS],
}

impl Gpu {
    fn new(gl: &glow::Context) -> Result<Gpu, String> {
        let version = egui_glow::ShaderVersion::get(gl);
        if !version.is_new_shader_interface() {
            return Err("OpenGL is older than 3.0".into());
        }
        let head = format!("{}{COMMON}const float BOOST = {BOOST:.3};\n", version.version_declaration());
        let area = |s| ["u_size", "u_ppp", s];
        let room = [
            &area("u_from")[..],
            &["u_to", "u_at", "u_side", "u_side_r", "u_page", "u_page_r", "u_ring", "u_shine"],
        ]
        .concat();
        let pane = [
            &area("u_behind")[..],
            &["u_quad", "u_took", "u_plate", "u_plate_r", "u_plate_c", "u_ring", "u_shine", "u_shadow"],
        ]
        .concat();
        let room = Program::new(gl, &head, WHOLE, ROOM, &room)?;
        let soften = Program::new(gl, &head, WHOLE, SOFTEN, &["u_from", "u_step", "u_sigma", "u_last", "u_dark", "u_limit"])?;
        let pane = Program::new(gl, &head, QUAD, PANE, &pane)?;
        unsafe {
            let light = [texture(gl, glow::TEXTURE_2D_ARRAY)?, texture(gl, glow::TEXTURE_2D_ARRAY)?].map(|t| (0, t));
            let vao = gl.create_vertex_array()?;
            Ok(Gpu { room, soften, pane, vao, light, steps: [None, None, None] })
        }
    }

    fn room(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo, r: &Room) {
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            // The picture that is already there keeps its place.
            if self.light[0].0 == r.to.id || self.light[1].0 == r.from.id {
                self.light.swap(0, 1);
            }
            for (slot, b) in self.light.iter_mut().zip([&r.from, &r.to]) {
                if slot.0 != b.id {
                    slot.0 = b.id;
                    gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(slot.1));
                    // Ten bits a color: with eight there would be bands across a dark window.
                    let ten = |v: f32| (v.clamp(0.0, 1.0) * 1023.0).round() as u32;
                    let bytes: Vec<u8> =
                        b.pixels.iter().flat_map(|c| (ten(c[0]) | ten(c[1]) << 10 | ten(c[2]) << 20 | 3 << 30).to_ne_bytes()).collect();
                    gl.tex_image_3d(
                        glow::TEXTURE_2D_ARRAY,
                        0,
                        glow::RGB10_A2 as i32,
                        SIDE as i32,
                        SIDE as i32,
                        3,
                        0,
                        glow::RGBA,
                        glow::UNSIGNED_INT_2_10_10_10_REV,
                        glow::PixelUnpackData::Slice(Some(&bytes)),
                    );
                }
            }
            let p = &self.room;
            let ppp = info.pixels_per_point;
            gl.use_program(Some(p.id));
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(self.light[0].1));
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(self.light[1].1));
            p.sampler(gl, "u_from", 0);
            p.sampler(gl, "u_to", 1);
            p.set(gl, "u_at", &[r.at]);
            p.set(gl, "u_size", &info.screen_size_px.map(|v| v as f32));
            p.set(gl, "u_ppp", &[ppp]);
            p.plate(gl, ["u_side", "u_side_r", "u_side_c"], &r.side, ppp);
            p.plate(gl, ["u_page", "u_page_r", "u_page_c"], &r.page, ppp);
            p.rim(gl, &r.rim);
            gl.disable(glow::BLEND);
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, None);
            gl.active_texture(glow::TEXTURE0);
            gl.enable(glow::BLEND);
        }
    }

    fn pane(&mut self, gl: &glow::Context, info: &egui::PaintCallbackInfo, target: Option<glow::Framebuffer>, p: &Pane) {
        let ppp = info.pixels_per_point;
        let [w, h] = info.screen_size_px.map(|v| v as i32);
        // What is under the panel and as far around it as the blur reaches, in the card's
        // own pixels (from the bottom up).
        let r = p.plate.rect;
        let reach = p.reach() * ppp;
        let x0 = (reach.left().floor() as i32).clamp(0, w);
        let x1 = (reach.right().ceil() as i32).clamp(0, w);
        let y0 = (h - reach.bottom().ceil() as i32).clamp(0, h);
        let y1 = (h - reach.top().floor() as i32).clamp(0, h);
        let size = [x1 - x0, y1 - y0];
        if size[0] < 8 || size[1] < 8 {
            return;
        }
        unsafe {
            let slot = &mut self.steps[p.slot.min(SLOTS - 1)];
            let kept = slot.as_ref().is_some_and(|s| s.size == size);
            if !kept {
                if let Some(old) = slot.take() {
                    old.delete(gl);
                }
                match Steps::new(gl, size) {
                    Ok(s) => *slot = Some(s),
                    Err(e) => {
                        log::warn!("no glass: {e}");
                        BROKEN.store(true, Relaxed);
                        gl.bind_framebuffer(glow::FRAMEBUFFER, target);
                        return;
                    }
                }
            }
            let Some(steps) = slot.as_ref() else { return };

            if !(kept && SAME_BELOW.load(Relaxed)) {
                blur(gl, &self.soften, self.vao, target, [x0, y0, x1, y1], p, ppp, steps);
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, target);
            gl.viewport(0, 0, w, h);
            gl.bind_vertex_array(Some(self.vao));
            gl.enable(glow::SCISSOR_TEST);
            gl.enable(glow::BLEND);
            let pr = &self.pane;
            gl.use_program(Some(pr.id));
            gl.bind_texture(glow::TEXTURE_2D, Some(steps.soft[1].tex));
            pr.sampler(gl, "u_behind", 0);
            pr.set(gl, "u_size", &[w as f32, h as f32]);
            pr.set(gl, "u_ppp", &[ppp]);
            // Room for the shadow: 10 points lower, fading over about 34.
            let q = r.expand(36.0).translate(egui::vec2(0.0, 8.0));
            pr.set(gl, "u_quad", &[q.left(), q.top(), q.right(), q.bottom()].map(|v| v * ppp));
            pr.set(gl, "u_took", &[x0, y0, size[0], size[1]].map(|v| v as f32));
            pr.plate(gl, ["u_plate", "u_plate_r", "u_plate_c"], &p.plate, ppp);
            pr.rim(gl, &p.rim);
            pr.set(gl, "u_shadow", &[p.shadow]);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
    }
}

/// Blurs `under` (left, bottom, right, top of the picture so far) into `steps`.
#[expect(clippy::too_many_arguments, reason = "one caller, and each is a different thing")]
unsafe fn blur(
    gl: &glow::Context,
    soften: &Program,
    vao: glow::VertexArray,
    target: Option<glow::Framebuffer>,
    under: [i32; 4],
    p: &Pane,
    ppp: f32,
    steps: &Steps,
) {
    unsafe {
        gl.disable(glow::SCISSOR_TEST);
        gl.disable(glow::BLEND);
        // Halved three times: each time four pixels become their average.
        let mut from = (target, under);
        for (k, t) in steps.halves.iter().enumerate() {
            let s = steps.at(k);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, from.0);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(t.fbo));
            let [a, b, c, d] = from.1;
            gl.blit_framebuffer(a, b, c, d, 0, 0, s[0], s[1], glow::COLOR_BUFFER_BIT, glow::LINEAR);
            from = (Some(t.fbo), [0, 0, s[0], s[1]]);
        }
        let s = steps.at(2);
        gl.use_program(Some(soften.id));
        gl.bind_vertex_array(Some(vao));
        gl.viewport(0, 0, s[0], s[1]);
        soften.sampler(gl, "u_from", 0);
        soften.set(gl, "u_sigma", &[(p.blur * ppp / 8.0).max(0.5)]);
        soften.set(gl, "u_dark", &[p.dark as u8 as f32]);
        soften.set(gl, "u_limit", &[p.limit]);
        for (last, from, to, step) in [
            (0.0, steps.halves[2], steps.soft[0], [1.0 / s[0] as f32, 0.0]),
            (1.0, steps.soft[0], steps.soft[1], [0.0, 1.0 / s[1] as f32]),
        ] {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(to.fbo));
            gl.bind_texture(glow::TEXTURE_2D, Some(from.tex));
            soften.set(gl, "u_step", &step);
            soften.set(gl, "u_last", &[last]);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }
}

unsafe fn texture(gl: &glow::Context, kind: u32) -> Result<glow::Texture, String> {
    unsafe {
        let t = gl.create_texture()?;
        gl.bind_texture(kind, Some(t));
        for (k, v) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(kind, k, v as i32);
        }
        Ok(t)
    }
}

impl Steps {
    unsafe fn new(gl: &glow::Context, size: [i32; 2]) -> Result<Steps, String> {
        unsafe {
            let make = |k: usize, fine: bool| -> Result<Target, String> {
                let tex = texture(gl, glow::TEXTURE_2D)?;
                let s = step(size, k);
                // Ten bits a color for the blurred ones, which are stretched eight times.
                let (inside, kind) = if fine {
                    (glow::RGB10_A2, glow::UNSIGNED_INT_2_10_10_10_REV)
                } else {
                    (glow::RGBA8, glow::UNSIGNED_BYTE)
                };
                let nothing = glow::PixelUnpackData::Slice(None);
                gl.tex_image_2d(glow::TEXTURE_2D, 0, inside as i32, s[0], s[1], 0, glow::RGBA, kind, nothing);
                let fbo = gl.create_framebuffer()?;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
                match gl.check_framebuffer_status(glow::FRAMEBUFFER) {
                    glow::FRAMEBUFFER_COMPLETE => Ok(Target { tex, fbo }),
                    e => Err(format!("framebuffer {e:#x}")),
                }
            };
            Ok(Steps {
                size,
                halves: [make(0, false)?, make(1, false)?, make(2, false)?],
                soft: [make(2, true)?, make(2, true)?],
            })
        }
    }

    fn at(&self, k: usize) -> [i32; 2] {
        step(self.size, k)
    }

    unsafe fn delete(self, gl: &glow::Context) {
        for t in self.halves.into_iter().chain(self.soft) {
            unsafe {
                gl.delete_framebuffer(t.fbo);
                gl.delete_texture(t.tex);
            }
        }
    }
}

/// The size after halving once more than `k` times.
fn step(size: [i32; 2], k: usize) -> [i32; 2] {
    size.map(|v| ((v + (2 << k) - 1) >> (k + 1)).max(1))
}

const COMMON: &str = "
#ifdef GL_ES
precision highp float;
precision highp int;
precision highp sampler2DArray;
#endif
const vec3 WEIGHTS = vec3(0.2126, 0.7152, 0.0722);
// How far inside (below zero) or outside a rounded box a pixel is.
float box(vec2 p, vec4 b, float r) {
    vec2 q = abs(p - (b.xy + b.zw) * 0.5) - (b.zw - b.xy) * 0.5 + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
// Less than one step of the screen's colors, so that soft light shows no bands.
vec3 grain(vec2 p) {
    return vec3((fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715)))) - 0.5) / 255.0);
}
vec3 plate(vec3 behind, vec2 p, vec4 b, float r, vec4 color, vec4 ring, float shine, float px) {
    vec3 c = mix(behind, color.rgb, color.a);
    c = mix(c, ring.rgb, ring.a * clamp(box(p, b, r) + px + 0.5, 0.0, 1.0));
    return mix(c, vec3(1.0), shine * clamp(box(p - vec2(0.0, px), b, r) + 0.5, 0.0, 1.0));
}
";

/// One triangle over everything.
const WHOLE: &str = "
out vec2 v_at;
void main() {
    v_at = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    gl_Position = vec4(v_at * 2.0 - 1.0, 0.0, 1.0);
}
";

const QUAD: &str = "
uniform vec4 u_quad;
uniform vec2 u_size;
void main() {
    vec2 p = mix(u_quad.xy, u_quad.zw, vec2(float(gl_VertexID & 1), float(gl_VertexID >> 1)));
    gl_Position = vec4(p.x / u_size.x * 2.0 - 1.0, 1.0 - p.y / u_size.y * 2.0, 0.0, 1.0);
}
";

/// The light's square is as wide as 1.24 times the window's longer side, centered. Nearly
/// every pixel is well inside a panel, and there it is only read from the picture: this
/// covers the whole window, at every step of a scroll.
const ROOM: &str = "
out vec4 o_color;
uniform sampler2DArray u_from, u_to;
uniform vec2 u_size;
uniform float u_ppp, u_at, u_side_r, u_page_r, u_shine;
uniform vec4 u_side, u_page, u_ring;
vec2 at;
vec3 light(float what) {
    vec3 c = texture(u_to, vec3(at, what)).rgb;
    return u_at < 1.0 ? mix(texture(u_from, vec3(at, what)).rgb, c, u_at) : c;
}
bool inside(vec2 p, vec4 b, float r) {
    vec2 q = min(p - b.xy, b.zw - p);
    return min(q.x, q.y) > 2.0 * u_ppp && max(q.x, q.y) > r;
}
void main() {
    vec2 p = vec2(gl_FragCoord.x, u_size.y - gl_FragCoord.y);
    at = (p - u_size * 0.5) / (1.24 * max(u_size.x, u_size.y)) + 0.5;
    vec3 c;
    if (inside(p, u_page, u_page_r)) c = light(2.0);
    else if (inside(p, u_side, u_side_r)) c = light(1.0);
    else {
        c = light(0.0);
        float side = clamp(0.5 - box(p, u_side, u_side_r), 0.0, 1.0);
        float page = clamp(0.5 - box(p, u_page, u_page_r), 0.0, 1.0);
        c = mix(c, plate(light(1.0), p, u_side, u_side_r, vec4(0.0), u_ring, u_shine, u_ppp), side);
        c = mix(c, plate(light(2.0), p, u_page, u_page_r, vec4(0.0), u_ring, u_shine, u_ppp), page);
    }
    o_color = vec4(c + grain(gl_FragCoord.xy), 1.0);
}
";

/// A Gaussian along one direction; each sample between two pixels reads both.
const SOFTEN: &str = "
in vec2 v_at;
out vec4 o_color;
uniform sampler2D u_from;
uniform vec2 u_step;
uniform float u_sigma, u_last, u_dark, u_limit;
float weight(float x) { return exp(-x * x / (2.0 * u_sigma * u_sigma)); }
void main() {
    vec3 sum = texture(u_from, v_at).rgb;
    float all = 1.0;
    int pairs = int(ceil(u_sigma * 1.5));
    for (int i = 0; i < 16; i++) {
        if (i >= pairs) break;
        float a = float(i) * 2.0 + 1.0;
        float wa = weight(a), wb = weight(a + 1.0), w = wa + wb;
        vec2 d = u_step * (a + wb / max(w, 1e-6));
        sum += w * (texture(u_from, v_at + d).rgb + texture(u_from, v_at - d).rgb);
        all += 2.0 * w;
    }
    vec3 c = sum / all;
    // The last time over: stronger colors, held so that text on the panel stays readable
    // whatever passes under it.
    if (u_last > 0.5) {
        c = clamp(mix(vec3(dot(c, WEIGHTS)), c, BOOST), 0.0, 1.0);
        if (u_dark > 0.5) {
            float level = pow(dot(pow(c, vec3(2.2)), WEIGHTS), 1.0 / 2.2);
            c *= min(1.0, u_limit / max(level, 1e-4));
        } else {
            float y = dot(c, WEIGHTS);
            c = mix(c, vec3(1.0), clamp((u_limit - y) / max(1.0 - y, 1e-4), 0.0, 1.0));
        }
    }
    o_color = vec4(c, 1.0);
}
";

const PANE: &str = "
out vec4 o_color;
uniform sampler2D u_behind;
uniform vec2 u_size;
uniform float u_ppp, u_plate_r, u_shine, u_shadow;
uniform vec4 u_took, u_plate, u_plate_c, u_ring;
void main() {
    vec2 p = vec2(gl_FragCoord.x, u_size.y - gl_FragCoord.y);
    float inside = clamp(0.5 - box(p, u_plate, u_plate_r), 0.0, 1.0);
    // Close to a blurred box: the shadow is 10 points lower and 17 soft.
    float d = box(p - vec2(0.0, 10.0 * u_ppp), u_plate, u_plate_r) / (17.0 * u_ppp);
    float dark = u_shadow / (1.0 + exp(1.7 * d));
    if (inside <= 0.0) { o_color = vec4(0.0, 0.0, 0.0, dark); return; }
    vec3 c = texture(u_behind, (gl_FragCoord.xy - u_took.xy) / u_took.zw).rgb;
    c = plate(c, p, u_plate, u_plate_r, u_plate_c, u_ring, u_shine, u_ppp) + grain(gl_FragCoord.xy);
    o_color = vec4(c * inside, inside + dark * (1.0 - inside));
}
";

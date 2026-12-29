//! Made-up songs, and the measuring. Only in builds with the `demo` feature.
//!
//! lyrivo [--glass off|some|lot] [--theme NAME] [--accent NAME] [--page settings] [--song N]
//!        [--real] [--open N] [--size WxH] [--full] [--flat-out] [--check] [--play] [--scroll] [--seconds N] [--down POINTS]
//!        [--shot FILE.png [--after SECONDS]]
//!
//! With `--seconds` it warms up for two seconds, measures itself for that long, prints one
//! line of JSON and closes. `--shot` saves a picture of the window and closes.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Align2, Color32, ColorImage, Context, Rect, TextureHandle, TextureOptions, Ui, pos2, vec2};
use vello_cpu::kurbo::Affine;

use crate::app::{App, Page};
use crate::light::Light;
use crate::settings::Settings;
use crate::theme::{Glass, mix};
use crate::{fonts, icons, kit};

/// Title, "Artist / Album", seconds, color, shape. As in the design.
const SONGS: [(&str, &str, f64, u32, usize); 6] = [
    ("Paper Boats", "Nora Vale / Low Tide", 222.0, 0x6c8fb8, 0),
    ("Second Summer", "The Lanterns / Second Summer", 205.0, 0xd0a13f, 3),
    ("کوچه‌ی باران", "مهتاب نیک / شب‌های بلند", 254.0, 0x5f9e8f, 2),
    ("Glass Elevator", "Mira Sol / Floors", 241.0, 0xa86f9c, 4),
    ("Letters Home", "Nora Vale / Low Tide", 263.0, 0x7e86c4, 1),
    ("چراغ آخر", "آوای شهر / ایستگاه", 231.0, 0xb85f63, 2),
];
const COVER: u16 = 288;
const WARM: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Demo {
    pub size: [f32; 2],
    theme: Option<String>,
    accent: Option<String>,
    glass: Option<Glass>,
    page: Option<Page>,
    song: usize,
    full: bool,
    /// See `flat_out`.
    flat: bool,
    /// Draw every picture twice, in part and whole, and compare them.
    pub check: bool,
    /// With the account and the network, as without the demo.
    pub real: bool,
    open: Option<usize>,
    checked: [usize; 3],
    playing: bool,
    /// Where the song was, and when that was.
    at: (f64, f64),
    cover: Option<TextureHandle>,
    scroll: bool,
    longest: f32,
    seconds: Option<f64>,
    shot: Option<PathBuf>,
    /// Seconds until that.
    after: f32,
    /// Points down the page.
    down: Option<f32>,
    started: Option<Instant>,
    measure: Option<Measure>,
    done: bool,
}

struct Measure {
    size: [u32; 2],
    from: Instant,
    cpu: f64,
    gpu: f64,
    last: Option<Instant>,
    /// Milliseconds: the work for each picture, and from one to the next.
    work: Vec<f64>,
    between: Vec<f64>,
}

impl Demo {
    pub fn from_args(args: &[String]) -> Demo {
        let mut d = Demo { size: [1240.0, 800.0], at: (85.0, 0.0), after: 0.7, ..Default::default() };
        let mut it = args.iter();
        while let Some(a) = it.next() {
            let mut next = || it.next().cloned().unwrap_or_default();
            match a.as_str() {
                "--glass" => {
                    d.glass = Some(match next().as_str() {
                        "off" => Glass::Off,
                        "some" => Glass::Some,
                        _ => Glass::Lot,
                    })
                }
                "--theme" => d.theme = Some(next()),
                "--accent" => d.accent = Some(next()),
                "--page" => d.page = (next() == "settings").then_some(Page::Settings),
                "--song" => d.song = next().parse().unwrap_or(0) % SONGS.len(),
                "--size" => {
                    if let Some((Ok(w), Ok(h))) = next().split_once('x').map(|(w, h)| (w.parse(), h.parse())) {
                        d.size = [w, h];
                    }
                }
                "--real" => d.real = true,
                "--open" => d.open = next().parse().ok(),
                "--check" => d.check = true,
                "--flat-out" => d.flat = true,
                "--full" => d.full = true,
                "--play" => d.playing = true,
                "--scroll" => d.scroll = true,
                "--seconds" => d.seconds = next().parse().ok(),
                "--after" => d.after = next().parse().unwrap_or(d.after),
                "--down" => d.down = next().parse().ok(),
                "--shot" => d.shot = Some(next().into()),
                other => eprintln!("not known: {other}"),
            }
        }
        d
    }

    pub fn change(&self, s: &mut Settings) {
        if let Some(t) = &self.theme {
            s.theme = t.clone();
        }
        if let Some(a) = &self.accent {
            s.accent = a.clone();
        }
        if let Some(g) = self.glass {
            s.glass = g;
        }
    }

    pub fn on(&self) -> bool {
        self.cover.is_some()
    }

    fn position(&self, now: f64) -> f64 {
        let end = SONGS[self.song].2;
        if self.playing { (self.at.0 + now - self.at.1).min(end) } else { self.at.0 }
    }

    pub fn frame(app: &mut App, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        if app.demo.started.is_none() {
            app.demo.started = Some(Instant::now());
            app.demo.at.1 = now;
            if app.demo.full {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
            if let Some(p) = app.demo.page.take() {
                app.page = p;
            }
            Self::song(app, ctx, app.demo.song);
        }
        if app.demo.scroll || app.demo.shot.is_some() {
            ctx.request_repaint();
        }
        // The Nth playlist, as soon as there is one.
        if let Some(l) = app.demo.open.and_then(|n| app.now.lists.get(n)).cloned() {
            app.demo.open = None;
            app.ask(crate::backend::Command::Open(l.id.clone()));
            app.page = Page::List(l.id);
        }
        app.quit |= app.demo.done;
        let Some(started) = app.demo.started else { return };
        if let Some(seconds) = app.demo.seconds {
            let gone = started.elapsed();
            let end = WARM + Duration::from_secs_f64(seconds);
            if app.demo.measure.is_none() {
                if gone >= WARM {
                    app.demo.measure = Some(Measure::start());
                } else {
                    ctx.request_repaint_after(WARM - gone);
                }
            }
            if gone >= end && !app.demo.done {
                app.demo.done = true;
                if app.demo.check {
                    let [all, in_part, wrong] = app.demo.checked;
                    println!("{all} pictures, {in_part} drawn in part, at most {wrong} pixels wrong");
                }
                if let Some(m) = app.demo.measure.take() {
                    m.print();
                }
                app.quit = true;
            } else if app.demo.measure.is_some() {
                ctx.request_repaint_after(end.saturating_sub(gone));
            }
        }
    }

    fn song(app: &mut App, ctx: &Context, n: usize) {
        let song = SONGS[n];
        let picture = cover(song.3, song.4);
        app.light(Some(Arc::new(Light::of(&picture))));
        app.demo.song = n;
        app.demo.cover = Some(ctx.load_texture("cover", picture, TextureOptions::LINEAR));
    }

    /// Once, when the window has settled: time to measure what a picture costs the card.
    pub fn flat_out(&mut self) -> bool {
        self.started.is_some_and(|s| s.elapsed() > WARM) && std::mem::take(&mut self.flat)
    }

    pub fn compare(&mut self, part: &ColorImage, whole: &ColorImage, in_part: bool) {
        let off = |a: u8, b: u8| a.abs_diff(b) > 2;
        let wrong = part.pixels.iter().zip(&whole.pixels).filter(|(a, b)| off(a.r(), b.r()) || off(a.g(), b.g()) || off(a.b(), b.b()));
        let wrong = wrong.count();
        self.checked[0] += 1;
        self.checked[1] += in_part as usize;
        self.checked[2] = self.checked[2].max(wrong);
    }

    /// Up and down the page, 1500 points a second.
    pub fn scroll(&self) -> Option<f32> {
        let t = self.started?.elapsed().as_secs_f32();
        let far = (t * 1500.0) % (self.longest.max(1.0) * 2.0);
        if self.down.is_some() {
            return self.down;
        }
        self.scroll.then_some(if far > self.longest { 2.0 * self.longest - far } else { far })
    }

    pub fn scrolls(&mut self, by: f32) {
        self.longest = by.max(0.0);
    }

    pub fn painted(&mut self, painter: &egui_glow::Painter, size: [u32; 2], begun: Instant) {
        if let Some(m) = &mut self.measure {
            m.size = size;
            m.work.push(begun.elapsed().as_secs_f64() * 1000.0);
            if let Some(last) = m.last.replace(begun) {
                m.between.push((begun - last).as_secs_f64() * 1000.0);
            }
        }
        // The first pictures are still finding their sizes and lighting up.
        if self.started.is_some_and(|s| s.elapsed().as_secs_f32() > self.after)
            && let Some(path) = self.shot.take()
        {
            if let Err(e) = save(&painter.read_screen_rgba(size), &path) {
                eprintln!("{}: {e}", path.display());
            }
            self.done = true;
        }
    }

    pub fn bar(app: &mut App, ui: &mut Ui, bar: Rect) {
        let look = app.look;
        let now = ui.input(|i| i.time);
        let song = SONGS[app.demo.song];
        if app.demo.shot.is_some() || app.demo.done {
            ui.ctx().request_repaint();
        }
        let in_ = bar.shrink2(vec2(14.0, 12.0));
        let mid = in_.top() + 25.0;
        if let Some(c) = &app.demo.cover {
            let r = Rect::from_center_size(pos2(in_.left() + 24.0, mid), vec2(48.0, 48.0));
            egui::Image::new(c).corner_radius(11.0).paint_at(ui, r);
        }
        let x = in_.left() + 60.0;
        let room = bar.center().x - 100.0 - x;
        kit::line(ui.painter(), pos2(x, mid - 10.0), room, song.0, fonts::semi(15.0), look.text);
        kit::line(ui.painter(), pos2(x, mid + 11.0), room, song.1, fonts::body(12.5), look.sub);

        let c = pos2(bar.center().x, mid);
        let mut jump = None;
        for (dx, icon, name, by) in [(-52.0, icons::PREVIOUS, "Previous", SONGS.len() - 1), (52.0, icons::NEXT, "Next", 1)] {
            let r = Rect::from_center_size(c + vec2(dx, 0.0), vec2(38.0, 38.0));
            let press = kit::press(ui, r, name, name);
            kit::fill(ui.painter(), r, 19.0, look.veil(0.12 * kit::warmth(ui, &press)));
            kit::icon(ui.painter(), icon, r.center(), 20.0, look.text);
            kit::focus(ui, &look, &press, 19.0);
            if press.clicked() {
                jump = Some((app.demo.song + by) % SONGS.len());
            }
        }
        let on = app.demo.playing;
        let r = Rect::from_center_size(c, vec2(50.0, 50.0));
        let play = kit::press(ui, r, "play", if on { "Pause" } else { "Play" });
        let round = ui.ctx().animate_value_with_time(play.id.with("round"), if on { 16.0 } else { 25.0 }, 0.2);
        kit::fill(ui.painter(), r, round, look.text);
        kit::icon(ui.painter(), if on { icons::PAUSE } else { icons::PLAY }, c, 20.0, look.base);
        kit::focus(ui, &look, &play, round);
        if play.clicked() {
            app.demo.at = (app.demo.position(now), now);
            app.demo.playing = !on;
        }

        // The line. Drawn again once for each pixel it moves, or when the clock turns.
        let at = app.demo.position(now);
        let y = in_.bottom() - 10.0;
        let clock = |s: f64| format!("{}:{:02}", s as u32 / 60, s as u32 % 60);
        // Cut out on its own, so that its moving draws nothing else again.
        let strip = Rect::from_min_max(pos2(in_.left(), y - 10.0), pos2(in_.right(), y + 10.0));
        let p = &ui.painter().with_clip_rect(strip);
        p.text(pos2(in_.left(), y), Align2::LEFT_CENTER, clock(at), fonts::body(12.5), look.text);
        p.text(pos2(in_.right(), y), Align2::RIGHT_CENTER, clock(song.2), fonts::body(12.5), look.text);
        let line = Rect::from_min_max(pos2(in_.left() + 40.0, y - 2.5), pos2(in_.right() - 40.0, y + 2.5));
        kit::fill(p, line, 3.0, look.veil(0.26));
        let ppp = ui.ctx().pixels_per_point();
        let pixels = line.width() * ppp;
        let done = (pixels * (at / song.2) as f32).floor() / ppp;
        kit::fill(p, Rect::from_min_max(line.min, pos2(line.left() + done, line.bottom())), 3.0, look.accent);
        if app.demo.playing && at < song.2 {
            let next = ((done * ppp) as f64 + 1.0) / pixels as f64 * song.2;
            ui.ctx().request_repaint_after(Duration::from_secs_f64((next - at).max(0.001)));
        }
        if let Some(n) = jump {
            Self::song(app, ui.ctx(), n);
            app.demo.at = (0.0, now);
        }
    }
}

/// The design's five invented covers.
fn cover(color: u32, shape: usize) -> ColorImage {
    let c = Color32::from_rgb((color >> 16) as u8, (color >> 8) as u8, color as u8);
    let dark = mix(Color32::from_rgb(0x11, 0x11, 0x1b), c, 0.55);
    let light = mix(Color32::WHITE, c, 0.55);
    let parts: &[(Color32, &str)] = &match shape {
        0 => [(light, "M20 62a30 30 0 1 0 60 0a30 30 0 1 0 -60 0z"), (dark, "M0 70q25-12 50 0t50 0v30H0z")],
        1 => [(dark, "M22 22h56v78h-56z"), (light, "M36 38h28v28h-28z")],
        2 => [(dark, "M0 100V60l30-30 30 30 20-18 20 20v38z"), (light, "M65 24a9 9 0 1 0 18 0a9 9 0 1 0 -18 0z")],
        3 => [(light, "M10 90a40 40 0 0 1 80 0z"), (dark, "M28 90a22 22 0 0 1 44 0z")],
        _ => [(dark, "M20 0h18v100H20zM56 0h10v100H56z"), (light, "M0 44h100v14H0z")],
    };
    icons::picture(COVER, |p| {
        p.set_transform(Affine::scale(COVER as f64 / 100.0));
        for (color, path) in std::iter::once(&(c, "M0 0h100v100H0z")).chain(parts) {
            p.set_paint(vello_cpu::peniko::Color::from_rgb8(color.r(), color.g(), color.b()));
            p.fill_path(&icons::path(path));
        }
    })
}

fn save(img: &ColorImage, path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut e = png::Encoder::new(std::fs::File::create(path)?, img.size[0] as u32, img.size[1] as u32);
    e.set_color(png::ColorType::Rgb);
    let bytes: Vec<u8> = img.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
    e.write_header()?.write_image_data(&bytes)?;
    Ok(())
}

impl Measure {
    fn start() -> Measure {
        Measure { size: [0, 0], from: Instant::now(), cpu: cpu(), gpu: gpu(), last: None, work: vec![], between: vec![] }
    }

    fn print(mut self) {
        let wall = self.from.elapsed().as_secs_f64();
        let (cpu, gpu) = (cpu() - self.cpu, gpu() - self.gpu);
        let frames = self.work.len();
        self.work.sort_by(f64::total_cmp);
        self.between.sort_by(f64::total_cmp);
        let at = |v: &[f64], q: f64| v.get(((v.len() as f64 - 1.0) * q).max(0.0) as usize).copied().unwrap_or(0.0);
        println!(
            "{}",
            serde_json::json!({
                "size": self.size,
                "seconds": wall,
                "frames": frames,
                "cpu_percent": cpu / wall * 100.0,
                "gpu_percent": gpu / wall * 100.0,
                "gpu_ms_each": gpu * 1000.0 / frames.max(1) as f64,
                "work_ms": [at(&self.work, 0.5), at(&self.work, 0.99)],
                "between_ms": [at(&self.between, 0.5), at(&self.between, 0.99), at(&self.between, 1.0)],
            })
        );
    }
}

/// Seconds of processor time this program has used, all threads together.
fn cpu() -> f64 {
    let tasks = std::fs::read_dir("/proc/self/task").into_iter().flatten().flatten();
    let ns = tasks.filter_map(|t| std::fs::read_to_string(t.path().join("schedstat")).ok()?.split(' ').next()?.parse::<f64>().ok());
    ns.sum::<f64>() / 1e9
}

/// Seconds the graphics card's render engine has worked for this program.
fn gpu() -> f64 {
    let mut seen = std::collections::HashMap::new();
    for e in std::fs::read_dir("/proc/self/fdinfo").into_iter().flatten().flatten() {
        let s = std::fs::read_to_string(e.path()).unwrap_or_default();
        let field = |k: &str| s.lines().find_map(|l| l.strip_prefix(k)).map(|v| v.trim().trim_end_matches(" ns").to_owned());
        if let Some((id, ns)) = field("drm-client-id:").zip(field("drm-engine-render:")) {
            seen.insert(id, ns.parse().unwrap_or(0.0));
        }
    }
    seen.values().sum::<f64>() / 1e9
}

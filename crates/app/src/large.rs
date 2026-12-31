//! The cover of a song, as large as the window allows. It grows out of the place it was
//! clicked at, and goes back there.

use egui::{Align2, Color32, CursorIcon, Key, Modifiers, Order, Pos2, Rect, Sense, TextureHandle, TextureOptions, Ui, pos2, vec2};

use crate::app::App;
use crate::{fonts, kit};

const OPENS: f64 = 0.34;
const CLOSES: f64 = 0.22;
/// Room for the two lines under it, and around it.
const UNDER: f32 = 84.0;
const AROUND: f32 = 36.0;
/// Larger than this, in points, the picture would only get softer.
const MOST: f32 = 900.0;

pub struct Large {
    url: String,
    title: String,
    by: String,
    /// The place it came from, and how round that is.
    from: Rect,
    radius: f32,
    since: f64,
    closing: bool,
    /// The picture in its full size, once it is here.
    whole: Option<TextureHandle>,
}

impl App {
    /// Makes the cover drawn at `r` something to click, which shows it large.
    pub fn enlarges(&mut self, ui: &Ui, r: Rect, radius: f32, url: Option<&str>, title: &str, by: &str) {
        let Some(url) = url else { return };
        let press = kit::press(ui, r, ("enlarge", url), "Look at the cover").on_hover_cursor(CursorIcon::ZoomIn);
        kit::fill(ui.painter(), r, radius, Color32::from_white_alpha((16.0 * kit::warmth(ui, &press)) as u8));
        kit::focus(ui, &self.look, &press, radius);
        if press.clicked() {
            self.enlarge(r, radius, url, title, by);
        }
    }

    pub fn enlarge(&mut self, from: Rect, radius: f32, url: &str, title: &str, by: &str) {
        let since = self.ctx.input(|i| i.time);
        self.large = Some(Large { url: url.into(), title: title.into(), by: by.into(), from, radius, since, closing: false, whole: None });
    }

    pub fn large_cover(&mut self, all: Rect) {
        let ctx = self.ctx.clone();
        let now = ctx.input(|i| i.time);
        let Some(mut large) = self.large.take() else { return };
        let long = if large.closing { CLOSES } else { OPENS };
        let gone = ((now - large.since) / long).clamp(0.0, 1.0) as f32;
        if large.closing && gone >= 1.0 {
            return;
        }
        if gone < 1.0 {
            ctx.request_repaint();
        }
        let gone = egui::emath::easing::cubic_out(gone);
        let t = if large.closing { 1.0 - gone } else { gone };
        let side = (all.width() - 2.0 * AROUND).min(all.height() - UNDER - 2.0 * AROUND).clamp(80.0, MOST);
        let to = Rect::from_center_size(all.center() - vec2(0.0, UNDER / 2.0), vec2(side, side));
        let place = Rect::from_min_max(large.from.min.lerp(to.min, t), large.from.max.lerp(to.max, t));
        let radius = large.radius + (20.0 - large.radius) * t;
        if large.whole.is_none()
            && let (Some(img), _) = self.pictures.large(&large.url)
        {
            large.whole = Some(ctx.load_texture("large cover", img, TextureOptions::LINEAR));
        }
        egui::Area::new(egui::Id::unique("large cover")).order(Order::Foreground).fixed_pos(Pos2::ZERO).constrain(false).fade_in(false).show(&ctx, |ui| {
            ui.set_clip_rect(all);
            let back = ui.allocate_rect(all, Sense::click()).on_hover_cursor(CursorIcon::ZoomOut);
            back.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close the cover"));
            ui.painter().rect_filled(all, 0.0, Color32::from_black_alpha((238.0 * t) as u8));
            let shadow = egui::epaint::Shadow { offset: [0, 18], blur: 60, spread: 0, color: Color32::from_black_alpha((120.0 * t) as u8) };
            ui.painter().add(shadow.as_shape(place, radius));
            match &large.whole {
                Some(w) => egui::Image::new(w).corner_radius(radius).paint_at(ui, place),
                // The one that was there already, until the large one is.
                None => self.cover(ui, place, radius, Some(&large.url)),
            }
            // The words come once the picture is nearly there.
            let seen = ((t - 0.6) / 0.4).clamp(0.0, 1.0);
            let words = |y: f32, text: &str, font: egui::FontId, a: f32| {
                let wide = ui.painter().layout_no_wrap(kit::visual(text).into_owned(), font.clone(), Color32::WHITE).size().x;
                let color = Color32::WHITE.gamma_multiply(a * seen);
                if wide <= side {
                    ui.painter().text(pos2(to.center().x, y), Align2::CENTER_CENTER, kit::visual(text), font, color);
                } else {
                    kit::line(ui.painter(), pos2(to.left(), y), side, text, font, color);
                }
            };
            words(to.bottom() + 34.0, &large.title, fonts::bold(21.0), 1.0);
            words(to.bottom() + 62.0, &large.by, fonts::body(15.0), 0.72);
            let away = back.clicked() || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
            if away && !large.closing {
                // From where it is now, also in the middle of its way.
                (large.closing, large.since) = (true, now - CLOSES * (1.0 - (t as f64).cbrt()));
                ctx.request_repaint();
            }
        });
        self.large = Some(large);
    }
}

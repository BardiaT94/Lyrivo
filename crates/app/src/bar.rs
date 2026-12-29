//! The bar: the song that is on, the buttons for it, and its line of verses.

use std::time::Duration;

use egui::{Align2, Color32, Key, Modifiers, Order as Layer, Rect, Sense, Ui, pos2, vec2};
use player::queue::Repeat;

use crate::app::App;
use crate::backend::Command;
use crate::deck::{Going, Order};
use crate::glass::{self, Pane, Plate};
use crate::icons::{self, Icon};
use crate::theme::{Glass, Panel};
use crate::{fonts, kit, verses};

/// Below this width of the window, shuffle and repeat go.
const WIDE: f32 = 1100.0;

impl App {
    fn play(&self, o: Order) {
        self.ask(Command::Play(o));
    }

    pub fn bar(&mut self, ui: &mut Ui, all: Rect, bar: Rect) {
        let look = self.look;
        self.pane(ui, all, bar, 0, 26.0, Panel::Bar);
        let now = self.now.clone();
        let deck = &now.deck;
        let Some(song) = &deck.song else {
            ui.painter().text(bar.center(), Align2::CENTER_CENTER, "Pick a song, and it plays here", fonts::body(14.0), look.sub);
            return;
        };
        let inside = bar.shrink2(vec2(14.0, 12.0));
        let mid = inside.top() + 25.0;
        let wide = all.width() >= WIDE;

        // The buttons in the middle.
        let side = 38.0 + 3.0;
        let c = pos2(bar.center().x, mid);
        let half = 29.0 + side * if wide { 2.0 } else { 1.0 };
        if self.round_button(ui, c - vec2(29.0 + side / 2.0, 0.0), icons::PREVIOUS, "Previous", false) {
            self.play(Order::Previous);
        }
        if self.round_button(ui, c + vec2(29.0 + side / 2.0, 0.0), icons::NEXT, "Next", false) {
            self.play(Order::Next);
        }
        if wide {
            let name = if deck.shuffled { "Shuffle is on" } else { "Shuffle is off" };
            if self.round_button(ui, c - vec2(29.0 + side * 1.5, 0.0), icons::SHUFFLE, name, deck.shuffled) {
                self.play(Order::Shuffle(!deck.shuffled));
            }
            let (name, next) = match deck.repeat {
                Repeat::Off => ("Repeat is off", Repeat::All),
                Repeat::All => ("Repeating the list", Repeat::One),
                Repeat::One => ("Repeating this song", Repeat::Off),
            };
            let at = c + vec2(29.0 + side * 1.5, 0.0);
            if self.round_button(ui, at, icons::REPEAT, name, deck.repeat != Repeat::Off) {
                self.play(Order::Repeat(next));
            }
            if deck.repeat == Repeat::One {
                ui.painter().text(at + vec2(0.0, 0.5), Align2::CENTER_CENTER, "1", fonts::bold(9.0), look.accent_text);
            }
        }
        self.play_button(ui, c, deck.going);

        // The song.
        let cover = Rect::from_center_size(pos2(inside.left() + 24.0, mid), vec2(48.0, 48.0));
        self.cover(ui, cover, 11.0, song.cover.as_deref());
        let x = cover.right() + 12.0;
        let room = c.x - half - 12.0 - x;
        kit::line(ui.painter(), pos2(x, mid - 10.0), room, &song.title, fonts::semi(15.0), look.text);
        let mut by = song.artist_names();
        if let Some(a) = &song.album {
            by = format!("{by}  /  {}", a.name);
        }
        kit::line(ui.painter(), pos2(x, mid + 11.0), room, &by, fonts::body(12.5), look.sub);

        // The volume.
        let at = pos2(inside.right() - 19.0, mid);
        let name = format!("Volume {} %", (deck.volume * 100.0).round());
        if self.round_button(ui, at, if deck.volume > 0.0 { icons::VOLUME } else { icons::MUTED }, &name, self.volume) {
            self.volume = !self.volume;
        }
        let turned = ui.input(|i| i.smooth_scroll_delta().y);
        if turned != 0.0 && ui.rect_contains_pointer(Rect::from_center_size(at, vec2(38.0, 38.0))) {
            self.play(Order::Volume((deck.volume + turned / 800.0).clamp(0.0, 1.0)));
        }
        self.volume_menu(all, pos2(inside.right(), bar.top() - 10.0), deck.volume);

        // The line. Cut out on its own, so that its moving draws nothing else again.
        let y = inside.bottom() - 10.0;
        let strip = Rect::from_min_max(pos2(inside.left(), y - 10.0), pos2(inside.right(), y + 10.0));
        let p = ui.painter().with_clip_rect(strip.expand2(vec2(3.0, 0.0)));
        let long = deck.length_ms >= 3_600_000;
        let label = if long { 60.0 } else { 40.0 };
        let line = Rect::from_min_max(pos2(strip.left() + label, strip.top()), pos2(strip.right() - label, strip.bottom()));
        let length = deck.length_ms.min(u32::MAX as u64) as u32;
        let ms = deck.clock.ms().min(length as u64) as u32;
        let drawn = verses::line(ui, &p, &look, line, deck.lyrics.as_deref(), length, ms);
        p.text(pos2(strip.left(), y), Align2::LEFT_CENTER, kit::clock(drawn.ms / 1000), fonts::body(12.5), look.text);
        p.text(pos2(strip.right(), y), Align2::RIGHT_CENTER, kit::clock(length / 1000), fonts::body(12.5), look.text);
        if let Some(ms) = drawn.seek {
            self.play(Order::Seek(ms as u64));
        }
        if deck.going == Going::Yes && ms < length {
            // When it moves by a pixel, or the clock turns. The sound card tells the time in
            // steps of about 20 ms: asking more often would only draw the same again.
            let wait = drawn.next_ms.min(1000 - ms % 1000).max(25);
            ui.ctx().request_repaint_after(Duration::from_millis(wait as u64));
        }

        let typing = ui.ctx().memory(|m| m.focused().is_some());
        if !typing && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space)) {
            self.play(Order::Toggle);
        }
    }

    /// Glass, or a plain panel, that floats over the page.
    fn pane(&mut self, ui: &Ui, all: Rect, rect: Rect, slot: usize, radius: f32, panel: Panel) {
        let (g, look) = (self.glass(), self.look);
        let plate = Plate { rect, radius, color: look.panel_color(panel), cover: look.cover(panel, g) };
        let rim = self.rim(if slot == 0 { 0.01 } else { 0.02 });
        let shadow = if slot == 0 { 0.24 } else { 0.35 };
        if g == Glass::Off {
            let color = Color32::from_black_alpha((shadow * 255.0) as u8);
            let shadow = egui::epaint::Shadow { offset: [0, 10], blur: 34, spread: 0, color };
            ui.painter().add(shadow.as_shape(rect, radius));
            crate::app::plain(ui, plate, rim);
            return;
        }
        let pane = Pane { slot, plate, rim, blur: g.blur(), dark: look.dark, limit: look.limit(panel, g), shadow };
        ui.painter().add(self.panes[slot].shape(all, pane, glass::pane));
    }

    fn round_button(&self, ui: &Ui, at: egui::Pos2, icon: Icon, name: &str, on: bool) -> bool {
        let look = self.look;
        let r = Rect::from_center_size(at, vec2(38.0, 38.0));
        let press = kit::press(ui, r, icon, name);
        let back = if on { look.accent.gamma_multiply(0.22) } else { look.veil(0.12 * kit::warmth(ui, &press)) };
        let side = if press.is_pointer_button_down_on() { 0.96 } else { 1.0 };
        kit::fill(ui.painter(), r.scale_from_center(side), 19.0, back);
        kit::icon(ui.painter(), icon, at, 20.0, if on { look.accent_text } else { look.text });
        kit::focus(ui, &look, &press, 19.0);
        press.on_hover_text(name).clicked()
    }

    /// A circle at rest, a rounded square while it plays.
    fn play_button(&self, ui: &Ui, c: egui::Pos2, going: Going) {
        let look = self.look;
        let on = going != Going::Not;
        let r = Rect::from_center_size(c, vec2(50.0, 50.0));
        let press = kit::press(ui, r, "play", if on { "Pause" } else { "Play" });
        let round = ui.ctx().animate_value_with_time(press.id.with("round"), if on { 16.0 } else { 25.0 }, 0.2);
        let side = if press.is_pointer_button_down_on() { 0.96 } else { 1.0 };
        kit::fill(ui.painter(), r.scale_from_center(side), round, look.text);
        kit::icon(ui.painter(), if on { icons::PAUSE } else { icons::PLAY }, c, 20.0, look.base);
        kit::focus(ui, &look, &press, round);
        // A song that takes a while to come: a light goes round the button.
        let slow = ui.ctx().animate_bool_with_time(press.id.with("slow"), going == Going::Soon, 0.4);
        if going == Going::Soon && slow >= 1.0 {
            let t = ui.input(|i| i.time) as f32 * 4.0;
            let arc = (0..=12).map(|k| c + 30.0 * egui::Vec2::angled(t + k as f32 * 0.1)).collect();
            ui.painter().add(egui::Shape::line(arc, egui::Stroke::new(2.5, look.accent)));
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
        if press.clicked() {
            self.play(Order::Toggle);
        }
    }

    fn volume_menu(&mut self, all: Rect, corner: egui::Pos2, volume: f32) {
        let ctx = self.ctx.clone();
        let id = egui::Id::unique("volume");
        // It rises by 8 points while it opens.
        let t = ctx.animate_bool_with_time_and_easing(id, self.volume, 0.18, egui::emath::easing::cubic_out);
        if !self.volume {
            return;
        }
        let look = self.look;
        let size = vec2(250.0, 84.0);
        let r = Align2::RIGHT_BOTTOM.anchor_size(corner + vec2(0.0, 8.0 * (1.0 - t)), size);
        egui::Area::new(id).order(Layer::Foreground).fixed_pos(r.min).constrain(false).fade_in(false).show(&ctx, |ui| {
            ui.set_clip_rect(all);
            let body = ui.allocate_rect(r, Sense::click());
            self.pane(ui, all, r, 1, 20.0, Panel::Menu);
            kit::line(ui.painter(), pos2(r.left() + 20.0, r.top() + 24.0), 150.0, "Volume", fonts::semi(15.0), look.text);
            let percent = format!("{} %", (volume * 100.0).round());
            ui.painter().text(pos2(r.right() - 20.0, r.top() + 24.0), Align2::RIGHT_CENTER, percent, fonts::body(14.0), look.sub);
            let track = Rect::from_center_size(pos2(r.center().x, r.top() + 56.0), vec2(size.x - 40.0, 24.0));
            if let Some(v) = kit::slider(ui, &look, track, "Volume", volume) {
                self.play(Order::Volume(v));
            }
            let away = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !body.rect.contains(p) && p.y < corner.y));
            if away || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.volume = false;
            }
        });
    }

    /// What just happened, in words, for a few seconds.
    pub fn toast(&mut self, all: Rect, page: Rect) {
        let ctx = self.ctx.clone();
        let now = ctx.input(|i| i.time);
        if let Some((n, text)) = &self.now.deck.trouble
            && *n != self.trouble
        {
            self.trouble = *n;
            self.said = Some((text.clone(), now + 8.0));
        }
        let Some((text, until)) = &self.said else { return };
        if now >= *until {
            self.said = None;
            return;
        }
        ctx.request_repaint_after(Duration::from_secs_f64(until - now));
        let look = self.look;
        let p = ctx.layer_painter(egui::LayerId::new(Layer::Foreground, egui::Id::unique("toast")));
        let font = fonts::semi(14.0);
        let most = (page.width() - 80.0).min(620.0);
        // Measured first: the pill is as large as its words.
        let unseen = p.with_clip_rect(Rect::NOTHING);
        let wide = unseen.layout_no_wrap(kit::visual(text).into_owned(), font.clone(), look.base).size().x.min(most);
        let height = kit::lines(&unseen, pos2(0.0, 0.0), wide + 1.0, 4, text, &font, look.base);
        let r = Align2::CENTER_BOTTOM.anchor_size(pos2(page.center().x, all.bottom() - 146.0), vec2(wide + 36.0, height + 22.0));
        kit::fill(&p, r, 21.0, look.text);
        kit::lines(&p, r.min + vec2(18.0, 11.0), wide + 1.0, 4, text, &font, look.base);
    }
}

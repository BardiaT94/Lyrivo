//! The bar: the song that is on, the buttons for it, and its line of verses.

use std::sync::Arc;
use std::time::Duration;

use egui::{Align2, Color32, Key, Modifiers, Order as Layer, Rect, Sense, Ui, pos2, vec2};
use model::{Rating, Track};
use player::queue::Repeat;

use crate::app::App;
use crate::backend::Command;
use crate::deck::{Going, Order};
use crate::edits::{Edit, UNDO_S, Undo};
use crate::glass::{self, Pane, Plate};
use crate::icons::{self, Icon};
use crate::menus::Menu;
use crate::theme::{Glass, Panel};
use crate::{fonts, kit, verses};

/// Below this width of the window, like, shuffle, repeat and the volume go. They are in the
/// song's menu, or on the keyboard.
const WIDE: f32 = 1100.0;
/// Below this one, the words on the buttons go.
const WORDS: f32 = 1330.0;
/// Below this one, the arrow for other playlists goes; the menu has it.
const ARROW: f32 = 900.0;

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
        let half = 29.0 + side * if wide { 2.0 } else { 1.0 };
        // The song gets two parts of the room that is left, the buttons on the right three,
        // or what they need.
        let free = inside.width() - 2.0 * half - 24.0;
        let end = self.bar_end(ui, all, inside, mid, song);
        let end = if wide { end.max(free * 0.6) } else { end };
        let c = pos2(inside.right() - end - 12.0 - half, mid);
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
        let opens = kit::press(ui, cover, "cover", if self.sheet.open { "Close the lyrics" } else { "Lyrics (L)" });
        kit::fill(ui.painter(), cover, 11.0, Color32::from_white_alpha((28.0 * kit::warmth(ui, &opens)) as u8));
        kit::focus(ui, &look, &opens, 11.0);
        if opens.clicked() {
            self.sheet.toggle();
        }
        let x = cover.right() + 12.0;
        let mut room = c.x - half - 12.0 - x;
        if wide {
            room -= 44.0;
            let liked = now.ratings.get(&song.id) == Some(&Rating::Like);
            let (icon, name) = if liked { (icons::LIKED, "Liked. Click to take it back") } else { (icons::LIKE, "Like") };
            if kit::round(ui, &look, pos2(x + room + 25.0, mid), icon, "like", name, liked, look.text).clicked() {
                self.edit(Edit::Rate((**song).clone(), if liked { Rating::None } else { Rating::Like }));
            }
        }
        let place = Rect::from_min_max(pos2(cover.left(), mid - 25.0), pos2(x + room, mid + 25.0));
        let over = ui.interact(place, ui.scope_id().with("who"), Sense::hover());
        kit::name(ui, &over, pos2(x, mid - 10.0), room, &song.title, fonts::semi(15.0), look.text);
        // Both names lead somewhere. Where there is too little room, the album gives way first.
        let y = mid + 11.0;
        let most = if song.album.is_some() { (room - 60.0).max(room * 0.62) } else { room };
        let used = self.artists(ui, pos2(x, y), most, &song.artists, 12.5, "bar's artist");
        if let Some(a) = &song.album
            && room - used > 50.0
        {
            let slash = kit::line(ui.painter(), pos2(x + used + 6.0, y), 10.0, "/", fonts::body(12.5), look.sub);
            self.album_link(ui, pos2(slash.right() + 6.0, y), x + room - slash.right() - 6.0, a, 12.5, "bar's album");
        }

        // The line. Cut out on its own, so that its moving draws nothing else again.
        let y = inside.bottom() - 10.0;
        let strip = Rect::from_min_max(pos2(inside.left(), y - 10.0), pos2(inside.right(), y + 10.0));
        let p = ui.painter().with_clip_rect(strip.expand2(vec2(3.0, 0.0)));
        let long = deck.length_ms >= 3_600_000;
        let label = if long { 60.0 } else { 40.0 };
        // When the music stops by itself, said where the song's end is.
        let stops = self.stops_in().map(|s| format!("stops {s}"));
        let beside = stops.as_ref().map_or(0.0, |s| p.layout_no_wrap(s.clone(), fonts::body(12.5), look.sub).size().x + 12.0);
        if let Some(s) = stops {
            p.text(pos2(strip.right() - label, y), Align2::RIGHT_CENTER, s, fonts::body(12.5), look.sub);
        }
        let line = Rect::from_min_max(pos2(strip.left() + label, strip.top()), pos2(strip.right() - label - beside, strip.bottom()));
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
        let pressed = |k| !typing && ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if pressed(Key::Space) {
            self.play(Order::Toggle);
        }
        if pressed(Key::M) {
            self.ask(Command::Mix((**song).clone()));
        }
        if pressed(Key::L) {
            self.sheet.toggle();
        }
        if pressed(Key::A) {
            self.add_click(song, Rect::from_center_size(pos2(inside.right() - 19.0, mid), vec2(38.0, 38.0)));
        }
    }

    /// Start mix, Add, the lyrics, the volume and the menu, from the right. It says how wide they are.
    fn bar_end(&mut self, ui: &Ui, all: Rect, inside: Rect, mid: f32, song: &Arc<Track>) -> f32 {
        const GAP: f32 = 4.0;
        let look = self.look;
        let mut x = inside.right();
        let at = pos2(x - 19.0, mid);
        if kit::round(ui, &look, at, icons::MORE, "more", "More", false, look.text).clicked() {
            let list = self.now.deck.list.clone();
            self.open_menu(Menu::Song { song: song.clone(), list, bar: true }, Rect::from_center_size(at, vec2(38.0, 38.0)));
        }
        x -= 38.0 + GAP;
        if all.width() >= WIDE {
            let volume = self.now.deck.volume;
            let at = pos2(x - 19.0, mid);
            let place = Rect::from_center_size(at, vec2(38.0, 38.0));
            let name = format!("Volume {} %", (volume * 100.0).round());
            let icon = if volume > 0.0 { icons::VOLUME } else { icons::MUTED };
            if kit::round(ui, &look, at, icon, "volume", &name, self.volume_open(), look.text).clicked() {
                self.open_menu(Menu::Volume, place);
            }
            let turned = ui.input(|i| i.smooth_scroll_delta().y);
            if turned != 0.0 && ui.rect_contains_pointer(place) {
                self.play(Order::Volume((volume + turned / 800.0).clamp(0.0, 1.0)));
            }
            x -= 38.0 + GAP;
        }
        let name = if self.sheet.open { "Close the lyrics (L)" } else { "Lyrics (L)" };
        if kit::round(ui, &look, pos2(x - 19.0, mid), icons::WORDS, "lyrics", name, self.sheet.open, look.text).clicked() {
            self.sheet.toggle();
        }
        x -= 38.0 + GAP;

        // Add, with an arrow for the other playlists.
        let words = all.width() >= WORDS;
        let on = self.in_add_list(&song.id);
        let title = self.now.add_list.as_ref().map(|a| a.title.clone());
        let label = match &title {
            Some(t) if on => format!("In {t}"),
            Some(t) => format!("Add to {t}"),
            None => "Add to a playlist".into(),
        };
        let font = fonts::semi(14.0);
        let measured = ui.painter().layout_no_wrap(kit::visual(&label).into_owned(), font.clone(), look.text).size().x;
        let text = if words { measured.min(130.0) } else { 0.0 };
        let main = if words { 57.0 + text } else { 44.0 };
        let arrow = if all.width() >= ARROW && title.is_some() { 34.0 } else { 0.0 };
        let split = Rect::from_min_max(pos2(x - main - arrow, mid - 22.0), pos2(x, mid + 22.0));
        kit::fill(ui.painter(), split, 22.0, look.veil(0.12));
        let button = split.with_max_x(split.left() + main);
        let tip = match &title {
            Some(t) if on => format!("Click to take it out of {t} (A)"),
            Some(t) => format!("Add to {t} (A)"),
            None => "Choose a playlist (A)".into(),
        };
        let press = kit::press(ui, button, "add", &tip);
        let round = |left: u8, right: u8| egui::CornerRadius { nw: left, sw: left, ne: right, se: right };
        let warm = look.veil(0.12 * kit::warmth(ui, &press));
        ui.painter().rect_filled(button, round(22, if arrow > 0.0 { 0 } else { 22 }), warm);
        let ink = if on { look.accent_text } else { look.text };
        let icon = if on { icons::ADDED } else { icons::ADD };
        kit::icon(ui.painter(), icon, pos2(button.left() + if words { 26.0 } else { 22.0 }, mid), 20.0, ink);
        if words {
            kit::line(ui.painter(), pos2(button.left() + 45.0, mid), text + 1.0, &label, font, ink);
        }
        kit::focus(ui, &look, &press, 22.0);
        if press.on_hover_text(kit::visual(&tip)).clicked() {
            self.add_click(song, button);
        }
        if arrow > 0.0 {
            let part = split.with_min_x(split.right() - arrow);
            let press = kit::press(ui, part, "other playlists", "Another playlist");
            ui.painter().rect_filled(part, round(0, 22), look.veil(0.12 * kit::warmth(ui, &press)));
            ui.painter().vline(part.left(), split.y_range(), egui::Stroke::new(1.0, look.veil(0.14)));
            kit::icon(ui.painter(), icons::DOWN, pos2(part.center().x - 2.0, mid), 18.0, look.text);
            kit::focus(ui, &look, &press, 10.0);
            if press.on_hover_text("Another playlist").clicked() {
                self.open_menu(Menu::Pick(song.clone()), part);
            }
        }
        x = split.left() - 2.0 * GAP;

        // The one filled button.
        let wide = if words { kit::icon_button_width(ui, "Start mix") } else { 46.0 };
        let clicked = if words {
            kit::icon_button(ui, &look, pos2(x - wide, mid - 22.0), icons::MIX, "Start mix", true).1
        } else {
            let r = Rect::from_min_size(pos2(x - wide, mid - 22.0), vec2(wide, 44.0));
            let press = kit::press(ui, r, "mix", "Start mix (M)");
            kit::fill(ui.painter(), r, 22.0, crate::theme::mix(look.fill, look.text, 0.14 * kit::warmth(ui, &press)));
            kit::icon(ui.painter(), icons::MIX, r.center(), 20.0, look.ink);
            kit::focus(ui, &look, &press, 22.0);
            press.on_hover_text("Start mix (M)").clicked()
        };
        if clicked {
            self.ask(Command::Mix((**song).clone()));
        }
        inside.right() - (x - wide)
    }

    /// Glass, or a plain panel, that floats over the page.
    pub fn pane(&mut self, ui: &Ui, all: Rect, rect: Rect, slot: usize, radius: f32, panel: Panel) {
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
        let pane = Pane { slot, plate, rim, blur: crate::theme::blur(g), dark: look.dark(), limit: look.core.limit(panel, g), shadow };
        ui.painter().add(self.panes[slot].shape(all, pane, glass::pane));
    }

    fn round_button(&self, ui: &Ui, at: egui::Pos2, icon: Icon, name: &str, on: bool) -> bool {
        kit::round(ui, &self.look, at, icon, icon, name, on, self.look.text).clicked()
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

    /// Words of the app's own, for a few seconds.
    pub fn say(&mut self, text: &str) {
        let until = self.ctx.input(|i| i.time) + 4.5;
        self.said = Some(Said { text: text.into(), until, undo: None });
    }

    /// What just happened, and Undo where there is one.
    pub fn toast(&mut self, all: Rect, page: Rect) {
        let ctx = self.ctx.clone();
        let now = ctx.input(|i| i.time);
        if let Some(n) = &self.now.news
            && n.number != self.heard
        {
            self.heard = n.number;
            // Time to read it, and all the time there is for Undo.
            let long = if n.undo.is_some() { UNDO_S } else { 3.0 + n.text.chars().count() as f64 * 0.05 };
            self.said = Some(Said { text: n.text.clone(), until: now + long, undo: n.undo.clone() });
        }
        let Some(Said { text, until, undo }) = self.said.clone() else { return };
        if now >= until {
            self.said = None;
            return;
        }
        ctx.request_repaint_after(Duration::from_secs_f64(until - now));
        let look = self.look;
        let p = ctx.layer_painter(egui::LayerId::new(Layer::Foreground, egui::Id::unique("toast")));
        let font = fonts::semi(14.0);
        let button = if undo.is_some() { 74.0 } else { 0.0 };
        let most = (page.width() - 80.0 - button).min(620.0);
        // Measured first: the pill is as large as its words.
        let unseen = p.with_clip_rect(Rect::NOTHING);
        let wide = unseen.layout_no_wrap(kit::visual(&text).into_owned(), font.clone(), look.base).size().x.min(most);
        let height = kit::lines(&unseen, pos2(0.0, 0.0), wide + 1.0, 4, &text, &font, look.base);
        let size = vec2(wide + 36.0 + button, height + 22.0);
        let r = Align2::CENTER_BOTTOM.anchor_size(pos2(page.center().x, all.bottom() - 146.0), size);
        egui::Area::new(egui::Id::unique("toast")).order(Layer::Foreground).fixed_pos(r.min).constrain(false).fade_in(false).show(&ctx, |ui| {
            ui.set_clip_rect(all);
            ui.allocate_rect(r, Sense::click());
            kit::fill(ui.painter(), r, 21.0, look.text);
            kit::lines(ui.painter(), r.min + vec2(18.0, 11.0), wide + 1.0, 4, &text, &font, look.base);
            let Some(undo) = undo else { return };
            let b = Rect::from_center_size(pos2(r.right() - 42.0, r.center().y), vec2(66.0, 30.0));
            let press = kit::press(ui, b, "undo", "Undo");
            kit::fill(ui.painter(), b, 15.0, look.base.gamma_multiply(0.18 + 0.12 * kit::warmth(ui, &press)));
            ui.painter().text(b.center(), Align2::CENTER_CENTER, "Undo", fonts::semi(14.0), look.base);
            kit::focus(ui, &look, &press, 15.0);
            if press.clicked() {
                self.said = None;
                self.edit(Edit::Undo(undo));
            }
        });
    }
}

/// Words at the bottom of the page.
#[derive(Clone)]
pub struct Said {
    text: String,
    until: f64,
    undo: Option<Undo>,
}

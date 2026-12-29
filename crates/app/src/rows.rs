//! Songs as rows, the same on every page.

use std::sync::Arc;

use egui::{Align2, Color32, Pos2, Rect, Sense, Ui, pos2, vec2};
use model::{Added, Track};

use crate::app::App;
use crate::backend::Command;
use crate::deck::{Going, Order};
use crate::icons;
use crate::menus::Menu;
use crate::{fonts, kit};

pub const ROW: f32 = 56.0;

/// What a page wants of its rows.
#[derive(Clone, Copy)]
pub struct Rows<'a> {
    /// The playlist they are from.
    pub list: Option<&'a str>,
    /// Several people put songs there: say who, and when.
    pub shared: bool,
    /// Name the album. Not on its own page.
    pub album: bool,
    /// At most so many of the songs are shown; all of them are played.
    pub most: usize,
    /// They are what comes next: a click goes on to that song.
    pub next: bool,
}

impl Default for Rows<'_> {
    fn default() -> Self {
        Rows { list: None, shared: false, album: true, most: usize::MAX, next: false }
    }
}

impl App {
    /// Rows from `at` down, and where they end. Only those in sight are laid out, however
    /// many there are. `name` tells them from other rows on the page.
    pub fn rows(&mut self, ui: &mut Ui, at: Pos2, width: f32, name: &str, songs: &Arc<Vec<Track>>, how: Rows) -> f32 {
        let count = songs.len().min(how.most);
        let all = Rect::from_min_size(at, vec2(width, count as f32 * ROW));
        let ui = kit::part(ui, all, name);
        let seen = ui.clip_rect();
        let first = ((seen.top() - at.y) / ROW).floor().max(0.0) as usize;
        let last = (((seen.bottom() - at.y) / ROW).ceil().max(0.0) as usize).min(count);
        for k in first..last {
            let r = Rect::from_min_size(pos2(at.x, at.y + k as f32 * ROW), vec2(width, ROW));
            if self.row(&ui, r, &songs[k], k, how) {
                self.ask(Command::Play(if how.next { Order::Jump(k) } else { Order::Play { songs: songs.clone(), at: Some(k), list: how.list.map(str::to_owned) } }));
            }
        }
        all.bottom()
    }

    /// One song. Its cover plays it, and so does a double click anywhere on it; `true` when
    /// somebody did that.
    fn row(&mut self, ui: &Ui, r: Rect, t: &Track, k: usize, how: Rows) -> bool {
        let look = self.look;
        let now = self.now.clone();
        let on = now.deck.song.as_ref().is_some_and(|s| s.id == t.id);
        let whole = ui.interact(r, ui.scope_id().with(("row", k)), Sense::click());
        let cover = Rect::from_min_size(r.min + vec2(6.0, 6.0), vec2(44.0, 44.0));
        let going = on && now.deck.going != Going::Not;
        let press = kit::press(ui, cover, ("cover", k), &format!("{} {}", if going { "Pause" } else { "Play" }, t.title));
        let warm = ui.ctx().animate_bool_with_time(whole.id.with("warm"), whole.contains_pointer(), 0.15);
        kit::fill(ui.painter(), r, 14.0, if on { look.accent.gamma_multiply(0.20) } else { look.veil(0.07 * warm) });
        self.cover(ui, cover, 9.0, t.cover.as_deref());
        // What a click on the cover does, for the row under the mouse and the song that is on.
        let shown = warm.max(press.has_focus() as u8 as f32).max(on as u8 as f32);
        if shown > 0.0 {
            kit::fill(ui.painter(), cover, 9.0, Color32::from_black_alpha((130.0 * shown) as u8));
            let icon = if going { icons::PAUSE } else { icons::PLAY };
            kit::icon(ui.painter(), icon, cover.center(), 20.0, Color32::WHITE.gamma_multiply(shown));
        }
        kit::focus(ui, &look, &press, 9.0);
        let p = ui.painter();
        let mid = r.center().y;
        if let Some(s) = t.duration_s {
            p.text(pos2(r.right() - 12.0, mid), Align2::RIGHT_CENTER, kit::clock(s), fonts::body(14.0), look.sub);
        }
        let x = cover.right() + 14.0;
        let mut end = r.right() - 12.0 - 48.0 - 14.0;
        // Mix, Add and the menu; in a narrow window the menu has the mix.
        let narrow = end - x < 420.0;
        let mut spot = pos2(end - 19.0, mid);
        let song = || Arc::new(t.clone());
        let anchor = |c| Rect::from_center_size(c, vec2(38.0, 38.0));
        if kit::round(ui, &look, spot, icons::MORE, ("more", k), "More", false, look.sub).clicked() {
            self.open_menu(Menu::Song { song: song(), list: how.list.map(str::to_owned), bar: false }, anchor(spot));
        }
        spot.x -= 40.0;
        let has = self.in_add_list(&t.id);
        let name = match &now.add_list {
            Some(a) if has => format!("In {}. Click to take it out", a.title),
            Some(a) => format!("Add to {}", a.title),
            None => "Add to a playlist".into(),
        };
        let (icon, color) = if has { (icons::ADDED, look.accent_text) } else { (icons::ADD, look.sub) };
        if kit::round(ui, &look, spot, icon, ("add", k), &name, false, color).clicked() {
            self.add_click(&song(), anchor(spot));
        }
        if !narrow {
            spot.x -= 40.0;
            if kit::round(ui, &look, spot, icons::MIX, ("mix", k), "Start mix", false, look.sub).clicked() {
                self.ask(Command::Mix(t.clone()));
            }
        }
        end = spot.x - 19.0 - 14.0;
        if how.shared && !narrow {
            // A face and the day; where there is little room, the face alone.
            let width = if end - x > 540.0 { 122.0 } else { 24.0 };
            let place = Rect::from_min_max(pos2(end - width, r.top()), pos2(end, r.bottom()));
            self.added(ui, place, &t.added, k);
            end -= width + 14.0;
        }
        let room = end - x;
        // The album has a column of its own where there is room for it.
        let wide = room > 440.0 && how.album;
        let name = if wide { (room - 14.0) * 1.3 / 2.3 } else { room };
        kit::name(ui, &whole, pos2(x, mid - 10.0), name, &t.title, fonts::semi(14.0), look.text);
        self.artists(ui, pos2(x, mid + 10.0), name, &t.artists, 14.0, ("by", k));
        if let Some(a) = t.album.as_ref().filter(|_| wide && how.album) {
            self.album_link(ui, pos2(x + name + 14.0, mid), room - name - 14.0, a, 14.0, ("of", k));
        }
        if press.clicked() && on {
            self.ask(Command::Play(Order::Toggle));
            return false;
        }
        press.clicked() || whole.double_clicked()
    }

    /// Who put a song into the playlist, and when.
    fn added(&mut self, ui: &Ui, r: Rect, a: &Added, k: usize) {
        const FACE: f32 = 24.0;
        let look = self.look;
        let when = a.at.and_then(|t| chrono::DateTime::from_timestamp(t as i64, 0)).map(|t| t.with_timezone(&chrono::Local));
        let face = Rect::from_min_size(pos2(r.left(), r.center().y - FACE / 2.0), vec2(FACE, FACE));
        if let Some(by) = &a.by {
            if by.picture.is_some() {
                self.cover(ui, face, FACE / 2.0, by.picture.as_deref());
            } else {
                kit::fill(ui.painter(), face, FACE / 2.0, look.accent.gamma_multiply(0.30));
                let first: String = by.name.chars().take(1).collect();
                ui.painter().text(face.center(), Align2::CENTER_CENTER, first.to_uppercase(), fonts::semi(12.5), look.text);
            }
        }
        if let Some(t) = &when
            && r.width() > FACE
        {
            let day = kit::day(t, &chrono::Local::now());
            kit::line(ui.painter(), pos2(face.right() + 8.0, r.center().y), r.right() - face.right() - 8.0, &day, fonts::body(12.5), look.sub);
        }
        let said = match (&a.by, &when) {
            (Some(p), Some(t)) => format!("Added by {}\n{}", kit::visual(&p.name), kit::moment(t)),
            (Some(p), None) => format!("Added by {}", kit::visual(&p.name)),
            (None, Some(t)) => format!("Added {}", kit::moment(t)),
            (None, None) => return,
        };
        ui.interact(r, ui.scope_id().with(("added", k)), Sense::hover()).on_hover_text(said);
    }
}

//! The concerts that are to come: each a small ticket with its day, its city and its hall. A
//! click opens the seller's page in the browser.

use std::sync::Arc;

use egui::{Align2, Pos2, Rect, Ui, pos2, vec2};
use lyrivo_core::concerts::{Concert, FAR, Near, Part, Tour, distance, names, summary};
use model::Link;

use crate::app::{App, Page, title};
use crate::backend::{Command, Reading, Who};
use crate::icons;
use crate::menus::Menu;
use crate::{fonts, kit};

const TICKET: egui::Vec2 = vec2(276.0, 78.0);
const GAP: f32 = 10.0;
const FACE: f32 = 44.0;
/// Artists without a concert that are named.
const NAMED: usize = 8;
/// Settings take a place once nobody typed for this many seconds.
const PAUSE: f64 = 1.0;

/// The place in Settings while somebody types it, and since when it is not asked for.
#[derive(Default)]
pub struct Typed {
    text: Option<String>,
    since: Option<f64>,
    /// What was known when it was asked for: anything else is the answer.
    before: Option<Arc<Near>>,
}

impl App {
    pub fn concerts_page(&mut self, ui: &mut Ui, at: Pos2, width: f32) -> f32 {
        let look = self.look;
        let all = self.now.concerts.clone();
        let mut y = title(ui, &look, at, "Concerts") + 4.0;
        let from = "Tickets from Ticketmaster, Bandsintown and others, through YouTube";
        let how_far = match all.reading {
            Reading::Yes if all.of > 0 => format!("Asking about artist {} of {}", (all.done + 1).min(all.of), all.of),
            Reading::Yes => "Looking for concerts".to_owned(),
            _ => from.to_owned(),
        };
        y = self.note(ui, pos2(at.x, y), width, &how_far);
        if let Reading::Failed(why) = &all.reading {
            y = self.trouble(ui, pos2(at.x, y + 14.0), width, why, Command::Concerts);
        }

        y = self.heading(ui, pos2(at.x, y), width, "Artists you follow");
        let someone = matches!(self.now.who, Who::Someone(_));
        y = match all.follows {
            _ if !someone => self.note(ui, pos2(at.x, y), width, "Sign in, and the concerts of the artists you follow come here."),
            None => self.note(ui, pos2(at.x, y), width, "Reading whom you follow"),
            Some(0) => self.note(ui, pos2(at.x, y), width, "You follow nobody yet. Open the page of an artist and press Follow: all their concerts come here, wherever they are."),
            Some(_) => self.part(ui, pos2(at.x, y), width, "followed", &all.followed),
        };
        y = self.heading(ui, pos2(at.x, y), width, "Artists you hear most");
        y = if all.heard == Part::default() && all.reading != Reading::Yes {
            self.note(ui, pos2(at.x, y), width, "Listen for a while, and the artists you hear most come here.")
        } else {
            self.part(ui, pos2(at.x, y), width, "heard", &all.heard)
        };

        let near = self.now.near.clone().unwrap_or_default();
        let name = if near.place.is_empty() { "More near you".to_owned() } else { format!("More near {}", near.place) };
        let change;
        (y, change) = self.heading_with(ui, pos2(at.x, y), width, &name, if near.place.is_empty() { "Choose your city" } else { "Change" });
        if change {
            self.go(Page::Settings);
            (self.place.text, self.to_place) = (None, true);
        }
        if near.place.is_empty() {
            self.note(ui, pos2(at.x, y), width, "Say in Settings where you are, and other artists who play near you come here. It stays on this computer.")
        } else if all.others.tours.is_empty() {
            let far = FAR.iter().find(|f| f.0 == near.miles).map_or("", |f| f.1);
            let within = if near.miles.is_some() { format!(" within {far}") } else { String::new() };
            self.note(ui, pos2(at.x, y), width, &format!("Nothing{within} so far. Each time you look here, a few more artists of your playlists and artists like yours are looked up."))
        } else {
            self.part(ui, pos2(at.x, y), width, "others", &all.others)
        }
    }

    fn part(&mut self, ui: &mut Ui, at: Pos2, width: f32, id: &str, part: &Part) -> f32 {
        let look = self.look;
        let mut y = at.y;
        for (k, t) in part.tours.iter().enumerate() {
            y += if k > 0 { 26.0 } else { 0.0 };
            let mut ui = kit::part(ui, ui.max_rect(), (id, &t.act.name));
            let head = Rect::from_min_size(pos2(at.x, y), vec2(width, FACE));
            if ui.is_rect_visible(head) {
                let face = Rect::from_min_size(head.min, vec2(FACE, FACE));
                self.cover(&ui, face, FACE / 2.0, t.act.picture.as_deref());
                let x = face.right() + 14.0;
                let by = Link { name: t.act.name.clone(), id: t.act.id.clone() };
                let font = fonts::semi(17.0);
                let wide = ui.painter().layout_no_wrap(kit::visual(&by.name).into_owned(), font.clone(), look.text).size().x.min(head.right() - x);
                let r = Rect::from_center_size(pos2(x + wide / 2.0, y + 12.0), vec2(wide, 24.0));
                let press = kit::press(&ui, r, "artist", &format!("Artist {}", by.name));
                kit::name(&ui, &press, pos2(x, r.center().y), head.right() - x, &by.name, font, look.text);
                if press.hovered() {
                    ui.painter().hline(r.left()..=r.right(), r.center().y + 10.0, egui::Stroke::new(1.0, look.sub));
                }
                kit::focus(&ui, &look, &press, 4.0);
                kit::line(ui.painter(), pos2(x, y + 33.0), head.right() - x, &summary(t), fonts::body(13.0), look.sub);
                if press.clicked() {
                    self.open_artist(&by);
                }
            }
            y = self.tickets(&mut ui, pos2(at.x, head.bottom() + 12.0), width, t);
        }
        if !part.quiet.is_empty() {
            let words = format!("No concerts now: {}", names(&part.quiet, NAMED));
            y = self.note(ui, pos2(at.x, y + if part.tours.is_empty() { 0.0 } else { 22.0 }), width, &words);
        } else if part.tours.is_empty() {
            y = self.note(ui, at, width, "Looking for concerts");
        }
        y
    }

    /// All concerts of an artist, side by side. It says where they end.
    pub fn tickets(&mut self, ui: &mut Ui, at: Pos2, width: f32, t: &Tour) -> f32 {
        let columns = ((width + GAP) / (TICKET.x + GAP)).floor().max(1.0);
        let size = vec2((width - GAP * (columns - 1.0)) / columns, TICKET.y);
        for (k, c) in t.all.iter().enumerate() {
            let (col, row) = (k % columns as usize, k / columns as usize);
            let r = Rect::from_min_size(at + vec2(col as f32, row as f32) * (size + vec2(GAP, GAP)), size);
            if ui.is_rect_visible(r) {
                self.ticket(ui, r, c, k);
            }
        }
        let bottom = at.y + (t.all.len() as f32 / columns).ceil() * (size.y + GAP) - GAP;
        if !t.cut {
            return bottom;
        }
        self.note(ui, pos2(at.x, bottom + 10.0), width, "YouTube shows no more than these. On a long tour there can be later ones.")
    }

    fn ticket(&mut self, ui: &Ui, r: Rect, c: &Concert, k: usize) {
        const DAY: f32 = 58.0;
        let look = self.look;
        let whole = format!("{}, {}, {}", c.date.format("%A, %B %-d, %Y"), c.time, if c.venue.is_empty() { &c.city } else { &c.venue });
        let press = kit::press(ui, r, ("ticket", k), &format!("Tickets, {}, {whole}", c.city));
        let warm = kit::warmth(ui, &press);
        let p = ui.painter();
        kit::fill(p, r, 16.0, look.veil(0.06 + 0.06 * warm));
        // The day, on the part of a ticket that is torn off.
        let day = Rect::from_min_size(r.min + vec2(8.0, 8.0), vec2(DAY, r.height() - 16.0));
        kit::fill(p, day, 11.0, if c.near { look.accent.gamma_multiply(0.30) } else { look.veil(0.08) });
        let x = day.center().x;
        p.text(pos2(x, day.top() + 16.0), Align2::CENTER_CENTER, c.date.format("%b"), fonts::semi(13.0), if c.near { look.text } else { look.sub });
        p.text(pos2(x, day.top() + 40.0), Align2::CENTER_CENTER, c.date.format("%-d"), fonts::bold(23.0), look.text);
        let x = day.right() + 13.0;
        let room = r.right() - 12.0 - x;
        let y = r.center().y;
        kit::name(ui, &press, pos2(x, y - 21.0), room, if c.city.is_empty() { &c.venue } else { &c.city }, fonts::semi(14.5), look.text);
        kit::line(p, pos2(x, y), room, if c.city.is_empty() { "" } else { &c.venue }, fonts::body(13.0), look.sub);
        let time = format!("{} {}", c.date.format("%a"), c.time);
        let said = kit::line(p, pos2(x, y + 20.0), room, time.trim(), fonts::body(13.0), look.sub);
        // In the first two parts it only marks what is near, and leaves nothing out.
        if let Some(miles) = c.miles.filter(|_| c.near) {
            let words = distance(miles);
            let from = said.right() + 10.0;
            kit::icon(p, icons::PLACE, pos2(from + 7.0, y + 20.0), 15.0, look.accent_text);
            kit::line(p, pos2(from + 18.0, y + 20.0), r.right() - 12.0 - from - 18.0, &words, fonts::semi(13.0), look.accent_text);
        }
        kit::focus(ui, &look, &press, 16.0);
        let clicked = press.clicked();
        let sellers = c.sellers.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ");
        press.on_hover_text(format!("{whole}\n{}", if sellers.is_empty() { "No tickets on offer now".to_owned() } else { format!("Tickets: {sellers}") }));
        if clicked {
            match &c.sellers[..] {
                [] => self.say("There are no tickets on offer now"),
                [one] => self.open_link(&one.url),
                several => {
                    let at = ui.input(|i| i.pointer.interact_pos()).unwrap_or(r.center());
                    self.open_menu(Menu::Tickets(several.to_vec()), Rect::from_min_size(at, egui::Vec2::ZERO));
                }
            }
        }
    }

    /// The field for the place, as wide as `r`, and what to say about it.
    pub fn place_field(&mut self, ui: &mut Ui, r: Rect) {
        const HINT: &str = "City or ZIP code";
        let look = self.look;
        let id = egui::Id::unique(HINT);
        if std::mem::take(&mut self.to_place) {
            ui.memory_mut(|m| m.request_focus(id));
            ui.scroll_to_rect(r.expand(80.0), Some(egui::Align::Center));
        }
        let now = ui.input(|i| i.time);
        let known = self.now.near.as_ref().map(|n| n.place.clone()).unwrap_or_default();
        let mut text = self.place.text.clone().unwrap_or(known);
        if kit::field(ui, &look, r, icons::PLACE, HINT, &mut text) {
            (self.place.text, self.place.since) = (Some(text.clone()), Some(now));
        }
        let left = self.place.since.map(|s| s + PAUSE - now);
        let focus = ui.memory(|m| m.has_focus(id));
        match left {
            Some(l) if l > 0.0 && focus && !ui.input(|i| i.key_pressed(egui::Key::Enter)) => ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(l)),
            Some(_) => {
                (self.place.since, self.place.before) = (None, self.now.near.clone());
                self.ask(Command::Near(text));
            }
            // Its whole name stands there once the field is left; what is no place stays.
            None => {
                let answered = |n: &Arc<Near>| n.wrong.is_none() && !self.place.before.as_ref().is_some_and(|b| Arc::ptr_eq(b, n));
                if !focus && self.now.near.as_ref().is_some_and(answered) {
                    self.place.text = None;
                }
            }
        }
    }

    /// What Settings say about the place.
    pub fn place_note(&self) -> String {
        let near = self.now.near.clone().unwrap_or_default();
        match (&near.wrong, near.place.as_str()) {
            (Some(w), _) => format!("No place is called “{w}” here. Try a larger city, or add the state or the country."),
            (_, "") => "For concerts near you. It stays on this computer".into(),
            (_, place) => format!("{place}. It stays on this computer"),
        }
    }
}

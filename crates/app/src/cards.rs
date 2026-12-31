//! What the pages share: headings, names that lead to artists and albums, and cards in a
//! strip that moves sideways.

use egui::{Color32, Pos2, Rect, Sense, Ui, pos2, vec2};
use lyrivo_core::pages::starts_mix;
use model::{Card, Kind, Link};

use crate::app::{App, Page};
use crate::backend::Command;
use crate::icons;
use crate::{fonts, kit};

/// The cover at the head of a page.
pub const HEAD: f32 = 140.0;
const CARD: f32 = 148.0;
const GAP: f32 = 14.0;
/// A card with its two lines.
const TALL: f32 = CARD + 48.0;

impl App {
    /// The picture and the name at the top of a page. It says where the words begin, and
    /// the middle of the line under the name.
    pub fn head(&mut self, ui: &Ui, at: Pos2, width: f32, cover: Option<&str>, round: bool, name: &str) -> (f32, f32) {
        let look = self.look;
        let (place, radius) = (Rect::from_min_size(at, vec2(HEAD, HEAD)), if round { HEAD / 2.0 } else { 16.0 });
        self.cover(ui, place, radius, cover);
        self.enlarges(ui, place, radius, cover, name, "");
        let x = at.x + HEAD + 22.0;
        let room = width - HEAD - 22.0;
        let size = match name.chars().count() {
            0..=34 => 30.0,
            35..=70 => 23.0,
            _ => 19.0,
        };
        // First only measured, to stand in the middle beside the cover.
        let font = fonts::bold(size);
        let unseen = ui.painter().with_clip_rect(Rect::NOTHING);
        let height = kit::lines(&unseen, pos2(x, 0.0), room, 3, name, &font, look.text);
        let y = at.y + (HEAD - height - 84.0).max(0.0) / 2.0;
        (x, kit::lines(ui.painter(), pos2(x, y), room, 3, name, &font, look.text) + 14.0)
    }

    /// The name of a part of a page; what comes under it begins where this says.
    pub fn heading(&self, ui: &Ui, at: Pos2, width: f32, name: &str) -> f32 {
        kit::line(ui.painter(), pos2(at.x, at.y + 42.0), width, name, fonts::semi(19.0), self.look.text);
        at.y + 66.0
    }

    /// The same with a quiet button at its right end.
    pub fn heading_with(&self, ui: &mut Ui, at: Pos2, width: f32, name: &str, more: &str) -> (f32, bool) {
        let wide = ui.painter().layout_no_wrap(more.to_owned(), fonts::semi(14.0), self.look.text).size().x.ceil() + 28.0;
        let r = Rect::from_min_size(pos2(at.x + width - wide, at.y + 26.0), vec2(wide, 32.0));
        let below = self.heading(ui, at, width - wide - 12.0, name);
        // Several parts of a page have the same word there.
        (below, kit::button(&kit::part(ui, r, name), &self.look, r, more, false))
    }

    // ---- names that lead somewhere

    pub fn open_artist(&mut self, a: &Link) {
        match a.id.as_ref().filter(|id| id.starts_with("UC") || cfg!(feature = "demo")) {
            Some(id) => self.go(Page::Artist(id.clone())),
            // YouTube did not say who that is: a search finds them.
            None => self.search_for(&a.name),
        }
    }

    pub fn open_album(&mut self, a: &Link) {
        match &a.id {
            Some(id) => self.go(Page::Album(id.clone())),
            None => self.search_for(&a.name),
        }
    }

    /// The artists of a song, each a link. It says how wide they are.
    pub fn artists(&mut self, ui: &Ui, at: Pos2, width: f32, all: &[Link], size: f32, id: impl std::hash::Hash + std::fmt::Debug) -> f32 {
        let look = self.look;
        let mut x = at.x;
        let end = at.x + width;
        let mut open = None;
        for (k, a) in all.iter().enumerate() {
            if k > 0 {
                let comma = kit::line(ui.painter(), pos2(x, at.y), (end - x).max(0.0), ", ", fonts::body(size), look.sub);
                x = comma.right();
            }
            // Less than a few letters says nothing.
            if end - x < 16.0 {
                break;
            }
            let (wide, clicked) = kit::link(ui, &look, pos2(x, at.y), end - x, &a.name, size, (&id, k), "Artist");
            x += wide;
            if clicked {
                open = Some(a.clone());
            }
        }
        if let Some(a) = open {
            self.open_artist(&a);
        }
        x.min(end) - at.x
    }

    pub fn album_link(&mut self, ui: &Ui, at: Pos2, width: f32, a: &Link, size: f32, id: impl std::hash::Hash + std::fmt::Debug) {
        if kit::link(ui, &self.look, at, width, &a.name, size, (&id, "album"), "Album").1 {
            self.open_album(a);
        }
    }

    // ---- cards

    /// Cards side by side under a heading. It says where they end.
    pub fn strip(&mut self, ui: &mut Ui, at: Pos2, width: f32, name: &str, cards: &[Card]) -> f32 {
        let top = self.heading(ui, at, width - 90.0, name);
        self.strip_below(ui, pos2(at.x, top), width, name, cards)
    }

    /// The same under a heading that is there already, with the arrows on its line.
    pub fn strip_below(&mut self, ui: &mut Ui, at: Pos2, width: f32, name: &str, cards: &[Card]) -> f32 {
        self.strip_with(ui, at, width, name, cards, at.y - 24.0)
    }

    /// The same with the arrows at this height.
    pub fn strip_with(&mut self, ui: &mut Ui, at: Pos2, width: f32, name: &str, cards: &[Card], arrows: f32) -> f32 {
        let look = self.look;
        let r = Rect::from_min_size(at, vec2(width, TALL));
        let all = cards.len() as f32 * (CARD + GAP) - GAP;
        if !ui.is_rect_visible(r.with_min_y(arrows - 26.0)) {
            return r.bottom();
        }
        let mut part = kit::part(ui, r, ("strip", name));
        // A little wider than the cards, for the ring of the keyboard.
        part.set_clip_rect(r.expand(5.0).intersect(ui.clip_rect()));
        let id = part.scope_id().with("move");
        let push = part.data_mut(|d| d.remove_temp::<f32>(id)).unwrap_or(0.0);
        let hidden = egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
        let out = egui::ScrollArea::horizontal().id_salt("cards").auto_shrink(false).scroll_bar_visibility(hidden).show(&mut part, |ui| {
            if push != 0.0 {
                ui.scroll_with_delta_animation(vec2(-push, 0.0), egui::style::ScrollAnimation::duration(0.3));
            }
            let left = ui.max_rect().min;
            ui.allocate_rect(Rect::from_min_size(left, vec2(all, TALL)), Sense::hover());
            for (k, c) in cards.iter().enumerate() {
                let r = Rect::from_min_size(left + vec2(k as f32 * (CARD + GAP), 0.0), vec2(CARD, TALL));
                if ui.is_rect_visible(r) {
                    self.card(ui, r, c, k);
                }
            }
        });
        let (from, most) = (out.state.clamped_offset().x, all - width);
        if most > 1.0 {
            let y = arrows;
            // As many cards on as fit, but the one that is cut comes again.
            let step = ((width / (CARD + GAP)).floor().max(1.0)) * (CARD + GAP);
            for (icon, words, x, by, able) in [
                (icons::BACK, "Back", width - 60.0, -step, from > 1.0),
                (icons::FORWARD, "More", width - 19.0, step, from < most - 1.0),
            ] {
                if !able {
                    kit::icon(ui.painter(), icon, pos2(at.x + x, y), 20.0, look.veil(0.25));
                } else if kit::round(ui, &look, pos2(at.x + x, y), icon, (name, words), words, false, look.sub).clicked() {
                    ui.data_mut(|d| d.insert_temp(id, by));
                    ui.ctx().request_repaint();
                }
            }
        }
        r.bottom()
    }

    fn card(&mut self, ui: &Ui, r: Rect, c: &Card, k: usize) {
        let look = self.look;
        let press = kit::press(ui, r, ("card", k), &c.title);
        let inside = press.contains_pointer();
        let warm = ui.ctx().animate_bool_with_time(press.id.with("lit"), inside, 0.15);
        let cover = Rect::from_min_size(r.min, vec2(CARD, CARD));
        let round = c.kind == Kind::Artist;
        let mixes = starts_mix(c);
        let radius = if round { CARD / 2.0 } else { 14.0 };
        self.cover(ui, cover, radius, c.cover.as_deref());
        kit::fill(ui.painter(), cover, radius, Color32::from_white_alpha((14.0 * warm) as u8));
        kit::focus(ui, &look, &press.clone().with_new_rect(cover), radius);
        let mut played = false;
        if !round {
            // Its own button, so that one click plays it without opening it.
            let c = cover.right_bottom() - vec2(28.0, 28.0);
            let (icon, name) = if mixes { (icons::MIX, "Start mix") } else { (icons::PLAY, "Play") };
            let play = kit::press(ui, Rect::from_center_size(c, vec2(40.0, 40.0)), ("play", k), name);
            // A mix always shows that it is one: its cover is that of the song it begins with.
            let shown = if mixes { 1.0 } else { warm.max(play.has_focus() as u8 as f32) };
            if shown > 0.0 {
                let side = if play.is_pointer_button_down_on() { 19.0 } else { 20.0 };
                ui.painter().circle_filled(c, side, look.fill.gamma_multiply(shown));
                kit::icon(ui.painter(), icon, c, 20.0, look.ink.gamma_multiply(shown));
                kit::focus(ui, &look, &play, 20.0);
            }
            played = play.clicked();
        }
        let y = cover.bottom() + 18.0;
        kit::name(ui, &press, pos2(r.left(), y), CARD, &c.title, fonts::semi(14.0), look.text);
        kit::line(ui.painter(), pos2(r.left(), y + 19.0), CARD, &c.subtitle, fonts::body(12.5), look.sub);
        let play = |shuffled| Command::PlayCard { card: c.clone(), shuffled };
        if played {
            self.ask(play(false));
        } else if press.clicked() {
            match c.kind {
                Kind::Playlist => self.go(Page::List(c.id.clone())),
                Kind::Album => self.go(Page::Album(c.id.clone())),
                Kind::Artist => self.go(Page::Artist(c.id.clone())),
                Kind::Song => self.ask(play(false)),
            }
        }
    }

    /// A quiet line, for what is on its way or not there.
    pub fn note(&self, ui: &Ui, at: Pos2, width: f32, words: &str) -> f32 {
        kit::lines(ui.painter(), at, width.min(620.0), 4, words, &fonts::body(14.0), self.look.sub)
    }

    /// What went wrong, and a button to try again.
    pub fn trouble(&mut self, ui: &mut Ui, at: Pos2, width: f32, why: &str, again: Command) -> f32 {
        let bottom = kit::lines(ui.painter(), pos2(at.x, at.y + 10.0), width - 126.0, 4, why, &fonts::body(14.0), self.look.text);
        let r = Rect::from_min_size(pos2(at.x + width - 110.0, at.y), vec2(110.0, 38.0));
        if kit::button(&kit::part(ui, r, format!("{again:?}")), &self.look, r, "Try again", false) {
            self.ask(again);
        }
        bottom.max(at.y + 38.0)
    }
}

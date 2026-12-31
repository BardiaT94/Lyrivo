//! Home: where the music stopped, mixes from loved songs, what was heard lately, what
//! YouTube suggests, and the charts.

use std::sync::Arc;

use chrono::Timelike;
use egui::{Pos2, Rect, Sense, Ui, pos2, vec2};

use crate::app::{App, Page, title};
use crate::backend::{Command, Reading, Who};
use crate::deck::{Going, Order};
use crate::icons;
use crate::menus::Menu;
use crate::pages::Mix;
use crate::rows::Rows;
use crate::{fonts, kit};

/// Songs under "Played recently" here; their own page has the others.
const RECENT: usize = 5;

impl App {
    pub fn home(&mut self, ui: &mut Ui, at: Pos2, width: f32) -> f32 {
        let look = self.look;
        let hour = chrono::Local::now().hour();
        let greeting = match hour {
            5..=11 => "Good morning",
            12..=17 => "Good afternoon",
            _ => "Good evening",
        };
        let greeting = match &self.now.who {
            Who::Someone(a) => a.first_name().map_or_else(|| greeting.to_owned(), |n| format!("{greeting}, {n}")),
            _ => greeting.to_owned(),
        };
        let mut y = title(ui, &look, at, &greeting);
        y = self.who_is_there(ui, pos2(at.x, y), width);
        y = self.go_on(ui, pos2(at.x, y), width);

        let home = self.now.home.clone();
        if !home.loved.is_empty() {
            y = self.heading(ui, pos2(at.x, y), width, "Mixes from songs you love");
            for m in &home.loved {
                self.thread(ui, Rect::from_min_size(pos2(at.x, y), vec2(width, 78.0)), m);
                y += 78.0;
            }
        }
        if !home.recent.is_empty() {
            let (top, all) = self.heading_with(ui, pos2(at.x, y), width, "Played recently", "All");
            y = self.rows(ui, pos2(at.x, top), width, "recent", &home.recent, Rows { most: RECENT, ..Default::default() });
            if all {
                self.go(Page::Recent);
            }
        }
        if !home.albums.is_empty() {
            y = self.strip(ui, pos2(at.x, y), width, "Albums you heard", &home.albums);
        }
        for s in &home.shelves {
            y = self.strip(ui, pos2(at.x, y), width, &s.title, &s.cards);
        }
        match &home.reading {
            Reading::Yes if home.shelves.is_empty() => y = self.note(ui, pos2(at.x, y + 24.0), width, "Reading what YouTube Music suggests"),
            Reading::Failed(why) if home.shelves.is_empty() => y = self.trouble(ui, pos2(at.x, y + 24.0), width, why, Command::Home),
            _ => {}
        }
        self.charts(ui, pos2(at.x, y), width)
    }

    /// Nothing for somebody who is signed in and whose library came.
    fn who_is_there(&mut self, ui: &mut Ui, at: Pos2, width: f32) -> f32 {
        let look = self.look;
        let line = |ui: &Ui, y: f32, s: &str| kit::lines(ui.painter(), pos2(at.x, y), width.min(560.0), 6, s, &fonts::body(15.0), look.sub);
        match self.now.who {
            Who::Nobody => self.welcome(ui, at, width),
            Who::SigningIn => line(ui, at.y + 14.0, "Google's page is open in its own window. Sign in there."),
            _ => match self.now.reading.clone() {
                Reading::Failed(why) => self.trouble(ui, pos2(at.x, at.y + 14.0), width, &why, Command::Refresh),
                _ => self.first_list(ui, at, width),
            },
        }
    }

    /// The first start, or after somebody signed out: what to do first, in one place.
    fn welcome(&mut self, ui: &mut Ui, at: Pos2, width: f32) -> f32 {
        const PAD: f32 = 26.0;
        let look = self.look;
        let trouble = if let Reading::Failed(why) = &self.now.reading { Some(why.clone()) } else { None };
        let icon = if width >= 560.0 { 132.0 } else { 0.0 };
        let x = at.x + PAD + if icon > 0.0 { icon + 26.0 } else { 0.0 };
        let room = (at.x + width - PAD - x).min(560.0);
        let text = "Sign in with Google to have your playlists, likes and mixes here. Google's own page opens for it, and Lyrivo keeps the sign-in only in this computer's keyring. Without an account you can search and look around.";
        let unseen = ui.painter().with_clip_rect(Rect::NOTHING);
        let measure = |s: &str| kit::lines(&unseen, pos2(0.0, 0.0), room, 8, s, &fonts::body(15.0), look.sub);
        let words = 40.0 + measure(text) + 20.0 + 44.0 + trouble.as_ref().map_or(0.0, |t| measure(t) + 14.0);
        let r = Rect::from_min_size(pos2(at.x, at.y + 18.0), vec2(width, words.max(icon) + 2.0 * PAD));
        kit::fill(ui.painter(), r, 24.0, look.veil(0.07));
        if icon > 0.0 {
            let place = Rect::from_center_size(pos2(r.left() + PAD + icon / 2.0, r.center().y), vec2(icon, icon));
            let t = self.own_icon(ui.ctx());
            egui::Image::new(&t).paint_at(ui, place);
        }
        let mut y = r.center().y - words / 2.0;
        kit::line(ui.painter(), pos2(x, y + 14.0), room, "Welcome to Lyrivo", fonts::bold(23.0), look.text);
        y = kit::lines(ui.painter(), pos2(x, y + 40.0), room, 8, text, &fonts::body(15.0), look.sub) + 20.0;
        if kit::button(ui, &look, Rect::from_min_size(pos2(x, y), vec2(190.0, 44.0)), "Sign in with Google", true) {
            self.ask(Command::SignIn);
        }
        if let Some(why) = trouble {
            kit::lines(ui.painter(), pos2(x, y + 58.0), room, 8, &why, &fonts::body(15.0), look.text);
        }
        r.bottom()
    }

    /// Lyrivo's icon, put on the card the first time it is drawn.
    fn own_icon(&self, ctx: &egui::Context) -> egui::TextureHandle {
        let id = egui::Id::unique("Lyrivo's icon");
        if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
            return t;
        }
        let img = image::load_from_memory(include_bytes!("../assets/icon/256.png")).map(|i| i.into_rgba8()).unwrap_or_default();
        let img = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
        let t = ctx.load_texture("icon", img, egui::TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, t.clone()));
        t
    }

    /// Signed in, but Add does not know yet where to put songs.
    fn first_list(&mut self, ui: &mut Ui, at: Pos2, width: f32) -> f32 {
        const MOST: usize = 10;
        let own: Vec<_> = self.now.lists.iter().filter(|l| l.adds).take(MOST).cloned().collect();
        if self.now.add_list.is_some() || self.now.no_default || own.is_empty() {
            return at.y;
        }
        let y = self.heading(ui, at, width, "Where should one click on Add put songs?");
        let mut spot = pos2(at.x, y);
        for l in own {
            let wide = kit::chip_size(ui, &l.title).x + 24.0;
            if spot.x > at.x && spot.x + wide > at.x + width {
                spot = pos2(at.x, spot.y + 46.0);
            }
            if kit::chip(ui, &self.look, spot, Some(icons::STAR), &l.title).1 {
                self.edit(crate::edits::Edit::AddHere(l.id.clone()));
            }
            spot.x += wide + 8.0;
        }
        spot.y + 38.0
    }

    /// The song from last time. It goes once something plays: the bar has it then.
    fn go_on(&mut self, ui: &mut Ui, at: Pos2, width: f32) -> f32 {
        const COVER: f32 = 172.0;
        const PAD: f32 = 18.0;
        let look = self.look;
        let deck = self.now.deck.clone();
        self.sounded |= deck.going != Going::Not;
        let here = deck.song.is_some() && !self.sounded;
        let open = ui.ctx().animate_bool_with_time(ui.scope_id().with("go on"), here, 0.25);
        let Some(song) = deck.song.filter(|_| open > 0.0) else { return at.y };
        let small = width < 560.0;
        let cover = if small { 110.0 } else { COVER };
        let whole = Rect::from_min_size(pos2(at.x, at.y + 18.0), vec2(width, cover + 2.0 * PAD));
        let r = whole.with_max_y(whole.top() + whole.height() * open);
        let mut ui = kit::part(ui, r, "stopped");
        ui.set_clip_rect(r.intersect(ui.clip_rect()));
        let ui = &ui;
        // The cover's own color, so faint that every text on it stays easy to read.
        let tint = deck.light.as_ref().map_or(look.accent, |l| crate::theme::color(l.color()));
        kit::fill(ui.painter(), whole, 24.0, look.veil(0.05));
        kit::fill(ui.painter(), whole, 24.0, tint.gamma_multiply(if look.dark() { 0.16 } else { 0.14 }));
        self.cover(ui, Rect::from_min_size(whole.min + vec2(PAD, PAD), vec2(cover, cover)), 14.0, song.cover.as_deref());
        let x = whole.left() + PAD + cover + 24.0;
        let room = whole.right() - PAD - x;
        let font = fonts::bold(if small { 21.0 } else { 27.0 });
        let unseen = ui.painter().with_clip_rect(Rect::NOTHING);
        let height = kit::lines(&unseen, pos2(x, 0.0), room, 2, &song.title, &font, look.text);
        let y = whole.center().y - (height + 78.0) / 2.0;
        let y = kit::lines(ui.painter(), pos2(x, y), room, 2, &song.title, &font, look.text) + 14.0;
        let ms = deck.clock.ms();
        let stopped = if ms >= 3000 { format!("You stopped at {}", kit::clock((ms / 1000) as u32)) } else { String::new() };
        let wide = ui.painter().layout_no_wrap(stopped.clone(), fonts::body(15.0), look.sub).size().x;
        let by = self.artists(ui, pos2(x, y), (room - wide - 30.0).max(60.0), &song.artists, 15.0, "stopped by");
        if !stopped.is_empty() {
            let dot = pos2(x + by + 12.0, y + 1.0);
            ui.painter().circle_filled(dot, 1.8, look.sub);
            kit::line(ui.painter(), pos2(dot.x + 12.0, y), whole.right() - PAD - dot.x - 12.0, &stopped, fonts::body(15.0), look.sub);
        }
        let first = if ms >= 3000 { "Go on" } else { "Play" };
        let (pressed, _) = kit::icon_buttons(ui, &look, pos2(x, y + 20.0), whole.right() - PAD, &[(icons::PLAY, first), (icons::MIX, "Start mix")]);
        match pressed {
            Some(0) => self.ask(Command::Play(Order::Toggle)),
            Some(_) => self.ask(Command::Mix((*song).clone())),
            None => {}
        }
        r.bottom()
    }

    /// A song and where its mix leads.
    fn thread(&mut self, ui: &mut Ui, r: Rect, m: &Mix) {
        let look = self.look;
        if !ui.is_rect_visible(r) {
            return;
        }
        let ui = kit::part(ui, r, ("mix", &m.song.id));
        let over = ui.interact(r, ui.scope_id().with("row"), Sense::hover());
        let warm = ui.ctx().animate_bool_with_time(over.id.with("warm"), over.contains_pointer(), 0.15);
        let p = ui.painter();
        kit::fill(p, r, 18.0, look.veil(0.06 * warm));
        let mid = r.center().y;
        let place = |x: f32, side: f32| Rect::from_min_size(pos2(x, mid - side / 2.0), vec2(side, side));
        self.cover(&ui, place(r.left() + 8.0, 60.0), 12.0, m.song.cover.as_deref());
        let mut x = r.left() + 68.0;
        let next: Vec<&model::Track> = m.songs.iter().filter(|t| t.id != m.song.id).collect();
        // The rope takes the accent under the mouse: it is what the button follows.
        let color = crate::theme::mix(crate::theme::mix(look.base, look.text, 0.45), look.mark, warm);
        if r.width() > 620.0 {
            p.line_segment([pos2(x, mid), pos2(x + 42.0, mid)], egui::Stroke::new(2.0, color));
            p.circle_filled(pos2(x + 42.0, mid), 4.0, color);
            x += 46.0;
            // Three of one album would look like a mistake.
            let mut covers: Vec<&str> = vec![];
            for c in next.iter().filter_map(|t| t.cover.as_deref()) {
                if covers.len() < 3 && !covers.contains(&c) {
                    covers.push(c);
                }
            }
            for c in covers {
                self.cover(&ui, place(x + 8.0, 40.0), 9.0, Some(c));
                x += 48.0;
            }
        }
        x += 18.0;
        let button = pos2(r.right() - 12.0 - kit::icon_button_width(&ui, "Start mix"), mid - 22.0);
        let room = button.x - 14.0 - x;
        kit::name(&ui, &over, pos2(x, mid - 10.0), room, &m.song.title, fonts::semi(14.0), look.text);
        let mut names: Vec<&str> = vec![];
        for n in next.iter().filter_map(|t| t.artists.first()).map(|a| a.name.as_str()) {
            if !names.contains(&n) && m.song.artists.iter().all(|a| a.name != n) {
                names.push(n);
            }
        }
        let leads = match names[..] {
            [] => m.song.artist_names(),
            [a] => format!("Leads to {a} and more"),
            [a, b, ..] => format!("Leads to {a}, {b} and more"),
        };
        kit::line(ui.painter(), pos2(x, mid + 10.0), room, &leads, fonts::body(12.5), look.sub);
        if kit::icon_button(&ui, &look, button, icons::MIX, "Start mix", false).1 {
            self.ask(Command::Play(Order::Mix(m.songs.clone())));
            self.say(&format!("Mix from {}. {} songs are waiting", m.song.title, m.songs.len()));
        }
    }

    fn charts(&mut self, ui: &mut Ui, at: Pos2, width: f32) -> f32 {
        let look = self.look;
        let sheet = self.now.charts.clone();
        let Some(c) = sheet.it else {
            return match sheet.reading {
                Reading::Failed(why) if !matches!(self.now.home.reading, Reading::Failed(_)) => self.trouble(ui, pos2(at.x, at.y + 24.0), width, &why, Command::Home),
                _ => at.y,
            };
        };
        let y = self.heading(ui, at, width, "Charts");
        // The country stands beside the word it belongs to.
        let words = ui.painter().layout_no_wrap("Charts".into(), fonts::semi(19.0), look.text).size().x;
        let (pill, clicked) = kit::chip(ui, &look, pos2(at.x + words + 14.0, at.y + 23.0), Some(icons::PLACE), &c.country);
        if clicked {
            self.open_menu(Menu::Countries, pill);
        }
        if sheet.reading == Reading::Yes {
            kit::line(ui.painter(), pos2(pill.right() + 14.0, pill.center().y), 160.0, "Reading", fonts::body(14.0), look.sub);
        }
        let mut y = self.strip_below(ui, pos2(at.x, y + 4.0), width, "charts", &c.lists);
        if !c.albums.is_empty() {
            y = self.strip(ui, pos2(at.x, y), width, "Top albums", &c.albums);
        }
        if !c.artists.is_empty() {
            y = self.strip(ui, pos2(at.x, y), width, "Top artists", &c.artists);
        }
        y
    }

    pub fn recent_page(&mut self, ui: &mut Ui, at: Pos2, width: f32) -> f32 {
        let y = title(ui, &self.look, at, "Played recently");
        let songs: Arc<Vec<model::Track>> = self.now.home.recent.clone();
        self.rows(ui, pos2(at.x, y + 18.0), width, "recent", &songs, Rows::default())
    }
}

//! Home: where the music stopped, mixes, what was heard lately, and one shelf at a time to look
//! around in. Nothing else: what is not needed every day has a page of its own.

use std::sync::Arc;

use chrono::Timelike;
use egui::{Pos2, Rect, Ui, pos2, vec2};

use crate::app::{App, Page, title};
use crate::backend::{Command, Reading, Who};
use crate::deck::{Going, Order};
use crate::icons;
use crate::menus::Menu;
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
        y = self.newer(ui, pos2(at.x, y), width);
        y = self.who_is_there(ui, pos2(at.x, y), width);
        y = self.go_on(ui, pos2(at.x, y), width);

        let home = self.now.home.clone();
        if !home.mixes.is_empty() {
            y = self.strip(ui, pos2(at.x, y), width, "Mixes for you", &home.mixes);
        }
        if !home.recent.is_empty() {
            let (top, all) = self.heading_with(ui, pos2(at.x, y), width, "Played recently", "All");
            y = self.rows(ui, pos2(at.x, top), width, "recent", &home.recent, Rows { most: RECENT, ..Default::default() });
            if all {
                self.go(Page::Recent);
            }
        }
        y = self.look_around(ui, pos2(at.x, y), width);
        match &home.reading {
            Reading::Yes if home.shelves.is_empty() => y = self.note(ui, pos2(at.x, y + 24.0), width, "Reading what YouTube Music suggests"),
            Reading::Failed(why) if home.shelves.is_empty() => y = self.trouble(ui, pos2(at.x, y + 24.0), width, why, Command::Home),
            _ => {}
        }
        if let Some(c) = self.now.charts.it.clone() {
            let r = Rect::from_min_size(pos2(at.x, y + 28.0), vec2(width, 62.0));
            if self.leads_to(ui, r, icons::CHARTS, "Charts", &format!("Top songs, albums and artists. Now: {}", c.country)) {
                self.go(Page::Charts);
            }
            y = r.bottom();
        }
        y
    }

    /// A few of YouTube's shelves, of which one is shown.
    fn look_around(&mut self, ui: &mut Ui, at: Pos2, width: f32) -> f32 {
        let home = self.now.home.clone();
        let Some(shelf) = home.around.iter().find(|s| s.title == self.around).or(home.around.first()) else { return at.y };
        if home.around.len() == 1 {
            return self.strip(ui, at, width, &shelf.title, &shelf.cards);
        }
        let mut spot = pos2(at.x, self.heading(ui, at, width - 90.0, "Look around") - 4.0);
        for s in &home.around {
            let wide = kit::chip_size(ui, &s.title).x;
            if spot.x > at.x && spot.x + wide > at.x + width {
                spot = pos2(at.x, spot.y + 46.0);
            }
            if kit::pick(ui, &self.look, spot, &s.title, s.title == shelf.title).1 {
                self.around.clone_from(&s.title);
            }
            spot.x += wide + 8.0;
        }
        self.strip_with(ui, pos2(at.x, spot.y + 54.0), width, &shelf.title, &shelf.cards, at.y + 42.0)
    }

    /// There is a newer Lyrivo: one line, until it is installed or somebody closes it.
    fn newer(&mut self, ui: &Ui, at: Pos2, width: f32) -> f32 {
        let Some(new) = self.now.update.clone() else { return at.y };
        let r = Rect::from_min_size(pos2(at.x, at.y + 18.0), vec2(width, 62.0));
        // Beside the line, not on it: the line itself is one button.
        let close = pos2(r.right() - 25.0, r.center().y);
        if self.leads_to(ui, r.with_max_x(r.right() - 50.0), icons::UPDATE, &format!("Lyrivo {} is out", new.version), "What is new, and how to install it") {
            self.open_link(&new.url);
        }
        if kit::round(ui, &self.look, close, icons::CLOSE, "hide the update", "Not now", false, self.look.sub).clicked() {
            self.ask(Command::HideUpdate);
        }
        r.bottom()
    }

    /// A line that leads to a page.
    fn leads_to(&self, ui: &Ui, r: Rect, icon: icons::Icon, name: &str, under: &str) -> bool {
        let look = self.look;
        let press = kit::press(ui, r, ("leads to", name), name);
        kit::fill(ui.painter(), r, 18.0, look.veil(0.05 + 0.05 * kit::warmth(ui, &press)));
        kit::icon(ui.painter(), icon, pos2(r.left() + 30.0, r.center().y), 22.0, look.accent_text);
        let (x, room) = (r.left() + 58.0, r.width() - 58.0 - 46.0);
        kit::line(ui.painter(), pos2(x, r.center().y - 10.0), room, name, fonts::semi(14.0), look.text);
        kit::line(ui.painter(), pos2(x, r.center().y + 10.0), room, under, fonts::body(12.5), look.sub);
        kit::icon(ui.painter(), icons::FORWARD, pos2(r.right() - 24.0, r.center().y), 20.0, look.sub);
        kit::focus(ui, &look, &press, 18.0);
        press.clicked()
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
    pub fn own_icon(&self, ctx: &egui::Context) -> egui::TextureHandle {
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

    pub fn charts_page(&mut self, ui: &mut Ui, at: Pos2, width: f32) -> f32 {
        let look = self.look;
        let sheet = self.now.charts.clone();
        let mut y = title(ui, &look, at, "Charts");
        if let Reading::Failed(why) = &sheet.reading {
            y = self.trouble(ui, pos2(at.x, y + 14.0), width, why, Command::Home);
        }
        let Some(c) = sheet.it else { return y };
        // The country stands beside the word it belongs to.
        let words = ui.painter().layout_no_wrap("Charts".into(), fonts::bold(30.0), look.text).size();
        let (pill, clicked) = kit::chip(ui, &look, pos2(at.x + words.x + 18.0, at.y + words.y / 2.0 - 19.0), Some(icons::PLACE), &c.country);
        if clicked {
            self.open_menu(Menu::Countries, pill);
        }
        if sheet.reading == Reading::Yes {
            kit::line(ui.painter(), pos2(pill.right() + 14.0, pill.center().y), 160.0, "Reading", fonts::body(14.0), look.sub);
        }
        for (name, cards) in [("Top lists", &c.lists), ("Top albums", &c.albums), ("Top artists", &c.artists)] {
            if !cards.is_empty() {
                y = self.strip(ui, pos2(at.x, y), width, name, cards);
            }
        }
        y
    }

    /// What came out lately: of artists they know, of others, and new songs YouTube chose.
    pub fn new_page(&mut self, ui: &mut Ui, at: Pos2, width: f32) -> f32 {
        let new = self.now.releases.clone();
        let mut y = title(ui, &self.look, at, "New");
        let nothing = new.yours.is_empty() && new.others.is_empty() && new.songs.is_empty();
        if let Reading::Failed(why) = &new.reading {
            let why = if nothing { why.clone() } else { format!("{why} This is from last time.") };
            y = self.trouble(ui, pos2(at.x, y + 14.0), width, &why, Command::Releases);
        }
        if nothing {
            return if matches!(new.reading, Reading::Failed(_)) { y } else { self.note(ui, pos2(at.x, y + 24.0), width, "Looking for what came out lately") };
        }
        if new.yours.is_empty() {
            y = self.heading(ui, pos2(at.x, y), width, "From artists you know");
            y = self.note(ui, pos2(at.x, y), width, "Nothing now. Lyrivo knows them from the artists you follow, and from the playlists you open here.");
        }
        for (name, cards) in [("From artists you know", &new.yours), ("From others", &new.others)] {
            if !cards.is_empty() {
                y = self.strip(ui, pos2(at.x, y), width, name, cards);
            }
        }
        if new.songs.is_empty() {
            return y;
        }
        let (top, play) = self.heading_with(ui, pos2(at.x, y), width, "New songs for you", "Play all");
        if play {
            self.ask(Command::Play(Order::Play { songs: new.songs.clone(), at: Some(0), list: None }));
        }
        self.rows(ui, pos2(at.x, top), width, "new", &new.songs, Rows::default())
    }

    pub fn recent_page(&mut self, ui: &mut Ui, at: Pos2, width: f32) -> f32 {
        let mut y = title(ui, &self.look, at, "Played recently") + 18.0;
        let home = self.now.home.clone();
        let songs: Arc<Vec<model::Track>> = home.recent.clone();
        if !home.albums.is_empty() {
            y = self.strip(ui, pos2(at.x, y - 18.0), width, "Albums", &home.albums);
            y = self.heading(ui, pos2(at.x, y), width, "Songs");
        }
        self.rows(ui, pos2(at.x, y), width, "recent", &songs, Rows::default())
    }
}

//! Which song is playing around here? The buttons in the search field for that and for saying a
//! song's name, what is to be seen while the microphone is open, and the song it found.

use egui::{Key, Modifiers, Pos2, Rect, Stroke, Ui, Vec2, pos2, vec2};
use lyrivo_core::hearing::{Heard, Hearing};

use crate::app::App;
use crate::backend::{Command, Reading};
use crate::deck::Order;
use crate::icons::Icon;
use crate::{fonts, icons, kit};

const COVER: f32 = 128.0;
/// The round sign while it listens, and how far its rings go at most.
const SIGN: f32 = 46.0;
const RINGS: f32 = 52.0;
const AGAIN: (Icon, Command) = (icons::RECOGNIZE, Command::Hear);

/// What is left of the page for the search.
pub enum Part {
    /// Nothing; this is where it ends.
    Page(f32),
    /// All below this.
    Top(f32),
}

impl App {
    /// It listens no more, if it did.
    pub fn hear_no_more(&self) {
        if !matches!(self.now.hearing, Hearing::No | Hearing::Found(_) | Hearing::Said(..)) {
            self.ask(Command::HearNoMore);
        }
    }

    /// The name of a song that was just recognized, or what somebody said, comes into the field.
    pub fn take_heard(&mut self, text: &mut String) {
        if let Hearing::Found(h) = &self.now.hearing
            && h.number != self.search.heard
        {
            let number = h.number;
            text.clone_from(&h.words);
            self.search = Default::default();
            self.search.heard = number;
        }
        if let Hearing::Said(number, words) = &self.now.hearing
            && *number != self.search.heard
        {
            let (number, words) = (*number, words.clone());
            self.search = Default::default();
            self.search.heard = number;
            self.ask(Command::Look(words.clone()));
            self.ask(Command::Search(words.clone()));
            *text = words;
        }
    }

    /// How much of the field the buttons at its end take.
    pub fn ears_room(&self) -> f32 {
        if self.now.speaks.is_some() { 100.0 } else { 58.0 }
    }

    /// The buttons at the end of the search field; the last one's middle is `at`.
    pub fn ear_buttons(&mut self, ui: &Ui, at: Pos2) {
        let speaking = matches!(self.now.hearing, Hearing::Speaking(..));
        if self.now.speaks.is_some() {
            let name = if speaking { "Stop listening" } else { "Say what you look for" };
            if kit::round(ui, &self.look, at - vec2(42.0, 0.0), icons::MIC, "speak", name, speaking, self.look.sub).clicked() {
                self.ask(if speaking { Command::HearNoMore } else { Command::Speak });
            }
        }
        let look = self.look;
        let on = matches!(self.now.hearing, Hearing::Listening(_));
        let name = if on { "Stop listening" } else { "Which song is playing around you?" };
        if kit::round(ui, &look, at, icons::RECOGNIZE, "hear", name, on, look.sub).clicked() {
            self.ask(if on { Command::HearNoMore } else { Command::Hear });
        }
    }

    /// `words`: what stands in the field.
    pub fn heard(&mut self, ui: &mut Ui, at: Pos2, width: f32, words: &str) -> Part {
        match self.now.hearing.clone() {
            Hearing::No => Part::Top(at.y),
            Hearing::Listening(loud) => {
                self.listening(ui, at, width, icons::RECOGNIZE, loud, ("Listening", "Let the music play. Most songs take about ten seconds."))
            }
            Hearing::Speaking(loud, said) => {
                let said = if said.is_empty() { "Say it".into() } else { kit::visual(&said).into_owned() };
                self.listening(ui, at, width, icons::MIC, loud, (&said, "The name of a song, an artist, or a line"))
            }
            Hearing::Unsaid(why) => self.no_song(ui, at, width, (icons::MIC, Command::Speak), "That did not work", &why),
            Hearing::Nothing => self.no_song(ui, at, width, AGAIN, "Nobody knows this song", "Try it again closer to the music, or at a louder part. Humming does not work."),
            Hearing::Failed(why) => self.no_song(ui, at, width, AGAIN, "That did not work", &why),
            Hearing::Found(h) if h.words == words => Part::Top(self.found_card(ui, at, width, &h)),
            Hearing::Found(_) | Hearing::Said(..) => Part::Top(at.y),
        }
    }

    fn listening(&mut self, ui: &mut Ui, at: Pos2, width: f32, icon: Icon, loud: f32, (title, under): (&str, &str)) -> Part {
        let middle = self.sign(ui, at, width, icon, Some(loud));
        self.middle(ui, middle, title, under);
        if self.one_button(ui, middle + vec2(0.0, 72.0), "Stop", false) || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.ask(Command::HearNoMore);
        }
        Part::Page(middle.y + 130.0)
    }

    /// `again`: the sign, and what "Try again" asks for.
    fn no_song(&mut self, ui: &mut Ui, at: Pos2, width: f32, again: (Icon, Command), title: &str, why: &str) -> Part {
        let middle = self.sign(ui, at, width, again.0, None);
        self.middle(ui, middle, title, why);
        if self.one_button(ui, middle + vec2(0.0, 92.0), "Try again", true) {
            self.ask(again.1);
        }
        Part::Page(middle.y + 150.0)
    }

    /// The sign in its circle; with `loud`, rings go out from it. It gives the place for the words below.
    fn sign(&self, ui: &Ui, at: Pos2, width: f32, icon: Icon, loud: Option<f32>) -> Pos2 {
        let look = self.look;
        let c = pos2(at.x + width / 2.0, at.y + 54.0 + SIGN + RINGS / 2.0);
        if let Some(loud) = loud {
            // Quiet rooms move it too: the ear hears loudness by its root.
            let loud = ui.ctx().animate_value_with_time(egui::Id::unique("loud"), loud.sqrt().min(1.0), 0.14);
            let t = ui.input(|i| i.time);
            for k in 0..3 {
                let way = ((t / 2.4 + k as f64 / 3.0) % 1.0) as f32;
                let far = SIGN + RINGS * way * (0.35 + 0.65 * loud);
                ui.painter().circle_stroke(c, far, Stroke::new(2.0, look.accent.gamma_multiply((1.0 - way) * 0.7)));
            }
            ui.painter().circle_filled(c, SIGN + 8.0 * loud, look.accent.gamma_multiply(0.25));
            ui.ctx().request_repaint();
        }
        let (back, ink) = if loud.is_some() { (look.fill, look.ink) } else { (look.veil(0.10), look.sub) };
        ui.painter().circle_filled(c, SIGN - 4.0, back);
        kit::icon(ui.painter(), icon, c, 36.0, ink);
        c + vec2(0.0, SIGN + if loud.is_some() { RINGS + 8.0 } else { 34.0 })
    }

    /// Two lines around the middle of the page.
    fn middle(&self, ui: &Ui, at: Pos2, title: &str, under: &str) {
        let p = ui.painter();
        p.text(at, egui::Align2::CENTER_CENTER, title, fonts::semi(22.0), self.look.text);
        let words = egui::text::LayoutJob { halign: egui::Align::Center, ..egui::text::LayoutJob::simple(under.to_owned(), fonts::body(14.0), self.look.sub, 560.0) };
        let g = p.layout_job(words);
        p.galley(at + vec2(0.0, 22.0), g, self.look.sub);
    }

    fn one_button(&self, ui: &Ui, top: Pos2, name: &str, filled: bool) -> bool {
        kit::button(ui, &self.look, Rect::from_min_size(top - vec2(56.0, 0.0), vec2(112.0, 40.0)), name, filled)
    }

    /// The song that was recognized, large, with what can be done with it.
    fn found_card(&mut self, ui: &mut Ui, at: Pos2, width: f32, h: &Heard) -> f32 {
        let look = self.look;
        let r = Rect::from_min_size(pos2(at.x, at.y + 18.0), vec2(width, COVER + 32.0));
        kit::fill(ui.painter(), r, 24.0, look.veil(0.07));
        let song = h.songs.first().cloned();
        let cover = Rect::from_min_size(r.min + Vec2::splat(16.0), Vec2::splat(COVER));
        self.cover(ui, cover, 16.0, song.as_ref().and_then(|s| s.cover.as_deref()));
        let x = cover.right() + 22.0;
        let room = r.right() - 20.0 - x;
        kit::line(ui.painter(), pos2(x, r.top() + 29.0), room, "You are hearing", fonts::body(14.0), look.sub);
        kit::line(ui.painter(), pos2(x, r.top() + 54.0), room, &h.title, fonts::bold(22.0), look.text);
        let Some(song) = song else {
            kit::line(ui.painter(), pos2(x, r.top() + 80.0), room, &h.artist, fonts::semi(14.0), look.sub);
            let none = if self.now.look.found.reading == Reading::No { "YouTube Music does not have it under this name. These come closest." } else { "It could not be looked for on YouTube Music." };
            kit::lines(ui.painter(), pos2(x, r.top() + 102.0), room, 2, none, &fonts::body(14.0), look.sub);
            return r.bottom();
        };
        self.artists(ui, pos2(x, r.top() + 80.0), room, &song.artists, 14.0, "heard");
        let add = match &self.now.add_list {
            Some(a) if a.songs.contains(&song.id) => (icons::ADDED, format!("In {}", a.title)),
            Some(a) => (icons::ADD, format!("Add to {}", a.title)),
            None => (icons::ADD, "Add to a playlist".into()),
        };
        let mut buttons = vec![(icons::PLAY, "Play"), (icons::MIX, "Start mix")];
        // In a narrow window its row below has it.
        let needed: f32 = ["Play", "Start mix", &add.1].into_iter().map(|n| kit::icon_button_width(ui, n) + 10.0).sum();
        if needed <= room {
            buttons.push((add.0, &add.1));
        }
        let top = pos2(x, r.bottom() - 16.0 - 44.0);
        let ui = kit::part(ui, r, "heard");
        match kit::icon_buttons(&ui, &look, top, r.right(), &buttons).0 {
            Some(0) => self.ask(Command::Play(Order::Play { songs: h.songs.clone(), at: Some(0), list: None })),
            Some(1) => self.ask(Command::Mix(song)),
            Some(_) => self.add_click(&song.into(), Rect::from_min_size(top, vec2(needed.min(room), 44.0))),
            None => {}
        }
        r.bottom()
    }
}

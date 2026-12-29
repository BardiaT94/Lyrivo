//! What opens over the page: the menu of a song, the playlists to put it in, its details
//! and the volume. One at a time, on glass; a press anywhere else closes it, and so does Esc.

use std::sync::Arc;

use egui::{Align2, Key, Modifiers, Order as Layer, Pos2, Rect, Sense, Ui, pos2, vec2};
use model::{Rating, Track};

use crate::app::App;
use crate::backend::Command;
use crate::deck::{Order, Sleep, Stops};
use crate::edits::Edit;
use crate::icons::{self, Icon};
use crate::keeping::{CHOICES, used};
use crate::theme::Panel;
use crate::{fonts, kit};

const PAD: f32 = 8.0;
const ITEM: f32 = 40.0;
const RULE: f32 = 13.0;
const TRIO: f32 = 62.0;
const LIST: f32 = 44.0;
/// The parts of the menu for the language of the lyrics.
const ORIGINAL: f32 = 58.0;
const LARGE: f32 = 50.0;
const TRANSLATE: f32 = 66.0;

#[derive(Clone)]
pub enum Menu {
    Volume,
    /// `list`: the playlist it was opened in, which it can be taken out of.
    /// `bar`: the one that plays, with what is about the playing.
    Song { song: Arc<Track>, list: Option<String>, bar: bool },
    Pick(Arc<Track>),
    Details(Arc<Track>),
    /// Whose charts Home shows.
    Countries,
    Sleep,
    /// Which playlist gets songs with one click.
    AddList,
    /// The language of the lyrics.
    Language,
    /// How many songs stay here.
    Keep,
    /// Whether they are really to go.
    Forget,
}

pub struct Open {
    what: Menu,
    /// What it belongs to: pressing that again closes it.
    anchor: Rect,
    since: f64,
    /// The name of a new playlist, while somebody types it.
    name: Option<String>,
}

const fn minutes(n: u64) -> Option<Sleep> {
    Some(Sleep::In(std::time::Duration::from_secs(n * 60)))
}

const SLEEPS: [(&str, Option<Sleep>); 5] =
    [("In 15 minutes", minutes(15)), ("In 30 minutes", minutes(30)), ("In an hour", minutes(60)), ("After this song", Some(Sleep::AfterSong)), ("Never", None)];

/// Artists of one song that the menu names.
const ARTISTS: usize = 2;

/// How many items lead to its artists and its album.
fn leads(song: &Track) -> usize {
    song.artists.len().min(ARTISTS) + song.album.is_some() as usize
}

/// Draws one thing under another.
struct Column {
    at: Pos2,
    width: f32,
}

impl Column {
    fn take(&mut self, height: f32) -> Rect {
        let r = Rect::from_min_size(self.at, vec2(self.width, height));
        self.at.y += height;
        r
    }
}

impl App {
    /// Opens a menu above or below `anchor`, or closes it if it is the one that is open.
    pub fn open_menu(&mut self, what: Menu, anchor: Rect) {
        let same = self.menu.as_ref().is_some_and(|m| m.anchor == anchor && std::mem::discriminant(&m.what) == std::mem::discriminant(&what));
        if same {
            self.menu = None;
            return;
        }
        if let Menu::Pick(song) = &what {
            self.edit(Edit::Where(song.id.clone()));
        }
        self.menu = Some(Open { what, anchor, since: self.ctx.input(|i| i.time), name: None });
    }

    pub fn volume_open(&self) -> bool {
        self.menu.as_ref().is_some_and(|m| matches!(m.what, Menu::Volume))
    }

    pub fn edit(&self, e: Edit) {
        self.ask(Command::Edit(e));
    }

    /// The song's place in the list for one click: there, or not.
    pub fn in_add_list(&self, song: &str) -> bool {
        self.now.add_list.as_ref().is_some_and(|a| a.songs.contains(song))
    }

    /// One click on Add. Without a list for it, the choice of one opens.
    pub fn add_click(&mut self, song: &Arc<Track>, anchor: Rect) {
        match &self.now.add_list {
            Some(a) if a.songs.contains(&song.id) => self.edit(Edit::TakeOut { list: a.id.clone(), song: song.id.clone() }),
            Some(a) => self.edit(Edit::Add { list: a.id.clone(), song: (**song).clone() }),
            None => self.open_menu(Menu::Pick(song.clone()), anchor),
        }
    }

    fn own_lists(&self) -> Vec<model::Playlist> {
        self.lists_in_order().into_iter().filter(|l| l.own).collect()
    }

    fn menu_size(&self, what: &Menu, all: Rect) -> egui::Vec2 {
        let height = match what {
            Menu::Volume => return vec2(250.0, 84.0),
            Menu::Details(song) => return vec2(320.0, 2.0 * PAD + 46.0 + self.details(song).len() as f32 * 24.0),
            Menu::Song { song, list, bar } => {
                let playing = self.now.deck.song.as_ref().is_some_and(|s| s.id == song.id);
                let own = list.as_ref().is_some_and(|l| self.now.lists.iter().any(|p| p.own && p.id == *l));
                TRIO + 8.0 + ITEM * (2 + !playing as usize + own as usize + *bar as usize + leads(song)) as f32 + RULE * 2.0
            }
            Menu::Sleep => 40.0 + SLEEPS.len() as f32 * ITEM,
            Menu::Keep => 40.0 + CHOICES.len() as f32 * ITEM,
            Menu::Forget => 56.0 + 2.0 * ITEM,
            Menu::AddList => 56.0 + (self.own_lists().len().max(1) as f32 * LIST).min(all.height() * 0.6),
            Menu::Language => {
                let large = if self.now.deck.translation.is_some() { LARGE } else { 0.0 };
                return vec2(318.0, ORIGINAL + large + TRANSLATE + (all.height() * 0.5).min(ITEM * 8.5) + 2.0 * PAD);
            }
            Menu::Countries => 48.0 + 8.0 + (all.height() * 0.6).min(420.0),
            Menu::Pick(_) => {
                let most = all.height() * 0.72 - 130.0;
                56.0 + (self.own_lists().len() as f32 * LIST).min(most) + RULE + LIST
            }
        };
        vec2(290.0, height + 2.0 * PAD)
    }

    pub fn menu(&mut self, all: Rect) {
        let Some(open) = &self.menu else { return };
        let ctx = self.ctx.clone();
        let (what, anchor, since) = (open.what.clone(), open.anchor, open.since);
        let size = self.menu_size(&what, all);
        // Above what it belongs to, or below where there is no room; it rises while it opens.
        let t = (((ctx.input(|i| i.time) - since) / 0.18).clamp(0.0, 1.0)) as f32;
        if t < 1.0 {
            ctx.request_repaint();
        }
        let above = anchor.top() - 10.0 - size.y >= 10.0;
        let y = if above { anchor.top() - 10.0 - size.y } else { (anchor.bottom() + 8.0).min(all.bottom() - size.y - 10.0) };
        let x = (anchor.right() - size.x).clamp(10.0, (all.right() - size.x - 10.0).max(10.0));
        let r = Rect::from_min_size(pos2(x, y + 8.0 * (1.0 - egui::emath::easing::cubic_out(t))), size);
        let mut keep = true;
        egui::Area::new(egui::Id::unique("menu")).order(Layer::Foreground).fixed_pos(r.min).constrain(false).fade_in(false).show(&ctx, |ui| {
            ui.set_clip_rect(all);
            ui.allocate_rect(r, Sense::click());
            self.pane(ui, all, r, 1, 20.0, Panel::Menu);
            keep = match what {
                Menu::Volume => self.volume_menu(ui, r),
                Menu::Song { song, list, bar } => self.song_menu(ui, r, anchor, &song, list.as_deref(), bar),
                Menu::Pick(song) => self.pick_menu(ui, r, &song),
                Menu::Details(song) => self.details_menu(ui, r, &song),
                Menu::Countries => self.countries_menu(ui, r),
                Menu::Sleep => self.sleep_menu(ui, r),
                Menu::Keep => self.keep_menu(ui, r),
                Menu::Forget => self.forget_menu(ui, r),
                Menu::AddList => self.add_list_menu(ui, r),
                Menu::Language => self.language_menu(ui, r),
            };
        });
        let away = ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.contains(p) && !anchor.contains(p)));
        // Another menu may have taken its place.
        let same = self.menu.as_ref().is_some_and(|m| m.since == since);
        if same && (!keep || away || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))) {
            self.menu = None;
        }
    }

    fn item(&self, ui: &Ui, r: Rect, icon: Icon, name: &str) -> bool {
        let look = self.look;
        let press = kit::press(ui, r, name, name);
        kit::fill(ui.painter(), r, 13.0, look.veil(0.10 * kit::warmth(ui, &press)));
        kit::icon(ui.painter(), icon, pos2(r.left() + 22.0, r.center().y), 20.0, look.sub);
        kit::line(ui.painter(), pos2(r.left() + 44.0, r.center().y), r.width() - 56.0, name, fonts::body(14.0), look.text);
        kit::focus(ui, &look, &press, 13.0);
        press.clicked()
    }

    /// An item that says what it is before its name.
    fn named(&self, ui: &Ui, r: Rect, icon: Icon, what: &str, name: &str) -> bool {
        const WHAT: f32 = 50.0;
        let look = self.look;
        let press = kit::press(ui, r, (what, name), &format!("{what} {name}"));
        kit::fill(ui.painter(), r, 13.0, look.veil(0.10 * kit::warmth(ui, &press)));
        kit::icon(ui.painter(), icon, pos2(r.left() + 22.0, r.center().y), 20.0, look.sub);
        kit::line(ui.painter(), pos2(r.left() + 44.0, r.center().y), WHAT, what, fonts::body(13.0), look.sub);
        kit::name(ui, &press, pos2(r.left() + 44.0 + WHAT, r.center().y), r.width() - 56.0 - WHAT, name, fonts::body(14.0), look.text);
        kit::focus(ui, &look, &press, 13.0);
        press.clicked()
    }

    fn rule(&self, ui: &Ui, r: Rect) {
        let y = r.center().y;
        ui.painter().hline(r.left() + 10.0..=r.right() - 10.0, y, egui::Stroke::new(1.0, self.look.veil(0.12)));
    }

    fn song_menu(&mut self, ui: &Ui, r: Rect, anchor: Rect, song: &Arc<Track>, list: Option<&str>, bar: bool) -> bool {
        let look = self.look;
        let mut c = Column { at: r.min + vec2(PAD, PAD), width: r.width() - 2.0 * PAD };
        let rating = self.now.ratings.get(&song.id).copied().unwrap_or_default();
        let trio = c.take(TRIO);
        let wide = (trio.width() - 12.0) / 3.0;
        let mut keep = true;
        let choices = [
            (icons::LIKE, "Like", rating == Rating::Like),
            (icons::DISLIKE, "Dislike", rating == Rating::Dislike),
            (icons::SHARE, "Copy link", false),
        ];
        for (k, (icon, name, on)) in choices.into_iter().enumerate() {
            let b = Rect::from_min_size(pos2(trio.left() + k as f32 * (wide + 6.0), trio.top()), vec2(wide, TRIO));
            let press = kit::press(ui, b, name, name);
            let warm = kit::warmth(ui, &press);
            let back = if on { look.accent.gamma_multiply(0.26) } else { look.veil(0.07 + 0.08 * warm) };
            kit::fill(ui.painter(), b, 14.0, back);
            kit::icon(ui.painter(), icon, pos2(b.center().x, b.top() + 22.0), 20.0, if on { look.accent_text } else { look.text });
            ui.painter().text(pos2(b.center().x, b.bottom() - 16.0), Align2::CENTER_CENTER, name, fonts::body(13.0), look.text);
            kit::focus(ui, &look, &press, 14.0);
            if press.clicked() {
                keep = false;
                match k {
                    0 => self.edit(Edit::Rate((**song).clone(), if on { Rating::None } else { Rating::Like })),
                    1 => self.edit(Edit::Rate((**song).clone(), if on { Rating::None } else { Rating::Dislike })),
                    _ => {
                        ui.ctx().copy_text(format!("https://music.youtube.com/watch?v={}", song.id));
                        self.say("Link copied");
                    }
                }
            }
        }
        c.take(8.0);
        let playing = self.now.deck.song.as_ref().is_some_and(|s| s.id == song.id);
        if !playing && self.item(ui, c.take(ITEM), icons::QUEUE, "Play after this song") {
            self.ask(Command::Play(Order::After((**song).clone())));
            keep = false;
        }
        if self.item(ui, c.take(ITEM), icons::ADD, "Add to a playlist") {
            self.open_menu(Menu::Pick(song.clone()), anchor);
            return true;
        }
        if let Some(l) = list.and_then(|l| self.now.lists.iter().find(|p| p.own && p.id == l)).cloned()
            && self.item(ui, c.take(ITEM), icons::TAKE_OUT, &format!("Take out of {}", l.title))
        {
            self.edit(Edit::TakeOut { list: l.id, song: song.id.clone() });
            keep = false;
        }
        self.rule(ui, c.take(RULE));
        for a in song.artists.iter().take(ARTISTS) {
            if self.named(ui, c.take(ITEM), icons::ARTIST, "Artist", &a.name) {
                self.open_artist(a);
                keep = false;
            }
        }
        if let Some(a) = &song.album
            && self.named(ui, c.take(ITEM), icons::ALBUM, "Album", &a.name)
        {
            self.open_album(a);
            keep = false;
        }
        self.rule(ui, c.take(RULE));
        if bar {
            let name = self.stops_in().map_or("Sleep timer".to_owned(), |s| format!("Sleep timer, stops {s}"));
            if self.item(ui, c.take(ITEM), icons::MOON, &name) {
                self.open_menu(Menu::Sleep, anchor);
                return true;
            }
        }
        if self.item(ui, c.take(ITEM), icons::INFO, "Song details") {
            self.open_menu(Menu::Details(song.clone()), anchor);
            return true;
        }
        keep
    }

    fn pick_menu(&mut self, ui: &mut Ui, r: Rect, song: &Arc<Track>) -> bool {
        let look = self.look;
        let mut c = Column { at: r.min + vec2(PAD, PAD), width: r.width() - 2.0 * PAD };
        let head = c.take(56.0);
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.top() + 16.0), head.width() - 24.0, "Add to", fonts::semi(15.0), look.text);
        let note = "The pinned list gets songs with one click.";
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.top() + 37.0), head.width() - 24.0, note, fonts::body(13.0), look.sub);
        let mut keep = true;
        let lists = self.own_lists();
        let rows = c.take(r.bottom() - PAD - LIST - RULE - c.at.y);
        let holding = self.now.holding.clone().filter(|h| h.0 == song.id).map(|h| h.1).unwrap_or_default();
        let add = self.now.add_list.as_ref().map(|a| a.id.clone());
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rows).id_salt("lists to pick"));
        inner.set_clip_rect(rows.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().auto_shrink(false).show(&mut inner, |ui| {
            let top = ui.max_rect().min;
            ui.allocate_rect(Rect::from_min_size(top, vec2(rows.width(), lists.len() as f32 * LIST)), Sense::hover());
            for (k, l) in lists.iter().enumerate() {
                let r = Rect::from_min_size(top + vec2(0.0, k as f32 * LIST), vec2(rows.width(), LIST));
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let has = holding.contains(&l.id);
                let row = r.with_max_x(r.right() - 42.0);
                let press = kit::choose(ui, row, ("pick", &l.id), &l.title, has);
                kit::fill(ui.painter(), row.shrink2(vec2(0.0, 1.0)), 13.0, look.veil(0.10 * kit::warmth(ui, &press)));
                self.cover(ui, Rect::from_min_size(row.min + vec2(8.0, 6.0), vec2(32.0, 32.0)), 8.0, l.cover.as_deref());
                let room = row.width() - 60.0 - if has { 28.0 } else { 0.0 };
                kit::line(ui.painter(), pos2(row.left() + 52.0, row.center().y), room, &l.title, fonts::body(14.0), look.text);
                if has {
                    kit::icon(ui.painter(), icons::TICK, pos2(row.right() - 18.0, row.center().y), 20.0, look.accent_text);
                }
                kit::focus(ui, &look, &press, 13.0);
                if press.clicked() {
                    self.edit(if has {
                        Edit::TakeOut { list: l.id.clone(), song: song.id.clone() }
                    } else {
                        Edit::Add { list: l.id.clone(), song: (**song).clone() }
                    });
                    keep = false;
                }
                let pinned = add.as_ref() == Some(&l.id);
                let name = if pinned { "One click on Add puts songs here" } else { "Add here with one click from now on" };
                let pin = pos2(r.right() - 20.0, r.center().y);
                if kit::round(ui, &look, pin, icons::PIN, ("pin", &l.id), name, pinned, look.sub).clicked() && !pinned {
                    self.edit(Edit::AddHere(l.id.clone()));
                }
            }
        });
        self.rule(ui, c.take(RULE));
        let last = c.take(LIST);
        let Some(open) = &mut self.menu else { return keep };
        match &mut open.name {
            None => {
                if self.item(ui, last.with_max_y(last.top() + ITEM), icons::ADD, "New playlist")
                    && let Some(open) = &mut self.menu
                {
                    open.name = Some(String::new());
                    ui.ctx().memory_mut(|m| m.request_focus(egui::Id::unique("Its name")));
                }
            }
            Some(name) => {
                let button = Rect::from_min_max(pos2(last.right() - 66.0, last.top()), last.max - vec2(0.0, 4.0));
                kit::field(ui, &look, Rect::from_min_max(last.min, pos2(button.left() - 6.0, button.bottom())), icons::ADD, "Its name", name);
                let enter = ui.input(|i| i.key_pressed(Key::Enter));
                let name = name.trim().to_owned();
                if (kit::button(ui, &look, button, "Make", true) || enter) && !name.is_empty() {
                    self.edit(Edit::NewList { title: name, song: Some((**song).clone()) });
                    keep = false;
                }
            }
        }
        keep
    }

    /// "in 12 min", or "after this song", when the music stops by itself.
    pub fn stops_in(&self) -> Option<String> {
        Some(match self.now.deck.stops? {
            Stops::AfterSong => "after this song".into(),
            Stops::At(t) => match t.saturating_duration_since(std::time::Instant::now()).as_secs() {
                s @ 0..60 => format!("in {s} s"),
                s => format!("in {} min", s.div_ceil(60)),
            },
        })
    }

    fn sleep_menu(&mut self, ui: &Ui, r: Rect) -> bool {
        let look = self.look;
        let mut c = Column { at: r.min + vec2(PAD, PAD), width: r.width() - 2.0 * PAD };
        let head = c.take(40.0);
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.center().y), head.width() - 24.0, "Stop the music", fonts::semi(15.0), look.text);
        let now = self.now.deck.stops;
        for (name, sleep) in SLEEPS {
            let on = match (now, sleep) {
                (None, None) => true,
                (Some(Stops::AfterSong), s) => s == Some(Sleep::AfterSong),
                _ => false,
            };
            if self.one_of(ui, c.take(ITEM), name, on) {
                self.ask(Command::Play(Order::Sleep(sleep)));
                return false;
            }
        }
        true
    }

    /// One of a few choices, with a tick at the one that is on.
    fn one_of(&self, ui: &Ui, r: Rect, name: &str, on: bool) -> bool {
        let look = self.look;
        let press = kit::choose(ui, r, name, name, on);
        kit::fill(ui.painter(), r, 13.0, look.veil(0.10 * kit::warmth(ui, &press)));
        kit::line(ui.painter(), pos2(r.left() + 12.0, r.center().y), r.width() - 50.0, name, fonts::body(14.0), look.text);
        if on {
            kit::icon(ui.painter(), icons::TICK, pos2(r.right() - 20.0, r.center().y), 20.0, look.accent_text);
        }
        kit::focus(ui, &look, &press, 13.0);
        press.clicked()
    }

    fn keep_menu(&mut self, ui: &Ui, r: Rect) -> bool {
        let look = self.look;
        let Some(room) = self.now.room else { return false };
        let mut c = Column { at: r.min + vec2(PAD, PAD), width: r.width() - 2.0 * PAD };
        let head = c.take(40.0);
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.center().y), head.width() - 24.0, "Keep at most", fonts::semi(15.0), look.text);
        for (mb, name) in CHOICES {
            if self.one_of(ui, c.take(ITEM), name, mb == room.most_mb) {
                self.ask(Command::KeepSongs(mb));
                return false;
            }
        }
        true
    }

    fn forget_menu(&mut self, ui: &Ui, r: Rect) -> bool {
        let look = self.look;
        let Some(room) = self.now.room else { return false };
        let mut c = Column { at: r.min + vec2(PAD, PAD), width: r.width() - 2.0 * PAD };
        let head = c.take(56.0);
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.top() + 16.0), head.width() - 24.0, "Delete all songs kept here?", fonts::semi(15.0), look.text);
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.top() + 37.0), head.width() - 24.0, &used(&room), fonts::body(13.0), look.sub);
        if self.item(ui, c.take(ITEM), icons::TICK, "Delete them") {
            self.ask(Command::ForgetSongs);
            return false;
        }
        !self.item(ui, c.take(ITEM), icons::CLOSE, "Leave them here")
    }

    fn add_list_menu(&mut self, ui: &mut Ui, r: Rect) -> bool {
        let look = self.look;
        let mut c = Column { at: r.min + vec2(PAD, PAD), width: r.width() - 2.0 * PAD };
        let head = c.take(56.0);
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.top() + 16.0), head.width() - 24.0, "Add list", fonts::semi(15.0), look.text);
        let lists = self.own_lists();
        let note = if lists.is_empty() { "You have no playlist of your own yet." } else { "One click on Add puts songs there." };
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.top() + 37.0), head.width() - 24.0, note, fonts::body(13.0), look.sub);
        let rows = Rect::from_min_max(c.at, r.max - vec2(PAD, PAD));
        let now = self.now.add_list.as_ref().map(|a| a.id.clone());
        let mut keep = true;
        let mut inner = kit::part(ui, rows, "add list");
        inner.set_clip_rect(rows.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().auto_shrink(false).show(&mut inner, |ui| {
            let top = ui.max_rect().min;
            ui.allocate_rect(Rect::from_min_size(top, vec2(rows.width(), lists.len() as f32 * LIST)), Sense::hover());
            for (k, l) in lists.iter().enumerate() {
                let r = Rect::from_min_size(top + vec2(0.0, k as f32 * LIST), vec2(rows.width(), LIST));
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let on = now.as_ref() == Some(&l.id);
                let press = kit::choose(ui, r, &l.id, &l.title, on);
                kit::fill(ui.painter(), r.shrink2(vec2(0.0, 1.0)), 13.0, look.veil(0.10 * kit::warmth(ui, &press)));
                self.cover(ui, Rect::from_min_size(r.min + vec2(8.0, 6.0), vec2(32.0, 32.0)), 8.0, l.cover.as_deref());
                kit::line(ui.painter(), pos2(r.left() + 52.0, r.center().y), r.width() - 92.0, &l.title, fonts::body(14.0), look.text);
                if on {
                    kit::icon(ui.painter(), icons::PIN, pos2(r.right() - 20.0, r.center().y), 20.0, look.accent_text);
                }
                kit::focus(ui, &look, &press, 13.0);
                if press.clicked() {
                    self.edit(Edit::AddHere(l.id.clone()));
                    keep = false;
                }
            }
        });
        keep
    }

    fn language_menu(&mut self, ui: &mut Ui, r: Rect) -> bool {
        let look = self.look;
        let mut c = Column { at: r.min + vec2(PAD, PAD), width: r.width() - 2.0 * PAD };
        let mut keep = true;
        let now = self.now.deck.translation.clone();
        // The words as they are sung stand out: the way back is found at once.
        let row = c.take(ORIGINAL).with_max_y(r.top() + PAD + ORIGINAL - 6.0);
        let press = kit::choose(ui, row, "original", "Original words", now.is_none());
        kit::fill(ui.painter(), row, 13.0, look.accent.gamma_multiply(0.26 + 0.08 * kit::warmth(ui, &press)));
        kit::icon(ui.painter(), icons::WORDS, pos2(row.left() + 22.0, row.center().y), 20.0, look.accent_text);
        kit::line(ui.painter(), pos2(row.left() + 44.0, row.top() + 17.0), row.width() - 80.0, "Original words", fonts::semi(14.0), look.text);
        let sung = now.as_ref().and_then(|t| lyrivo_core::LANGUAGES.iter().find(|l| l.0 == t.from));
        let sung = sung.map_or("As they are sung".to_owned(), |l| format!("{}, as they are sung", l.2));
        kit::line(ui.painter(), pos2(row.left() + 44.0, row.top() + 36.0), row.width() - 80.0, &sung, fonts::body(12.5), look.text.gamma_multiply(0.82));
        if now.is_none() {
            kit::icon(ui.painter(), icons::TICK, pos2(row.right() - 20.0, row.center().y), 20.0, look.accent_text);
        }
        kit::focus(ui, &look, &press, 13.0);
        if press.clicked() {
            self.ask(Command::Translate(None));
            keep = false;
        }
        if now.is_some() {
            let row = c.take(LARGE);
            kit::line(ui.painter(), pos2(row.left() + 12.0, row.center().y - 2.0), 90.0, "Large text", fonts::semi(14.0), look.text);
            let at = (Align2::RIGHT_CENTER, pos2(row.right(), row.center().y - 2.0));
            if let Some(k) = kit::segments(ui, &look, "large text", at, &["Translation", "Original"], self.settings.original_large as usize).1 {
                let ctx = self.ctx.clone();
                self.change(&ctx, |s| s.original_large = k == 1);
            }
        }
        let head = c.take(TRANSLATE);
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.top() + 14.0), head.width() - 24.0, "Translate this song to", fonts::semi(15.0), look.text);
        let note = "Its words go to Google Translate for that.";
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.top() + 37.0), head.width() - 24.0, note, fonts::body(13.0), look.sub);
        let mut all = lyrivo_core::LANGUAGES;
        // The one read last stands first.
        all.sort_by_key(|l| l.0 != self.settings.language);
        let rows = Rect::from_min_max(c.at, r.max - vec2(PAD, PAD));
        let mut picked = None;
        let mut inner = kit::part(ui, rows, "languages");
        inner.set_clip_rect(rows.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().auto_shrink(false).show(&mut inner, |ui| {
            let top = ui.max_rect().min;
            ui.allocate_rect(Rect::from_min_size(top, vec2(rows.width(), all.len() as f32 * ITEM)), Sense::hover());
            for (k, (code, name, _)) in all.into_iter().enumerate() {
                let r = Rect::from_min_size(top + vec2(0.0, k as f32 * ITEM), vec2(rows.width() - 10.0, ITEM));
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let on = now.as_ref().is_some_and(|t| t.lang == code);
                let press = kit::choose(ui, r, code, name, on);
                kit::fill(ui.painter(), r, 13.0, look.veil(0.10 * kit::warmth(ui, &press)));
                kit::line(ui.painter(), pos2(r.left() + 12.0, r.center().y), r.width() - 52.0, name, fonts::body(14.0), look.text);
                if on {
                    kit::icon(ui.painter(), icons::TICK, pos2(r.right() - 20.0, r.center().y), 20.0, look.accent_text);
                }
                kit::focus(ui, &look, &press, 13.0);
                if press.clicked() {
                    picked = Some(code);
                }
            }
        });
        let Some(code) = picked else { return keep };
        let ctx = self.ctx.clone();
        self.change(&ctx, |s| s.language = code.into());
        self.ask(Command::Translate(Some(code.into())));
        false
    }

    fn countries_menu(&mut self, ui: &mut Ui, r: Rect) -> bool {
        const HINT: &str = "Find a country";
        let look = self.look;
        let mut c = Column { at: r.min + vec2(PAD, PAD), width: r.width() - 2.0 * PAD };
        let Some(charts) = self.now.charts.it.clone() else { return false };
        let field = c.take(40.0);
        let Some(open) = &mut self.menu else { return false };
        if open.name.is_none() {
            ui.ctx().memory_mut(|m| m.request_focus(egui::Id::unique(HINT)));
        }
        let wanted = open.name.get_or_insert_default();
        kit::field(ui, &look, field, icons::SEARCH, HINT, wanted);
        let wanted = wanted.trim().to_lowercase();
        c.take(8.0);
        let mut all: Vec<_> = charts.countries.iter().filter(|c| c.name.to_lowercase().contains(&wanted)).collect();
        // The whole world first, the others by name.
        all.sort_by_key(|c| (c.code != "ZZ", &c.name));
        let rows = Rect::from_min_max(c.at, r.max - vec2(PAD, PAD));
        let enter = !wanted.is_empty() && ui.input(|i| i.key_pressed(Key::Enter));
        let mut picked = all.first().filter(|_| enter).map(|c| c.code.clone());
        let mut inner = kit::part(ui, rows, "countries");
        inner.set_clip_rect(rows.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical().auto_shrink(false).show(&mut inner, |ui| {
            let top = ui.max_rect().min;
            ui.allocate_rect(Rect::from_min_size(top, vec2(rows.width(), all.len() as f32 * ITEM)), Sense::hover());
            for (k, country) in all.iter().enumerate() {
                let r = Rect::from_min_size(top + vec2(0.0, k as f32 * ITEM), vec2(rows.width() - 10.0, ITEM));
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let on = country.name == charts.country;
                let press = kit::choose(ui, r, &country.code, &country.name, on);
                kit::fill(ui.painter(), r, 13.0, look.veil(0.10 * kit::warmth(ui, &press)));
                kit::line(ui.painter(), pos2(r.left() + 14.0, r.center().y), r.width() - 54.0, &country.name, fonts::body(14.0), look.text);
                if on {
                    kit::icon(ui.painter(), icons::TICK, pos2(r.right() - 20.0, r.center().y), 20.0, look.accent_text);
                }
                kit::focus(ui, &look, &press, 13.0);
                if press.clicked() {
                    picked = Some(country.code.clone());
                }
            }
        });
        if all.is_empty() {
            kit::lines(ui.painter(), rows.min + vec2(14.0, 10.0), rows.width() - 28.0, 3, "YouTube has no charts for a country with this name.", &fonts::body(14.0), look.sub);
        }
        let Some(code) = picked else { return true };
        self.ask(Command::Charts(code));
        false
    }

    /// What is known about a song, as pairs of words.
    fn details(&self, song: &Track) -> Vec<(&'static str, String)> {
        let mut all = vec![("Artist", song.artist_names())];
        if let Some(a) = &song.album {
            all.push(("Album", a.name.clone()));
        }
        if let Some(s) = song.duration_s {
            all.push(("Length", kit::clock(s)));
        }
        if let Some(by) = &song.added.by {
            all.push(("Added by", by.name.clone()));
        }
        if let Some(t) = song.added.at.and_then(|t| chrono::DateTime::from_timestamp(t as i64, 0)) {
            all.push(("Added", kit::moment(&t.with_timezone(&chrono::Local))));
        }
        all
    }

    fn details_menu(&mut self, ui: &Ui, r: Rect, song: &Arc<Track>) -> bool {
        let look = self.look;
        let left = r.left() + 20.0;
        kit::line(ui.painter(), pos2(left, r.top() + 28.0), r.width() - 40.0, &song.title, fonts::semi(15.0), look.text);
        for (k, (what, text)) in self.details(song).into_iter().enumerate() {
            let y = r.top() + 60.0 + k as f32 * 24.0;
            kit::line(ui.painter(), pos2(left, y), 70.0, what, fonts::body(13.0), look.sub);
            kit::line(ui.painter(), pos2(left + 74.0, y), r.width() - 114.0, &text, fonts::body(13.0), look.text);
        }
        true
    }

    fn volume_menu(&mut self, ui: &Ui, r: Rect) -> bool {
        let look = self.look;
        let volume = self.now.deck.volume;
        kit::line(ui.painter(), pos2(r.left() + 20.0, r.top() + 24.0), 150.0, "Volume", fonts::semi(15.0), look.text);
        let percent = format!("{} %", (volume * 100.0).round());
        ui.painter().text(pos2(r.right() - 20.0, r.top() + 24.0), Align2::RIGHT_CENTER, percent, fonts::body(14.0), look.sub);
        let track = Rect::from_center_size(pos2(r.center().x, r.top() + 56.0), vec2(r.width() - 40.0, 24.0));
        if let Some(v) = kit::slider(ui, &look, track, "Volume", volume) {
            self.ask(Command::Play(Order::Volume(v)));
        }
        true
    }
}

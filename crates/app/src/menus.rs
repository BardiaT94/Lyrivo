//! What opens over the page: the menu of a song, the playlists to put it in, its details
//! and the volume. One at a time, on glass; a press anywhere else closes it, and so does Esc.

use std::sync::Arc;

use egui::{Align2, Key, Modifiers, Order as Layer, Pos2, Rect, Sense, Ui, pos2, vec2};
use model::{Rating, Track};

use crate::app::App;
use crate::backend::{Command, Reading};
use crate::deck::{Order, Sleep, Stops};
use lyrivo_core::concerts::Seller;
use lyrivo_core::downloads::State;
use crate::edits::Edit;
use crate::icons::{self, Icon};
use crate::keeping::{CHOICES, used};
use crate::theme::Panel;
use crate::{fonts, kit, share};

const PAD: f32 = 8.0;
const ITEM: f32 = 40.0;
const RULE: f32 = 13.0;
const TRIO: f32 = 62.0;
/// The menu with what is known about a song, the words at its left, and letters in a line of names.
const DETAILS: f32 = 372.0;
const LABEL: f32 = 100.0;
const NAMES: usize = 32;
const LIST: f32 = 44.0;
/// The parts of the menu for the language of the lyrics.
const ORIGINAL: f32 = 58.0;
const LARGE: f32 = 50.0;
const TRANSLATE: f32 = 66.0;
/// The question before a playlist goes.
const QUESTION: f32 = 92.0;

#[derive(Clone)]
pub enum Menu {
    Volume,
    /// `list`: the playlist it was opened in, which it can be taken out of.
    /// `bar`: the one that plays, with what is about the playing.
    Song { song: Arc<Track>, list: Option<String>, bar: bool },
    Pick(Arc<Track>),
    /// To send it to somebody, from this line of it on.
    Share(Arc<Track>, Option<usize>),
    /// A picture of its lines: see `share.rs`.
    Picture,
    Details(Arc<Track>),
    /// What can be done with a playlist, by its id.
    List(String),
    /// How far its download is, and what can be done about it.
    Download(String),
    /// Whether it is really to go.
    DeleteList(model::Playlist),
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
    /// Several have tickets for a concert.
    Tickets(Vec<Seller>),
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

/// Names in lines of so many letters at most. One that is longer has a line of its own.
fn broken(names: &str, most: usize) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    for name in names.split(", ") {
        match lines.last_mut() {
            Some(l) if l.chars().count() + name.chars().count() + 2 <= most => *l = format!("{l}, {name}"),
            _ => lines.push(name.to_owned()),
        }
    }
    lines
}

/// How many items lead to its artists and its album.
fn leads(song: &Track) -> usize {
    song.artists.len().min(ARTISTS) + song.album.is_some() as usize
}

/// What the menu of a playlist can do.
#[derive(Clone, Copy, PartialEq)]
enum ListItem {
    Play,
    Default,
    NoDefault,
    Pin(bool),
    /// To this place; `None` at the end, where it goes no further.
    Move(Option<usize>),
    Download(bool),
    /// No more of it.
    Enough,
    Rule,
    Delete,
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
        if let Menu::Details(song) = &what {
            self.ask(Command::Credits(song.id.clone()));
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

    fn open_lists(&self) -> Vec<model::Playlist> {
        self.now.lists.iter().filter(|l| l.adds).cloned().collect()
    }

    fn menu_size(&self, what: &Menu, all: Rect) -> egui::Vec2 {
        let height = match what {
            Menu::Volume => return vec2(250.0, 84.0),
            Menu::Details(song) => return vec2(DETAILS, 2.0 * PAD + 46.0 + self.details(song).len() as f32 * 24.0),
            Menu::Song { song, list, bar } => {
                let playing = self.now.deck.song.as_ref().is_some_and(|s| s.id == song.id);
                let own = list.as_ref().is_some_and(|l| self.now.lists.iter().any(|p| p.adds && p.id == *l) && song.can_go());
                TRIO + 8.0 + ITEM * (4 + !playing as usize + own as usize + *bar as usize + leads(song)) as f32 + RULE * 2.0
            }
            Menu::List(id) => self.list_items(id).iter().map(|i| if i.2 == ListItem::Rule { RULE } else { ITEM }).sum(),
            Menu::Share(song, line) => (2 + self.moment(song, *line).is_some() as usize + self.has_words(song) as usize) as f32 * ITEM,
            Menu::Picture => return App::picture_size(all),
            Menu::Download(id) => return vec2(330.0, 2.0 * PAD + 70.0 + ITEM * (1 + self.stuck(id).is_some() as usize + self.now.downloads.get(id).is_some_and(|d| d.can_stop()) as usize + self.now.downloads.get(id).is_some_and(|d| matches!(d.state, State::Large(_))) as usize) as f32),
            Menu::DeleteList(_) => return vec2(330.0, QUESTION + 2.0 * ITEM + 2.0 * PAD),
            Menu::Sleep => 40.0 + SLEEPS.len() as f32 * ITEM,
            Menu::Keep => 40.0 + CHOICES.len() as f32 * ITEM,
            Menu::Tickets(all) => 40.0 + all.len() as f32 * ITEM,
            Menu::Forget => 56.0 + 2.0 * ITEM,
            Menu::AddList => 56.0 + ITEM + (self.open_lists().len().max(1) as f32 * LIST).min(all.height() * 0.6),
            Menu::Language => {
                let large = if self.now.deck.translation.is_some() { LARGE } else { 0.0 };
                return vec2(318.0, ORIGINAL + large + TRANSLATE + (all.height() * 0.5).min(ITEM * 8.5) + 2.0 * PAD);
            }
            Menu::Countries => 48.0 + 8.0 + (all.height() * 0.6).min(420.0),
            Menu::Pick(_) => {
                let most = all.height() * 0.72 - 130.0;
                56.0 + (self.open_lists().len() as f32 * LIST).min(most) + RULE + LIST
            }
        };
        vec2(290.0, height + 2.0 * PAD)
    }

    pub fn menu(&mut self, all: Rect) {
        if !self.menu.as_ref().is_some_and(|m| matches!(m.what, Menu::Picture)) {
            // Closed: its pixels and its fonts go.
            self.share = None;
        }
        let Some(open) = &self.menu else { return };
        let ctx = self.ctx.clone();
        let (what, anchor, since) = (open.what.clone(), open.anchor, open.since);
        let size = self.menu_size(&what, all);
        // Above what it belongs to, or below where there is no room; it rises while it opens.
        let t = (((ctx.input(|i| i.time) - since) / 0.18).clamp(0.0, 1.0)) as f32;
        if t < 1.0 {
            ctx.request_repaint();
        }
        // One that belongs to a place under the mouse opens down and to the right of it.
        let mouse = anchor.width() == 0.0;
        let above = !mouse && anchor.top() - 10.0 - size.y >= 10.0;
        let y = if above { anchor.top() - 10.0 - size.y } else { (anchor.bottom() + 8.0).min(all.bottom() - size.y - 10.0) };
        let x = (if mouse { anchor.left() } else { anchor.right() - size.x }).clamp(10.0, (all.right() - size.x - 10.0).max(10.0));
        let (x, y) = if matches!(what, Menu::Picture) { (all.center().x - size.x / 2.0, all.center().y - size.y / 2.0) } else { (x, y) };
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
                Menu::Share(song, line) => self.share_menu(ui, r, anchor, &song, line),
                Menu::Picture => self.picture_menu(ui, r),
                Menu::Details(song) => self.details_menu(ui, r, &song),
                Menu::List(id) => self.list_menu(ui, r, anchor, &id),
                Menu::Download(id) => self.download_menu(ui, r, &id),
                Menu::DeleteList(list) => self.delete_list_menu(ui, r, &list, ctx.input(|i| i.time) - since),
                Menu::Countries => self.countries_menu(ui, r),
                Menu::Sleep => self.sleep_menu(ui, r),
                Menu::Keep => self.keep_menu(ui, r),
                Menu::Forget => self.forget_menu(ui, r),
                Menu::Tickets(all) => self.tickets_menu(ui, r, &all),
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

    /// An item that cannot be used now keeps its place, so that the others keep theirs.
    fn item_off(&self, ui: &Ui, r: Rect, icon: Icon, name: &str) {
        let faint = self.look.sub.gamma_multiply(0.5);
        kit::icon(ui.painter(), icon, pos2(r.left() + 22.0, r.center().y), 20.0, faint);
        kit::line(ui.painter(), pos2(r.left() + 44.0, r.center().y), r.width() - 56.0, name, fonts::body(14.0), faint);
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
            (icons::SHARE, "Share", false),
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
                        self.open_menu(Menu::Share(song.clone(), None), anchor);
                        return true;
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
        if let Some(l) = list.and_then(|l| self.now.lists.iter().find(|p| p.adds && p.id == l && song.can_go())).cloned()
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
        if self.item(ui, c.take(ITEM), icons::VIDEO, "Watch the video on YouTube") {
            self.ask(Command::Video((**song).clone()));
            keep = false;
        }
        if self.item(ui, c.take(ITEM), icons::INFO, "Song details") {
            self.open_menu(Menu::Details(song.clone()), anchor);
            return true;
        }
        if self.item(ui, c.take(ITEM), icons::WORDS, "Find on Musixmatch") {
            self.open_link(&lyrivo_core::pages::musixmatch(song));
            keep = false;
        }
        keep
    }

    /// Where a link into the song would begin, in ms: at this line, or where the song is.
    fn moment(&self, song: &Track, line: Option<usize>) -> Option<u32> {
        let deck = self.now.deck.song.as_ref().filter(|s| s.id == song.id).map(|_| &self.now.deck)?;
        let ms = deck.clock.ms() as u32;
        let lyrics = deck.lyrics.as_ref().filter(|l| l.timed);
        let line = lyrics.and_then(|l| l.lines.get(line.or_else(|| crate::sheet::sung_line(l, ms))?));
        Some(line.map_or(ms, |l| l.start_ms)).filter(|ms| *ms >= 1000)
    }

    fn share_menu(&mut self, ui: &Ui, r: Rect, anchor: Rect, song: &Arc<Track>, line: Option<usize>) -> bool {
        let mut c = Column { at: r.min + vec2(PAD, PAD), width: r.width() - 2.0 * PAD };
        if self.item(ui, c.take(ITEM), icons::SHARE, "Copy link") {
            ui.ctx().copy_text(share::link(&song.id, None));
            self.say("Link copied");
            return false;
        }
        if let Some(ms) = self.moment(song, line)
            && self.item(ui, c.take(ITEM), icons::PLAY, &format!("Copy link that starts at {}", kit::clock(ms / 1000)))
        {
            ui.ctx().copy_text(share::link(&song.id, Some(ms)));
            self.say(&format!("Link copied. It starts at {}", kit::clock(ms / 1000)));
            return false;
        }
        if self.item(ui, c.take(ITEM), icons::TALK, "Send in Telegram") {
            self.open_link(&share::telegram(song));
            return false;
        }
        if self.has_words(song) && self.item(ui, c.take(ITEM), icons::WORDS, if line.is_some() { "Picture of this line" } else { "Picture of a line" }) {
            if self.begin_picture(line) {
                self.open_menu(Menu::Picture, anchor);
            }
            return true;
        }
        true
    }

    fn list_items(&self, id: &str) -> Vec<(Icon, &'static str, ListItem)> {
        let Some(l) = self.now.lists.iter().find(|l| l.id == id) else { return vec![] };
        let mut all = vec![(icons::PLAY, "Play", ListItem::Play)];
        // The default one is at the top as it is.
        if self.now.add_list.as_ref().is_none_or(|a| a.id != id) {
            if l.adds {
                all.push((icons::STAR, "Make it the default", ListItem::Default));
            }
            let pinned = self.now.pinned.contains(&l.id);
            all.push((icons::PIN, if pinned { "Unpin" } else { "Pin to the top" }, ListItem::Pin(!pinned)));
        } else {
            all.push((icons::STARRED, "No longer the default", ListItem::NoDefault));
        }
        if self.now.downloads.contains_key(id) {
            if self.now.downloads.get(id).is_some_and(|d| d.can_stop()) {
                all.push((icons::TICK, "Stop the download here", ListItem::Enough));
            }
            all.push((icons::KEEP, "Remove the download", ListItem::Download(false)));
        } else if self.has_premium() {
            all.push((icons::KEEP, "Download", ListItem::Download(true)));
        }
        if let Some((at, count)) = self.now.place(id).filter(|p| p.1 > 1) {
            all.push((icons::UP, "Move up", ListItem::Move(at.checked_sub(1))));
            all.push((icons::DOWN, "Move down", ListItem::Move(Some(at + 1).filter(|to| *to < count))));
        }
        if !lyrivo_core::arrange::stays(id) {
            all.push((icons::DELETE, "", ListItem::Rule));
            all.push((icons::DELETE, if l.own { "Delete" } else { "Remove from library" }, ListItem::Delete));
        }
        all
    }

    fn list_menu(&mut self, ui: &Ui, r: Rect, anchor: Rect, id: &str) -> bool {
        let mut c = Column { at: r.min + vec2(PAD, PAD), width: r.width() - 2.0 * PAD };
        let items = self.list_items(id);
        let mut keep = !items.is_empty();
        for (icon, name, what) in items {
            let list = id.to_owned();
            match what {
                ListItem::Rule => self.rule(ui, c.take(RULE)),
                ListItem::Move(None) => self.item_off(ui, c.take(ITEM), icon, name),
                _ if !self.item(ui, c.take(ITEM), icon, name) => {}
                // It stays open: one place is seldom far enough.
                ListItem::Move(Some(to)) => self.edit(Edit::Place { list, to }),
                ListItem::Play => {
                    let title = self.now.lists.iter().find(|l| l.id == id).map(|l| l.title.clone()).unwrap_or_default();
                    let card = model::Card { kind: model::Kind::Playlist, id: list, title, subtitle: String::new(), cover: None, song: None };
                    self.ask(Command::PlayCard { card, shuffled: false });
                    keep = false;
                }
                ListItem::Default => {
                    self.edit(Edit::AddHere(list));
                    keep = false;
                }
                ListItem::Download(on) => {
                    if on {
                        self.asked_large = Some((list.clone(), anchor.right_top()));
                    }
                    self.ask(if on { Command::Download(list) } else { Command::Undownload(list) });
                    keep = false;
                }
                ListItem::Enough => {
                    self.ask(Command::StopDownload(list));
                    keep = false;
                }
                ListItem::NoDefault => {
                    self.edit(Edit::AddNowhere);
                    keep = false;
                }
                ListItem::Pin(on) => {
                    self.edit(Edit::Pin { list, on });
                    keep = false;
                }
                ListItem::Delete => {
                    if let Some(l) = self.now.lists.iter().find(|l| l.id == id).cloned() {
                        self.open_menu(Menu::DeleteList(l), anchor);
                    }
                    return true;
                }
            }
        }
        keep
    }

    /// What can be done where a download waits.
    fn stuck(&self, id: &str) -> Option<(&'static str, Command)> {
        match self.now.downloads.get(id)?.state {
            State::Wifi => Some(("Go on with mobile internet", Command::DownloadAnyway)),
            State::Large(_) => Some(("Download it all the same", Command::DownloadLarge(id.to_owned(), false))),
            State::Stopped(_) => Some(("Try again", Command::Download(id.to_owned()))),
            State::Enough => Some(("Download the rest", Command::Download(id.to_owned()))),
            State::Coming | State::Here => None,
        }
    }

    fn download_menu(&mut self, ui: &Ui, r: Rect, id: &str) -> bool {
        let look = self.look;
        let Some(d) = self.now.downloads.get(id).cloned() else { return false };
        let mut c = Column { at: r.min + vec2(PAD, PAD), width: r.width() - 2.0 * PAD };
        let head = c.take(70.0);
        let (x, width) = (head.left() + 12.0, head.width() - 24.0);
        let large = matches!(d.state, State::Large(_));
        let count = if large && d.here == 0 {
            "This is a very large download".to_owned()
        } else if d.state == State::Enough {
            format!("{} {} here", kit::thousands(d.here), if d.here == 1 { "song is" } else { "songs are" })
        } else { format!("{} of {} songs are here", kit::thousands(d.here), kit::thousands(d.all)) };
        kit::line(ui.painter(), pos2(x, head.top() + 16.0), width, &count, fonts::semi(15.0), look.text);
        let note = match &d.state {
            State::Coming => "The others come one after another while Lyrivo is open.",
            State::Enough => "You stopped the download there. They play without the internet.",
            State::Here if d.here < d.all => "YouTube does not give the others.",
            State::Here => "They play without the internet.",
            State::Wifi => "This is mobile internet. It goes on with Wi-Fi.",
            State::Large(why) | State::Stopped(why) => why,
        };
        kit::lines(ui.painter(), pos2(x, head.top() + 28.0), width, 2, note, &fonts::body(13.0), look.sub);
        if let Some((name, what)) = self.stuck(id)
            && self.item(ui, c.take(ITEM), if large || d.state == State::Enough { icons::KEEP } else { icons::REPEAT }, name)
        {
            self.ask(what);
            return false;
        }
        if large && self.item(ui, c.take(ITEM), icons::TICK, "Download it, and do not ask again") {
            self.ask(Command::DownloadLarge(id.to_owned(), true));
            return false;
        }
        if d.can_stop() && self.item(ui, c.take(ITEM), icons::TICK, "Stop here and keep these") {
            self.ask(Command::StopDownload(id.to_owned()));
            return false;
        }
        if self.item(ui, c.take(ITEM), icons::CLOSE, if large && d.here == 0 { "Leave it" } else { "Remove the download" }) {
            self.ask(Command::Undownload(id.to_owned()));
            return false;
        }
        true
    }

    /// `open`: for how many seconds. The second half of a double click deletes nothing.
    fn delete_list_menu(&mut self, ui: &Ui, r: Rect, list: &model::Playlist, open: f64) -> bool {
        const SOON: f64 = 0.5;
        let look = self.look;
        let mut c = Column { at: r.min + vec2(PAD, PAD), width: r.width() - 2.0 * PAD };
        let head = c.take(QUESTION);
        let read = self.now.songs.get(&list.id).filter(|s| s.reading == Reading::No).map(|s| s.tracks.len());
        let count = crate::app::about(&list.subtitle, read);
        let (question, note, yes, no) = if list.own {
            ("Delete this playlist for good?", "It goes from YouTube Music too, on all your devices.", "Delete it", "Keep it")
        } else {
            ("Remove it from your library?", "The playlist itself stays on YouTube Music.", "Remove it", "Keep it")
        };
        let (x, width) = (head.left() + 12.0, head.width() - 24.0);
        kit::line(ui.painter(), pos2(x, head.top() + 16.0), width, question, fonts::semi(15.0), look.text);
        kit::line(ui.painter(), pos2(x, head.top() + 40.0), width, &format!("{}, {count}", list.title), fonts::body(14.0), look.text);
        kit::line(ui.painter(), pos2(x, head.top() + 62.0), width, note, fonts::body(13.0), look.sub);
        if self.item(ui, c.take(ITEM), icons::DELETE, yes) && open > SOON {
            self.leave_list(&list.id);
            self.edit(Edit::DeleteList(list.id.clone()));
            return false;
        }
        !self.item(ui, c.take(ITEM), icons::CLOSE, no)
    }

    fn pick_menu(&mut self, ui: &mut Ui, r: Rect, song: &Arc<Track>) -> bool {
        let look = self.look;
        let mut c = Column { at: r.min + vec2(PAD, PAD), width: r.width() - 2.0 * PAD };
        let head = c.take(56.0);
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.top() + 16.0), head.width() - 24.0, "Add to", fonts::semi(15.0), look.text);
        let note = "One click on Add goes to the star.";
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.top() + 37.0), head.width() - 24.0, note, fonts::body(13.0), look.sub);
        let mut keep = true;
        let lists = self.open_lists();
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
                let default = add.as_ref() == Some(&l.id);
                let name = if default { "One click on Add puts songs here. Click to stop that" } else { "Add here with one click from now on" };
                let star = pos2(r.right() - 20.0, r.center().y);
                let icon = if default { icons::STARRED } else { icons::STAR };
                if kit::round(ui, &look, star, icon, ("star", &l.id), name, default, look.sub).clicked() {
                    self.edit(if default { Edit::AddNowhere } else { Edit::AddHere(l.id.clone()) });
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

    fn tickets_menu(&mut self, ui: &Ui, r: Rect, all: &[Seller]) -> bool {
        let mut c = Column { at: r.min + vec2(PAD, PAD), width: r.width() - 2.0 * PAD };
        let head = c.take(40.0);
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.center().y), head.width() - 24.0, "Tickets from", fonts::semi(15.0), self.look.text);
        for s in all {
            if self.item(ui, c.take(ITEM), icons::CONCERTS, &s.name) {
                self.open_link(&s.url);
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
        let note = if room.loaded_bytes > 0 { format!("{}. Your downloads stay", used(&room)) } else { used(&room) };
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.top() + 37.0), head.width() - 24.0, &note, fonts::body(13.0), look.sub);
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
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.top() + 16.0), head.width() - 24.0, "Default playlist", fonts::semi(15.0), look.text);
        let lists = self.open_lists();
        let note = if lists.is_empty() { "You have no playlist to put songs into yet." } else { "One click on Add puts songs there." };
        kit::line(ui.painter(), pos2(head.left() + 12.0, head.top() + 37.0), head.width() - 24.0, note, fonts::body(13.0), look.sub);
        if self.one_of(ui, c.take(ITEM), "Ask each time", self.now.no_default) {
            self.edit(Edit::AddNowhere);
            return false;
        }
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
                    kit::icon(ui.painter(), icons::STARRED, pos2(r.right() - 20.0, r.center().y), 20.0, look.accent_text);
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
    fn details(&self, song: &Track) -> Vec<(String, String)> {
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
        let mut all: Vec<(String, String)> = all.into_iter().map(|(what, text)| (what.to_owned(), text)).collect();
        // Who sings is said above already.
        for c in self.now.credits.get(&song.id).and_then(|s| s.it.as_ref()).into_iter().flat_map(|c| c.iter()).filter(|c| c.names != song.artist_names()) {
            for (k, names) in broken(&c.names, NAMES).into_iter().enumerate() {
                all.push((if k == 0 { c.what.clone() } else { String::new() }, names));
            }
        }
        all
    }

    fn details_menu(&mut self, ui: &Ui, r: Rect, song: &Arc<Track>) -> bool {
        let look = self.look;
        let left = r.left() + 20.0;
        kit::line(ui.painter(), pos2(left, r.top() + 28.0), r.width() - 40.0, &song.title, fonts::semi(15.0), look.text);
        for (k, (what, text)) in self.details(song).into_iter().enumerate() {
            let y = r.top() + 60.0 + k as f32 * 24.0;
            kit::line(ui.painter(), pos2(left, y), LABEL - 6.0, &what, fonts::body(13.0), look.sub);
            kit::line(ui.painter(), pos2(left + LABEL, y), r.width() - 40.0 - LABEL, &text, fonts::body(13.0), look.text);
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

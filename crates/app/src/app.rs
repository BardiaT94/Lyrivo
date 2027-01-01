//! The app's one window: the side, the page and the bar.

use std::sync::Arc;
use std::time::Instant;

use egui::{Align2, Context, CursorIcon, Rect, Sense, Ui, ViewportCommand, pos2, vec2};
use lyrivo_core::about::{LINKS, VERSION, WORDS};
use lyrivo_core::arrange::{first_names, together};
use lyrivo_core::concerts::FAR;
use lyrivo_core::downloads::State;
use lyrivo_core::light::{self, Light, toward};
use lyrivo_core::theme::ACCENTS;
use lyrivo_core::themes::{ALL, Palette};

use crate::backend::{Backend, Command, Reading, Snapshot, Who};
use crate::deck::Order;
use crate::glass::{self, Baked, Kept, Pane, Plate, Rim, Room};
use crate::edits::Edit;
use crate::icons::{self, Icon};
use crate::kit;
use crate::menus::Menu;
use crate::cards::HEAD;
use crate::rows::Rows;
use crate::pictures::Pictures;
use crate::settings::{Saver, Settings};
use crate::theme::{self, GLASSES, Glass, Look, Panel, color};
use crate::{fonts, keeping, system};

const GAP: f32 = 10.0;
const SIDE: f32 = 240.0;
const BAR: f32 = 103.0;
/// The line at the top of the page with the window's buttons, and the room they take there.
const STRIP: f32 = 40.0;
pub const BUTTONS: f32 = 122.0;
/// Where macOS's own three buttons stand in the side: the first one's left edge, in line with
/// the logo, and the middle of them all.
#[cfg(any(target_os = "macos", feature = "demo", test))]
pub const LIGHTS: egui::Pos2 = pos2(GAP + 18.0, 34.0);
/// From one song's light to the next, in seconds.
const FADE: f64 = 0.5;
/// A page lower than this scrolls as a whole.
const LOW: f32 = 500.0;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Home,
    Search,
    /// What came out lately.
    New,
    Concerts,
    Settings,
    /// A playlist, by its id.
    List(String),
    Artist(String),
    Album(String),
    /// Everything heard lately.
    Recent,
    Charts,
    /// The playlists for a mood, by its id, and its name.
    Mood(String, String),
}

impl Page {
    /// The ones in the side, which are always one click away: no way back is offered there.
    /// Settings have one, as somebody only looks in and goes on where they were.
    fn main(&self) -> bool {
        matches!(self, Page::Home | Page::Search | Page::New | Page::Concerts)
    }
}

/// The background's light, on its way from one picture to another.
struct Lit {
    look: Look,
    glass: Glass,
    from: Baked,
    to: Baked,
    since: f64,
    /// The song changed: the picture has to be made again.
    stale: bool,
}

pub struct App {
    pub look: Look,
    pub quit: bool,
    pub settings: Settings,
    saver: Saver,
    pub page: Page,
    /// The pages before this one.
    pub back: crate::way::Way,
    pub search: crate::search::Typed,
    /// The place in Settings that concerts are near to, and that somebody comes to change it.
    pub place: crate::concerts::Typed,
    pub to_place: bool,
    /// The lyrics over the page.
    pub sheet: crate::sheet::Sheet,
    /// Something played since the start: Home no longer offers to go on.
    pub sounded: bool,
    /// The desktop draws no buttons around windows, and its users miss them.
    bare: bool,
    /// None in the demo.
    backend: Option<Backend>,
    /// What the backend has to show, as of this picture.
    pub now: Arc<Snapshot>,
    pub pictures: Pictures,
    /// The light of the song that is playing.
    light: Option<Arc<Light>>,
    lit: Option<Lit>,
    lights: u64,
    room: Kept<Room>,
    pub panes: [Kept<Pane>; 2],
    pub ctx: Context,
    pub menu: Option<crate::menus::Open>,
    pub said: Option<crate::bar::Said>,
    /// The picture of a line that is being made, and the look chosen last.
    pub share: Option<crate::share::Share>,
    pub style: crate::picture::Style,
    /// A download that was chosen just now, and where.
    pub asked_large: Option<(String, egui::Pos2)>,
    /// The number of the last news that was shown.
    pub heard: u64,
    /// The number of the last page of the internet that was opened.
    opened: u64,
    /// A cover that is looked at.
    pub large: Option<crate::large::Large>,
    /// The shelf that Home shows, by its title.
    pub around: String,
    #[cfg(feature = "demo")]
    pub demo: crate::demo::Demo,
}

impl App {
    pub fn new(ctx: &Context, wake: crate::window::Waker, #[cfg(feature = "demo")] demo: crate::demo::Demo) -> App {
        fonts::install(ctx);
        fonts::more(ctx);
        #[allow(unused_mut)]
        let mut settings = crate::settings::load();
        #[cfg(feature = "demo")]
        demo.change(&mut settings);
        // The one that was chosen may be gone.
        settings.theme = theme::find(&settings.theme).name.into();
        let look = look(&settings);
        dress(ctx, &look);
        let pictures = Pictures::new();
        #[cfg(feature = "demo")]
        let real = demo.real;
        #[cfg(not(feature = "demo"))]
        let real = true;
        let place = system::Place::usual();
        #[cfg(feature = "demo")]
        let place = demo.place(place);
        let backend = place.filter(|_| real).map(|p| system::start(p, pictures.line(), wake));
        App {
            look,
            quit: false,
            settings,
            saver: Saver::start(),
            page: Page::Home,
            back: Default::default(),
            search: Default::default(),
            place: Default::default(),
            to_place: false,
            sheet: Default::default(),
            sounded: false,
            bare: needs_buttons(),
            backend,
            now: Arc::default(),
            pictures,
            light: None,
            lit: None,
            lights: 0,
            room: Kept::default(),
            panes: Default::default(),
            ctx: ctx.clone(),
            menu: None,
            said: None,
            share: None,
            style: Default::default(),
            asked_large: None,
            heard: 0,
            opened: 0,
            large: None,
            around: String::new(),
            #[cfg(feature = "demo")]
            demo,
        }
    }

    /// A new window, for an app that is there already.
    pub fn new_window(&mut self, ctx: &Context) {
        self.no_window();
        fonts::install(ctx);
        fonts::more(ctx);
        dress(ctx, &self.look);
        self.ctx = ctx.clone();
        if let Some(b) = &self.backend {
            // What was said meanwhile is old by now.
            self.heard = b.now().news.as_ref().map_or(self.heard, |n| n.number);
        }
        self.arrived();
        self.search.focus = false;
    }

    /// The window is gone: so is everything that was on its card, and its clock.
    pub fn no_window(&mut self) {
        self.hear_no_more();
        self.ctx = Context::default();
        self.pictures.forget();
        (self.lit, self.menu, self.said, self.large) = (None, None, None, None);
        (self.room, self.panes) = Default::default();
        self.sheet.no_window();
        self.search.no_window();
    }

    /// Whether the music goes on without the window.
    pub fn stays(&self) -> bool {
        self.settings.stay && self.backend.as_ref().is_some_and(|b| b.now().tray)
    }

    #[cfg(any(target_os = "macos", windows))]
    pub fn backend(&self) -> Option<&Backend> {
        self.backend.as_ref()
    }

    /// A page of the internet the backend found for somebody.
    fn take_link(&mut self) {
        if let Some((number, url)) = self.now.opens.clone().filter(|o| o.0 > self.opened) {
            self.opened = number;
            self.open_link(&url);
        }
    }

    fn take_light(&mut self) {
        let new = &self.now.deck.light;
        if self.light.as_ref().map(Arc::as_ptr) == new.as_ref().map(Arc::as_ptr) {
            return;
        }
        self.light.clone_from(new);
        if let Some(lit) = &mut self.lit {
            lit.stale = true;
        }
    }

    pub fn change(&mut self, ctx: &Context, f: impl FnOnce(&mut Settings)) {
        f(&mut self.settings);
        self.look = look(&self.settings);
        dress(ctx, &self.look);
        self.saver.save(&self.settings);
    }

    /// The glass that is drawn: none where the graphics card can't.
    pub fn glass(&self) -> Glass {
        if glass::works() { self.settings.glass } else { Glass::Off }
    }

    pub fn frame(&mut self, ui: &mut Ui) {
        #[cfg(feature = "demo")]
        crate::demo::Demo::frame(self, ui.ctx());
        let ctx = ui.ctx().clone();
        if let Some(b) = &self.backend {
            self.now = b.now();
        }
        self.take_link();
        self.take_light();
        self.keys(&ctx);
        self.pictures.arrive(&ctx);
        let all = ctx.content_rect();
        ui.set_clip_rect(all);
        edges(&ctx, all);
        let inner = all.shrink(GAP);
        let side = Rect::from_min_size(inner.min, vec2(SIDE, inner.height()));
        let page = Rect::from_min_max(pos2(side.right() + GAP, inner.top()), inner.max);
        self.panels(ui, all, side, page);
        self.side(ui, side);
        self.page(ui, page);
        if self.has_buttons() {
            // Over the lyrics too: they are the window's.
            self.window_buttons(ui, page);
        }
        let bar = Rect::from_min_max(
            pos2(page.left() + 26.0, all.bottom() - 26.0 - BAR),
            pos2(page.right() - 20.0, all.bottom() - 26.0),
        );
        egui::Area::new(egui::Id::unique("bar"))
            .order(egui::Order::Middle)
            .fixed_pos(bar.min)
            .constrain(false)
            .fade_in(false)
            .show(&ctx, |ui| {
                ui.set_clip_rect(all);
                // What lies under the bar does not feel the mouse through it.
                ui.allocate_rect(bar, Sense::click());
                self.bar(ui, all, bar);
            });
        self.toast(all, page);
        self.large_question();
        self.menu(all);
        self.large_cover(all);
    }

    /// Called with the finished picture, before it is shown.
    pub fn painted(&mut self, painter: &egui_glow::Painter, size: [u32; 2], begun: Instant) {
        #[cfg(feature = "demo")]
        self.demo.painted(painter, size, begun);
        #[cfg(not(feature = "demo"))]
        let _ = (painter, size, begun);
    }

    pub fn rim(&self, extra: f32) -> Rim {
        let g = self.glass().strength();
        Rim { color: self.look.text, ring: 0.05 + 0.06 * g + extra, shine: (0.16 + 4.0 * extra) * g }
    }

    /// The background with the side and the page on it.
    fn panels(&mut self, ui: &Ui, all: Rect, side: Rect, page: Rect) {
        let g = self.glass();
        let look = self.look;
        let plate = |rect, panel| Plate { rect, radius: 20.0, color: look.panel_color(panel), cover: look.cover(panel, g) };
        let (side, page) = (plate(side, Panel::Side), plate(page, Panel::Page));
        if g == Glass::Off {
            self.lit = None;
            for p in [side, page] {
                plain(ui, p, self.rim(0.0));
            }
            return;
        }
        let now = ui.input(|i| i.time);
        let share = |l: &Lit| (((now - l.since) / FADE).clamp(0.0, 1.0)) as f32;
        let stale = self.lit.as_ref().is_none_or(|l| l.look != look || l.glass != g || l.stale);
        if stale {
            let mut picture = |pixels: Vec<[f32; 3]>| {
                self.lights += 1;
                Baked { id: self.lights, pixels: Arc::new(pixels) }
            };
            let to = picture(light::over(self.light.as_deref(), &look.core, g));
            self.lit = Some(match self.lit.take() {
                // The first picture is simply there.
                None => Lit { look, glass: g, from: to.clone(), to, since: f64::MIN, stale: false },
                // A change in the middle of a change goes on from what is on the screen.
                Some(old) => {
                    let t = share(&old);
                    let from = if t >= 1.0 {
                        old.to
                    } else {
                        picture(old.from.pixels.iter().zip(old.to.pixels.iter()).map(|(a, b)| toward(*a, *b, t)).collect())
                    };
                    Lit { look, glass: g, from, to, since: now, stale: false }
                }
            });
        }
        let Some(lit) = &self.lit else { return };
        let at = share(lit);
        if at < 1.0 {
            ui.ctx().request_repaint();
        }
        let room = Room { from: lit.from.clone(), to: lit.to.clone(), at, side, page, rim: self.rim(0.0) };
        ui.painter().add(self.room.shape(all, room, glass::room));
    }

    /// Where the desktop gives the window no buttons, ours stand in the corner of the page.
    pub fn has_buttons(&self) -> bool {
        self.settings.buttons.unwrap_or(self.bare)
    }

    /// Whether macOS's own buttons stand in the side. In full screen it hides them.
    pub fn has_lights(&self, ctx: &Context) -> bool {
        #[cfg(feature = "demo")]
        let mac = cfg!(target_os = "macos") || self.demo.mac;
        #[cfg(not(feature = "demo"))]
        let mac = cfg!(target_os = "macos");
        mac && ctx.input(|i| i.viewport().fullscreen != Some(true))
    }

    /// Minimize, maximize and close.
    fn window_buttons(&mut self, ui: &Ui, page: Rect) {
        let look = self.look;
        for (k, (icon, name)) in [(icons::CLOSE, "Close"), (icons::MAXIMIZE, "Maximize"), (icons::MINIMIZE, "Minimize")].into_iter().enumerate() {
            let b = Rect::from_center_size(pos2(page.right() - 26.0 - k as f32 * 36.0, page.top() + 24.0), vec2(34.0, 30.0));
            let press = kit::press(ui, b, name, name);
            kit::fill(ui.painter(), b, 15.0, look.veil(0.14 * kit::warmth(ui, &press)));
            kit::icon(ui.painter(), icon, b.center(), 18.0, if press.hovered() { look.text } else { look.sub });
            kit::focus(ui, &look, &press, 14.0);
            if press.clicked() {
                ui.ctx().send_viewport_cmd(match k {
                    0 => ViewportCommand::Close,
                    1 => ViewportCommand::Maximized(!ui.input(|i| i.viewport().maximized.unwrap_or(false))),
                    _ => ViewportCommand::Minimized(true),
                });
            }
        }
    }

    fn side(&mut self, ui: &mut Ui, side: Rect) {
        let look = self.look;
        let top = side.top() + logo_top(self.has_lights(ui.ctx()));
        grip(ui, Rect::from_min_max(side.min, pos2(side.right(), top + 34.0)), "grip");
        let p = ui.painter();
        icons::logo(p, Rect::from_min_size(pos2(side.left() + 18.0, top), vec2(26.0, 26.0)), look.accent);
        p.text(pos2(side.left() + 54.0, top + 13.0), Align2::LEFT_CENTER, "Lyrivo", fonts::bold(19.0), look.text);
        let row = |y: f32| Rect::from_min_size(pos2(side.left() + 8.0, y), vec2(SIDE - 16.0, 40.0));
        let places: [(Page, Icon, &str, f32); 5] = [
            (Page::Home, icons::HOME, "Home", top + 40.0),
            (Page::Search, icons::SEARCH, "Search", top + 80.0),
            (Page::New, icons::NEW, "New", top + 120.0),
            (Page::Concerts, icons::CONCERTS, "Concerts", top + 160.0),
            (Page::Settings, icons::SETTINGS, "Settings", side.bottom() - 48.0),
        ];
        for (page, icon, name, y) in places {
            if kit::nav(ui, &look, row(y), icon, name, self.page == page) {
                self.go(page);
            }
        }
        self.lists(ui, Rect::from_min_max(pos2(side.left() + 8.0, top + 200.0), pos2(side.right() - 8.0, side.bottom() - 54.0)));
    }

    /// The playlists, in the side.
    fn lists(&mut self, ui: &mut Ui, area: Rect) {
        const ROW: f32 = 50.0;
        let look = self.look;
        let lists = self.now.lists.clone();
        let quiet = |ui: &Ui, y: f32, s: &str| {
            kit::lines(ui.painter(), pos2(area.left() + 12.0, y), area.width() - 24.0, 4, s, &fonts::body(12.5), look.sub)
        };
        if self.now.who == Who::Nobody || (lists.is_empty() && self.now.reading == Reading::No) {
            return;
        }
        ui.painter().text(pos2(area.left() + 12.0, area.top() + 26.0), Align2::LEFT_CENTER, "Playlists", fonts::semi(13.0), look.sub);
        let rows = Rect::from_min_max(pos2(area.left(), area.top() + 42.0), area.max);
        if lists.is_empty() {
            match &self.now.reading {
                Reading::Failed(why) => {
                    let y = quiet(ui, rows.top(), why);
                    let r = Rect::from_min_size(pos2(rows.left() + 12.0, y + 10.0), vec2(100.0, 36.0));
                    if kit::button(ui, &look, r, "Try again", false) {
                        self.ask(Command::Refresh);
                    }
                }
                _ => _ = quiet(ui, rows.top(), "Reading your playlists"),
            }
            return;
        }
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rows).id_salt("lists"));
        ui.set_clip_rect(rows);
        let bar = egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
        egui::ScrollArea::vertical().id_salt("lists").auto_shrink(false).scroll_bar_visibility(bar).show(&mut ui, |ui| {
            let top = ui.max_rect().min;
            // The one that is dragged, and the height it would come to, where that is another.
            let mut dragged: Option<(Rect, Option<f32>)> = None;
            ui.allocate_rect(Rect::from_min_size(top, vec2(rows.width(), lists.len() as f32 * ROW)), Sense::hover());
            for (k, l) in lists.iter().enumerate() {
                let r = Rect::from_min_size(top + vec2(0.0, k as f32 * ROW), vec2(rows.width(), ROW));
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let page = Page::List(l.id.clone());
                let here = self.page == page;
                let mut press = kit::choose(ui, r, ("list", &l.id), &l.title, here);
                let place = self.now.place(&l.id).filter(|p| p.1 > 1);
                if let Some((at, count)) = place {
                    press = press.interact(Sense::drag());
                    if (press.dragged() || press.drag_stopped())
                        && let Some(p) = press.interact_pointer_pos()
                    {
                        // Between which two of its kind it would come to stand.
                        let first = top.y + (k - at) as f32 * ROW;
                        let gap = ((p.y - first) / ROW).round().clamp(0.0, count as f32) as usize;
                        let to = if gap > at { gap - 1 } else { gap };
                        if press.dragged() {
                            dragged = Some((r, (to != at).then_some(first + gap as f32 * ROW)));
                            // Near an end of the list it moves on.
                            let by = if p.y < rows.top() + 24.0 { 6.0 } else if p.y > rows.bottom() - 24.0 { -6.0 } else { 0.0 };
                            if by != 0.0 {
                                ui.scroll_with_delta(vec2(0.0, by));
                                ui.ctx().request_repaint();
                            }
                        } else if to != at {
                            self.edit(Edit::Place { list: l.id.clone(), to });
                        }
                    }
                }
                let warm = kit::warmth(ui, &press);
                let back = if here { look.accent.gamma_multiply(0.26) } else { look.veil(0.08 * warm) };
                kit::fill(ui.painter(), r, 14.0, back);
                let cover = Rect::from_min_size(r.min + vec2(8.0, 6.0), vec2(38.0, 38.0));
                self.cover(ui, cover, 9.0, l.cover.as_deref());
                let mark = self.mark(&l.id);
                let (x, w) = (cover.right() + 10.0, r.width() - 66.0 - if mark.is_some() { 28.0 } else { 0.0 });
                if let Some((icon, color)) = mark {
                    kit::icon(ui.painter(), icon, pos2(r.right() - 20.0, r.center().y), 20.0, color);
                }
                kit::line(ui.painter(), pos2(x, r.top() + 17.0), w, &l.title, fonts::semi(14.0), look.text);
                let read = self.now.songs.get(&l.id).filter(|s| s.reading == Reading::No).map(|s| s.tracks.len());
                let count = about(&l.subtitle, read);
                let count = match self.now.downloads.get(&l.id) {
                    Some(d) if d.state == State::Here => format!("{count}, downloaded"),
                    Some(d) if d.state == State::Enough => format!("{count}, {} downloaded", kit::thousands(d.here)),
                    Some(d) => format!("{} of {} downloaded", kit::thousands(d.here), kit::thousands(d.all)),
                    None => count,
                };
                let count = match self.now.people.get(&l.id) {
                    Some(people) => format!("{count}, {}", first_names(people)),
                    None => count,
                };
                kit::line(ui.painter(), pos2(x, r.top() + 34.0), w, &count, fonts::body(12.5), look.sub);
                kit::focus(ui, &look, &press, 14.0);
                if press.clicked() {
                    self.go_aside(page);
                }
                if press.secondary_clicked() {
                    // Beside the names, which stay in sight while one of them moves.
                    let at = pos2(r.right() - 36.0, press.interact_pointer_pos().unwrap_or(r.center()).y);
                    self.open_menu(Menu::List(l.id.clone()), Rect::from_min_size(at, egui::Vec2::ZERO));
                }
            }
            if let Some((r, y)) = dragged {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                ui.painter().rect_stroke(r.shrink(1.0), 14.0, egui::Stroke::new(1.5, look.accent), egui::StrokeKind::Inside);
                if let Some(y) = y {
                    ui.painter().hline(r.left() + 6.0..=r.right() - 6.0, y, egui::Stroke::new(3.0, look.accent));
                }
            }
        });
    }

    pub fn has_premium(&self) -> bool {
        matches!(&self.now.who, Who::Someone(a) if a.premium)
    }

    /// The star of the playlist that gets songs with one click, or the pin of one that is
    /// kept at the top.
    fn mark(&self, list: &str) -> Option<(Icon, egui::Color32)> {
        if self.now.add_list.as_ref().is_some_and(|a| a.id == list) {
            return Some((icons::STARRED, self.look.accent_text));
        }
        self.now.pinned.iter().any(|p| p == list).then_some((icons::PIN, self.look.sub))
    }

    /// Opens a page, and remembers this one.
    pub fn go(&mut self, page: Page) {
        self.sheet.open = false;
        if page == self.page {
            return;
        }
        self.back.go(std::mem::replace(&mut self.page, page), &self.page);
        self.arrived();
    }

    /// Opens a playlist from the side: back from there is Home.
    fn go_aside(&mut self, page: Page) {
        self.sheet.open = false;
        if page != self.page {
            (self.page, self.back) = (page, Default::default());
            self.back.begin();
            self.arrived();
        }
    }

    pub fn go_back(&mut self) {
        let page = self.back.back();
        if page != self.page {
            self.page = page;
            self.arrived();
        }
    }

    /// A playlist is about to be deleted: nobody stays on its page, nor comes back to it.
    pub fn leave_list(&mut self, id: &str) {
        let page = Page::List(id.to_owned());
        self.back.forget(&page);
        if self.page == page {
            self.go_back();
        }
    }

    /// Asks for what the page shows, where it is not there or old.
    pub fn arrived(&mut self) {
        if self.page != Page::Search {
            self.hear_no_more();
        }
        match &self.page {
            Page::Home | Page::Recent | Page::Charts => self.ask(Command::Home),
            Page::List(id) => self.ask(Command::Open(id.clone())),
            Page::Artist(id) => self.ask(Command::Artist(id.clone())),
            Page::Album(id) => self.ask(Command::Album(id.clone())),
            Page::Search => {
                self.search.focus = true;
                self.ask(Command::Moods);
            }
            Page::New => self.ask(Command::Releases),
            Page::Mood(id, _) => self.ask(Command::Mood(id.clone())),
            Page::Concerts => self.ask(Command::Concerts),
            Page::Settings => {}
        }
    }

    /// The mouse's back button, Alt and the left arrow, and Ctrl+F for the search.
    fn keys(&mut self, ctx: &Context) {
        let back = ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowLeft) || i.pointer.button_pressed(egui::PointerButton::Extra1));
        if back {
            self.go_back();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            self.go(Page::Search);
            self.search.focus = true;
        }
    }

    /// Before the window goes.
    pub fn close(&self) {
        if let Some(b) = &self.backend {
            b.close();
        }
    }

    pub fn ask(&self, c: Command) {
        #[cfg(feature = "demo")]
        if let Command::Play(o) = &c {
            self.demo.order(o);
        }
        #[cfg(feature = "demo")]
        if let Command::Translate(to) = &c {
            self.demo.translate(to.as_deref());
        }
        #[cfg(feature = "demo")]
        if let Command::Edit(e) = &c {
            self.demo.edit(e);
        }
        if let Some(b) = &self.backend {
            b.send(c);
        }
    }

    /// A cover, or its empty place while it is on its way.
    pub fn cover(&mut self, ui: &Ui, r: Rect, radius: f32, url: Option<&str>) {
        let side = r.width() * ui.ctx().pixels_per_point();
        match url.and_then(|u| self.pictures.get(ui.ctx(), u, side)) {
            Some(t) => egui::Image::new(&t).corner_radius(radius).paint_at(ui, r),
            None => kit::fill(ui.painter(), r, radius, self.look.veil(0.08)),
        }
    }

    fn page(&mut self, ui: &mut Ui, page: Rect) {
        // What the sheet with the lyrics leaves of it.
        let seen = self.sheet(ui, page);
        if seen.height() < 1.0 {
            return;
        }
        // The songs pass under the line with the window's buttons, not through it.
        let strip = if self.has_buttons() { STRIP } else { 0.0 };
        let whole = page;
        let page = page.with_min_y(page.top() + strip);
        if strip > 0.0 {
            grip(ui, whole.with_max_y(page.top()).intersect(seen), "strip");
        }
        let line = ui.painter().with_clip_rect(seen);
        let (left, width) = (page.left() + 28.0, (page.width() - 56.0).min(1280.0 - 56.0));
        let top = if strip > 0.0 { 6.0 } else { 24.0 };
        // The head of a playlist or an album stays where it is: only its songs move.
        let head = page;
        let held = {
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(head).id_salt("head"));
            ui.set_clip_rect(seen.intersect(head));
            // In a very low window hardly a song would be left under it.
            if head.height() < LOW { None } else { self.held(&mut ui, pos2(left, head.top() + top), width) }
        };
        let page = held.map_or(page, |y| page.with_min_y(y.min(page.bottom())));
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(page).id_salt("page"));
        ui.set_clip_rect(seen.intersect(page));
        #[allow(unused_mut)]
        let mut area = egui::ScrollArea::vertical().id_salt(&self.page).auto_shrink(false);
        #[cfg(feature = "demo")]
        if let Some(y) = self.demo.scroll() {
            area = area.vertical_scroll_offset(y);
        }
        let shown = area.show(&mut ui, |ui| {
            let mut at = ui.max_rect().min + vec2(28.0, if held.is_some() { 2.0 } else { top });
            if held.is_none() {
                match self.held(ui, at, width) {
                    Some(y) => at.y = y,
                    None if !self.page.main() => at.y = self.back_button(ui, at),
                    None => {}
                }
            }
            let bottom = match self.page.clone() {
                Page::Home => self.home(ui, at, width),
                Page::List(id) => self.list_page(ui, at, width, &id),
                Page::Search => self.search_page(ui, at, width),
                Page::Artist(id) => self.artist_page(ui, at, width, &id),
                Page::Album(id) => self.album_page(ui, at, width, &id),
                Page::Recent => self.recent_page(ui, at, width),
                Page::Charts => self.charts_page(ui, at, width),
                Page::New => self.new_page(ui, at, width),
                Page::Mood(id, name) => self.mood_page(ui, at, width, &id, &name),
                Page::Concerts => self.concerts_page(ui, at, width),
                Page::Settings => self.settings_page(ui, at, width),
            };
            // The last row can be scrolled clear of the bar.
            ui.allocate_rect(Rect::from_min_max(at, pos2(at.x + width, bottom + 160.0)), Sense::hover());
        });
        if (strip > 0.0 || held.is_some()) && shown.state.clamped_offset().y > 1.0 {
            line.hline(page.left() + 1.0..=page.right() - 1.0, page.top(), egui::Stroke::new(1.0, self.look.veil(0.10)));
        }
        #[cfg(feature = "demo")]
        self.demo.scrolls(shown.content_size.y - page.height());
    }

    /// The way back at the top of a page; what comes under it begins where this says.
    fn back_button(&mut self, ui: &Ui, at: egui::Pos2) -> f32 {
        let look = self.look;
        if kit::round(ui, &look, at + vec2(9.0, 9.0), icons::BACK, "back", "Back", false, look.sub).clicked() {
            self.go_back();
        }
        at.y + 36.0
    }

    /// The part of a page that does not scroll where there is room, and where it ends.
    fn held(&mut self, ui: &mut Ui, at: egui::Pos2, width: f32) -> Option<f32> {
        match self.page.clone() {
            Page::List(id) => {
                let y = self.back_button(ui, at);
                Some(self.list_head(ui, pos2(at.x, y), width, &id))
            }
            Page::Album(id) => {
                let a = self.now.albums.get(&id)?.it.clone()?;
                let y = self.back_button(ui, at);
                Some(self.album_head(ui, pos2(at.x, y), width, &a))
            }
            _ => None,
        }
    }

    /// Somebody just chose a very large download: the question about it opens by itself.
    pub fn large_question(&mut self) {
        let Some((id, at)) = self.asked_large.clone() else { return };
        match self.now.downloads.get(&id).map(|d| &d.state) {
            Some(State::Large(_)) => {
                self.asked_large = None;
                self.open_menu(Menu::Download(id), Rect::from_min_size(at + vec2(0.0, 12.0), egui::Vec2::ZERO));
            }
            Some(State::Coming) | None => {}
            Some(_) => self.asked_large = None,
        }
    }

    fn list_head(&mut self, ui: &mut Ui, at: egui::Pos2, width: f32, id: &str) -> f32 {
        let look = self.look;
        let list = self.now.lists.iter().find(|l| l.id == id).cloned();
        let songs = self.now.songs.get(id).cloned().unwrap_or_default();
        if list.is_some() {
            // Across from the way back.
            let more = kit::round(ui, &look, pos2(at.x + width - 19.0, at.y - 27.0), icons::MORE, "more", "More", false, look.sub);
            if more.clicked() {
                self.open_menu(Menu::List(id.to_owned()), more.rect);
            }
        }
        let name = if songs.title.is_empty() { list.as_ref().map_or("", |l| &l.title) } else { &songs.title };

        let cover = list.as_ref().and_then(|l| l.cover.as_deref()).or(songs.cover.as_deref());
        let (x, under) = self.head(ui, at, width, cover, false, name);
        let room = at.x + width - x;
        let (here, total) = (songs.tracks.len(), songs.total.unwrap_or(songs.tracks.len()));
        let count = match (&songs.reading, here) {
            (Reading::Yes, 0) => "Reading the songs".to_owned(),
            (Reading::Failed(_), 0) => about(list.as_ref().map_or("", |l| &l.subtitle), None),
            _ if here < total => format!("{} of {} songs so far", kit::thousands(here), kit::thousands(total)),
            _ if here > 0 && room > 330.0 && self.now.add_list.as_ref().is_some_and(|a| a.id == id) => {
                format!("{} songs. One click on Add puts songs here.", kit::thousands(here))
            }
            _ if here == 1 => "1 song".to_owned(),
            _ => format!("{} songs", kit::thousands(here)),
        };
        let count = match self.now.people.get(id) {
            Some(people) => format!("{}  •  {count}", together(people)),
            None => count,
        };
        kit::line(ui.painter(), pos2(x, under), room, &count, fonts::body(14.0), look.sub);

        let mut y = at.y + HEAD + 22.0;
        if here > 0 {
            let play = |at| Command::Play(Order::Play { songs: songs.tracks.clone(), at, list: Some(id.to_owned()) });
            let mut buttons = vec![(icons::PLAY, "Play"), (icons::SHUFFLE, "Shuffle"), (icons::MIX, "Start mix")];
            let download = self.now.downloads.get(id).cloned();
            let how_far = download.as_ref().map(|d| match d.state {
                State::Coming => format!("{} of {}", kit::thousands(d.here), kit::thousands(d.all)),
                State::Here => "Downloaded".into(),
                State::Enough => format!("{} downloaded", kit::thousands(d.here)),
                State::Wifi => "Waits for Wi-Fi".into(),
                State::Large(_) => "Waits for you".into(),
                State::Stopped(_) => "Waits".into(),
            });
            match (&how_far, list.is_some() && self.has_premium()) {
                (Some(words), _) => buttons.push((if words.ends_with("ownloaded") { icons::TICK } else { icons::KEEP }, words)),
                (None, true) => buttons.push((icons::KEEP, "Download")),
                _ => {}
            }
            let (pressed, bottom) = kit::icon_buttons(ui, &look, pos2(x, under + 24.0), at.x + width, &buttons);
            match pressed.map(|k| buttons[k].1) {
                None => {}
                Some("Play") => self.ask(play(Some(0))),
                Some("Shuffle") => self.ask(play(None)),
                Some("Start mix") => self.ask(Command::MixList(id.to_owned())),
                Some("Download") => {
                    self.asked_large = Some((id.to_owned(), ui.input(|i| i.pointer.interact_pos()).unwrap_or(pos2(x, under + 68.0))));
                    self.ask(Command::Download(id.to_owned()));
                }
                Some(_) => {
                    let at = ui.input(|i| i.pointer.interact_pos()).unwrap_or(pos2(x, under + 68.0));
                    self.open_menu(Menu::Download(id.to_owned()), Rect::from_min_size(at + vec2(0.0, 12.0), egui::Vec2::ZERO));
                }
            }
            y = y.max(bottom + 22.0);
        }
        if let Reading::Failed(why) = &songs.reading {
            let r = Rect::from_min_size(pos2(at.x + width - 110.0, y), vec2(110.0, 38.0));
            let why = if here > 0 { format!("{why} These are the songs from last time.") } else { why.clone() };
            let bottom = kit::lines(ui.painter(), pos2(at.x, y + 10.0), width - 126.0, 4, &why, &fonts::body(14.0), look.text);
            if kit::button(ui, &look, r, "Try again", false) {
                self.ask(Command::Open(id.to_owned()));
            }
            y = bottom.max(y + 38.0) + 14.0;
        }
        y - 8.0
    }

    /// The songs of a playlist, under its head.
    fn list_page(&mut self, ui: &mut Ui, at: egui::Pos2, width: f32, id: &str) -> f32 {
        let songs = self.now.songs.get(id).cloned().unwrap_or_default();
        // Who added a song is only worth its place where several people do.
        let mut people = songs.tracks.iter().filter_map(|t| t.added.by.as_ref());
        let shared = people.next().is_some_and(|first| people.any(|p| p.id != first.id));
        self.rows(ui, at, width, "songs", &songs.tracks, Rows { list: Some(id), shared, ..Default::default() })
    }

    /// What a setting is now, at the right end of its line; a click opens the choices. It
    /// says how wide that is.
    fn chosen(&mut self, ui: &Ui, right_top: egui::Pos2, icon: Icon, name: &str, menu: Menu) -> f32 {
        let wide = kit::chip_size(ui, name).x + 24.0;
        let (r, clicked) = kit::chip(ui, &self.look, right_top - vec2(wide, 0.0), Some(icon), name);
        if clicked {
            self.open_menu(menu, r);
        }
        wide
    }

    /// Who is signed in here, one of them on; how to change to another, and how to leave.
    fn accounts(&mut self, ui: &mut Ui, at: egui::Pos2, width: f32) -> f32 {
        const ROW: f32 = 60.0;
        const FACE: f32 = 40.0;
        let look = self.look;
        let all = self.now.accounts.clone();
        let on = |id: &str| matches!(self.now.who, Who::Someone(_)) && all.now == id;
        let shown: Vec<_> = all.all.iter().map(|k| (k.clone(), on(&k.id))).collect();
        let mut y = at.y;
        for (k, on) in shown {
            let r = Rect::from_min_size(pos2(at.x, y), vec2(width, ROW));
            let ui = kit::part(ui, r, ("account", &k.id));
            let face = Rect::from_min_size(pos2(at.x, r.center().y - FACE / 2.0), vec2(FACE, FACE));
            kit::fill(ui.painter(), face, FACE / 2.0, look.accent.gamma_multiply(0.30));
            let first: String = k.account.name.chars().take(1).collect();
            ui.painter().text(face.center(), Align2::CENTER_CENTER, first.to_uppercase(), fonts::semi(16.0), look.text);
            if k.account.picture.is_some() {
                self.cover(&ui, face, FACE / 2.0, k.account.picture.as_deref());
            }
            let mut right = r.right() - 92.0;
            if kit::button(&ui, &look, Rect::from_min_size(pos2(right, r.center().y - 19.0), vec2(92.0, 38.0)), "Sign out", false) {
                self.ask(Command::SignOut(k.id.clone()));
            }
            if !on {
                right -= 90.0;
                if kit::button(&ui, &look, Rect::from_min_size(pos2(right, r.center().y - 19.0), vec2(82.0, 38.0)), "Switch", true) {
                    self.ask(Command::Switch(k.id.clone()));
                    self.back = Default::default();
                }
            }
            let x = face.right() + 14.0;
            let plan = if k.account.premium { "YouTube Premium" } else { "Without Premium" };
            let mut about = if k.account.handle.is_empty() { plan.to_owned() } else { format!("{}, {plan}", k.account.handle) };
            if on && all.all.len() > 1 {
                about.push_str(", listening now");
            }
            kit::line(ui.painter(), pos2(x, r.center().y - 10.0), right - x - 14.0, &k.account.name, fonts::semi(14.0), look.text);
            kit::line(ui.painter(), pos2(x, r.center().y + 10.0), right - x - 14.0, &about, fonts::body(12.5), look.sub);
            y += ROW;
        }
        if self.now.adding || self.now.who == Who::SigningIn {
            return self.note(ui, pos2(at.x, y + 14.0), width, "Google's page is open in its own window. Sign in there, or close it to leave everything as it is.");
        }
        let name = if all.all.is_empty() { "Sign in with Google" } else { "Use another account" };
        let wide = kit::chip_size(ui, name).x + 16.0;
        if kit::button(ui, &look, Rect::from_min_size(pos2(at.x, y + 10.0), vec2(wide, 40.0)), name, all.all.is_empty()) {
            self.ask(Command::SignIn);
        }
        y + 50.0
    }

    fn settings_page(&mut self, ui: &mut Ui, at: egui::Pos2, width: f32) -> f32 {
        let look = self.look;
        let ctx = ui.ctx().clone();
        let mut y = title(ui, &look, at, "Settings");
        let heading = |ui: &Ui, y: f32, s: &str| {
            ui.painter().text(pos2(at.x, y + 30.0), Align2::LEFT_TOP, s, fonts::semi(19.0), look.text);
            y + 30.0 + 26.0 + 10.0
        };
        // The line under a name goes on in more rows where what stands beside it leaves little
        // room. It says how high all of it is.
        let option = |ui: &Ui, y: f32, name: &str, note: &str, beside: f32| {
            kit::line(ui.painter(), pos2(at.x, y + 19.0), width, name, fonts::semi(14.0), look.text);
            let bottom = kit::lines(ui.painter(), pos2(at.x, y + 30.0), width - beside - 16.0, 4, note, &fonts::body(12.5), look.sub);
            (bottom - y + 10.0).max(56.0)
        };
        let choice = |ui: &Ui, y: f32, id: &str, name: &str, note: &str, names: &[&str], now: usize| {
            let (r, picked) = kit::segments(ui, &look, id, (Align2::RIGHT_TOP, pos2(at.x + width, y + 8.0)), names, now);
            (picked, option(ui, y, name, note, r.width()))
        };

        y = heading(ui, y, "Look");
        let note = if glass::works() {
            "Off is lightest for an old computer. Nothing else changes."
        } else {
            "This computer's graphics driver is too old for glass."
        };
        let now = GLASSES.iter().position(|g| g.0 == self.glass()).unwrap_or(0);
        let (picked, high) = choice(ui, y, "glass", "Glass", note, &GLASSES.map(|g| g.1), now);
        if let Some(k) = picked {
            self.change(&ctx, |s| s.glass = GLASSES[k].0);
        }
        y += high;

        let (picked, high) = choice(ui, y, "moving", "Moving lyrics", "Words light up as they are sung", &["On", "Off"], !self.settings.moving as usize);
        if let Some(k) = picked {
            self.change(&ctx, |s| s.moving = k == 0);
        }
        y += high;

        kit::line(ui.painter(), pos2(at.x, y + 19.0), width, "Theme", fonts::semi(14.0), look.text);
        y = self.themes(ui, pos2(at.x, y + 30.0), width);

        let own = color(theme::find(&self.settings.theme).accent);
        let names = std::iter::once(("", own)).chain(ACCENTS.map(|(name, c)| (name, color(c))));
        option(ui, y, "Color", if self.settings.accent.is_empty() { "The theme's own" } else { &self.settings.accent }, 0.0);
        let mut picked = None;
        // Beside the words, or in rows below them where the window is narrow.
        let beside = width >= 15.0 * 36.0 + 120.0;
        let in_row = if beside { 15 } else { ((width + 8.0) / 36.0).floor().clamp(1.0, 15.0) as usize };
        let first = if beside { pos2(at.x + width - 14.0 - 14.0 * 36.0, y + 28.0) } else { pos2(at.x + 14.0, y + 72.0) };
        for (k, (name, color)) in names.enumerate() {
            let c = first + vec2((k % in_row) as f32, (k / in_row) as f32) * 36.0;
            let spoken = if name.is_empty() { "The theme's own" } else { name };
            let on = self.settings.accent == name;
            let r = kit::choose(ui, Rect::from_center_size(c, vec2(34.0, 34.0)), ("accent", k), spoken, on);
            ui.painter().circle_filled(c, 14.0, color);
            if on {
                ui.painter().circle_stroke(c, 17.0, egui::Stroke::new(2.0, look.text));
            }
            kit::focus(ui, &look, &r.clone().with_new_rect(Rect::from_center_size(c, vec2(28.0, 28.0))), 14.0);
            if r.on_hover_text(spoken).clicked() {
                picked = Some(name);
            }
        }
        if let Some(name) = picked {
            self.change(&ctx, |s| s.accent = name.into());
        }
        y += if beside { 56.0 } else { 60.0 + 15usize.div_ceil(in_row) as f32 * 36.0 };

        y = heading(ui, y, "Playing");
        let name = self.now.add_list.as_ref().map_or_else(|| if self.now.no_default { "Ask each time" } else { "Choose one" }.to_owned(), |a| a.title.clone());
        let wide = self.chosen(ui, pos2(at.x + width, y + 9.0), icons::STARRED, &name, Menu::AddList);
        y += option(ui, y, "Default playlist", "Where one click on Add puts a song", wide);
        let name = self.stops_in().map_or("Off".to_owned(), |s| format!("Stops {s}"));
        let wide = self.chosen(ui, pos2(at.x + width, y + 9.0), icons::MOON, &name, Menu::Sleep);
        y += option(ui, y, "Sleep timer", "The music fades out and stops", wide);

        if let Some(room) = self.now.room {
            y = heading(ui, y, "Data");
            let name = keeping::CHOICES.iter().find(|c| c.0 == room.most_mb).map_or("", |c| c.1);
            let wide = self.chosen(ui, pos2(at.x + width, y + 9.0), icons::KEEP, name, Menu::Keep);
            let note = if room.most_mb == 0 {
                "Every song comes from the internet each time".to_owned()
            } else {
                format!("What you have heard plays again without the internet. Now: {}", keeping::used(&room))
            };
            y += option(ui, y, "Songs kept here", &note, wide);
            let (picked, high) = choice(ui, y, "warn", "Ask before large downloads", &if room.loaded_bytes > 0 { format!("When they take more than 10 GB. Now: {}", keeping::loaded(&room)) } else { "When they take more than 10 GB".to_owned() }, &["On", "Off"], !room.warn as usize);
            if let Some(k) = picked {
                self.ask(Command::WarnLarge(k == 0));
            }
            y += high;
            if room.bytes > 0 {
                let wide = self.chosen(ui, pos2(at.x + width, y + 9.0), icons::DELETE, "Delete all", Menu::Forget);
                y += option(ui, y, "Free the space", "The songs come from the internet again when you play them", wide);
            }
            let (picked, high) = choice(ui, y, "saver", "Save data", "Lower quality, and no more of a song than you hear", &["On", "Off"], !room.saver as usize);
            if let Some(k) = picked {
                self.ask(Command::SaveData(k == 0));
            }
            y += high;
        }

        y = heading(ui, y, "Concerts");
        let wide = (width * 0.45).min(300.0);
        self.place_field(ui, Rect::from_min_size(pos2(at.x + width - wide, y + 8.0), vec2(wide, 40.0)));
        y += option(ui, y, "Where you are", &self.place_note(), wide);
        let miles = self.now.near.as_ref().map_or(Some(100), |n| n.miles);
        let now = FAR.iter().position(|f| f.0 == miles).unwrap_or(1);
        let (picked, high) = choice(ui, y, "far", "What is near", "Artists you follow or hear most are shown wherever they play", &FAR.map(|f| f.1), now);
        if let Some(k) = picked {
            self.ask(Command::Within(FAR[k].0));
        }
        y += high;

        y = heading(ui, y, "Window");
        let note = if self.now.tray { "An icon in the tray brings the window back" } else { "This desktop has no tray: closing the window stops the music" };
        let (picked, high) = choice(ui, y, "stay", "When you close it", note, &["Keep playing", "Quit"], !self.settings.stay as usize);
        if let Some(k) = picked {
            self.change(&ctx, |s| s.stay = k == 0);
        }
        y += high;
        if !cfg!(target_os = "macos") {
            let hidden = !self.has_buttons() as usize;
            let (picked, high) = choice(ui, y, "buttons", "Window buttons", "Close, maximize and minimize, in the corner", &["Show", "Hide"], hidden);
            if let Some(k) = picked {
                self.change(&ctx, |s| s.buttons = Some(k == 0));
            }
            y += high;
        }

        y = heading(ui, y, "Account");
        y = self.accounts(ui, pos2(at.x, y), width);

        y = heading(ui, y, "About");
        y = self.about_lyrivo(ui, pos2(at.x, y), width);
        y
    }

    /// The themes, dark ones and light ones. It says where they end.
    fn themes(&mut self, ui: &Ui, at: egui::Pos2, width: f32) -> f32 {
        const HIGH: f32 = 100.0;
        let look = self.look;
        let columns = ((width + 10.0) / 160.0).floor().max(1.0);
        let size = vec2((width - 10.0 * (columns - 1.0)) / columns, HIGH);
        let mut y = at.y;
        let mut picked = None;
        for (name, dark) in [("Dark", true), ("Light", false)] {
            kit::line(ui.painter(), pos2(at.x, y + 12.0), width, name, fonts::body(12.5), look.sub);
            y += 28.0;
            let list: Vec<_> = ALL.iter().filter(|t| t.dark == dark).collect();
            for (k, t) in list.iter().enumerate() {
                let (col, row) = (k % columns as usize, k / columns as usize);
                let card = Rect::from_min_size(pos2(at.x + col as f32 * (size.x + 10.0), y + row as f32 * (size.y + 10.0)), size);
                if ui.is_rect_visible(card) && theme_card(ui, &look, card, t, t.name == self.settings.theme) {
                    picked = Some(t.name);
                }
            }
            y += (list.len() as f32 / columns).ceil() * (size.y + 10.0) + 6.0;
        }
        if let Some(name) = picked {
            self.change(&self.ctx.clone(), |s| s.theme = name.into());
        }
        y
    }
}

impl App {
    /// What Lyrivo is, and where to find out more.
    fn about_lyrivo(&mut self, ui: &mut Ui, at: egui::Pos2, width: f32) -> f32 {
        const ICON: f32 = 76.0;
        let look = self.look;
        let icon = self.own_icon(ui.ctx());
        egui::Image::new(&icon).paint_at(ui, Rect::from_min_size(at, vec2(ICON, ICON)));
        let x = at.x + ICON + 20.0;
        let room = (at.x + width - x).min(640.0);
        let name = self.now.update.as_ref().map_or(format!("Lyrivo {VERSION}"), |u| format!("Lyrivo {VERSION}, and {} is out", u.version));
        kit::line(ui.painter(), pos2(x, at.y + 12.0), room, &name, fonts::bold(18.0), look.text);
        let mut y = at.y + 28.0;
        for words in WORDS {
            y = kit::lines(ui.painter(), pos2(x, y), room, 5, words, &fonts::body(13.5), look.sub) + 7.0;
        }
        let mut spot = pos2(x, y + 5.0);
        if lyrivo_core::updates::can_look() {
            const CHECK: &str = "Check for a new version";
            if kit::chip(ui, &look, spot, Some(icons::UPDATE), CHECK).1 {
                self.ask(Command::CheckUpdate);
            }
            spot.x += kit::chip_size(ui, CHECK).x + kit::CHIP_ICON + 8.0;
        }
        for ((name, url), icon) in LINKS.into_iter().zip([icons::SHARE, icons::TALK, icons::INFO]) {
            let wide = kit::chip_size(ui, name).x + kit::CHIP_ICON;
            if spot.x > x && spot.x + wide > at.x + width {
                spot = pos2(x, spot.y + 46.0);
            }
            if kit::chip(ui, &look, spot, Some(icon), name).1 {
                self.open_link(url);
            }
            spot.x += wide + 8.0;
        }
        spot.y + 38.0
    }
}

/// A place to move the window by; a double click makes it as large as the screen.
pub fn grip(ui: &Ui, r: Rect, name: &str) {
    let r = ui.interact(r, ui.scope_id().with(name), Sense::click_and_drag());
    if r.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if r.double_clicked() {
        let big = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!big));
    }
}

/// Whether windows here are closed with a button. Under a tiling compositor they are closed
/// with a key, and macOS has its own three.
fn needs_buttons() -> bool {
    const TILING: [&str; 9] = ["niri", "sway", "hyprland", "river", "i3", "dwl", "qtile", "bspwm", "awesome"];
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    !cfg!(target_os = "macos") && !desktop.split(':').any(|d| TILING.contains(&d))
}

fn look(s: &Settings) -> Look {
    Look::named(&s.theme, &s.accent)
}

/// What egui draws by itself: the text field, tooltips and the scroll bar.
fn dress(ctx: &Context, look: &Look) {
    let mut v = if look.dark() { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.selection.bg_fill = look.accent.gamma_multiply(0.4);
    v.selection.stroke.color = look.text;
    v.window_fill = look.mantle;
    v.window_corner_radius = 12.0.into();
    v.menu_corner_radius = 12.0.into();
    v.override_text_color = Some(look.text);
    // Of the words in an empty field, whatever color they are given.
    v.weak_text_color = Some(look.sub);
    v.text_cursor.stroke.color = look.accent;
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.interaction.selectable_labels = false;
        // It would paint over the glass.
        s.spacing.scroll.fade.strength = 0.0;
        s.text_styles.insert(egui::TextStyle::Body, fonts::body(13.0));
    });
}

/// What stands under a playlist's name: how many songs, where YouTube says it. It says
/// "Somebody • 2,460 tracks"; the songs it can list are sometimes fewer, once they are `read`.
pub fn about(subtitle: &str, read: Option<usize>) -> String {
    let said = subtitle.rsplit('•').next().unwrap_or_default().trim();
    let count = said.strip_suffix(" tracks").or_else(|| said.strip_suffix(" track")).or_else(|| said.strip_suffix(" songs")).or_else(|| said.strip_suffix(" song"));
    match (read.map(kit::thousands).or_else(|| count.map(str::to_owned)), count) {
        (Some(n), Some(_)) if n == "1" => "1 song".into(),
        (Some(n), Some(_)) => format!("{n} songs"),
        _ => subtitle.to_owned(),
    }
}

/// A panel without glass.
pub fn plain(ui: &Ui, p: Plate, rim: Rim) {
    let line = egui::Stroke::new(1.0, theme::mix(p.color, rim.color, rim.ring));
    ui.painter().rect(p.rect, p.radius, p.color, line, egui::StrokeKind::Inside);
}

pub fn title(ui: &Ui, look: &Look, at: egui::Pos2, text: &str) -> f32 {
    ui.painter().text(at, Align2::LEFT_TOP, kit::visual(text), fonts::bold(30.0), look.text).bottom()
}

/// A theme as a small window of its colors.
fn theme_card(ui: &Ui, look: &Look, card: Rect, t: &Palette, on: bool) -> bool {
    let r = kit::choose(ui, card, ("theme", t.name), t.name, on);
    let p = ui.painter();
    kit::fill(p, card, 16.0, look.veil(0.12 + 0.08 * kit::warmth(ui, &r)));
    let mini = Rect::from_min_size(card.min + vec2(10.0, 10.0), vec2(card.width() - 20.0, card.height() - 50.0));
    kit::fill(p, mini, 10.0, color(t.bg));
    let split = mini.left() + 5.0 + (mini.width() - 14.0) * 0.3;
    kit::fill(p, Rect::from_min_size(mini.min + vec2(11.0, 12.0), vec2((split - mini.left() - 5.0) * 0.6, 5.0)), 2.5, color(t.accent));
    let page = Rect::from_min_max(pos2(split + 4.0, mini.top() + 5.0), mini.max - vec2(5.0, 5.0));
    kit::fill(p, page, 6.0, color(t.panel));
    kit::fill(p, Rect::from_min_size(page.min + vec2(6.0, 7.0), vec2(page.width() * 0.6, 5.0)), 2.5, color(t.text));
    let bar = Rect::from_min_max(pos2(page.left() + 6.0, page.bottom() - 14.0), page.max - vec2(6.0, 6.0));
    kit::fill(p, bar, 4.0, color(t.raised));
    let y = card.bottom() - 20.0;
    let room = card.width() - 20.0 - if on { 24.0 } else { 0.0 };
    kit::line(p, pos2(card.left() + 10.0, y), room, t.name, fonts::semi(14.0), look.text);
    if on {
        kit::icon(p, icons::TICK, pos2(card.right() - 20.0, y), 20.0, look.text);
        p.rect_stroke(card, 16.0, egui::Stroke::new(2.0, look.accent), egui::StrokeKind::Inside);
    }
    kit::focus(ui, look, &r, 16.0);
    r.clicked()
}

/// The logo's top in the side: under macOS's buttons, where they are.
fn logo_top(lights: bool) -> f32 {
    if lights { 48.0 } else { 14.0 }
}

/// A window without a frame is resized by its own edges.
fn edges(ctx: &Context, all: Rect) {
    use egui::viewport::ResizeDirection as D;
    if cfg!(target_os = "macos") || ctx.input(|i| i.viewport().maximized == Some(true) || i.viewport().fullscreen == Some(true)) {
        return;
    }
    let Some(p) = ctx.pointer_hover_pos() else { return };
    let near = |a: f32, b: f32| (a - b).abs() < 5.0;
    let (l, r, t, b) = (near(p.x, all.left()), near(p.x, all.right()), near(p.y, all.top()), near(p.y, all.bottom()));
    let (dir, cursor) = match (l, r, t, b) {
        (true, _, true, _) => (D::NorthWest, CursorIcon::ResizeNorthWest),
        (_, true, true, _) => (D::NorthEast, CursorIcon::ResizeNorthEast),
        (true, _, _, true) => (D::SouthWest, CursorIcon::ResizeSouthWest),
        (_, true, _, true) => (D::SouthEast, CursorIcon::ResizeSouthEast),
        (true, ..) => (D::West, CursorIcon::ResizeWest),
        (_, true, ..) => (D::East, CursorIcon::ResizeEast),
        (_, _, true, _) => (D::North, CursorIcon::ResizeNorth),
        (.., true) => (D::South, CursorIcon::ResizeSouth),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Measured on macOS 27: 14 points large, 23 from one to the next.
    #[test]
    fn the_buttons_of_macos_stand_inside_the_side() {
        let all = Rect::from_min_max(pos2(LIGHTS.x, LIGHTS.y - 7.0), pos2(LIGHTS.x + 2.0 * 23.0 + 14.0, LIGHTS.y + 7.0));
        let side = Rect::from_min_size(pos2(GAP, GAP), vec2(SIDE, 480.0));
        assert!(side.shrink(14.0).contains_rect(all), "{all:?}");
        assert!(side.top() + logo_top(true) >= all.bottom() + 14.0);
        assert_eq!(logo_top(false), 14.0);
    }

    #[test]
    fn a_playlist_says_how_many_songs_it_has() {
        assert_eq!(about("Me • 2,460 tracks", None), "2,460 songs");
        assert_eq!(about("Me • 2,460 tracks", Some(2457)), "2,457 songs");
        assert_eq!(about("Me • 1 track", None), "1 song");
        assert_eq!(about("Auto playlist", Some(3)), "Auto playlist");
    }
}

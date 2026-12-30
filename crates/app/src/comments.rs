//! What people wrote under the song that is on: read only, in the sheet beside its words.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use egui::{Align2, Pos2, Rect, Sense, Ui, pos2, vec2};
use lyrivo_core::talk::Answers;
use model::{Comment, Track};

use crate::app::App;
use crate::backend::{Command, Reading};
use crate::sheet::broken_rows;
use crate::{fonts, icons, kit};

const FACE: f32 = 34.0;
const BESIDE: f32 = FACE + 14.0;
const LINE: f32 = 20.0;
const HEAD: f32 = 22.0;
const FOOT: f32 = 30.0;
const GAP: f32 = 18.0;
/// Longer lines are hard to read.
const WIDEST: f32 = 680.0;
/// So many rows of a comment are shown at first, and only then when it has a few more.
const FIRST: usize = 6;
const SPARE: usize = 2;
/// More are fetched before the last ones are seen.
const AHEAD: f32 = 700.0;

/// What is open here, and what was asked for.
#[derive(Default)]
pub struct Talked {
    song: String,
    asked: String,
    /// More was asked for when there were so many.
    more_at: usize,
    /// Comments whose answers are seen, and those that are seen whole.
    open: HashSet<String>,
    whole: HashSet<String>,
    /// Each text in rows, for this width.
    rows: HashMap<String, (u32, Arc<Vec<String>>)>,
}

#[cfg(feature = "demo")]
impl Talked {
    /// The answers to this one are seen, for the first song.
    pub fn show(&mut self, comment: &str) {
        self.song = "0".into();
        self.open.insert(comment.into());
    }
}

/// One thing under another in the list.
enum Item<'a> {
    Said(&'a Comment, bool),
    /// Under the answers: more of them, or what went wrong.
    More(&'a Comment, &'a Answers),
}

impl App {
    pub fn comments(&mut self, ui: &mut Ui, view: Rect, song: &Arc<Track>) {
        let look = self.look;
        let talk = self.now.comments.clone();
        let t = &mut self.sheet.talked;
        if t.song != song.id {
            *t = Talked { song: song.id.clone(), ..Default::default() };
        }
        if talk.song != song.id {
            if t.asked != song.id {
                t.asked = song.id.clone();
                self.ask(Command::Comments(song.id.clone()));
            }
            return self.quiet(ui, view, "Reading the comments");
        }
        if talk.all.is_empty() {
            return match &talk.reading {
                Reading::Yes => self.quiet(ui, view, "Reading the comments"),
                Reading::Failed(why) => drop(self.trouble(ui, view.min + vec2(0.0, 20.0), view.width(), why, Command::Comments(song.id.clone()))),
                Reading::No if talk.off => self.quiet(ui, view, "Comments are turned off for this song."),
                Reading::No => self.quiet(ui, view, "Nobody wrote anything here yet."),
            };
        }
        let mut inner = kit::part(ui, view, ("comments", &song.id));
        inner.set_clip_rect(view.expand2(vec2(6.0, 0.0)).intersect(ui.clip_rect()));
        let hidden = egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
        egui::ScrollArea::vertical().auto_shrink(false).scroll_bar_visibility(hidden).show(&mut inner, |ui| {
            let at = ui.max_rect().min;
            let width = view.width().min(WIDEST);
            let mut y = at.y + 6.0;
            if let Some(n) = &talk.count {
                let words = if n == "1" { "1 comment".to_owned() } else { format!("{n} comments") };
                kit::line(ui.painter(), pos2(at.x, y + 10.0), width, &words, fonts::body(13.0), look.sub);
                y += 34.0;
            }
            let mut items = vec![];
            for c in talk.all.iter() {
                items.push(Item::Said(c, false));
                if let Some(a) = talk.answers.get(&c.id).filter(|_| self.sheet.talked.open.contains(&c.id)) {
                    items.extend(a.all.iter().map(|c| Item::Said(c, true)));
                    items.push(Item::More(c, a));
                }
            }
            for item in items {
                y = match item {
                    Item::Said(c, answer) => {
                        let left = if answer { BESIDE } else { 0.0 };
                        self.comment(ui, pos2(at.x + left, y), width - left, c, talk.answers.get(&c.id))
                    }
                    Item::More(c, a) => self.more_answers(ui, pos2(at.x + BESIDE, y), width - BESIDE, c, a),
                };
            }
            let seen = ui.clip_rect().bottom();
            match &talk.reading {
                Reading::Failed(why) => y = self.trouble(ui, pos2(at.x, y), width, why, Command::MoreComments),
                Reading::Yes => {
                    kit::line(ui.painter(), pos2(at.x, y + 10.0), width, "Reading more", fonts::body(13.0), look.sub);
                    y += 24.0;
                }
                Reading::No => {
                    if talk.next.is_some() && y < seen + AHEAD && self.sheet.talked.more_at != talk.all.len() {
                        self.sheet.talked.more_at = talk.all.len();
                        self.ask(Command::MoreComments);
                    }
                }
            }
            ui.allocate_rect(Rect::from_min_max(at, pos2(view.right(), y + 160.0)), Sense::hover());
        });
    }

    fn quiet(&self, ui: &Ui, view: Rect, words: &str) {
        self.note(ui, view.min + vec2(0.0, 20.0), view.width(), words);
    }

    /// A comment's text in rows. An empty line of it stays one.
    fn comment_rows(&mut self, ui: &Ui, c: &Comment, width: f32) -> Arc<Vec<String>> {
        let kept = self.sheet.talked.rows.get(&c.id).filter(|r| r.0 == width as u32).map(|r| r.1.clone());
        kept.unwrap_or_else(|| {
            let fits = |s: &str| ui.painter().layout_no_wrap(kit::visual(s).into_owned(), fonts::body(14.0), egui::Color32::WHITE).size().x <= width;
            let mut rows: Vec<String> = vec![];
            for line in c.text.lines() {
                let broken = broken_rows(line, fits);
                if broken.is_empty() && rows.last().is_some_and(|r| !r.is_empty()) {
                    rows.push(String::new());
                }
                rows.extend(broken);
            }
            let rows = Arc::new(rows);
            self.sheet.talked.rows.insert(c.id.clone(), (width as u32, rows.clone()));
            rows
        })
    }

    /// Draws one, and says where the next begins. Out of sight, only its height counts.
    fn comment(&mut self, ui: &mut Ui, at: Pos2, width: f32, c: &Comment, answers: Option<&Answers>) -> f32 {
        let look = self.look;
        let room = width - BESIDE;
        let rows = self.comment_rows(ui, c, room);
        let long = rows.len() > FIRST + SPARE;
        let whole = !long || self.sheet.talked.whole.contains(&c.id);
        let shown = if whole { rows.len() } else { FIRST };
        let below = !c.likes.is_empty() || c.loved || c.answers.is_some();
        let height = HEAD + shown as f32 * LINE + if long { 28.0 } else { 0.0 } + if below { FOOT } else { 4.0 };
        let r = Rect::from_min_size(at, vec2(width, height));
        if !ui.is_rect_visible(r) {
            return r.bottom() + GAP;
        }
        let ui = &kit::part(ui, r, ("comment", &c.id));
        let x = at.x + BESIDE;
        self.cover(ui, Rect::from_min_size(at + vec2(0.0, 2.0), vec2(FACE, FACE)), FACE / 2.0, c.face.as_deref());
        let middle = at.y + 9.0;
        let by = kit::line(ui.painter(), pos2(x, middle), room * 0.6, &c.by, fonts::semi(13.0), look.text);
        let mut after = by.right() + 8.0;
        if c.artist {
            let words = ui.painter().layout_no_wrap("Artist".into(), fonts::semi(12.0), look.accent_text);
            let chip = Rect::from_min_size(pos2(after, middle - 9.0), vec2(words.size().x + 16.0, 18.0));
            kit::fill(ui.painter(), chip, 9.0, look.accent.gamma_multiply(0.22));
            ui.painter().galley(pos2(chip.left() + 8.0, middle - words.size().y / 2.0), words, look.accent_text);
            after = chip.right() + 8.0;
        }
        kit::line(ui.painter(), pos2(after, middle), (r.right() - after).max(0.0), &c.when, fonts::body(12.5), look.sub);

        // One from the right ends where its longest row does, not far from the name.
        let right = kit::from_right(&c.text);
        let wide = |s: &String| ui.painter().layout_no_wrap(kit::visual(s).into_owned(), fonts::body(14.0), look.text).size().x;
        let widest = if right { rows.iter().map(wide).fold(0.0, f32::max) } else { 0.0 };
        let mut y = at.y + HEAD;
        for row in &rows[..shown] {
            let (side, x) = if right { (Align2::RIGHT_CENTER, x + widest) } else { (Align2::LEFT_CENTER, x) };
            ui.painter().text(pos2(x, y + LINE / 2.0), side, kit::visual(row), fonts::body(14.0), look.text);
            y += LINE;
        }
        if long {
            if kit::link(ui, &look, pos2(x, y + 13.0), room, if whole { "Less" } else { "Read all of it" }, 13.0, "whole", "").1 {
                let t = &mut self.sheet.talked.whole;
                if !t.remove(&c.id) {
                    t.insert(c.id.clone());
                }
            }
            y += 28.0;
        }
        if !below {
            return r.bottom() + GAP;
        }
        let (mut x, middle) = (x, y + 16.0);
        if !c.likes.is_empty() {
            kit::icon(ui.painter(), icons::LIKE, pos2(x + 8.0, middle - 1.0), 16.0, look.sub);
            x = kit::line(ui.painter(), pos2(x + 21.0, middle), 80.0, &c.likes, fonts::body(12.5), look.sub).right() + 16.0;
        }
        if c.loved {
            x = kit::line(ui.painter(), pos2(x, middle), 160.0, "The artist likes it", fonts::body(12.5), look.accent_text).right() + 16.0;
        }
        if c.answers.is_some() {
            let open = self.sheet.talked.open.contains(&c.id);
            let words = match c.count.as_str() {
                "" => "Answers".to_owned(),
                "1" => "1 answer".to_owned(),
                n => format!("{n} answers"),
            };
            let words = ui.painter().layout_no_wrap(words, fonts::semi(13.0), look.text);
            let b = Rect::from_min_size(pos2(x - 10.0, middle - 15.0), vec2(words.size().x + 42.0, 30.0));
            let press = kit::choose(ui, b, "answers", if open { "Hide the answers" } else { "Show the answers" }, open);
            kit::fill(ui.painter(), b, 15.0, look.veil(0.10 * kit::warmth(ui, &press)));
            kit::focus(ui, &look, &press, 15.0);
            let wide = words.size().x;
            ui.painter().galley(pos2(x, middle - words.size().y / 2.0), words, look.text);
            kit::icon(ui.painter(), if open { icons::UP } else { icons::DOWN }, pos2(x + wide + 13.0, middle), 18.0, look.sub);
            if press.clicked() {
                if open {
                    self.sheet.talked.open.remove(&c.id);
                } else {
                    self.sheet.talked.open.insert(c.id.clone());
                    if answers.is_none() {
                        self.ask(Command::Answers(c.id.clone()));
                    }
                }
            }
        }
        r.bottom() + GAP
    }

    fn more_answers(&mut self, ui: &mut Ui, at: Pos2, width: f32, to: &Comment, a: &Answers) -> f32 {
        let look = self.look;
        match &a.reading {
            Reading::Failed(why) => self.trouble(ui, at, width, why, Command::Answers(to.id.clone())) + GAP,
            Reading::Yes => {
                kit::line(ui.painter(), pos2(at.x, at.y + 8.0), width, "Reading the answers", fonts::body(13.0), look.sub);
                at.y + 20.0 + GAP
            }
            Reading::No if a.next.is_some() => {
                let ui = &kit::part(ui, Rect::from_min_size(at, vec2(width, 38.0)), ("more answers", &to.id));
                if kit::chip(ui, &look, at, None, "More answers").1 {
                    self.ask(Command::Answers(to.id.clone()));
                }
                at.y + 38.0 + GAP
            }
            Reading::No => at.y,
        }
    }
}

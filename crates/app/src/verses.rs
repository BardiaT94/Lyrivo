//! The song's own lines as its seek bar: one piece for each line that is sung, a thin one
//! where nobody sings, a wider gap before each verse. Without timed lyrics it is one line.

use egui::{Align2, CornerRadius, CursorIcon, Id, LayerId, Order, Painter, Rect, Sense, Ui, pos2, vec2};
use model::Lyrics;

use crate::theme::Look;
use crate::{fonts, kit};

/// Shorter rests than this belong to the line before them.
const REST_MS: u32 = 1500;
const GAP: f32 = 3.0;
const VERSE_GAP: f32 = 7.0;
/// Room for the pieces: below this many points on average they say nothing any more.
const LEAST: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Piece {
    from: u32,
    to: u32,
    /// Which line is sung, if any.
    line: Option<usize>,
    verse: bool,
}

fn pieces(lyrics: Option<&Lyrics>, length: u32) -> Vec<Piece> {
    let mut all: Vec<Piece> = vec![];
    let mut at = 0;
    for (k, l) in lyrics.filter(|l| l.timed).iter().flat_map(|l| l.lines.iter().enumerate()) {
        let (from, to) = (l.start_ms.max(at), l.end_ms.min(length));
        if to <= from {
            continue;
        }
        if from - at >= REST_MS || all.is_empty() && from > 0 {
            all.push(Piece { from: at, to: from, line: None, verse: false });
        } else if let Some(before) = all.last_mut() {
            before.to = from;
        }
        all.push(Piece { from, to, line: Some(k), verse: l.verse && !all.is_empty() });
        at = to;
    }
    if all.is_empty() {
        return vec![Piece { from: 0, to: length.max(1), line: None, verse: false }];
    }
    if length - at >= REST_MS {
        all.push(Piece { from: at, to: length, line: None, verse: false });
    } else if let Some(last) = all.last_mut() {
        last.to = length;
    }
    all
}

/// Each piece with where it starts and ends, from 0 to `width`.
struct Laid(Vec<(Piece, f32, f32)>);

impl Laid {
    fn new(lyrics: Option<&Lyrics>, length: u32, width: f32) -> Laid {
        let all = pieces(lyrics, length);
        let verses = all.iter().filter(|p| p.verse).count() as f32;
        for (gap, before_verse) in [(GAP, VERSE_GAP), (1.0, 3.0)] {
            let room = width - gap * (all.len() - 1) as f32 - before_verse * verses;
            if room / all.len() as f32 >= LEAST || all.len() == 1 {
                let scale = room.max(0.0) / length.max(1) as f32;
                let mut x = 0.0;
                let place = |(k, p): (usize, &Piece)| {
                    x += if k > 0 { gap } else { 0.0 } + if p.verse { before_verse } else { 0.0 };
                    let from = x;
                    x += (p.to - p.from) as f32 * scale;
                    (*p, from, x)
                };
                return Laid(all.iter().enumerate().map(place).collect());
            }
        }
        Laid(vec![(Piece { from: 0, to: length.max(1), line: None, verse: false }, 0.0, width)])
    }

    fn piece_at(&self, ms: u32) -> usize {
        self.0.iter().rposition(|p| p.0.from <= ms).unwrap_or(0)
    }

    fn x(&self, ms: u32) -> f32 {
        let (p, a, b) = self.0[self.piece_at(ms)];
        a + (b - a) * ((ms - p.from) as f32 / (p.to - p.from).max(1) as f32).clamp(0.0, 1.0)
    }

    fn ms(&self, x: f32) -> u32 {
        // A gap belongs to the piece after it.
        let (p, a, b) = self.0.iter().find(|p| x < p.2).or(self.0.last()).copied().expect("there is always one piece");
        p.from + ((p.to - p.from) as f32 * ((x - a) / (b - a).max(0.001)).clamp(0.0, 1.0)) as u32
    }
}

/// What the line wants after it was drawn.
pub struct Drawn {
    /// Somebody chose another place, in ms.
    pub seek: Option<u32>,
    /// The place it shows, which is under the mouse while it is dragged.
    pub ms: u32,
    /// How long until it looks different, if the song goes on.
    pub next_ms: u32,
}

pub fn line(ui: &Ui, p: &Painter, look: &Look, rect: Rect, lyrics: Option<&Lyrics>, length: u32, ms: u32) -> Drawn {
    let id = ui.scope_id().with("verses");
    let r = ui.interact(rect, id, Sense::click_and_drag()).on_hover_cursor(CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::slider(true, ms as f64 / 1000.0, "Place in the song"));
    let laid = Laid::new(lyrics, length, rect.width());
    let ctx = ui.ctx();
    let mouse = r.hover_pos().or(r.interact_pointer_pos()).map(|m| (m.x - rect.left()).clamp(0.0, rect.width()));
    let dragged = r.dragged().then_some(mouse).flatten().map(|x| laid.ms(x));
    let ms = dragged.unwrap_or(ms).min(length);

    let (now, under) = (laid.piece_at(ms), mouse.map(|x| laid.piece_at(laid.ms(x))));
    let ppp = ctx.pixels_per_point();
    let done = rect.left() + (laid.x(ms) * ppp).floor() / ppp;
    let one = laid.0.len() == 1;
    let shape = |k: usize| {
        let (piece, a, b) = laid.0[k];
        let tall = match piece.line {
            _ if one => 5.0,
            Some(_) if k == now || Some(k) == under => 11.0,
            Some(_) => 5.0,
            None => 2.0,
        };
        let h = ctx.animate_value_with_time(id.with(k), tall, 0.2);
        Rect::from_min_max(pos2(rect.left() + a, rect.center().y - h / 2.0), pos2(rect.left() + b.max(a + 1.0), rect.center().y + h / 2.0))
    };
    let shapes: Vec<Rect> = (0..laid.0.len()).map(shape).collect();
    for s in &shapes {
        p.rect_filled(*s, CornerRadius::same((s.height() / 2.0).ceil() as u8), look.veil(0.26));
    }
    let played = p.with_clip_rect(Rect::from_min_max(rect.min, pos2(done, rect.bottom())).intersect(p.clip_rect()));
    for s in &shapes[..=now] {
        played.rect_filled(*s, CornerRadius::same((s.height() / 2.0).ceil() as u8), look.accent);
    }
    kit::focus(ui, look, &r, 8.0);

    if let Some(x) = mouse {
        let at = laid.ms(x);
        let words = lyrics.and_then(|l| Some(l.lines.get(laid.0[laid.piece_at(at)].0.line?)?.text.as_str()));
        let clock = kit::clock(at / 1000);
        tip(ui, look, pos2(rect.left() + x, rect.top() - 6.0), words.unwrap_or(&clock));
    }
    let mut seek = None;
    if r.clicked() || r.drag_stopped() {
        seek = mouse.map(|x| laid.ms(x));
    }
    if r.has_focus() {
        let step = ctx.input(|i| i.num_presses(egui::Key::ArrowRight) as i64 - i.num_presses(egui::Key::ArrowLeft) as i64);
        if step != 0 {
            seek = Some((ms as i64 + step * 5000).clamp(0, length as i64) as u32);
        }
    }
    // One more pixel, or the end of this piece.
    let pixel = laid.ms(done - rect.left() + 1.0 / ppp).saturating_sub(ms);
    let next_ms = pixel.min((laid.0[now].0.to).saturating_sub(ms)).max(1);
    Drawn { seek, ms, next_ms }
}

/// The words of a line, above it. They stay inside the window.
fn tip(ui: &Ui, look: &Look, at: egui::Pos2, text: &str) {
    let p = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, Id::unique("verse")));
    let g = p.layout_no_wrap(kit::visual(text).into_owned(), fonts::semi(14.0), look.base);
    let all = ui.ctx().content_rect().shrink(10.0);
    let mut r = Align2::CENTER_BOTTOM.anchor_size(at, g.size() + vec2(24.0, 12.0));
    r = r.translate(vec2((all.left() - r.left()).max(0.0) + (all.right() - r.right()).min(0.0), 0.0));
    kit::fill(&p, r, 12.0, look.text);
    p.galley(r.min + vec2(12.0, 6.0), g, look.base);
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::{Line, LyricsFrom};

    fn lyrics(lines: &[(u32, u32, bool)]) -> Lyrics {
        let lines = lines.iter().map(|&(start_ms, end_ms, verse)| Line { start_ms, end_ms, text: "x".into(), verse }).collect();
        Lyrics { lines, timed: true, from: LyricsFrom::Lrclib }
    }

    #[test]
    fn lines_rests_and_verses_fill_the_whole_song() {
        let l = lyrics(&[(5_000, 8_000, true), (8_500, 12_000, false), (20_000, 25_000, true), (24_000, 26_000, false), (99_000, 100_000, false)]);
        let all = pieces(Some(&l), 60_000);
        assert_eq!(all.iter().map(|p| (p.from, p.to, p.line)).collect::<Vec<_>>(), [
            (0, 5_000, None),
            (5_000, 8_500, Some(0)),
            (8_500, 12_000, Some(1)),
            (12_000, 20_000, None),
            (20_000, 25_000, Some(2)),
            (25_000, 26_000, Some(3)),
            (26_000, 60_000, None),
        ]);
        assert_eq!(all.iter().filter(|p| p.verse).count(), 2);
        assert_eq!(pieces(None, 60_000).len(), 1);
        assert_eq!(pieces(Some(&Lyrics { timed: false, ..l }), 0).len(), 1);
    }

    #[test]
    fn a_place_on_the_line_is_a_time_and_back() {
        let l = lyrics(&[(5_000, 8_000, true), (8_000, 12_000, false), (20_000, 25_000, true)]);
        let laid = Laid::new(Some(&l), 60_000, 1000.0);
        assert_eq!(laid.0.last().unwrap().2.round(), 1000.0);
        for ms in (0..60_000).step_by(700) {
            assert!(laid.ms(laid.x(ms)).abs_diff(ms) <= 60, "{ms}");
        }
        assert_eq!((laid.ms(-5.0), laid.ms(5000.0)), (0, 60_000));
    }

    #[test]
    fn too_many_lines_for_the_room_make_one() {
        let many: Vec<_> = (0..200).map(|k| (k * 1000, k * 1000 + 1000, false)).collect();
        assert_eq!(Laid::new(Some(&lyrics(&many)), 200_000, 300.0).0.len(), 1);
        assert!(Laid::new(Some(&lyrics(&many)), 200_000, 1000.0).0.len() > 100);
    }
}

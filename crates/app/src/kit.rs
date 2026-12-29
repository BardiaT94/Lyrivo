//! The controls every page shares. Colors come from the theme, text sits on the middle of
//! its line, and each control can be reached and seen with the keyboard.

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Painter, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, pos2, vec2,
};

use crate::fonts;
use crate::icons::{self, Icon};
use crate::theme::Look;

/// How long a control takes to light up under the mouse.
const HOVER: f32 = 0.15;

pub fn fill(p: &Painter, r: Rect, radius: f32, color: Color32) {
    p.rect_filled(r, CornerRadius::same(radius as u8), color);
}

/// Something to press, named for screen readers.
pub fn press(ui: &Ui, rect: Rect, id: impl egui::AsIdSalt, name: &str) -> Response {
    let r = ui.interact(rect, ui.scope_id().with(id), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    r
}

/// The same for one of a few choices.
pub fn choose(ui: &Ui, rect: Rect, id: impl egui::AsIdSalt, name: &str, on: bool) -> Response {
    let r = ui.interact(rect, ui.scope_id().with(id), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
    r
}

/// 0 at rest, 1 under the mouse.
pub fn warmth(ui: &Ui, r: &Response) -> f32 {
    ui.ctx().animate_bool_with_time(r.id.with("warm"), r.hovered(), HOVER)
}

/// The ring around what the keyboard is on.
pub fn focus(ui: &Ui, look: &Look, r: &Response, radius: f32) {
    if r.has_focus() {
        let ring = Stroke::new(2.0, look.accent);
        let round = CornerRadius::same((radius + 3.0) as u8);
        ui.painter().rect_stroke(r.rect.expand(3.0), round, ring, StrokeKind::Middle);
    }
}

/// One line, `pos` its left end, halfway up. One longer than `width` fades out where it
/// ends: on the right, or on the left where it is read from the right.
pub fn line(p: &Painter, pos: egui::Pos2, width: f32, text: &str, font: FontId, color: Color32) -> Rect {
    const FADE: f32 = 34.0;
    let g = p.layout_no_wrap(visual(text).into_owned(), font, color);
    let over = g.size().x - width;
    let r = Align2::LEFT_CENTER.anchor_size(pos, g.size());
    if over <= 1.0 {
        p.galley(r.min, g, color);
        return r;
    }
    let from_right = from_right(text);
    let left = if from_right { over } else { 0.0 };
    let mut g = std::sync::Arc::unwrap_or_clone(g);
    for row in &mut g.rows {
        let x = row.pos.x;
        for v in &mut std::sync::Arc::make_mut(&mut row.row).visuals.mesh.vertices {
            let at = x + v.pos.x - left;
            let end = if from_right { at } else { width - at };
            v.color = v.color.gamma_multiply((end / FADE).clamp(0.0, 1.0));
        }
    }
    let seen = Rect::from_min_size(r.min, vec2(width.max(0.0), r.height()));
    p.with_clip_rect(seen.expand2(vec2(0.0, 2.0)).intersect(p.clip_rect())).galley(r.min - vec2(left, 0.0), g.into(), color);
    seen
}

/// A text of several lines, broken between words, and cut after `most` of them. `at` is its
/// left top corner; it returns the bottom.
pub fn lines(p: &Painter, at: egui::Pos2, width: f32, most: usize, text: &str, font: &FontId, color: Color32) -> f32 {
    let measure = |s: &str| p.layout_no_wrap(visual(s).into_owned(), font.clone(), color).size();
    let mut broken: Vec<String> = vec![];
    for word in text.split_whitespace() {
        let last = broken.len() == most;
        match broken.last_mut() {
            // The last line takes the rest, and fades out.
            Some(l) if last || measure(&format!("{l} {word}")).x <= width => {
                l.push(' ');
                l.push_str(word);
            }
            _ => broken.push(word.to_owned()),
        }
    }
    let height = measure("X").y;
    for (k, l) in broken.iter().enumerate() {
        line(p, pos2(at.x, at.y + (k as f32 + 0.5) * height), width, l, font.clone(), color);
    }
    at.y + broken.len() as f32 * height
}

fn rtl(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}')
}

/// Brackets turn round where the text runs from the right.
fn mirrored(c: char) -> char {
    const PAIRS: [char; 12] = ['(', ')', '[', ']', '{', '}', '<', '>', '«', '»', '‹', '›'];
    PAIRS.iter().position(|p| *p == c).map_or(c, |k| PAIRS[k ^ 1])
}

/// `text` as it should appear on the screen. egui joins Arabic letters and sets each run of
/// them from the right, but lays the runs out from the left: the words of a Persian name,
/// and the Latin parts beside them, are put in their visual order here. From Mochi.
fn visual(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.chars().any(rtl) {
        return text.into();
    }
    let bidi = unicode_bidi::BidiInfo::new(text, None);
    let mut seen = String::with_capacity(text.len());
    for p in &bidi.paragraphs {
        let (levels, runs) = bidi.visual_runs(p, p.range.clone());
        for run in runs {
            if levels[run.start].is_rtl() {
                seen.extend(text[run].chars().rev().map(mirrored));
            } else {
                seen.push_str(&text[run]);
            }
        }
    }
    // The letters inside a run go back to reading order, as egui turns them itself.
    let mut out = String::with_capacity(seen.len());
    let mut run: Vec<char> = vec![];
    for c in seen.chars() {
        if rtl(c) || matches!(c, '\u{200c}' | '\u{200d}') {
            run.push(c);
        } else {
            out.extend(run.drain(..).rev());
            out.push(c);
        }
    }
    out.extend(run.drain(..).rev());
    out.into()
}

/// Whether a text runs from the right: its first letter says so.
pub fn from_right(text: &str) -> bool {
    text.chars().find(|c| c.is_alphabetic()).is_some_and(rtl)
}

/// 2457 as 2,457.
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (k, c) in s.chars().enumerate() {
        if k > 0 && (s.len() - k).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Seconds as 3:42 or 1:02:03.
pub fn clock(s: u32) -> String {
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// A button with a word on it: the one to press filled, others quiet.
pub fn button(ui: &Ui, look: &Look, rect: Rect, name: &str, filled: bool) -> bool {
    let r = press(ui, rect, name, name);
    let t = warmth(ui, &r);
    let rect = if r.is_pointer_button_down_on() { rect.scale_from_center(0.96) } else { rect };
    let (back, ink) = if filled {
        (crate::theme::mix(look.fill, look.text, 0.14 * t), look.ink)
    } else {
        (look.veil(0.12 + 0.08 * t), look.text)
    };
    fill(ui.painter(), rect, rect.height() / 2.0, back);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, name, fonts::semi(14.0), ink);
    focus(ui, look, &r, rect.height() / 2.0);
    r.clicked()
}

pub fn icon(p: &Painter, icon: Icon, center: egui::Pos2, side: f32, color: Color32) {
    icons::paint(p, icon, Rect::from_center_size(center, vec2(side, side)), color);
}

/// A row in the side: an icon and a word.
pub fn nav(ui: &Ui, look: &Look, rect: Rect, i: Icon, name: &str, here: bool) -> bool {
    let r = choose(ui, rect, name, name, here);
    let t = warmth(ui, &r);
    let p = ui.painter();
    let back = if here { look.accent.gamma_multiply(0.26) } else { look.veil(0.08 * t) };
    fill(p, rect, 20.0, back);
    let color = if here || t > 0.5 { look.text } else { look.sub };
    icon(p, i, pos2(rect.left() + 22.0, rect.center().y), 20.0, color);
    line(p, pos2(rect.left() + 44.0, rect.center().y), rect.width() - 56.0, name, fonts::body(14.0), color);
    focus(ui, look, &r, 20.0);
    r.clicked()
}

/// A few choices in one pill, `at` its left or right top corner; the light behind the
/// chosen one slides to the next.
pub fn segments(
    ui: &Ui,
    look: &Look,
    id: &str,
    (side, at): (Align2, egui::Pos2),
    names: &[&str],
    chosen: usize,
) -> (Rect, Option<usize>) {
    let p = ui.painter();
    let font = fonts::body(14.0);
    let widths: Vec<f32> = names
        .iter()
        .map(|n| p.layout_no_wrap((*n).to_owned(), font.clone(), look.text).size().x.ceil() + 30.0)
        .collect();
    let all = widths.iter().sum::<f32>() + 8.0 + 4.0 * (names.len() - 1) as f32;
    let rect = side.anchor_size(at, vec2(all, 40.0));
    let at = rect.min;
    fill(p, rect, 20.0, look.veil(0.07));
    let mut cells = vec![];
    let mut x = at.x + 4.0;
    for w in &widths {
        cells.push(Rect::from_min_size(pos2(x, at.y + 4.0), vec2(*w, 32.0)));
        x += w + 4.0;
    }
    let ctx = ui.ctx();
    let key = ui.scope_id().with(id);
    let slide = |k: &str, v: f32| ctx.animate_value_with_time(key.with(k), v, 0.18);
    let (l, w) = (slide("x", cells[chosen].left() - at.x), slide("w", cells[chosen].width()));
    let light = Rect::from_min_size(pos2(at.x + l, at.y + 4.0), vec2(w, 32.0));
    fill(p, light, 16.0, look.accent.gamma_multiply(0.30));
    let mut picked = None;
    for (k, (cell, name)) in cells.into_iter().zip(names).enumerate() {
        let r = choose(ui, cell, (id, k), name, k == chosen);
        let color = if k == chosen || r.hovered() { look.text } else { look.sub };
        p.text(cell.center(), Align2::CENTER_CENTER, name, font.clone(), color);
        focus(ui, look, &r, 16.0);
        if r.clicked() {
            picked = Some(k);
        }
    }
    (rect, picked)
}

/// A field to type in, with an icon and words for when it is empty.
pub fn field(ui: &mut Ui, look: &Look, rect: Rect, i: Icon, hint: &str, text: &mut String) -> bool {
    fill(ui.painter(), rect, rect.height() / 2.0, look.veil(0.08));
    icon(ui.painter(), i, pos2(rect.left() + 24.0, rect.center().y), 20.0, look.sub);
    let inside = Rect::from_min_max(pos2(rect.left() + 44.0, rect.top()), pos2(rect.right() - 14.0, rect.bottom()));
    let edit = egui::TextEdit::singleline(text)
        .id(Id::unique(hint))
        .frame(egui::Frame::NONE)
        .font(fonts::body(14.0))
        .text_color(look.text)
        .hint_text(egui::RichText::new(hint).color(look.sub));
    let edit = edit.margin(egui::Margin::ZERO).min_size(inside.size()).align(egui::Align2::LEFT_CENTER);
    let r = ui.put(inside, edit.desired_width(inside.width()));
    if r.has_focus() {
        let ring = Stroke::new(2.0, look.accent);
        let round = CornerRadius::same((rect.height() / 2.0) as u8);
        ui.painter().rect_stroke(rect, round, ring, StrokeKind::Outside);
    }
    r.changed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_times() {
        assert_eq!([0, 999, 2457, 1234567].map(thousands), ["0", "999", "2,457", "1,234,567"]);
        assert_eq!([7, 222, 3723].map(clock), ["0:07", "3:42", "1:02:03"]);
    }

    #[test]
    fn words_from_the_right_come_in_the_order_they_are_seen() {
        assert_eq!(visual("Low Tide"), "Low Tide");
        assert_eq!(visual("شب آرام"), "آرام شب");
        assert_eq!(visual("کوچه‌ی باران"), "باران کوچه‌ی");
        assert_eq!(visual("شب (Live)"), "(Live) شب");
        assert_eq!(visual("«شب» آرام"), "آرام «شب»");
        assert_eq!(visual("Live در تهران"), "Live تهران در");
    }

    #[test]
    fn the_first_letter_says_where_a_line_starts() {
        assert!(from_right("«کوچه»") && from_right("12 שלום") && !from_right("Live در تهران") && !from_right("1979"));
    }
}

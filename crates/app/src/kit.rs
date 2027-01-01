//! The controls every page shares. Colors come from the theme, text sits on the middle of
//! its line, and each control can be reached and seen with the keyboard.

use chrono::{DateTime, Datelike, TimeZone, Timelike};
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

/// A part of a page, whose controls have names of their own.
pub fn part(ui: &mut Ui, r: Rect, name: impl egui::AsIdSalt) -> Ui {
    ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt(name))
}

/// Words that lead somewhere: they light up under the mouse, with a line below. It says how
/// wide they are, and whether somebody pressed them.
#[expect(clippy::too_many_arguments, reason = "each is a different thing, and most calls are one line")]
pub fn link(ui: &Ui, look: &Look, pos: egui::Pos2, width: f32, text: &str, size: f32, id: impl egui::AsIdSalt, about: &str) -> (f32, bool) {
    let font = fonts::body(size);
    let natural = ui.painter().layout_no_wrap(visual(text).into_owned(), font.clone(), look.sub).size().x;
    let wide = natural.min(width).max(0.0);
    let r = Rect::from_center_size(pos2(pos.x + wide / 2.0, pos.y), vec2(wide, 20.0));
    let press = press(ui, r, id, &format!("{about} {text}"));
    let color = if press.hovered() || press.has_focus() { look.text } else { look.sub };
    line(ui.painter(), pos, width, text, font, color);
    if press.hovered() {
        ui.painter().hline(r.left()..=r.right(), pos.y + size * 0.62, Stroke::new(1.0, look.sub));
    }
    focus(ui, look, &press, 4.0);
    let clicked = press.clicked();
    if natural > width {
        press.on_hover_text(visual(text));
    }
    (wide, clicked)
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

/// A name that may be too long for its place: while the mouse is on `over`, it slides past
/// until its end is seen, and the tooltip has all of it.
pub fn name(ui: &Ui, over: &Response, pos: egui::Pos2, width: f32, text: &str, font: FontId, color: Color32) {
    const WAIT: f64 = 0.35;
    const SPEED: f64 = 55.0;
    let p = ui.painter();
    let long = p.layout_no_wrap(visual(text).into_owned(), font.clone(), color).size().x - width;
    let id = over.id.with("slides");
    if long <= 1.0 || !over.contains_pointer() {
        ui.data_mut(|d| d.remove::<f64>(id));
        line(p, pos, width, text, font, color);
        return;
    }
    let now = ui.input(|i| i.time);
    let since = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || now));
    let by = ((now - since - WAIT).max(0.0) * SPEED) as f32;
    if by < long + 6.0 {
        ui.ctx().request_repaint();
    }
    slid(p, pos, width, text, font, color, by.min(long + 6.0));
}

/// One line, `pos` its left end, halfway up. One longer than `width` fades out where it
/// ends: on the right, or on the left where it is read from the right.
pub fn line(p: &Painter, pos: egui::Pos2, width: f32, text: &str, font: FontId, color: Color32) -> Rect {
    slid(p, pos, width, text, font, color, 0.0)
}

/// The same, moved on by `by` points towards its end.
fn slid(p: &Painter, pos: egui::Pos2, width: f32, text: &str, font: FontId, color: Color32, by: f32) -> Rect {
    const FADE: f32 = 34.0;
    let g = p.layout_no_wrap(visual(text).into_owned(), font, color);
    let over = g.size().x - width;
    let r = Align2::LEFT_CENTER.anchor_size(pos, g.size());
    if over <= 1.0 {
        p.galley(r.min, g, color);
        return r;
    }
    let from_right = from_right(text);
    let left = if from_right { over - by } else { by };
    // Nothing fades at an end that is in sight.
    let (at_start, at_end) = (FADE.min(by).max(0.001), FADE.min(over - by).max(0.001));
    let mut g = std::sync::Arc::unwrap_or_clone(g);
    for row in &mut g.rows {
        let x = row.pos.x;
        for v in &mut std::sync::Arc::make_mut(&mut row.row).visuals.mesh.vertices {
            let at = x + v.pos.x - left;
            let (start, end) = if from_right { (width - at, at) } else { (at, width - at) };
            let shown = (end / at_end).clamp(0.0, 1.0) * if by > 0.0 { (start / at_start).clamp(0.0, 1.0) } else { 1.0 };
            v.color = v.color.gamma_multiply(shown);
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
pub fn visual(text: &str) -> std::borrow::Cow<'_, str> {
    // Colored pictures among the letters: where no font here can draw them, an empty box in
    // their place says less than nothing.
    let picture = |c: char| matches!(c, '\u{1f000}'..='\u{1faff}' | '\u{fe0f}');
    if !fonts::pictures() && text.chars().any(picture) {
        let plain: String = text.chars().filter(|c| !picture(*c)).collect();
        return visual(plain.trim()).into_owned().into();
    }
    if !text.chars().any(rtl) {
        return text.into();
    }
    // Turned round, a picture and the sign that changes it would part: it stays as it is
    // without the sign.
    let sign = |c: char| matches!(c, '\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}');
    if text.chars().any(sign) {
        let plain: String = text.chars().filter(|c| !sign(*c)).collect();
        return visual(&plain).into_owned().into();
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

/// A moment in the past, the shorter the nearer: "Today", "3 days ago", "Dec 14".
pub fn day<Z: TimeZone>(then: &DateTime<Z>, now: &DateTime<Z>) -> String {
    let (a, b) = (then.date_naive(), now.date_naive());
    match (b - a).num_days() {
        // A clock that is a little off is no reason to speak of the future.
        ..=0 => "Today".into(),
        1 => "Yesterday".into(),
        n @ 2..=6 => format!("{n} days ago"),
        _ if a.year() == b.year() => format!("{} {}", MONTHS[a.month0() as usize], a.day()),
        _ => format!("{} {}, {}", MONTHS[a.month0() as usize], a.day(), a.year()),
    }
}

/// The same moment in full: "Dec 14, 2026, 11:12 PM".
pub fn moment<Z: TimeZone>(t: &DateTime<Z>) -> String {
    let (afternoon, hour) = t.hour12();
    let half = if afternoon { "PM" } else { "AM" };
    format!("{} {}, {}, {hour}:{:02} {half}", MONTHS[t.month0() as usize], t.day(), t.year(), t.minute())
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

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
    field_with(ui, look, rect, i, hint, text, 14.0)
}

/// The same with room for a button at its right end.
pub fn field_with(ui: &mut Ui, look: &Look, rect: Rect, i: Icon, hint: &str, text: &mut String, room: f32) -> bool {
    fill(ui.painter(), rect, rect.height() / 2.0, look.veil(0.08));
    icon(ui.painter(), i, pos2(rect.left() + 24.0, rect.center().y), 20.0, look.sub);
    let inside = Rect::from_min_max(pos2(rect.left() + 44.0, rect.top()), pos2(rect.right() - room, rect.bottom()));
    let font = fonts::body(if rect.height() > 50.0 { 17.0 } else { 14.0 });
    let edit = egui::TextEdit::singleline(text)
        .id(Id::unique(hint))
        .frame(egui::Frame::NONE)
        .font(font.clone())
        .text_color(look.text)
        .hint_text(egui::RichText::new(hint).font(font).color(look.sub));
    let edit = edit.margin(egui::Margin::ZERO).min_size(inside.size()).align(egui::Align2::LEFT_CENTER);
    let r = ui.put(inside, edit.desired_width(inside.width()));
    if r.has_focus() {
        let ring = Stroke::new(2.0, look.accent);
        let round = CornerRadius::same((rect.height() / 2.0) as u8);
        ui.painter().rect_stroke(rect, round, ring, StrokeKind::Outside);
    }
    r.changed()
}

/// A round button with only an icon; its name comes under the mouse. `color` is that of
/// the icon while it is not `on`.
#[expect(clippy::too_many_arguments, reason = "each is a different thing, and most calls are one line")]
pub fn round(ui: &Ui, look: &Look, at: egui::Pos2, i: Icon, id: impl egui::AsIdSalt, name: &str, on: bool, color: Color32) -> Response {
    let r = Rect::from_center_size(at, vec2(38.0, 38.0));
    let press = press(ui, r, id, name);
    let warm = warmth(ui, &press);
    let back = if on { look.accent.gamma_multiply(0.22) } else { look.veil(0.12 * warm) };
    let side = if press.is_pointer_button_down_on() { 0.96 } else { 1.0 };
    fill(ui.painter(), r.scale_from_center(side), 19.0, back);
    let color = if on { look.accent_text } else if warm > 0.5 { look.text } else { color };
    icon(ui.painter(), i, at, 20.0, color);
    focus(ui, look, &press, 19.0);
    press.on_hover_text(visual(name))
}

/// How wide `icon_button` will be.
pub fn icon_button_width(ui: &Ui, name: &str) -> f32 {
    65.0 + ui.painter().layout_no_wrap(visual(name).into_owned(), fonts::semi(14.0), Color32::WHITE).size().x.ceil()
}

/// A button with an icon before its word.
pub fn icon_button(ui: &Ui, look: &Look, at: egui::Pos2, i: Icon, name: &str, filled: bool) -> (Rect, bool) {
    let rect = Rect::from_min_size(at, vec2(icon_button_width(ui, name), 44.0));
    let r = press(ui, rect, name, name);
    let t = warmth(ui, &r);
    let shown = if r.is_pointer_button_down_on() { rect.scale_from_center(0.96) } else { rect };
    let (back, ink) = if filled {
        (crate::theme::mix(look.fill, look.text, 0.14 * t), look.ink)
    } else {
        (look.veil(0.12 + 0.08 * t), look.text)
    };
    let p = ui.painter();
    fill(p, shown, 22.0, back);
    icon(p, i, pos2(shown.left() + 26.0, shown.center().y), 20.0, ink);
    p.text(pos2(shown.left() + 45.0, shown.center().y), Align2::LEFT_CENTER, visual(name), fonts::semi(14.0), ink);
    focus(ui, look, &r, 22.0);
    (rect, r.clicked())
}

/// Such buttons side by side, the first one filled, in more lines where they need them. It
/// says which one was pressed, and where they end.
pub fn icon_buttons(ui: &Ui, look: &Look, at: egui::Pos2, right: f32, all: &[(Icon, &str)]) -> (Option<usize>, f32) {
    let (mut spot, mut pressed) = (at, None);
    for (k, (icon, name)) in all.iter().enumerate() {
        if spot.x > at.x && spot.x + icon_button_width(ui, name) > right {
            spot = pos2(at.x, spot.y + 52.0);
        }
        let (r, clicked) = icon_button(ui, look, spot, *icon, name, k == 0);
        spot.x = r.right() + 10.0;
        if clicked {
            pressed = Some(k);
        }
    }
    (pressed, spot.y + 44.0)
}

const CHIP_PAD: f32 = 16.0;

/// The room an icon takes in a chip.
pub const CHIP_ICON: f32 = 24.0;

/// How large a chip without an icon will be.
pub fn chip_size(ui: &Ui, name: &str) -> egui::Vec2 {
    let text = ui.painter().layout_no_wrap(visual(name).into_owned(), fonts::body(14.0), Color32::WHITE);
    vec2(text.size().x.ceil() + 2.0 * CHIP_PAD, 38.0)
}

/// A few words to pick, as wide as they are, with an icon before them where there is one.
pub fn chip(ui: &Ui, look: &Look, at: egui::Pos2, i: Option<Icon>, name: &str) -> (Rect, bool) {
    let left = if i.is_some() { CHIP_ICON } else { 0.0 };
    let r = Rect::from_min_size(at, chip_size(ui, name) + vec2(left, 0.0));
    let press = press(ui, r, ("chip", name), name);
    let shown = if press.is_pointer_button_down_on() { r.scale_from_center(0.96) } else { r };
    let back = crate::theme::blend(look.veil(0.08), look.accent.gamma_multiply(0.24), warmth(ui, &press));
    fill(ui.painter(), shown, 19.0, back);
    if let Some(i) = i {
        icon(ui.painter(), i, pos2(shown.left() + 22.0, shown.center().y), 18.0, look.sub);
    }
    let text = pos2(shown.left() + CHIP_PAD + left, shown.center().y);
    ui.painter().text(text, Align2::LEFT_CENTER, visual(name), fonts::body(14.0), look.text);
    focus(ui, look, &press, 19.0);
    (r, press.clicked())
}

/// One of a few names, of which one is `on`.
pub fn pick(ui: &Ui, look: &Look, at: egui::Pos2, name: &str, on: bool) -> (Rect, bool) {
    let r = Rect::from_min_size(at, chip_size(ui, name));
    let press = choose(ui, r, ("pick", name), name, on);
    let back = if on { look.accent.gamma_multiply(0.32) } else { look.veil(0.06 + 0.06 * warmth(ui, &press)) };
    fill(ui.painter(), r, 19.0, back);
    let color = if on { look.text } else { look.sub };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, visual(name), fonts::body(14.0), color);
    focus(ui, look, &press, 19.0);
    (r, press.clicked())
}

/// A square with round corners, turned by so many degrees.
fn sleeve(p: &egui::Painter, mid: egui::Pos2, side: f32, degrees: f32, color: Color32) {
    const STEPS: usize = 5;
    let (half, round) = (side / 2.0, side * 0.2);
    let turn = egui::emath::Rot2::from_angle(degrees.to_radians());
    let corner = |k: usize| {
        let (sx, sy) = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)][k];
        (0..=STEPS).map(move |i| {
            let a = (k as f32 + i as f32 / STEPS as f32) * std::f32::consts::FRAC_PI_2;
            mid + turn * vec2(sx * (half - round) + round * a.cos(), sy * (half - round) + round * a.sin())
        })
    };
    p.add(egui::Shape::convex_polygon((0..4).flat_map(corner).collect(), color, Stroke::NONE));
}

/// How high a tile is.
pub const TILE: f32 = 64.0;

/// A stack of playlists: in a color of its own, with two sleeves that lie on each other.
pub fn tile(ui: &Ui, look: &Look, r: Rect, name: &str, hue: [u8; 3]) -> bool {
    let press = press(ui, r, ("tile", name), &format!("{name}, playlists"));
    let shown = if press.is_pointer_button_down_on() { r.scale_from_center(0.97) } else { r };
    let page = crate::theme::color(lyrivo_core::theme::tinted(&look.core, hue));
    let hue = crate::theme::color(hue);
    let p = ui.painter();
    fill(p, shown, 16.0, page);
    fill(p, shown, 16.0, look.veil(0.08 * warmth(ui, &press)));
    const SIDE: f32 = 31.0;
    let mid = pos2(shown.right() - 34.0, shown.center().y);
    sleeve(p, mid + vec2(4.0, 0.0), SIDE, 14.0, crate::theme::mix(look.base, hue, 0.50));
    let front = mid - vec2(3.0, 0.0);
    sleeve(p, front, SIDE, -7.0, crate::theme::mix(look.base, hue, 0.80));
    // The lines of a list.
    let turn = egui::emath::Rot2::from_angle((-7.0_f32).to_radians());
    for (k, long) in [0.56, 0.56, 0.34].into_iter().enumerate() {
        let from = vec2(-0.26 * SIDE, (k as f32 - 1.0) * 0.19 * SIDE);
        p.line_segment([front + turn * from, front + turn * (from + vec2(long * SIDE, 0.0))], Stroke::new(2.4, page));
    }
    let room = mid.x - 30.0 - shown.left() - 16.0;
    line(p, pos2(shown.left() + 16.0, shown.center().y), room, name, fonts::semi(14.5), look.text);
    focus(ui, look, &press, 16.0);
    press.clicked()
}

/// A value from 0 to 1 on a line.
pub fn slider(ui: &Ui, look: &Look, rect: Rect, name: &str, value: f32) -> Option<f32> {
    const KNOB: f32 = 8.0;
    let r = ui.interact(rect, ui.scope_id().with(name), Sense::click_and_drag()).on_hover_cursor(CursorIcon::PointingHand);
    r.widget_info(|| WidgetInfo::slider(true, value as f64, name));
    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 2.0 * KNOB, 5.0));
    let mut new = r.interact_pointer_pos().map(|p| ((p.x - track.left()) / track.width()).clamp(0.0, 1.0));
    if r.has_focus() {
        let step = ui.input(|i| i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32);
        if step != 0.0 {
            new = Some((value + step * 0.05).clamp(0.0, 1.0));
        }
    }
    let x = track.left() + track.width() * new.unwrap_or(value);
    let p = ui.painter();
    fill(p, track, 3.0, look.veil(0.26));
    fill(p, Rect::from_min_max(track.min, pos2(x, track.bottom())), 3.0, look.mark);
    p.circle_filled(pos2(x, track.center().y), KNOB, look.text);
    focus(ui, look, &r, 12.0);
    new.filter(|v| *v != value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_said_as_people_say_them() {
        let at = |s: &str| s.parse::<DateTime<chrono::Utc>>().unwrap();
        let now = at("2026-12-28T09:00:00Z");
        let said = |s: &str| day(&at(s), &now);
        assert_eq!(said("2026-12-28T00:01:00Z"), "Today");
        assert_eq!(said("2026-12-27T23:59:00Z"), "Yesterday");
        assert_eq!(said("2026-12-23T10:00:00Z"), "5 days ago");
        assert_eq!(said("2026-10-04T10:00:00Z"), "Oct 4");
        assert_eq!(said("2025-12-30T10:00:00Z"), "Dec 30, 2025");
        assert_eq!(said("2026-12-29T10:00:00Z"), "Today");
        assert_eq!(moment(&at("2026-12-22T23:12:20Z")), "Dec 22, 2026, 11:12 PM");
        assert_eq!(moment(&at("2026-12-22T00:05:00Z")), "Dec 22, 2026, 12:05 AM");
    }

    #[test]
    fn numbers_and_times() {
        assert_eq!([0, 999, 2457, 1234567].map(thousands), ["0", "999", "2,457", "1,234,567"]);
        assert_eq!([7, 222, 3723].map(clock), ["0:07", "3:42", "1:02:03"]);
    }

    #[test]
    fn words_from_the_right_come_in_the_order_they_are_seen() {
        assert_eq!(visual("Low Tide"), "Low Tide");
        assert_eq!(visual("mood 💙💙"), "mood");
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

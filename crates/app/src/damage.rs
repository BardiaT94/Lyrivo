//! What changed from one picture to the next, so that only that much is drawn again. While
//! a song plays the line in the bar moves a pixel at a time, for hours: drawing the whole
//! window for it would keep the graphics card, and the compositor, busy for nothing.

use std::borrow::Cow;
use std::sync::Arc;

use egui::epaint::{ClippedPrimitive, Primitive};
use egui::{Rect, TexturesDelta};

/// How many pictures back a window's buffer may come from and still be mended.
const MEMORY: usize = 4;

#[derive(Default)]
pub struct Damage {
    last: Vec<ClippedPrimitive>,
    size: [u32; 2],
    scale: f32,
    /// What each of the last pictures changed, the newest first; `None` is everything.
    before: Vec<Option<Rect>>,
}

/// What to draw. Outside `draw` the buffer is already right.
pub struct Plan {
    /// `None` is everything. Points, on whole pixels.
    pub draw: Option<Rect>,
    /// What is new since the last picture on the screen.
    pub new: Option<Rect>,
    /// For each shape: what lies under it is as it was.
    pub same_below: Vec<bool>,
}

impl Damage {
    /// `age`: how many pictures ago the buffer to draw into was shown, 0 if nobody knows.
    pub fn plan(&mut self, shapes: Vec<ClippedPrimitive>, tex: &TexturesDelta, size: [u32; 2], scale: f32, age: u32) -> Plan {
        let whole = !tex.set.is_empty() || self.size != size || self.scale != scale || self.last.len() != shapes.len();
        let mut new = Rect::NOTHING;
        let mut same_below = vec![false; shapes.len()];
        if !whole {
            for (k, (old, now)) in self.last.iter().zip(&shapes).enumerate() {
                let changed = !same(old, now);
                if let Primitive::Callback(c) = &now.primitive {
                    // Glass shows what is under it: a change there changes all of it.
                    same_below[k] = !new.intersects(c.rect);
                    if !same_below[k] {
                        new |= extent(now);
                    }
                }
                if changed {
                    new |= extent(old) | extent(now);
                }
            }
        }
        // One pixel more on each side, for soft edges, and whole pixels.
        let out = |r: Rect| Rect {
            min: ((r.min * scale).floor() - egui::Vec2::splat(1.0)) / scale,
            max: ((r.max * scale).ceil() + egui::Vec2::splat(1.0)) / scale,
        };
        let new = (!whole).then(|| if new.is_positive() { out(new) } else { Rect::NOTHING });
        let mut draw = if age == 0 || age as usize > self.before.len() + 1 { None } else { new };
        for b in self.before.iter().take((age as usize).saturating_sub(1)) {
            draw = draw.zip(*b).map(|(a, b)| a | b);
        }
        self.before.insert(0, new);
        self.before.truncate(MEMORY);
        self.last = shapes;
        (self.size, self.scale) = (size, scale);
        Plan { draw, new, same_below }
    }

    /// The shapes of the plan just made, cut to what has to be drawn, in runs: each with
    /// whether what lies under it is as it was.
    pub fn runs(&self, plan: &Plan) -> Vec<(bool, Cow<'_, [ClippedPrimitive]>)> {
        // A run ends before each shape that asks: glass.
        let mut starts = vec![0];
        starts.extend((1..self.last.len()).filter(|k| matches!(self.last[*k].primitive, Primitive::Callback(_))));
        starts.push(self.last.len());
        let cut = |p: &ClippedPrimitive, to: Rect| {
            let clip_rect = p.clip_rect.intersect(to);
            let seen = clip_rect.is_positive() && clip_rect.intersects(extent(p));
            seen.then(|| ClippedPrimitive { clip_rect, primitive: p.primitive.clone() })
        };
        starts
            .windows(2)
            .filter(|w| w[0] < w[1])
            .map(|w| {
                let shapes = &self.last[w[0]..w[1]];
                let shapes = match plan.draw {
                    None => Cow::Borrowed(shapes),
                    Some(d) => shapes.iter().filter_map(|p| cut(p, d)).collect(),
                };
                (plan.same_below[w[0]], shapes)
            })
            .collect()
    }
}

fn same(a: &ClippedPrimitive, b: &ClippedPrimitive) -> bool {
    a.clip_rect == b.clip_rect
        && match (&a.primitive, &b.primitive) {
            (Primitive::Mesh(a), Primitive::Mesh(b)) => a == b,
            (Primitive::Callback(a), Primitive::Callback(b)) => a.rect == b.rect && Arc::ptr_eq(&a.callback, &b.callback),
            _ => false,
        }
}

fn extent(p: &ClippedPrimitive) -> Rect {
    let r = match &p.primitive {
        Primitive::Mesh(m) => m.calc_bounds(),
        Primitive::Callback(c) => c.rect,
    };
    r.intersect(p.clip_rect)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::epaint::{Mesh, PaintCallback};
    use egui::{Color32, pos2};

    fn at(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_max(pos2(x, y), pos2(x + w, y + h))
    }

    fn all() -> Rect {
        at(0.0, 0.0, 100.0, 100.0)
    }

    fn mesh(r: Rect) -> ClippedPrimitive {
        let mut m = Mesh::default();
        m.add_colored_rect(r, Color32::WHITE);
        ClippedPrimitive { clip_rect: all(), primitive: Primitive::Mesh(m) }
    }

    fn glass(r: Rect, id: &Arc<dyn std::any::Any + Send + Sync>) -> ClippedPrimitive {
        ClippedPrimitive { clip_rect: all(), primitive: Primitive::Callback(PaintCallback { rect: r, callback: id.clone() }) }
    }

    fn plan(d: &mut Damage, shapes: Vec<ClippedPrimitive>, age: u32) -> Plan {
        d.plan(shapes, &TexturesDelta::default(), [100, 100], 1.0, age)
    }

    #[test]
    fn a_line_on_the_glass_leaves_the_glass_alone() {
        let id: Arc<dyn std::any::Any + Send + Sync> = Arc::new(());
        let frame = |x: f32| vec![mesh(at(0.0, 0.0, 100.0, 50.0)), glass(at(0.0, 70.0, 100.0, 30.0), &id), mesh(at(5.0, 80.0, x, 4.0))];
        let mut d = Damage::default();
        assert!(plan(&mut d, frame(10.0), 0).draw.is_none());
        let p = plan(&mut d, frame(11.0), 1);
        assert_eq!(p.draw, Some(at(4.0, 79.0, 13.0, 6.0)));
        assert!(p.same_below[1]);
        let runs = d.runs(&p);
        assert_eq!(runs.iter().map(|r| r.1.len()).sum::<usize>(), 2, "the page is not touched");
        assert!(runs.iter().filter(|r| r.1.iter().any(|p| matches!(p.primitive, Primitive::Callback(_)))).all(|r| r.0));
    }

    #[test]
    fn a_change_under_the_glass_draws_all_of_it() {
        let id: Arc<dyn std::any::Any + Send + Sync> = Arc::new(());
        let frame = |y: f32| vec![mesh(at(0.0, y, 100.0, 50.0)), glass(at(0.0, 70.0, 100.0, 30.0), &id)];
        let mut d = Damage::default();
        plan(&mut d, frame(30.0), 0);
        let p = plan(&mut d, frame(31.0), 1);
        assert!(!p.same_below[1]);
        assert!(p.draw.is_some_and(|r| r.contains_rect(at(0.0, 70.0, 100.0, 30.0))));
    }

    #[test]
    fn an_older_buffer_gets_what_it_missed() {
        let mut d = Damage::default();
        plan(&mut d, vec![mesh(at(10.0, 10.0, 5.0, 5.0))], 0);
        plan(&mut d, vec![mesh(at(20.0, 10.0, 5.0, 5.0))], 1);
        let p = plan(&mut d, vec![mesh(at(20.0, 10.0, 6.0, 5.0))], 2);
        assert!(p.draw.is_some_and(|r| r.left() < 10.0));
        assert!(p.new.is_some_and(|r| r.left() > 18.0));
        // Older than what is remembered, or of unknown age: everything.
        assert!(plan(&mut d, vec![mesh(at(20.0, 10.0, 6.0, 5.0))], 9).draw.is_none());
        assert!(plan(&mut d, vec![mesh(at(20.0, 10.0, 6.0, 5.0))], 0).draw.is_none());
    }
}

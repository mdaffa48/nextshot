// All coordinates are physical pixels relative to the virtual desktop.
use std::ops::{Add, Sub};
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct P(pub i32, pub i32);
impl Add for P {
    type Output = Self;
    fn add(self, p: P) -> Self {
        P(self.0 + p.0, self.1 + p.1)
    }
}
impl Sub for P {
    type Output = Self;
    fn sub(self, p: P) -> Self {
        P(self.0 - p.0, self.1 - p.1)
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Area(pub P, pub P);
impl Area {
    pub fn new(a: P, b: P) -> Self {
        Self(P(a.0.min(b.0), a.1.min(b.1)), P(a.0.max(b.0), a.1.max(b.1)))
    }
    pub fn xy(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self(P(x, y), P(x + w, y + h))
    }
    pub fn w(self) -> i32 {
        self.1 .0 - self.0 .0
    }
    pub fn h(self) -> i32 {
        self.1 .1 - self.0 .1
    }
    pub fn has(self, p: P) -> bool {
        p.0 >= self.0 .0 && p.1 >= self.0 .1 && p.0 < self.1 .0 && p.1 < self.1 .1
    }
    pub fn intersects(self, other: Self) -> bool {
        self.0 .0 < other.1 .0
            && self.1 .0 > other.0 .0
            && self.0 .1 < other.1 .1
            && self.1 .1 > other.0 .1
    }
    pub fn inset(self, n: i32) -> Self {
        Self(self.0 + P(n, n), self.1 - P(n, n))
    }
    pub fn offset(self, d: P) -> Self {
        Self(self.0 + d, self.1 + d)
    }
    pub fn limit(self, p: P) -> P {
        P(
            p.0.clamp(self.0 .0, self.1 .0),
            p.1.clamp(self.0 .1, self.1 .1),
        )
    }
    pub fn constrain(self, d: P, outer: Self) -> P {
        let a = outer.0 - self.0;
        let b = outer.1 - self.1;
        Area(P(a.0.min(0), a.1.min(0)), P(b.0.max(0), b.1.max(0))).limit(d)
    }
    pub fn handles(self) -> [P; 8] {
        let P(x, y) = self.0;
        let P(r, b) = self.1;
        let (u, v) = ((x + r) / 2, (y + b) / 2);
        [
            P(x, y),
            P(u, y),
            P(r, y),
            P(r, v),
            P(r, b),
            P(u, b),
            P(x, b),
            P(x, v),
        ]
    }
    pub fn resize(self, i: usize, p: P) -> Self {
        let mut a = self.0;
        let mut b = self.1;
        match i {
            0 | 6 | 7 => a.0 = p.0.min(b.0 - 1),
            2..=4 => b.0 = p.0.max(a.0 + 1),
            _ => {}
        }
        match i {
            0..=2 => a.1 = p.1.min(b.1 - 1),
            4..=6 => b.1 = p.1.max(a.1 + 1),
            _ => {}
        }
        Self(a, b)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Move,
    Pen,
    Arrow,
    Rect,
    Fill,
    Text,
}
use Tool::*;
#[derive(Clone, PartialEq, Debug)]
pub struct Mark {
    pub tool: Tool,
    pub a: P,
    pub b: P,
    pub color: u32,
    pub size: i32,
    pub path: Vec<P>,
    pub text: String,
}
fn distance(p: P, a: P, b: P) -> f64 {
    let P(u, v) = b - a;
    let P(x, y) = p - a;
    let (u, v, x, y) = (u as f64, v as f64, x as f64, y as f64);
    let t = ((x * u + y * v) / (u * u + v * v).max(1.)).clamp(0., 1.);
    (x - t * u).hypot(y - t * v)
}
impl Mark {
    pub fn new(tool: Tool, a: P, color: u32, size: i32) -> Self {
        Self {
            tool,
            a,
            b: a,
            color,
            size,
            path: vec![],
            text: String::new(),
        }
    }
    pub fn extend(&mut self, p: P) {
        if self.tool == Pen && self.b != p {
            self.path.push(p)
        }
        self.b = p
    }
    pub fn head(&self) -> [P; 3] {
        let P(x, y) = self.b - self.a;
        let d = (x as f64).hypot(y as f64).max(1.);
        let f = ((self.size * 4 + 9) as f64 / d).min(0.7);
        let wing = |r: f64| {
            self.b
                - P(
                    ((x as f64 - r * y as f64) * f).round() as i32,
                    ((y as f64 + r * x as f64) * f).round() as i32,
                )
        };
        [self.b, wing(0.44), wing(-0.44)]
    }
    pub fn bounds(&self) -> Area {
        let mut r = Area::new(self.a, self.b);
        let mut include = |p: P| {
            r = Area::new(
                P(r.0 .0.min(p.0), r.0 .1.min(p.1)),
                P(r.1 .0.max(p.0), r.1 .1.max(p.1)),
            )
        };
        for &p in &self.path {
            include(p)
        }
        if self.tool == Arrow {
            for p in self.head() {
                include(p)
            }
        }
        if matches!(self.tool, Pen | Rect | Arrow) {
            r.inset(-(self.size + 1) / 2)
        } else {
            r
        }
    }
    pub fn hit(&self, p: P) -> bool {
        let r = Area::new(self.a, self.b);
        let margin = 3 + self.size / 2;
        match self.tool {
            Text => r.inset(-2).has(p),
            Fill => r.has(p),
            Rect => r.inset(-margin).has(p) && !r.inset(margin).has(p),
            Arrow => {
                let [a, b, c] = self.head();
                let cross = |u: P, v: P| {
                    let u = u - p;
                    let v = v - p;
                    u.0 as i64 * v.1 as i64 - u.1 as i64 * v.0 as i64
                };
                let q = [cross(a, b), cross(b, c), cross(c, a)];
                distance(p, self.a, self.b) <= margin as f64
                    || q.iter().all(|&v| v > 0)
                    || q.iter().all(|&v| v < 0)
                    || distance(p, a, b) <= 2.
                    || distance(p, a, c) <= 2.
            }
            Pen => std::iter::once(&self.a)
                .chain(&self.path)
                .zip(self.path.iter().chain(std::iter::once(&self.b)))
                .any(|(&a, &b)| distance(p, a, b) <= margin as f64),
            Move => false,
        }
    }
    pub fn shift(&mut self, d: P) {
        self.a = self.a + d;
        self.b = self.b + d;
        for p in &mut self.path {
            *p = *p + d
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Insert(usize, Box<Mark>),
    Remove(usize),
    Replace(usize, Box<Mark>),
    MoveOne(usize, P),
    MoveAll(P),
    Crop(Area),
}
#[derive(Default)]
pub struct Document {
    pub crop: Area,
    pub marks: Vec<Mark>,
    past: Vec<Change>,
    future: Vec<Change>,
}
impl Document {
    pub fn pick(&self, p: P, text_only: bool) -> Option<usize> {
        if !self.crop.has(p) {
            return None;
        }
        self.marks
            .iter()
            .rposition(|m| (!text_only || m.tool == Text) && m.hit(p))
    }
    pub fn shift(&mut self, d: P) {
        self.crop = self.crop.offset(d);
        for m in &mut self.marks {
            m.shift(d)
        }
    }
    // Store only the inverse of a completed operation. The desktop bitmap is never part of undo.
    pub fn record(&mut self, c: Change) {
        self.past.push(c);
        self.future.clear()
    }
    pub fn add(&mut self, m: Mark) {
        self.record(Change::Remove(self.marks.len()));
        self.marks.push(m)
    }
    pub fn replace(&mut self, i: usize, m: Mark) {
        if self.marks[i] != m {
            let old = std::mem::replace(&mut self.marks[i], m);
            self.record(Change::Replace(i, Box::new(old)))
        }
    }
    // Moving a mark never changes its geometry. Store one inverse offset,
    // even for strokes with thousands of points or long multiline labels.
    pub fn finish_move(&mut self, i: usize, origin: P, cancel: bool) {
        let delta = origin - self.marks[i].a;
        if cancel {
            self.marks[i].shift(delta);
        } else if delta != P(0, 0) {
            self.record(Change::MoveOne(i, delta));
        }
    }
    pub fn nudge(&mut self, i: usize, d: P) {
        let m = &mut self.marks[i];
        let origin = m.a;
        m.shift(m.bounds().constrain(d, self.crop));
        self.finish_move(i, origin, false);
    }
    pub fn delete(&mut self, i: usize) {
        let old = self.marks.remove(i);
        self.record(Change::Insert(i, Box::new(old)))
    }
    pub fn history(&mut self, redo: bool) {
        let Some(c) = (if redo {
            self.future.pop()
        } else {
            self.past.pop()
        }) else {
            return;
        };
        let inverse = match c {
            Change::Remove(i) => Change::Insert(i, Box::new(self.marks.remove(i))),
            Change::Insert(i, m) => {
                self.marks.insert(i, *m);
                Change::Remove(i)
            }
            Change::Replace(i, mut original) => {
                std::mem::swap(&mut self.marks[i], &mut *original);
                Change::Replace(i, original)
            }
            Change::MoveOne(i, d) => {
                self.marks[i].shift(d);
                Change::MoveOne(i, P(0, 0) - d)
            }
            Change::MoveAll(d) => {
                self.shift(d);
                Change::MoveAll(P(0, 0) - d)
            }
            Change::Crop(r) => Change::Crop(std::mem::replace(&mut self.crop, r)),
        };
        if redo {
            self.past.push(inverse)
        } else {
            self.future.push(inverse)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn mark(t: Tool) -> Mark {
        let mut m = Mark::new(t, P(10, 10), 0, 4);
        m.extend(P(100, 100));
        m
    }
    #[test]
    fn clipping_at_strip_edges() {
        let top = Area::xy(0, 0, 1920, 128);
        let bottom = Area::xy(0, 128, 1920, 128);
        assert!(!top.intersects(bottom));
        let across = Area::xy(40, 127, 20, 2);
        assert!(across.intersects(top) && across.intersects(bottom));
        assert!(!top.intersects(Area::xy(1920, 16, 4, 4)));
        assert!(Area::xy(0, 1024, 1920, 56).intersects(Area::xy(100, 1079, 4, 1)));
    }
    #[test]
    fn undo_moves_reuses_stroke_storage() {
        let mut doc = Document {
            crop: Area::xy(0, 0, 2048, 1024),
            ..Document::default()
        };
        let mut stroke = mark(Pen);
        for j in 0..5000 {
            stroke.extend(P(10 + j % 900, 20 + j % 500));
        }
        let points = stroke.path.as_ptr();
        let original = stroke.clone();
        doc.add(stroke);
        for _ in 0..100 {
            doc.nudge(0, P(1, 0))
        }
        assert!(doc.past[1..]
            .iter()
            .all(|c| matches!(c, Change::MoveOne(0, P(-1, 0)))));
        for _ in 0..100 {
            doc.history(false)
        }
        assert_eq!(doc.marks[0], original);
        assert_eq!(doc.marks[0].path.as_ptr(), points);
        doc.history(true);
        let origin = doc.marks[0].a;
        doc.marks[0].shift(P(10, 8));
        doc.finish_move(0, origin, true);
        assert_eq!(doc.marks[0].a, original.a + P(1, 0));
        doc.history(false);
        assert_eq!(doc.marks[0], original);
    }
    #[test]
    fn targeting() {
        let mut d = Document {
            crop: Area::xy(0, 0, 200, 200),
            ..Document::default()
        };
        d.add(mark(Rect));
        assert_eq!(d.pick(P(50, 50), false), None);
        assert_eq!(d.pick(P(10, 55), false), Some(0));
        d.add(mark(Text));
        d.add(mark(Fill));
        assert_eq!(d.pick(P(50, 50), false), Some(2));
        assert_eq!(d.pick(P(50, 50), true), Some(1));
        for t in [Arrow, Pen] {
            let m = mark(t);
            assert!(m.hit(P(60, 60)));
            assert!(!m.hit(P(30, 80)))
        }
    }
    #[test]
    fn history() {
        let mut d = Document::default();
        d.add(mark(Text));
        d.add(mark(Pen));
        d.delete(0);
        d.history(false);
        assert_eq!(d.marks[0], mark(Text));
        d.history(true);
        assert_eq!(d.marks[0], mark(Pen));
        d.shift(P(5, 7));
        d.record(Change::MoveAll(P(-5, -7)));
        d.history(false);
        assert_eq!(d.marks[0], mark(Pen));
        d.history(true);
        assert_eq!(d.marks[0].path[0], P(105, 107));
    }
    #[test]
    fn edits_and_branching() {
        let mut d = Document::default();
        let mut m = mark(Text);
        m.text = "first".into();
        d.add(m.clone());
        m.text = "updated".into();
        d.replace(0, m.clone());
        d.history(false);
        assert_eq!(d.marks[0].text, "first");
        d.history(true);
        assert_eq!(d.marks[0], m);
        d.history(false);
        d.add(mark(Arrow));
        d.history(true);
        assert_eq!(d.marks[0].text, "first");
        assert_eq!(d.marks.len(), 2);
    }
    #[test]
    fn moving_one_keeps_crop_and_neighbors() {
        let crop = Area::xy(0, 0, 220, 150);
        let mut d = Document {
            crop,
            ..Document::default()
        };
        d.add(mark(Fill));
        d.add(mark(Pen));
        let mut m = d.marks[1].clone();
        let delta = m.bounds().constrain(P(400, 300), crop);
        m.shift(delta);
        assert_eq!(m.bounds().1, crop.1);
        d.replace(1, m);
        assert_eq!(d.crop, crop);
        assert_eq!(d.marks[0], mark(Fill));
        d.history(false);
        assert_eq!(d.marks[1], mark(Pen));
    }
    #[test]
    fn corners_and_strokes() {
        let mut m = Mark::new(Pen, P(10, 10), 0, 1);
        m.extend(P(30, 140));
        m.extend(P(80, 10));
        assert!(m.hit(P(20, 75)));
        assert!(!m.hit(P(40, 30)));
        assert!(m.bounds().has(P(30, 140)));
        let r = Area::xy(10, 10, 30, 40);
        assert_eq!((r.w(), r.h()), (30, 40));
        assert_eq!(r.handles()[4], P(40, 50));
        assert_eq!(r.limit(P(-1, 60)), P(10, 50));
        let mut d = Document {
            crop: r,
            ..Document::default()
        };
        d.crop = r.resize(4, P(50, 90));
        d.record(Change::Crop(r));
        d.history(false);
        assert_eq!(d.crop, r);
        assert!(!mark(Move).hit(P(30, 30)));
    }
    #[test]
    fn resize() {
        let a = Area::new(P(50, 80), P(10, 20));
        assert_eq!(a.resize(0, P(80, 90)), Area::xy(49, 79, 1, 1));
        assert_eq!(
            a.constrain(P(-25, 50), Area::xy(0, 0, 100, 100)),
            P(-10, 20)
        )
    }
}

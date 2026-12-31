use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

pub const fn pt(x: f64, y: f64) -> Pt {
    Pt { x, y }
}

impl Add for Pt {
    type Output = Pt;
    fn add(self, o: Pt) -> Pt {
        pt(self.x + o.x, self.y + o.y)
    }
}
impl Sub for Pt {
    type Output = Pt;
    fn sub(self, o: Pt) -> Pt {
        pt(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f64> for Pt {
    type Output = Pt;
    fn mul(self, k: f64) -> Pt {
        pt(self.x * k, self.y * k)
    }
}

impl Pt {
    /// Точка на одиничному колі.
    pub fn polar(angle: f64) -> Pt {
        pt(angle.cos(), angle.sin())
    }
    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }
    pub fn dist(self, o: Pt) -> f64 {
        (self - o).len()
    }
    pub fn dot(self, o: Pt) -> f64 {
        self.x * o.x + self.y * o.y
    }
    pub fn angle(self) -> f64 {
        self.y.atan2(self.x)
    }
    /// Відстань до відрізка.
    pub fn dist_to_segment(self, a: Pt, b: Pt) -> f64 {
        let d = b - a;
        let l2 = d.dot(d);
        let t = if l2 > 0.0 { ((self - a).dot(d) / l2).clamp(0.0, 1.0) } else { 0.0 };
        self.dist(a + d * t)
    }
}

/// x' = a·x + c·y + e,  y' = b·x + d·y + f
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Affine {
    pub const IDENTITY: Affine = Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };

    pub fn translate(p: Pt) -> Affine {
        Affine { e: p.x, f: p.y, ..Affine::IDENTITY }
    }
    pub fn scale(x: f64, y: f64) -> Affine {
        Affine { a: x, d: y, ..Affine::IDENTITY }
    }
    pub fn rotate(angle: f64) -> Affine {
        let (s, c) = angle.sin_cos();
        Affine { a: c, b: s, c: -s, d: c, e: 0.0, f: 0.0 }
    }
    pub fn apply(&self, p: Pt) -> Pt {
        self.apply_vec(p) + pt(self.e, self.f)
    }
    /// Без зсуву: для напрямків.
    pub fn apply_vec(&self, v: Pt) -> Pt {
        pt(self.a * v.x + self.c * v.y, self.b * v.x + self.d * v.y)
    }
    pub fn det(&self) -> f64 {
        self.a * self.d - self.b * self.c
    }
    /// Масштаб, якщо перетворення зберігає форму (поворот, дзеркало, однаковий масштаб); інакше None.
    pub fn uniform_scale(&self) -> Option<f64> {
        let (u, v) = (pt(self.a, self.b), pt(self.c, self.d));
        let k = u.len().max(v.len());
        ((u.len() - v.len()).abs() <= 1e-9 * k && u.dot(v).abs() <= 1e-9 * k * k && k > 0.0).then(|| self.det().abs().sqrt())
    }
}

/// `m * n`: спершу n, потім m.
impl Mul for Affine {
    type Output = Affine;
    fn mul(self, n: Affine) -> Affine {
        let (u, v, t) = (self.apply_vec(pt(n.a, n.b)), self.apply_vec(pt(n.c, n.d)), self.apply(pt(n.e, n.f)));
        Affine { a: u.x, b: u.y, c: v.x, d: v.y, e: t.x, f: t.y }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Pt,
    pub max: Pt,
}

impl Bounds {
    pub fn of(points: impl IntoIterator<Item = Pt>) -> Option<Bounds> {
        points.into_iter().fold(None, |b, p| Some(b.map_or(Bounds { min: p, max: p }, |b: Bounds| b.with(p))))
    }
    pub fn with(self, p: Pt) -> Bounds {
        Bounds { min: pt(self.min.x.min(p.x), self.min.y.min(p.y)), max: pt(self.max.x.max(p.x), self.max.y.max(p.y)) }
    }
    pub fn union(self, o: Bounds) -> Bounds {
        self.with(o.min).with(o.max)
    }
    pub fn width(&self) -> f64 {
        self.max.x - self.min.x
    }
    pub fn height(&self) -> f64 {
        self.max.y - self.min.y
    }
    pub fn center(&self) -> Pt {
        (self.min + self.max) * 0.5
    }
    pub fn contains(&self, p: Pt, margin: f64) -> bool {
        p.x >= self.min.x - margin && p.x <= self.max.x + margin && p.y >= self.min.y - margin && p.y <= self.max.y + margin
    }
}

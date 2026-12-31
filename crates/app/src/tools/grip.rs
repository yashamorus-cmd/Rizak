//! Правка вибраного мишкою: переміщення, ручки розміру й повороту.
use super::{Snap, every15};
use crate::text::{num, size};
use rizak_core::{Affine, Bounds, Document, Edited, Pt, move_by, pt, rotate, scale};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Grip {
    /// Some — точка об'єкта, за яку взялися: саме вона прилипає.
    Move(Option<Pt>),
    /// Сторона чи кут рамки: −1, 0 або 1 по кожній осі.
    Size(i8, i8),
    Turn,
}

/// За що вхопилися: ручка, де натиснули, габарит вибраного.
#[derive(Clone, Copy, Debug)]
pub struct Grab {
    pub grip: Grip,
    pub from: Pt,
    pub bounds: Bounds,
}

/// Що зробити з вибраним, коли відпустять.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Change {
    Move(Pt),
    Size { kx: f64, ky: f64, at: Pt },
    Turn { angle: f64, at: Pt },
}

/// Тягнучи ручку крізь протилежний край, фігуру віддзеркалюємо, але не сплющуємо в нуль, мм.
const LEAST: f64 = 1e-3;

/// Точка на стороні s габариту.
fn side(b: &Bounds, s: (i8, i8)) -> Pt {
    let at = |s: i8, min: f64, max: f64| if s == 0 { (min + max) * 0.5 } else { [min, max][usize::from(s > 0)] };
    pt(at(s.0, b.min.x, b.max.x), at(s.1, b.min.y, b.max.y))
}

impl Grab {
    /// snap — прилипання точки, node — округлення зсуву до сітки. Друге значення — позначка прилипання.
    pub fn change(&self, to: Pt, shift: bool, snap: impl Fn(Pt) -> (Pt, Option<Snap>), node: impl Fn(Pt) -> Pt) -> (Change, Option<(Pt, Snap)>) {
        let moved = to - self.from;
        let b = &self.bounds;
        match self.grip {
            Grip::Move(None) => {
                let by = node(moved);
                (Change::Move(if shift { every15(pt(0.0, 0.0), by) } else { by }), None)
            }
            Grip::Move(Some(p)) => {
                let (q, mark) = snap(p + moved);
                let by = if shift { every15(p, q) - p } else { q - p };
                (Change::Move(by), mark.map(|m| (q, m)).filter(|_| p + by == q))
            }
            Grip::Size(x, y) => {
                let (p, at) = (side(b, (x, y)), side(b, (-x, -y)));
                let (q, mark) = snap(p + moved);
                // на ручці сторони друга координата ні на що не впливає
                let mark = mark.map(|m| (q, m)).filter(|_| x != 0 && y != 0 && !shift);
                let ratio = |s: i8, now: f64, to: f64| if s == 0 || now.abs() < LEAST { 1.0 } else { (to.abs().max(LEAST) / now.abs()).copysign(to * now) };
                let (kx, ky) = (ratio(x, p.x - at.x, q.x - at.x), ratio(y, p.y - at.y, q.y - at.y));
                if !shift {
                    return (Change::Size { kx, ky, at }, mark);
                }
                let k = if x == 0 || y != 0 && b.width() < LEAST {
                    ky.abs()
                } else if y == 0 || b.height() < LEAST {
                    kx.abs()
                } else {
                    kx.abs().max(ky.abs())
                };
                (Change::Size { kx: k.copysign(kx), ky: k.copysign(ky), at }, None)
            }
            Grip::Turn => {
                let at = b.center();
                let deg = ((to - at).angle() - (self.from - at).angle()).to_degrees();
                let deg = if shift { (deg / 15.0).round() * 15.0 } else { deg };
                // найкоротшим шляхом: від −180° до 180°
                (Change::Turn { angle: (deg - (deg / 360.0).round() * 360.0).to_radians(), at }, None)
            }
        }
    }
}

impl Change {
    pub fn affine(&self) -> Affine {
        let about = |m: Affine, at: Pt| Affine::translate(at) * m * Affine::translate(at * -1.0);
        match *self {
            Change::Move(by) => Affine::translate(by),
            Change::Size { kx, ky, at } => about(Affine::scale(kx, ky), at),
            Change::Turn { angle, at } => about(Affine::rotate(angle), at),
        }
    }
    pub fn apply(&self, doc: &Document, sel: &[usize]) -> Result<Edited, String> {
        match *self {
            Change::Move(by) => move_by(doc, sel, by),
            Change::Size { kx, ky, at } => scale(doc, sel, kx, ky, at),
            Change::Turn { angle, at } => rotate(doc, sel, angle, at),
        }
    }
    pub fn label(&self, b: &Bounds) -> String {
        match *self {
            Change::Move(by) => format!("ΔX {}   ΔY {}", num(by.x), num(by.y)),
            Change::Size { kx, ky, .. } => size(b.width() * kx.abs(), b.height() * ky.abs()),
            Change::Turn { angle, .. } => format!("{}°", num(angle.to_degrees())),
        }
    }
}

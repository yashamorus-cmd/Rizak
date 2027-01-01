//! Готові фігури понад прості: сектор і сегмент кола, паз, спіраль, лінія від руки, крива з вузлів, шестерня.
//! Усе, що складається з прямих і дуг, — контур із точними дугами; плавні лінії — криві Безьє.
use crate::nodes::{bezier_spline, bulge_through};
use crate::{Pt, Shape, Spline, Vertex, pt};
use std::f64::consts::{PI, TAU};

/// Більше точок фігура не отримує.
const MAX_POINTS: usize = 1_000_000;

fn checked(s: Shape) -> Option<Shape> {
    s.is_finite().then_some(s)
}

fn sane(values: &[f64]) -> bool {
    values.iter().all(|v| v.abs() < 1e9)
}

/// Вершини дуги кола частинами не більше пів кола; остання — без вигину.
fn arc_vertices(c: Pt, r: f64, start: f64, sweep: f64) -> Vec<Vertex> {
    let n = (sweep.abs() / PI).ceil().max(1.0) as usize;
    let step = sweep / n as f64;
    (0..=n).map(|i| Vertex { p: c + Pt::polar(start + step * i as f64) * r, bulge: if i < n { (step / 4.0).tan() } else { 0.0 } }).collect()
}

/// Вузол кривої для пера: точка й дві ручки (куди крива входить і куди виходить). Ручка, що збігається з точкою, дає гострий кут.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurveNode {
    pub p: Pt,
    pub before: Pt,
    pub after: Pt,
}

impl CurveNode {
    /// Гострий вузол без ручок.
    pub fn corner(p: Pt) -> CurveNode {
        CurveNode { p, before: p, after: p }
    }
    /// Плавний вузол: ручки симетричні, after задано.
    pub fn smooth(p: Pt, after: Pt) -> CurveNode {
        CurveNode { p, before: p + (p - after), after }
    }
}

impl Shape {
    /// Сектор кола («шматок пирога»): дуга й два радіуси. Повний оберт — коло.
    pub fn sector(c: Pt, r: f64, start: f64, sweep: f64) -> Option<Shape> {
        if !(sane(&[c.x, c.y, r, start, sweep]) && r > 0.0 && sweep.abs() > 1e-9) {
            return None;
        }
        if sweep.abs() >= TAU - 1e-9 {
            return checked(Shape::Circle { c, r });
        }
        let mut v = vec![Vertex { p: c, bulge: 0.0 }];
        v.extend(arc_vertices(c, r, start, sweep));
        checked(Shape::Path { v, closed: true })
    }

    /// Сегмент кола: дуга, замкнена хордою. Повний оберт — коло.
    pub fn segment(c: Pt, r: f64, start: f64, sweep: f64) -> Option<Shape> {
        if !(sane(&[c.x, c.y, r, start, sweep]) && r > 0.0 && sweep.abs() > 1e-9) {
            return None;
        }
        if sweep.abs() >= TAU - 1e-9 {
            return checked(Shape::Circle { c, r });
        }
        checked(Shape::Path { v: arc_vertices(c, r, start, sweep), closed: true })
    }

    /// Паз: дві паралельні прямі з пів колами на кінцях. a і b — центри пів кіл, width — ширина паза.
    pub fn slot(a: Pt, b: Pt, width: f64) -> Option<Shape> {
        let (r, len) = (width * 0.5, a.dist(b));
        if !(sane(&[a.x, a.y, b.x, b.y, width]) && r > 0.0) {
            return None;
        }
        if len < 1e-9 {
            return checked(Shape::Circle { c: a, r });
        }
        let d = (b - a) * (1.0 / len);
        let side = pt(-d.y, d.x) * r;
        let v = [(a - side, 0.0), (b - side, 1.0), (b + side, 0.0), (a + side, 1.0)];
        checked(Shape::Path { v: v.iter().map(|&(p, bulge)| Vertex { p, bulge }).collect(), closed: true })
    }

    /// Спіраль Архімеда: від радіуса r0 до r1 за turns обертів (від'ємні — за годинниковою), починаючи з кута start.
    pub fn spiral(c: Pt, r0: f64, r1: f64, turns: f64, start: f64) -> Option<Shape> {
        if !(sane(&[c.x, c.y, r0, r1, start]) && r0 >= 0.0 && r1 >= 0.0 && r0.max(r1) > 0.0 && turns.abs() > 1e-6 && turns.abs() <= 1000.0) {
            return None;
        }
        let total = turns * TAU;
        let n = (total.abs() / (PI / 32.0)).ceil().max(1.0) as usize;
        let (step, grow) = (total / n as f64, (r1 - r0) / total);
        let at = |t: f64| c + Pt::polar(start + t) * (r0 + grow * t);
        // похідна за кутом: уздовж радіуса — зростання, упоперек — сам радіус
        let slope = |t: f64| Pt::polar(start + t) * grow + Pt::polar(start + t + PI / 2.0) * (r0 + grow * t);
        // довжина ручки, за якої крива Безьє найближча до дуги кола (а не просто третина кроку: та дає похибку в сотні разів більшу)
        let arm = 4.0 / 3.0 * (step / 4.0).tan();
        let mut ctrl = vec![at(0.0)];
        for i in 0..n {
            let (a, b) = (step * i as f64, step * (i + 1) as f64);
            ctrl.extend([at(a) + slope(a) * arm, at(b) - slope(b) * arm, at(b)]);
        }
        bezier_spline(ctrl)
    }

    /// Лінія, проведена від руки: зайві точки прибираються з відхиленням не більше tol; smooth — плавна крива через решту.
    pub fn freehand(points: &[Pt], tol: f64, smooth: bool) -> Option<Shape> {
        if points.len() > MAX_POINTS || !(0.0..1e6).contains(&tol) || points.iter().any(|p| !sane(&[p.x, p.y])) {
            return None;
        }
        let mut p: Vec<Pt> = Vec::with_capacity(points.len());
        points.iter().for_each(|&q| {
            if p.last().is_none_or(|l| l.dist(q) > 1e-9) {
                p.push(q);
            }
        });
        if p.len() < 2 {
            return None;
        }
        // спрощення Дугласа — Пекера без рекурсії
        let (mut keep, mut stack) = (vec![false; p.len()], vec![(0, p.len() - 1)]);
        (keep[0], keep[p.len() - 1]) = (true, true);
        while let Some((a, b)) = stack.pop() {
            let far = (a + 1..b).map(|i| (p[i].dist_to_segment(p[a], p[b]), i)).max_by(|x, y| x.0.total_cmp(&y.0));
            if let Some((d, i)) = far.filter(|(d, _)| *d > tol) {
                let _ = d;
                keep[i] = true;
                stack.extend([(a, i), (i, b)]);
            }
        }
        let p: Vec<Pt> = p.into_iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| p).collect();
        match (p.len(), smooth) {
            (2, _) => checked(Shape::Line { a: p[0], b: p[1] }),
            (_, true) => Spline::through(&p, None, None).map(Shape::Spline).and_then(checked),
            _ => checked(Shape::Path { v: p.into_iter().map(|p| Vertex { p, bulge: 0.0 }).collect(), closed: false }),
        }
    }

    /// Крива з вузлів, як малює перо. Без жодної ручки — звичайна ламана.
    pub fn curve(nodes: &[CurveNode], closed: bool) -> Option<Shape> {
        let n = nodes.len();
        if !(2..=MAX_POINTS).contains(&n) || closed && n < 3 && nodes.iter().all(|k| k.before == k.p && k.after == k.p) {
            return None;
        }
        if nodes.iter().all(|k| k.before == k.p && k.after == k.p) {
            let v: Vec<Vertex> = nodes.iter().map(|k| Vertex { p: k.p, bulge: 0.0 }).collect();
            return checked(if n == 2 { Shape::Line { a: v[0].p, b: v[1].p } } else { Shape::Path { v, closed } });
        }
        let mut ctrl = vec![nodes[0].p];
        for i in 0..if closed { n } else { n - 1 } {
            let (a, b) = (&nodes[i], &nodes[(i + 1) % n]);
            ctrl.extend([a.after, b.before, b.p]);
        }
        bezier_spline(ctrl)
    }

    /// Шестерня з евольвентним зубом: модуль (мм), кількість зубів, кут профілю в градусах (звичайно 20).
    /// Ділильний діаметр — module × teeth; висота головки зуба — модуль, ніжки — 1,25 модуля.
    pub fn gear(c: Pt, module: f64, teeth: usize, pressure_deg: f64) -> Option<Shape> {
        if !(sane(&[c.x, c.y, module]) && module > 1e-6 && (4..=2000).contains(&teeth) && (5.0..=35.0).contains(&pressure_deg)) {
            return None;
        }
        let (z, alpha) = (teeth as f64, pressure_deg.to_radians());
        let pitch = module * z * 0.5;
        let (base, tip, root) = (pitch * alpha.cos(), pitch + module, pitch - 1.25 * module);
        if root <= 0.0 {
            return None;
        }
        // евольвента: точка за кутом розгортання t лежить на радіусі base·√(1+t²) під кутом t − atan t
        let roll = |r: f64| ((r / base).powi(2) - 1.0).max(0.0).sqrt();
        let (from, to) = (roll(root.max(base)), roll(tip));
        // пів товщини зуба на ділильному колі — чверть кроку; звідси кут початку евольвенти відносно осі зуба
        let half = PI / (2.0 * z) + alpha.tan() - alpha;
        let flank = |t: f64| (base * (1.0 + t * t).sqrt(), half - (t - t.atan()));
        if flank(to).1 <= 1e-6 {
            return None; // зуб загострюється раніше, ніж досягає вершини
        }
        // дуга через три точки евольвенти відходить від неї приблизно на 0,01 · base · крок³: крок беремо під 0,00002 мм
        let steps = (((to - from) / (2e-5 / (0.0105 * base)).cbrt()).ceil() as usize).clamp(4, 64);
        let part = |u: f64| from + (to - from) * u;
        let mut v: Vec<Vertex> = Vec::with_capacity(teeth * (2 * steps + 6));
        for k in 0..teeth {
            let axis = TAU * k as f64 / z;
            let at = |(r, a): (f64, f64), side: f64| c + Pt::polar(axis + side * a) * r;
            // side −1 — бік, з якого зуб починається (менший кут), +1 — протилежний
            let rise: Vec<Pt> = (0..=steps).map(|i| at(flank(part(i as f64 / steps as f64)), -1.0)).collect();
            let fall: Vec<Pt> = rise.iter().rev().map(|p| mirror_about(*p, c, axis)).collect();
            let through = |a: Pt, b: Pt, t: f64, side: f64| bulge_through(a, at(flank(t), side), b).unwrap_or(0.0);
            // западина перед зубом: від кінця попереднього зуба дугою по колу западин
            let foot = (c + Pt::polar(axis - flank(from).1) * root, c + Pt::polar(axis + flank(from).1) * root);
            let gap = TAU / z - 2.0 * flank(from).1;
            if root < base {
                v.push(Vertex { p: foot.0, bulge: 0.0 });
            }
            for i in 0..steps {
                let t = part((i as f64 + 0.5) / steps as f64);
                v.push(Vertex { p: rise[i], bulge: through(rise[i], rise[i + 1], t, -1.0) });
            }
            // вершина зуба — дуга кола вершин
            v.push(Vertex { p: rise[steps], bulge: (flank(to).1 * 0.5).tan() });
            for i in 0..steps {
                let t = part(1.0 - (i as f64 + 0.5) / steps as f64);
                v.push(Vertex { p: fall[i], bulge: through(fall[i], fall[i + 1], t, 1.0) });
            }
            let last = if root < base { foot.1 } else { fall[steps] };
            if root < base {
                v.push(Vertex { p: fall[steps], bulge: 0.0 });
            }
            v.push(Vertex { p: last, bulge: (gap * 0.25).tan() });
            // остання вершина зуба збігається з початком дуги западини: прибрати повтор
            let n = v.len();
            if n >= 2 && v[n - 2].p.dist(v[n - 1].p) < 1e-12 {
                v.remove(n - 2);
            }
        }
        checked(Shape::Path { v, closed: true })
    }
}

/// Відбиття точки відносно променя з c під кутом axis.
fn mirror_about(p: Pt, c: Pt, axis: f64) -> Pt {
    let (d, w) = (Pt::polar(axis), p - c);
    c + d * (2.0 * w.dot(d)) - w
}

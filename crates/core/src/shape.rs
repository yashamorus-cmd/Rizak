use crate::{Affine, Bounds, Pt, Spline, pt};
use std::f64::consts::{FRAC_PI_4, PI, TAU};

/// Вершина ламаної. bulge — тангенс чверті кута дуги до наступної вершини (0 — пряма, + проти годинникової).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub p: Pt,
    pub bulge: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Line {
        a: Pt,
        b: Pt,
    },
    /// Кут у радіанах; sweep зі знаком, + проти годинникової.
    Arc {
        c: Pt,
        r: f64,
        start: f64,
        sweep: f64,
    },
    Circle {
        c: Pt,
        r: f64,
    },
    /// p(t) = c + u·cos t + v·sin t. u і v не мусять бути перпендикулярні, тому будь-яке перетворення точне.
    Ellipse {
        c: Pt,
        u: Pt,
        v: Pt,
        start: f64,
        sweep: f64,
    },
    Path {
        v: Vec<Vertex>,
        closed: bool,
    },
    Spline(Spline),
}

/// Дуга між двома точками за bulge: (центр, радіус, початковий кут, sweep).
fn bulge_arc(a: Pt, b: Pt, bulge: f64) -> (Pt, f64, f64, f64) {
    let d = b - a;
    let k = (1.0 - bulge * bulge) / (4.0 * bulge);
    let c = (a + b) * 0.5 + pt(-d.y, d.x) * k;
    (c, a.dist(c), (a - c).angle(), 4.0 * bulge.atan())
}

/// Найбільше точок у ламаній однієї фігури: інакше файл на 2 МБ із дугами величезного радіуса займає гігабайти.
const MAX_POINTS: f64 = 4e6;

fn arc_steps(tol: f64, r: f64, sweep: f64) -> f64 {
    let step = (2.0 * (1.0 - (tol / r).min(1.0)).acos()).clamp(1e-3, FRAC_PI_4);
    (sweep.abs() / step).ceil().clamp(1.0, MAX_POINTS)
}

fn arc_points(n: f64, start: f64, sweep: f64, at: impl Fn(f64) -> Pt, out: &mut Vec<Pt>) {
    let n = n as usize;
    out.extend((1..=n).map(|i| at(start + sweep * i as f64 / n as f64)));
}

/// Чи проходить дуга через кут a.
fn covers(start: f64, sweep: f64, a: f64) -> bool {
    let d = if sweep >= 0.0 { a - start } else { start - a };
    d.rem_euclid(TAU) <= sweep.abs()
}

/// Крайні точки c + u·cos t + v·sin t на проміжку дуги.
fn ellipse_bounds(c: Pt, u: Pt, v: Pt, start: f64, sweep: f64) -> Bounds {
    let at = |t: f64| c + u * t.cos() + v * t.sin();
    let (tx, ty) = (v.x.atan2(u.x), v.y.atan2(u.y));
    let extremes = [tx, tx + PI, ty, ty + PI].into_iter().filter(|&t| covers(start, sweep, t));
    let ends = Bounds { min: at(start), max: at(start) }.with(at(start + sweep));
    extremes.fold(ends, |b, t| b.with(at(t)))
}

impl Shape {
    fn segments(v: &[Vertex], closed: bool) -> impl Iterator<Item = (Pt, Pt, f64)> + '_ {
        let n = v.len();
        (0..if closed { n } else { n.saturating_sub(1) }).map(move |i| (v[i].p, v[(i + 1) % n].p, v[i].bulge))
    }

    pub fn is_finite(&self) -> bool {
        let turn = |start: &f64, sweep: &f64| start.abs() < 1e12 && sweep.abs() < 1e12;
        let ok = |p: &Pt| p.x.abs() < 1e12 && p.y.abs() < 1e12;
        match self {
            Shape::Line { a, b } => ok(a) && ok(b),
            Shape::Arc { c, r, start, sweep } => ok(c) && *r > 0.0 && *r < 1e12 && turn(start, sweep),
            Shape::Circle { c, r } => ok(c) && *r > 0.0 && *r < 1e12,
            Shape::Ellipse { c, u, v, start, sweep } => ok(c) && ok(u) && ok(v) && u.len().max(v.len()) > 0.0 && turn(start, sweep),
            Shape::Path { v, closed } => {
                v.len() > 1 && v.iter().all(|v| ok(&v.p) && v.bulge.abs() < 1e9) && Self::segments(v, *closed).all(|(p, q, bulge)| bulge.abs() * p.dist(q) < 4e12)
            }
            Shape::Spline(s) => s.ctrl().iter().all(ok),
        }
    }

    pub fn is_closed(&self) -> bool {
        match self {
            Shape::Circle { .. } => true,
            Shape::Path { closed, .. } => *closed,
            Shape::Ellipse { sweep, .. } => sweep.abs() >= TAU - 1e-9,
            _ => self.ends().is_some_and(|(a, b)| a.dist(b) < 1e-9) && !matches!(self, Shape::Line { .. }),
        }
    }

    /// Кінці незамкненої фігури.
    pub fn ends(&self) -> Option<(Pt, Pt)> {
        match self {
            Shape::Line { a, b } => Some((*a, *b)),
            Shape::Arc { c, r, start, sweep } => Some((*c + Pt::polar(*start) * *r, *c + Pt::polar(start + sweep) * *r)),
            Shape::Circle { .. } => None,
            Shape::Ellipse { c, u, v, start, sweep } => {
                let at = |t: f64| *c + *u * t.cos() + *v * t.sin();
                (sweep.abs() < TAU - 1e-9).then(|| (at(*start), at(start + sweep)))
            }
            Shape::Path { v, closed } => (!closed && v.len() > 1).then(|| (v[0].p, v[v.len() - 1].p)),
            Shape::Spline(s) => Some(s.ends()),
        }
    }

    pub fn bounds(&self) -> Option<Bounds> {
        let arc = |c, r: f64, start, sweep| ellipse_bounds(c, pt(r, 0.0), pt(0.0, r), start, sweep);
        match self {
            Shape::Line { a, b } => Bounds::of([*a, *b]),
            Shape::Arc { c, r, start, sweep } => Some(arc(*c, *r, *start, *sweep)),
            Shape::Circle { c, r } => Some(arc(*c, *r, 0.0, TAU)),
            Shape::Ellipse { c, u, v, start, sweep } => Some(ellipse_bounds(*c, *u, *v, *start, *sweep)),
            Shape::Path { v, closed } => Self::segments(v, *closed).fold(Bounds::of(v.iter().map(|v| v.p)), |b, (p, q, bulge)| {
                if bulge.abs() < 1e-12 || p.dist(q) < 1e-12 {
                    return b;
                }
                let (c, r, s, w) = bulge_arc(p, q, bulge);
                b.map(|b| b.union(arc(c, r, s, w)))
            }),
            Shape::Spline(s) => Bounds::of(s.flatten(1e-3)),
        }
    }

    /// Ламана з відхиленням не більше tol — для показу й перевірок, не для збереження.
    pub fn flatten(&self, tol: f64) -> Vec<Pt> {
        let mut out = Vec::new();
        match self {
            Shape::Line { a, b } => out.extend([*a, *b]),
            Shape::Arc { c, r, start, sweep } => {
                out.push(*c + Pt::polar(*start) * *r);
                arc_points(arc_steps(tol, *r, *sweep), *start, *sweep, |t| *c + Pt::polar(t) * *r, &mut out);
            }
            Shape::Circle { c, r } => return Shape::Arc { c: *c, r: *r, start: 0.0, sweep: TAU }.flatten(tol),
            Shape::Ellipse { c, u, v, start, sweep } => {
                let at = |t: f64| *c + *u * t.cos() + *v * t.sin();
                out.push(at(*start));
                arc_points(arc_steps(tol, u.len().hypot(v.len()), *sweep), *start, *sweep, at, &mut out);
            }
            Shape::Path { v, closed } => {
                out.extend(v.first().map(|v| v.p));
                let arcs = Self::segments(v, *closed).filter(|(p, q, bulge)| bulge.abs() >= 1e-12 && p.dist(*q) >= 1e-12);
                let total: f64 = arcs.map(|(p, q, bulge)| bulge_arc(p, q, bulge)).map(|(_, r, _, w)| arc_steps(tol, r, w)).sum();
                let less = (MAX_POINTS / total).min(1.0);
                for (p, q, bulge) in Self::segments(v, *closed) {
                    if bulge.abs() < 1e-12 || p.dist(q) < 1e-12 {
                        out.push(q);
                    } else {
                        let (c, r, s, w) = bulge_arc(p, q, bulge);
                        arc_points((arc_steps(tol, r, w) * less).ceil(), s, w, |t| c + Pt::polar(t) * r, &mut out);
                        *out.last_mut().unwrap() = q; // точно у вершину, без похибки синуса
                    }
                }
            }
            Shape::Spline(s) => return s.flatten(tol),
        }
        out
    }

    pub fn length(&self) -> f64 {
        match self {
            Shape::Line { a, b } => a.dist(*b),
            Shape::Arc { r, sweep, .. } => r * sweep.abs(),
            Shape::Circle { r, .. } => TAU * r,
            Shape::Path { v, closed } => Self::segments(v, *closed)
                .map(|(p, q, bulge)| {
                    if bulge.abs() < 1e-12 || p.dist(q) < 1e-12 {
                        return p.dist(q);
                    }
                    let (_, r, _, w) = bulge_arc(p, q, bulge);
                    r * w.abs()
                })
                .sum(),
            _ => self.flatten(1e-4).windows(2).map(|w| w[0].dist(w[1])).sum(),
        }
    }

    /// Прямі та дуги, з яких складається фігура; для еліпсів і кривих — порожньо.
    pub fn edges(&self) -> Vec<Shape> {
        match self {
            Shape::Line { .. } | Shape::Arc { .. } => vec![self.clone()],
            Shape::Circle { c, r } => vec![Shape::Arc { c: *c, r: *r, start: 0.0, sweep: TAU }],
            Shape::Path { v, closed } => Self::segments(v, *closed)
                .filter(|(p, q, _)| p.dist(*q) >= 1e-9)
                .map(|(a, b, bulge)| {
                    if bulge.abs() < 1e-12 {
                        return Shape::Line { a, b };
                    }
                    let (c, r, start, sweep) = bulge_arc(a, b, bulge);
                    Shape::Arc { c, r, start, sweep }
                })
                .collect(),
            _ => vec![],
        }
    }

    /// Перетворення без втрати точності. Дуги за різного масштабу осей стають еліпсами, тому фігур може бути кілька.
    pub fn transform(&self, m: &Affine) -> Vec<Shape> {
        let (k, flip) = (m.uniform_scale(), if m.det() < 0.0 { -1.0 } else { 1.0 });
        let turn = |angle: f64| m.apply_vec(Pt::polar(angle)).angle();
        let as_ellipse = |c: Pt, r: f64, start, sweep| Shape::Ellipse { c: m.apply(c), u: m.apply_vec(pt(r, 0.0)), v: m.apply_vec(pt(0.0, r)), start, sweep };
        vec![match self {
            Shape::Line { a, b } => Shape::Line { a: m.apply(*a), b: m.apply(*b) },
            Shape::Arc { c, r, start, sweep } => match k {
                Some(k) => Shape::Arc { c: m.apply(*c), r: r * k, start: turn(*start), sweep: sweep * flip },
                None => as_ellipse(*c, *r, *start, *sweep),
            },
            Shape::Circle { c, r } => match k {
                Some(k) => Shape::Circle { c: m.apply(*c), r: r * k },
                None => as_ellipse(*c, *r, 0.0, TAU),
            },
            Shape::Ellipse { c, u, v, start, sweep } => Shape::Ellipse { c: m.apply(*c), u: m.apply_vec(*u), v: m.apply_vec(*v), start: *start, sweep: *sweep },
            Shape::Path { v, closed } if k.is_some() || v.iter().all(|v| v.bulge == 0.0) => {
                Shape::Path { v: v.iter().map(|v| Vertex { p: m.apply(v.p), bulge: v.bulge * flip }).collect(), closed: *closed }
            }
            Shape::Path { v, closed } => {
                return Self::segments(v, *closed)
                    .map(|(p, q, bulge)| {
                        if bulge.abs() < 1e-12 || p.dist(q) < 1e-12 {
                            return Shape::Line { a: m.apply(p), b: m.apply(q) };
                        }
                        let (c, r, s, w) = bulge_arc(p, q, bulge);
                        as_ellipse(c, r, s, w)
                    })
                    .collect();
            }
            Shape::Spline(s) => Shape::Spline(s.map(|p| m.apply(p))),
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, SQRT_2};

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }
    fn size(s: &Shape) -> (f64, f64) {
        let b = s.bounds().unwrap();
        (b.width(), b.height())
    }
    fn rounded() -> Shape {
        let k = (PI / 8.0).tan();
        let v = [(10., 0., 0.), (90., 0., k), (100., 10., 0.), (100., 40., k), (90., 50., 0.), (10., 50., k), (0., 40., 0.), (0., 10., k)];
        Shape::Path { v: v.iter().map(|&(x, y, bulge)| Vertex { p: pt(x, y), bulge }).collect(), closed: true }
    }

    #[test]
    fn arc_bounds_beyond_half_turn() {
        // від 0° проти годинникової на 270°: зліва, згори й знизу — повний радіус
        let b = Shape::Arc { c: pt(5.0, 5.0), r: 2.0, start: 0.0, sweep: 1.5 * PI }.bounds().unwrap();
        near(b.min.x, 3.0);
        near(b.max.x, 7.0);
        near(b.min.y, 3.0);
        near(b.max.y, 7.0);
        let q = Shape::Arc { c: pt(0.0, 0.0), r: 1.0, start: FRAC_PI_2, sweep: -FRAC_PI_4 }.bounds().unwrap();
        near(q.min.x, 0.0);
        near(q.max.x, SQRT_2 / 2.0);
        near(q.min.y, SQRT_2 / 2.0);
    }

    #[test]
    fn path_with_arcs() {
        let p = rounded();
        let (w, h) = size(&p);
        near(w, 100.0);
        near(h, 50.0);
        near(p.length(), 80.0 * 2.0 + 30.0 * 2.0 + TAU * 10.0);
        // велика дуга (понад пів кола) виходить за вершини
        let big = Shape::Path { v: vec![Vertex { p: pt(0.0, 0.0), bulge: (3.0 * PI / 8.0).tan() }, Vertex { p: pt(1.0, 0.0), bulge: 0.0 }], closed: false };
        near(size(&big).0, SQRT_2);
    }

    #[test]
    fn mirror_and_rotate_keep_arcs() {
        let m = Affine::rotate(0.7) * Affine::scale(-2.0, 2.0) * Affine::translate(pt(3.0, 1.0));
        for s in [rounded(), Shape::Arc { c: pt(1.0, 2.0), r: 3.0, start: 0.3, sweep: 4.0 }] {
            let t = s.transform(&m);
            assert_eq!(t.len(), 1);
            assert!(!matches!(t[0], Shape::Ellipse { .. }));
            near(t[0].length(), s.length() * 2.0);
            let (a, b) = (s.flatten(0.01), t[0].flatten(0.02));
            assert_eq!(a.len(), b.len());
            for (p, q) in a.iter().zip(&b) {
                assert!(m.apply(*p).dist(*q) < 1e-9);
            }
        }
    }

    #[test]
    fn uneven_scale_makes_exact_ellipse() {
        let t = Shape::Circle { c: pt(1.0, 1.0), r: 2.0 }.transform(&(Affine::rotate(0.5) * Affine::scale(3.0, 1.0)));
        let Shape::Ellipse { u, v, .. } = &t[0] else { panic!() };
        near(u.len(), 6.0);
        near(v.len(), 2.0);
        let parts = rounded().transform(&Affine::scale(2.0, 1.0));
        assert_eq!(parts.len(), 8);
        let b = parts.iter().filter_map(Shape::bounds).reduce(Bounds::union).unwrap();
        near(b.width(), 200.0);
        near(b.height(), 50.0);
    }

    #[test]
    fn flatten_respects_tolerance() {
        for tol in [0.1, 0.01, 0.001] {
            let r = 12.5;
            let p = Shape::Circle { c: pt(0.0, 0.0), r }.flatten(tol);
            for w in p.windows(2) {
                let sag = r - ((w[0] + w[1]) * 0.5).len();
                assert!(sag <= tol * 1.0001, "{sag} > {tol}");
            }
        }
    }

    #[test]
    fn spline_circle_and_interpolation() {
        // чверть кола як раціональна крива другого степеня
        let s = Spline::new(2, vec![0., 0., 0., 1., 1., 1.], vec![pt(1., 0.), pt(1., 1.), pt(0., 1.)], vec![1.0, SQRT_2 / 2.0, 1.0]).unwrap();
        assert!(s.flatten(1e-4).iter().all(|p| (p.len() - 1.0).abs() < 1e-9));
        assert!((Shape::Spline(s).length() - FRAC_PI_2).abs() < 1e-3);
        let q = [pt(0., 0.), pt(10., 20.), pt(30., 5.), pt(40., 5.)];
        let f = Spline::through(&q, None, None).unwrap().flatten(1e-3);
        assert!(q.iter().all(|q| f.iter().any(|p| p.dist(*q) < 1e-9)));
        // зіпсовані дані — відмова, а не паніка
        assert!(Spline::new(3, vec![0.0; 3], vec![pt(0., 0.); 4], vec![]).is_none());
        assert!(Spline::new(1, vec![0., 0., 0., 0.], vec![pt(0., 0.); 2], vec![]).is_none());
        assert!(Spline::through(&[pt(1., 1.), pt(1., 1.)], None, None).is_none());
    }
}

//! Правка вузлів: точки, за які фігуру можна тягнути, і дії над вершинами контуру.
//! Номер вузла — його місце у списку `nodes`. Дуги лишаються дугами, криві — кривими.
use crate::edit::edit;
use crate::{Document, Edited, Object, Pt, Shape, Spline, Vertex, pt, tr};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    /// Кінець незамкненої фігури.
    End,
    /// Вершина контуру або вузол кривої, через який вона проходить.
    Vertex,
    /// Середина відрізка чи дуги: тягнути — вигнути.
    Mid,
    Center,
    /// Точка на колі: тягнути — змінити радіус.
    Radius,
    /// Кінець півосі еліпса.
    Axis,
    /// Керівна точка кривої, що лежить поза нею.
    Handle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub p: Pt,
    pub kind: NodeKind,
}

/// Місце на контурі, найближче до точки: номер відрізка, частка вздовж нього (0..1), сама точка й відстань.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub seg: usize,
    pub t: f64,
    pub p: Pt,
    pub dist: f64,
}

/// Менша відстань вважається нульовою, мм.
const ZERO: f64 = 1e-9;

fn node(p: Pt, kind: NodeKind) -> Node {
    Node { p, kind }
}

pub(crate) fn cross(a: Pt, b: Pt) -> f64 {
    a.x * b.y - a.y * b.x
}

/// Дуга між двома точками за bulge: (центр, радіус, початковий кут, sweep).
fn bulge_arc(a: Pt, b: Pt, bulge: f64) -> (Pt, f64, f64, f64) {
    let d = b - a;
    let c = (a + b) * 0.5 + pt(-d.y, d.x) * ((1.0 - bulge * bulge) / (4.0 * bulge));
    (c, a.dist(c), (a - c).angle(), 4.0 * bulge.atan())
}

fn straight(bulge: f64) -> bool {
    bulge.abs() < 1e-12
}

/// Середина відрізка або дуги.
fn mid_of(a: Pt, b: Pt, bulge: f64) -> Pt {
    let d = b - a;
    (a + b) * 0.5 + pt(d.y, -d.x) * (bulge * 0.5)
}

/// bulge дуги від a до b через m. None — точка лежить на продовженні хорди, такої дуги немає.
pub(crate) fn bulge_through(a: Pt, m: Pt, b: Pt) -> Option<f64> {
    let (u, v, chord) = (a - m, b - m, b - a);
    if chord.len() < ZERO || u.len() < ZERO || v.len() < ZERO {
        return None;
    }
    let angle = cross(u, v).atan2(u.dot(v)).abs();
    if angle < 1e-6 {
        return None;
    }
    if PI - angle < 1e-12 {
        return Some(0.0);
    }
    let bulge = ((PI - angle) * 0.5).tan();
    Some(if cross(chord, m - a) < 0.0 { bulge } else { -bulge })
}

fn segments(n: usize, closed: bool) -> usize {
    if closed { n } else { n.saturating_sub(1) }
}

/// Контур із відрізка, дуги, кола чи контуру; для еліпсів і кривих — None.
pub(crate) fn path_of(s: &Shape) -> Option<(Vec<Vertex>, bool)> {
    match s.to_path()? {
        Shape::Path { v, closed } if v.len() > 1 => Some((v, closed)),
        _ => None,
    }
}

/// Контур назад у фігуру: два кінці без вигину — відрізок.
pub(crate) fn shape_of(v: Vec<Vertex>, closed: bool) -> Option<Shape> {
    let s = match (&v[..], closed) {
        ([a, b], false) if straight(a.bulge) => Shape::Line { a: a.p, b: b.p },
        _ if v.len() < 2 => return None,
        _ => Shape::Path { v, closed },
    };
    s.is_finite().then_some(s)
}

/// Крива, складена з кубічних кривих Безьє встик: вузли — кожна третя керівна точка.
fn is_bezier(s: &Spline) -> bool {
    let (k, n) = (s.knots(), s.ctrl().len());
    let same = |a: usize, b: usize| k[a..=b].windows(2).all(|w| w[0] == w[1]);
    s.degree() == 3
        && n >= 4
        && (n - 1).is_multiple_of(3)
        && s.weights().windows(2).all(|w| w[0] == w[1])
        && same(0, 3)
        && same(n, n + 3)
        && (1..(n - 1) / 3).all(|i| same(3 * i + 1, 3 * i + 3) && k[3 * i] < k[3 * i + 1])
}

/// Крива Безьє встик із керівних точок (3n + 1 штук).
pub(crate) fn bezier_spline(ctrl: Vec<Pt>) -> Option<Shape> {
    if ctrl.len() < 4 || !(ctrl.len() - 1).is_multiple_of(3) {
        return None;
    }
    let n = (ctrl.len() - 1) / 3;
    let mut knots = vec![0.0; 4];
    (1..n).for_each(|i| knots.extend([i as f64; 3]));
    knots.extend([n as f64; 4]);
    Spline::new(3, knots, ctrl, vec![]).map(Shape::Spline).filter(Shape::is_finite)
}

fn spline_closed(c: &[Pt]) -> bool {
    c.len() > 4 && c[0].dist(c[c.len() - 1]) < ZERO
}

/// Кут точки p в осях еліпса: p = c + u·cos t + v·sin t.
fn ellipse_angle(c: Pt, u: Pt, v: Pt, p: Pt) -> Option<f64> {
    let (w, det) = (p - c, cross(u, v));
    (det.abs() > 1e-300 && w.len() > ZERO).then(|| (cross(u, w) / det).atan2(cross(w, v) / det))
}

/// Новий початок і sweep дуги, коли один її кінець (end: 0 — початок, 1 — кінець) переїхав на кут t.
fn slide(start: f64, sweep: f64, end: usize, t: f64) -> Option<(f64, f64)> {
    let (from, to) = if end == 0 { (t, start + sweep) } else { (start, t) };
    let turn = if sweep >= 0.0 { (to - from).rem_euclid(TAU) } else { -(from - to).rem_euclid(TAU) };
    (turn.abs() > 1e-9).then_some((from, turn))
}

/// Точки, за які фігуру можна тягнути.
pub fn nodes(s: &Shape) -> Vec<Node> {
    use NodeKind::*;
    match s {
        Shape::Line { a, b } => vec![node(*a, End), node(*b, End), node((*a + *b) * 0.5, Mid)],
        Shape::Arc { c, r, start, sweep } => {
            let at = |t: f64| *c + Pt::polar(t) * *r;
            vec![node(at(*start), End), node(at(start + sweep), End), node(at(start + sweep * 0.5), Mid), node(*c, Center)]
        }
        Shape::Circle { c, r } => std::iter::once(node(*c, Center)).chain((0..4).map(|i| node(*c + Pt::polar(FRAC_PI_2 * i as f64) * *r, Radius))).collect(),
        Shape::Ellipse { c, u, v, start, sweep } => {
            let at = |t: f64| *c + *u * t.cos() + *v * t.sin();
            let mut out = vec![node(*c, Center), node(*c + *u, Axis), node(*c + *v, Axis)];
            if sweep.abs() < TAU - 1e-9 {
                out.extend([node(at(*start), End), node(at(start + sweep), End)]);
            }
            out
        }
        Shape::Path { v, closed } => {
            let n = v.len();
            let ends = |i: usize| if !closed && (i == 0 || i + 1 == n) { End } else { Vertex };
            let mids = (0..segments(n, *closed)).map(|i| node(mid_of(v[i].p, v[(i + 1) % n].p, v[i].bulge), Mid));
            v.iter().enumerate().map(|(i, v)| node(v.p, ends(i))).chain(mids).collect()
        }
        Shape::Spline(sp) => {
            let (c, bezier) = (sp.ctrl(), is_bezier(sp));
            let closed = spline_closed(c);
            let kind = |i: usize| match (i == 0 || i + 1 == c.len(), bezier) {
                (true, _) if !closed => End,
                (_, true) if i % 3 == 0 => Vertex,
                (true, _) => Vertex,
                _ => Handle,
            };
            c.iter().enumerate().map(|(i, &p)| node(p, kind(i))).collect()
        }
    }
}

/// Фігура, у якої вузол i переїхав у точку to. None — такого вузла немає або фігура виходить неможливою.
pub fn move_node(s: &Shape, i: usize, to: Pt) -> Option<Shape> {
    let out = match s {
        Shape::Line { a, b } => match i {
            0 => Shape::Line { a: to, b: *b },
            1 => Shape::Line { a: *a, b: to },
            2 => match bulge_through(*a, to, *b)? {
                bulge if straight(bulge) => s.clone(),
                bulge => Shape::Path { v: vec![Vertex { p: *a, bulge }, Vertex { p: *b, bulge: 0.0 }], closed: false },
            },
            _ => return None,
        },
        Shape::Arc { c, r, start, sweep } => match i {
            0 | 1 => {
                let (start, sweep) = slide(*start, *sweep, i, ((to - *c).len() > ZERO).then(|| (to - *c).angle())?)?;
                Shape::Arc { c: *c, r: *r, start, sweep }
            }
            2 => {
                let at = |t: f64| *c + Pt::polar(t) * *r;
                Shape::arc3(at(*start), to, at(start + sweep))?
            }
            3 => Shape::Arc { c: to, r: *r, start: *start, sweep: *sweep },
            _ => return None,
        },
        Shape::Circle { c, r } => match i {
            0 => Shape::Circle { c: to, r: *r },
            1..=4 => Shape::Circle { c: *c, r: c.dist(to) },
            _ => return None,
        },
        Shape::Ellipse { c, u, v, start, sweep } => {
            // перпендикулярні півосі такими й лишаються: друга повертається разом із першою
            let square = u.dot(*v).abs() <= 1e-9 * u.len() * v.len();
            let side = if cross(*u, *v) < 0.0 { -1.0 } else { 1.0 };
            let axis = to - *c;
            let turned = |len: f64, k: f64| pt(-axis.y, axis.x) * (k * len / axis.len());
            match i {
                0 => Shape::Ellipse { c: to, u: *u, v: *v, start: *start, sweep: *sweep },
                1 | 2 if axis.len() < ZERO => return None,
                1 => Shape::Ellipse { c: *c, u: axis, v: if square { turned(v.len(), side) } else { *v }, start: *start, sweep: *sweep },
                2 => Shape::Ellipse { c: *c, u: if square { turned(u.len(), -side) } else { *u }, v: axis, start: *start, sweep: *sweep },
                3 | 4 if sweep.abs() < TAU - 1e-9 => {
                    let (start, sweep) = slide(*start, *sweep, i - 3, ellipse_angle(*c, *u, *v, to)?)?;
                    Shape::Ellipse { c: *c, u: *u, v: *v, start, sweep }
                }
                _ => return None,
            }
        }
        Shape::Path { v, closed } => {
            let (n, mut v) = (v.len(), v.clone());
            if i < n {
                v[i].p = to;
            } else {
                let j = i - n;
                if j >= segments(n, *closed) {
                    return None;
                }
                v[j].bulge = bulge_through(v[j].p, to, v[(j + 1) % n].p)?;
            }
            Shape::Path { v, closed: *closed }
        }
        Shape::Spline(sp) => {
            let mut c = sp.ctrl().to_vec();
            let n = c.len();
            let by = to - *c.get(i)?;
            let mut ids = vec![i];
            if is_bezier(sp) && i % 3 == 0 {
                // вузол тягне за собою обидві свої керівні точки
                ids.extend([i.wrapping_sub(1), i + 1]);
                if spline_closed(&c) && (i == 0 || i + 1 == n) {
                    ids.extend([0, 1, n - 2, n - 1]);
                }
            } else if spline_closed(&c) && (i == 0 || i + 1 == n) {
                ids.extend([0, n - 1]);
            }
            ids.sort_unstable();
            ids.dedup();
            ids.into_iter().filter(|&k| k < n).for_each(|k| c[k] = c[k] + by);
            Shape::Spline(Spline::new(sp.degree(), sp.knots().to_vec(), c, sp.weights().to_vec())?)
        }
    };
    out.is_finite().then_some(out)
}

/// Зсуває кілька вузлів разом. Вершини контуру й точки кривої рухаються всі одразу; в інших фігурах — по черзі.
pub fn move_nodes(s: &Shape, ids: &[usize], by: Pt) -> Option<Shape> {
    let mut ids: Vec<usize> = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let out = match s {
        Shape::Path { v, closed } => {
            let mut v = v.clone();
            // середина зсувається разом зі своїми кінцями, окремо її рухати не треба
            let n = v.len();
            ids.iter().filter(|&&i| i < n).for_each(|&i| v[i].p = v[i].p + by);
            Shape::Path { v, closed: *closed }
        }
        Shape::Line { a, b } => {
            let on = |i: usize| if ids.contains(&i) { by } else { pt(0.0, 0.0) };
            Shape::Line { a: *a + on(0), b: *b + on(1) }
        }
        _ => {
            let all = nodes(s);
            // зі зсувом першого вузла номери решти не міняються, але їхні місця — так, тому беремо місця наперед
            return ids.iter().try_fold(s.clone(), |s, &i| move_node(&s, i, all.get(i)?.p + by));
        }
    };
    out.is_finite().then_some(out)
}

/// Найближче до точки місце на контурі (відрізку, дузі, колі) або на кривій Безьє.
pub fn nearest(s: &Shape, p: Pt) -> Option<Hit> {
    let better = |best: Option<Hit>, h: Hit| if best.is_none_or(|b| h.dist < b.dist) { Some(h) } else { best };
    if let Shape::Spline(sp) = s {
        if !is_bezier(sp) {
            return None;
        }
        let c = sp.ctrl();
        return (0..(c.len() - 1) / 3).fold(None, |best, seg| {
            let at = |t: f64| split(&c[3 * seg..3 * seg + 4], t)[3];
            let (mut lo, mut hi) = (0.0, 1.0);
            // грубий пошук і уточнення поділом проміжку
            let rough = (0..=32).map(|i| i as f64 / 32.0).min_by(|a, b| at(*a).dist(p).total_cmp(&at(*b).dist(p))).unwrap_or(0.0);
            (lo, hi) = (f64::max(lo, rough - 1.0 / 32.0), f64::min(hi, rough + 1.0 / 32.0));
            for _ in 0..40 {
                let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                if at(a).dist(p) < at(b).dist(p) { hi = b } else { lo = a }
            }
            // вузол на кінці відрізка має знаходитися точно, а не з похибкою пошуку
            let t = [(lo + hi) * 0.5, 0.0, 1.0].into_iter().min_by(|a, b| at(*a).dist(p).total_cmp(&at(*b).dist(p))).unwrap_or(0.0);
            better(best, Hit { seg, t, p: at(t), dist: at(t).dist(p) })
        });
    }
    let (v, closed) = path_of(s)?;
    let n = v.len();
    (0..segments(n, closed)).fold(None, |best, seg| {
        let (a, b, bulge) = (v[seg].p, v[(seg + 1) % n].p, v[seg].bulge);
        let (t, q) = if straight(bulge) || a.dist(b) < ZERO {
            let d = b - a;
            let t = if d.dot(d) > 0.0 { ((p - a).dot(d) / d.dot(d)).clamp(0.0, 1.0) } else { 0.0 };
            (t, a + d * t)
        } else {
            let (c, r, start, sweep) = bulge_arc(a, b, bulge);
            let turn = if sweep >= 0.0 { ((p - c).angle() - start).rem_euclid(TAU) } else { -(start - (p - c).angle()).rem_euclid(TAU) };
            // поза дугою — ближчий із кінців
            let t = if turn.abs() <= sweep.abs() {
                turn / sweep
            } else if p.dist(a) <= p.dist(b) {
                0.0
            } else {
                1.0
            };
            (t, c + Pt::polar(start + sweep * t) * r)
        };
        better(best, Hit { seg, t, p: q, dist: p.dist(q) })
    })
}

/// Кубічна крива Безьє, поділена в точці t: сім керівних точок двох половин.
fn split(b: &[Pt], t: f64) -> [Pt; 7] {
    let mix = |p: Pt, q: Pt| p + (q - p) * t;
    let (ab, bc, cd) = (mix(b[0], b[1]), mix(b[1], b[2]), mix(b[2], b[3]));
    let (abc, bcd) = (mix(ab, bc), mix(bc, cd));
    [b[0], ab, abc, mix(abc, bcd), bcd, cd, b[3]]
}

/// Новий вузол на відрізку seg у частці t (0..1); форма не змінюється.
pub fn insert_node(s: &Shape, seg: usize, t: f64) -> Option<Shape> {
    if !(t > 0.0 && t < 1.0) {
        return None;
    }
    if let Shape::Spline(sp) = s {
        let c = sp.ctrl();
        if !is_bezier(sp) || 3 * seg + 3 >= c.len() {
            return None;
        }
        let mut out = c[..3 * seg].to_vec();
        out.extend(split(&c[3 * seg..3 * seg + 4], t));
        out.extend_from_slice(&c[3 * seg + 4..]);
        return bezier_spline(out);
    }
    let (mut v, closed) = path_of(s)?;
    if seg >= segments(v.len(), closed) {
        return None;
    }
    insert_vertex(&mut v, seg, t);
    shape_of(v, closed)
}

/// Додає вершину на відрізку seg у частці t; повертає її номер. Форма контуру не змінюється.
pub(crate) fn insert_vertex(v: &mut Vec<Vertex>, seg: usize, t: f64) -> usize {
    let n = v.len();
    let (a, b, bulge) = (v[seg].p, v[(seg + 1) % n].p, v[seg].bulge);
    let (p, first, second) = if straight(bulge) || a.dist(b) < ZERO {
        (a + (b - a) * t, 0.0, 0.0)
    } else {
        let (c, r, start, sweep) = bulge_arc(a, b, bulge);
        (c + Pt::polar(start + sweep * t) * r, (sweep * t / 4.0).tan(), (sweep * (1.0 - t) / 4.0).tan())
    };
    v[seg].bulge = first;
    v.insert(seg + 1, Vertex { p, bulge: second });
    seg + 1
}

/// Прибирає вузол: сусіди з'єднуються прямою. Порожній список — від фігури нічого не лишилося.
pub fn delete_node(s: &Shape, i: usize) -> Option<Vec<Shape>> {
    if let Shape::Spline(sp) = s {
        let mut c = sp.ctrl().to_vec();
        let n = c.len();
        if !is_bezier(sp) || i >= n || i % 3 != 0 || spline_closed(&c) && (i == 0 || i + 1 == n) {
            return None;
        }
        let from = if i == 0 {
            0
        } else if i + 1 == n {
            n - 3
        } else {
            i - 1
        };
        c.drain(from..from + 3);
        return Some(bezier_spline(c).into_iter().collect());
    }
    let (mut v, mut closed) = path_of(s)?;
    let n = v.len();
    if i >= n {
        return None;
    }
    v.remove(i);
    if closed || i > 0 {
        let before = (i + n - 2) % (n - 1).max(1);
        v.get_mut(before).into_iter().for_each(|v| v.bulge = 0.0);
    }
    if !closed {
        v.last_mut().into_iter().for_each(|v| v.bulge = 0.0);
    }
    if closed && v.len() == 2 && v.iter().all(|v| straight(v.bulge)) {
        closed = false;
    }
    Some(if v.len() < 2 || v.len() == 2 && !closed && v[0].p.dist(v[1].p) < ZERO { vec![] } else { shape_of(v, closed).into_iter().collect() })
}

/// Розриває контур у вузлі: замкнений стає незамкненим із кінцями в цьому вузлі, незамкнений ділиться на два.
pub fn break_node(s: &Shape, i: usize) -> Option<Vec<Shape>> {
    let (mut v, closed) = path_of(s)?;
    let n = v.len();
    if i >= n {
        return None;
    }
    if closed {
        v.rotate_left(i);
        v.push(Vertex { p: v[0].p, bulge: 0.0 });
        return Some(shape_of(v, false).into_iter().collect());
    }
    if i == 0 || i + 1 == n {
        return None;
    }
    let mut first = v[..=i].to_vec();
    first[i].bulge = 0.0;
    Some([first, v[i..].to_vec()].into_iter().filter_map(|v| shape_of(v, false)).collect())
}

/// Замкнений контур, що починається з вузла i: звідси верстат почне різати.
pub fn set_start(s: &Shape, i: usize) -> Option<Shape> {
    let (mut v, closed) = path_of(s)?;
    if !closed || i >= v.len() {
        return None;
    }
    v.rotate_left(i);
    shape_of(v, true)
}

/// Замикає контур. Кінці, що збігаються, зливаються в одну вершину; інакше між ними лягає пряма.
pub fn close_path(s: &Shape) -> Option<Shape> {
    let (mut v, closed) = path_of(s)?;
    if closed || v.len() < 2 {
        return None;
    }
    if v[0].p.dist(v[v.len() - 1].p) < ZERO {
        v.pop();
    }
    (v.len() > 2 || v.len() == 2 && v.iter().any(|v| !straight(v.bulge))).then(|| shape_of(v, true)).flatten()
}

/// Робить відрізок seg прямим.
pub fn straighten(s: &Shape, seg: usize) -> Option<Shape> {
    let (mut v, closed) = path_of(s)?;
    if seg >= segments(v.len(), closed) {
        return None;
    }
    v[seg].bulge = 0.0;
    shape_of(v, closed)
}

/// Кут у вершині i між двома прямими: напрямки до і після, довжини сторін, кут повороту.
fn corner(v: &[Vertex], closed: bool, i: usize) -> Option<(Pt, Pt, f64, f64, f64)> {
    let n = v.len();
    if i >= n || !closed && (i == 0 || i + 1 == n) || n < 3 {
        return None;
    }
    let (before, after) = ((i + n - 1) % n, (i + 1) % n);
    if !straight(v[before].bulge) || !straight(v[i].bulge) {
        return None;
    }
    let (a, b) = (v[i].p - v[before].p, v[after].p - v[i].p);
    let (la, lb) = (a.len(), b.len());
    if la < ZERO || lb < ZERO {
        return None;
    }
    let (a, b) = (a * (1.0 / la), b * (1.0 / lb));
    let turn = cross(a, b).atan2(a.dot(b));
    (turn.abs() > 1e-9 && turn.abs() < PI - 1e-9).then_some((a, b, la, lb, turn))
}

/// Зрізає кут у вершині i на відстань cut від неї вздовж кожної сторони; bulge — вигин зрізу.
fn cut_corner(v: &mut Vec<Vertex>, closed: bool, i: usize, cut: impl Fn(f64) -> f64, bulge: impl Fn(f64) -> f64) -> bool {
    let Some((a, b, la, lb, turn)) = corner(v, closed, i) else { return false };
    let d = cut(turn);
    if !(d > ZERO && d <= la + ZERO && d <= lb + ZERO) {
        return false;
    }
    let p = v[i].p;
    v[i] = Vertex { p: p - a * d, bulge: bulge(turn) };
    v.insert(i + 1, Vertex { p: p + b * d, bulge: 0.0 });
    true
}

fn tidy(v: Vec<Vertex>, closed: bool) -> Option<Shape> {
    // зріз на всю сторону лишає дві однакові вершини поспіль: лишаємо другу, з її вигином
    let n = v.len();
    let twin = |i: usize| (closed || i + 1 < n) && v[i].p.dist(v[(i + 1) % n].p) < ZERO;
    shape_of((0..n).filter(|&i| !twin(i)).map(|i| v[i]).collect(), closed)
}

/// Фігура зі зрізаними кутами (None — жодного не зрізано), скільки кутів зрізано і скільки їх було між прямими.
fn corners(s: &Shape, at: Option<usize>, cut: impl Fn(f64) -> f64, bulge: impl Fn(f64) -> f64) -> (Option<Shape>, usize, usize) {
    let Some((mut v, closed)) = path_of(s) else { return (None, 0, 0) };
    let (mut done, mut all) = (0, 0);
    // з кінця, щоб нові вершини не зсували номери ще не оброблених
    for i in (0..v.len()).rev().filter(|i| at.is_none_or(|a| a == *i)) {
        all += usize::from(corner(&v, closed, i).is_some());
        done += usize::from(cut_corner(&mut v, closed, i, &cut, &bulge));
    }
    ((done > 0).then(|| tidy(v, closed)).flatten(), done, all)
}

fn rounded(s: &Shape, at: Option<usize>, r: f64) -> (Option<Shape>, usize, usize) {
    if r > 0.0 && r < 1e9 { corners(s, at, |turn| r * (turn.abs() * 0.5).tan(), |turn| (turn * 0.25).tan()) } else { (None, 0, 0) }
}

fn beveled(s: &Shape, at: Option<usize>, d: f64) -> (Option<Shape>, usize, usize) {
    if d > 0.0 && d < 1e9 { corners(s, at, |_| d, |_| 0.0) } else { (None, 0, 0) }
}

/// Скруглює кут між двома прямими у вершині i дугою радіуса r. None — кут не між прямими або сторони закороткі.
pub fn fillet(s: &Shape, i: usize, r: f64) -> Option<Shape> {
    rounded(s, Some(i), r).0
}

/// Скруглює всі кути між прямими, де сторін вистачає.
pub fn fillet_all(s: &Shape, r: f64) -> Option<Shape> {
    rounded(s, None, r).0
}

/// Зрізає кут у вершині i фаскою: по d від вершини вздовж кожної сторони.
pub fn chamfer(s: &Shape, i: usize, d: f64) -> Option<Shape> {
    beveled(s, Some(i), d).0
}

/// Фаска на всіх кутах між прямими, де сторін вистачає.
pub fn chamfer_all(s: &Shape, d: f64) -> Option<Shape> {
    beveled(s, None, d).0
}

/// Скруглює радіусом size (або зрізає фаскою по size, якщо chamfer) усі кути між прямими у вибраних контурах.
/// Разом із документом повертає, скільки кутів змінено і скільки пропущено, бо сторони для такого розміру закороткі.
pub fn round_corners(doc: &Document, sel: &[usize], size: f64, chamfer: bool) -> Result<(Edited, usize, usize), String> {
    if !(size > 0.0 && size < 1e9) {
        return Err(tr("Розмір кута має бути більший за нуль").into());
    }
    let (mut done, mut skipped) = (0, 0);
    let edited = edit(doc, sel, |_, s| {
        let (made, cut, all) = if chamfer { beveled(s, None, size) } else { rounded(s, None, size) };
        let cut = if made.is_some() { cut } else { 0 };
        done += cut;
        skipped += all - cut;
        vec![made.unwrap_or_else(|| s.clone())]
    })?;
    match (done, skipped) {
        (0, 0) => Err(tr("У вибраному немає кутів між прямими лініями").into()),
        (0, _) => Err(tr("Сторони закороткі для такого розміру: жодного кута не змінено").into()),
        _ => Ok((edited, done, skipped)),
    }
}

/// Замикає вибрані незамкнені контури й дуги; решта лишається. Помилка — замикати нічого.
pub fn close_paths(doc: &Document, sel: &[usize]) -> Result<Edited, String> {
    let mut done = 0;
    let edited = edit(doc, sel, |_, s| {
        let closed = close_path(s);
        done += usize::from(closed.is_some());
        vec![closed.unwrap_or_else(|| s.clone())]
    })?;
    if done == 0 { Err(tr("Серед вибраного немає незамкнених контурів").into()) } else { Ok(edited) }
}

/// Замінює об'єкт i на shapes (той самий шар і ті самі групи). Вибраними стають нові об'єкти.
pub fn replace(doc: &Document, i: usize, shapes: Vec<Shape>) -> Result<Edited, String> {
    let old = doc.objects.get(i).ok_or(tr("Немає такого об'єкта"))?;
    if shapes.iter().any(|s| !s.is_finite()) {
        return Err(tr("Результат виходить за межі креслення").into());
    }
    let mut out = Document { layers: doc.layers.clone(), objects: Vec::with_capacity(doc.objects.len() + shapes.len()) };
    out.objects.extend_from_slice(&doc.objects[..i]);
    let count = shapes.len();
    out.objects.extend(shapes.into_iter().map(|shape| Object { layer: old.layer, shape, groups: old.groups.clone() }));
    out.objects.extend_from_slice(&doc.objects[i + 1..]);
    Ok(Edited { doc: out, sel: (i..i + count).collect() })
}

/// Куди пересунути вибране в порядку об'єктів (це й порядок різання).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Front,
    Back,
    Up,
    Down,
}

/// Міняє порядок об'єктів: наперед (у кінець списку), назад, на крок уперед чи назад. Взаємний порядок вибраних зберігається.
pub fn reorder(doc: &Document, sel: &[usize], to: Order) -> Result<Edited, String> {
    let n = doc.objects.len();
    let mut on = vec![false; n];
    sel.iter().for_each(|&i| on.get_mut(i).into_iter().for_each(|on| *on = true));
    if !on.iter().any(|x| *x) {
        return Err(tr("Нічого не вибрано").into());
    }
    let mut order: Vec<usize> = (0..n).collect();
    match to {
        Order::Front => order.sort_by_key(|&i| on[i]),
        Order::Back => order.sort_by_key(|&i| !on[i]),
        Order::Up => (0..n.saturating_sub(1)).rev().for_each(|k| {
            if on[order[k]] && !on[order[k + 1]] {
                order.swap(k, k + 1);
            }
        }),
        Order::Down => (1..n).for_each(|k| {
            if on[order[k]] && !on[order[k - 1]] {
                order.swap(k, k - 1);
            }
        }),
    }
    let sel = order.iter().enumerate().filter(|(_, i)| on[**i]).map(|(k, _)| k).collect();
    Ok(Edited { doc: Document { layers: doc.layers.clone(), objects: order.iter().map(|&i| doc.objects[i].clone()).collect() }, sel })
}

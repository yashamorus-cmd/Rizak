//! Відступ від контуру, поправка на ширину різу й булеві операції.
//!
//! Самі відступи, перетини й обхід точки рахує cavalier_contours; накладання контурів — своє, бо cavalier
//! вміє булеві операції лише для двох простих контурів, без отворів.
use crate::contour::{Contour, Grid, JOINED, area, contours, duplicates, inside};
use crate::{Document, Object, Part, Parts, Pt, Shape, Vertex, pt, tf, tr};
use cavalier_contours::core::math::Vector2;
use cavalier_contours::polyline::*;
use cavalier_contours::static_aabb2d_index::{AABB, StaticAABB2DIndex, StaticAABB2DIndexBuilder};
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};
use std::panic::{AssertUnwindSafe, catch_unwind};

type Pl = Polyline<f64>;

/// Однакові точки для cavalier, мм.
const SAME: f64 = 1e-7;
/// Точки перетину, ближчі за це, — один вузол, мм.
const NODE: f64 = 1e-6;
/// Менша площа — вироджений контур, мм².
const FLAT: f64 = 1e-8;
const MAX_PASSES: usize = 10_000;

#[derive(Clone, Debug, PartialEq)]
pub struct OffsetOptions {
    /// Замкнені: + назовні, − всередину. Незамкнені: + ліворуч за напрямком лінії, − праворуч.
    pub distance: f64,
    /// Незамкнені — з обох боків.
    pub both: bool,
    pub passes: usize,
    /// Відстань між проходами; потрібна, коли їх більше одного.
    pub step: f64,
    /// Замкнені контури — одна фігура з отворами: усередину означає вглиб матеріалу, і проходи не перетинаються.
    /// Інакше кожен контур сам по собі.
    pub region: bool,
    /// Допуск, з яким еліпси й криві замінюються дугами.
    pub tol: f64,
}

impl Default for OffsetOptions {
    fn default() -> Self {
        OffsetOptions { distance: 1.0, both: false, passes: 1, step: 1.0, region: false, tol: 0.01 }
    }
}

/// Нові об'єкти та що сталося з вихідними контурами.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Derived {
    pub objects: Vec<Object>,
    /// Контури, де еліпс або криву замінено дугами в межах допуску.
    pub approximated: usize,
    /// Контури, від яких нічого не лишилося.
    pub vanished: usize,
    /// Контури, з якими нічого не зроблено: вироджені, а для булевих операцій — і незамкнені.
    pub skipped: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoolOp {
    Unite,
    Intersect,
    /// Перше без другого.
    Subtract,
    Exclude,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct KerfStats {
    /// Зсунуті контури, разом із наближеними.
    pub shifted: usize,
    /// З них ті, де еліпс або криву замінено дугами.
    pub approximated: usize,
    /// Отвори, менші за ширину різу: прибрано.
    pub vanished: usize,
    /// Незамкнені лінії поза деталями: лишилися як були.
    pub open: usize,
    /// Вироджені контури: лишилися як були.
    pub skipped: usize,
    /// Прибрані дублі зсунутих контурів — інакше різ пройшов би ще раз старим місцем.
    pub duplicates: usize,
}

fn check_distance(d: f64, what: &str) -> Result<(), String> {
    match d.abs() {
        a if !a.is_finite() => Err(tf!("{}: потрібне число", what)),
        a if a < 1e-3 => Err(tf!("{}: не може бути меншою за 0,001 мм", what)),
        a if a > 1e6 => Err(tf!("{}: завелика", what)),
        _ => Ok(()),
    }
}

fn check_tol(tol: f64) -> Result<(), String> {
    if (1e-4..=10.0).contains(&tol) { Ok(()) } else { Err(tr("Допуск наближення кривих має бути від 0,0001 до 10 мм").into()) }
}

fn check_layer(doc: &Document, layer: usize) -> Result<(), String> {
    if layer < doc.layers.len() { Ok(()) } else { Err(tf!("Немає шару з номером {}", layer)) }
}

/// Відступ від вибраних контурів новими об'єктами на шарі layer.
pub fn offset(doc: &Document, selection: &[usize], layer: usize, o: &OffsetOptions) -> Result<Derived, String> {
    check_distance(o.distance, tr("Відстань"))?;
    check_tol(o.tol)?;
    check_layer(doc, layer)?;
    if !(1..=MAX_PASSES).contains(&o.passes) {
        return Err(tf!("Кількість проходів — від 1 до {}", MAX_PASSES));
    }
    if o.passes > 1 {
        check_distance(o.step, tr("Крок між проходами"))?;
        check_distance(o.distance.abs() + o.step.abs() * o.passes as f64, tr("Відстань останнього проходу"))?;
    }
    let at = |i: usize| o.distance + (o.step.abs() * i as f64).copysign(o.distance);
    let mut out = Derived::default();
    let mut put = |pls: Vec<Pl>, origin: Pt| out.objects.extend(pls.iter().map(|p| Object { layer, shape: to_shape(p, origin), groups: vec![] }));
    let (mut approximated, mut vanished, mut skipped) = (0, 0, 0);
    let (closed, open): (Vec<_>, Vec<_>) = selected(doc, selection).into_iter().partition(|c| c.closed);
    for c in open {
        let (v, approx) = chain(doc, &c.parts, false, o.tol);
        let origin = v.first().map_or(pt(0.0, 0.0), |v| v.p);
        let p = clean(&v, origin, false);
        if p.vertex_count() < 2 {
            skipped += 1;
            continue;
        }
        let (mut made, mut failed) = (0, false);
        for d in (0..o.passes).map(at).flat_map(|d| [Some(d), o.both.then_some(-d)]).flatten() {
            match parallel(&p, d) {
                Some(pls) => {
                    made += pls.len();
                    put(pls, origin);
                }
                None => failed = true,
            }
        }
        skipped += failed as usize;
        vanished += (made == 0 && !failed) as usize;
        approximated += approx as usize;
    }
    let groups: Vec<Vec<Contour>> = if o.region { vec![closed] } else { closed.into_iter().map(|c| vec![c]).collect() };
    for g in groups.into_iter().filter(|g| !g.is_empty()) {
        let r = region(doc, &g, None, o.tol);
        approximated += r.approximated;
        skipped += r.skipped;
        if r.loops.is_empty() {
            continue;
        }
        let Some(loops) = r.merged() else {
            skipped += g.len() - r.skipped;
            continue;
        };
        for i in 0..o.passes {
            match grow(&loops, at(i)) {
                Some(pls) if pls.is_empty() => {
                    vanished += (i == 0) as usize;
                    break;
                }
                Some(pls) => put(pls, r.origin),
                None => {
                    skipped += 1;
                    break;
                }
            }
        }
    }
    (out.approximated, out.vanished, out.skipped) = (approximated, vanished, skipped);
    Ok(out)
}

/// Креслення для різу шириною width: деталі більші на пів ширини з кожного боку, отвори менші. Гравіювання без змін.
pub fn kerf(doc: &Document, parts: &Parts, width: f64, tol: f64) -> Result<(Document, KerfStats), String> {
    if width.is_nan() || width <= 0.0 {
        return Err(tr("Ширина різу має бути більшою за нуль").into());
    }
    check_distance(width / 2.0, tr("Половина ширини різу"))?;
    check_tol(tol)?;
    let mut stats = KerfStats::default();
    // що стає на місце об'єкта: None — він сам
    let mut instead: Vec<Option<Vec<Object>>> = vec![None; doc.objects.len()];
    let rings = |p: &Part| std::iter::once((p.outline.clone(), 1.0)).chain(p.holes.iter().map(|h| (h.clone(), -1.0))).collect::<Vec<_>>();
    for (ring, side) in parts.parts.iter().flat_map(rings) {
        if ring.iter().any(|&i| instead.get(i).is_none_or(Option::is_some)) {
            stats.skipped += 1;
            continue;
        }
        let Some(parts) = directed(doc, &ring) else {
            stats.open += 1;
            continue;
        };
        let r = region(doc, &[Contour { parts, closed: true }], None, tol);
        let grown = r.merged().filter(|l| !l.is_empty()).and_then(|l| grow(&l, side * width / 2.0));
        let Some(pls) = grown else {
            stats.skipped += 1;
            continue;
        };
        if pls.is_empty() {
            stats.vanished += 1;
        } else {
            stats.shifted += 1;
            stats.approximated += r.approximated;
        }
        let first = *ring.iter().min().unwrap();
        ring.iter().for_each(|&i| instead[i] = Some(vec![]));
        let layer = doc.objects[first].layer;
        // зміщений контур лишається у групі своєї деталі
        instead[first] = Some(pls.iter().map(|p| Object { layer, shape: to_shape(p, r.origin), groups: doc.objects[first].groups.clone() }).collect());
    }
    let (finite, ids) = extract(doc, 0..doc.objects.len());
    for (extra, original) in duplicates(&finite).into_iter().map(|(a, b)| (ids[a], ids[b])) {
        if instead[extra].is_none() && instead[original].is_some() {
            instead[extra] = Some(vec![]);
            stats.duplicates += 1;
        }
    }
    let loose: Vec<usize> = parts.loose.iter().copied().filter(|&i| instead.get(i).is_some_and(Option::is_none)).collect();
    stats.open += selected(doc, &loose).iter().filter(|c| !c.closed).count();
    let objects = doc.objects.iter().zip(instead).flat_map(|(o, new)| new.unwrap_or_else(|| vec![o.clone()])).collect();
    Ok((Document { layers: doc.layers.clone(), objects }, stats))
}

/// Булева операція між двома фігурами, кожна — з одного чи кількох замкнених контурів. Контур усередині іншого
/// контуру тієї самої фігури — отвір, контури, що перетинаються, — об'єднуються.
pub fn boolean(doc: &Document, a: &[usize], b: &[usize], op: BoolOp, layer: usize, tol: f64) -> Result<Derived, String> {
    check_tol(tol)?;
    check_layer(doc, layer)?;
    let mut skipped = 0;
    let mut closed = |sel| {
        let (closed, open): (Vec<_>, Vec<_>) = selected(doc, sel).into_iter().partition(|c| c.closed);
        skipped += open.len();
        closed
    };
    let (a, b) = (closed(a), closed(b));
    let a = region(doc, &a, None, tol);
    let b = region(doc, &b, (!a.loops.is_empty()).then_some(a.origin), tol);
    let origin = b.origin;
    let mut out = Derived { approximated: a.approximated + b.approximated, skipped: skipped + a.skipped + b.skipped, ..Derived::default() };
    let loops: Vec<Loop> = a.loops.into_iter().chain(b.loops.into_iter().map(|l| Loop { group: 1, ..l })).collect();
    let pls = overlay(&loops, true, |[a, b]| match op {
        BoolOp::Unite => a || b,
        BoolOp::Intersect => a && b,
        BoolOp::Subtract => a && !b,
        BoolOp::Exclude => a != b,
    });
    let pls = pls.ok_or(tr("Не вдалося скласти контури: їхні межі майже збігаються. Зсуньте один із них або виправте креслення"))?;
    out.objects = pls.iter().map(|p| Object { layer, shape: to_shape(p, origin), groups: vec![] }).collect();
    Ok(out)
}

/// Контури з вибраних об'єктів, без дублів, сміття й номерів поза межами.
fn selected(doc: &Document, selection: &[usize]) -> Vec<Contour> {
    let (part, ids) = extract(doc, selection.iter().copied());
    let mut skip = vec![false; ids.len()];
    duplicates(&part).into_iter().for_each(|(extra, _)| skip[extra] = true);
    let mut all = contours(&part, &skip);
    all.iter_mut().flat_map(|c| &mut c.parts).for_each(|p| p.0 = ids[p.0]);
    all
}

/// Окреме креслення з вибраних об'єктів (без зіпсованих) та їхні номери в doc.
fn extract(doc: &Document, selection: impl Iterator<Item = usize>) -> (Document, Vec<usize>) {
    let mut ids: Vec<usize> = selection.filter(|&i| doc.objects.get(i).is_some_and(|o| o.shape.is_finite())).collect();
    ids.sort_unstable();
    ids.dedup();
    (Document { layers: vec![], objects: ids.iter().map(|&i| doc.objects[i].clone()).collect() }, ids)
}

/// Напрямки об'єктів кільця, записаного в порядку обходу; None — кільце не сходиться.
fn directed(doc: &Document, ring: &[usize]) -> Option<Vec<(usize, bool)>> {
    let shape = |i: usize| Some(&doc.objects[i].shape).filter(|s| s.is_finite());
    if let [i] = *ring {
        let s = shape(i)?;
        return (s.is_closed() || s.ends().is_some_and(|(a, b)| a.dist(b) <= JOINED)).then(|| vec![(i, false)]);
    }
    let ends: Vec<(Pt, Pt)> = ring.iter().map(|&i| shape(i)?.ends()).collect::<Option<_>>()?;
    let near = |p: Pt, (a, b): (Pt, Pt)| p.dist(a).min(p.dist(b));
    let &(a, b) = ends.first()?;
    let back = near(a, ends[1]) < near(b, ends[1]);
    let (start, mut at) = if back { (b, a) } else { (a, b) };
    let mut out = vec![(ring[0], back)];
    for (&i, &(a, b)) in ring.iter().zip(&ends).skip(1) {
        let back = at.dist(b) < at.dist(a);
        if near(at, (a, b)) > JOINED {
            return None;
        }
        out.push((i, back));
        at = if back { a } else { b };
    }
    (at.dist(start) <= JOINED).then_some(out)
}

// ---- Контури Rizak ↔ полілінії cavalier ----

/// Центр дуги a→b.
fn center(a: Pt, b: Pt, bulge: f64) -> Pt {
    let d = b - a;
    (a + b) * 0.5 + pt(-d.y, d.x) * ((1.0 - bulge * bulge) / (4.0 * bulge))
}

fn middle(a: Pt, b: Pt, bulge: f64) -> Pt {
    let d = b - a;
    (a + b) * 0.5 + pt(d.y, -d.x) * (bulge * 0.5)
}

/// Фігура від початку до кінця дугами не більшими за півколо, остання вершина — кінець. true — наближено.
fn vertices(s: &Shape, tol: f64) -> (Vec<Vertex>, bool) {
    let vertex = |p, bulge| Vertex { p, bulge };
    let arc = |c: Pt, r: f64, start: f64, sweep: f64| {
        let sweep = sweep.clamp(-TAU, TAU);
        let n = (sweep.abs() / PI - 1e-9).ceil().max(1.0);
        let bulge = (sweep / n / 4.0).tan().clamp(-1.0, 1.0);
        (0..=n as usize).map(|i| vertex(c + Pt::polar(start + sweep * i as f64 / n) * r, bulge)).collect()
    };
    match s {
        Shape::Line { a, b } => (vec![vertex(*a, 0.0), vertex(*b, 0.0)], false),
        Shape::Arc { c, r, start, sweep } => (arc(*c, *r, *start, *sweep), false),
        Shape::Circle { c, r } => (arc(*c, *r, 0.0, TAU), false),
        Shape::Path { v, closed } => {
            let mut out = Vec::with_capacity(v.len() + 1);
            for w in v.windows(2).map(|w| (w[0], w[1].p)).chain(closed.then(|| (v[v.len() - 1], v[0].p))) {
                let (a, b) = w;
                if a.bulge.abs() > 1.0 {
                    let half = (a.bulge.atan() / 2.0).tan();
                    out.extend([vertex(a.p, half), vertex(middle(a.p, b, a.bulge), half)]);
                } else {
                    out.push(a);
                }
            }
            out.push(vertex(if *closed { v[0].p } else { v[v.len() - 1].p }, 0.0));
            (out, false)
        }
        Shape::Ellipse { .. } | Shape::Spline(_) => (fit_arcs(&s.flatten(tol * 0.1), tol * 0.8), true),
    }
}

/// Найдовші дуги й відрізки, від яких ламана відхиляється не більше ніж на tol.
fn fit_arcs(p: &[Pt], tol: f64) -> Vec<Vertex> {
    let fit = |i: usize, j: usize| -> Option<f64> {
        if j == i + 1 {
            return Some(0.0);
        }
        let (a, m, b) = (p[i], p[(i + j) / 2], p[j]);
        let (u, v) = (m - a, b - m);
        let turn = (u.x * v.y - u.y * v.x).atan2(u.dot(v));
        // половина дуги між хордами через середню точку; понад пів кола не беремо
        if a.dist(b) < 1e-9 || turn.abs() > 1.4 {
            return None;
        }
        let bulge = (turn / 2.0).tan();
        let straight = bulge.abs() < 1e-7;
        let (c, dir) = if straight { (a, b - a) } else { (center(a, b, bulge), pt(0.0, 0.0)) };
        let r = a.dist(c);
        let near = |q: Pt| if straight { q.dist_to_segment(a, b) <= tol } else { (q.dist(c) - r).abs() <= tol };
        // крива, що повертає назад, теж може лежати на дузі
        let forward = |q: Pt, step: Pt| if straight { step.dot(dir) > 0.0 } else { step.dot(pt(c.y - q.y, q.x - c.x)) * bulge > 0.0 };
        p[i..=j].windows(2).all(|w| near(w[1]) && near((w[0] + w[1]) * 0.5) && forward((w[0] + w[1]) * 0.5, w[1] - w[0])).then_some(bulge)
    };
    let (mut out, mut i) = (vec![], 0);
    while i + 1 < p.len() {
        // подвоюємо довжину, поки вдається, далі ділимо навпіл
        let (mut good, mut bulge, mut step) = (i + 1, 0.0, 1);
        let mut growing = true;
        while step > 0 {
            match (good + step < p.len()).then(|| fit(i, good + step)).flatten() {
                Some(b) => {
                    (good, bulge) = (good + step, b);
                    step = if growing { step * 2 } else { step / 2 };
                }
                None => (growing, step) = (false, step / 2),
            }
        }
        out.push(Vertex { p: p[i], bulge });
        i = good;
    }
    out.extend(p.last().map(|&p| Vertex { p, bulge: 0.0 }));
    out
}

/// Контур суцільним ланцюжком вершин; у замкненого остання вершина не повторює першу.
fn chain(doc: &Document, parts: &[(usize, bool)], closed: bool, tol: f64) -> (Vec<Vertex>, bool) {
    let (mut out, mut approx) = (Vec::<Vertex>::new(), false);
    for &(i, back) in parts {
        let (mut v, a) = vertices(&doc.objects[i].shape, tol);
        approx |= a;
        if back {
            v.reverse();
            for k in 1..v.len() {
                v[k - 1].bulge = -v[k].bulge;
            }
        }
        out.pop(); // стик: лишається початок наступного об'єкта, різниця не більша за JOINED
        out.extend(v);
    }
    if closed {
        out.pop();
    }
    (out, approx)
}

/// Полілінія відносно origin (далеко від нуля точність гірша) без повторів вершин.
fn clean(v: &[Vertex], origin: Pt, closed: bool) -> Pl {
    let vertices = v.iter().map(|v| PlineVertex::new(v.p.x - origin.x, v.p.y - origin.y, v.bulge));
    let p = Pl::from_iter(vertices, closed);
    p.remove_repeat_pos(SAME).unwrap_or(p)
}

fn point(v: PlineVertex<f64>) -> Pt {
    pt(v.x, v.y)
}

/// Назад у Rizak: шматки однієї дуги чи прямої знову стають цілими, повне коло — колом.
fn to_shape(p: &Pl, origin: Pt) -> Shape {
    let closed = p.is_closed();
    let v: Vec<Vertex> = p.iter_vertexes().map(|v| Vertex { p: point(v), bulge: v.bulge }).collect();
    let n = v.len();
    let at = |i: usize| v[i % n].p;
    let arcs: Vec<Option<(Pt, f64)>> = (0..n).map(|i| (v[i].bulge.abs() > 1e-12).then(|| center(at(i), at(i + 1), v[i].bulge)).map(|c| (c, c.dist(at(i))))).collect();
    // чи продовжує шматок i попередній
    let goes_on = |i: usize| {
        let h = (i + n - 1) % n;
        match (arcs[h], arcs[i]) {
            (Some((c, r)), Some((d, s))) => v[h].bulge * v[i].bulge > 0.0 && c.dist(d) <= SAME && (r - s).abs() <= SAME,
            (None, None) => (at(i) - at(h)).dot(at(i + 1) - at(i)) > 0.0 && at(i).dist_to_segment(at(h), at(i + 1)) <= 1e-9,
            _ => false,
        }
    };
    let pieces = if closed { n } else { n - 1 };
    let start = if closed { (0..n).find(|&i| !goes_on(i)) } else { Some(0) };
    let Some(start) = start else {
        let (c, r) = arcs[0].unwrap_or_default();
        return Shape::Circle { c: c + origin, r };
    };
    let mut out: Vec<(Pt, f64)> = vec![];
    for i in (start..start + pieces).map(|i| i % n) {
        let sweep = 4.0 * v[i].bulge.atan();
        match out.last_mut() {
            // майже повне коло однією дугою втратило б точність
            Some((_, whole)) if i != start && goes_on(i) && (*whole + sweep).abs() < 1.9 * PI => *whole += sweep,
            _ => out.push((at(i), sweep)),
        }
    }
    let mut v: Vec<Vertex> = out.into_iter().map(|(p, sweep)| Vertex { p: p + origin, bulge: (sweep / 4.0).tan() }).collect();
    if !closed {
        v.push(Vertex { p: at(n - 1) + origin, bulge: 0.0 });
    }
    Shape::Path { v, closed }
}

// ---- Фігури з контурів ----

/// Простий контур проти годинникової; sign −1 — отвір.
struct Loop {
    p: Pl,
    group: usize,
    sign: i32,
}

struct Region {
    loops: Vec<Loop>,
    origin: Pt,
    approximated: usize,
    skipped: usize,
}

impl Loop {
    fn new(mut p: Pl) -> Loop {
        let sign = if p.area() < 0.0 { -1 } else { 1 };
        if sign < 0 {
            p.invert_direction_mut();
        }
        Loop { p, group: 0, sign }
    }
}

impl Region {
    /// Контури, що не перетинаються: зовнішні проти годинникової, отвори за нею.
    fn merged(&self) -> Option<Vec<Pl>> {
        match &self.loops[..] {
            [one] => Some(vec![one.p.clone()]),
            all => overlay(all, true, |[a, _]| a),
        }
    }
}

fn region(doc: &Document, contours: &[Contour], origin: Option<Pt>, tol: f64) -> Region {
    let mut r = Region { loops: vec![], origin: origin.unwrap_or_default(), approximated: 0, skipped: 0 };
    for c in contours {
        let (v, approx) = chain(doc, &c.parts, true, tol);
        if let Some(v) = v.first().filter(|_| r.loops.is_empty() && origin.is_none()) {
            r.origin = v.p;
        }
        let p = clean(&v, r.origin, true);
        let loops = match p.vertex_count() {
            0 | 1 => vec![],
            // контур, що перетинає сам себе, — кілька простих, усередині через один
            _ if guard(|| p.scan_for_self_intersect()) != Some(false) => overlay(&[Loop { p, group: 0, sign: 1 }], false, |[a, _]| a).unwrap_or_default(),
            _ => vec![p],
        };
        let before = r.loops.len();
        r.loops.extend(loops.into_iter().filter(|p| p.area().abs() > FLAT).map(Loop::new));
        if r.loops.len() == before { r.skipped += 1 } else { r.approximated += approx as usize }
    }
    r.loops.iter_mut().for_each(|l| l.sign = 1);
    if r.loops.len() > 1 {
        let polys: Vec<Vec<Pt>> = r.loops.iter().map(|l| to_shape(&l.p, pt(0.0, 0.0)).flatten(0.005)).map(|p| p.iter().chain(p.first()).copied().collect()).collect();
        let areas: Vec<f64> = polys.iter().map(|p| area(p)).collect();
        let bounds: Vec<_> = polys.iter().filter_map(|p| crate::Bounds::of(p.iter().copied())).collect();
        let Some(index) = index(bounds.iter().map(|b| (b.min, b.max)), 0.01) else { return r };
        let holds = |j: usize, i: usize| {
            let on_edge = |p: Pt| polys[j].windows(2).any(|w| p.dist_to_segment(w[0], w[1]) <= 0.01);
            let around = areas[j] > areas[i] && bounds[j].contains(bounds[i].min, 0.01) && bounds[j].contains(bounds[i].max, 0.01);
            around && polys[i].iter().all(|&p| inside(&polys[j], p) || on_edge(p))
        };
        let depth: Vec<usize> = bounds.iter().enumerate().map(|(i, b)| covering(&index, b.min).into_iter().filter(|&j| j != i && holds(j, i)).count()).collect();
        r.loops.iter_mut().zip(depth).for_each(|(l, d)| l.sign = if d % 2 == 0 { 1 } else { -1 });
    }
    r
}

/// Прямокутники, розширені на margin, для пошуку.
fn index(boxes: impl ExactSizeIterator<Item = (Pt, Pt)>, margin: f64) -> Option<StaticAABB2DIndex<f64>> {
    let mut index = StaticAABB2DIndexBuilder::new(boxes.len());
    for (a, b) in boxes {
        index.add(a.x - margin, a.y - margin, b.x + margin, b.y + margin);
    }
    index.build().ok()
}

fn covering(index: &StaticAABB2DIndex<f64>, p: Pt) -> Vec<usize> {
    index.query(p.x, p.y, p.x, p.y)
}

/// cavalier перевіряє себе через panic — для нас це «не вдалося».
fn guard<T>(f: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(f)).ok()
}

/// Паралельна лінія ліворуч (d > 0) або праворуч.
fn parallel(p: &Pl, d: f64) -> Option<Vec<Pl>> {
    // з типовими допусками cavalier (1e-5) результат грубіший, але її перевірки в debug розраховані саме на них
    [(SAME, NODE), (1e-5, 1e-5)].into_iter().find_map(|(pos_equal_eps, offset_dist_eps)| {
        let o = PlineOffsetOptions {
            pos_equal_eps,
            offset_dist_eps,
            touching_loop_behavior: TouchingLoopBehavior::Separate,
            coincident_segment_behavior: CoincidentSegmentBehavior::Discard,
            ..Default::default()
        };
        let pls = guard(|| p.parallel_offset_opt(d, &o))?;
        let ok = |p: &Pl| p.vertex_count() > 1 && p.iter_vertexes().all(|v| v.x.is_finite() && v.y.is_finite() && v.bulge.is_finite());
        pls.iter().all(ok).then_some(pls)
    })
}

/// Фігура, більша на d (менша, якщо d < 0): матеріал завжди ліворуч від контуру.
fn grow(loops: &[Pl], d: f64) -> Option<Vec<Pl>> {
    let mut out = vec![];
    for l in loops {
        let outer = l.area() > 0.0;
        // контур, що стискається, після зникнення «вивертається»; той, що росте, законно лишає всередині кишені
        out.extend(parallel(l, -d)?.into_iter().filter(|p| p.area().abs() > FLAT && (outer != (d < 0.0) || outer == (p.area() > 0.0))));
    }
    if loops.len() < 2 {
        return Some(out);
    }
    // отвір, що виріс, міг накрити інший отвір або рештки матеріалу
    overlay(&out.into_iter().map(Loop::new).collect::<Vec<_>>(), true, |[a, _]| a)
}

// ---- Накладання контурів ----

/// Шматок межі між двома вузлами; own — чиї контури тут проходять і чи в тому самому напрямку.
struct Edge {
    a: usize,
    b: usize,
    bulge: f64,
    own: Vec<(usize, bool)>,
}

/// Розрізає всі контури в місцях перетину, лишає шматки, по різні боки від яких keep різний, і зшиває їх.
/// Точка належить групі, якщо контурів навколо неї більше, ніж отворів. simple — жоден контур не перетинає сам себе.
fn overlay(loops: &[Loop], simple: bool, keep: impl Fn([bool; 2]) -> bool) -> Option<Vec<Pl>> {
    let segs: Vec<(usize, PlineVertex<f64>, PlineVertex<f64>)> = loops.iter().enumerate().flat_map(|(l, x)| x.p.iter_segments().map(move |(a, b)| (l, a, b))).collect();
    if segs.is_empty() {
        return Some(vec![]);
    }
    let corners = |b: AABB<f64>| (pt(b.min_x, b.min_y), pt(b.max_x, b.max_y));
    let boxes: Vec<(Pt, Pt)> = segs.iter().map(|&(_, a, b)| corners(seg_bounding_box(a, b))).collect();
    let near = index(boxes.iter().copied(), NODE)?;

    let (mut nodes, mut grid) = (Vec::<Pt>::new(), Grid::new(NODE));
    let mut node = |p: Pt| {
        grid.around(p).filter(|&i| nodes[i].dist(p) <= NODE).min_by(|&i, &j| nodes[i].dist(p).total_cmp(&nodes[j].dist(p))).unwrap_or_else(|| {
            grid.add_point(p, nodes.len());
            nodes.push(p);
            nodes.len() - 1
        })
    };
    // спершу власні вершини, щоб вони лишилися на місці
    let ends: Vec<(usize, usize)> = segs.iter().map(|&(_, a, b)| (node(point(a)), node(point(b)))).collect();
    let mut cuts: Vec<Vec<usize>> = vec![vec![]; segs.len()];
    for (i, &(l, a, b)) in segs.iter().enumerate() {
        let (min, max) = boxes[i];
        for j in near.query(min.x, min.y, max.x, max.y).into_iter().filter(|&j| j > i && !(simple && segs[j].0 == l)) {
            let mut add = |p: Vector2<f64>| {
                let n = node(pt(p.x, p.y));
                cuts[i].push(n);
                cuts[j].push(n);
            };
            match pline_seg_intr(a, b, segs[j].1, segs[j].2, SAME) {
                PlineSegIntr::NoIntersect => {}
                PlineSegIntr::TangentIntersect { point } | PlineSegIntr::OneIntersect { point } => add(point),
                PlineSegIntr::TwoIntersects { point1, point2 } | PlineSegIntr::OverlappingLines { point1, point2 } | PlineSegIntr::OverlappingArcs { point1, point2 } => {
                    [point1, point2].into_iter().for_each(add)
                }
            }
        }
    }

    let mut edges: Vec<Edge> = vec![];
    let mut between: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (i, &(l, a, b)) in segs.iter().enumerate() {
        let (p, q, sweep) = (point(a), point(b), 4.0 * a.bulge.atan());
        let straight = a.bulge.abs() < 1e-12;
        let c = if straight { p } else { center(p, q, a.bulge) };
        let place = |n: usize| {
            if straight {
                return (nodes[n] - p).dot(q - p) / (q - p).dot(q - p);
            }
            (((nodes[n] - c).angle() - (p - c).angle()) * sweep.signum()).rem_euclid(TAU) / sweep.abs()
        };
        let (from, to) = ends[i];
        let mut stops: Vec<(f64, usize)> = cuts[i].iter().filter(|&&n| n != from && n != to).map(|&n| (place(n), n)).filter(|s| s.0 > 0.0 && s.0 < 1.0).collect();
        stops.sort_by(|x, y| x.0.total_cmp(&y.0));
        stops.dedup_by_key(|s| s.1);
        stops.push((1.0, to));
        let mut last = (0.0, from);
        for s in stops {
            let (a, b, bulge) = (last.1, s.1, ((s.0 - last.0) * sweep / 4.0).tan());
            last = s;
            if a == b {
                continue;
            }
            let twins = between.entry((a.min(b), a.max(b))).or_default();
            let m = middle(nodes[a], nodes[b], bulge);
            match twins.iter().find(|&&e| middle(nodes[edges[e].a], nodes[edges[e].b], edges[e].bulge).dist(m) <= NODE) {
                Some(&e) => {
                    let same = edges[e].a == a;
                    edges[e].own.push((l, same));
                }
                None => {
                    twins.push(edges.len());
                    edges.push(Edge { a, b, bulge, own: vec![(l, true)] });
                }
            }
        }
    }

    let bounds: Vec<_> = loops.iter().map(|l| l.p.extents().map(corners)).collect::<Option<_>>()?;
    let around = index(bounds.into_iter(), NODE)?;
    let mut out_of: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut kept: Vec<(usize, usize, f64)> = vec![];
    for e in &edges {
        let (a, b) = (nodes[e.a], nodes[e.b]);
        let m = middle(a, b, e.bulge);
        let (mut left, mut right) = ([0; 2], [0; 2]);
        // межа контуру теж потрапляє в його розширений прямокутник
        for (i, l) in covering(&around, m).into_iter().map(|i| (i, &loops[i])) {
            let own = e.own.iter().any(|o| o.0 == i);
            let turn: i32 = e.own.iter().filter(|o| o.0 == i).map(|o| if o.1 { 1 } else { -1 }).sum();
            let (on_left, on_right) = if own && simple {
                ((turn > 0) as i32, (turn < 0) as i32)
            } else {
                // межа самого контуру: дивимося трохи лівіше
                let d = (b - a) * (1.0 / a.dist(b));
                let p = if own { m + pt(-d.y, d.x) * (10.0 * NODE).min(a.dist(b) * 0.1) } else { m };
                let w = l.p.winding_number(Vector2::new(p.x, p.y));
                (w, w - turn)
            };
            left[l.group] += l.sign * (on_left & 1);
            right[l.group] += l.sign * (on_right & 1);
        }
        let [l, r] = [left, right].map(|s| keep(s.map(|n| n > 0)));
        if l != r {
            let k = if l { (e.a, e.b, e.bulge) } else { (e.b, e.a, -e.bulge) };
            out_of.entry(k.0).or_default().push(kept.len());
            kept.push(k);
        }
    }

    // напрямок шматка трохи далі від вузла: дотичні шматки розрізняє лише кривина
    let ahead = |a: usize, b: usize, bulge: f64| {
        let (mut q, mut bulge) = (nodes[b], bulge);
        while bulge.abs() > 1e-12 && q.dist(nodes[a]) > 0.01 {
            (q, bulge) = (middle(nodes[a], q, bulge), (bulge.atan() / 2.0).tan());
        }
        (q - nodes[a]).angle()
    };
    let mut used = vec![false; kept.len()];
    let mut out = vec![];
    for first in 0..kept.len() {
        // пройдені шматки та з якого вузла починається кожен
        let (mut way, mut place) = (Vec::<usize>::new(), HashMap::new());
        let mut next = Some(first).filter(|&e| !used[e]);
        while let Some(e) = next {
            let (a, b, bulge) = kept[e];
            used[e] = true;
            place.insert(a, way.len());
            way.push(e);
            // повернулися у знайомий вузол — контур готовий; так контури, що торкаються точкою, лишаються окремими
            if let Some(&from) = place.get(&b) {
                let mut p = Pl::new_closed();
                for (a, _, bulge) in way.drain(from..).map(|e| kept[e]) {
                    place.remove(&a);
                    p.add(nodes[a].x, nodes[a].y, bulge);
                }
                if p.area().abs() > FLAT {
                    out.push(p);
                }
                if way.is_empty() {
                    break;
                }
            }
            // найкрутіше ліворуч, уздовж матеріалу
            let back = ahead(b, a, -bulge);
            let turn = |&n: &usize| (back - ahead(kept[n].0, kept[n].1, kept[n].2)).rem_euclid(TAU);
            next = Some(out_of.get(&b)?.iter().copied().filter(|&n| !used[n]).min_by(|x, y| turn(x).total_cmp(&turn(y)))?);
        }
    }
    Some(out)
}

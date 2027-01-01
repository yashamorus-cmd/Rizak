//! Гравіювання заливкою: замкнені контури заповнюються паралельними відрізками.
//!
//! Кола, дуги й еліпси перетинаються з лініями заливки за формулою, а не через ламану: так кінці ліній лежать
//! на самому контурі за будь-якого радіуса, і коло — це дві сторони, а не сотні.
use crate::contour::{Contour, TINY, contours, duplicates, outline};
use crate::edit::picks;
use crate::{Document, Object, Pt, Shape, Vertex, pt, tf, tr};
use std::f64::consts::{PI, TAU};

/// Найбільше ліній за раз. Кожна — окремий об'єкт креслення: його малюють, впорядковують і тримають в історії.
/// Аркуш 300×300 мм із тисячами дрібних фігур і кроком 0,1 мм — близько 200 тисяч; більше — майже завжди хибний крок.
const MAX_LINES: usize = 500_000;
/// Найменший крок, мм: удесятеро тонше за промінь лазера, далі лише пропалювати те саме місце.
const MIN_STEP: f64 = 0.01;
/// Відхилення ламаної від кривої, мм; із запасом до 0,01, яких потребує різ.
const CURVE_TOL: f64 = 1e-3;
/// Дуга з меншим прогином, мм, — пряма: її центр так далеко, що формула втрачає точність.
const FLAT: f64 = 1e-6;
/// Вершина, ближча до лінії заливки за цю частку кроку, лежить на ній. Інакше похибка повороту
/// робила б зі сторони вздовж лінії ледь похилу, і заливка обривалася б посеред сторони.
const SNAP: f64 = 1e-6;

#[derive(Clone, Debug, PartialEq)]
pub struct HatchOptions {
    /// Відстань між лініями, мм.
    pub step: f64,
    /// Кут ліній, градуси.
    pub angle: f64,
    /// Другий прохід під 90° до першого.
    pub cross: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hatched {
    /// Відрізки змійкою: сусідні рядки — у протилежних напрямках.
    pub objects: Vec<Object>,
    /// Незамкнені контури: пропущено.
    pub open: usize,
    /// Контури, на які не потрапила жодна лінія: без площі або вужчі за крок.
    pub skipped: usize,
}

/// Відрізки заливки вибраних замкнених контурів на шарі layer. Документ не змінює.
/// Контур усередині контуру — отвір, в отворі — знову фігура.
pub fn hatch(doc: &Document, sel: &[usize], layer: usize, o: &HatchOptions) -> Result<Hatched, String> {
    if !o.step.is_finite() || o.step < MIN_STEP {
        return Err(tr("Крок заливки має бути не меншим за 0,01 мм").into());
    }
    if !o.angle.is_finite() {
        return Err(tr("Кут заливки: потрібне число").into());
    }
    if layer >= doc.layers.len() {
        return Err(tf!("Немає шару з номером {}", layer));
    }
    let picked = Document { layers: vec![], objects: picks(doc, sel).into_iter().map(|i| doc.objects[i].clone()).collect() };
    if picked.objects.iter().any(|o| !o.shape.is_finite()) {
        return Err(tr("Серед вибраного є фігура з неправильними координатами").into());
    }
    let (rings, open) = rings(&picked);
    let passes: Vec<Rows> = [Some(o.angle), o.cross.then_some(o.angle + 90.0)].into_iter().flatten().map(|a| Rows::new(a, o.step)).collect();
    let mut sides: Vec<Vec<Vec<Side>>> = passes.iter().map(|rows| rings.iter().map(|c| rows.sides(&picked, c)).collect()).collect();
    // рахуємо до побудови: хибний крок чи величезна фігура інакше забрали б усю пам'ять
    let crossings: f64 = sides.iter().flatten().flatten().map(|s| s.rows().1).sum();
    if crossings > 2.0 * MAX_LINES as f64 {
        return Err(tf!("Заливка має понад {} ліній: збільште крок або виберіть менше", MAX_LINES));
    }
    let extra = repeated(&picked, &rings);
    let mut hit = extra.clone();
    let mut out = Hatched { open, ..Hatched::default() };
    for (rows, sides) in passes.iter().zip(&mut sides) {
        let mut all = vec![];
        for (i, ring) in sides.iter().enumerate().filter(|(i, _)| !extra[*i]) {
            let own = rows.crossings(ring);
            if own.as_chunks::<2>().0.iter().any(|w| w[1].1 - w[0].1 >= TINY) {
                hit[i] = true;
                all.extend(own);
            }
        }
        out.objects.extend(rows.snake(all).into_iter().map(|(a, b)| Object::new(layer, Shape::Line { a, b })));
    }
    out.skipped = hit.iter().filter(|h| !**h).count();
    Ok(out)
}

/// Замкнені контури та кількість незамкнених.
fn rings(doc: &Document) -> (Vec<Contour>, usize) {
    let mut extra = vec![false; doc.objects.len()];
    duplicates(doc).into_iter().for_each(|(i, _)| extra[i] = true);
    let (mut closed, mut open): (Vec<_>, Vec<_>) = contours(doc, &extra).into_iter().partition(|c| c.closed);
    // спільна сторона двох фігур, намальована двічі, — не зайва: без повтору одна з них лишилася б незамкненою
    if !open.is_empty() && extra.contains(&true) {
        let mut used = vec![false; doc.objects.len()];
        closed.iter().flat_map(|c| &c.parts).for_each(|p| used[p.0] = true);
        let (more, rest): (Vec<_>, Vec<_>) = contours(doc, &used).into_iter().partition(|c| c.closed);
        closed.extend(more);
        open = rest;
        open.retain(|c| c.parts.iter().any(|p| !extra[p.0]));
    }
    (closed, open.len())
}

/// Контури, що повторюють інший: однакові фігури одна на одній інакше стали б отворами самі в собі.
/// Порівнюються цілі контури, тож прямокутник і чотири лінії поверх нього — теж повтор.
fn repeated(doc: &Document, rings: &[Contour]) -> Vec<bool> {
    let polyline = |c: &Contour| Shape::Path { v: outline(doc, c, 2.0 * CURVE_TOL).into_iter().map(|p| Vertex { p, bulge: 0.0 }).collect(), closed: false };
    let outlines = Document { layers: vec![], objects: rings.iter().map(|c| Object::new(0, polyline(c))).collect() };
    let mut extra = vec![false; rings.len()];
    duplicates(&outlines).into_iter().for_each(|(i, _)| extra[i] = true);
    extra
}

/// Частина контуру, що перетинає кожен рядок не більше одного разу. Кінці — (вздовж рядка, номер рядка).
struct Side {
    from: Pt,
    to: Pt,
    bow: Option<Bow>,
}

/// Дуга c + u·cos t + v·sin t між сусідніми крайніми за висотою точками; t від lo до hi.
#[derive(Clone, Copy)]
struct Bow {
    c: Pt,
    u: Pt,
    v: Pt,
    lo: f64,
    hi: f64,
}

impl Bow {
    fn at(&self, t: f64) -> Pt {
        self.c + self.u * t.cos() + self.v * t.sin()
    }

    /// Де дуга проходить висоту y.
    fn along(&self, y: f64) -> f64 {
        // висота = c.y + h·cos(t − top)
        let (h, top) = (self.u.y.hypot(self.v.y), self.v.y.atan2(self.u.y));
        let half = (((self.lo + self.hi) / 2.0 - top) / PI).floor();
        let a = ((y - self.c.y) / h).clamp(-1.0, 1.0).acos();
        let t = if half.rem_euclid(2.0) == 0.0 { half * PI + a } else { (half + 1.0) * PI - a };
        self.at((top + t).clamp(self.lo, self.hi)).x
    }
}

impl Side {
    /// Перший рядок, який перетинає сторона, і скільки їх. Нижній кінець належить стороні, верхній — ні,
    /// тому вершина на рядку рахується рівно раз, а сторона вздовж рядка — жодного.
    fn rows(&self) -> (f64, f64) {
        let first = self.from.y.min(self.to.y).ceil();
        (first, self.from.y.max(self.to.y).ceil() - first)
    }
}

/// Рядки заливки: dir — уздовж ліній, up — поперек. Рядок k лежить на висоті (k + ½)·step від нуля координат:
/// сітка спільна для всіх фігур, а зсув на пів кроку відводить лінії від сторін із круглими розмірами.
struct Rows {
    dir: Pt,
    up: Pt,
    step: f64,
}

impl Rows {
    fn new(angle: f64, step: f64) -> Rows {
        let a = angle.rem_euclid(180.0);
        // косинус 90° у числах не нуль, і вертикальні лінії вийшли б ледь похилими
        let dir = if a == 90.0 { pt(0.0, 1.0) } else { Pt::polar(a.to_radians()) };
        Rows { dir, up: pt(-dir.y, dir.x), step }
    }

    fn turn(&self, p: Pt) -> Pt {
        pt(p.dot(self.dir), p.dot(self.up))
    }

    fn height(&self, row: f64) -> f64 {
        (row + 0.5) * self.step
    }

    /// Повернута точка: замість висоти — номер рядка.
    fn mark(&self, p: Pt) -> Pt {
        let row = p.y / self.step - 0.5;
        pt(p.x, if (row - row.round()).abs() < SNAP { row.round() } else { row })
    }

    fn sides(&self, doc: &Document, c: &Contour) -> Vec<Side> {
        let mut out: Vec<Side> = vec![];
        for &(i, back) in &c.parts {
            let shape = &doc.objects[i].shape;
            if back { self.trace(&shape.reversed(), &mut out) } else { self.trace(shape, &mut out) }
        }
        // кінець кожної сторони — точно початок наступної: тоді будь-який рядок перетинає контур парну кількість разів
        for i in 0..out.len() {
            out[i].to = out[(i + 1) % out.len()].from;
        }
        out
    }

    fn trace(&self, s: &Shape, out: &mut Vec<Side>) {
        let mut straight = |a: Pt, b: Pt| out.push(Side { from: self.mark(self.turn(a)), to: self.mark(self.turn(b)), bow: None });
        match s {
            Shape::Line { a, b } => straight(*a, *b),
            Shape::Spline(s) => s.flatten(CURVE_TOL).windows(2).for_each(|w| straight(w[0], w[1])),
            Shape::Arc { c, r, start, sweep } if r * sweep * sweep / 8.0 < FLAT => straight(*c + Pt::polar(*start) * *r, *c + Pt::polar(start + sweep) * *r),
            Shape::Arc { c, r, start, sweep } => self.bows([*c, pt(*r, 0.0), pt(0.0, *r)], *start, one_turn(*sweep, s.is_closed()), out),
            Shape::Ellipse { c, u, v, start, sweep } => self.bows([*c, *u, *v], *start, one_turn(*sweep, s.is_closed()), out),
            Shape::Circle { .. } | Shape::Path { .. } => s.edges().iter().for_each(|e| self.trace(e, out)),
        }
    }

    /// Ділить дугу в найвищих і найнижчих точках.
    fn bows(&self, [c, u, v]: [Pt; 3], start: f64, sweep: f64, out: &mut Vec<Side>) {
        let (c, u, v) = (self.turn(c), self.turn(u), self.turn(v));
        let start = start % TAU;
        let top = v.y.atan2(u.y);
        let (lo, hi) = (start.min(start + sweep), start.max(start + sweep));
        let first = ((lo - top) / PI).floor() as i64 + 1;
        let mut cuts = vec![lo];
        cuts.extend((first..first + 3).map(|k| top + k as f64 * PI).take_while(|t| *t < hi));
        cuts.push(hi);
        let mut pieces: Vec<_> = cuts.windows(2).map(|w| Bow { c, u, v, lo: w[0], hi: w[1] }).collect();
        if sweep < 0.0 {
            pieces.reverse();
        }
        out.extend(pieces.into_iter().map(|b| {
            let (from, to) = if sweep < 0.0 { (b.hi, b.lo) } else { (b.lo, b.hi) };
            Side { from: self.mark(b.at(from)), to: self.mark(b.at(to)), bow: Some(b) }
        }));
    }

    /// Перетини контуру з рядками: (рядок, місце вздовж нього) за зростанням.
    fn crossings(&self, ring: &[Side]) -> Vec<(i64, f64)> {
        let mut out = vec![];
        for s in ring {
            let (first, count) = s.rows();
            for i in 0..count as i64 {
                let row = first + i as f64;
                let x = match s.bow {
                    Some(b) => b.along(self.height(row)),
                    None => s.from.x + (s.to.x - s.from.x) * ((row - s.from.y) / (s.to.y - s.from.y)),
                };
                out.push((row as i64, x));
            }
        }
        sort(&mut out);
        out
    }

    /// Відрізки між непарними й парними перетинами, рядок за рядком туди й назад.
    fn snake(&self, mut all: Vec<(i64, f64)>) -> Vec<(Pt, Pt)> {
        sort(&mut all);
        let (mut out, mut back) = (vec![], false);
        for row in all.chunk_by(|a, b| a.0 == b.0) {
            let mut spans: Vec<(f64, f64)> = vec![];
            for w in row.as_chunks::<2>().0 {
                match spans.last_mut() {
                    // спільна межа двох фігур: вимикати промінь на ній ні до чого
                    Some(last) if w[0].1 - last.1 < TINY => last.1 = w[1].1,
                    _ => spans.push((w[0].1, w[1].1)),
                }
            }
            spans.retain(|s| s.1 - s.0 >= TINY);
            if spans.is_empty() {
                continue;
            }
            let at = |x: f64| self.dir * x + self.up * self.height(row[0].0 as f64);
            if back {
                out.extend(spans.iter().rev().map(|s| (at(s.1), at(s.0))));
            } else {
                out.extend(spans.iter().map(|s| (at(s.0), at(s.1))));
            }
            back = !back;
        }
        out
    }
}

/// Дуга на кілька обертів іде тим самим місцем, і парність з'їла б фігуру: лишаємо не більше одного оберту.
fn one_turn(sweep: f64, closed: bool) -> f64 {
    match sweep.abs() {
        _ if closed => TAU.copysign(sweep),
        a if a <= TAU => sweep,
        _ => sweep % TAU,
    }
}

fn sort(v: &mut [(i64, f64)]) {
    v.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
}

use crate::contour::{Ends, Grid, duplicates, is_tiny};
use crate::{Bounds, Document, Pt, Shape};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// objects[0] повторює objects[1]; ремонт прибирає objects[0].
    Duplicate,
    /// Лінії частково лежать одна на одній: станок пройде там двічі. Лише показуємо.
    Overlap { length: f64 },
    /// Об'єкт майже нульової довжини; ремонт прибирає.
    Tiny,
    /// Кінці майже сходяться; ремонт з'єднує. objects — один або два об'єкти.
    Gap { dist: f64 },
    /// Контур не замкнений, і поруч немає до чого приєднати. Лише показуємо.
    Open,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub kind: Kind,
    /// Де саме на кресленні.
    pub at: Pt,
    /// Номери в Document::objects.
    pub objects: Vec<usize>,
}

impl Problem {
    pub fn fixable(&self) -> bool {
        matches!(self.kind, Kind::Duplicate | Kind::Tiny | Kind::Gap { .. })
    }
}

/// tol — найбільший розрив у міліметрах, який вважаємо помилкою, а не задумом.
pub fn check(doc: &Document, tol: f64) -> Vec<Problem> {
    let mut out = vec![];
    let mut skip = vec![false; doc.objects.len()];
    let center = |i: usize| doc.objects[i].shape.bounds().map_or(Pt::default(), |b| b.center());
    for (i, o) in doc.objects.iter().enumerate().filter(|(_, o)| is_tiny(&o.shape)) {
        skip[i] = true;
        let at = o.shape.bounds().map_or(Pt::default(), |b| b.center());
        out.push(Problem { kind: Kind::Tiny, at, objects: vec![i] });
    }
    for (i, j) in duplicates(doc) {
        skip[i] = true;
        out.push(Problem { kind: Kind::Duplicate, at: center(i), objects: vec![i, j] });
    }
    let mut ends = Ends::new(doc, &skip);
    if tol > 0.0 {
        for (a, b, dist) in ends.pair(doc, tol) {
            let mut objects = vec![ends.open[a / 2], ends.open[b / 2]];
            objects.dedup();
            out.push(Problem { kind: Kind::Gap { dist }, at: (ends.at[a] + ends.at[b]) * 0.5, objects });
        }
    }
    for c in ends.contours().iter().filter(|c| !c.closed) {
        let (i, back) = c.parts[0];
        if let Some((a, b)) = doc.objects[i].shape.ends() {
            out.push(Problem { kind: Kind::Open, at: if back { b } else { a }, objects: c.parts.iter().map(|p| p.0).collect() });
        }
    }
    out.extend(overlaps(doc, &skip));
    out
}

/// Найкоротше накладання, про яке варто казати, мм.
const MIN_OVERLAP: f64 = 0.1;
const ON_LINE: f64 = 0.01;
/// Тисячі ліній в одному місці порівнюємо не всі з усіма, а перелік обриваємо: більше людина не перегляне, а пам'ять скінчиться.
const MAX_COMPARES: usize = if cfg!(debug_assertions) { 20_000_000 } else { 100_000_000 };
const MAX_OVERLAPS: usize = 1_000_000;

/// Довжина спільної ділянки й точка на ній.
fn common(a: &Shape, b: &Shape) -> Option<(f64, Pt)> {
    match (a, b) {
        (Shape::Line { a, b }, Shape::Line { a: c, b: d }) => {
            let len = a.dist(*b);
            let dir = (*b - *a) * (1.0 / len);
            let (s, e) = ((*c - *a).dot(dir), (*d - *a).dot(dir));
            let (from, to) = (s.min(e).max(0.0), s.max(e).min(len));
            let on = |t: f64| (*a + dir * t).dist_to_segment(*c, *d) <= ON_LINE;
            (to - from > MIN_OVERLAP && on(from) && on(to)).then(|| (to - from, *a + dir * ((from + to) * 0.5)))
        }
        (Shape::Arc { c, r, start, sweep }, Shape::Arc { c: c2, r: r2, start: start2, sweep: sweep2 }) if c.dist(*c2) + (r - r2).abs() <= ON_LINE => {
            let (s1, w1) = (start.min(start + sweep), sweep.abs().min(TAU));
            let (s2, w2) = (start2.min(start2 + sweep2), sweep2.abs().min(TAU));
            let shift = (s2 - s1).rem_euclid(TAU);
            // друга дуга може зачепити першу двічі: попереду й «через нуль»
            let spans = [(shift, w1.min(shift + w2)), (0.0, w1.min(shift + w2 - TAU))];
            let total: f64 = spans.iter().map(|(a, b)| (b - a).max(0.0)).sum();
            let (from, to) = spans.into_iter().max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))?;
            (total * r > MIN_OVERLAP).then(|| (total * r, *c + Pt::polar(s1 + (from + to) * 0.5) * *r))
        }
        _ => None,
    }
}

/// Прямі й дуги, що частково збігаються, у межах шару. Еліпси та криві порівнюємо лише цілком (дублі).
fn overlaps(doc: &Document, skip: &[bool]) -> Vec<Problem> {
    let edges: Vec<(usize, Shape)> = doc.objects.iter().enumerate().filter(|(i, _)| !skip[*i]).flat_map(|(i, o)| o.shape.edges().into_iter().map(move |e| (i, e))).collect();
    let total: f64 = edges.iter().map(|e| e.1.length()).sum();
    // довгі лінії ріжемо на шматки, щоб порівнювати лише справжніх сусідів
    let piece = (total / 1.5e6).max(2.0);
    let mut grid = Grid::new(piece);
    for (id, (_, e)) in edges.iter().enumerate() {
        let n = (e.length() / piece).ceil().max(1.0);
        for k in 0..n as usize {
            let (t0, t1) = (k as f64 / n, (k + 1) as f64 / n);
            let part = match e {
                Shape::Line { a, b } => Shape::Line { a: *a + (*b - *a) * t0, b: *a + (*b - *a) * t1 },
                Shape::Arc { c, r, start, sweep } => Shape::Arc { c: *c, r: *r, start: start + sweep * t0, sweep: sweep / n },
                _ => continue,
            };
            if let Some(Bounds { min, max }) = part.bounds() {
                let m = Pt { x: ON_LINE, y: ON_LINE };
                grid.add(Bounds { min: min - m, max: max + m }, id);
            }
        }
    }
    let mut found = BTreeMap::new();
    let mut cells: Vec<_> = grid.cells().filter(|c| c.1.len() > 1).collect();
    let (entries, compares) = cells.iter().fold((0, 0), |(n, c), (_, ids)| (n + ids.len(), c + ids.len() * ids.len() / 2));
    let most = if compares > MAX_COMPARES { MAX_COMPARES / entries } else { usize::MAX };
    if compares > MAX_OVERLAPS {
        cells.sort_unstable(); // щоб обірваний перелік був щоразу той самий
    }
    'all: for (&cell, ids) in cells {
        for (k, &x) in ids.iter().enumerate() {
            if found.len() >= MAX_OVERLAPS {
                break 'all;
            }
            for &y in ids[k + 1..].iter().take(most) {
                let (a, b) = (x.min(y), x.max(y));
                if a != b
                    && doc.objects[edges[a].0].layer == doc.objects[edges[b].0].layer
                    && let Some(c) = common(&edges[a].1, &edges[b].1)
                    && grid.key(c.1) == cell
                // ту саму пару видно в багатьох клітинках, записуємо раз
                {
                    found.insert((a, b), c);
                }
            }
        }
    }
    // багато ребер тієї самої пари об'єктів — одна проблема
    let mut pairs: BTreeMap<(usize, usize), (f64, Pt)> = BTreeMap::new();
    for ((a, b), (len, at)) in found {
        pairs.entry((edges[a].0, edges[b].0)).and_modify(|p| p.0 += len).or_insert((len, at));
    }
    let problem = |((a, b), (length, at))| Problem { kind: Kind::Overlap { length }, at, objects: if a == b { vec![a] } else { vec![a, b] } };
    pairs.into_iter().map(problem).collect()
}

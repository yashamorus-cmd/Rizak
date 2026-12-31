//! Збирання окремих ліній у контури.
use crate::{Bounds, Document, Pt, Shape, pt};
use std::collections::HashMap;

/// Кінці ближче за це вважаємо з'єднаними, мм.
pub(crate) const JOINED: f64 = 1e-3;
/// Об'єкт меншого розміру — сміття, мм. Менше за JOINED, щоб його видалення не розривало контур.
pub(crate) const TINY: f64 = 5e-4;

pub(crate) fn is_tiny(s: &Shape) -> bool {
    s.bounds().is_none_or(|b| b.width().max(b.height()) < TINY)
}

/// Точки в клітинках: пошук сусідів без перебору всіх пар.
pub(crate) struct Grid {
    cell: f64,
    map: HashMap<(i64, i64), Vec<usize>>,
}

impl Grid {
    pub fn new(cell: f64) -> Grid {
        Grid { cell, map: HashMap::new() }
    }
    pub fn key(&self, p: Pt) -> (i64, i64) {
        // межа — щоб сусідня клітинка не переповнила i64
        let n = |v: f64| (v / self.cell).floor().clamp(-1e18, 1e18) as i64;
        (n(p.x), n(p.y))
    }
    pub fn add(&mut self, b: Bounds, id: usize) {
        let (a, z) = (self.key(b.min), self.key(b.max));
        for x in a.0..=z.0 {
            for y in a.1..=z.1 {
                let c = self.map.entry((x, y)).or_default();
                if c.last() != Some(&id) {
                    c.push(id);
                }
            }
        }
    }
    pub fn add_point(&mut self, p: Pt, id: usize) {
        self.map.entry(self.key(p)).or_default().push(id);
    }
    /// Усе в клітинці точки та восьми сусідніх: знайде кожного, хто ближче за cell.
    pub fn around(&self, p: Pt) -> impl Iterator<Item = usize> + '_ {
        let (x, y) = self.key(p);
        (-1..=1).flat_map(move |i| (-1..=1).map(move |j| (x + i, y + j))).filter_map(|k| self.map.get(&k)).flatten().copied()
    }
    /// Те саме, але лише номери після id і не більше most з клітинки. Номери мають додаватися за зростанням.
    fn after(&self, p: Pt, id: usize, most: usize) -> impl Iterator<Item = usize> + '_ {
        let (x, y) = self.key(p);
        let cells = (-1..=1).flat_map(move |i| (-1..=1).map(move |j| (x + i, y + j))).filter_map(|k| self.map.get(&k));
        cells.flat_map(move |c| c[c.partition_point(|&n| n <= id)..].iter().take(most)).copied()
    }
    pub fn cells(&self) -> impl Iterator<Item = (&(i64, i64), &Vec<usize>)> {
        self.map.iter()
    }
}

/// Об'єкти в порядку обходу; true — об'єкт іде від кінця до початку.
#[derive(Clone, Debug, PartialEq)]
pub struct Contour {
    pub parts: Vec<(usize, bool)>,
    pub closed: bool,
}

/// Кінець e = 2·номер у open + (0 — початок, 1 — кінець).
pub(crate) struct Ends {
    pub open: Vec<usize>,
    pub at: Vec<Pt>,
    pub mate: Vec<Option<usize>>,
    /// Ланцюжок, до якого належить об'єкт (ліс для об'єднання множин).
    chain: Vec<usize>,
}

impl Ends {
    pub fn new(doc: &Document, skip: &[bool]) -> Ends {
        let mut e = Ends { open: vec![], at: vec![], mate: vec![], chain: vec![] };
        for (i, o) in doc.objects.iter().enumerate().filter(|(i, _)| !skip[*i]) {
            if let Some((a, b)) = o.shape.ends().filter(|_| !o.shape.is_closed() && !is_tiny(&o.shape)) {
                e.chain.push(e.open.len());
                e.open.push(i);
                e.at.extend([a, b]);
            }
        }
        e.mate = vec![None; e.at.len()];
        e.pair(doc, JOINED);
        e
    }

    fn root(&mut self, mut i: usize) -> usize {
        while self.chain[i] != i {
            self.chain[i] = self.chain[self.chain[i]];
            i = self.chain[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        (self.mate[a], self.mate[b]) = (Some(b), Some(a));
        let (x, y) = (self.root(a / 2), self.root(b / 2));
        self.chain[x] = y;
    }

    /// З'єднує вільні кінці одного шару, ближчі за reach. Повертає нові пари.
    pub fn pair(&mut self, doc: &Document, reach: f64) -> Vec<(usize, usize, f64)> {
        let mut grid = Grid::new(reach);
        let free: Vec<usize> = (0..self.at.len()).filter(|&e| self.mate[e].is_none()).collect();
        free.iter().for_each(|&e| grid.add_point(self.at[e], e));
        let layer = |s: &Ends, e: usize| doc.objects[s.open[e / 2]].layer;
        let mut pairs = vec![];
        let mut degree = vec![0u32; self.at.len()];
        let close = |s: &Ends, a: usize, b: usize| {
            let d = s.at[a].dist(s.at[b]);
            // короткий відрізок не має замикатися сам на себе
            let folded = || a / 2 == b / 2 && doc.objects[s.open[a / 2]].shape.length() < 4.0 * d.max(JOINED);
            (d <= reach && layer(s, a) == layer(s, b) && !folded()).then_some((a, b, d))
        };
        // тисячі ліній з однієї точки дали б мільярди пар: у такому разі кожній досить кількох сусідів
        let most = (4_000_000 / free.len().max(1)).clamp(16, 4096);
        for &a in &free {
            for p in grid.after(self.at[a], a, most).filter_map(|b| close(self, a, b)).take(most) {
                degree[a] += 1;
                degree[p.1] += 1;
                pairs.push(p);
            }
        }
        let nearest = |v: &mut Vec<(usize, usize, f64)>| v.sort_by(|x, y| x.2.total_cmp(&y.2));
        nearest(&mut pairs);
        let mut made = vec![];
        // спершу однозначні стики; там, де сходяться кілька контурів, — ті, що замикають свій ланцюжок; потім решта
        for pass in 0..3 {
            if pass == 1 {
                // вільних кінців у ланцюжка рівно два
                let (mut first, mut own) = (HashMap::new(), vec![]);
                for &b in &free {
                    if self.mate[b].is_some() {
                        continue;
                    }
                    own.extend(first.insert(self.root(b / 2), b).and_then(|a| close(self, a, b)));
                }
                nearest(&mut own);
                for (a, b, d) in own {
                    self.join(a, b);
                    made.push((a, b, d));
                }
                continue;
            }
            for &(a, b, d) in &pairs {
                if self.mate[a].is_some() || self.mate[b].is_some() {
                    continue;
                }
                if pass > 0 || degree[a] == 1 && degree[b] == 1 {
                    self.join(a, b);
                    made.push((a, b, d));
                }
            }
        }
        made
    }

    pub fn contours(&self) -> Vec<Contour> {
        let mut used = vec![false; self.open.len()];
        let mut out = vec![];
        // спершу від вільних кінців, решта — кільця
        let starts = (0..self.at.len()).filter(|&e| self.mate[e].is_none()).chain((0..self.at.len()).step_by(2));
        for start in starts {
            if used[start / 2] {
                continue;
            }
            let (mut parts, mut e) = (vec![], start);
            let closed = loop {
                used[e / 2] = true;
                parts.push((self.open[e / 2], e % 2 == 1));
                match self.mate[e ^ 1] {
                    None => break false,
                    Some(n) if used[n / 2] => break true,
                    Some(n) => e = n,
                }
            };
            out.push(Contour { parts, closed });
        }
        out
    }
}

/// Усі контури документа. skip — об'єкти, яких не враховувати (дублі, сховані шари).
pub(crate) fn contours(doc: &Document, skip: &[bool]) -> Vec<Contour> {
    let whole = doc.objects.iter().enumerate().filter(|(i, o)| !skip[*i] && o.shape.is_closed() && !is_tiny(&o.shape));
    let mut all: Vec<_> = whole.map(|(i, _)| Contour { parts: vec![(i, false)], closed: true }).collect();
    all.extend(Ends::new(doc, skip).contours());
    all.sort_by_key(|c| c.parts.iter().map(|p| p.0).min());
    all
}

/// Номери дублів: (зайвий, оригінал).
pub(crate) fn duplicates(doc: &Document) -> Vec<(usize, usize)> {
    const NEAR: f64 = 0.01;
    let bounds: Vec<_> = doc.objects.iter().map(|o| o.shape.bounds()).collect();
    // точка з обох кутів габариту: у ліній з одного початку вона різна
    let mark = |b: Bounds| b.min + b.max * 0.618;
    let mut grid = Grid::new(3.3 * NEAR);
    let mut length = vec![None; bounds.len()];
    let mut out = vec![];
    for (i, o) in doc.objects.iter().enumerate() {
        let Some(b) = bounds[i].filter(|_| !is_tiny(&o.shape)) else { continue };
        let twin = grid.around(mark(b)).take(256).find(|&j| {
            let c = bounds[j].unwrap();
            doc.objects[j].layer == o.layer && b.min.dist(c.min) < 2.0 * NEAR && b.max.dist(c.max) < 2.0 * NEAR && {
                let [la, lb] = [i, j].map(|k| *length[k].get_or_insert_with(|| doc.objects[k].shape.length()));
                (la - lb).abs() <= 2.0 * NEAR + 1e-4 * la && same(&o.shape, &doc.objects[j].shape, NEAR)
            }
        });
        match twin {
            Some(j) => out.push((i, j)),
            None => grid.add_point(mark(b), i),
        }
    }
    out
}

fn same(a: &Shape, b: &Shape, near: f64) -> bool {
    if a == b {
        return true;
    }
    let (p, q) = (a.flatten(near * 0.1), b.flatten(near * 0.1));
    let close = |p: &[Pt], q: &[Pt]| {
        let step = (p.len() / 32).max(1);
        // вершини й середини: відрізок і його дуга з тими самими кінцями — різні фігури
        p.windows(2).step_by(step).flat_map(|w| [w[0], (w[0] + w[1]) * 0.5]).all(|p| q.windows(2).any(|w| p.dist_to_segment(w[0], w[1]) <= near))
    };
    close(&p, &q) && close(&q, &p)
}

/// Чи всередині точка; межа — як вийде.
pub(crate) fn inside(poly: &[Pt], p: Pt) -> bool {
    let mut odd = false;
    for w in poly.windows(2) {
        let (a, b) = (w[0], w[1]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
            odd = !odd;
        }
    }
    odd
}

/// Контур суцільною ламаною.
pub(crate) fn outline(doc: &Document, c: &Contour, tol: f64) -> Vec<Pt> {
    let mut out: Vec<Pt> = vec![];
    for &(i, back) in &c.parts {
        let mut p = doc.objects[i].shape.flatten(tol);
        if back {
            p.reverse();
        }
        out.extend(p);
    }
    if c.closed {
        out.extend(out.first().copied());
    }
    out
}

pub(crate) fn area(poly: &[Pt]) -> f64 {
    let o = poly.first().copied().unwrap_or(pt(0.0, 0.0));
    let twice = |w: &[Pt]| (w[0].x - o.x) * (w[1].y - o.y) - (w[1].x - o.x) * (w[0].y - o.y);
    poly.windows(2).map(twice).sum::<f64>().abs() / 2.0
}

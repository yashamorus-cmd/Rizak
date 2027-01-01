use crate::contour::{JOINED, area, contours, duplicates, inside, outline};
use crate::{Bounds, Document, Pt};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};

/// Межа роботи на весь поділ (близько пів хвилини): десятки тисяч кілець одне в одному ростуть квадратично.
/// Далеко за справжніми кресленнями; за межею решта вкладених вважається окремими.
const MAX_TESTS: usize = 30_000_000_000;

/// Деталь: зовнішній контур і все, що в ньому.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub outline: Vec<usize>,
    pub holes: Vec<Vec<usize>>,
    /// Гравіювання та незамкнені лінії всередині.
    pub inner: Vec<usize>,
    pub bounds: Bounds,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    pub parts: Vec<Part>,
    /// Об'єкти поза деталями.
    pub loose: Vec<usize>,
}

struct Ring {
    objects: Vec<usize>,
    layer: usize,
    poly: Vec<Pt>,
    bounds: Bounds,
    area: f64,
}

impl Ring {
    fn size(&self) -> (Bounds, f64) {
        (self.bounds, self.area)
    }
}

/// Габарити, ближчі за це, мм, — той самий контур, накреслений двічі, а не отвір у самому собі.
const SAME: f64 = 0.02;

/// Чи це той самий контур: збігаються і габарит, і площа. Коло, вписане у квадрат, має той самий габарит, але воно отвір.
fn twin(a: (Bounds, f64), b: (Bounds, f64)) -> bool {
    a.0.min.dist(b.0.min) < SAME && a.0.max.dist(b.0.max) < SAME && (a.1 - b.1).abs() <= SAME * 2.0 * (a.0.width() + a.0.height())
}

/// Прямокутники за розміром: рівень n — клітинки 2ⁿ мм. «Хто накриває точку» — кілька звернень на рівень.
#[derive(Default)]
struct Cover(BTreeMap<i32, HashMap<(i64, i64), Vec<usize>>>);

impl Cover {
    fn key(level: i32, p: Pt) -> (i64, i64) {
        let c = 2f64.powi(level);
        ((p.x / c).floor() as i64, (p.y / c).floor() as i64)
    }
    fn add(&mut self, b: Bounds, id: usize) {
        let level = b.width().max(b.height()).max(1e-3).log2().ceil() as i32;
        let (a, z) = (Self::key(level, b.min), Self::key(level, b.max));
        let map = self.0.entry(level).or_default();
        for x in a.0..=z.0 {
            for y in a.1..=z.1 {
                map.entry((x, y)).or_default().push(id);
            }
        }
    }
    fn at(&self, p: Pt) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().filter_map(move |(l, m)| m.get(&Self::key(*l, p))).flatten().copied()
    }
}

/// Більшість точок лінії всередині кільця (на межі одна точка може помилитися).
fn holds(r: &Ring, line: &[Pt], b: Bounds) -> bool {
    let step = (line.len() / 7).max(1);
    let probe: Vec<_> = line.windows(2).step_by(step).map(|w| (w[0] + w[1]) * 0.5).collect();
    r.bounds.contains(b.min, 1e-6) && r.bounds.contains(b.max, 1e-6) && 2 * probe.iter().filter(|p| inside(&r.poly, **p)).count() > probe.len()
}

/// Замкнені контури й хто в кому.
pub(crate) struct Nest {
    rings: Vec<Ring>,
    cover: Cover,
    tests: Cell<usize>,
}

impl Nest {
    /// skip — об'єкти, яких не враховувати.
    fn new(doc: &Document, skip: &[bool]) -> Nest {
        let mut rings: Vec<Ring> = vec![];
        for c in contours(doc, skip).into_iter().filter(|c| c.closed) {
            let objects: Vec<_> = c.parts.iter().map(|p| p.0).collect();
            // у величезних кіл 0,01 мм — це тисячі точок, тож точність відносна
            let size = objects.iter().filter_map(|&i| doc.objects[i].shape.bounds()).map(|b| b.width().max(b.height())).fold(0.0, f64::max);
            let poly = outline(doc, &c, (size * 1e-5).max(0.01));
            let area = area(&poly);
            if let Some(bounds) = Bounds::of(poly.iter().copied()).filter(|_| area > 1e-6) {
                rings.push(Ring { layer: doc.objects[objects[0]].layer, objects, poly, bounds, area });
            }
        }
        Nest::of(rings)
    }
    fn of(rings: Vec<Ring>) -> Nest {
        let mut cover = Cover::default();
        rings.iter().enumerate().for_each(|(i, r)| cover.add(r.bounds, i));
        Nest { rings, cover, tests: Cell::new(0) }
    }
    /// Із готових ламаних; незамкнені й без площі пропускаємо.
    pub(crate) fn of_lines<'a>(lines: impl IntoIterator<Item = &'a [Pt]>) -> Nest {
        let ring = |(i, p): (usize, &[Pt])| {
            let (area, shut) = (area(p), p.len() > 2 && p[0].dist(p[p.len() - 1]) < JOINED);
            Bounds::of(p.iter().copied()).filter(|_| shut && area > 1e-6).map(|bounds| Ring { objects: vec![i], layer: 0, poly: p.to_vec(), bounds, area })
        };
        Nest::of(lines.into_iter().enumerate().filter_map(ring).collect())
    }
    /// Скільки з цих контурів справді різні: накреслений двічі — один.
    fn distinct(&self, found: impl Iterator<Item = usize>) -> usize {
        let mut kept: Vec<usize> = vec![];
        for k in found {
            if !kept.iter().any(|&o| twin(self.rings[o].size(), self.rings[k].size())) {
                kept.push(k);
            }
        }
        kept.len()
    }
    /// Скільки контурів охоплює точку: 0 — зовні всього, 1 — у деталі, 2 — в її отворі й так далі.
    pub(crate) fn depth_at(&self, p: Pt) -> usize {
        self.distinct(self.cover.at(p).filter(|&k| self.rings[k].bounds.contains(p, 0.0) && inside(&self.rings[k].poly, p)))
    }
    /// Скільки контурів охоплює замкнену ламану, не рахуючи її саму, хоч би вона була тут і двічі.
    pub(crate) fn depth_of(&self, line: &[Pt]) -> usize {
        let Some(b) = Bounds::of(line.iter().copied()) else { return 0 };
        let own = (b, area(line));
        self.distinct(self.cover.at(line[0]).filter(|&k| !twin(self.rings[k].size(), own) && holds(&self.rings[k], line, b)))
    }
    fn holds(&self, k: usize, line: &[Pt], b: Bounds) -> bool {
        self.tests.set(self.tests.get() + 200 + line.len().min(9) * self.rings[k].poly.len());
        self.tests.get() < MAX_TESTS && holds(&self.rings[k], line, b)
    }
    /// Хто охоплює лінію, від найменшого до найбільшого. own — номер кільця, якщо лінія — це воно саме.
    fn around(&self, line: &[Pt], b: Bounds, own: Option<usize>) -> Vec<u32> {
        let rings = &self.rings;
        let mut v: Vec<_> = self
            .cover
            .at(line[0])
            .filter(|&k| own.is_none_or(|i| k != i && (rings[k].area, k) > (rings[i].area, i)) && rings[k].bounds.contains(b.min, 1e-6) && self.holds(k, line, b))
            .map(|k| k as u32)
            .collect();
        v.sort_by(|a, b| rings[*a as usize].area.total_cmp(&rings[*b as usize].area));
        v
    }
    /// Хто охоплює незамкнену фігуру.
    fn around_object(&self, doc: &Document, i: usize) -> Vec<u32> {
        let line = doc.objects[i].shape.flatten(0.1);
        doc.objects[i].shape.bounds().filter(|_| line.len() > 1).map_or(vec![], |b| self.around(&line, b, None))
    }
}

/// Скільки контурів від'єднаються раніше, ніж зроблено все в них, на будь-якій глибині.
/// Об'єкти стоять у порядку різання; through — чи ріже об'єкт наскрізь.
pub(crate) fn early(doc: &Document, through: &[bool]) -> usize {
    let mut skip = vec![false; doc.objects.len()];
    duplicates(doc).into_iter().for_each(|(i, _)| skip[i] = true);
    let nest = Nest::new(doc, &skip);
    let done = |r: &Ring| r.objects.iter().copied().max().unwrap_or(0);
    let mut last = vec![0; nest.rings.len()];
    let mut note = |around: Vec<u32>, at: usize| around.into_iter().for_each(|k| last[k as usize] = at.max(last[k as usize]));
    for (i, r) in nest.rings.iter().enumerate() {
        note(nest.around(&r.poly, r.bounds, Some(i)), done(r));
        r.objects.iter().for_each(|&o| skip[o] = true);
    }
    for i in (0..skip.len()).filter(|&i| !skip[i]) {
        note(nest.around_object(doc, i), i);
    }
    nest.rings.iter().zip(last).filter(|(r, last)| *last > done(r) && r.objects.iter().all(|&o| through[o])).count()
}

/// Групує зовнішні контури з їхніми отворами. Шари, де use_layer = false (рамка аркуша, розміри), не враховує.
pub fn split_parts(doc: &Document, use_layer: &[bool]) -> Parts {
    let mut taken: Vec<bool> = doc.objects.iter().map(|o| !use_layer.get(o.layer).copied().unwrap_or(true)).collect();
    let mut skip = taken.clone();
    duplicates(doc).into_iter().for_each(|(i, _)| skip[i] = true);
    let nest = Nest::new(doc, &skip);
    let rings = &nest.rings;
    rings.iter().flat_map(|r| &r.objects).for_each(|&i| taken[i] = true);
    let outer: Vec<Vec<u32>> = rings.iter().enumerate().map(|(i, r)| nest.around(&r.poly, r.bounds, Some(i))).collect();
    // шар різу — той, на якому найбільший контур; на ньому контури чергуються: деталь, отвір, деталь в отворі…
    let same_layer = |i: usize| outer[i].iter().map(|&k| k as usize).filter(move |&k| rings[k].layer == rings[i].layer);
    let cuts = |i: usize| outer[i].last().is_none_or(|&top| rings[top as usize].layer == rings[i].layer);
    let part: Vec<bool> = (0..rings.len()).map(|i| cuts(i) && same_layer(i).count().is_multiple_of(2)).collect();

    let mut out = Parts::default();
    let mut number = HashMap::new();
    for i in (0..rings.len()).filter(|i| part[*i]) {
        number.insert(i, out.parts.len());
        out.parts.push(Part { outline: rings[i].objects.clone(), holes: vec![], inner: vec![], bounds: rings[i].bounds });
    }
    for i in (0..rings.len()).filter(|i| !part[*i]) {
        let Some(home) = outer[i].iter().find_map(|&k| number.get(&(k as usize))) else {
            out.loose.extend(&rings[i].objects);
            continue;
        };
        let home = &mut out.parts[*home];
        if cuts(i) { home.holes.push(rings[i].objects.clone()) } else { home.inner.extend(&rings[i].objects) }
    }
    for i in (0..doc.objects.len()).filter(|&i| !taken[i]) {
        let home = nest.around_object(doc, i).iter().find_map(|&k| number.get(&(k as usize)).copied());
        // дубль зовнішнього контуру теж належить деталі, хоч і лежить на її межі
        match home {
            Some(n) => out.parts[n].inner.push(i),
            None => out.loose.push(i),
        }
    }
    out
}

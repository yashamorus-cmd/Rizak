use crate::contour::{area, contours, duplicates, inside, outline};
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

/// Групує зовнішні контури з їхніми отворами. Шари, де use_layer = false (рамка аркуша, розміри), не враховує.
pub fn split_parts(doc: &Document, use_layer: &[bool]) -> Parts {
    let off: Vec<bool> = doc.objects.iter().map(|o| !use_layer.get(o.layer).copied().unwrap_or(true)).collect();
    let mut skip = off.clone();
    duplicates(doc).into_iter().for_each(|(i, _)| skip[i] = true);
    let mut taken = off;
    let mut rings: Vec<Ring> = vec![];
    for c in contours(doc, &skip).into_iter().filter(|c| c.closed) {
        let objects: Vec<_> = c.parts.iter().map(|p| p.0).collect();
        // у величезних кіл 0,01 мм — це тисячі точок, тож точність відносна
        let size = objects.iter().filter_map(|&i| doc.objects[i].shape.bounds()).map(|b| b.width().max(b.height())).fold(0.0, f64::max);
        let poly = outline(doc, &c, (size * 1e-5).max(0.01));
        let area = area(&poly);
        if let Some(bounds) = Bounds::of(poly.iter().copied()).filter(|_| area > 1e-6) {
            objects.iter().for_each(|&i| taken[i] = true);
            rings.push(Ring { layer: doc.objects[objects[0]].layer, objects, poly, bounds, area });
        }
    }
    let rings = &rings;
    let mut cover = Cover::default();
    rings.iter().enumerate().for_each(|(i, r)| cover.add(r.bounds, i));
    // хто охоплює лінію, від найменшого до найбільшого
    let tests = Cell::new(0);
    let held = |k: usize, line: &[Pt], b: Bounds| {
        tests.set(tests.get() + 200 + line.len().min(9) * rings[k].poly.len());
        tests.get() < MAX_TESTS && holds(&rings[k], line, b)
    };
    let around = |line: &[Pt], b: Bounds, own: Option<usize>| -> Vec<u32> {
        let mut v: Vec<_> = cover
            .at(line[0])
            .filter(|&k| own.is_none_or(|i| k != i && (rings[k].area, k) > (rings[i].area, i)) && rings[k].bounds.contains(b.min, 1e-6) && held(k, line, b))
            .map(|k| k as u32)
            .collect();
        v.sort_by(|a, b| rings[*a as usize].area.total_cmp(&rings[*b as usize].area));
        v
    };
    let outer: Vec<Vec<u32>> = rings.iter().enumerate().map(|(i, r)| around(&r.poly, r.bounds, Some(i))).collect();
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
        let line = doc.objects[i].shape.flatten(0.1);
        let home = doc.objects[i].shape.bounds().filter(|_| line.len() > 1).and_then(|b| around(&line, b, None).iter().find_map(|&k| number.get(&(k as usize)).copied()));
        // дубль зовнішнього контуру теж належить деталі, хоч і лежить на її межі
        match home {
            Some(n) => out.parts[n].inner.push(i),
            None => out.loose.push(i),
        }
    }
    out
}

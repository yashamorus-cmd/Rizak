//! Розкладка деталей на аркуші. Спершу швидко за габаритами (MaxRects), потім за справжньою формою: деталь ріжемо на трапеції
//! з вертикальними боками, і для кожного x точно відомо, на які y стати не можна. Місце шукаємо «знизу-зліва».
use crate::contour::{Contour, area, inside, outline};
use crate::{Affine, Bounds, Document, Object, Part, Parts, Pt, Shape, pt, tf, tr};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// Дотик не є перетином, мм.
const TOUCH: f64 = 1e-7;
const MAX_COPIES: usize = 100_000;
/// Стільки кутів пробуємо за формою.
const MAX_TURNS: usize = 24;
/// Операцій за секунду ліміту: з запасом, щоб пошук закінчувався за лічильником (однаково щоразу), а не за годинником.
const RATE: f64 = if cfg!(debug_assertions) { 1e6 } else { 1.5e7 };

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turns {
    None,
    /// 0° і 180°.
    Half,
    /// Кратні 90°.
    Quarter,
    /// Довільний крок у градусах, від 0,1.
    Step(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct NestOptions {
    pub width: f64,
    pub height: f64,
    /// Поле від краю аркуша.
    pub margin: f64,
    /// Проміжок між деталями.
    pub gap: f64,
    pub turns: Turns,
    /// Копій кожної деталі (за номером у Parts::parts); кого немає в списку — одна.
    pub copies: Vec<usize>,
    /// Класти дрібні деталі в отвори більших (лише за формою).
    pub in_holes: bool,
    /// Шукати за справжньою формою; false — лише за габаритами.
    pub by_shape: bool,
    /// Ліміт часу, с.
    pub seconds: f64,
}

impl Default for NestOptions {
    fn default() -> Self {
        NestOptions { width: 1000.0, height: 600.0, margin: 5.0, gap: 2.0, turns: Turns::Quarter, copies: vec![], in_holes: false, by_shape: true, seconds: 3.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub part: usize,
    pub copy: usize,
    pub sheet: usize,
    /// Поворот у градусах, один із дозволених.
    pub angle: f64,
    /// З координат креслення в координати аркуша (0,0 — його лівий нижній кут).
    pub at: Affine,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheet {
    pub parts: usize,
    /// Площа деталей без отворів, мм².
    pub area: f64,
    /// Заповнення аркуша, %.
    pub fill: f64,
    /// Габарит зайнятої частини в координатах аркуша.
    pub bounds: Bounds,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nested {
    /// За номером деталі й копії.
    pub placed: Vec<Placement>,
    /// Номери деталей, більших за аркуш.
    pub too_big: Vec<usize>,
    /// Від найповнішого; останній — найвільніший.
    pub sheets: Vec<Sheet>,
    /// Площа всіх розкладених деталей без отворів, мм².
    pub area: f64,
    /// Переміг пошук за формою, а не за габаритами.
    pub by_shape: bool,
    /// Пошук зупинив користувач або годинник: це найкраще з устигнутого, повтор може дати інше.
    pub interrupted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NestedDoc {
    /// Спершу об'єкти kept, далі деталі в порядку Nested::placed (об'єкти кожної — за номером).
    pub doc: Document,
    /// Де в документі лежать аркуші.
    pub sheets: Vec<Bounds>,
    /// Номери об'єктів старого документа, що лишилися на місці: поза деталями, завеликі, з нулем копій, з вимкнених шарів.
    pub kept: Vec<usize>,
}

fn objects(p: &Part) -> Vec<usize> {
    let mut v: Vec<_> = p.outline.iter().chain(p.holes.iter().flatten()).chain(&p.inner).copied().collect();
    v.sort_unstable();
    v
}

/// Розкладає деталі. progress отримує частку 0..1 і повертає false, щоб зупинити.
pub fn nest(doc: &Document, parts: &Parts, o: &NestOptions, mut progress: impl FnMut(f64) -> bool) -> Result<Nested, String> {
    let good = |v: f64, name: &str| if v.is_finite() && (0.0..1e7).contains(&v) { Ok(v) } else { Err(tf!("Неправильне значення: {}", name)) };
    let (margin, gap) = (good(o.margin, tr("поле від краю"))?, good(o.gap, tr("проміжок"))?);
    let room = pt(good(o.width, tr("ширина аркуша"))? - 2.0 * margin, good(o.height, tr("висота аркуша"))? - 2.0 * margin);
    if o.width <= 0.0 || o.height <= 0.0 {
        return Err(tr("Розмір аркуша має бути більший за нуль").into());
    }
    if room.x <= 0.0 || room.y <= 0.0 {
        return Err(tr("Поля більші за аркуш").into());
    }
    if o.seconds.is_nan() || o.seconds < 0.0 {
        return Err(tr("Неправильний ліміт часу").into());
    }
    let angles: Vec<f64> = match o.turns {
        Turns::None => vec![0.0],
        Turns::Half => vec![0.0, 180.0],
        Turns::Quarter => vec![0.0, 90.0, 180.0, 270.0],
        Turns::Step(s) if (0.1..=360.0).contains(&s) => (0..3600).map(|i| i as f64 * s).take_while(|a| *a < 360.0 - 1e-9).collect(),
        Turns::Step(_) => return Err(tr("Крок повороту — від 0,1° до 360°").into()),
    };
    let copies = |i: usize| o.copies.get(i).copied().unwrap_or(1);
    if (0..parts.parts.len()).try_fold(0usize, |n, i| n.checked_add(copies(i))).is_none_or(|n| n > MAX_COPIES) {
        return Err(tf!("Забагато копій: можна до {}", MAX_COPIES));
    }
    if parts.parts.iter().any(|p| p.outline.is_empty() || objects(p).iter().any(|&i| i >= doc.objects.len())) {
        return Err(tr("Список деталей не від цього креслення").into());
    }
    let limit = Duration::from_secs_f64(o.seconds.min(86400.0));
    let mut meter = Meter { ops: 0, budget: o.seconds.min(86400.0) * RATE, start: Instant::now(), limit, progress: &mut progress, shown: 0.0, stopped: false, late: false };

    let mut out = Nested::default();
    let mut kinds: Vec<Kind> = vec![];
    // (копії однієї форми, зсув креслення) для кожної деталі
    let mut queue: Vec<Vec<(usize, usize, Pt)>> = vec![];
    let used: Vec<usize> = (0..parts.parts.len()).filter(|&i| copies(i) > 0).collect();
    let nets: Vec<_> = used.iter().map(|&i| net_area(doc, &parts.parts[i])).collect();
    let least = nets.iter().map(|a| a.0).fold(f64::INFINITY, f64::min);
    for (&i, &(_, net)) in used.iter().zip(&nets) {
        if !(meter.progress)(0.0) {
            return Err(tr("Розкладку скасовано").into());
        }
        let (mut kind, anchor) = Kind::new(doc, &parts.parts[i], net, o.in_holes.then_some(least));
        let twin = kinds.iter().position(|k| k.same(&kind)).unwrap_or_else(|| {
            kind.choose_turns(&angles, room);
            kinds.push(kind);
            queue.push(vec![]);
            kinds.len() - 1
        });
        if kinds[twin].turns.is_empty() {
            out.too_big.push(i);
        } else {
            queue[twin].extend((0..copies(i)).map(|c| (i, c, anchor)));
        }
    }
    let items: Vec<usize> = queue.iter().enumerate().flat_map(|(k, q)| std::iter::repeat_n(k, q.len())).collect();
    if items.is_empty() {
        return Ok(out);
    }
    let best = search(&mut kinds, &items, room, gap, o.by_shape, &mut meter)?;
    out.by_shape = best.by_shape;
    out.interrupted = meter.stopped || meter.late;
    queue.iter_mut().for_each(|q| q.reverse());
    for (sheet, spots) in best.sheets.iter().enumerate() {
        let area = spots.iter().map(|s| kinds[s.kind].area).sum::<f64>();
        let b = extent(&kinds, spots);
        let shift = pt(margin, margin);
        out.sheets.push(Sheet { parts: spots.len(), area, fill: 100.0 * area / (o.width * o.height), bounds: Bounds { min: b.min + shift, max: b.max + shift } });
        out.area += area;
        for s in spots {
            // розкладка ставить кожен елемент items рівно раз, а items складено з цієї ж черги
            let (part, copy, anchor) = queue[s.kind].pop().unwrap();
            let t = &kinds[s.kind].turns[s.turn];
            let at = Affine::translate(s.at + shift - t.min) * t.m * Affine::translate(pt(-anchor.x, -anchor.y));
            out.placed.push(Placement { part, copy, sheet, angle: t.deg, at });
        }
    }
    out.placed.sort_by_key(|p| (p.part, p.copy));
    Ok(out)
}

/// Новий документ із розкладеними деталями. Аркуші — в ряд із відступом spacing, праворуч від усього, що лишилося на місці.
pub fn apply_nest(doc: &Document, parts: &Parts, nested: &Nested, o: &NestOptions, spacing: f64) -> NestedDoc {
    let mut moved = vec![false; doc.objects.len()];
    nested.placed.iter().flat_map(|p| objects(&parts.parts[p.part])).for_each(|i| moved[i] = true);
    let kept: Vec<usize> = (0..doc.objects.len()).filter(|&i| !moved[i]).collect();
    let mut new = Document { layers: doc.layers.clone(), objects: kept.iter().map(|&i| doc.objects[i].clone()).collect() };
    let start = match new.bounds() {
        Some(b) => pt(b.max.x + spacing, b.min.y),
        None => doc.bounds().map_or(pt(0.0, 0.0), |b| b.min),
    };
    let corner = |sheet: usize| start + pt((o.width + spacing) * sheet as f64, 0.0);
    // друга й дальші копії деталі — у власних групах; копії кількох деталей однієї групи лишаються разом
    let (mut next, mut fresh, mut placed) = (crate::next_group(doc), std::collections::HashMap::new(), vec![0usize; parts.parts.len()]);
    for p in &nested.placed {
        let m = Affine::translate(corner(p.sheet)) * p.at;
        let copy = placed[p.part];
        placed[p.part] += 1;
        for i in objects(&parts.parts[p.part]) {
            let layer = doc.objects[i].layer;
            let renew = |g: &u32| match copy {
                0 => *g,
                _ => *fresh.entry((copy, *g)).or_insert_with(|| {
                    next = next.saturating_add(1);
                    next - 1
                }),
            };
            let groups: Vec<u32> = doc.objects[i].groups.iter().map(renew).collect();
            new.objects.extend(doc.objects[i].shape.transform(&m).into_iter().map(|shape| Object { layer, shape, groups: groups.clone() }));
        }
    }
    let sheets = (0..nested.sheets.len()).map(|i| Bounds { min: corner(i), max: corner(i) + pt(o.width, o.height) }).collect();
    NestedDoc { doc: new, sheets, kept }
}

/// Лічильник роботи, годинник і зв'язок з інтерфейсом.
struct Meter<'a> {
    ops: u64,
    budget: f64,
    start: Instant,
    limit: Duration,
    progress: &'a mut dyn FnMut(f64) -> bool,
    shown: f64,
    stopped: bool,
    late: bool,
}

impl Meter<'_> {
    /// Показати поступ; false — користувач зупинив.
    fn report(&mut self) -> bool {
        let time = self.start.elapsed().as_secs_f64() / self.limit.as_secs_f64().max(1e-9);
        self.shown = (self.ops as f64 / self.budget.max(1.0)).max(time).clamp(self.shown, 1.0);
        self.stopped |= !(self.progress)(self.shown);
        !self.stopped
    }
    /// Чи можна шукати далі.
    fn go(&mut self) -> bool {
        if self.stopped || self.late || self.ops as f64 >= self.budget {
            return false;
        }
        self.late = self.start.elapsed() >= self.limit;
        !self.late && self.report()
    }
}

/// Дозволене положення: поворот m, після якого лівий нижній кут габариту — min.
struct Turn {
    deg: f64,
    m: Affine,
    min: Pt,
    size: Pt,
}

/// Різні за формою деталі. Координати — від лівого нижнього кута габариту.
struct Kind {
    outline: Vec<Shape>,
    /// Зовнішній контур проти годинникової, отвори — за нею, далі — прямокутники гравіювання, що виходить за матеріал.
    rings: Vec<Vec<Pt>>,
    /// Наскільки справжня форма може виступати за ламану.
    slack: f64,
    area: f64,
    turns: Vec<Turn>,
    solids: Vec<Solid>,
    /// Скільки turns уже перетворено на solids.
    tried: usize,
}

fn signed(ring: &[Pt]) -> f64 {
    ring.windows(2).map(|w| (w[0].x - ring[0].x) * (w[1].y - ring[0].y) - (w[1].x - ring[0].x) * (w[0].y - ring[0].y)).sum::<f64>() / 2.0
}

fn cross(a: Pt, b: Pt) -> f64 {
    a.x * b.y - a.y * b.x
}

/// Ламана контуру; об'єкти йдуть у порядку обходу, а напрям кожного визначаємо за сусідом.
fn ring(doc: &Document, ids: &[usize], tol: f64) -> Vec<Pt> {
    let ends: Vec<_> = ids.iter().map(|&i| doc.objects[i].shape.ends()).collect();
    let near = |p: Pt, e: Option<(Pt, Pt)>| e.map_or(0.0, |(a, b)| p.dist(a).min(p.dist(b)));
    let mut last = ends[0].map(|(a, b)| if near(a, *ends.get(1).unwrap_or(&None)) < near(b, *ends.get(1).unwrap_or(&None)) { b } else { a });
    let mut parts = vec![];
    for (&i, e) in ids.iter().zip(&ends) {
        let back = e.zip(last).is_some_and(|((a, b), l)| l.dist(b) < l.dist(a));
        last = e.map(|(a, b)| if back { a } else { b });
        parts.push((i, back));
    }
    outline(doc, &Contour { parts, closed: true }, tol)
}

/// Площа за контуром і без отворів.
fn net_area(doc: &Document, p: &Part) -> (f64, f64) {
    let whole = area(&ring(doc, &p.outline, 0.01));
    let holes: f64 = p.holes.iter().filter(|h| !h.is_empty()).map(|h| area(&ring(doc, h, 0.01))).sum();
    (whole, (whole - holes).max(0.0))
}

/// Менше точок із відхиленням до tol (Дуглас — Пекер).
fn simplify(p: &[Pt], tol: f64) -> Vec<Pt> {
    let far = (0..p.len()).max_by(|&a, &b| p[a].dist(p[0]).total_cmp(&p[b].dist(p[0]))).unwrap_or(0);
    let mut keep = vec![false; p.len()];
    [0, far, p.len() - 1].into_iter().for_each(|i| keep[i] = true);
    let mut todo = vec![(0, far), (far, p.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let worst = (a + 1..b).map(|i| (p[i].dist_to_segment(p[a], p[b]), i)).max_by(|x, y| x.0.total_cmp(&y.0));
        if let Some((_, i)) = worst.filter(|w| w.0 > tol) {
            keep[i] = true;
            todo.extend([(a, i), (i, b)]);
        }
    }
    p.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

fn hull(points: &[Pt]) -> Vec<Pt> {
    let mut p = points.to_vec();
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let half = |it: &mut dyn Iterator<Item = &Pt>| {
        let mut h: Vec<Pt> = vec![];
        for &q in it {
            while h.len() > 1 && cross(h[h.len() - 1] - h[h.len() - 2], q - h[h.len() - 1]) <= 0.0 {
                h.pop();
            }
            h.push(q);
        }
        h
    };
    let mut h = half(&mut p.iter());
    h.pop();
    h.extend(half(&mut p.iter().rev()));
    h
}

fn rotation(deg: f64) -> Affine {
    // кратні 90° — без похибки синуса
    let (s, c) = match deg {
        0.0 => (0.0, 1.0),
        90.0 => (1.0, 0.0),
        180.0 => (0.0, -1.0),
        270.0 => (-1.0, 0.0),
        _ => deg.to_radians().sin_cos(),
    };
    Affine { a: c, b: s, c: -s, d: c, e: 0.0, f: 0.0 }
}

impl Kind {
    /// least — площа найменшої деталі: у менший отвір нічого не покласти. None — отвори не використовуємо.
    fn new(doc: &Document, part: &Part, area: f64, least: Option<f64>) -> (Kind, Pt) {
        let shape = |i: &usize| &doc.objects[*i].shape;
        let size = pt(part.bounds.width(), part.bounds.height()).len();
        let straight = |s: &Shape| matches!(s, Shape::Line { .. }) || matches!(s, Shape::Path { v, .. } if v.iter().all(|v| v.bulge == 0.0));
        let tol = (size / 1000.0).clamp(0.02, 0.2);
        let mut rings = vec![ring(doc, &part.outline, tol / 4.0)];
        if let Some(least) = least {
            rings.extend(part.holes.iter().filter(|h| !h.is_empty()).map(|h| ring(doc, h, tol / 4.0)).filter(|r| signed(r).abs() >= least * (1.0 - 1e-6)));
        }
        let count: usize = rings.iter().map(Vec::len).sum();
        let exact = count <= 200 && part.outline.iter().chain(part.holes.iter().flatten()).map(shape).all(straight);
        if !exact {
            rings.iter_mut().for_each(|r| *r = simplify(r, tol / 2.0));
        }
        for (i, r) in rings.iter_mut().enumerate() {
            if (signed(r) > 0.0) != (i == 0) {
                r.reverse();
            }
        }
        // контур, що перетинає сам себе: беремо опуклу оболонку
        let full: f64 = trapezoids(&rings[..1], |w| w != 0).iter().map(|t| (t.x1 - t.x0) * (t.hi + t.hi_k * (t.x1 - t.x0) / 2.0 - t.lo - t.lo_k * (t.x1 - t.x0) / 2.0)).sum();
        if (full - signed(&rings[0])).abs() > 0.01 * full {
            rings = vec![hull(&rings[0])];
        }
        let strays: Vec<_> = part.inner.iter().map(shape).filter(|s| strays(&rings, s, size)).filter_map(Shape::bounds).collect();
        rings.extend(strays.iter().map(|b| vec![b.min, pt(b.max.x, b.min.y), b.max, pt(b.min.x, b.max.y), b.min]));

        let shapes = || part.outline.iter().map(shape);
        let points = Bounds::of(rings.iter().flatten().copied()).unwrap_or(part.bounds);
        let anchor = shapes().filter_map(Shape::bounds).fold(points, Bounds::union).min;
        let m = Affine::translate(pt(-anchor.x, -anchor.y));
        rings.iter_mut().flatten().for_each(|p| *p = m.apply(*p));
        let slack = if exact { 0.0 } else { 0.75 * tol };
        (Kind { outline: shapes().flat_map(|s| s.transform(&m)).collect(), rings, slack, area, turns: vec![], solids: vec![], tried: 0 }, anchor)
    }

    fn same(&self, o: &Kind) -> bool {
        let close = |a: &Pt, b: &Pt| (a.x - b.x).abs() < TOUCH && (a.y - b.y).abs() < TOUCH;
        self.rings.len() == o.rings.len()
            && self.outline.len() == o.outline.len()
            && (self.area - o.area).abs() < 1e-6 * self.area.max(1.0)
            && self.slack == o.slack
            && self.rings.iter().zip(&o.rings).all(|(a, b)| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| close(a, b)))
    }

    fn turned(&self, deg: f64) -> Turn {
        let m = rotation(deg);
        // точки є: без них у choose_turns не знайшлося б жодного кута
        let points = Bounds::of(self.rings.iter().flatten().map(|p| m.apply(*p))).unwrap();
        let pad = |s: &Shape| if matches!(s, Shape::Spline(_)) { 1e-3 } else { 0.0 };
        let b = self
            .outline
            .iter()
            .flat_map(|s| s.transform(&m))
            .filter_map(|s| s.bounds().map(|b| Bounds { min: b.min - pt(pad(&s), pad(&s)), max: b.max + pt(pad(&s), pad(&s)) }))
            .fold(points, Bounds::union);
        Turn { deg, m, min: b.min, size: b.max - b.min }
    }

    /// Кути, під якими деталь уміщається: спершу з найменшим габаритом і кратні йому чверті, далі рівномірно решта.
    fn choose_turns(&mut self, angles: &[f64], room: Pt) {
        let fits = |s: Pt| s.x <= room.x + TOUCH && s.y <= room.y + TOUCH;
        let round = self.rings.len() == 1 && matches!(self.outline[..], [Shape::Circle { .. }]);
        let angles = if round { &angles[..1] } else { angles };
        let h = hull(&self.rings.concat());
        let sizes = angles.iter().filter_map(|&a| {
            let m = rotation(a);
            let b = Bounds::of(h.iter().map(|p| m.apply(*p)))?;
            fits(b.max - b.min).then_some((a, b.width() * b.height()))
        });
        let mut rest: Vec<(f64, f64)> = sizes.collect();
        let least = rest.iter().map(|r| r.1).fold(f64::INFINITY, f64::min);
        let Some(first) = rest.iter().find(|r| r.1 <= least * (1.0 + 1e-9)).map(|r| r.0) else { return };
        let mut chosen = vec![];
        for quarter in [0.0, 180.0, 90.0, 270.0] {
            if let Some(i) = rest.iter().position(|r| ((r.0 - first - quarter + 180.0).rem_euclid(360.0) - 180.0).abs() < 1e-6) {
                chosen.push(rest.remove(i).0);
            }
        }
        let more = (MAX_TURNS - chosen.len()).min(rest.len());
        chosen.extend((0..more).map(|i| rest[i * rest.len() / more].0));
        self.turns = chosen.iter().map(|&a| self.turned(a)).filter(|t| fits(t.size)).collect();
        if self.turns.is_empty() {
            self.turns = rest.iter().map(|r| self.turned(r.0)).filter(|t| fits(t.size)).take(MAX_TURNS).collect();
        }
    }

    /// Готує форму під перші count кутів; однакові після повороту (квадрат, круг) не повторює.
    fn prepare(&mut self, count: usize, gap: f64) {
        while self.tried < count.min(self.turns.len()) {
            let t = &self.turns[self.tried];
            let place = |p: &Pt| t.m.apply(*p) - t.min;
            let rings: Vec<Vec<Pt>> = self.rings.iter().map(|r| r.iter().map(place).collect()).collect();
            let s = Solid::new(&rings, gap / 2.0 + self.slack, self.tried, t.size);
            if !self.solids.iter().any(|o| o.same(&s)) {
                self.solids.push(s);
            }
            self.tried += 1;
        }
    }
}

/// Чи виходить лінія за матеріал: у використовуваний отвір або за контур.
fn strays(rings: &[Vec<Pt>], s: &Shape, size: f64) -> bool {
    let step = (size / 100.0).max(0.2);
    let line = s.flatten(0.1);
    let probes = line.windows(2).flat_map(|w| {
        let n = (w[0].dist(w[1]) / step).ceil().clamp(1.0, 200.0) as usize;
        (0..=n).map(move |i| w[0] + (w[1] - w[0]) * (i as f64 / n as f64))
    });
    let near = |p: Pt| rings.iter().any(|r| r.windows(2).any(|w| p.dist_to_segment(w[0], w[1]) < 0.25));
    probes.into_iter().any(|p| (!inside(&rings[0], p) || rings[1..].iter().any(|r| inside(r, p))) && !near(p))
}

/// Трапеція: x0..x1, низ lo + lo_k·(x − x0), верх hi + hi_k·(x − x0).
#[derive(Clone, Copy)]
struct Trapezoid {
    x0: f64,
    x1: f64,
    lo: f64,
    lo_k: f64,
    hi: f64,
    hi_k: f64,
}

/// Ділить область, де число обертів контурів задовольняє fill, на трапеції; за x0.
fn trapezoids(rings: &[Vec<Pt>], fill: impl Fn(i32) -> bool) -> Vec<Trapezoid> {
    let mut edges: Vec<(Pt, Pt, i32)> = rings.iter().flat_map(|r| r.windows(2)).map(|w| if w[0].x < w[1].x { (w[0], w[1], 1) } else { (w[1], w[0], -1) }).collect();
    let mut xs: Vec<f64> = edges.iter().flat_map(|e| [e.0.x, e.1.x]).collect();
    edges.retain(|e| e.1.x - e.0.x > 1e-9);
    edges.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let slope = |e: &(Pt, Pt, i32)| (e.1.y - e.0.y) / (e.1.x - e.0.x);
    let y = |e: &(Pt, Pt, i32), x: f64| e.0.y + slope(e) * (x - e.0.x);
    for (i, a) in edges.iter().enumerate() {
        for b in edges[i + 1..].iter().take_while(|b| b.0.x < a.1.x) {
            if a.0.y.max(a.1.y) < b.0.y.min(b.1.y) || b.0.y.max(b.1.y) < a.0.y.min(a.1.y) {
                continue;
            }
            let (l, r) = (b.0.x, a.1.x.min(b.1.x));
            let (p, q) = (y(a, l) - y(b, l), y(a, r) - y(b, r));
            if p * q < 0.0 {
                xs.push(l + (r - l) * p / (p - q));
            }
        }
    }
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| *a - *b < 1e-9);
    let (mut out, mut next, mut active): (Vec<Trapezoid>, usize, Vec<usize>) = (vec![], 0, vec![]);
    // трапеції попередньої смуги: (нижнє ребро, верхнє, номер)
    let mut open: Vec<(usize, usize, usize)> = vec![];
    for w in xs.windows(2) {
        let mid = (w[0] + w[1]) * 0.5;
        while next < edges.len() && edges[next].0.x < mid {
            active.push(next);
            next += 1;
        }
        active.retain(|&e| edges[e].1.x > mid);
        active.sort_by(|&a, &b| y(&edges[a], mid).total_cmp(&y(&edges[b], mid)));
        let (mut wind, mut from, mut now) = (0, None, vec![]);
        for &e in &active {
            wind += edges[e].2;
            match (from, fill(wind)) {
                (None, true) => from = Some(e),
                (Some(lo), false) => {
                    from = None;
                    let n = match open.iter().find(|t| (t.0, t.1) == (lo, e)) {
                        Some(t) => t.2,
                        None => {
                            let (a, b) = (&edges[lo], &edges[e]);
                            out.push(Trapezoid { x0: w[0], x1: w[1], lo: y(a, w[0]), lo_k: slope(a), hi: y(b, w[0]), hi_k: slope(b) });
                            out.len() - 1
                        }
                    };
                    out[n].x1 = w[1];
                    now.push((lo, e, n));
                }
                _ => {}
            }
        }
        open = now;
    }
    out
}

/// Розширює область ліворуч від контурів на d; зайві петлі потім відкидає число обертів. solid — це матеріал, а не отвір.
fn inflate(ring: &[Pt], d: f64, solid: bool) -> Vec<Pt> {
    let mut p: Vec<Pt> = vec![];
    ring.iter().for_each(|q| {
        if p.last().is_none_or(|l| l.dist(*q) > 1e-6) {
            p.push(*q)
        }
    });
    while p.len() > 1 && p[0].dist(p[p.len() - 1]) <= 1e-6 {
        p.pop();
    }
    let n = p.len();
    if n < 3 {
        // тонша за мікрон — просто смужка; такий отвір зникає
        let Some(b) = Bounds::of(ring.iter().copied()).filter(|_| solid) else { return vec![] };
        let (a, z) = (b.min - pt(d, d), b.max + pt(d, d));
        return vec![a, pt(z.x, a.y), z, pt(a.x, z.y), a];
    }
    let mut out = vec![];
    for i in 0..n {
        let (a, v, b) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
        let (u, w) = (v - a, b - v);
        let turn = cross(u, w).atan2(u.dot(w));
        let normal = pt(u.y, -u.x).angle();
        let short = u.len().min(w.len());
        if turn >= 0.0 || turn > -1.0 && short > 2.02 * d * (-turn / 2.0).tan() {
            // дуга навколо кута — описаною ламаною, щоб проміжок не зменшився
            let k = (turn / std::f64::consts::FRAC_PI_4 - 1e-9).ceil().max(1.0);
            let r = d / (turn / (2.0 * k)).cos();
            out.extend((0..k as usize).map(|j| v + Pt::polar(normal + turn * (j as f64 + 0.5) / k) * r));
        } else {
            out.extend([v + Pt::polar(normal) * d, v, v + Pt::polar(normal + turn) * d]);
        }
    }
    out.push(out[0]);
    out
}

/// Деталь під певним кутом, розширена на половину проміжку. Габарит самої деталі — від (0,0) до size.
struct Solid {
    turn: usize,
    size: Pt,
    body: Vec<Trapezoid>,
    /// Найбільший x1 серед перших i + 1 трапецій.
    reach: Vec<f64>,
    bounds: Bounds,
    /// x лівих і правих прямовисних країв та середин отворів: там імовірний щільний дотик.
    left: Vec<f64>,
    right: Vec<f64>,
    holes: Vec<f64>,
}

impl Solid {
    fn new(rings: &[Vec<Pt>], grow: f64, turn: usize, size: Pt) -> Solid {
        // перший контур — завжди матеріал: у тоненької голки знак площі після повороту залежить від округлення
        let widen = |(i, r): (usize, &Vec<Pt>)| inflate(r, grow, i == 0 || signed(r) >= 0.0);
        let grown: Vec<Vec<Pt>> = if grow > 0.0 { rings.iter().enumerate().map(widen).collect() } else { rings.to_vec() };
        let body = trapezoids(&grown, |w| w > 0);
        let mut far = f64::NEG_INFINITY;
        let reach = body.iter().map(|t| (far = far.max(t.x1), far).1).collect();
        let bounds = Bounds::of(grown.iter().flatten().copied()).unwrap();
        let mut edges: Vec<(f64, f64)> = grown.iter().flat_map(|r| r.windows(2)).filter(|w| (w[0].x - w[1].x).abs() < 1e-6).map(|w| (w[1].y - w[0].y, w[0].x)).collect();
        edges.retain(|e| e.0.abs() > 0.05 * size.y);
        edges.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
        let sides = |up: bool, end: f64| {
            let mut v = vec![end];
            for e in edges.iter().filter(|e| (e.0 > 0.0) == up) {
                if v.len() < 5 && v.iter().all(|x| (x - e.1).abs() > 1e-6) {
                    v.push(e.1);
                }
            }
            v
        };
        let holes = rings[1..].iter().filter(|r| signed(r) < 0.0).take(8).filter_map(|r| Bounds::of(r.iter().copied())).map(|b| b.center().x).collect();
        Solid { turn, size, body, reach, left: sides(false, bounds.min.x), right: sides(true, bounds.max.x), bounds, holes }
    }

    fn same(&self, o: &Solid) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() < TOUCH;
        self.body.len() == o.body.len()
            && self.body.iter().zip(&o.body).all(|(a, b)| {
                let (w, v) = (a.x1 - a.x0, b.x1 - b.x0);
                near(a.x0, b.x0)
                    && near(a.x1, b.x1)
                    && near(a.lo, b.lo)
                    && near(a.hi, b.hi)
                    && near(a.lo + a.lo_k * w, b.lo + b.lo_k * v)
                    && near(a.hi + a.hi_k * w, b.hi + b.hi_k * v)
            })
    }

    /// Проміжки y, на яких o зі зсувом (dx, y) перетинає цю деталь; дотик не рахується. Повертає кількість роботи.
    fn blocks(&self, o: &Solid, dx: f64, base: f64, from: f64, out: &mut Vec<(f64, f64)>) -> u64 {
        let (mut start, mut ops) = (0, 0);
        for b in &o.body {
            let (l0, r0) = (b.x0 + dx, b.x1 + dx);
            while start < self.reach.len() && self.reach[start] <= l0 {
                start += 1;
            }
            for a in &self.body[start..] {
                if a.x0 >= r0 {
                    break;
                }
                ops += 1;
                let (l, r) = (a.x0.max(l0), a.x1.min(r0));
                if r - l <= TOUCH {
                    continue;
                }
                let (al, ar, bl, br) = (l - a.x0, r - a.x0, l - l0, r - l0);
                let hi = (a.hi + a.hi_k * al - b.lo - b.lo_k * bl).max(a.hi + a.hi_k * ar - b.lo - b.lo_k * br) + base;
                if hi > from + TOUCH {
                    let lo = (a.lo + a.lo_k * al - b.hi - b.hi_k * bl).min(a.lo + a.lo_k * ar - b.hi - b.hi_k * br) + base;
                    out.push((lo, hi));
                }
            }
        }
        ops
    }
}

#[derive(Clone, Copy)]
struct Spot {
    kind: usize,
    turn: usize,
    /// Лівий нижній кут габариту деталі без проміжку, від поля аркуша.
    at: Pt,
}

struct Layout {
    sheets: Vec<Vec<Spot>>,
    /// Аркушів і площа габариту на останньому: менше — краще.
    score: (usize, f64),
    by_shape: bool,
}

/// Аркуш додають лише разом із першою деталлю, тож порожніх spots не буває.
fn extent(kinds: &[Kind], spots: &[Spot]) -> Bounds {
    spots.iter().map(|s| Bounds { min: s.at, max: s.at + kinds[s.kind].turns[s.turn].size }).reduce(Bounds::union).unwrap()
}

impl Layout {
    fn new(kinds: &[Kind], mut sheets: Vec<Vec<Spot>>, by_shape: bool) -> Layout {
        let full = |s: &Vec<Spot>| s.iter().map(|s| kinds[s.kind].area).sum::<f64>();
        sheets.sort_by(|a, b| full(b).total_cmp(&full(a)));
        let last = extent(kinds, sheets.last().unwrap());
        Layout { score: (sheets.len(), last.width() * last.height()), sheets, by_shape }
    }
    fn better(&self, o: &Layout) -> bool {
        self.score.0 < o.score.0 || self.score.0 == o.score.0 && self.score.1 < o.score.1 * (1.0 - 1e-9)
    }
}

fn search(kinds: &mut [Kind], items: &[usize], room: Pt, gap: f64, by_shape: bool, meter: &mut Meter) -> Result<Layout, String> {
    let by = |f: &dyn Fn(&Kind) -> f64| {
        let keys: Vec<f64> = kinds.iter().map(|k| if k.turns.is_empty() { 0.0 } else { f(k) }).collect();
        let mut v = items.to_vec();
        v.sort_by(|&a, &b| keys[b].total_cmp(&keys[a]).then(a.cmp(&b)));
        v
    };
    let size = |k: &Kind| k.turns[0].size;
    let orders = [by(&|k| size(k).x * size(k).y), by(&|k| size(k).x.max(size(k).y)), by(&|k| size(k).x + size(k).y), by(&|k| size(k).x.min(size(k).y))];

    let mut best: Option<Layout> = None;
    let total: f64 = items.iter().map(|&k| kinds[k].area).sum();
    // меншого габариту на останньому аркуші не буває
    let ideal = |l: &Layout| l.score.1 <= (total - (l.score.0 - 1) as f64 * room.x * room.y) * (1.0 + 1e-6);
    for run in 0..12 {
        let sheets = pack_rects(kinds, &orders[run % 4], room, gap, run / 4, best.is_none(), meter);
        if meter.stopped && best.is_none() {
            return Err(tr("Розкладку скасовано").into());
        }
        let Some(l) = sheets.map(|s| Layout::new(kinds, s, false)) else { break };
        if best.as_ref().is_none_or(|b| l.better(b)) {
            best = Some(l);
        }
    }
    // перший прохід обов'язковий: він закінчується розкладкою або скасуванням вище
    let mut best = best.unwrap();
    if !by_shape {
        return Ok(best);
    }

    // кілька правил і порядків, далі — випадкові перестановки найкращого порядку (зерно стале)
    let mut found: Option<(Layout, Vec<usize>, usize)> = None;
    let (mut seed, mut stale) = (0x9E37_79B9_7F4A_7C15u64, 0);
    let mut random = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 33) as usize % n
    };
    let mut rich = true;
    // перший прохід за формою обмежує лише годинник: інакше велика робота лишилася б без нього
    let budget = std::mem::replace(&mut meter.budget, f64::INFINITY);
    for run in 0usize.. {
        if stale > 200 || ideal(&best) || !meter.go() {
            break;
        }
        let (order, rule): (Vec<usize>, usize) = match &found {
            Some((_, order, rule)) if run >= 15 => {
                let mut order = order.clone();
                for _ in 0..=random(3) {
                    let (a, b) = (random(order.len()), random(order.len()));
                    if random(2) == 0 {
                        order.swap(a, b);
                    } else {
                        let k = order.remove(a.max(b));
                        order.insert(a.min(b), k);
                    }
                }
                (order, if random(4) == 0 { random(3) } else { *rule })
            }
            _ => (orders[(run / 3).saturating_sub(1) % 4].clone(), (run + 2) % 3),
        };
        // спершу грубо: великій роботі докладний прохід може не вистачити ліміту
        let before = meter.ops;
        let effort = if run >= 3 && rich { Effort { turns: MAX_TURNS, steps: 48, sides: 5 } } else { Effort { turns: 4, steps: 16, sides: 1 } };
        let Some(sheets) = pack_shapes(kinds, &order, room, gap, rule, effort, meter) else { break };
        meter.budget = budget;
        if run < 3 && (meter.ops - before) as f64 > meter.budget / 10.0 {
            rich = false;
        }
        let l = Layout::new(kinds, sheets, true);
        stale += 1;
        if l.better(&best) {
            best = Layout { sheets: l.sheets.clone(), ..l };
            stale = 0;
        }
        if found.as_ref().is_none_or(|f| !f.0.better(&l)) {
            found = Some((l, order, rule));
        }
    }
    Ok(best)
}

/// MaxRects: перелік найбільших вільних прямокутників кожного аркуша. must — довести до кінця попри ліміт часу.
fn pack_rects(kinds: &[Kind], order: &[usize], room: Pt, gap: f64, rule: usize, must: bool, meter: &mut Meter) -> Option<Vec<Vec<Spot>>> {
    // положення з різними габаритами: головні чверті, найвужче й найнижче
    let turns: Vec<Vec<usize>> = kinds
        .iter()
        .map(|k| {
            let least = |f: fn(Pt) -> f64| (0..k.turns.len()).min_by(|&a, &b| f(k.turns[a].size).total_cmp(&f(k.turns[b].size)));
            let mut v: Vec<usize> = vec![];
            for t in (0..k.turns.len().min(4)).chain(least(|s| s.x)).chain(least(|s| s.y)) {
                if v.iter().all(|&u| k.turns[u].size.dist(k.turns[t].size) > TOUCH) {
                    v.push(t);
                }
            }
            v
        })
        .collect();
    let mut sheets: Vec<(Vec<Bounds>, Vec<Spot>)> = vec![];
    // на попередніх аркушах для цієї форми вже немає місця
    let mut first = vec![0; kinds.len()];
    for &kind in order {
        if !(if must { meter.report() } else { meter.go() }) {
            return None;
        }
        let (free, at, size) = loop {
            if first[kind] == sheets.len() {
                sheets.push((vec![Bounds { min: pt(0.0, 0.0), max: room + pt(gap, gap) }], vec![]));
            }
            let (free, spots) = &mut sheets[first[kind]];
            let mut best: Option<([f64; 2], usize, Pt, Pt)> = None;
            for &t in &turns[kind] {
                let s = kinds[kind].turns[t].size + pt(gap, gap);
                for f in free.iter() {
                    let (dx, dy) = (f.width() - s.x, f.height() - s.y);
                    if dx < -TOUCH || dy < -TOUCH {
                        continue;
                    }
                    let cost = match rule {
                        0 => [f.min.y + s.y, f.min.x],
                        1 => [dx.min(dy), dx.max(dy)],
                        _ => [f.width() * f.height(), dx.min(dy)],
                    };
                    if best.is_none_or(|b| cost < b.0) {
                        best = Some((cost, t, f.min, s));
                    }
                }
            }
            meter.ops += (free.len() * turns[kind].len()) as u64;
            if let (None, true, Some(&t)) = (best, spots.is_empty(), turns[kind].first()) {
                // розмір уже перевірено, тож відмовити міг лише останній знак округлення; інакше порожні аркуші додавалися б без кінця
                best = Some(([0.0; 2], t, pt(0.0, 0.0), kinds[kind].turns[t].size + pt(gap, gap)));
            }
            match best {
                Some((_, turn, at, size)) => {
                    spots.push(Spot { kind, turn, at });
                    break (free, at, size);
                }
                None => first[kind] += 1,
            }
        };
        let (a, z) = (at, at + size);
        let mut cut = vec![];
        free.retain(|f| {
            let apart = z.x <= f.min.x + TOUCH || a.x >= f.max.x - TOUCH || z.y <= f.min.y + TOUCH || a.y >= f.max.y - TOUCH;
            if !apart {
                cut.extend([
                    Bounds { min: f.min, max: pt(a.x, f.max.y) },
                    Bounds { min: pt(z.x, f.min.y), max: f.max },
                    Bounds { min: f.min, max: pt(f.max.x, a.y) },
                    Bounds { min: pt(f.min.x, z.y), max: f.max },
                ]);
            }
            apart
        });
        cut.retain(|c| c.width() > TOUCH && c.height() > TOUCH);
        for (i, c) in cut.iter().enumerate() {
            let within = |o: &Bounds| o.contains(c.min, 0.0) && o.contains(c.max, 0.0);
            if !free.iter().any(within) && !cut[i + 1..].iter().any(within) {
                free.push(*c);
            }
        }
        meter.ops += (free.len() * cut.len()) as u64;
    }
    Some(sheets.into_iter().map(|s| s.1).collect())
}

#[derive(Clone, Copy)]
struct Effort {
    turns: usize,
    steps: usize,
    /// Скільки країв кожної деталі пробувати на дотик.
    sides: usize,
}

struct Item {
    kind: usize,
    solid: usize,
    at: Pt,
}

/// Можливі x форми на аркуші: (x, y), нижче за y місця немає. Деталі лише додаються, тож y не меншає.
#[derive(Default)]
struct Tries {
    list: Vec<(f64, f64)>,
    known: HashSet<i64>,
    /// Від скількох деталей аркуша вже додано x дотику.
    seen: usize,
}

const COLUMNS: usize = 128;

struct Board {
    items: Vec<Item>,
    area: f64,
    bounds: Option<Bounds>,
    tries: HashMap<(usize, usize), Tries>,
    /// Зайняті проміжки y на прямовисних лініях через весь аркуш: дешево відкидають більшість спроб.
    columns: Vec<Vec<(f64, f64)>>,
    pitch: f64,
}

/// Робочі списки пошуку, щоб не виділяти пам'ять щоразу.
#[derive(Default)]
struct Scratch {
    blocked: Vec<(f64, f64)>,
    /// (лінія, низ і верх деталі на ній)
    spans: Vec<(usize, f64, f64)>,
    ops: u64,
}

/// Де лінії columns перетинають деталь зі зсувом x.
fn spans(s: &Solid, x: f64, pitch: f64, out: &mut Vec<(usize, f64, f64)>) {
    out.clear();
    for t in &s.body {
        let from = ((t.x0 + x + 2.0 * TOUCH) / pitch - 0.5).ceil().max(0.0) as usize;
        for c in from..COLUMNS {
            let at = (c as f64 + 0.5) * pitch - x;
            if at >= t.x1 - 2.0 * TOUCH {
                break;
            }
            let (lo, hi) = (t.lo + t.lo_k * (at - t.x0), t.hi + t.hi_k * (at - t.x0));
            if hi - lo > 10.0 * TOUCH {
                out.push((c, lo, hi));
            }
        }
    }
}

impl Board {
    fn new(width: f64) -> Board {
        Board { items: vec![], area: 0.0, bounds: None, tries: HashMap::new(), columns: vec![vec![]; COLUMNS], pitch: width / COLUMNS as f64 }
    }

    fn add(&mut self, kinds: &[Kind], i: Item) {
        let s = &kinds[i.kind].solids[i.solid];
        let new = Bounds { min: i.at, max: i.at + s.size };
        self.bounds = Some(self.bounds.map_or(new, |b| b.union(new)));
        self.area += kinds[i.kind].area;
        let mut found = vec![];
        spans(s, i.at.x, self.pitch, &mut found);
        for (c, lo, hi) in found {
            let column = &mut self.columns[c];
            let (mut lo, mut hi) = (lo + i.at.y, hi + i.at.y);
            let a = column.partition_point(|t| t.1 < lo);
            let b = column.partition_point(|t| t.0 <= hi);
            if a < b {
                (lo, hi) = (lo.min(column[a].0), hi.max(column[b - 1].1));
            }
            column.splice(a..b, [(lo, hi)]);
        }
        self.items.push(i);
    }

    /// Найнижче вільне місце не нижче y; якщо воно вище за limit — будь-яке число, більше за limit.
    fn lowest(&self, kinds: &[Kind], s: &Solid, x: f64, mut y: f64, limit: f64, buf: &mut Scratch) -> f64 {
        spans(s, x, self.pitch, &mut buf.spans);
        buf.ops += s.body.len() as u64 / 2 + 4;
        loop {
            loop {
                let from = y;
                for &(c, lo, hi) in &buf.spans {
                    let column = &self.columns[c];
                    let mut n = column.partition_point(|t| t.1 <= y + lo + TOUCH);
                    while n < column.len() && column[n].0 < y + hi - TOUCH {
                        y = column[n].1 - lo;
                        n += 1;
                    }
                }
                buf.ops += buf.spans.len() as u64;
                if y > limit {
                    return y;
                }
                if y == from {
                    break;
                }
            }
            buf.blocked.clear();
            for i in &self.items {
                let a = &kinds[i.kind].solids[i.solid];
                let (dx, dy) = (x - i.at.x, y - i.at.y);
                let across = a.bounds.max.x > dx + s.bounds.min.x + TOUCH && a.bounds.min.x < dx + s.bounds.max.x - TOUCH;
                if across && a.bounds.max.y > dy + s.bounds.min.y + TOUCH && a.bounds.min.y < dy + s.bounds.max.y - TOUCH {
                    buf.ops += a.blocks(s, dx, i.at.y, y, &mut buf.blocked);
                }
            }
            buf.ops += self.items.len() as u64 / 4 + 4 * buf.blocked.len() as u64;
            buf.blocked.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let from = y;
            for &(lo, hi) in &buf.blocked {
                if lo >= y - TOUCH {
                    break;
                }
                y = y.max(hi);
            }
            if y <= from + TOUCH || y > limit {
                return y;
            }
        }
    }
}

/// Правило вибору місця: найнижче, найлівіше або з найменшим спільним габаритом. Зі зростанням y ціна не спадає.
fn cost(rule: usize, all: Option<Bounds>, at: Pt, size: Pt) -> [f64; 3] {
    let to = at + size;
    match rule {
        0 => [to.y, to.x, at.x],
        1 => [to.x, to.y, at.y],
        _ => {
            let b = Bounds { min: at, max: to };
            let b = all.map_or(b, |a| a.union(b));
            [(b.width() * b.height() * 1e6).round() / 1e6, to.x + to.y, to.y]
        }
    }
}

impl Board {
    /// Вище цього y ціна вже не краща за best.
    fn ceiling(&self, rule: usize, best: Option<[f64; 3]>, x: f64, size: Pt, top: f64) -> f64 {
        let limit = match (rule, best, self.bounds) {
            (0, Some(b), _) => b[0] - size.y,
            (2, Some(b), Some(all)) => (b[0] + 1e-6) / (all.max.x.max(x + size.x) - all.min.x.min(x)) + all.min.y - size.y,
            _ => top,
        };
        limit.min(top) + TOUCH
    }

    fn find(&mut self, kinds: &[Kind], kind: usize, room: Pt, rule: usize, effort: Effort, meter: &mut Meter) -> Option<Item> {
        let mut best: Option<([f64; 3], usize, Pt)> = None;
        let mut buf = Scratch::default();
        for (n, s) in kinds[kind].solids.iter().enumerate().take_while(|(_, s)| s.turn < effort.turns) {
            let end = pt((room.x - s.size.x).max(0.0), (room.y - s.size.y).max(0.0));
            let step = end.x / effort.steps as f64;
            let mut t = self.tries.remove(&(kind, n)).unwrap_or_default();
            let mut add = |x: f64| {
                if x >= -TOUCH && x <= end.x + TOUCH && t.known.insert((x * 1e5).round() as i64) {
                    t.list.push((x.clamp(0.0, end.x), 0.0));
                }
            };
            if t.seen == 0 {
                (0..=effort.steps).for_each(|i| add(step * i as f64));
            }
            for i in &self.items[t.seen..] {
                let a = &kinds[i.kind].solids[i.solid];
                a.right.iter().take(effort.sides).for_each(|r| s.left.iter().take(effort.sides).for_each(|l| add(i.at.x + r - l)));
                a.left.iter().take(effort.sides).for_each(|l| s.right.iter().take(effort.sides).for_each(|r| add(i.at.x + l - r)));
                a.holes.iter().for_each(|h| add(i.at.x + h - s.size.x * 0.5));
            }
            t.seen = self.items.len();
            let mut own: Option<([f64; 3], Pt)> = None;
            meter.ops += t.list.len() as u64;
            for (i, (x, y)) in t.list.iter_mut().enumerate() {
                let limit = own.map(|o| o.0).into_iter().chain(best.map(|b| b.0)).reduce(|a, b| if b < a { b } else { a });
                let worse = |y: f64| y > end.y + TOUCH || limit.is_some_and(|l| cost(rule, self.bounds, pt(*x, y), s.size) >= l);
                if worse(*y) {
                    continue;
                }
                *y = self.lowest(kinds, s, *x, *y, self.ceiling(rule, limit, *x, s.size, end.y), &mut buf);
                if !worse(*y) {
                    own = Some((cost(rule, self.bounds, pt(*x, *y), s.size), pt(*x, *y)));
                }
                meter.ops += std::mem::take(&mut buf.ops);
                if i % 64 == 63 && !meter.go() {
                    return None;
                }
            }
            self.tries.insert((kind, n), t);
            // уточнюємо x навколо знайденого: для похилих і круглих країв
            if let Some((mut c, mut at)) = own {
                let mut d = step * 0.5;
                while d > 0.01 && !self.items.is_empty() {
                    let better = [-d, d].into_iter().map(|d| (at.x + d).clamp(0.0, end.x)).find_map(|x| {
                        let p = pt(x, self.lowest(kinds, s, x, 0.0, self.ceiling(rule, Some(c), x, s.size, end.y), &mut buf));
                        let v = cost(rule, self.bounds, p, s.size);
                        (p.y <= end.y + TOUCH && v < c).then_some((v, p))
                    });
                    match better {
                        Some(b) => (c, at) = b,
                        None => d *= 0.5,
                    }
                }
                meter.ops += std::mem::take(&mut buf.ops);
                if best.is_none_or(|b| c < b.0) {
                    best = Some((c, n, at));
                }
            }
        }
        best.map(|(_, solid, at)| Item { kind, solid, at })
    }
}

/// None — забракло часу або зупинив користувач.
fn pack_shapes(kinds: &mut [Kind], order: &[usize], room: Pt, gap: f64, rule: usize, effort: Effort, meter: &mut Meter) -> Option<Vec<Vec<Spot>>> {
    let mut boards: Vec<Board> = vec![];
    let mut first = vec![0; kinds.len()];
    for &kind in order {
        let before = kinds[kind].tried;
        kinds[kind].prepare(effort.turns, gap);
        let points: usize = kinds[kind].rings.iter().map(Vec::len).sum();
        meter.ops += ((kinds[kind].tried - before) * points * (points + 100)) as u64;
        loop {
            if !meter.go() {
                return None;
            }
            if first[kind] == boards.len() {
                boards.push(Board::new(room.x));
            }
            let b = &mut boards[first[kind]];
            let spot = if b.area + kinds[kind].area <= room.x * room.y * (1.0 + 1e-9) { b.find(kinds, kind, room, rule, effort, meter) } else { None };
            if let Some(i) = spot {
                b.add(kinds, i);
                break;
            }
            if b.items.is_empty() {
                return None;
            }
            first[kind] += 1;
        }
    }
    let spot = |i: Item| Spot { kind: i.kind, turn: kinds[i.kind].solids[i.solid].turn, at: i.at };
    Some(boards.into_iter().map(|b| b.items.into_iter().map(spot).collect()).collect())
}

//! Правка: переміщення, поворот, масштаб, дзеркало, вирівнювання, нові фігури.
//! Кути — у радіанах, вісь Y дивиться вгору. Зайві номери у виборі ігноруються.
use crate::contour::Grid;
use crate::{Affine, Bounds, Document, Object, Pt, Shape, Spline, Vertex, pt, tr};
use std::f64::consts::{FRAC_PI_2, PI, SQRT_2, TAU};

/// Новий документ і номери вибраних об'єктів у ньому (після розпаду фігур чи видалення вони інші).
#[derive(Clone, Debug, PartialEq)]
pub struct Edited {
    pub doc: Document,
    pub sel: Vec<usize>,
}

/// Край або середина габариту вздовж осі: Min — ліво/низ, Max — право/верх.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Min,
    Mid,
    Max,
}

impl Anchor {
    fn of(self, min: f64, max: f64) -> f64 {
        match self {
            Anchor::Min => min,
            Anchor::Mid => (min + max) * 0.5,
            Anchor::Max => max,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

/// Що робити рівним при розподілі: проміжки між деталями чи відстані між центрами.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spread {
    Gaps,
    Centers,
}

/// Більше об'єктів масив не створює, щоб помилка в кількості не з'їла пам'ять.
const MAX_OBJECTS: usize = 5_000_000;
/// Менший розмір вважаємо нульовим, мм.
const ZERO: f64 = 1e-9;

fn finite(values: &[f64]) -> Result<(), String> {
    if values.iter().all(|v| v.abs() < 1e12) { Ok(()) } else { Err(tr("Неправильне або завелике число").into()) }
}

/// Вибрані номери за зростанням, без повторів і зайвих.
pub(crate) fn picks(doc: &Document, sel: &[usize]) -> Vec<usize> {
    let mut v: Vec<usize> = sel.iter().copied().filter(|&i| i < doc.objects.len()).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Замінює вибрані фігури на f(номер, фігура). Зіпсовані об'єкти лишає як є.
pub(crate) fn edit(doc: &Document, sel: &[usize], mut f: impl FnMut(usize, &Shape) -> Vec<Shape>) -> Result<Edited, String> {
    let mut on = vec![false; doc.objects.len()];
    sel.iter().for_each(|&i| on.get_mut(i).into_iter().for_each(|on| *on = true));
    let (mut objects, mut new) = (Vec::with_capacity(doc.objects.len()), Vec::with_capacity(sel.len().min(doc.objects.len())));
    for (i, o) in doc.objects.iter().enumerate() {
        let from = objects.len();
        if on[i] && o.shape.is_finite() {
            for shape in f(i, &o.shape) {
                if !shape.is_finite() {
                    return Err(tr("Результат виходить за межі креслення").into());
                }
                objects.push(Object { layer: o.layer, shape, groups: o.groups.clone() });
            }
        } else {
            objects.push(o.clone());
        }
        if on[i] {
            new.extend(from..objects.len());
        }
    }
    Ok(Edited { doc: Document { layers: doc.layers.clone(), objects }, sel: new })
}

fn shift(mut s: Shape, by: Pt) -> Shape {
    if by != pt(0.0, 0.0) {
        match &mut s {
            Shape::Line { a, b } => (*a, *b) = (*a + by, *b + by),
            Shape::Arc { c, .. } | Shape::Circle { c, .. } | Shape::Ellipse { c, .. } => *c = *c + by,
            Shape::Path { v, .. } => v.iter_mut().for_each(|v| v.p = v.p + by),
            Shape::Spline(s) => *s = s.map(|p| p + by),
        }
    }
    s
}

/// Перетворення без зсуву; поворот і дзеркало радіусів не змінюють зовсім.
fn linear(s: &Shape, m: &Affine) -> Vec<Shape> {
    if *m == Affine::IDENTITY {
        return vec![s.clone()];
    }
    let mut out = s.transform(m);
    if m.uniform_scale().is_some_and(|k| (k - 1.0).abs() < 1e-14)
        && let (Shape::Arc { r: old, .. } | Shape::Circle { r: old, .. }, Shape::Arc { r, .. } | Shape::Circle { r, .. }) = (s, &mut out[0])
    {
        *r = *old;
    }
    // контур, що розпався, міг мати однакові сусідні вершини
    let dot = |s: &Shape| matches!(s, Shape::Line { a, b } if a.dist(*b) < 1e-12);
    if out.len() > 1 && !out.iter().all(dot) {
        out.retain(|s| !dot(s));
    }
    out
}

/// Лінійне перетворення навколо точки p, яка лишається точно на місці.
fn about(s: &Shape, m: &Affine, p: Pt) -> Vec<Shape> {
    // незмінну вісь не чіпаємо, а відбиття рахуємо одним відніманням — без зайвих округлень
    let axis = |k: f64, p: f64| match k {
        1.0 => (0.0, 0.0),
        -1.0 => (0.0, 2.0 * p),
        _ => (-p, p),
    };
    let (x, y) = if m.b == 0.0 && m.c == 0.0 { (axis(m.a, p.x), axis(m.d, p.y)) } else { ((-p.x, p.x), (-p.y, p.y)) };
    linear(&shift(s.clone(), pt(x.0, y.0)), m).into_iter().map(|s| shift(s, pt(x.1, y.1))).collect()
}

/// Напрямок кута; для кратних 90° — точний.
fn dir(angle: f64) -> Pt {
    let q = angle / FRAC_PI_2;
    if q.abs() < 1e6 && (q - q.round()).abs() < 1e-12 {
        return [pt(1.0, 0.0), pt(0.0, 1.0), pt(-1.0, 0.0), pt(0.0, -1.0)][(q.round() as i64).rem_euclid(4) as usize];
    }
    Pt::polar(angle)
}

fn turn(angle: f64) -> Affine {
    let d = dir(angle);
    Affine { a: d.x, b: d.y, c: -d.y, d: d.x, e: 0.0, f: 0.0 }
}

/// Спільний габарит. Криві, що його визначають, рахуються до 1e-6 мм, решта фігур — точно.
fn bounds_of<'a>(shapes: impl Iterator<Item = &'a Shape>) -> Option<Bounds> {
    let (mut all, mut curves): (Option<Bounds>, _) = (None, vec![]);
    for s in shapes.filter(|s| s.is_finite()) {
        let Some(b) = s.bounds() else { continue };
        all = Some(all.map_or(b, |a| a.union(b)));
        if let Shape::Spline(s) = s {
            curves.push((s, b));
        }
    }
    for (s, b) in curves {
        all = all.map(|a| if a.contains(b.min, -2e-3) && a.contains(b.max, -2e-3) { a } else { Bounds::of(s.flatten(1e-6)).map_or(a, |b| a.union(b)) });
    }
    all
}

pub fn selection_bounds(doc: &Document, sel: &[usize]) -> Option<Bounds> {
    bounds_of(picks(doc, sel).into_iter().map(|i| &doc.objects[i].shape))
}

// ---------- перетворення ----------

pub fn move_by(doc: &Document, sel: &[usize], by: Pt) -> Result<Edited, String> {
    finite(&[by.x, by.y])?;
    edit(doc, sel, |_, s| vec![shift(s.clone(), by)])
}

/// Поворот навколо точки, + проти годинникової.
pub fn rotate(doc: &Document, sel: &[usize], angle: f64, center: Pt) -> Result<Edited, String> {
    finite(&[angle, center.x, center.y])?;
    let m = turn(angle);
    edit(doc, sel, |_, s| about(s, &m, center))
}

/// Масштаб відносно точки. За різних kx і ky дуги стають еліпсами, а контури з дугами розпадаються.
pub fn scale(doc: &Document, sel: &[usize], kx: f64, ky: f64, center: Pt) -> Result<Edited, String> {
    finite(&[center.x, center.y])?;
    let m = Affine::scale(kx, ky);
    solid(&m)?;
    edit(doc, sel, |_, s| about(s, &m, center))
}

/// Дзеркало зліва направо: відносно вертикалі x.
pub fn mirror_x(doc: &Document, sel: &[usize], x: f64) -> Result<Edited, String> {
    scale(doc, sel, -1.0, 1.0, pt(x, 0.0))
}

/// Дзеркало згори вниз: відносно горизонталі y.
pub fn mirror_y(doc: &Document, sel: &[usize], y: f64) -> Result<Edited, String> {
    scale(doc, sel, 1.0, -1.0, pt(0.0, y))
}

/// Дзеркало відносно прямої через a і b.
pub fn mirror(doc: &Document, sel: &[usize], a: Pt, b: Pt) -> Result<Edited, String> {
    finite(&[a.x, a.y, b.x, b.y])?;
    let d = b - a;
    let l = d.x.abs().max(d.y.abs());
    if l < ZERO {
        return Err(tr("Пряма дзеркала задана однією точкою").into());
    }
    let d = d * (1.0 / l);
    let (c, s) = ((d.x * d.x - d.y * d.y) / d.dot(d), 2.0 * d.x * d.y / d.dot(d));
    edit(doc, sel, |_, shape| about(shape, &Affine { a: c, b: s, c: s, d: -c, e: 0.0, f: 0.0 }, a))
}

fn solid(m: &Affine) -> Result<(), String> {
    finite(&[m.a, m.b, m.c, m.d, m.e, m.f])?;
    let (u, v) = (pt(m.a, m.b).len(), pt(m.c, m.d).len());
    if u.min(v) > 1e-9 && m.det().abs() > 1e-9 * u * v { Ok(()) } else { Err(tr("Масштаб не може бути нульовим").into()) }
}

/// Довільне перетворення.
pub fn transform(doc: &Document, sel: &[usize], m: &Affine) -> Result<Edited, String> {
    solid(m)?;
    let turn = Affine { e: 0.0, f: 0.0, ..*m };
    edit(doc, sel, |_, s| linear(s, &turn).into_iter().map(|s| shift(s, pt(m.e, m.f))).collect())
}

// ---------- точне задання ----------

/// Ставить опорну точку габариту (по X, по Y) у задане місце.
pub fn place(doc: &Document, sel: &[usize], anchor: (Anchor, Anchor), at: Pt) -> Result<Edited, String> {
    finite(&[at.x, at.y])?;
    let by = selection_bounds(doc, sel).map_or(pt(0.0, 0.0), |b| at - corner(&b, anchor));
    move_by(doc, sel, by)
}

pub(crate) fn corner(b: &Bounds, anchor: (Anchor, Anchor)) -> Pt {
    pt(anchor.0.of(b.min.x, b.max.x), anchor.1.of(b.min.y, b.max.y))
}

/// Задає розмір габариту, опорна точка лишається на місці. None — сторону не задано: з keep вона змінюється
/// пропорційно, без keep не змінюється. Якщо з keep задано обидві, фігура вписується в них.
pub fn resize(doc: &Document, sel: &[usize], width: Option<f64>, height: Option<f64>, anchor: (Anchor, Anchor), keep: bool) -> Result<Edited, String> {
    let ratio = |want: Option<f64>, now: f64| match want {
        None => Ok(None),
        Some(w) if !(0.0..1e12).contains(&w) => Err(tr("Неправильний розмір").to_string()),
        Some(w) if w <= ZERO && now <= ZERO => Ok(None),
        Some(w) if w <= ZERO => Err(tr("Розмір не може бути нульовим").into()),
        Some(_) if now <= ZERO => Err(tr("Фігура плоска: цей розмір змінити не можна").into()),
        Some(w) => Ok(Some(w / now)),
    };
    let b = selection_bounds(doc, sel);
    let (kx, ky) = (ratio(width, b.map_or(1.0, |b| b.width()))?, ratio(height, b.map_or(1.0, |b| b.height()))?);
    let (kx, ky) = if keep {
        let k = [kx, ky].into_iter().flatten().reduce(f64::min).unwrap_or(1.0);
        (k, k)
    } else {
        (kx.unwrap_or(1.0), ky.unwrap_or(1.0))
    };
    match b {
        Some(b) => scale(doc, sel, kx, ky, corner(&b, anchor)),
        None => move_by(doc, sel, pt(0.0, 0.0)),
    }
}

// ---------- вирівнювання ----------

/// Зсуває кожну групу на свій вектор. Об'єкт із кількох груп рухається з першою.
fn shift_groups(doc: &Document, groups: &[Vec<usize>], by: &[Pt]) -> Result<Edited, String> {
    let mut own = vec![usize::MAX; doc.objects.len()];
    for (g, ids) in groups.iter().enumerate() {
        ids.iter().filter(|&&i| i < doc.objects.len()).for_each(|&i| own[i] = own[i].min(g));
    }
    edit(doc, &groups.concat(), |i, s| vec![shift(s.clone(), by[own[i]])])
}

/// Вирівнює групи (деталь з отворами — одна група) по X і/або Y відносно to, а без нього — спільного габариту.
pub fn align(doc: &Document, groups: &[Vec<usize>], x: Option<Anchor>, y: Option<Anchor>, to: Option<Bounds>) -> Result<Edited, String> {
    if let Some(b) = to {
        finite(&[b.min.x, b.min.y, b.max.x, b.max.y])?;
    }
    let each: Vec<_> = groups.iter().map(|g| selection_bounds(doc, g)).collect();
    let to = to.or(each.iter().copied().flatten().reduce(Bounds::union));
    let by = |b: &Option<Bounds>| {
        let (Some(b), Some(to)) = (b, &to) else { return pt(0.0, 0.0) };
        let dx = x.map_or(0.0, |a| a.of(to.min.x, to.max.x) - a.of(b.min.x, b.max.x));
        pt(dx, y.map_or(0.0, |a| a.of(to.min.y, to.max.y) - a.of(b.min.y, b.max.y)))
    };
    shift_groups(doc, groups, &each.iter().map(by).collect::<Vec<_>>())
}

/// Рівномірно розставляє групи між крайніми; крайні лишаються на місці.
pub fn distribute(doc: &Document, groups: &[Vec<usize>], axis: Axis, by: Spread) -> Result<Edited, String> {
    let span = |b: Bounds| if axis == Axis::X { (b.min.x, b.max.x) } else { (b.min.y, b.max.y) };
    let mut row: Vec<_> = groups.iter().enumerate().filter_map(|(g, ids)| selection_bounds(doc, ids).map(|b| (g, span(b)))).collect();
    row.sort_by(|a, b| (a.1.0 + a.1.1).total_cmp(&(b.1.0 + b.1.1)));
    let mut moves = vec![pt(0.0, 0.0); groups.len()];
    if let [first, inner @ .., last] = &row[..] {
        let n = (inner.len() + 1) as f64;
        let mid = |s: (f64, f64)| Anchor::Mid.of(s.0, s.1);
        let gap = (last.1.1 - first.1.0 - row.iter().map(|(_, s)| s.1 - s.0).sum::<f64>()) / n;
        let mut at = first.1.1 + gap;
        for (i, &(g, s)) in inner.iter().enumerate() {
            let d = match by {
                Spread::Gaps => at - s.0,
                Spread::Centers => mid(first.1) + (mid(last.1) - mid(first.1)) * (i + 1) as f64 / n - mid(s),
            };
            at += s.1 - s.0 + gap;
            moves[g] = if axis == Axis::X { pt(d, 0.0) } else { pt(0.0, d) };
        }
    }
    shift_groups(doc, groups, &moves)
}

// ---------- копії, видалення, шар ----------

/// Дописує в кінець документа n копій вибраного: k-та (від 1) — make(k, фігура).
fn copies(doc: &Document, ids: &[usize], n: usize, make: impl Fn(usize, &Shape) -> Vec<Shape>) -> Result<Document, String> {
    if n.checked_mul(ids.len()).is_none_or(|k| k > MAX_OBJECTS) {
        return Err(tr("Забагато копій").into());
    }
    let mut out = doc.clone();
    out.objects.reserve(n * ids.len());
    let mut next = crate::group::next_group(doc);
    for k in 1..=n {
        // кожна копія групи — нова група, а не продовження старої
        let mut fresh = std::collections::HashMap::new();
        let mut renew = |g: &u32| {
            *fresh.entry(*g).or_insert_with(|| {
                next = next.saturating_add(1);
                next - 1
            })
        };
        for o in ids.iter().map(|&i| &doc.objects[i]).filter(|o| o.shape.is_finite()) {
            for shape in make(k, &o.shape) {
                if !shape.is_finite() {
                    return Err(tr("Копії виходять за межі креслення").into());
                }
                out.objects.push(Object { layer: o.layer, shape, groups: o.groups.iter().map(&mut renew).collect() });
            }
        }
    }
    Ok(out)
}

/// Копія зі зсувом; вибраною стає копія.
pub fn duplicate(doc: &Document, sel: &[usize], by: Pt) -> Result<Edited, String> {
    finite(&[by.x, by.y])?;
    let out = copies(doc, &picks(doc, sel), 1, |_, s| vec![shift(s.clone(), by)])?;
    Ok(Edited { sel: (doc.objects.len()..out.objects.len()).collect(), doc: out })
}

/// Прямокутний масив cols × rows разом з оригіналом; вибраним стає весь масив.
pub fn array_grid(doc: &Document, sel: &[usize], cols: usize, rows: usize, step: Pt) -> Result<Edited, String> {
    finite(&[step.x, step.y])?;
    let n = cols.checked_mul(rows).ok_or(tr("Забагато копій"))?;
    let mut ids = picks(doc, sel);
    let out = copies(doc, &ids, n.checked_sub(1).ok_or(tr("Потрібен хоча б один стовпець і рядок"))?, |k, s| {
        vec![shift(s.clone(), pt(step.x * (k % cols) as f64, step.y * (k / cols) as f64))]
    })?;
    ids.extend(doc.objects.len()..out.objects.len());
    Ok(Edited { doc: out, sel: ids })
}

/// Круговий масив: count разом з оригіналом. Повне коло ділиться на count рівних кроків,
/// за меншого кута остання копія стоїть точно на ньому. Без turned копії лише зсуваються.
pub fn array_polar(doc: &Document, sel: &[usize], count: usize, center: Pt, angle: f64, turned: bool) -> Result<Edited, String> {
    finite(&[center.x, center.y, angle])?;
    let n = count.checked_sub(1).ok_or(tr("Потрібна хоча б одна копія"))?;
    let steps = if angle.abs() >= TAU - 1e-9 { count } else { n };
    let mut ids = picks(doc, sel);
    let from = selection_bounds(doc, sel).map_or(center, |b| b.center());
    let out = copies(doc, &ids, n, |k, s| {
        let m = turn(angle * k as f64 / steps as f64);
        if turned { about(s, &m, center) } else { vec![shift(s.clone(), m.apply_vec(from - center) - (from - center))] }
    })?;
    ids.extend(doc.objects.len()..out.objects.len());
    Ok(Edited { doc: out, sel: ids })
}

pub fn remove(doc: &Document, sel: &[usize]) -> Edited {
    let mut gone = picks(doc, sel).into_iter().peekable();
    let left = doc.objects.iter().enumerate().filter(|(i, _)| gone.next_if_eq(i).is_none());
    Edited { doc: Document { layers: doc.layers.clone(), objects: left.map(|(_, o)| o.clone()).collect() }, sel: vec![] }
}

pub fn set_layer(doc: &Document, sel: &[usize], layer: usize) -> Result<Edited, String> {
    if layer >= doc.layers.len() {
        return Err(tr("Немає такого шару").into());
    }
    let (mut doc, sel) = (doc.clone(), picks(doc, sel));
    sel.iter().for_each(|&i| doc.objects[i].layer = layer);
    Ok(Edited { doc, sel })
}

// ---------- нові фігури й перетворення типу ----------

const QUARTER: f64 = SQRT_2 - 1.0;

fn checked(s: Shape) -> Option<Shape> {
    s.is_finite().then_some(s)
}

/// bulge дуги; для пів кола — точно 1.
fn bulge(sweep: f64) -> f64 {
    if (sweep.abs() - PI).abs() < 1e-15 { sweep.signum() } else { (sweep / 4.0).tan() }
}

impl Shape {
    /// Прямокутник за двома протилежними кутами.
    pub fn rect(a: Pt, b: Pt) -> Option<Shape> {
        Shape::rounded_rect(a, b, 0.0)
    }

    /// Радіус обмежується половиною меншої сторони.
    pub fn rounded_rect(a: Pt, b: Pt, r: f64) -> Option<Shape> {
        finite(&[a.x, a.y, b.x, b.y, r]).ok()?;
        let (lo, hi) = (pt(a.x.min(b.x), a.y.min(b.y)), pt(a.x.max(b.x), a.y.max(b.y)));
        let (w, h) = (hi.x - lo.x, hi.y - lo.y);
        if w.min(h) <= ZERO || r < 0.0 {
            return None;
        }
        let (r, corners) = (r.min(w.min(h) * 0.5), [lo, pt(hi.x, lo.y), hi, pt(lo.x, hi.y)]);
        let vertex = |p, bulge| Vertex { p, bulge };
        if r <= ZERO {
            return checked(Shape::Path { v: corners.map(|p| vertex(p, 0.0)).to_vec(), closed: true });
        }
        let mut v = vec![];
        for (i, p) in corners.into_iter().enumerate() {
            let (into, out) = (dir(i as f64 * FRAC_PI_2 - FRAC_PI_2), dir(i as f64 * FRAC_PI_2));
            v.extend([vertex(p - into * r, QUARTER), vertex(p + out * r, 0.0)]);
        }
        // сторона, повністю з'їдена заокругленням, зникає
        let next: Vec<Pt> = (0..8).map(|i| v[(i + 1) % 8].p).collect();
        let mut i = 0;
        v.retain(|v| {
            i += 1;
            v.bulge != 0.0 || v.p.dist(next[i - 1]) > ZERO
        });
        checked(Shape::Path { v, closed: true })
    }

    /// Правильний багатокутник; r — до вершин, перша вершина під кутом angle.
    pub fn polygon(c: Pt, r: f64, n: usize, angle: f64) -> Option<Shape> {
        Shape::spikes(c, &[r], n, angle)
    }

    /// Зірка з n променями; перший промінь під кутом angle.
    pub fn star(c: Pt, outer: f64, inner: f64, n: usize, angle: f64) -> Option<Shape> {
        Shape::spikes(c, &[outer, inner], n, angle)
    }

    fn spikes(c: Pt, r: &[f64], n: usize, angle: f64) -> Option<Shape> {
        finite(&[c.x, c.y, angle]).ok()?;
        if !(3..=10_000).contains(&n) || !r.iter().all(|r| *r > ZERO && *r < 1e12) {
            return None;
        }
        let k = n * r.len();
        let v = (0..k).map(|i| Vertex { p: c + dir(angle + TAU * i as f64 / k as f64) * r[i % r.len()], bulge: 0.0 }).collect();
        checked(Shape::Path { v, closed: true })
    }

    pub fn circle(c: Pt, r: f64) -> Option<Shape> {
        checked(Shape::Circle { c, r }).filter(|_| r > ZERO)
    }

    /// Еліпс із півосями rx, ry, повернутий на angle; за однакових півосей — коло.
    pub fn ellipse(c: Pt, rx: f64, ry: f64, angle: f64) -> Option<Shape> {
        finite(&[rx, ry, angle]).ok()?;
        if rx == ry {
            return Shape::circle(c, rx);
        }
        let d = dir(angle);
        checked(Shape::Ellipse { c, u: d * rx, v: pt(-d.y, d.x) * ry, start: 0.0, sweep: TAU }).filter(|_| rx.min(ry) > ZERO)
    }

    /// Коло через три точки; None — точки на одній прямій.
    pub fn circle3(a: Pt, b: Pt, c: Pt) -> Option<Shape> {
        finite(&[a.x, a.y, b.x, b.y, c.x, c.y]).ok()?;
        let (p, q) = (b - a, c - a);
        let (cross, size) = (p.x * q.y - p.y * q.x, p.len().max(q.len()).max(b.dist(c)));
        if size <= ZERO || cross.abs() <= 1e-9 * size * size {
            return None;
        }
        let (pp, qq) = (p.dot(p), q.dot(q));
        let o = pt(q.y * pp - p.y * qq, p.x * qq - q.x * pp) * (0.5 / cross);
        Shape::circle(a + o, o.len())
    }

    /// Дуга від a через b до c.
    pub fn arc3(a: Pt, b: Pt, c: Pt) -> Option<Shape> {
        let Shape::Circle { c: o, r } = Shape::circle3(a, b, c)? else { return None };
        let (start, end) = ((a - o).angle(), (c - o).angle());
        let ccw = (b.x - a.x) * (c.y - a.y) > (b.y - a.y) * (c.x - a.x);
        let sweep = if ccw { (end - start).rem_euclid(TAU) } else { -(start - end).rem_euclid(TAU) };
        checked(Shape::Arc { c: o, r, start, sweep })
    }

    /// Та сама фігура, пройдена від кінця до початку. Замкнений контур починається з тієї ж вершини.
    pub fn reversed(&self) -> Shape {
        match self {
            Shape::Line { a, b } => Shape::Line { a: *b, b: *a },
            Shape::Arc { c, r, start, sweep } => Shape::Arc { c: *c, r: *r, start: start + sweep, sweep: -sweep },
            Shape::Circle { .. } => self.clone(),
            Shape::Ellipse { c, u, v, start, sweep } => Shape::Ellipse { c: *c, u: *u, v: *v, start: start + sweep, sweep: -sweep },
            Shape::Path { v, closed } => {
                let n = v.len();
                let first = if *closed { n } else { n.saturating_sub(1) };
                let back = |k: usize| Vertex { p: v[(first + n - k) % n].p, bulge: 0.0 - v[(first + 2 * n - k - 1) % n].bulge };
                Shape::Path { v: (0..n).map(back).collect(), closed: *closed }
            }
            Shape::Spline(s) => {
                let k = s.knots();
                let sum = k[0] + k[k.len() - 1];
                let flip = |p: &[f64]| p.iter().rev().copied().collect::<Vec<_>>();
                let knots = k.iter().rev().map(|t| sum - t).collect();
                Spline::new(s.degree(), knots, s.ctrl().iter().rev().copied().collect(), flip(s.weights())).map_or_else(|| self.clone(), Shape::Spline)
            }
        }
    }

    /// Відрізок, дуга чи коло як контур; для еліпсів і кривих — None, бо точно не вийде.
    pub fn to_path(&self) -> Option<Shape> {
        let (c, r, start, sweep) = match self {
            Shape::Path { .. } => return Some(self.clone()),
            Shape::Line { a, b } => return Some(Shape::Path { v: [*a, *b].map(|p| Vertex { p, bulge: 0.0 }).to_vec(), closed: false }),
            Shape::Circle { c, r } => (*c, *r, 0.0, TAU),
            Shape::Arc { c, r, start, sweep } if sweep.abs() < 100.0 => (*c, *r, *start, *sweep),
            _ => return None,
        };
        // майже повне коло однією дугою втрачає точність: її кінці сходяться, а bulge прямує до нескінченності
        let n = (sweep.abs() / 6.0).ceil().max(1.0) as usize;
        let closed = (sweep.abs() - TAU).abs() < 1e-9;
        let step = sweep / n as f64;
        let mut v: Vec<_> = (0..=n).map(|i| Vertex { p: c + dir(start + step * i as f64) * r, bulge: bulge(step) }).collect();
        if closed {
            v.pop();
        } else {
            v[n].bulge = 0.0;
        }
        checked(Shape::Path { v, closed })
    }

    /// Коло з контуру (чи дуги), що точно є колом: два пів кола, чотири чверті тощо.
    pub fn to_circle(&self) -> Option<Shape> {
        let arcs = match self {
            Shape::Circle { .. } => return Some(self.clone()),
            Shape::Path { closed: true, .. } | Shape::Arc { .. } if self.is_finite() => self.edges(),
            _ => return None,
        };
        let Some(&Shape::Arc { c, r, sweep: first, .. }) = arcs.first() else { return None };
        let (near, mut sum) = (1e-9 * r.max(1.0), 0.0);
        for s in &arcs {
            match s {
                Shape::Arc { c: c2, r: r2, sweep, .. } if c.dist(*c2) <= near && (r - r2).abs() <= near && sweep * first > 0.0 => sum += sweep,
                _ => return None,
            }
        }
        ((sum.abs() - TAU).abs() < 1e-9).then_some(Shape::Circle { c, r })
    }
}

pub fn reverse(doc: &Document, sel: &[usize]) -> Result<Edited, String> {
    edit(doc, sel, |_, s| vec![s.reversed()])
}

/// Відрізки, дуги й кола — у контури; решта лишається.
pub fn to_paths(doc: &Document, sel: &[usize]) -> Result<Edited, String> {
    edit(doc, sel, |_, s| vec![s.to_path().unwrap_or_else(|| s.clone())])
}

/// Контури, що точно є колами, — у кола; решта лишається.
pub fn to_circles(doc: &Document, sel: &[usize]) -> Result<Edited, String> {
    edit(doc, sel, |_, s| vec![s.to_circle().unwrap_or_else(|| s.clone())])
}

/// Розбиває контури на окремі відрізки й дуги.
pub fn explode(doc: &Document, sel: &[usize]) -> Result<Edited, String> {
    edit(doc, sel, |_, s| match s {
        Shape::Path { .. } => Some(s.edges()).filter(|e| !e.is_empty()).unwrap_or_else(|| vec![s.clone()]),
        _ => vec![s.clone()],
    })
}

// ---------- з'єднання ----------

/// Відрізок або дуга контуру: початок, кінець, bulge.
type Seg = (Pt, Pt, f64);

fn open_segments(s: &Shape) -> Option<Vec<Seg>> {
    if !s.is_finite() || s.is_closed() {
        return None;
    }
    let Shape::Path { v, .. } = s.to_path()? else { return None };
    let segs: Vec<Seg> = v.windows(2).map(|w| (w[0].p, w[1].p, w[0].bulge)).filter(|(a, b, _)| a.dist(*b) >= 1e-12).collect();
    (!segs.is_empty()).then_some(segs)
}

/// Контур із ланцюжка. Розрив закриває пряміша сторона стику: зсув кінця найменше псує саме її.
fn chain_path(mut s: Vec<Seg>, closed: bool) -> Option<Shape> {
    let n = s.len();
    for i in 0..if closed { n } else { n - 1 } {
        let j = (i + 1) % n;
        let (p, q) = (s[i].1, s[j].0);
        let at = match s[i].2.abs().total_cmp(&s[j].2.abs()) {
            _ if p == q => p,
            std::cmp::Ordering::Greater => p,
            std::cmp::Ordering::Less => q,
            std::cmp::Ordering::Equal => (p + q) * 0.5,
        };
        (s[i].1, s[j].0) = (at, at);
    }
    s.retain(|(a, b, _)| a.dist(*b) >= 1e-12);
    // два однакові відрізки туди й назад — це дубль, а не контур
    if closed && (s.len() < 2 || s.len() == 2 && (s[0].2 + s[1].2).abs() < 1e-9) {
        return None;
    }
    let mut v: Vec<_> = s.iter().map(|&(p, _, bulge)| Vertex { p, bulge }).collect();
    if !closed {
        v.push(Vertex { p: s.last()?.1, bulge: 0.0 });
    }
    checked(Shape::Path { v, closed })
}

/// З'єднує відрізки, дуги й незамкнені контури одного шару, кінці яких ближчі за tol, у суцільні контури.
/// Частини за потреби розвертаються; новий контур стає на місце найменшого номера.
pub fn join(doc: &Document, sel: &[usize], tol: f64) -> Result<Edited, String> {
    if !(0.0..=10.0).contains(&tol) {
        return Err(tr("Допуск з'єднання має бути від 0 до 10 мм").into());
    }
    let parts: Vec<(usize, Vec<Seg>)> = picks(doc, sel).into_iter().filter_map(|i| Some((i, open_segments(&doc.objects[i].shape)?))).collect();
    // кінець e: частина e / 2, парний — її початок
    let at: Vec<Pt> = parts.iter().flat_map(|(_, s)| [s[0].0, s[s.len() - 1].1]).collect();
    let mut grid = Grid::new(tol.max(1e-6));
    at.iter().enumerate().for_each(|(e, &p)| grid.add_point(p, e));
    let (mut pairs, mut degree) = (vec![], vec![0u32; at.len()]);
    for a in 0..at.len() {
        for b in grid.around(at[a]).filter(|&b| b > a) {
            let d = at[a].dist(at[b]);
            let (p, q) = (&parts[a / 2], &parts[b / 2]);
            // коротка частина не має замикатися сама на себе
            let folded = p.0 == q.0 && (p.1.len() < 2 || doc.objects[p.0].shape.length() <= 4.0 * tol);
            if d <= tol && !folded && doc.objects[p.0].layer == doc.objects[q.0].layer {
                pairs.push((d, a, b));
                degree[a] += 1;
                degree[b] += 1;
            }
        }
    }
    pairs.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut mate: Vec<Option<usize>> = vec![None; at.len()];
    let mut chain: Vec<usize> = (0..parts.len()).collect();
    let root = |chain: &mut Vec<usize>, mut i: usize| {
        while chain[i] != i {
            chain[i] = chain[chain[i]];
            i = chain[i];
        }
        i
    };
    // спершу однозначні стики, далі ті, що замикають свій ланцюжок, потім решта
    for pass in 0..3 {
        for &(_, a, b) in &pairs {
            if mate[a].is_some() || mate[b].is_some() || pass == 0 && (degree[a] > 1 || degree[b] > 1) {
                continue;
            }
            let (x, y) = (root(&mut chain, a / 2), root(&mut chain, b / 2));
            if pass != 1 || x == y {
                (mate[a], mate[b]) = (Some(b), Some(a));
                chain[x] = y;
            }
        }
    }
    // Some(None) — об'єкт увійшов до контуру, що стоїть на іншому місці
    let mut fate: Vec<Option<Option<Shape>>> = vec![None; doc.objects.len()];
    let mut used = vec![false; parts.len()];
    let free = |odd: usize| (odd..at.len()).step_by(2).filter(|&e| mate[e].is_none());
    for start in free(0).chain(free(1)).chain((0..at.len()).step_by(2)) {
        if used[start / 2] {
            continue;
        }
        let (mut segs, mut ids, mut e) = (vec![], vec![], start);
        let closed = loop {
            used[e / 2] = true;
            ids.push(parts[e / 2].0);
            let part = &parts[e / 2].1;
            if e % 2 == 0 {
                segs.extend_from_slice(part);
            } else {
                segs.extend(part.iter().rev().map(|&(a, b, bulge)| (b, a, 0.0 - bulge)));
            }
            match mate[e ^ 1] {
                None => break false,
                Some(n) if used[n / 2] => break true,
                Some(n) => e = n,
            }
        };
        if ids.len() < 2 && !closed {
            continue;
        }
        if let Some(path) = chain_path(segs, closed) {
            let place = ids.iter().copied().min().unwrap_or(0);
            ids.iter().for_each(|&i| fate[i] = Some(None));
            fate[place] = Some(Some(path));
        }
    }
    edit(doc, sel, |i, s| fate[i].take().map_or_else(|| vec![s.clone()], |f| f.into_iter().collect()))
}

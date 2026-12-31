//! Документ → відрізки для відеокарти. Будується лише те, що видно, з точністю під поточний масштаб.
use crate::tools::Snap;
use rizak_core::{Bounds, Document, Pt, Shape, pt};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Що видно на екрані: точка документа в центрі й кількість точок екрана на міліметр.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub center: Pt,
    pub zoom: f64,
}

impl View {
    pub fn fit(b: Bounds, w: f64, h: f64) -> View {
        let zoom = (w / b.width().max(1e-3)).min(h / b.height().max(1e-3)) * 0.9;
        View { center: b.center(), zoom: zoom.clamp(1e-5, 1e5) }
    }
    pub fn region(&self, w: f64, h: f64, margin: f64) -> Bounds {
        around(self.center, w * 0.5 * margin / self.zoom, h * 0.5 * margin / self.zoom)
    }
}

pub fn around(c: Pt, x: f64, y: f64) -> Bounds {
    Bounds { min: c - pt(x, y), max: c + pt(x, y) }
}

pub fn touches(a: Bounds, b: Bounds) -> bool {
    a.min.x <= b.max.x && a.max.x >= b.min.x && a.min.y <= b.max.y && a.max.y >= b.min.y
}

pub fn inside(a: Bounds, b: Bounds) -> bool {
    b.contains(a.min, 0.0) && b.contains(a.max, 0.0)
}

/// Готові до малювання дані: точки відносно origin (f32 втрачає точність далеко від нуля).
#[derive(Default)]
pub struct Mesh {
    /// Різна в усіх сіток програми; 0 — порожня.
    pub version: u64,
    pub origin: Pt,
    pub points: Vec<[f32; 2]>,
    /// Для кожної групи (шару, відтінку) — (початок, кількість) у points.
    pub groups: Vec<(i32, i32)>,
}

fn version() -> u64 {
    static VERSION: AtomicU64 = AtomicU64::new(1);
    VERSION.fetch_add(1, Ordering::Relaxed)
}

impl Mesh {
    /// Сітка на все креслення, що не залежить від масштабу.
    pub fn whole(origin: Pt, points: Vec<[f32; 2]>, groups: Vec<(i32, i32)>) -> Mesh {
        Mesh { version: version(), origin, points, groups }
    }
}

/// Відхилення ламаної від кривої, точок екрана.
const TOLERANCE: f64 = 0.2;

/// Ділянка, для якої будуємо сітку, і точність.
pub struct Area {
    pub region: Bounds,
    pub tol: f64,
    origin: Pt,
}

impl Area {
    pub fn near(&self, p: Pt) -> [f32; 2] {
        [(p.x - self.origin.x) as f32, (p.y - self.origin.y) as f32]
    }
}

/// Сітка, що сама оновлюється, коли змінився масштаб або екран вийшов за підготовлену ділянку.
#[derive(Default)]
pub struct Layered {
    pub mesh: Arc<Mesh>,
    built: Option<(i32, Bounds)>,
}

impl Layered {
    pub fn clear(&mut self) {
        self.built = None;
    }

    pub fn update(&mut self, view: &View, (w, h): (f64, f64), total: Option<Bounds>, groups: usize, mut fill: impl FnMut(usize, &Area, &mut Vec<[f32; 2]>)) {
        let level = view.zoom.log2().ceil() as i32;
        let see = view.region(w, h, 1.0);
        if self.built.is_some_and(|(l, area)| l == level && (inside(see, area) || total.is_none_or(|t| inside(t, area)))) {
            return;
        }
        let area = Area { region: view.region(w, h, 3.0), tol: TOLERANCE / 2f64.powi(level), origin: view.center };
        let mut points = Vec::with_capacity(self.mesh.points.len());
        let groups = (0..groups)
            .map(|g| {
                let start = points.len();
                fill(g, &area, &mut points);
                (start as i32, (points.len() - start) as i32)
            })
            .collect();
        self.mesh = Arc::new(Mesh { version: version(), origin: area.origin, points, groups });
        self.built = Some((level, area.region));
    }
}

/// Габарити об'єктів і сітка шарів одного стану документа.
pub struct Scene {
    pub bounds: Vec<Option<Bounds>>,
    /// Номери об'єктів за шарами.
    pub layers: Vec<Vec<usize>>,
    pub total: Option<Bounds>,
    pub base: Layered,
}

impl Scene {
    pub fn new(doc: &Document) -> Scene {
        let bounds: Vec<_> = doc.objects.iter().map(|o| o.shape.bounds()).collect();
        let mut layers = vec![vec![]; doc.layers.len()];
        doc.objects.iter().enumerate().for_each(|(i, o)| layers[o.layer].push(i));
        Scene { total: bounds.iter().flatten().copied().reduce(Bounds::union), bounds, layers, base: Layered::default() }
    }

    pub fn update(&mut self, doc: &Document, view: &View, size: (f64, f64)) {
        let (bounds, layers) = (&self.bounds, &self.layers);
        self.base.update(view, size, self.total, layers.len(), |g, area, out| lines(doc, bounds, &layers[g], area, out));
    }

    /// Найближчий об'єкт не далі ніж reach міліметрів.
    pub fn pick(&self, doc: &Document, visible: &[bool], p: Pt, reach: f64) -> Option<usize> {
        let near = |i: usize| -> Option<f64> {
            let line = doc.objects[i].shape.flatten(reach * 0.1);
            line.windows(2).map(|w| p.dist_to_segment(w[0], w[1])).min_by(f64::total_cmp).filter(|d| *d <= reach)
        };
        let close = |&i: &usize| visible[doc.objects[i].layer] && self.bounds[i].is_some_and(|b| b.contains(p, reach));
        (0..doc.objects.len()).filter(close).filter_map(|i| near(i).map(|d| (i, d))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
    }

    /// Об'єкти в рамці. cross — брати й ті, яких рамка лише торкнулася.
    pub fn in_box(&self, doc: &Document, visible: &[bool], frame: Bounds, cross: bool) -> Vec<usize> {
        let tol = (frame.width().max(frame.height()) * 1e-3).max(1e-6);
        let hit = |&i: &usize| {
            let o = &doc.objects[i];
            visible[o.layer]
                && self.bounds[i].is_some_and(|b| inside(b, frame) || cross && touches(b, frame) && o.shape.flatten(tol).windows(2).any(|w| segment_hits(w[0], w[1], frame)))
        };
        (0..doc.objects.len()).filter(hit).collect()
    }

    /// Найближчий кінець, середина або центр серед об'єктів ids.
    pub fn snap(&self, doc: &Document, visible: &[bool], ids: impl Iterator<Item = usize>, p: Pt, reach: f64) -> Option<(Pt, Snap)> {
        let mut best = None;
        let mut far = reach;
        let mut test = |q: Pt, kind: Snap| {
            if q.dist(p) < far {
                far = q.dist(p);
                best = Some((q, kind));
            }
        };
        for (o, b) in ids.map(|i| (&doc.objects[i], self.bounds[i])).filter(|(o, _)| visible[o.layer]) {
            // центр дуги може лежати поза її габаритом
            if let Shape::Arc { c, .. } | Shape::Circle { c, .. } | Shape::Ellipse { c, .. } = &o.shape {
                test(*c, Snap::Center);
            }
            let close = b.is_some_and(|b| b.contains(p, reach));
            match &o.shape {
                Shape::Path { v, closed } => {
                    let n = v.len();
                    for (i, a) in v.iter().enumerate() {
                        if close {
                            test(a.p, Snap::End);
                        }
                        if !*closed && i + 1 == n {
                            break;
                        }
                        let d = v[(i + 1) % n].p - a.p;
                        if close {
                            test(a.p + d * 0.5 + pt(d.y, -d.x) * (a.bulge * 0.5), Snap::Mid);
                        }
                        if a.bulge.abs() > 1e-9 {
                            test(a.p + d * 0.5 + pt(-d.y, d.x) * ((1.0 - a.bulge * a.bulge) / (4.0 * a.bulge)), Snap::Center);
                        }
                    }
                }
                s if close => {
                    if let Some((a, b)) = s.ends() {
                        test(a, Snap::End);
                        test(b, Snap::End);
                    }
                    match s {
                        Shape::Line { a, b } => test((*a + *b) * 0.5, Snap::Mid),
                        Shape::Arc { c, r, start, sweep } => test(*c + Pt::polar(start + sweep * 0.5) * *r, Snap::Mid),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        best
    }
}

/// Пари точок для об'єктів ids, які видно в area. Великі списки ділимо між ядрами процесора.
pub fn lines(doc: &Document, bounds: &[Option<Bounds>], ids: &[usize], area: &Area, out: &mut Vec<[f32; 2]>) {
    const PIECE: usize = 10_000;
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(ids.len() / PIECE + 1);
    if threads == 1 {
        return ids.iter().for_each(|&i| object(doc, bounds[i], i, area, out));
    }
    let work = |ids: &[usize]| {
        let mut out = Vec::new();
        ids.iter().for_each(|&i| object(doc, bounds[i], i, area, &mut out));
        out
    };
    std::thread::scope(|s| {
        let work = &work;
        let parts: Vec<_> = ids.chunks(ids.len().div_ceil(threads)).map(|ids| s.spawn(move || work(ids))).collect();
        parts.into_iter().for_each(|p| out.extend(p.join().unwrap()));
    });
}

fn object(doc: &Document, bounds: Option<Bounds>, i: usize, area: &Area, out: &mut Vec<[f32; 2]>) {
    let Some(b) = bounds.filter(|b| touches(*b, area.region)) else { return };
    // дрібніше за 3 точки екрана однаково пляма: рисочки досить, а відеокарті в рази легше
    if b.width().max(b.height()) < area.tol * 3.0 / TOLERANCE && !matches!(doc.objects[i].shape, Shape::Line { .. }) {
        return out.extend([area.near(b.min), area.near(b.max)]);
    }
    let line = doc.objects[i].shape.flatten(area.tol);
    out.extend(line.windows(2).flat_map(|w| [area.near(w[0]), area.near(w[1])]));
}

/// Чи має відрізок спільну точку з прямокутником (відсікання за сторонами).
fn segment_hits(a: Pt, b: Pt, r: Bounds) -> bool {
    let d = b - a;
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for (p, d, min, max) in [(a.x, d.x, r.min.x, r.max.x), (a.y, d.y, r.min.y, r.max.y)] {
        if d == 0.0 {
            if p < min || p > max {
                return false;
            }
            continue;
        }
        let (t, u) = ((min - p) / d, (max - p) / d);
        from = from.max(t.min(u));
        to = to.min(t.max(u));
    }
    from <= to
}

#[cfg(test)]
mod tests {
    use super::*;
    use rizak_core::{Object, Vertex};

    const ALL: [bool; 2] = [true, true];

    fn doc() -> Document {
        let mut d = Document::default();
        let (a, b) = (d.layer("A"), d.layer("B"));
        let circle = |x, r| Shape::Circle { c: pt(x, 0.0), r };
        d.objects = vec![
            Object { layer: b, shape: circle(0.0, 5.0), groups: vec![] },
            Object { layer: a, shape: circle(1000.0, 5.0), groups: vec![] },
            Object { layer: b, shape: circle(0.0, 2.0), groups: vec![] },
        ];
        d
    }

    #[test]
    fn layers_are_contiguous_and_culled() {
        let d = doc();
        let mut s = Scene::new(&d);
        let size = (800.0, 600.0);
        s.update(&d, &View::fit(s.total.unwrap(), 800.0, 600.0), size);
        let all = s.base.mesh.points.len() as i32;
        assert!(s.base.mesh.groups.iter().all(|l| l.1 > 0) && s.base.mesh.groups.iter().map(|l| l.1).sum::<i32>() == all);
        // зблизька далеке коло не будується, а близьке стає гладкішим
        let near = View { center: pt(0.0, 0.0), zoom: 50.0 };
        let before = s.base.mesh.groups[1].1;
        s.update(&d, &near, size);
        assert!(s.base.mesh.groups[0].1 == 0 && s.base.mesh.groups[1].1 > before);
        let v = s.base.mesh.version;
        s.update(&d, &View { center: pt(1.0, 1.0), ..near }, size);
        assert_eq!(s.base.mesh.version, v, "малий зсув не потребує перебудови");
        s.update(&d, &View { center: pt(1000.0, 0.0), ..near }, size);
        assert!(s.base.mesh.groups[0].1 > 0);
    }

    #[test]
    fn picks_nearest_visible() {
        let d = doc();
        let s = Scene::new(&d);
        assert_eq!(s.pick(&d, &ALL, pt(4.9, 0.0), 0.5), Some(0));
        assert_eq!(s.pick(&d, &ALL, pt(2.1, 0.0), 0.5), Some(2));
        assert_eq!(s.pick(&d, &ALL, pt(0.0, 0.0), 0.5), None);
        assert_eq!(s.pick(&d, &[true, false], pt(4.9, 0.0), 0.5), None);
    }

    #[test]
    fn frame_whole_or_touched() {
        let d = doc();
        let s = Scene::new(&d);
        let small = around(pt(0.0, 0.0), 3.0, 3.0);
        assert_eq!(s.in_box(&d, &ALL, small, false), [2]);
        assert_eq!(s.in_box(&d, &ALL, small, true), [2], "велике коло оточує рамку, але не торкається її");
        assert_eq!(s.in_box(&d, &ALL, around(pt(5.0, 0.0), 1.0, 1.0), true), [0]);
        assert_eq!(s.in_box(&d, &ALL, around(pt(0.0, 0.0), 6.0, 6.0), false), [0, 2]);
        assert!(s.in_box(&d, &[true, false], small, true).is_empty());
    }

    #[test]
    fn segment_crossing_without_ends_inside() {
        let r = around(pt(0.0, 0.0), 1.0, 1.0);
        assert!(segment_hits(pt(-5.0, 0.5), pt(5.0, 0.5), r) && segment_hits(pt(-2.0, 0.0), pt(0.0, 2.0), r));
        assert!(!segment_hits(pt(-3.0, 0.0), pt(0.0, 3.0), r) && !segment_hits(pt(2.0, -5.0), pt(2.0, 5.0), r));
    }

    #[test]
    fn snaps_to_ends_and_centers() {
        let mut d = doc();
        // півколо як дуга ламаної: центр (100, 0)
        let v = vec![Vertex { p: pt(90.0, 0.0), bulge: 1.0 }, Vertex { p: pt(110.0, 0.0), bulge: 0.0 }];
        d.objects.push(Object { layer: 0, shape: Shape::Path { v, closed: false }, groups: vec![] });
        d.objects.push(Object { layer: 0, shape: Shape::Line { a: pt(50.0, 50.0), b: pt(60.0, 50.0) }, groups: vec![] });
        let s = Scene::new(&d);
        let snap = |x, y| s.snap(&d, &ALL, 0..d.objects.len(), pt(x, y), 1.0);
        assert_eq!(snap(0.3, 0.2), Some((pt(0.0, 0.0), Snap::Center)));
        assert_eq!(snap(100.4, 0.0), Some((pt(100.0, 0.0), Snap::Center)));
        assert_eq!(snap(110.5, 0.1), Some((pt(110.0, 0.0), Snap::End)));
        assert_eq!(snap(100.2, -9.8), Some((pt(100.0, -10.0), Snap::Mid)), "середина дуги контуру");
        assert_eq!(snap(50.2, 50.2), Some((pt(50.0, 50.0), Snap::End)));
        assert_eq!(snap(55.2, 50.0), Some((pt(55.0, 50.0), Snap::Mid)));
        assert_eq!(snap(57.5, 50.0), None);
        assert_eq!(s.snap(&d, &[true, false], 0..d.objects.len(), pt(0.3, 0.2), 1.0), None);
        assert_eq!(s.snap(&d, &ALL, 3..d.objects.len(), pt(0.3, 0.2), 1.0), None, "лише серед указаних");
    }
}

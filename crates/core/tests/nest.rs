//! Розкладка: відстані, межі аркуша й кількість перевіряємо за самими контурами, незалежно від алгоритму.
use rizak_core::*;
use std::f64::consts::PI;
use std::time::Instant;

fn path(p: &[(f64, f64)]) -> Shape {
    Shape::Path { v: p.iter().map(|p| Vertex { p: pt(p.0, p.1), bulge: 0.0 }).collect(), closed: true }
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
    path(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)])
}
fn ell(x: f64, y: f64, s: f64, arm: f64) -> Shape {
    path(&[(x, y), (x + s, y), (x + s, y + arm), (x + arm, y + arm), (x + arm, y + s), (x, y + s)])
}
fn circle(x: f64, y: f64, r: f64) -> Shape {
    Shape::Circle { c: pt(x, y), r }
}
/// Прямокутник із заокругленими кутами: дуги в ламаній.
fn rounded(x: f64, y: f64, w: f64, h: f64, r: f64) -> Shape {
    let k = (PI / 8.0).tan();
    let v = [(r, 0., 0.), (w - r, 0., k), (w, r, 0.), (w, h - r, k), (w - r, h, 0.), (r, h, k), (0., h - r, 0.), (0., r, k)];
    Shape::Path { v: v.iter().map(|&(a, b, bulge)| Vertex { p: pt(x + a, y + b), bulge }).collect(), closed: true }
}
fn cut(shapes: Vec<Shape>) -> Document {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    d.objects = shapes.into_iter().map(|shape| Object { layer, shape, groups: vec![] }).collect();
    d
}
fn all(d: &Document) -> Parts {
    split_parts(d, &vec![true; d.layers.len()])
}
fn sheet(width: f64, height: f64, margin: f64, gap: f64) -> NestOptions {
    NestOptions { width, height, margin, gap, seconds: 1.0, ..NestOptions::default() }
}
struct Rng(u64);
impl Rng {
    fn next(&mut self, a: f64, b: f64) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        a + (b - a) * ((self.0 >> 33) as f64 / (1u64 << 31) as f64)
    }
}

fn inside(poly: &[Pt], p: Pt) -> bool {
    poly.windows(2).filter(|w| (w[0].y > p.y) != (w[1].y > p.y) && p.x < w[0].x + (w[1].x - w[0].x) * (p.y - w[0].y) / (w[1].y - w[0].y)).count() % 2 == 1
}
fn side(a: Pt, b: Pt, c: Pt) -> f64 {
    let (u, v) = (b - a, c - a);
    (u.x * v.y - u.y * v.x) / u.len().max(1e-12)
}
/// Відстань між ламаними; перетин із заходом глибше 1e-6 — нуль зі знаком мінус.
fn distance(a: &[Pt], b: &[Pt]) -> f64 {
    let mut d = f64::INFINITY;
    for s in a.windows(2) {
        for t in b.windows(2) {
            let (p, q, r, u) = (side(s[0], s[1], t[0]), side(s[0], s[1], t[1]), side(t[0], t[1], s[0]), side(t[0], t[1], s[1]));
            if p.min(q) < -1e-6 && p.max(q) > 1e-6 && r.min(u) < -1e-6 && r.max(u) > 1e-6 {
                return -1.0;
            }
            d = d.min(t[0].dist_to_segment(s[0], s[1])).min(t[1].dist_to_segment(s[0], s[1])).min(s[0].dist_to_segment(t[0], t[1])).min(s[1].dist_to_segment(t[0], t[1]));
        }
    }
    d
}
fn line(d: &Document, ids: &[usize], m: &Affine) -> Vec<Pt> {
    // у тестах кожен контур — одна фігура або відрізки й дуги за порядком обходу
    let mut out: Vec<Pt> = vec![];
    for &i in ids {
        let mut p = d.objects[i].shape.flatten(0.002);
        let near = |q: Pt, i: &usize| d.objects[*i].shape.flatten(0.002).iter().map(|x| x.dist(q)).fold(f64::INFINITY, f64::min);
        let back = match out.last() {
            Some(l) => l.dist(p[p.len() - 1]) < l.dist(p[0]),
            None => ids.len() > 1 && near(p[0], &ids[1]) < near(p[p.len() - 1], &ids[1]),
        };
        if back {
            p.reverse();
        }
        out.extend(p);
    }
    out.push(out[0]);
    out.into_iter().map(|p| m.apply(p)).collect()
}

/// Усі обов'язкові властивості розкладки.
fn verify(d: &Document, parts: &Parts, o: &NestOptions, n: &Nested) {
    let copies = |i: usize| o.copies.get(i).copied().unwrap_or(1);
    let expected: Vec<_> = (0..parts.parts.len()).filter(|i| !n.too_big.contains(i)).flat_map(|i| (0..copies(i)).map(move |c| (i, c))).collect();
    assert_eq!(n.placed.iter().map(|p| (p.part, p.copy)).collect::<Vec<_>>(), expected, "кожна копія — рівно один раз");
    for p in &n.placed {
        let k = match o.turns {
            Turns::None => 360.0,
            Turns::Half => 180.0,
            Turns::Quarter => 90.0,
            Turns::Step(s) => s,
        };
        assert!(((p.angle / k).round() * k - p.angle).abs() < 1e-9 && (0.0..360.0).contains(&p.angle), "кут {}", p.angle);
        let u = p.at.apply_vec(pt(1.0, 0.0));
        assert!(u.dist(Pt::polar(p.angle.to_radians())) < 1e-12 && (p.at.det() - 1.0).abs() < 1e-12);
    }
    // (аркуш, контур, отвори, габарит)
    type Placed = (usize, Vec<Pt>, Vec<Vec<Pt>>, Bounds);
    let lines: Vec<Placed> = n
        .placed
        .iter()
        .map(|p| {
            let part = &parts.parts[p.part];
            let out = line(d, &part.outline, &p.at);
            let b = Bounds::of(out.iter().copied()).unwrap();
            (p.sheet, out, part.holes.iter().map(|h| line(d, h, &p.at)).collect(), b)
        })
        .collect();
    let e = 1e-6;
    for (s, _, _, b) in &lines {
        assert!(*s < n.sheets.len());
        assert!(b.min.x >= o.margin - e && b.min.y >= o.margin - e && b.max.x <= o.width - o.margin + e && b.max.y <= o.height - o.margin + e, "за краєм: {b:?}");
    }
    for (i, a) in lines.iter().enumerate() {
        for b in &lines[..i] {
            let far = a.3.min.x - b.3.max.x > o.gap || b.3.min.x - a.3.max.x > o.gap || a.3.min.y - b.3.max.y > o.gap || b.3.min.y - a.3.max.y > o.gap;
            if a.0 != b.0 || far {
                continue;
            }
            let dist = distance(&a.1, &b.1);
            assert!(dist >= o.gap - 1e-5, "проміжок {dist} < {} між {:?} і {:?}", o.gap, a.3, b.3);
            // одна в одній можна лише в отворі
            for (big, small) in [(a, b), (b, a)] {
                let probe = small.1.windows(2).map(|w| (w[0] + w[1]) * 0.5).find(|p| big.1.windows(2).all(|w| p.dist_to_segment(w[0], w[1]) > 1e-4));
                if probe.is_some_and(|p| inside(&big.1, p)) {
                    assert!(o.in_holes, "деталь на деталі");
                    let hole = big.2.iter().find(|h| inside(h, probe.unwrap())).expect("деталь на матеріалі");
                    assert!(distance(hole, &small.1) >= o.gap - 1e-5);
                }
            }
        }
    }
    assert_eq!(n.sheets.iter().map(|s| s.parts).sum::<usize>(), n.placed.len());
    for (i, s) in n.sheets.iter().enumerate() {
        let b = lines.iter().filter(|l| l.0 == i).map(|l| l.3).reduce(Bounds::union).unwrap();
        assert!(b.min.dist(s.bounds.min) < 0.01 && b.max.dist(s.bounds.max) < 0.01, "{b:?} {:?}", s.bounds);
        assert!((s.fill - 100.0 * s.area / (o.width * o.height)).abs() < 1e-9 && s.fill <= 100.0 + 1e-6);
    }
}
fn run(d: &Document, o: &NestOptions) -> Nested {
    let parts = all(d);
    let n = nest(d, &parts, o, |_| true).unwrap();
    verify(d, &parts, o, &n);
    n
}
fn squares(n: usize, s: f64) -> Document {
    cut((0..n).map(|i| rect(i as f64 * (s + 5.0), 0.0, s, s)).collect())
}

#[test]
fn ten_squares_fill_one_sheet_exactly() {
    for by_shape in [false, true] {
        let mut o = NestOptions { by_shape, ..sheet(100.0, 250.0, 0.0, 0.0) };
        let n = run(&squares(10, 50.0), &o);
        assert_eq!(n.sheets.len(), 1);
        assert!((n.sheets[0].fill - 100.0).abs() < 1e-6 && (n.area - 25000.0).abs() < 1e-6);
        // з проміжком 1 мм два поруч — уже 101 мм, п'ять у стовпчик — 254 мм: на аркуш стає чотири
        o.gap = 1.0;
        assert_eq!(run(&squares(10, 50.0), &o).sheets.len(), 3);
        o.width = 101.0;
        assert_eq!(run(&squares(10, 50.0), &o).sheets.len(), 2);
        // одна деталь у десяти копіях
        o = NestOptions { width: 100.0, gap: 0.0, copies: vec![10], ..o };
        assert_eq!(run(&squares(1, 50.0), &o).sheets.len(), 1);
    }
    // рівно стільки, скільки дозволяють поле й проміжок
    assert_eq!(run(&squares(10, 50.0), &sheet(107.0, 260.0, 3.0, 1.0)).sheets.len(), 1);
    assert_eq!(run(&squares(10, 50.0), &sheet(106.9, 260.0, 3.0, 1.0)).sheets.len(), 2);
}

#[test]
fn circles_reach_the_edges() {
    let d = cut((0..10).map(|i| circle(i as f64 * 60.0, 0.0, 25.0)).collect());
    assert_eq!(run(&d, &sheet(100.0, 250.0, 0.0, 0.0)).sheets.len(), 1);
    // шаховий порядок: за габаритами в смугу 100 увійде 4 ряди по 5, за формою — тісніше
    let o = NestOptions { copies: vec![23], ..sheet(250.0, 200.0, 0.0, 0.0) };
    let one = cut(vec![circle(0.0, 0.0, 20.0)]);
    let (a, b) = (run(&one, &NestOptions { by_shape: false, ..o.clone() }), run(&one, &o));
    assert!(b.sheets.len() <= a.sheets.len());
    let b2 = run(&one, &NestOptions { copies: vec![30], ..o.clone() });
    println!("круги 40 на 250×200: габарити {} арк., форма {} арк.; 30 шт. — {} арк.", a.sheets.len(), b.sheets.len(), b2.sheets.len());
}

#[test]
fn too_big_is_reported_and_stays() {
    let d = cut(vec![rect(0., 0., 300., 300.), rect(400., 0., 50., 50.)]);
    let o = sheet(200.0, 200.0, 0.0, 0.0);
    let n = run(&d, &o);
    assert_eq!((n.too_big.clone(), n.placed.len(), n.sheets.len()), (vec![0], 1, 1));
    let a = apply_nest(&d, &all(&d), &n, &o, 20.0);
    assert_eq!((a.kept.clone(), a.doc.objects.len()), (vec![0], 2));
    assert_eq!(a.doc.objects[0], d.objects[0]);
    assert!(a.sheets[0].min.x >= 320.0 - 1e-9);
    // довга вузька деталь стає навскіс, лише коли кут дозволено
    let long = cut(vec![rect(0., 0., 240., 5.)]);
    assert_eq!(run(&long, &o).too_big, [0]);
    assert!(run(&long, &NestOptions { turns: Turns::Step(15.0), ..o }).too_big.is_empty());
}

#[test]
fn ells_interlock() {
    let d = cut(vec![ell(0., 0., 100., 30.), ell(200., 0., 100., 30.)]);
    for gap in [0.0, 2.0] {
        let o = NestOptions { turns: Turns::Half, ..sheet(400.0, 400.0, 0.0, gap) };
        let size = |n: &Nested| n.sheets[0].bounds.width() * n.sheets[0].bounds.height();
        let (a, b) = (run(&d, &NestOptions { by_shape: false, ..o.clone() }), run(&d, &o));
        println!("дві L, проміжок {gap}: габарити {:.0} мм², форма {:.0} мм²", size(&a), size(&b));
        assert!(b.by_shape && size(&b) < 0.87 * size(&a), "{} {}", size(&a), size(&b));
    }
    // на аркуші 100×130 за габаритами двоє не стають, за формою — так
    let o = NestOptions { turns: Turns::Half, ..sheet(130.0, 132.0, 0.0, 0.0) };
    assert_eq!(run(&d, &NestOptions { by_shape: false, ..o.clone() }).sheets.len(), 2);
    assert_eq!(run(&d, &o).sheets.len(), 1);
}

#[test]
fn small_part_goes_into_hole_only_when_allowed() {
    let d = cut(vec![rect(0., 0., 100., 100.), circle(50., 50., 35.), rect(200., 0., 40., 40.)]);
    let o = NestOptions { in_holes: true, ..sheet(100.0, 100.0, 0.0, 2.0) };
    let n = run(&d, &o);
    assert_eq!(n.sheets.len(), 1);
    assert_eq!(run(&d, &NestOptions { in_holes: false, ..o.clone() }).sheets.len(), 2);
    // квадрат 49 з діагоналлю 69,3 і проміжком 2 в отвір 70 не стане
    let tight = cut(vec![rect(0., 0., 100., 100.), circle(50., 50., 35.), rect(200., 0., 49., 49.)]);
    assert_eq!(run(&tight, &o).sheets.len(), 2);
    // отвір зайнято гравіюванням — туди класти не можна
    let mut busy = d.clone();
    let layer = busy.layer("Гравіювання");
    busy.objects.push(Object { layer, shape: Shape::Line { a: pt(20., 50.), b: pt(80., 52.) }, groups: vec![] });
    let parts = all(&busy);
    assert_eq!(parts.parts[0].inner, [3]);
    let n = nest(&busy, &parts, &NestOptions { height: 100.0, ..o.clone() }, |_| true).unwrap();
    assert_eq!(n.sheets.len(), 2);
    // точний прямокутний отвір без проміжку
    let exact = cut(vec![rect(0., 0., 100., 100.), rect(33.3, 21.7, 40., 40.), rect(200., 0., 40., 40.)]);
    assert_eq!(run(&exact, &NestOptions { gap: 0.0, ..o }).sheets.len(), 1);
}

/// Кілька різних деталей: з прямих, дуг, із заокругленнями, отворами й гравіюванням.
fn mixed(seed: u64, count: usize) -> Document {
    let mut r = Rng(seed);
    let mut d = Document::default();
    let (cut, mark) = (d.layer("Різ"), d.layer("Гравіювання"));
    for i in 0..count {
        let (x, y, s) = (i as f64 * 200.0, r.next(-50.0, 50.0), r.next(20.0, 70.0));
        let mut add = |layer, shape| d.objects.push(Object { layer, shape, groups: vec![] });
        match i % 6 {
            0 => {
                // зірка: сильно ввігнута
                let n = 5 + (s as usize % 4);
                let (small, turn) = (r.next(0.3, 0.6), r.next(0.0, 6.0));
                add(
                    cut,
                    path(&(0..2 * n).map(|k| Pt::polar(turn + PI * k as f64 / n as f64) * if k % 2 == 0 { s } else { s * small }).map(|p| (x + p.x, y + p.y)).collect::<Vec<_>>()),
                );
            }
            1 => add(cut, ell(x, y, 1.5 * s, 0.4 * s)),
            2 => {
                add(cut, rounded(x, y, 2.0 * s, s, 0.2 * s));
                add(cut, circle(x + s, y + 0.5 * s, 0.3 * s));
                add(mark, Shape::Line { a: pt(x + 0.3 * s, y + 0.2 * s), b: pt(x + 0.5 * s, y + 0.8 * s) });
                add(mark, Shape::Arc { c: pt(x + 1.6 * s, y + 0.5 * s), r: 0.2 * s, start: 0.3, sweep: 2.0 });
            }
            3 => add(cut, circle(x, y, 0.6 * s)),
            4 => {
                // півкільце з окремих дуг і відрізків у довільних напрямках
                let c = pt(x, y);
                add(cut, Shape::Arc { c, r: s, start: 0.0, sweep: PI });
                add(cut, Shape::Line { a: pt(x - 0.6 * s, y), b: pt(x - s, y) });
                add(cut, Shape::Arc { c, r: 0.6 * s, start: PI, sweep: -PI });
                add(cut, Shape::Line { a: pt(x + s, y), b: pt(x + 0.6 * s, y) });
            }
            _ => {
                add(cut, rect(x, y, 2.0 * s, 1.8 * s));
                add(cut, rect(x + 0.2 * s, y + 0.2 * s, 1.6 * s, 1.4 * s));
            }
        }
    }
    d
}

#[test]
fn random_parts_keep_gap_and_edges() {
    let runs = if cfg!(debug_assertions) { 6 } else { 24 };
    let mut shaped = 0;
    for seed in 0..runs {
        let d = mixed(seed + 1, 12);
        assert_eq!(all(&d).parts.len(), 12);
        let turns = [Turns::None, Turns::Half, Turns::Quarter, Turns::Step(17.0), Turns::Step(5.0)][seed as usize % 5];
        let gap = [0.0, 0.5, 2.0, 7.0][seed as usize % 4];
        let o = NestOptions { turns, copies: vec![1, 2, 3], in_holes: seed % 2 == 0, ..sheet(420.0, 330.0, (seed % 3) as f64 * 4.0, gap) };
        let a = run(&d, &NestOptions { by_shape: false, ..o.clone() });
        let b = run(&d, &o);
        let key = |n: &Nested| (n.sheets.len(), n.sheets.last().map_or(0.0, |s| s.bounds.width() * s.bounds.height()));
        assert!(key(&b).0 < key(&a).0 || key(&b).0 == key(&a).0 && key(&b).1 <= key(&a).1 + 1e-6, "за формою гірше: {:?} {:?}", key(&a), key(&b));
        assert_eq!(a.too_big, b.too_big);
        shaped += b.by_shape as usize;
        println!("зерно {seed}: габарити {:?}, форма {:?}, перервано {}", key(&a), key(&b), b.interrupted);
    }
    assert!(shaped > runs as usize / 2, "за формою майже не допомагає: {shaped} з {runs}");
}

#[test]
fn applied_document_moves_parts_whole() {
    let mut d = mixed(3, 12);
    let (mark, frame) = (d.layer("Гравіювання"), d.layer("Рамка"));
    d.objects.insert(0, Object { layer: mark, shape: Shape::Line { a: pt(-500., -300.), b: pt(-400., -300.) }, groups: vec![] });
    d.objects.push(Object { layer: frame, shape: rect(-600., -400., 50., 50.), groups: vec![] });
    let parts = split_parts(&d, &[true, true, false]);
    assert_eq!(parts.loose, [0]);
    let o = NestOptions { copies: vec![2, 1, 3, 0], turns: Turns::Step(30.0), ..sheet(400.0, 300.0, 5.0, 2.0) };
    let n = nest(&d, &parts, &o, |_| true).unwrap();
    verify(&d, &parts, &o, &n);
    let a = apply_nest(&d, &parts, &n, &o, 25.0);
    // поза деталями, з нулем копій і з вимкненого шару — на місці
    let mut stay = vec![0, d.objects.len() - 1];
    stay.extend(&parts.parts[3].outline);
    stay.sort();
    assert_eq!(a.kept, stay);
    a.kept.iter().enumerate().for_each(|(i, &k)| assert_eq!(a.doc.objects[i], d.objects[k]));

    let mut at = a.kept.len();
    for p in &n.placed {
        let part = &parts.parts[p.part];
        let mut ids: Vec<usize> = part.outline.iter().chain(part.holes.iter().flatten()).chain(&part.inner).copied().collect();
        ids.sort();
        let new = &a.doc.objects[at..at + ids.len()];
        at += ids.len();
        let (mut p0, mut p1) = (vec![], vec![]);
        for (&i, o) in ids.iter().zip(new) {
            let old = &d.objects[i];
            assert_eq!(o.layer, old.layer);
            assert_eq!(std::mem::discriminant(&o.shape), std::mem::discriminant(&old.shape), "дуга лишається дугою");
            if let (Shape::Arc { r, sweep, .. }, Shape::Arc { r: q, sweep: w, .. }) = (&o.shape, &old.shape) {
                assert!((r - q).abs() < 1e-9 && (sweep - w).abs() < 1e-9);
            }
            if let (Shape::Path { v, .. }, Shape::Path { v: w, .. }) = (&o.shape, &old.shape) {
                assert!(v.iter().zip(w).all(|(a, b)| (a.bulge - b.bulge).abs() < 1e-12));
            }
            // ламана кола завжди починається праворуч, тож порівнюємо центр і радіус
            let points = |s: &Shape| if let Shape::Circle { c, .. } = s { vec![*c] } else { s.flatten(0.5) };
            if let (Shape::Circle { r, .. }, Shape::Circle { r: q, .. }) = (&o.shape, &old.shape) {
                assert!((r - q).abs() < 1e-9);
            }
            p0.extend(points(&old.shape));
            p1.extend(points(&o.shape));
        }
        assert_eq!(p0.len(), p1.len());
        for i in 0..p0.len() {
            for j in 0..i {
                assert!((p0[i].dist(p0[j]) - p1[i].dist(p1[j])).abs() < 1e-9);
            }
        }
        let s = a.sheets[p.sheet];
        assert!(p1.iter().all(|q| s.contains(*q, 1e-6 - o.margin)));
    }
    assert_eq!(at, a.doc.objects.len());
    let kept = a.kept.iter().filter_map(|&i| d.objects[i].shape.bounds()).reduce(Bounds::union).unwrap();
    assert!(a.sheets.iter().all(|s| s.min.x > kept.max.x));
    assert!(a.sheets.windows(2).all(|w| (w[1].min.x - w[0].max.x - 25.0).abs() < 1e-9));
    // повторний розбір нового документа знаходить ті самі деталі
    assert_eq!(split_parts(&a.doc, &[true, true, false]).parts.len(), n.placed.len() + 1);
}

#[test]
fn same_input_same_answer() {
    let d = mixed(7, 12);
    let o = NestOptions { turns: Turns::Step(20.0), in_holes: true, ..sheet(400.0, 300.0, 5.0, 2.0) };
    let (a, b) = (run(&d, &o), run(&d, &o));
    assert!(!a.interrupted && !b.interrupted, "лічильник роботи має спрацьовувати раніше за годинник");
    assert_eq!(a, b);
}

#[test]
fn wrong_input_is_an_error_not_a_panic() {
    let d = squares(2, 50.0);
    let parts = all(&d);
    let ok = sheet(200.0, 200.0, 0.0, 0.0);
    let bad = |o: NestOptions| assert!(nest(&d, &parts, &o, |_| true).is_err(), "{o:?}");
    for v in [0.0, -5.0, f64::NAN, f64::INFINITY] {
        bad(NestOptions { width: v, ..ok.clone() });
        bad(NestOptions { height: v, ..ok.clone() });
    }
    for v in [-1.0, f64::NAN, 100.0] {
        bad(NestOptions { margin: v, ..ok.clone() });
    }
    for v in [-1.0, f64::NAN] {
        bad(NestOptions { gap: v, ..ok.clone() });
        bad(NestOptions { seconds: v, ..ok.clone() });
        bad(NestOptions { turns: Turns::Step(v), ..ok.clone() });
    }
    bad(NestOptions { turns: Turns::Step(0.0), ..ok.clone() });
    bad(NestOptions { copies: vec![usize::MAX, 2], ..ok.clone() });
    assert!(nest(&Document::default(), &parts, &ok, |_| true).is_err());
    let empty = Document::default();
    let n = nest(&empty, &all(&empty), &ok, |_| true).unwrap();
    assert_eq!(n, Nested::default());
    let a = apply_nest(&empty, &all(&empty), &n, &ok, 10.0);
    assert!(a.doc.objects.is_empty() && a.sheets.is_empty());
    let zero = nest(&d, &parts, &NestOptions { copies: vec![0, 0], ..ok.clone() }, |_| true).unwrap();
    assert!(zero.placed.is_empty() && apply_nest(&d, &parts, &zero, &ok, 10.0).doc == d);
    assert_eq!(run(&d, &NestOptions { seconds: 0.0, ..ok }).placed.len(), 2);
}

#[test]
fn curves_and_dense_outlines() {
    // обведена хвиляста пляма з 1500 точок, еліпс і замкнена крива
    let blob = |x: f64, k: f64| {
        path(
            &(0..1500)
                .map(|i| i as f64 * 2.0 * PI / 1500.0)
                .map(|t| Pt::polar(t) * (40.0 + 9.0 * (k * t).sin() + 0.05 * (190.0 * t).sin()))
                .map(|p| (x + p.x, p.y))
                .collect::<Vec<_>>(),
        )
    };
    let ctrl = [(0., 0.), (80., -30.), (90., 60.), (40., 20.), (-20., 70.), (0., 0.)].map(|p| pt(600. + p.0, p.1));
    let spline = Spline::new(3, vec![0., 0., 0., 0., 1., 2., 3., 3., 3., 3.], ctrl.to_vec(), vec![]).unwrap();
    let ellipse = Shape::Ellipse { c: pt(400., 0.), u: pt(50., 10.), v: pt(-3., 15.), start: 0.0, sweep: 2.0 * PI };
    let d = cut(vec![blob(0., 5.), blob(200., 3.), ellipse, Shape::Spline(spline)]);
    for gap in [0.0, 1.5] {
        let o = NestOptions { copies: vec![2; 4], turns: Turns::Step(30.0), ..sheet(300.0, 260.0, 3.0, gap) };
        let n = run(&d, &o);
        assert!(n.too_big.is_empty() && n.by_shape);
    }
    // смужка, тонша за крок обчислень, не ламає розкладку
    let thin = cut(vec![rect(0., 0., 100., 5e-7), rect(0., 50., 20., 20.)]);
    run(&thin, &sheet(200.0, 100.0, 0.0, 1.0));
}

#[test]
fn self_crossing_outline_is_solid() {
    // «вісімка»: обидві половини — матеріал, хоч і обходяться в різні боки
    let d = cut(vec![path(&[(0., 0.), (60., 60.), (60., 0.), (0., 61.)]), rect(100., 0., 25., 25.), rect(200., 0., 25., 25.)]);
    assert_eq!(all(&d).parts.len(), 3);
    run(&d, &NestOptions { turns: Turns::Step(45.0), ..sheet(90.0, 90.0, 0.0, 1.0) });
}

#[test]
fn can_be_cancelled() {
    let d = mixed(5, 24);
    let parts = all(&d);
    let o = NestOptions { seconds: 20.0, copies: vec![10; 24], ..sheet(600.0, 400.0, 5.0, 2.0) };
    assert!(nest(&d, &parts, &o, |_| false).is_err());
    let (mut last, start) = (0.0, Instant::now());
    let n = nest(&d, &parts, &o, |f| {
        assert!((last..=1.0).contains(&f), "поступ лише вперед");
        last = f;
        start.elapsed().as_secs_f64() < 0.1
    })
    .unwrap();
    assert!(n.interrupted && start.elapsed().as_secs_f64() < 1.5, "{:?}", start.elapsed());
    verify(&d, &parts, &o, &n);
}

#[test]
fn speed_and_time_limit() {
    let mut r = Rng(11);
    let d = cut((0..500).map(|i| rect(i as f64 * 100.0, 0.0, r.next(10.0, 90.0), r.next(10.0, 90.0))).collect());
    let mut o = NestOptions { by_shape: false, ..sheet(1000.0, 600.0, 5.0, 2.0) };
    let show = |name: &str, t: Instant, n: &Nested| {
        let full = n.sheets[..n.sheets.len() - 1].iter().map(|s| s.fill).sum::<f64>() / (n.sheets.len() - 1).max(1) as f64;
        println!(
            "{name}: {:.0} мс, {} арк., повні заповнено на {full:.1} %, останній {:.1} %, форма {}, перервано {}",
            t.elapsed().as_secs_f64() * 1e3,
            n.sheets.len(),
            n.sheets.last().unwrap().fill,
            n.by_shape,
            n.interrupted
        );
    };
    let t = Instant::now();
    let n = nest(&d, &all(&d), &o, |_| true).unwrap();
    show("500 прямокутників за габаритами", t, &n);
    verify(&d, &all(&d), &o, &n);
    o = NestOptions { by_shape: true, seconds: 2.0, ..o };
    let t = Instant::now();
    let n = nest(&d, &all(&d), &o, |_| true).unwrap();
    show("500 прямокутників за формою, ліміт 2 с", t, &n);
    assert!(t.elapsed().as_secs_f64() < 2.5);
    let m = mixed(9, 60);
    for (turns, copies) in [(Turns::Quarter, 5), (Turns::Step(10.0), 5), (Turns::Step(1.0), 50)] {
        o = NestOptions { turns, copies: vec![copies; 60], in_holes: true, ..o };
        for by_shape in [false, true] {
            o.by_shape = by_shape;
            let t = Instant::now();
            let n = nest(&m, &all(&m), &o, |_| true).unwrap();
            show(&format!("60 деталей × {copies}, {turns:?}"), t, &n);
            assert!(t.elapsed().as_secs_f64() < 2.5);
            if copies == 5 {
                verify(&m, &all(&m), &o, &n);
            }
        }
    }
    let t = Instant::now();
    let n = nest(&squares(1, 20.0), &all(&squares(1, 20.0)), &NestOptions { copies: vec![20000], ..o }, |_| true).unwrap();
    show("20000 квадратів", t, &n);
    assert_eq!(n.placed.len(), 20000);
}

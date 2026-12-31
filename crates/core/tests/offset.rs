//! Відступи, ширина різу й булеві операції: точні числа та звірка з означенням на випадкових фігурах.
use rizak_core::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn near(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() <= eps, "{a} != {b}");
}
fn line(a: (f64, f64), b: (f64, f64)) -> Shape {
    Shape::Line { a: pt(a.0, a.1), b: pt(b.0, b.1) }
}
fn bulged(p: &[(f64, f64, f64)], closed: bool) -> Shape {
    Shape::Path { v: p.iter().map(|p| Vertex { p: pt(p.0, p.1), bulge: p.2 }).collect(), closed }
}
fn path(p: &[(f64, f64)], closed: bool) -> Shape {
    bulged(&p.iter().map(|p| (p.0, p.1, 0.0)).collect::<Vec<_>>(), closed)
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
    path(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)
}
fn circle(x: f64, y: f64, r: f64) -> Shape {
    Shape::Circle { c: pt(x, y), r }
}
fn rounded() -> Shape {
    let k = (PI / 8.0).tan();
    bulged(&[(10., 0., 0.), (90., 0., k), (100., 10., 0.), (100., 40., k), (90., 50., 0.), (10., 50., k), (0., 40., 0.), (0., 10., k)], true)
}
fn reversed(s: &Shape) -> Shape {
    let Shape::Path { v, closed } = s else { panic!() };
    let n = v.len();
    Shape::Path { v: (0..n).rev().map(|i| Vertex { p: v[i].p, bulge: -v[(i + n - 1) % n].bulge }).collect(), closed: *closed }
}
fn cut(shapes: Vec<Shape>) -> Document {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    d.objects = shapes.into_iter().map(|shape| Object { layer, shape, groups: vec![] }).collect();
    d
}
fn all(d: &Document) -> Vec<usize> {
    (0..d.objects.len()).collect()
}
fn opts(distance: f64) -> OffsetOptions {
    OffsetOptions { distance, ..Default::default() }
}
fn off(shapes: Vec<Shape>, o: &OffsetOptions) -> Vec<Shape> {
    let d = cut(shapes);
    let r = offset(&d, &all(&d), 0, o).unwrap();
    assert_eq!(r.skipped, 0);
    r.objects.into_iter().map(|o| o.shape).collect()
}
fn arcs(s: &Shape) -> Vec<(f64, f64)> {
    s.edges().iter().filter_map(|e| if let Shape::Arc { r, sweep, .. } = e { Some((*r, *sweep)) } else { None }).collect()
}
/// Площа зі знаком, точна для дуг: багатокутник вершин плюс сегменти.
fn area(s: &Shape) -> f64 {
    s.edges()
        .iter()
        .map(|e| match e {
            Shape::Arc { c, r, start, sweep } => {
                let (a, b) = (*c + Pt::polar(*start) * *r, *c + Pt::polar(start + sweep) * *r);
                (a.x * b.y - b.x * a.y + r * r * (sweep - sweep.sin())) / 2.0
            }
            Shape::Line { a, b } => (a.x * b.y - b.x * a.y) / 2.0,
            _ => panic!(),
        })
        .sum()
}
fn total(s: &[Shape]) -> f64 {
    s.iter().map(area).sum()
}
fn size(s: &[Shape]) -> (f64, f64) {
    let b = s.iter().filter_map(Shape::bounds).reduce(Bounds::union).unwrap();
    (b.width(), b.height())
}
/// Точна відстань від точки до прямих і дуг.
fn distance(p: Pt, shapes: &[Shape]) -> f64 {
    let one = |e: &Shape| match e {
        Shape::Line { a, b } => p.dist_to_segment(*a, *b),
        Shape::Arc { c, r, start, sweep } => {
            let turn = ((p - *c).angle() - start) * sweep.signum();
            let ends = p.dist(*c + Pt::polar(*start) * *r).min(p.dist(*c + Pt::polar(start + sweep) * *r));
            if turn.rem_euclid(TAU) <= sweep.abs() { (p.dist(*c) - r).abs() } else { ends }
        }
        _ => panic!(),
    };
    shapes.iter().flat_map(Shape::edges).map(|e| one(&e)).fold(f64::INFINITY, f64::min)
}
/// Точки результату лежать точно на відстані d від вихідних контурів.
fn at_distance(from: &[Shape], to: &[Shape], d: f64) {
    for p in to.iter().flat_map(|s| s.flatten(0.01)) {
        near(distance(p, from), d, 1e-6);
    }
}
/// Чи в зафарбованій фігурі (парність перетинів променя).
fn filled(polys: &[Vec<Pt>], p: Pt) -> bool {
    let cross = |(a, b): (Pt, Pt)| (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y);
    polys.iter().flat_map(|q| (0..q.len()).map(|i| (q[i], q[(i + 1) % q.len()]))).filter(|e| cross(*e)).count() % 2 == 1
}
fn flat(s: &[Shape]) -> Vec<Vec<Pt>> {
    s.iter().map(|s| s.flatten(1e-4)).collect()
}

fn seed() -> u64 {
    std::env::var("SEED").map_or(0, |s| s.parse().unwrap())
}
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
    /// Зірка з прямих і дуг навколо (x, y) в довільному напрямку; дуги неглибокі, тому вона не перетинає себе.
    fn star(&mut self, x: f64, y: f64, r0: f64, r1: f64) -> Shape {
        let n = 5 + (self.next() * 9.0) as usize;
        let mut v: Vec<_> = (0..n)
            .map(|i| {
                let p = pt(x, y) + Pt::polar((i as f64 + self.range(-0.25, 0.25)) * TAU / n as f64) * self.range(r0, r1);
                (p.x, p.y, if self.next() < 0.5 { 0.0 } else { self.range(-0.12, 0.3) })
            })
            .collect();
        if self.next() < 0.3 {
            v.iter_mut().for_each(|v| v.2 = 0.0);
        }
        let s = bulged(&v, true);
        if self.next() < 0.5 { s } else { reversed(&s) }
    }
}

#[test]
fn square_outwards_gets_round_corners() {
    let s = rect(0., 0., 100., 100.);
    for s in [reversed(&s), s] {
        let r = off(vec![s.clone()], &opts(5.0));
        assert_eq!(r.len(), 1);
        near(size(&r).0, 110.0, 1e-9);
        near(size(&r).1, 110.0, 1e-9);
        let a = arcs(&r[0]);
        assert_eq!(a.len(), 4);
        a.iter().for_each(|a| (near(a.0, 5.0, 1e-9), near(a.1, FRAC_PI_2, 1e-9)).0);
        near(area(&r[0]), 1e4 + 4.0 * 100.0 * 5.0 + PI * 25.0, 1e-8);
        at_distance(&[s], &r, 5.0);
    }
}

#[test]
fn square_inwards_stays_sharp() {
    let s = rect(0., 0., 100., 100.);
    for s in [reversed(&s), s] {
        let r = off(vec![s.clone()], &opts(-5.0));
        assert_eq!((r.len(), r[0].edges().len(), arcs(&r[0]).len()), (1, 4, 0));
        near(size(&r).0, 90.0, 1e-9);
        near(area(&r[0]), 8100.0, 1e-8);
        at_distance(&[s], &r, 5.0);
    }
}

#[test]
fn circle_stays_circle() {
    let half = |start| Shape::Arc { c: pt(1e4, -2e4), r: 12.5, start, sweep: PI };
    for s in [vec![circle(1e4, -2e4, 12.5)], vec![half(0.3), half(0.3 + PI)]] {
        for d in [0.1, 3.0, -0.1, -12.4] {
            let r = off(s.clone(), &opts(d));
            let [Shape::Circle { c, r }] = r[..] else { panic!("{r:?}") };
            near(c.dist(pt(1e4, -2e4)), 0.0, 1e-9);
            near(r, 12.5 + d, 1e-9);
        }
        assert!(off(s, &opts(-12.5)).is_empty());
    }
}

#[test]
fn rounded_rectangle() {
    let r = off(vec![rounded()], &opts(0.1));
    assert_eq!((r.len(), r[0].edges().len()), (1, 8));
    arcs(&r[0]).iter().for_each(|a| near(a.0, 10.1, 1e-9));
    let before = 100.0 * 50.0 - (4.0 - PI) * 100.0;
    let around = 2.0 * 80.0 + 2.0 * 30.0 + TAU * 10.0;
    near(area(&r[0]), before + around * 0.1 + PI * 0.01, 1e-8);
    // рівно на радіус: лишається прямокутник без дуг; глибше — менший прямокутник
    for d in [10.0, 12.0] {
        let r = off(vec![rounded()], &opts(-d));
        assert_eq!((r.len(), arcs(&r[0]).len()), (1, 0));
        near(area(&r[0]), (100.0 - 2.0 * d) * (50.0 - 2.0 * d), 1e-6);
    }
}

#[test]
fn arc_beyond_half_turn_stays_one_arc() {
    // три чверті кола радіуса 10 і хорда
    let k = (3.0 * PI / 8.0).tan();
    let s = bulged(&[(10., 0., k), (0., -10., 0.)], true);
    for s in [reversed(&s), s] {
        let r = off(vec![s.clone()], &opts(1.0));
        assert_eq!(r.len(), 1);
        let mut a = arcs(&r[0]);
        a.sort_by(|x, y| x.0.total_cmp(&y.0));
        assert_eq!(a.len(), 3, "{a:?}");
        near(a[2].0, 11.0, 1e-9);
        near(a[2].1, 1.5 * PI, 1e-9);
        at_distance(std::slice::from_ref(&s), &r, 1.0);
        let around = 15.0 * PI + 10.0 * 2f64.sqrt();
        near(area(&r[0]), area(&s).abs() + around + PI, 1e-8);
        let r = off(vec![s.clone()], &opts(-1.0));
        assert_eq!((r.len(), arcs(&r[0]).len()), (1, 1));
        near(arcs(&r[0])[0].0, 9.0, 1e-9);
        at_distance(&[s], &r, 1.0);
    }
}

#[test]
fn too_deep_leaves_nothing() {
    let d = cut(vec![rect(0., 0., 100., 20.)]);
    for depth in [10.0, 10.5, 60.0, 1e5] {
        let r = offset(&d, &[0], 0, &opts(-depth)).unwrap();
        assert_eq!((r.objects.len(), r.vanished, r.skipped), (0, 1, 0), "{depth}");
    }
    assert_eq!(off(vec![rect(0., 0., 100., 20.)], &opts(-9.99)).len(), 1);
}

#[test]
fn narrow_neck_splits_and_narrow_mouth_leaves_pocket() {
    // площа між прямою та двома дугами радіуса d навколо кутів отвору шириною 2h
    let tongue = |d: f64, h: f64| 2.0 * (d * h - (h * (d * d - h * h).sqrt() + d * d * (h / d).asin()) / 2.0);
    // дві кімнати 40×40 з перемичкою завширшки 4
    let s = path(&[(0., 0.), (40., 0.), (40., 18.), (60., 18.), (60., 0.), (100., 0.), (100., 40.), (60., 40.), (60., 22.), (40., 22.), (40., 40.), (0., 40.)], true);
    let r = off(vec![s.clone()], &opts(-3.0));
    assert_eq!(r.len(), 2);
    // кімната 34×34 і гострий язичок між кутами перемички
    r.iter().for_each(|r| near(area(r), 34.0 * 34.0 + tongue(3.0, 2.0), 1e-8));
    at_distance(&[s], &r, 3.0);
    // кишеня 20×20 із входом 2: назовні на 1,5 вхід закривається
    let s = path(&[(0., 0.), (40., 0.), (40., 19.), (30., 19.), (30., 10.), (10., 10.), (10., 30.), (30., 30.), (30., 21.), (40., 21.), (40., 40.), (0., 40.)], true);
    let r = off(vec![s.clone()], &opts(1.5));
    assert_eq!(r.len(), 2);
    let mut a: Vec<_> = r.iter().map(area).collect();
    a.sort_by(f64::total_cmp);
    // кишеня 17×17 з язичком до входу; напрямок у неї зворотний
    near(a[0], -17.0 * 17.0 - tongue(1.5, 1.0), 1e-8);
    at_distance(&[s], &r, 1.5);
}

#[test]
fn contour_from_separate_lines_and_reversed_parts() {
    let d = cut(vec![line((0., 0.), (10., 0.)), line((10., 10.), (10., 0.)), line((10., 10.), (0., 10.)), Shape::Arc { c: pt(0., 5.), r: 5.0, start: FRAC_PI_2, sweep: PI }]);
    let before = d.clone();
    let r = offset(&d, &[3, 1, 0, 2], 0, &opts(1.0)).unwrap();
    assert_eq!(d, before);
    assert_eq!(r.objects.len(), 1);
    near(area(&r.objects[0].shape), 100.0 + 12.5 * PI + (30.0 + 5.0 * PI) + PI, 1e-8);
}

#[test]
fn open_line_both_sides() {
    let s = path(&[(0., 0.), (50., 0.), (50., 30.)], false);
    let one = off(vec![s.clone()], &opts(2.0));
    assert_eq!(one.len(), 1);
    assert!(!one[0].is_closed());
    // ліворуч — усередину кута, без дуги
    near(one[0].length(), 48.0 + 28.0, 1e-9);
    let both = off(vec![s.clone()], &OffsetOptions { both: true, ..opts(2.0) });
    assert_eq!(both.len(), 2);
    near(both.iter().map(Shape::length).sum::<f64>(), 76.0 + 80.0 + PI, 1e-9);
    at_distance(&[s], &both, 2.0);
    let r = off(vec![line((0., 0.), (10., 0.))], &OffsetOptions { both: true, passes: 3, step: 0.5, ..opts(1.0) });
    let mut y: Vec<f64> = r.iter().map(|s| s.ends().unwrap().0.y).collect();
    y.sort_by(f64::total_cmp);
    y.iter().zip([-2., -1.5, -1., 1., 1.5, 2.]).for_each(|(a, b)| near(*a, b, 1e-12));
}

#[test]
fn passes_fill_ring_as_one_figure() {
    // кільце 20/10: усередину матеріалу проходи йдуть з обох меж, доки не зустрінуться
    let ring = vec![circle(0., 0., 20.), circle(0., 0., 10.)];
    let o = OffsetOptions { passes: 20, step: 1.0, region: true, ..opts(-1.0) };
    let mut r: Vec<f64> = off(ring.clone(), &o).iter().map(|s| if let Shape::Circle { r, .. } = s { *r } else { panic!() }).collect();
    r.sort_by(f64::total_cmp);
    assert_eq!(r.len(), 8);
    r.iter().zip([11., 12., 13., 14., 16., 17., 18., 19.]).for_each(|(a, b)| near(*a, b, 1e-9));
    // без region кожне коло меншає саме по собі: 19 + 9
    assert_eq!(off(ring, &OffsetOptions { region: false, ..o }).len(), 19 + 9);
}

#[test]
fn self_crossing_contour() {
    // «вісімка» з двох трикутників; площа зі знаком — нуль
    let s = path(&[(0., 0.), (20., 20.), (20., 0.), (0., 20.)], true);
    let r = off(vec![s.clone()], &opts(-1.0));
    assert_eq!(r.len(), 2);
    let side = |t: f64| t / 2.0 * (t / 2.0); // прямокутний трикутник із гіпотенузою t
    // вписане коло трикутника з гіпотенузою 20: подібне зменшення
    let inr = 10.0 * 2f64.sqrt() * (1.0 - 2f64.sqrt() / 2.0);
    let k = 1.0 - 1.0 / inr;
    near(total(&r), 2.0 * side(20.0) * k * k, 1e-6);
    let r = off(vec![s.clone()], &opts(1.0));
    at_distance(&[s], &r, 1.0);
    assert_eq!(r.len(), 1);
}

#[test]
fn ellipse_and_spline_are_flagged() {
    let e = Shape::Ellipse { c: pt(3., 4.), u: pt(30., 0.), v: pt(0., 20.), start: 0.0, sweep: TAU };
    let spline = Shape::Spline(Spline::through(&[pt(0., 0.), pt(30., 40.), pt(80., 10.), pt(120., 60.)], None, None).unwrap());
    for tol in [0.1, 0.01, 0.001] {
        let d = cut(vec![e.clone(), spline.clone(), circle(0., 0., 5.)]);
        let r = offset(&d, &[0, 1, 2], 0, &OffsetOptions { tol, ..opts(2.0) }).unwrap();
        assert_eq!((r.objects.len(), r.approximated, r.skipped), (3, 2, 0));
        for o in &r.objects {
            let from = if let Shape::Circle { .. } = o.shape {
                continue;
            } else if o.shape.is_closed() {
                &e
            } else {
                &spline
            };
            let exact = from.flatten(1e-5);
            for p in o.shape.flatten(0.01).iter().step_by(7) {
                near(exact.windows(2).map(|w| p.dist_to_segment(w[0], w[1])).fold(f64::INFINITY, f64::min), 2.0, tol);
            }
        }
        println!("допуск {tol}: еліпс {} шматків, крива {}", r.objects[0].shape.edges().len(), r.objects[1].shape.edges().len());
    }
}

#[test]
fn kerf_keeps_part_size() {
    let mut d = cut(vec![rounded(), circle(30., 25., 8.), reversed(&rect(60., 20., 10., 10.)), circle(80., 25., 0.05), line((200., 0.), (210., 0.)), rounded()]);
    let engraving = d.layer("Гравіювання");
    d.objects.push(Object { layer: engraving, shape: rect(40., 5., 10., 5.), groups: vec![] });
    let parts = split_parts(&d, &[true, true]);
    let (k, s) = kerf(&d, &parts, 0.2, 0.01).unwrap();
    assert_eq!(s, KerfStats { shifted: 3, vanished: 1, open: 1, duplicates: 1, ..Default::default() });
    assert_eq!(k.layers, d.layers);
    let shapes: Vec<Shape> = k.objects.iter().map(|o| o.shape.clone()).collect();
    assert_eq!(shapes.len(), 5);
    near(size(&shapes[..1]).0, 100.2, 1e-9);
    near(size(&shapes[..1]).1, 50.2, 1e-9);
    assert_eq!(arcs(&shapes[0]).len(), 4);
    let Shape::Circle { r, .. } = shapes[1] else { panic!() };
    near(2.0 * r, 15.8, 1e-9);
    near(size(&shapes[2..3]).0, 9.8, 1e-9);
    assert_eq!(arcs(&shapes[2]).len(), 0);
    assert_eq!((&shapes[3], &k.objects[4]), (&d.objects[4].shape, &d.objects[6]));
}

#[test]
fn kerf_follows_lines_in_any_order() {
    let d = cut(vec![line((0., 0.), (9., 0.)), line((0., 9.), (0., 0.)), line((9., 9.), (0., 9.)), line((9., 9.), (9., 0.))]);
    let (k, s) = kerf(&d, &split_parts(&d, &[true]), 1.0, 0.01).unwrap();
    assert_eq!((k.objects.len(), s.shifted), (1, 1));
    near(area(&k.objects[0].shape), 81.0 + 36.0 * 0.5 + PI * 0.25, 1e-9);
}

#[test]
fn booleans_of_two_circles() {
    let (r1, r2, d) = (10.0f64, 7.0f64, 9.0f64);
    let (a, b) = (((d * d + r1 * r1 - r2 * r2) / (2.0 * d * r1)).acos(), ((d * d + r2 * r2 - r1 * r1) / (2.0 * d * r2)).acos());
    let lens = r1 * r1 * (a - (2.0 * a).sin() / 2.0) + r2 * r2 * (b - (2.0 * b).sin() / 2.0);
    let (s1, s2) = (PI * r1 * r1, PI * r2 * r2);
    let doc = cut(vec![circle(5., 5., r1), circle(5. + d, 5., r2)]);
    let run = |op| boolean(&doc, &[0], &[1], op, 0, 0.01).unwrap().objects.into_iter().map(|o| o.shape).collect::<Vec<_>>();
    for (op, want, arcs_left) in [(BoolOp::Unite, s1 + s2 - lens, 2), (BoolOp::Intersect, lens, 2), (BoolOp::Subtract, s1 - lens, 2), (BoolOp::Exclude, s1 + s2 - 2.0 * lens, 4)] {
        let r = run(op);
        near(total(&r), want, 1e-9);
        assert_eq!(r.iter().map(|s| arcs(s).len()).sum::<usize>(), arcs_left, "{op:?}");
        r.iter().flat_map(arcs).for_each(|a| near((a.0 - r1).abs().min((a.0 - r2).abs()), 0.0, 1e-9));
    }
}

#[test]
fn booleans_with_holes_and_shared_edges() {
    // пластина з отвором; смуга через отвір
    let d = cut(vec![rect(0., 0., 100., 60.), circle(50., 30., 20.), rect(40., -10., 20., 80.), rect(100., 0., 50., 60.), rect(0., 0., 100., 60.), circle(300., 0., 5.)]);
    let run = |a: &[usize], b: &[usize], op| boolean(&d, a, b, op, 0, 0.01).unwrap().objects.into_iter().map(|o| o.shape).collect::<Vec<_>>();
    let strip = 2.0 * (10.0 * 300f64.sqrt() + 400.0 * (0.5f64).asin()); // смуга ±10 у колі радіуса 20
    let plate = 6000.0 - 400.0 * PI;
    let r = run(&[0, 1], &[2], BoolOp::Subtract);
    assert_eq!(r.len(), 2);
    near(total(&r), plate - (1200.0 - strip), 1e-8);
    let r = run(&[0, 1], &[2], BoolOp::Unite);
    assert_eq!(r.len(), 3); // зовнішній і дві половинки отвору
    near(total(&r), plate + 400.0 + strip, 1e-8);
    let r = run(&[0, 1], &[2], BoolOp::Intersect);
    near(total(&r), 1200.0 - strip, 1e-8);
    assert_eq!(r.len(), 2);
    near(total(&run(&[0, 1], &[2], BoolOp::Exclude)), plate + 1600.0 - 2.0 * (1200.0 - strip), 1e-8);
    // спільна сторона зникає, вершини на прямій — теж
    let r = run(&[0], &[3], BoolOp::Unite);
    assert_eq!((r.len(), r[0].edges().len()), (1, 4));
    near(total(&r), 9000.0, 1e-9);
    assert!(run(&[0], &[3], BoolOp::Intersect).is_empty());
    // та сама фігура
    assert!(run(&[0], &[4], BoolOp::Subtract).is_empty() && run(&[0], &[4], BoolOp::Exclude).is_empty());
    near(total(&run(&[0], &[4], BoolOp::Unite)), 6000.0, 1e-9);
    // окремо; порожнє
    assert_eq!(run(&[0], &[5], BoolOp::Unite).len(), 2);
    assert_eq!((run(&[], &[], BoolOp::Unite).len(), run(&[0], &[], BoolOp::Unite).len(), run(&[], &[0], BoolOp::Subtract).len()), (0, 1, 0));
    let cw = cut(vec![reversed(&rect(0., 0., 10., 10.))]);
    near(area(&boolean(&cw, &[0], &[], BoolOp::Unite, 0, 0.01).unwrap().objects[0].shape), 100.0, 1e-9);
    // контури однієї фігури, що перетинаються, — об'єднуються
    near(total(&run(&[0, 2], &[], BoolOp::Unite)), 6000.0 + 400.0, 1e-9);
}

#[test]
fn bad_input_is_an_error_or_nothing() {
    let nan = f64::NAN;
    let d = cut(vec![
        rect(0., 0., 10., 10.),
        path(&[(0., 0.), (10., 0.), (0., 0.)], true),
        path(&[], true),
        path(&[(1., 1.)], false),
        path(&[(5., 5.), (5., 5.), (5., 5.)], true),
        path(&[(nan, 0.), (1., 0.), (1., 1.)], true),
        circle(0., 0., 0.),
        circle(0., 0., f64::INFINITY),
        path(&[(20., 0.), (30., 0.), (30., 10.), (30., 0.), (20., 0.)], false),
        bulged(&[(0., 0., nan), (1., 0., 0.)], false),
    ]);
    for v in [0.0, nan, f64::INFINITY, -f64::INFINITY, 1e-9, 1e300] {
        assert!(offset(&d, &[0], 0, &opts(v)).is_err());
        assert!(offset(&d, &[0], 0, &OffsetOptions { passes: 2, step: v, ..opts(1.0) }).is_err());
        assert!(kerf(&d, &Parts::default(), v, 0.01).is_err());
        assert!(offset(&d, &[0], 0, &OffsetOptions { tol: v, ..opts(1.0) }).is_err());
        assert!(boolean(&d, &[0], &[0], BoolOp::Unite, 0, v).is_err());
    }
    assert!(kerf(&d, &Parts::default(), -0.2, 0.01).is_err());
    assert!(offset(&d, &[0], 7, &opts(1.0)).is_err());
    assert!(offset(&d, &[0], 0, &OffsetOptions { passes: 0, ..opts(1.0) }).is_err());
    assert_eq!(offset(&d, &[], 0, &opts(1.0)).unwrap(), Derived::default());
    assert_eq!(offset(&d, &[99, usize::MAX], 0, &opts(1.0)).unwrap(), Derived::default());
    for region in [false, true] {
        for v in [1.0, -1.0] {
            let r = offset(&d, &[all(&d), vec![0, 99]].concat(), 0, &OffsetOptions { region, ..opts(v) }).unwrap();
            assert!(!r.objects.is_empty() && r.objects.iter().all(|o| o.shape.is_finite()), "{r:?}");
        }
    }
    boolean(&d, &all(&d), &[0, 99], BoolOp::Exclude, 0, 0.01).unwrap();
    // деталі від іншого креслення
    let b = Bounds { min: pt(0., 0.), max: pt(1., 1.) };
    let stale = Parts { parts: vec![Part { outline: vec![50], holes: vec![vec![], vec![2], vec![5, 6], vec![0], vec![0]], inner: vec![70], bounds: b }], loose: vec![80, 9] };
    let (k, s) = kerf(&d, &stale, 0.2, 0.01).unwrap();
    assert_eq!((k.objects.len(), s.shifted), (d.objects.len(), 1));
}

/// Кожна точка площини за означенням: у збільшеній фігурі ⟺ до вихідної ближче за d.
#[test]
fn random_offsets_match_definition() {
    let rounds = std::env::var("ROUNDS").map_or(100, |s| s.parse().unwrap());
    let (mut rng, mut bad, mut split) = (Rng(7 + seed()), 0, 0);
    for round in 0..rounds {
        let mut s = vec![rng.star(100., 50., 12., 30.)];
        if round % 2 == 0 {
            s.push(rng.star(100., 50., 2., 7.));
            s.push(rng.star(160., 50., 12., 30.));
        }
        let mut d = rng.range(0.05, 9.0) * if rng.next() < 0.6 { -1.0 } else { 1.0 };
        // прямі кути на сітці 10: стінки зникають рівно на відстані 5
        if round % 5 == 1 {
            let mut cell = |a: f64| a + (rng.next() * 5.0).floor() * 10.0;
            let rects = cut((0..5).map(|_| rect(cell(70.), cell(10.), cell(10.), cell(10.))).collect());
            s = boolean(&rects, &[0], &[1, 2, 3, 4], BoolOp::Exclude, 0, 0.01).unwrap().objects.into_iter().map(|o| o.shape).collect();
            d = (d * 2.0).round() / 2.0 + if d.abs() < 0.3 { 5.0 } else { 0.0 };
        }
        // контур, що кілька разів перетинає сам себе: усередині через один
        if round % 5 == 3 {
            s = vec![bulged(&(0..6).map(|_| (rng.range(80., 180.), rng.range(20., 80.), rng.range(-1.2, 1.2) * (rng.next() * 2.0).floor())).collect::<Vec<_>>(), true)];
        }
        let doc = cut(s.clone());
        let r = offset(&doc, &all(&doc), 0, &OffsetOptions { region: true, ..opts(d) }).unwrap();
        let shapes: Vec<Shape> = r.objects.into_iter().map(|o| o.shape).collect();
        split += (shapes.len() > s.len()) as usize;
        let (from, to) = (flat(&s), flat(&shapes));
        let mut wrong = r.skipped;
        for _ in 0..150 {
            let p = pt(rng.range(55., 205.), rng.range(5., 95.));
            let gap = distance(p, &s) * if filled(&from, p) { -1.0 } else { 1.0 };
            wrong += ((gap - d).abs() > 1e-3 && (gap < d) != filled(&to, p)) as usize;
        }
        wrong += shapes.iter().flat_map(|s| s.flatten(0.05)).filter(|p| (distance(*p, &s) - d.abs()).abs() > 1e-6).count();
        if wrong > 0 {
            bad += 1;
            println!("раунд {round}, d = {d}: {wrong}");
        }
    }
    println!("{rounds} фігур, розпалися {split}");
    assert_eq!(bad, 0);
}

#[test]
fn random_open_lines_keep_distance() {
    let mut rng = Rng(5 + seed());
    for _ in 0..300 {
        let s = bulged(&(0..7).map(|_| (rng.range(0., 100.), rng.range(0., 100.), rng.range(-1.5, 1.5) * (rng.next() * 2.0).floor())).collect::<Vec<_>>(), false);
        let d = rng.range(0.05, 6.0);
        let r = off(vec![s.clone()], &OffsetOptions { both: true, ..opts(d) });
        assert!(r.len() > 1 && r.iter().all(|r| !r.is_closed()));
        at_distance(&[s], &r, d);
    }
}

#[test]
fn random_booleans_match_definition() {
    let rounds = std::env::var("ROUNDS").map_or(100, |s| s.parse().unwrap());
    let (mut rng, mut bad) = (Rng(11 + seed()), 0);
    for round in 0..rounds {
        let mut ring = |x: f64, y: f64| vec![rng.star(x, y, 12., 30.), rng.star(x, y, 2., 7.)];
        let (mut a, mut b) = (ring(40., 40.), ring(55., 45.));
        // іноді спільні межі: та сама фігура або прямокутники на сітці
        match round % 5 {
            0 => b = vec![a[0].clone(), ring(40., 40.).remove(1)],
            1 => {
                let mut cell = || (rng.next() * 6.0).floor() * 10.0;
                (a, b) = (vec![rect(cell(), cell(), 10. + cell(), 10. + cell())], vec![rect(cell(), cell(), 10. + cell(), 10. + cell())]);
            }
            _ => {}
        }
        let doc = cut(a.iter().chain(&b).cloned().collect());
        let (ia, ib): (Vec<_>, Vec<_>) = all(&doc).into_iter().partition(|&i| i < a.len());
        let (fa, fb) = (flat(&a), flat(&b));
        for op in [BoolOp::Unite, BoolOp::Intersect, BoolOp::Subtract, BoolOp::Exclude] {
            let Ok(r) = boolean(&doc, &ia, &ib, op, 0, 0.01) else {
                println!("раунд {round}, {op:?}: відмова");
                bad += 1;
                continue;
            };
            let to: Vec<Shape> = r.objects.into_iter().map(|o| o.shape).collect();
            let ft = flat(&to);
            let mut wrong = r.skipped;
            for _ in 0..100 {
                let p = pt(rng.range(0., 100.), rng.range(0., 100.));
                let (x, y) = (filled(&fa, p), filled(&fb, p));
                let want = match op {
                    BoolOp::Unite => x || y,
                    BoolOp::Intersect => x && y,
                    BoolOp::Subtract => x && !y,
                    BoolOp::Exclude => x != y,
                };
                wrong += (want != filled(&ft, p) && distance(p, &a).min(distance(p, &b)) > 1e-3) as usize;
            }
            // межа результату — лише з вихідних меж
            wrong += to.iter().flat_map(|s| s.flatten(0.05)).filter(|p| distance(*p, &a).min(distance(*p, &b)) > 1e-6).count();
            if wrong > 0 {
                bad += 1;
                println!("раунд {round}, {op:?}: {wrong}");
            }
        }
    }
    assert_eq!(bad, 0);
}

/// cargo test --release -p rizak-core --test offset -- --ignored --nocapture
#[test]
#[ignore]
fn speed() {
    let s: Vec<Shape> = (0..5000)
        .flat_map(|i| {
            let m = Affine::translate(pt((i % 70) as f64 * 110.0, (i / 70) as f64 * 60.0));
            [rounded(), circle(50., 25., 8.)].into_iter().flat_map(move |s| s.transform(&m))
        })
        .collect();
    let d = cut(s);
    let parts = split_parts(&d, &[true]);
    let t = std::time::Instant::now();
    let (_, s) = kerf(&d, &parts, 0.2, 0.01).unwrap();
    println!("kerf, {} контурів: {:?}", s.shifted, t.elapsed());
    assert_eq!(s.shifted, 10_000);
    let t = std::time::Instant::now();
    let r = offset(&d, &all(&d), 0, &OffsetOptions { region: true, ..opts(-0.1) }).unwrap();
    println!("одна фігура з {} контурів: {:?}", r.objects.len(), t.elapsed());
}

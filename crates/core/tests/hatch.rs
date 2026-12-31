//! Гравіювання заливкою: площа, отвори, кути й ворожі дані. Де всередині, а де зовні, тести рахують самі, з формул фігур.
use rizak_core::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::time::{Duration, Instant};

fn near(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() <= eps, "{a} != {b}");
}
fn line(a: (f64, f64), b: (f64, f64)) -> Shape {
    Shape::Line { a: pt(a.0, a.1), b: pt(b.0, b.1) }
}
fn path(p: &[(f64, f64)], closed: bool) -> Shape {
    Shape::Path { v: p.iter().map(|p| Vertex { p: pt(p.0, p.1), bulge: 0.0 }).collect(), closed }
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
    path(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)
}
fn sides(x: f64, y: f64, w: f64, h: f64) -> Vec<Shape> {
    let p = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect()
}
fn circle(x: f64, y: f64, r: f64) -> Shape {
    Shape::Circle { c: pt(x, y), r }
}
fn arc(x: f64, y: f64, r: f64, start: f64, sweep: f64) -> Shape {
    Shape::Arc { c: pt(x, y), r, start, sweep }
}
fn doc(shapes: Vec<Shape>) -> Document {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    d.layer("Гравіювання");
    d.objects = shapes.into_iter().map(|s| Object::new(layer, s)).collect();
    d
}
fn opts(step: f64, angle: f64) -> HatchOptions {
    HatchOptions { step, angle, cross: false }
}
fn run(d: &Document, o: &HatchOptions) -> Hatched {
    let sel: Vec<usize> = (0..d.objects.len()).collect();
    hatch(d, &sel, 1, o).unwrap()
}
fn spans(h: &Hatched) -> Vec<(Pt, Pt)> {
    h.objects
        .iter()
        .map(|o| match o.shape {
            Shape::Line { a, b } => (a, b),
            _ => panic!("не відрізок"),
        })
        .collect()
}
/// Заливка без пропусків.
fn fill(shapes: Vec<Shape>, step: f64, angle: f64) -> Vec<(Pt, Pt)> {
    let h = run(&doc(shapes), &opts(step, angle));
    assert_eq!((h.open, h.skipped), (0, 0));
    spans(&h)
}
fn total(s: &[(Pt, Pt)]) -> f64 {
    s.iter().map(|(a, b)| a.dist(*b)).sum()
}
/// Рядки: (номер рядка, проміжки вздовж нього). Номер рахується від нуля координат, а не від фігури.
fn rows(s: &[(Pt, Pt)], step: f64, angle: f64) -> Vec<(i64, Vec<(f64, f64)>)> {
    let (dir, up) = (Pt::polar(angle.to_radians()), Pt::polar(angle.to_radians() + FRAC_PI_2));
    let mut out = std::collections::BTreeMap::<i64, Vec<(f64, f64)>>::new();
    for (a, b) in s {
        let k = a.dot(up) / step - 0.5;
        assert!((k - k.round()).abs() < 1e-6 && (a.dot(up) - b.dot(up)).abs() < 1e-8, "лінія поза сіткою: {a:?} {b:?}");
        out.entry(k.round() as i64).or_default().push((a.dot(dir).min(b.dot(dir)), a.dot(dir).max(b.dot(dir))));
    }
    out.values_mut().for_each(|v| v.sort_by(|a, b| a.0.total_cmp(&b.0)));
    out.into_iter().collect()
}
/// Середини ліній — усередині, середини проміжків між ними й точки за краями — зовні.
fn check_sides(s: &[(Pt, Pt)], step: f64, angle: f64, inside: impl Fn(Pt) -> bool) {
    let (dir, up) = (Pt::polar(angle.to_radians()), Pt::polar(angle.to_radians() + FRAC_PI_2));
    for (k, v) in rows(s, step, angle) {
        let at = |x: f64| dir * x + up * ((k as f64 + 0.5) * step);
        for w in &v {
            assert!(inside(at((w.0 + w.1) / 2.0)), "зовні: рядок {k}, {w:?}");
        }
        for w in v.windows(2) {
            assert!(w[1].0 > w[0].1 && !inside(at((w[0].1 + w[1].0) / 2.0)), "пропуск у рядку {k}: {w:?}");
        }
        assert!(!inside(at(v[0].0 - 1e-3)) && !inside(at(v[v.len() - 1].1 + 1e-3)), "край рядка {k}");
    }
}
/// Псевдовипадкові числа 0..1 — ті самі щоразу.
fn random(seed: u64) -> impl FnMut() -> f64 {
    let mut s = seed;
    move || {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 33) as f64 / (1u64 << 31) as f64
    }
}

#[test]
fn square_by_hand() {
    let s = fill(vec![rect(0.0, 0.0, 10.0, 4.0)], 1.0, 0.0);
    let want = [(0.0, 10.0, 0.5), (10.0, 0.0, 1.5), (0.0, 10.0, 2.5), (10.0, 0.0, 3.5)];
    assert_eq!(s, want.map(|(a, b, y)| (pt(a, y), pt(b, y))));
    let s = fill(vec![rect(0.0, 0.0, 10.0, 4.0)], 1.0, 90.0);
    assert_eq!(s.len(), 10);
    assert!(s.iter().all(|(a, b)| a.x == b.x && a.x.fract() == 0.5 && (a.y - b.y).abs() == 4.0));
}

#[test]
fn makes_only_lines_on_the_layer() {
    let mut d = doc(vec![rect(0.0, 0.0, 10.0, 10.0), circle(50.0, 0.0, 5.0)]);
    d.objects[0].groups = vec![3];
    let before = d.clone();
    let h = hatch(&d, &[0, 0, 99], 1, &opts(1.0, 0.0)).unwrap();
    assert_eq!(d, before);
    assert_eq!(h.objects.len(), 10); // коло не вибране, повтор і зайвий номер не заважають
    assert!(h.objects.iter().all(|o| o.layer == 1 && o.groups.is_empty()));
    assert_eq!(hatch(&d, &[], 1, &opts(1.0, 0.0)).unwrap(), Hatched::default());
}

#[test]
fn circle_and_ellipse_are_exact() {
    for angle in [0.0, 17.0, 45.0, 90.0, 133.0, -30.0, 270.0] {
        let (c, r) = (pt(4000.3, -2500.7), 37.0);
        let s = fill(vec![circle(c.x, c.y, r)], 0.1, angle);
        near(total(&s) * 0.1, PI * r * r, 0.5);
        assert!(s.iter().flat_map(|(a, b)| [a, b]).all(|p| (p.dist(c) - r).abs() < 1e-6));
        check_sides(&s, 0.1, angle, |p| p.dist(c) < r);

        let turn = Affine::rotate(0.4) * Affine::scale(30.0, 8.0);
        let s = fill(vec![Shape::Ellipse { c, u: turn.apply_vec(pt(1.0, 0.0)), v: turn.apply_vec(pt(0.0, 1.0)), start: 1.0, sweep: -TAU }], 0.1, angle);
        let level = |p: Pt| {
            let q = Affine::rotate(-0.4).apply_vec(p - c);
            (q.x / 30.0).hypot(q.y / 8.0)
        };
        near(total(&s) * 0.1, PI * 30.0 * 8.0, 0.5);
        assert!(s.iter().flat_map(|(a, b)| [a, b]).all(|p| (level(*p) - 1.0).abs() < 1e-7));
        check_sides(&s, 0.1, angle, |p| level(p) < 1.0);
    }
    // радіус 200 м: хорди ламаної відхилилися б на 0,025 мм
    let r = 200_000.0;
    let h = (40.0f64 / r).asin();
    let bow = |p: Pt| (p.dist(pt(0.0, -r)) - r).abs() < 1e-6 || p.y.abs() < 1e-6 || (p.x.abs() - 40.0).abs() < 1e-6 || (p.y + 20.0).abs() < 1e-6;
    let y = r * h.cos() - r;
    let shapes = vec![arc(0.0, -r, r, FRAC_PI_2 - h, 2.0 * h), line((-40.0, y), (-40.0, -20.0)), line((-40.0, -20.0), (40.0, -20.0)), line((40.0, -20.0), (40.0, y))];
    assert!(fill(shapes, 0.5, 80.0).iter().all(|(a, b)| bow(*a) && bow(*b)));
}

#[test]
fn spline_ends_lie_on_the_curve() {
    let p = [pt(0., 0.), pt(40., 10.), pt(60., 50.), pt(20., 70.), pt(-10., 30.), pt(0., 0.)];
    let curve = Spline::through(&p, None, None).unwrap();
    let exact = curve.flatten(1e-5);
    for angle in [0.0, 62.0] {
        let s = fill(vec![Shape::Spline(curve.clone())], 0.5, angle);
        for e in s.iter().flat_map(|(a, b)| [a, b]) {
            let d = exact.windows(2).map(|w| e.dist_to_segment(w[0], w[1])).fold(f64::MAX, f64::min);
            assert!(d < 0.002, "{d}");
        }
        let area = exact.windows(2).map(|w| w[0].x * w[1].y - w[1].x * w[0].y).sum::<f64>().abs() / 2.0;
        near(total(&s) * 0.5, area, area * 1e-3);
    }
}

#[test]
fn holes_stay_empty() {
    let c = pt(500.0, 300.0);
    // коло, отвір, острівець в отворі та ще один отвір збоку
    let shapes = vec![circle(c.x, c.y, 50.0), circle(c.x, c.y, 30.0), rect(c.x - 5.0, c.y - 5.0, 10.0, 10.0), circle(c.x + 40.0, c.y, 4.0)];
    let inside = |p: Pt| {
        let q = p - c;
        let hole = q.len() < 30.0 && !(q.x.abs() < 5.0 && q.y.abs() < 5.0) || q.dist(pt(40.0, 0.0)) < 4.0;
        q.len() < 50.0 && !hole
    };
    for angle in [0.0, 30.0, 90.0] {
        let s = fill(shapes.clone(), 0.2, angle);
        near(total(&s) * 0.2, PI * (2500.0 - 900.0 - 16.0) + 100.0, 4.0);
        check_sides(&s, 0.2, angle, inside);
    }
}

/// Паз із двох ліній і двох дуг, намальованих урозкид і в різні боки.
#[test]
fn contour_of_lines_and_arcs() {
    let shapes = vec![line((0.0, 0.0), (40.0, 0.0)), arc(0.0, 10.0, 10.0, FRAC_PI_2, PI), line((0.0, 20.0), (40.0, 20.0)), arc(40.0, 10.0, 10.0, FRAC_PI_2, -PI)];
    let inside = |p: Pt| p.dist_to_segment(pt(0.0, 10.0), pt(40.0, 10.0)) < 10.0;
    for angle in [0.0, 25.0, 90.0, 141.0] {
        let s = fill(shapes.clone(), 0.1, angle);
        near(total(&s) * 0.1, 800.0 + PI * 100.0, 0.6);
        check_sides(&s, 0.1, angle, inside);
        assert!(s.iter().flat_map(|(a, b)| [a, b]).all(|p| (p.dist_to_segment(pt(0.0, 10.0), pt(40.0, 10.0)) - 10.0).abs() < 1e-6));
    }
    // те саме одним контуром з опуклостями, у тому числі дугою понад півколо
    let v = |x, y, bulge| Vertex { p: pt(x, y), bulge };
    let s = fill(vec![Shape::Path { v: vec![v(0.0, 0.0, 0.0), v(40.0, 0.0, 1.0), v(40.0, 20.0, 0.0), v(0.0, 20.0, 1.0)], closed: true }], 0.1, 25.0);
    near(total(&s) * 0.1, 800.0 + PI * 100.0, 0.6);
    let big = Shape::Path { v: vec![v(-6.0, -8.0, 0.0), v(6.0, -8.0, ((TAU - 2.0 * 0.6f64.asin()) / 4.0).tan())], closed: true };
    let s = fill(vec![big], 0.1, 0.0);
    check_sides(&s, 0.1, 0.0, |p| p.len() < 10.0 && p.y > -8.0);
    assert!(total(&s) * 0.1 > PI * 50.0);
}

/// Вершини й сторони точно на лініях заливки.
#[test]
fn vertices_and_sides_on_the_line() {
    let far = 7000.0;
    for (angle, at) in [(0.0, 0.0), (0.0, far), (90.0, far), (30.0, 0.0), (30.0, far), (117.0, far)] {
        let turned = |p: &[(f64, f64)]| {
            let (dir, up) = (Pt::polar(f64::to_radians(angle)), Pt::polar(f64::to_radians(angle) + FRAC_PI_2));
            let p: Vec<_> = p.iter().map(|p| dir * (p.0 + at) + up * (p.1 + at)).map(|p| (p.x, p.y)).collect();
            path(&p, true)
        };
        // ромб: усі вершини на рядках
        let s = fill(vec![turned(&[(0.0, 5.5), (5.0, 0.5), (10.0, 5.5), (5.0, 10.5)])], 1.0, angle);
        near(total(&s), 50.0, 1e-6);
        near(s.iter().map(|(a, b)| a.dist(*b)).fold(0.0, f64::max), 10.0, 1e-6);
        // прямокутник: дві сторони вздовж рядків; одна з них малюється, інша ні, і не шматком
        let s = fill(vec![turned(&[(0.0, 0.5), (10.0, 0.5), (10.0, 4.5), (0.0, 4.5)])], 1.0, angle);
        assert_eq!(s.len(), 4);
        assert!(s.iter().all(|(a, b)| (a.dist(*b) - 10.0).abs() < 1e-6));
        // сходи: сторони вздовж рядків по обидва боки фігури
        let s = fill(vec![turned(&[(0.0, 0.5), (9.0, 0.5), (9.0, 2.5), (6.0, 2.5), (6.0, 4.5), (3.0, 4.5), (3.0, 6.5), (0.0, 6.5)])], 1.0, angle);
        near(total(&s), 18.0 + 12.0 + 6.0, 1e-6);
        assert_eq!(s.len(), 6);
    }
    // коло торкається рядків знизу й згори
    let s = fill(vec![circle(0.0, 0.5, 3.0)], 1.0, 0.0);
    assert_eq!(s.len(), 5);
}

/// Випадкові багатокутники із самоперетинами й вершинами на рядках — проти перебору всіх сторін для кожного рядка.
#[test]
fn random_polygons_match_brute_force() {
    let mut next = random(7);
    for _ in 0..300 {
        let mut polys = vec![];
        for _ in 0..1 + (next() * 4.0) as usize {
            let n = 3 + (next() * 9.0) as usize;
            polys.push((0..n).map(|_| ((next() * 40.0).floor() / 2.0, (next() * 40.0).floor() / 2.0)).collect::<Vec<_>>());
        }
        let h = run(&doc(polys.iter().map(|p| path(p, true)).collect()), &opts(1.0, 0.0));
        let got: std::collections::HashMap<_, _> = rows(&spans(&h), 1.0, 0.0).into_iter().collect();
        for k in -1..21 {
            // рядок через вершину поводиться як зсунутий на волосину вгору
            let y = k as f64 + 0.5 + 1e-9;
            let mut x: Vec<f64> = vec![];
            for p in &polys {
                for (a, b) in p.iter().zip(p.iter().cycle().skip(1)) {
                    if (a.1 > y) != (b.1 > y) {
                        x.push(a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1));
                    }
                }
            }
            x.sort_by(f64::total_cmp);
            let want: f64 = x.chunks(2).map(|w| w[1] - w[0]).sum();
            let row = got.get(&k).cloned().unwrap_or_default();
            near(row.iter().map(|w| w.1 - w.0).sum(), want, 1e-2);
            for w in row {
                let m = (w.0 + w.1) / 2.0;
                let gap = x.iter().any(|x| (x - m).abs() < 1e-3);
                assert!(gap || x.iter().filter(|x| **x < m).count() % 2 == 1, "рядок {k}: {w:?} проти {x:?}");
            }
        }
    }
}

#[test]
fn repeated_contours_do_not_empty_the_shape() {
    let same = |shapes: Vec<Shape>, want: f64| near(total(&fill(shapes, 0.5, 20.0)) * 0.5, want, want * 0.01);
    let round = PI * 400.0;
    same(vec![circle(5.0, 5.0, 20.0); 2], round);
    same(vec![circle(5.0, 5.0, 20.0); 3], round);
    // те саме коло двома дугами
    same(vec![circle(5.0, 5.0, 20.0), arc(5.0, 5.0, 20.0, 1.0, PI), arc(5.0, 5.0, 20.0, 1.0, -PI)], round);
    same([sides(0.0, 0.0, 30.0, 20.0), vec![rect(0.0, 0.0, 30.0, 20.0)]].concat(), 600.0);
    // кожна сторона двічі, та ще й підряд
    same(sides(0.0, 0.0, 30.0, 20.0).into_iter().flat_map(|s| [s.clone(), s]).collect(), 600.0);
    same([sides(0.0, 0.0, 30.0, 20.0), sides(0.0, 0.0, 30.0, 20.0)[1..2].to_vec()].concat(), 600.0);
    same(vec![rect(0.0, 0.0, 30.0, 20.0), path(&[(30.0, 20.0), (30.0, 0.0), (0.0, 0.0), (0.0, 20.0)], true)], 600.0);
    // повтор на іншому шарі
    let mut d = doc(vec![circle(5.0, 5.0, 20.0); 2]);
    d.objects[1].layer = 1;
    near(total(&spans(&run(&d, &opts(0.5, 0.0)))) * 0.5, round, 5.0);
    // повтор отвору
    same(vec![rect(-50.0, -50.0, 100.0, 100.0), circle(0.0, 0.0, 20.0), circle(0.0, 0.0, 20.0)], 10_000.0 - round);
    // сусідні прямокутники зі спільною стороною, намальованою двічі
    same([sides(0.0, 0.0, 30.0, 20.0), sides(30.0, 0.0, 30.0, 20.0)].concat(), 1200.0);
}

#[test]
fn arcs_longer_than_a_turn() {
    for sweep in [TAU, -TAU, 2.0 * TAU, -6.0 * TAU] {
        near(total(&fill(vec![arc(0.0, 0.0, 10.0, 0.3, sweep)], 0.1, 0.0)) * 0.1, PI * 100.0, 0.5);
        let e = Shape::Ellipse { c: pt(0.0, 0.0), u: pt(10.0, 0.0), v: pt(0.0, 5.0), start: 1.0, sweep: sweep * 1.2 };
        near(total(&fill(vec![e], 0.1, 0.0)) * 0.1, PI * 50.0, 0.5);
    }
    // у великого кола кінці дуги на 360° не сходяться через похибку синуса
    let r: f64 = 5e8;
    near(total(&fill(vec![circle(0.0, 0.0, r)], 1e6, 0.0)) * 1e6, PI * r * r, r * r * 1e-2);
}

/// Лінії двох фігур узгоджені, і заливка фігури не залежить від того, що ще вибрано.
#[test]
fn grid_is_absolute() {
    for angle in [0.0, 33.0, 90.0] {
        let (a, b) = (rect(1000.13, 2000.27, 20.0, 20.0), circle(1040.0, 2011.0, 9.0));
        let mut one: Vec<_> = fill(vec![a.clone()], 0.7, angle);
        one.extend(fill(vec![b.clone()], 0.7, angle));
        let both = fill(vec![a, b], 0.7, angle);
        rows(&both, 0.7, angle);
        assert_eq!(both.len(), one.len());
        let has = |p: Pt, q: Pt| both.iter().any(|(a, b)| a.dist(p).max(b.dist(q)).min(a.dist(q).max(b.dist(p))) < 1e-9);
        assert!(one.iter().all(|(p, q)| has(*p, *q)));
    }
    // сусідні фігури: лінія йде далі без розриву на спільній межі
    assert_eq!(fill(vec![rect(0.0, 0.0, 10.0, 5.0), rect(10.0, 0.0, 10.0, 5.0)], 1.0, 0.0).len(), 5);
}

#[test]
fn snake_order() {
    // три фігури в ряд і одна далеко вгорі: порожні рядки не збивають чергування
    let shapes = vec![rect(40.0, 0.0, 10.0, 5.0), rect(0.0, 0.0, 10.0, 5.0), rect(20.0, 0.0, 10.0, 5.0), rect(0.0, 90.0, 10.0, 4.0)];
    let s = fill(shapes, 1.0, 0.0);
    assert_eq!(s.len(), 19);
    let mut last: Option<(Pt, Pt)> = None;
    for (a, b) in s {
        if let Some((p, q)) = last {
            let same = (b.x > a.x) == (q.x > p.x);
            assert_eq!(same, a.y == p.y);
            assert!(a.y >= p.y && (a.y > p.y || (a.x > q.x) == (q.x > p.x)));
        }
        last = Some((a, b));
    }
    // порядок ядра не гірший за рух в один бік
    let d = doc(vec![rect(0.0, 0.0, 100.0, 20.0)]);
    let mut out = d.clone();
    out.objects = run(&d, &opts(0.5, 0.0)).objects;
    let all: Vec<usize> = (0..out.objects.len()).collect();
    assert!(idle_travel(&out, &all, pt(0.0, 0.0)) < 21.0);
}

#[test]
fn cross_adds_the_second_pass() {
    let d = doc(vec![circle(100.0, 50.0, 20.0)]);
    let o = HatchOptions { step: 0.5, angle: 30.0, cross: true };
    let h = spans(&run(&d, &o));
    let (one, two) = (spans(&run(&d, &opts(0.5, 30.0))), spans(&run(&d, &opts(0.5, 120.0))));
    assert_eq!(h, [one, two].concat());
    near(total(&h) * 0.5, 2.0 * PI * 400.0, 5.0);
}

#[test]
fn open_and_empty_contours_are_counted() {
    let d = doc(vec![
        rect(0.0, 0.0, 10.0, 10.0),
        path(&[(20.0, 0.0), (30.0, 0.0), (30.0, 9.0)], false),
        line((40.0, 0.0), (50.0, 5.0)),
        line((50.0, 5.0), (60.0, 0.0)),
        path(&[(0.0, 50.0), (30.0, 80.0)], true), // туди й назад: площі немає
        rect(70.0, 0.6, 10.0, 0.2),               // між двома рядками
    ]);
    let h = run(&d, &opts(1.0, 0.0));
    assert_eq!((h.objects.len(), h.open, h.skipped), (10, 2, 2));
    // вузьку смужку зачіпає другий прохід
    assert_eq!(run(&d, &HatchOptions { step: 1.0, angle: 0.0, cross: true }).skipped, 1);
}

#[test]
fn hostile_options_and_shapes() {
    let d = doc(vec![rect(0.0, 0.0, 10.0, 10.0)]);
    for step in [f64::NAN, 0.0, -1.0, 1e-9, f64::MIN_POSITIVE, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(hatch(&d, &[0], 1, &opts(step, 0.0)).is_err(), "{step}");
    }
    for angle in [f64::NAN, f64::INFINITY] {
        assert!(hatch(&d, &[0], 1, &opts(1.0, angle)).is_err());
    }
    assert!(hatch(&d, &[0], 2, &opts(1.0, 0.0)).is_err());
    assert_eq!(run(&d, &opts(1e300, 1e300)).skipped, 1);
    for bad in [f64::NAN, f64::INFINITY, f64::MAX, 1e300] {
        for s in [circle(bad, 0.0, 1.0), circle(0.0, 0.0, bad), rect(0.0, 0.0, bad, 5.0), arc(0.0, 0.0, 5.0, bad, TAU)] {
            assert!(hatch(&doc(vec![rect(0.0, 0.0, 10.0, 10.0), s]), &[0, 1], 1, &opts(1.0, 0.0)).is_err());
        }
    }
    let start = Instant::now();
    let v = |x: f64, y: f64, bulge| Vertex { p: pt(x, y), bulge };
    let huge = [
        vec![rect(0.0, 0.0, 9e11, 9e11)],
        vec![circle(0.0, 0.0, 9e11); 3000],
        (0..3000).map(|i| circle(i as f64, 0.0, 9e10)).collect(),
        vec![Shape::Path { v: (0..50_000).map(|i| v((i % 2) as f64, i as f64, 1e7)).collect(), closed: true }],
        vec![rect(0.0, 0.0, 1.0, 1e6)],
    ];
    for (i, shapes) in huge.into_iter().enumerate() {
        let d = doc(shapes);
        let sel: Vec<usize> = (0..d.objects.len()).collect();
        let r = hatch(&d, &sel, 1, &opts(0.1, 10.0));
        assert!(r.as_ref().is_err_and(|e| e.contains("ліній")), "{i}: {:?}", r.map(|h| h.objects.len()));
    }
    // тисячі ліній з однієї точки
    let star: Vec<_> = (0..20_000).map(|i| line((0.0, 0.0), (i as f64, 100.0))).collect();
    assert!(run(&doc(star), &opts(1.0, 0.0)).objects.is_empty());
    println!("ворожі: {:?}", start.elapsed());
    assert!(start.elapsed() < Duration::from_secs(20));
}

/// Далеко від нуля пари сторін не губляться.
#[test]
fn far_from_zero() {
    for at in [1e4, -1e6, 1e8] {
        let s = fill(vec![rect(at, at, 10.0, 10.0), circle(at + 5.0, at + 5.0, 3.0)], 0.1, 37.0);
        near(total(&s) * 0.1, 100.0 - PI * 9.0, 0.5);
    }
}

#[test]
fn five_thousand_contours() {
    let mut next = random(3);
    let shapes: Vec<_> = (0..5000)
        .map(|i| {
            let (x, y) = ((i % 71) as f64 * 4.2, (i / 71) as f64 * 4.2);
            let r = 1.0 + next();
            if i % 3 == 0 { rect(x, y, 2.0 * r, 2.0 * r) } else { circle(x + 2.0, y + 2.0, r) }
        })
        .collect();
    let d = doc(shapes);
    let start = Instant::now();
    let h = run(&d, &opts(0.1, 45.0));
    println!("5000 контурів: {:?}, {} ліній", start.elapsed(), h.objects.len());
    assert!(h.objects.len() > 100_000 && h.skipped == 0);
    // без оптимізації та на зайнятому процесорі повільніше
    assert!(start.elapsed() < Duration::from_secs(if cfg!(debug_assertions) { 6 } else { 1 }));
}

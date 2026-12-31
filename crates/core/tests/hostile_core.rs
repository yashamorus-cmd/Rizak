//! Креслення, які зупиняли перевірку, поділ чи показ: пам'ять і час мають бути обмежені, а звичайна поведінка — лишитися.
use rizak_core::{Document, Kind, Object, Shape, Spline, Vertex, check, pt, split_parts};
use std::time::{Duration, Instant};

fn doc(shapes: impl IntoIterator<Item = Shape>) -> Document {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    d.objects = shapes.into_iter().map(|shape| Object { layer, shape, groups: vec![] }).collect();
    d
}
fn line(a: [f64; 2], b: [f64; 2]) -> Shape {
    Shape::Line { a: pt(a[0], a[1]), b: pt(b[0], b[1]) }
}
fn path(v: impl IntoIterator<Item = [f64; 3]>, closed: bool) -> Shape {
    Shape::Path { v: v.into_iter().map(|v| Vertex { p: pt(v[0], v[1]), bulge: v[2] }).collect(), closed }
}
/// limit — секунд у release; у debug код повільніший у десятки разів.
fn timed<T>(name: &str, limit: u64, f: impl FnOnce() -> T) -> T {
    let limit = if cfg!(debug_assertions) { limit * 6 } else { limit };
    let start = Instant::now();
    let r = f();
    println!("{name}: {:?}", start.elapsed());
    assert!(start.elapsed() < Duration::from_secs(limit), "{name}: {:?}", start.elapsed());
    r
}

/// Клітинка сітки біля краю i64: сусідня переповнювала лічильник, у debug це паніка.
#[test]
fn grid_does_not_overflow() {
    let far = f64::MAX;
    for k in [1e18, 1e20, 1e300, far, f64::INFINITY] {
        let d = doc([Shape::Circle { c: pt(0.0, 0.0), r: k }, Shape::Circle { c: pt(0.0, 0.0), r: k }, path([[k, k, 0.0], [-k, -k, 0.0], [k, 0.0, 0.0]], false)]);
        check(&d, 0.1);
        split_parts(&d, &[]);
    }
    // те саме з файла: координати в межах, а дуга між ними — ні
    let d = doc([path([[0.0, 0.0, 9e8], [9e11, 1.0, 9e8], [5.0, 5.0, 0.0]], false)]);
    assert!(!d.objects[0].shape.is_finite());
    check(&d, 0.1);
    assert!(path([[0.0, 0.0, 9e8], [1.0, 1.0, 0.0]], false).is_finite());
}

/// Крива на 100 КБ і дуги величезного радіуса розгорталися в десятки гігабайтів.
#[test]
fn flatten_is_bounded() {
    let n = 3000;
    let ctrl: Vec<_> = (0..n).map(|i| pt((i % 2) as f64 * 1e11, (i % 3) as f64 * 1e11)).collect();
    let s = Shape::Spline(Spline::new(3, (0..n + 4).map(|i| i as f64).collect(), ctrl, vec![]).unwrap());
    timed("крива", 10, || assert!(s.flatten(1e-6).len() < 4_000_000 && s.bounds().is_some() && s.length() > 0.0));
    let arcs = path((0..50_000).map(|i| [(i % 2) as f64, i as f64, 1e8]), false);
    timed("дуги", 10, || {
        let p = arcs.flatten(1e-6);
        assert!(p.len() < 5_000_000 && p[p.len() - 1] == pt(1.0, 49_999.0), "{}", p.len());
    });
    let long = Shape::Arc { c: pt(0.0, 0.0), r: 1.0, start: 0.0, sweep: 9e11 };
    assert!(long.is_finite() && long.flatten(0.01).len() < 5_000_000);
}

#[test]
fn spline_rejects_numbers_that_overflow() {
    let c = vec![pt(0.0, 0.0), pt(1.0, 5.0), pt(3.0, 2.0), pt(4.0, 4.0)];
    let knots = |k: f64| [vec![-k; 4], vec![k; 4]].concat();
    assert!(Spline::new(3, knots(1e308), c.clone(), vec![]).is_none(), "різниця вузлів — нескінченність");
    assert!(Spline::new(3, knots(1.0), c.clone(), vec![1.0, 1e-320, 1.0, 1.0]).is_none());
    assert!(Spline::new(3, knots(1.0), c.clone(), vec![1e300; 4]).is_none());
    let s = Spline::new(3, knots(1.0), c, vec![1e-6, 1.0, 1e6, 1.0]).unwrap();
    assert!(s.flatten(0.01).iter().all(|p| p.x.is_finite() && p.y.is_finite()));
}

/// Тисячі ліній з однієї точки (розетка) давали пару кожної з кожною.
#[test]
fn star_and_petals() {
    let ray = |i: usize, n: usize| (i as f64 / n as f64 * std::f64::consts::TAU).sin_cos();
    let n = 20_000;
    let star = doc((0..n).map(|i| ray(i, n)).map(|(s, c)| line([0.0, 0.0], [1000.0 * c, 1000.0 * s])));
    let p = timed("розетка", 20, || check(&star, 0.1));
    assert!(p.iter().all(|p| p.kind == Kind::Open), "промені не збігаються й нічого не розірвано");
    // пелюстки з двох ліній: кожна має замкнутися сама на себе, хоч у центрі й сходяться тисячі кінців
    let n = 3000;
    let petal = |i| {
        let ((s, c), (t, d)) = (ray(2 * i, 2 * n), ray(2 * i + 1, 2 * n));
        [line([0.0, 0.0], [1000.0 * c, 1000.0 * s]), path([[1000.0 * c, 1000.0 * s, 0.0], [1000.0 * d, 1000.0 * t, 0.0], [0.0, 0.0, 0.0]], false)]
    };
    let flower = doc((0..n).flat_map(petal));
    assert!(timed("пелюстки", 20, || check(&flower, 0.1)).iter().all(|p| p.kind != Kind::Open));
    assert_eq!(timed("деталі з пелюсток", 20, || split_parts(&flower, &[])).parts.len(), n);
}

/// Лінії одна на одній: перелік накладань ріс квадратично й з'їдав пам'ять.
#[test]
fn overlaps_are_bounded() {
    let many = doc((0..6000).map(|i| line([i as f64 * 1e-3, 0.0], [100.0 + i as f64 * 0.05, 0.0])));
    let p = timed("накладання", 20, || check(&many, 0.0));
    let least = if cfg!(debug_assertions) { 10_000 } else { 100_000 };
    assert!((least..=1_100_000).contains(&p.len()), "{}", p.len());
    assert_eq!(p, check(&many, 0.0), "обірваний перелік щоразу той самий");
    let few = doc((0..300).map(|i| line([i as f64 * 1e-3, 0.0], [100.0 + i as f64 * 0.05, 0.0])));
    assert_eq!(check(&few, 0.0).iter().filter(|p| matches!(p.kind, Kind::Overlap { .. })).count(), 300 * 299 / 2, "невеликий перелік повний");
}

#[test]
fn nested_rings() {
    let circles = doc((0..400).map(|i| Shape::Circle { c: pt(0.0, 0.0), r: 1e5 + i as f64 }));
    let p = timed("вкладені кола", 20, || split_parts(&circles, &[]));
    assert_eq!((p.parts.len(), p.parts.iter().map(|p| p.holes.len()).sum::<usize>(), p.loose.len()), (200, 200, 0));
}

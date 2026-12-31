//! Креслення з навмисними дефектами: скільки зробили, стільки й має знайтися.
use rizak_core::*;

fn line(a: (f64, f64), b: (f64, f64)) -> Shape {
    Shape::Line { a: pt(a.0, a.1), b: pt(b.0, b.1) }
}
fn path(p: &[(f64, f64)], closed: bool) -> Shape {
    Shape::Path { v: p.iter().map(|p| Vertex { p: pt(p.0, p.1), bulge: 0.0 }).collect(), closed }
}
fn square(x: f64, y: f64, s: f64) -> Shape {
    path(&[(x, y), (x + s, y), (x + s, y + s), (x, y + s)], true)
}
fn circle(x: f64, y: f64, r: f64) -> Shape {
    Shape::Circle { c: pt(x, y), r }
}
fn doc(shapes: impl IntoIterator<Item = (&'static str, Shape)>) -> Document {
    let mut d = Document::default();
    for (l, shape) in shapes {
        let layer = d.layer(l);
        d.objects.push(Object { layer, shape, groups: vec![] });
    }
    d
}
fn cut(shapes: Vec<Shape>) -> Document {
    doc(shapes.into_iter().map(|s| ("Різ", s)))
}
fn kinds(d: &Document, tol: f64) -> [usize; 5] {
    let mut n = [0; 5];
    for p in check(d, tol) {
        n[match p.kind {
            Kind::Duplicate => 0,
            Kind::Overlap { .. } => 1,
            Kind::Tiny => 2,
            Kind::Gap { .. } => 3,
            Kind::Open => 4,
        }] += 1;
    }
    n
}
fn all(d: &Document) -> Parts {
    split_parts(d, &vec![true; d.layers.len()])
}

#[test]
fn clean_drawing_has_no_false_alarms() {
    let half = |start| Shape::Arc { c: pt(50.0, 5.0), r: 5.0, start, sweep: std::f64::consts::PI };
    let d = cut(vec![
        line((0., 0.), (10., 0.)),
        line((10., 10.), (10., 0.)),
        line((10., 10.), (0., 10.)),
        line((0., 0.), (0., 10.)),
        half(0.0),
        half(std::f64::consts::PI),
        square(20., 0., 10.),
        square(30., 10., 10.), // торкається кутом
        circle(25., 5., 2.),
    ]);
    assert_eq!(kinds(&d, 0.1), [0; 5], "{:?}", check(&d, 0.1));
    let p = all(&d);
    assert_eq!((p.parts.len(), p.loose.len()), (4, 0));
    assert_eq!(p.parts.iter().map(|p| p.holes.len()).sum::<usize>(), 1);
}

#[test]
fn squares_from_lines_touching_at_corner_stay_two_parts() {
    let sq = |x: f64, y: f64| vec![line((x, y), (x + 9., y)), line((x + 9., y), (x + 9., y + 9.)), line((x + 9., y + 9.), (x, y + 9.)), line((x, y + 9.), (x, y))];
    let d = cut([sq(0., 0.), sq(9., 9.)].concat());
    assert_eq!(kinds(&d, 0.1), [0; 5]);
    let p = all(&d);
    assert_eq!(p.parts.iter().map(|p| p.outline.clone()).collect::<Vec<_>>().len(), 2);
}

#[test]
fn finds_every_planted_defect_and_repairs() {
    let d = cut(vec![
        // квадрат із розривом 0,05
        path(&[(0., 0.), (10., 0.), (10., 10.), (0., 10.), (0., 0.05)], false),
        // два відрізки й дуга: розриви 0,04 і 0,06
        line((20., 0.), (30., 0.)),
        Shape::Arc { c: pt(25.0, 0.04), r: 5.0, start: 0.0, sweep: std::f64::consts::PI },
        // дві дуги з розривами: ремонт має додати місток, а не гнути їх
        Shape::Arc { c: pt(45.0, 0.05), r: 5.0, start: 0.0, sweep: std::f64::consts::PI },
        Shape::Arc { c: pt(45.0, 0.0), r: 5.0, start: 0.0, sweep: -std::f64::consts::PI },
        // дублі: той самий, навпаки, коло як ламана
        square(60., 0., 5.),
        path(&[(65., 5.), (65., 0.), (60., 0.), (60., 5.)], true),
        circle(80., 0., 3.),
        Shape::Path { v: vec![Vertex { p: pt(77., 0.), bulge: 1.0 }, Vertex { p: pt(83., 0.), bulge: 1.0 }], closed: true },
        // сміття
        line((100., 0.), (100., 0.0001)),
        // незамкнений контур
        path(&[(110., 0.), (120., 0.), (120., 10.)], false),
        // часткове накладання
        square(130., 0., 10.),
        line((140., 2.), (140., 7.)),
    ]);
    assert_eq!(kinds(&d, 0.1), [2, 1, 1, 5, 2], "{:#?}", check(&d, 0.1));
    let found = check(&d, 0.1);
    let len = found.iter().find_map(|p| if let Kind::Overlap { length } = p.kind { Some(length) } else { None });
    assert!((len.unwrap() - 5.0).abs() < 1e-9);

    let mut h = History::new(d.clone());
    let fix: Vec<_> = found.into_iter().filter(Problem::fixable).collect();
    let r = repair(h.doc(), &fix);
    assert_eq!((r.removed, r.joined), (3, 5));
    assert!(r.max_shift <= 0.1, "{}", r.max_shift);
    assert_eq!(kinds(&r.doc, 0.1), [0, 1, 0, 0, 2], "{:#?}", check(&r.doc, 0.1));
    // дуги не зігнуто
    assert!(d.objects.iter().filter(|o| matches!(o.shape, Shape::Arc { .. })).all(|o| r.doc.objects.contains(o)));

    h.apply(r.doc.clone());
    assert!(h.undo() && **h.doc() == d && !h.can_undo());
    assert!(h.redo() && **h.doc() == r.doc && !h.can_redo());
}

#[test]
fn nothing_changes_without_selection_and_tolerance_matters() {
    let d = cut(vec![path(&[(0., 0.), (10., 0.), (10., 10.), (0., 0.5)], false)]);
    assert_eq!(kinds(&d, 0.1), [0, 0, 0, 0, 1]);
    assert_eq!(kinds(&d, 1.0), [0, 0, 0, 1, 0]);
    assert_eq!(repair(&d, &[]).doc, d);
}

#[test]
fn parts_with_holes_engraving_and_nesting() {
    let d = doc([
        ("Рамка", square(-10., -10., 200.)),
        ("Різ", square(0., 0., 100.)),
        ("Різ", circle(50., 50., 40.)), // отвір
        ("Різ", circle(50., 50., 30.)), // деталь в отворі
        ("Різ", circle(50., 50., 5.)),  // отвір у ній
        ("Гравіювання", square(5., 5., 4.)),
        ("Гравіювання", circle(50., 70., 2.)),
        ("Гравіювання", line((2., 90.), (9., 95.))),
        ("Різ", square(120., 0., 20.)),
        ("Різ", line((150., 0.), (160., 0.))),
    ]);
    let p = split_parts(&d, &[false, true, true]);
    let short: Vec<_> = p.parts.iter().map(|p| (p.outline.clone(), p.holes.clone(), p.inner.clone())).collect();
    assert_eq!(short, [(vec![1], vec![vec![2]], vec![5, 7]), (vec![3], vec![vec![4]], vec![6]), (vec![8], vec![], vec![])]);
    assert_eq!(p.loose, [9]);
}

#[test]
fn large_drawing_is_quick() {
    let mut s = vec![];
    for i in 0..100_000 {
        let (x, y) = ((i % 400) as f64 * 12.0, (i / 400) as f64 * 12.0);
        s.extend([circle(x, y, 5.0), circle(x, y, 2.0)]);
    }
    s.extend((0..20_000).map(|i| line((0., -10.0 - i as f64 * 0.1), (100., -10.0 - i as f64 * 0.1)))); // густе штрихування
    let d = cut(s);
    let t = std::time::Instant::now();
    assert_eq!(kinds(&d, 0.05), [0, 0, 0, 0, 20_000]);
    let (a, t) = (t.elapsed(), std::time::Instant::now());
    assert_eq!(all(&d).parts.len(), 100_000);
    println!("перевірка {a:.2?}, деталі {:.2?}", t.elapsed());
}

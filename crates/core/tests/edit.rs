//! Правка: точні числа, обернені операції, дуги лишаються дугами.
use rizak_core::*;
use std::f64::consts::{FRAC_PI_2, PI, SQRT_2, TAU};

const ORIGIN: Pt = pt(0.0, 0.0);

fn line(a: (f64, f64), b: (f64, f64)) -> Shape {
    Shape::Line { a: pt(a.0, a.1), b: pt(b.0, b.1) }
}
fn path(p: &[(f64, f64, f64)], closed: bool) -> Shape {
    Shape::Path { v: p.iter().map(|&(x, y, bulge)| Vertex { p: pt(x, y), bulge }).collect(), closed }
}
fn circle(x: f64, y: f64, r: f64) -> Shape {
    Shape::Circle { c: pt(x, y), r }
}
fn arc(x: f64, y: f64, r: f64, start: f64, sweep: f64) -> Shape {
    Shape::Arc { c: pt(x, y), r, start, sweep }
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
    Shape::rect(pt(x, y), pt(x + w, y + h)).unwrap()
}
fn doc(shapes: Vec<Shape>) -> Document {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    d.objects = shapes.into_iter().map(|shape| Object { layer, shape, groups: vec![] }).collect();
    d
}
fn all(d: &Document) -> Vec<usize> {
    (0..d.objects.len()).collect()
}
fn spline() -> Shape {
    Shape::Spline(Spline::through(&[pt(0., 0.), pt(10., 20.), pt(30., 5.), pt(40., 5.)], None, None).unwrap())
}
/// По одній фігурі кожного виду, зокрема дуга понад пів кола і з початком за межами ±180°.
fn zoo() -> Document {
    let ellipse = Shape::ellipse(pt(-20., 7.), 9., 4., 0.4).unwrap();
    let rounded = Shape::rounded_rect(pt(5., 5.), pt(65., 35.), 6.).unwrap();
    doc(vec![line((1., 2.), (7., -3.)), arc(4., 5., 3., 4.0, 4.5), circle(-3., 8., 2.5), ellipse, rounded, spline()])
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}
fn near_pt(a: Pt, b: Pt) {
    assert!(a.dist(b) < 1e-9, "{a:?} != {b:?}");
}
fn near_shape(a: &Shape, b: &Shape) {
    let angle = |a: f64, b: f64| near(((a - b) / TAU - ((a - b) / TAU).round()) * TAU, 0.0);
    match (a, b) {
        (Shape::Line { a, b }, Shape::Line { a: a2, b: b2 }) => (near_pt(*a, *a2), near_pt(*b, *b2)).0,
        (Shape::Circle { c, r }, Shape::Circle { c: c2, r: r2 }) => (near_pt(*c, *c2), near(*r, *r2)).0,
        (Shape::Arc { c, r, start, sweep }, Shape::Arc { c: c2, r: r2, start: s2, sweep: w2 }) => {
            near_pt(*c, *c2);
            near(*r, *r2);
            angle(*start, *s2);
            near(*sweep, *w2);
        }
        (Shape::Ellipse { c, u, v, start, sweep }, Shape::Ellipse { c: c2, u: u2, v: v2, start: s2, sweep: w2 }) => {
            [(c, c2), (u, u2), (v, v2)].iter().for_each(|(a, b)| near_pt(**a, **b));
            angle(*start, *s2);
            near(*sweep, *w2);
        }
        (Shape::Path { v, closed }, Shape::Path { v: v2, closed: k2 }) => {
            assert_eq!((v.len(), closed), (v2.len(), k2));
            v.iter().zip(v2).for_each(|(a, b)| (near_pt(a.p, b.p), near(a.bulge, b.bulge)).0);
        }
        (Shape::Spline(a), Shape::Spline(b)) => {
            assert_eq!(a.ctrl().len(), b.ctrl().len());
            a.ctrl().iter().zip(b.ctrl()).for_each(|(a, b)| near_pt(*a, *b));
            a.knots().iter().zip(b.knots()).for_each(|(a, b)| near(*a, *b));
        }
        _ => panic!("різний вид: {a:?} / {b:?}"),
    }
}
fn near_doc(a: &Document, b: &Document) {
    assert_eq!((a.objects.len(), &a.layers), (b.objects.len(), &b.layers));
    a.objects.iter().zip(&b.objects).for_each(|(a, b)| (assert_eq!(a.layer, b.layer), near_shape(&a.shape, &b.shape)).0);
}
fn total(d: &Document) -> f64 {
    d.objects.iter().map(|o| o.shape.length()).sum()
}
fn bbox(d: &Document) -> [f64; 4] {
    let b = selection_bounds(d, &all(d)).unwrap();
    [b.min.x, b.min.y, b.max.x, b.max.y]
}
fn near_box(d: &Document, want: [f64; 4]) {
    bbox(d).into_iter().zip(want).for_each(|(a, b)| near(a, b));
}

#[test]
fn quarter_turns_and_mirrors_are_exact() {
    let d = doc(vec![rect(0.1, 0.2, 10., 5.), arc(1., 2., 3., 0., 1.), circle(4., 5., 6.)]);
    // кут прямокутника, навколо якого крутимо, лишається точно на місці
    let r = rotate(&d, &[0], 90f64.to_radians(), pt(0.1, 0.2)).unwrap().doc;
    let Shape::Path { v, .. } = &r.objects[0].shape else { panic!() };
    assert_eq!(v[0].p, pt(0.1, 0.2));
    assert_eq!(v[1].p.x, 0.1);
    assert_eq!(r.objects[1..], d.objects[1..]);

    let d = doc(vec![line((1., 2.), (3., 4.)), arc(1., 2., 3., 0., 1.), circle(4., 5., 6.)]);
    let shapes = |e: Result<Edited, String>| e.unwrap().doc.objects.into_iter().map(|o| o.shape).collect::<Vec<_>>();
    let ids = all(&d);
    assert_eq!(shapes(rotate(&d, &ids, FRAC_PI_2, ORIGIN)), [line((-2., 1.), (-4., 3.)), arc(-2., 1., 3., FRAC_PI_2, 1.), circle(-5., 4., 6.)]);
    assert_eq!(shapes(rotate(&d, &ids, PI, pt(1., 1.))), [line((1., 0.), (-1., -2.)), arc(1., 0., 3., PI, 1.), circle(-2., -3., 6.)]);
    assert_eq!(shapes(rotate(&d, &ids, -FRAC_PI_2, ORIGIN)), [line((2., -1.), (4., -3.)), arc(2., -1., 3., -FRAC_PI_2, 1.), circle(5., -4., 6.)]);
    assert_eq!(shapes(mirror_x(&d, &ids, 10.)), [line((19., 2.), (17., 4.)), arc(19., 2., 3., PI, -1.), circle(16., 5., 6.)]);
    assert_eq!(shapes(mirror_y(&d, &ids, 0.)), [line((1., -2.), (3., -4.)), arc(1., -2., 3., 0., -1.), circle(4., -5., 6.)]);
    assert_eq!(shapes(mirror(&d, &[0], pt(5., 5.), pt(7., 7.)))[0], line((2., 1.), (4., 3.)));
    assert_eq!(rotate(&d, &ids, 2.0 * TAU, pt(0.3, 0.7)).unwrap().doc, d);
}

#[test]
fn inverse_operations_restore_the_document() {
    let d = zoo();
    let ids = all(&d);
    let p = pt(12.3, -4.5);
    type Op<'a> = Box<dyn Fn(&Document) -> Result<Edited, String> + 'a>;
    let m = Affine::rotate(0.3) * Affine::scale(2.0, -2.0) * Affine::translate(pt(5., 6.));
    let back = Affine::translate(pt(-5., -6.)) * Affine::scale(0.5, -0.5) * Affine::rotate(-0.3);
    let ops: Vec<(Op, Op)> = vec![
        (Box::new(|d| move_by(d, &ids, p)), Box::new(|d| move_by(d, &ids, p * -1.0))),
        (Box::new(|d| rotate(d, &ids, 0.7, p)), Box::new(|d| rotate(d, &ids, -0.7, p))),
        (Box::new(|d| rotate(d, &ids, FRAC_PI_2, p)), Box::new(|d| rotate(d, &ids, 3.0 * FRAC_PI_2, p))),
        (Box::new(|d| scale(d, &ids, 3.0, 3.0, p)), Box::new(|d| scale(d, &ids, 1.0 / 3.0, 1.0 / 3.0, p))),
        (Box::new(|d| mirror_x(d, &ids, 3.3)), Box::new(|d| mirror_x(d, &ids, 3.3))),
        (Box::new(|d| mirror_y(d, &ids, 3.3)), Box::new(|d| mirror_y(d, &ids, 3.3))),
        (Box::new(|d| mirror(d, &ids, p, pt(40., 1.))), Box::new(|d| mirror(d, &ids, pt(40., 1.), p))),
        (Box::new(|d| transform(d, &ids, &m)), Box::new(|d| transform(d, &ids, &back))),
        (Box::new(|d| reverse(d, &ids)), Box::new(|d| reverse(d, &ids))),
    ];
    for (go, back) in &ops {
        let there = go(&d).unwrap();
        assert_ne!(there.doc, d);
        assert_eq!(there.sel, ids);
        near_doc(&back(&there.doc).unwrap().doc, &d);
    }
}

#[test]
fn turning_keeps_lengths_and_size() {
    let d = zoo();
    let ids = all(&d);
    let ([x0, y0, x1, y1], w) = (bbox(&d), total(&d));
    let near_len = |e: &Document| assert!((total(e) - w).abs() < 1e-6, "{} != {w}", total(e)); // криві й еліпс міряються ламаною
    let q = rotate(&d, &ids, FRAC_PI_2, ORIGIN).unwrap().doc;
    // габарит кривої відомий до 1e-6
    bbox(&q).into_iter().zip([-y1, x0, -y0, x1]).for_each(|(a, b)| assert!((a - b).abs() < 2e-6));
    near_len(&q);
    near_len(&mirror_x(&d, &ids, 5.).unwrap().doc);
    let exact = doc(d.objects.iter().map(|o| o.shape.clone()).filter(|s| !matches!(s, Shape::Spline(_) | Shape::Ellipse { .. })).collect());
    let [x0, y0, x1, y1] = bbox(&exact);
    near_box(&rotate(&exact, &all(&exact), FRAC_PI_2, ORIGIN).unwrap().doc, [-y1, x0, -y0, x1]);
    near_box(&mirror_y(&exact, &all(&exact), 1.).unwrap().doc, [x0, 2. - y1, x1, 2. - y0]);
    let turned = rotate(&exact, &all(&exact), 1.234, pt(3., 4.)).unwrap().doc;
    near(total(&turned), total(&exact));
    assert!(turned.objects.iter().all(|o| !matches!(o.shape, Shape::Ellipse { .. })));
    assert_eq!(turned.objects[2].shape.length(), exact.objects[2].shape.length()); // радіус не змінився ні на біт
}

#[test]
fn uneven_scale_splits_and_renumbers() {
    let rounded = Shape::rounded_rect(ORIGIN, pt(100., 50.), 10.).unwrap();
    let d = doc(vec![line((0., 0.), (1., 1.)), rounded, circle(0., 0., 5.), line((5., 5.), (6., 6.))]);
    let e = scale(&d, &[1, 2], 2.0, 1.0, ORIGIN).unwrap();
    assert_eq!(e.doc.objects.len(), 11);
    assert_eq!(e.sel, (1..10).collect::<Vec<_>>());
    assert_eq!((&e.doc.objects[0], &e.doc.objects[10]), (&d.objects[0], &d.objects[3]));
    assert_eq!(e.doc.objects.iter().filter(|o| matches!(o.shape, Shape::Ellipse { .. })).count(), 5);
    assert_eq!(selection_bounds(&e.doc, &e.sel[..8]).map(|b| (b.width().round(), b.height().round())), Some((200., 50.)));
    // контур без дуг не розпадається, рівномірний масштаб дуг не псує
    assert_eq!(scale(&doc(vec![rect(1., 1., 2., 2.)]), &[0], 3., 1., pt(1., 0.)).unwrap().doc, doc(vec![rect(1., 1., 6., 2.)]));
    assert_eq!(scale(&d, &[2], 2., 2., pt(5., 0.)).unwrap().doc.objects[2].shape, circle(-5., 0., 10.));
}

#[test]
fn place_and_resize() {
    use Anchor::*;
    let d = doc(vec![rect(10., 10., 20., 10.), circle(20., 15., 2.)]);
    let put = |a, x, y| bbox(&place(&d, &[0, 1], a, pt(x, y)).unwrap().doc);
    assert_eq!(put((Min, Min), 0., 0.), [0., 0., 20., 10.]);
    assert_eq!(put((Mid, Mid), 0., 0.), [-10., -5., 10., 5.]);
    assert_eq!(put((Max, Min), 0., 0.), [-20., 0., 0., 10.]);
    assert_eq!(put((Mid, Max), 5., 100.), [-5., 90., 15., 100.]);
    let size = |w, h, a, keep| resize(&d, &[0, 1], w, h, a, keep).unwrap();
    near_box(&size(Some(40.), None, (Min, Min), true).doc, [10., 10., 50., 30.]);
    near_box(&size(None, Some(5.), (Max, Max), true).doc, [20., 15., 30., 20.]);
    near_box(&size(Some(40.), Some(10.), (Mid, Mid), true).doc, [10., 10., 30., 20.]);
    near_box(&size(Some(40.), None, (Mid, Min), false).doc, [0., 10., 40., 20.]);
    let e = size(Some(33.3), Some(7.7), (Min, Max), false);
    near_box(&e.doc, [10., 12.3, 43.3, 20.]);
    assert!(matches!(e.doc.objects[1].shape, Shape::Ellipse { .. }));
    // крива: габарит до 1e-6
    let c = doc(vec![spline()]);
    let b = selection_bounds(&resize(&c, &[0], Some(100.), Some(50.), (Min, Min), false).unwrap().doc, &[0]).unwrap();
    assert!((b.width() - 100.).abs() < 1e-5 && (b.height() - 50.).abs() < 1e-5, "{b:?}");
    // горизонтальна лінія: висоту не розтягнути, ширину — можна
    let l = doc(vec![line((0., 5.), (10., 5.))]);
    assert_eq!(resize(&l, &[0], Some(20.), Some(0.), (Min, Min), false).unwrap().doc.objects[0].shape, line((0., 5.), (20., 5.)));
    assert!(resize(&l, &[0], None, Some(3.), (Min, Min), false).is_err());
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(resize(&d, &[0], Some(bad), None, (Min, Min), true).is_err());
    }
}

#[test]
fn align_moves_whole_groups() {
    use Anchor::*;
    let d = doc(vec![rect(0., 0., 10., 10.), circle(5., 5., 2.), rect(20., 5., 4., 4.), rect(40., 30., 6., 2.)]);
    let g = [vec![0, 1], vec![2], vec![3]];
    let boxes = |e: Edited| g.iter().map(|g| selection_bounds(&e.doc, g).unwrap()).map(|b| (b.min.x, b.min.y)).collect::<Vec<_>>();
    let go = |x, y, to| boxes(align(&d, &g, x, y, to).unwrap());
    assert_eq!(go(Some(Min), None, None), [(0., 0.), (0., 5.), (0., 30.)]);
    assert_eq!(go(Some(Max), None, None), [(36., 0.), (42., 5.), (40., 30.)]);
    assert_eq!(go(Some(Mid), None, None), [(18., 0.), (21., 5.), (20., 30.)]);
    assert_eq!(go(None, Some(Min), None), [(0., 0.), (20., 0.), (40., 0.)]);
    assert_eq!(go(None, Some(Max), None), [(0., 22.), (20., 28.), (40., 30.)]);
    assert_eq!(go(None, Some(Mid), None), [(0., 11.), (20., 14.), (40., 15.)]);
    let sheet = Bounds { min: pt(100., 100.), max: pt(200., 200.) };
    assert_eq!(go(Some(Mid), Some(Max), Some(sheet)), [(145., 190.), (148., 196.), (147., 198.)]);
    // отвір поїхав разом із деталлю
    assert_eq!(align(&d, &g, Some(Max), None, None).unwrap().doc.objects[1].shape, circle(41., 5., 2.));
}

#[test]
fn distribute_evenly() {
    // ширини 10, 4, 6, 2; порядок груп навмисно переплутаний
    let d = doc(vec![rect(48., 0., 2., 1.), rect(0., 0., 10., 1.), rect(11., 0., 4., 1.), rect(17., 0., 6., 1.)]);
    let g: Vec<_> = (0..4).map(|i| vec![i]).collect();
    let lefts = |e: Edited, axis| e.doc.objects.iter().map(|o| o.shape.bounds().unwrap().min).map(|p| if axis == Axis::X { p.x } else { p.y }).collect::<Vec<f64>>();
    let same = |a: Vec<f64>, b: [f64; 4]| a.into_iter().zip(b).for_each(|(a, b)| near(a, b));
    let gap = 28. / 3.;
    same(lefts(distribute(&d, &g, Axis::X, Spread::Gaps).unwrap(), Axis::X), [48., 0., 10. + gap, 14. + 2. * gap]);
    let step = 44. / 3.;
    same(lefts(distribute(&d, &g, Axis::X, Spread::Centers).unwrap(), Axis::X), [48., 0., 3. + step, 2. + 2. * step]);
    let up = rotate(&d, &all(&d), FRAC_PI_2, ORIGIN).unwrap().doc;
    same(lefts(distribute(&up, &g, Axis::Y, Spread::Gaps).unwrap(), Axis::Y), [48., 0., 10. + gap, 14. + 2. * gap]);
    assert_eq!(distribute(&d, &g[..2], Axis::X, Spread::Gaps).unwrap().doc, d);
}

#[test]
fn copies_and_arrays() {
    let d = doc(vec![rect(0., 0., 2., 2.), circle(1., 1., 0.5), line((50., 0.), (60., 0.))]);
    let e = duplicate(&d, &[1, 0, 1], pt(5., 6.)).unwrap();
    assert_eq!(e.sel, [3, 4]);
    assert_eq!(e.doc.objects[..3], d.objects[..]);
    assert_eq!((&e.doc.objects[3].shape, &e.doc.objects[4].shape), (&rect(5., 6., 2., 2.), &circle(6., 7., 0.5)));

    let e = array_grid(&d, &[1], 4, 3, pt(10., -20.)).unwrap();
    assert_eq!((e.doc.objects.len(), e.sel.len()), (3 + 11, 12));
    let mut at: Vec<_> = e.sel.iter().map(|&i| e.doc.objects[i].shape.clone()).collect();
    for row in 0..3 {
        for col in 0..4 {
            assert_eq!(at.remove(0), circle(1. + 10. * col as f64, 1. - 20. * row as f64, 0.5));
        }
    }

    // 4 рази по колу: точні чверті
    let c = doc(vec![line((10., 0.), (12., 0.))]);
    let e = array_polar(&c, &[0], 4, ORIGIN, TAU, true).unwrap();
    let want = [line((10., 0.), (12., 0.)), line((0., 10.), (0., 12.)), line((-10., 0.), (-12., 0.)), line((0., -10.), (0., -12.))];
    assert_eq!(e.doc, doc(want.to_vec()));
    // чверть кола на 3 копії, остання стоїть на 90°; без повороту відрізок лишається горизонтальним
    let e = array_polar(&c, &[0], 3, ORIGIN, FRAC_PI_2, false).unwrap();
    assert_eq!(e.doc.objects[2].shape, line((-1., 11.), (1., 11.)));
    let h = 11. * SQRT_2 / 2.;
    near_shape(&e.doc.objects[1].shape, &line((h - 1., h), (h + 1., h)));
    assert_eq!(array_grid(&d, &[0], 1, 1, ORIGIN).unwrap().doc, d);

    for (cols, rows) in [(0, 5), (5, 0), (usize::MAX, 2), (usize::MAX, 1), (100_000, 100_000)] {
        assert!(array_grid(&d, &[0], cols, rows, ORIGIN).is_err());
    }
    assert!(array_polar(&d, &[0], 0, ORIGIN, TAU, true).is_err() && array_polar(&d, &[0], usize::MAX, ORIGIN, TAU, true).is_err());
}

#[test]
fn remove_and_layer() {
    let mut d = doc(vec![circle(0., 0., 1.), circle(1., 0., 1.), circle(2., 0., 1.), circle(3., 0., 1.)]);
    let e = remove(&d, &[2, 0, 2, 99]);
    assert_eq!((e.doc.objects, e.sel), (vec![d.objects[1].clone(), d.objects[3].clone()], vec![]));
    let other = d.layer("Гравіювання");
    let e = set_layer(&d, &[3, 1, 99], other).unwrap();
    assert_eq!(e.doc.objects.iter().map(|o| o.layer).collect::<Vec<_>>(), [0, 1, 0, 1]);
    assert_eq!(e.sel, [1, 3]);
    assert!(set_layer(&d, &[0], 2).is_err());
}

#[test]
fn new_shapes() {
    assert_eq!(Shape::rect(pt(5., 1.), pt(2., 7.)).unwrap(), path(&[(2., 1., 0.), (5., 1., 0.), (5., 7., 0.), (2., 7., 0.)], true));
    let r = Shape::rounded_rect(ORIGIN, pt(100., 50.), 10.).unwrap();
    near(r.length(), 160. + 60. + TAU * 10.);
    assert_eq!(r.edges().iter().filter(|e| matches!(e, Shape::Arc { .. })).count(), 4);
    near_box(&doc(vec![r]), [0., 0., 100., 50.]);
    // завеликий радіус: овал, потім коло
    let r = Shape::rounded_rect(ORIGIN, pt(100., 50.), 1000.).unwrap();
    near(r.length(), 100. + TAU * 25.);
    assert_eq!(r.edges().len(), 6);
    let r = Shape::rounded_rect(ORIGIN, pt(50., 50.), 25.).unwrap();
    near_shape(&r.to_circle().unwrap(), &circle(25., 25., 25.));

    assert_eq!(Shape::polygon(pt(1., 1.), 2., 4, 0.).unwrap(), path(&[(3., 1., 0.), (1., 3., 0.), (-1., 1., 0.), (1., -1., 0.)], true));
    near(Shape::polygon(ORIGIN, 10., 6, 0.3).unwrap().length(), 60.);
    let Shape::Path { v, closed: true } = Shape::star(ORIGIN, 10., 4., 5, FRAC_PI_2).unwrap() else { panic!() };
    assert_eq!((v.len(), v[0].p), (10, pt(0., 10.)));
    v.iter().enumerate().for_each(|(i, v)| near(v.p.len(), if i % 2 == 0 { 10. } else { 4. }));

    assert_eq!(Shape::ellipse(ORIGIN, 5., 5., 1.).unwrap(), circle(0., 0., 5.));
    near_box(&doc(vec![Shape::ellipse(pt(1., 1.), 5., 2., FRAC_PI_2).unwrap()]), [-1., -4., 3., 6.]);

    near_shape(&Shape::circle3(pt(6., 2.), pt(1., 7.), pt(-4., 2.)).unwrap(), &circle(1., 2., 5.));
    near_shape(&Shape::arc3(pt(6., 2.), pt(1., 7.), pt(-4., 2.)).unwrap(), &arc(1., 2., 5., 0., PI));
    near_shape(&Shape::arc3(pt(6., 2.), pt(1., -3.), pt(-4., 2.)).unwrap(), &arc(1., 2., 5., 0., -PI));
    near_shape(&Shape::arc3(pt(6., 2.), pt(-4., 2.), pt(1., -3.)).unwrap(), &arc(1., 2., 5., 0., 1.5 * PI));
    near_shape(&Shape::arc3(pt(1., -3.), pt(-4., 2.), pt(6., 2.)).unwrap(), &arc(1., 2., 5., -FRAC_PI_2, -1.5 * PI));
    for (a, b, c) in [(0., 1., 2.), (0., 0., 1.), (0., 1., 0.), (3., 3., 3.), (0., f64::NAN, 1.)] {
        assert!(Shape::arc3(pt(a, a * 3.), pt(b, b * 3.), pt(c, c * 3.)).is_none());
    }

    let n = f64::NAN;
    for bad in [0., -1., n, f64::INFINITY] {
        assert!(Shape::circle(ORIGIN, bad).is_none() && Shape::ellipse(ORIGIN, 1., bad, 0.).is_none());
        assert!(Shape::polygon(ORIGIN, bad, 5, 0.).is_none() && Shape::star(ORIGIN, 1., bad, 5, 0.).is_none());
    }
    assert!([0., n, f64::INFINITY].iter().all(|&y| Shape::rect(ORIGIN, pt(5., y)).is_none()) && Shape::rounded_rect(ORIGIN, pt(5., 5.), -1.).is_none());
    assert!(Shape::polygon(ORIGIN, 1., 2, 0.).is_none() && Shape::polygon(ORIGIN, 1., 5, n).is_none() && Shape::rounded_rect(ORIGIN, pt(5., 5.), n).is_none());
}

#[test]
fn circle_and_path_convert_exactly() {
    let c = circle(3., 4., 5.);
    let p = c.to_path().unwrap();
    assert_eq!(p, path(&[(8., 4., 1.), (-2., 4., 1.)], true));
    assert_eq!(p.to_circle().unwrap(), c);
    assert_eq!(p.reversed().to_circle().unwrap(), c);
    near(p.length(), c.length());
    // майже коло, вісімка й відкритий контур — не коло
    assert!(path(&[(8., 4., 1.), (-2., 4., 0.999)], true).to_circle().is_none());
    assert!(path(&[(8., 4., 1.), (-2., 4., -1.)], true).to_circle().is_none());
    assert!(path(&[(8., 4., 1.), (-2., 4., 1.)], false).to_circle().is_none());
    assert!(rect(0., 0., 1., 1.).to_circle().is_none());
    let d = zoo();
    let e = to_circles(&to_paths(&d, &all(&d)).unwrap().doc, &all(&d)).unwrap().doc;
    assert_eq!((&e.objects[2], &e.objects[3], &e.objects[4], &e.objects[5]), (&d.objects[2], &d.objects[3], &d.objects[4], &d.objects[5]));
    near(total(&e), total(&d));
}

#[test]
fn join_builds_one_contour_and_explode_takes_it_apart() {
    // паз: два відрізки й два пів кола, все вперемішку й у різних напрямках
    let slot = vec![line((10., 0.), (0., 0.)), arc(10., 5., 5., FRAC_PI_2, -PI), line((10., 10.), (0., 10.)), arc(0., 5., 5., FRAC_PI_2, PI)];
    let mut d = doc(slot);
    d.objects.insert(0, Object { layer: 0, shape: circle(100., 100., 1.), groups: vec![] });
    let e = join(&d, &all(&d), 1e-6).unwrap();
    assert_eq!((e.doc.objects.len(), &e.sel[..]), (2, &[0, 1][..]));
    let s = &e.doc.objects[1].shape;
    let Shape::Path { v, closed: true } = s else { panic!("{s:?}") };
    assert_eq!(v.len(), 4);
    near(s.length(), 20. + TAU * 5.);
    near_box(&Document { objects: vec![e.doc.objects[1].clone()], ..d.clone() }, [-5., 0., 15., 10.]);
    let x = explode(&e.doc, &e.sel).unwrap();
    assert_eq!((x.doc.objects.len(), x.sel.len()), (5, 5));
    assert_eq!(x.doc.objects.iter().filter(|o| matches!(o.shape, Shape::Arc { .. })).count(), 2);
    near(total(&x.doc), total(&d));
}

#[test]
fn join_keeps_big_arcs() {
    // дуга на 270° з хвостиками, у прямому і зворотному напрямку
    for (start, sweep) in [(0., 1.5 * PI), (1.5 * PI, -1.5 * PI)] {
        let d = doc(vec![line((10., 0.), (5., 0.)), arc(0., 0., 5., start, sweep), line((0., -5.), (0., -9.))]);
        let e = join(&d, &all(&d), 1e-6).unwrap().doc;
        let Shape::Path { v, closed: false } = &e.objects[0].shape else { panic!() };
        assert_eq!((e.objects.len(), v.len(), v[0].p, v[3].p), (1, 4, pt(10., 0.), pt(0., -9.)));
        assert!(v[1].bulge > 1.0);
        near_box(&e, [-5., -9., 10., 5.]);
        near(total(&e), total(&d));
        near_shape(&explode(&e, &[0]).unwrap().doc.objects[1].shape, &arc(0., 0., 5., 0., 1.5 * PI));
    }
    // майже повне коло: довжина ціла
    let d = doc(vec![arc(0., 0., 5., 0.3, TAU - 1e-4), line((5. * 0.3f64.cos(), 5. * 0.3f64.sin()), (20., 0.))]);
    let e = join(&d, &all(&d), 1e-6).unwrap().doc;
    assert_eq!(e.objects.len(), 1);
    near(total(&e), total(&d));
}

#[test]
fn join_restores_shuffled_contours() {
    let mut seed = 1u64;
    let mut rnd = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as f64 / (1u64 << 31) as f64
    };
    for round in 0..200 {
        let (n, closed) = (3 + round % 20, round % 2 == 0);
        // вершини далеко одна від одної, bulge від -4 до 4: дуги аж до 300°
        let v: Vec<_> = (0..n).map(|i| (i as f64 * 7. + rnd(), rnd() * 50., if rnd() < 0.4 { 0. } else { rnd() * 8. - 4. })).collect();
        let whole = doc(vec![path(&v, closed)]);
        let mut parts = explode(&whole, &[0]).unwrap().doc;
        for i in (1..parts.objects.len()).rev() {
            parts.objects.swap(i, (rnd() * (i + 1) as f64) as usize);
        }
        let some: Vec<_> = all(&parts).into_iter().filter(|_| rnd() < 0.5).collect();
        let parts = reverse(&parts, &some).unwrap().doc;
        let e = join(&parts, &all(&parts), 1e-6).unwrap().doc;
        assert_eq!((e.objects.len(), e.objects[0].shape.is_closed()), (1, closed), "{round}");
        near(total(&e), total(&whole));
        near_box(&e, bbox(&whole));
        let again = explode(&e, &[0]).unwrap().doc;
        assert_eq!(again.objects.len(), parts.objects.len());
        near(total(&again), total(&whole));
    }
}

#[test]
fn join_tolerance_and_layers() {
    let parts = vec![line((0., 0.), (10., 0.)), line((10.04, 0.), (10., 10.)), line((10., 10.), (0., 0.03))];
    let d = doc(parts.clone());
    assert_eq!(join(&d, &all(&d), 0.01).unwrap().doc.objects.len(), 2);
    let e = join(&d, &all(&d), 0.05).unwrap().doc;
    assert!(e.objects.len() == 1 && e.objects[0].shape.is_closed());
    // розрив закриває відрізок, дуга лишається точною
    let d2 = doc(vec![line((10., 0.03), (5.02, 0.03)), arc(0., 0., 5., 0., PI)]);
    let j = join(&d2, &[0, 1], 0.1).unwrap().doc;
    near_shape(&j.objects[0].shape.edges()[1], &arc(0., 0., 5., 0., PI));
    // інший шар — інший контур; невибране не чіпаємо
    let mut other = d.clone();
    other.objects[1].layer = other.layer("Інший");
    assert_eq!(join(&other, &all(&d), 0.05).unwrap().doc.objects.len(), 2);
    assert_eq!(join(&d, &[0], 0.05).unwrap().doc, d);
    // дублі не склеюються в нульовий контур, відкритий контур із зімкнутими кінцями замикається
    let twins = doc(vec![parts[0].clone(), parts[0].clone()]);
    assert_eq!(join(&twins, &[0, 1], 0.05).unwrap().doc, twins);
    let open = doc(vec![path(&[(0., 0., 0.), (9., 0., 0.), (9., 9., 0.), (0., 0., 0.)], false)]);
    assert_eq!(join(&open, &[0], 0.).unwrap().doc.objects[0].shape, path(&[(0., 0., 0.), (9., 0., 0.), (9., 9., 0.)], true));
    // два квадрати, що торкаються кутом, лишаються двома
    let sq = |x: f64| explode(&doc(vec![rect(x, x, 9., 9.)]), &[0]).unwrap().doc.objects.into_iter().map(|o| o.shape).collect::<Vec<_>>();
    let d = doc([sq(0.), sq(9.)].concat());
    let e = join(&d, &all(&d), 1e-3).unwrap().doc;
    assert!(e.objects.len() == 2 && e.objects.iter().all(|o| o.shape.is_closed()));
    near(total(&e), 72.);
    for bad in [-1.0, f64::NAN, f64::INFINITY] {
        assert!(join(&d, &[0], bad).is_err());
    }
}

#[test]
fn reversed_runs_backwards() {
    for o in zoo().objects.iter().filter(|o| !matches!(o.shape, Shape::Circle { .. })) {
        let (a, mut b) = (o.shape.flatten(0.01), o.shape.reversed().flatten(0.01));
        b.reverse();
        assert_eq!(a.len(), b.len());
        a.iter().zip(&b).for_each(|(a, b)| near_pt(*a, *b));
    }
}

#[test]
fn bad_input_never_panics() {
    let (n, inf) = (f64::NAN, f64::INFINITY);
    let mut d = zoo();
    let broken = [
        circle(n, 0., 1.),
        circle(0., 0., 0.),
        path(&[], true),
        path(&[(1., 1., 0.)], false),
        path(&[(1., 1., 1.), (1., 1., 1.)], true),
        line((inf, 0.), (1., 1.)),
        line((2., 2.), (2., 2.)),
    ];
    d.objects.extend(broken.into_iter().map(|shape| Object { layer: 0, shape, groups: vec![] }));
    let finite = |d: &Document| d.objects.iter().filter(|o| o.shape.is_finite()).count();
    let good = finite(&d);
    let mut everything = all(&d);
    everything.extend([999, usize::MAX]);
    for sel in [vec![], vec![999], everything] {
        let g = [sel.clone(), vec![], vec![1000], vec![0], vec![1]];
        for x in [0.0, 1.0, -2.5, 1e-300, 1e11, 1e300, n, inf] {
            let p = pt(x, 1.0);
            let a = (Anchor::Mid, Anchor::Max);
            let b = Bounds { min: p, max: pt(5., 5.) };
            let results = [
                move_by(&d, &sel, p),
                rotate(&d, &sel, x, p),
                scale(&d, &sel, x, 1.0, ORIGIN),
                scale(&d, &sel, x, x, p),
                mirror_x(&d, &sel, x),
                mirror(&d, &sel, p, pt(1., 1.)),
                transform(&d, &sel, &Affine { a: x, b: 1.0, c: 1.0, d: 1.0, e: x, f: 0.0 }),
                place(&d, &sel, a, p),
                resize(&d, &sel, Some(x), None, a, true),
                resize(&d, &sel, Some(x), Some(3.0), a, false),
                align(&d, &g, Some(Anchor::Min), Some(Anchor::Mid), Some(b)),
                align(&d, &g, Some(Anchor::Min), Some(Anchor::Mid), None),
                distribute(&d, &g, Axis::X, Spread::Gaps),
                distribute(&d, &g, Axis::Y, Spread::Centers),
                duplicate(&d, &sel, p),
                array_grid(&d, &sel, 3, 2, p),
                array_polar(&d, &sel, 3, p, x, true),
                array_polar(&d, &sel, 3, p, x, false),
                join(&d, &sel, x),
                explode(&d, &sel),
                reverse(&d, &sel),
                to_paths(&d, &sel),
                to_circles(&d, &sel),
            ];
            for (i, r) in results.iter().enumerate() {
                if let Ok(e) = r {
                    assert!(e.doc.objects.len() - finite(&e.doc) <= d.objects.len() - good, "операція {i}, x = {x}");
                    assert!(e.sel.iter().all(|&i| i < e.doc.objects.len()));
                }
                let affects = i < 2 || (4..6).contains(&i);
                assert!(!(affects && !x.is_finite() && r.is_ok()), "операція {i} прийняла {x}");
            }
        }
        remove(&d, &sel);
        selection_bounds(&d, &sel);
    }
    assert!(scale(&d, &[0], 0.0, 1.0, ORIGIN).is_err());
    assert_eq!(rotate(&d, &[], 1.0, ORIGIN).unwrap().sel, []);
    let empty = Document::default();
    assert_eq!(join(&empty, &[0], 0.1).unwrap().doc, empty);
    assert_eq!(array_grid(&empty, &[0], 5, 5, ORIGIN).unwrap().doc, empty);
}

/// Час має сенс лише в release: cargo test --release -- --nocapture
#[test]
fn two_hundred_thousand_objects() {
    let z = zoo();
    let shapes = (0..200_000).map(|i| z.objects[i % z.objects.len()].shape.clone()).collect();
    let d = doc(shapes);
    let ids = all(&d);
    let timed = |name: &str, f: &dyn Fn() -> Edited| {
        let t = std::time::Instant::now();
        let e = f();
        println!("{name}: {:?}", t.elapsed());
        (e, t.elapsed().as_secs_f64())
    };
    let (e, t) = timed("перемістити", &|| move_by(&d, &ids, pt(1., 2.)).unwrap());
    assert_eq!(e.sel.len(), 200_000);
    timed("повернути", &|| rotate(&d, &ids, 0.3, pt(1., 2.)).unwrap());
    let lines = doc((0..200_000).map(|i| line((i as f64, 0.), (i as f64 + 1., 0.))).collect());
    let (e, j) = timed("з'єднати", &|| join(&lines, &ids, 0.01).unwrap());
    assert_eq!(e.doc.objects.len(), 1);
    if !cfg!(debug_assertions) {
        assert!(t < 0.5 && j < 2.0, "{t} {j}");
    }
}

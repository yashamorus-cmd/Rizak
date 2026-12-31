//! Перетини, обрізання, ніж: точки там, де їх дає геометрія, і жоден шматок не губиться.
use rizak_core::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-7, "{a} != {b}");
}
fn line(a: (f64, f64), b: (f64, f64)) -> Shape {
    Shape::Line { a: pt(a.0, a.1), b: pt(b.0, b.1) }
}
fn circle(x: f64, y: f64, r: f64) -> Shape {
    Shape::Circle { c: pt(x, y), r }
}
fn square() -> Shape {
    Shape::rect(pt(0., 0.), pt(10., 10.)).unwrap()
}
fn doc(shapes: Vec<Shape>) -> Document {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    d.objects = shapes.into_iter().map(|s| Object::new(layer, s)).collect();
    d
}
fn hits(a: &Shape, b: &Shape) -> Vec<(f64, f64)> {
    let mut v: Vec<_> = intersections(a, b).iter().map(|p| ((p.x * 1e6).round() / 1e6, (p.y * 1e6).round() / 1e6)).collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v
}
fn total(shapes: &[Shape]) -> f64 {
    shapes.iter().map(Shape::length).sum()
}

#[test]
fn lines_arcs_and_circles_meet_where_geometry_says() {
    assert_eq!(hits(&line((0., 0.), (10., 10.)), &line((0., 10.), (10., 0.))), [(5., 5.)]);
    assert_eq!(hits(&line((0., 0.), (4., 4.)), &line((0., 10.), (10., 0.))), [], "не дотягується");
    assert_eq!(hits(&line((0., 0.), (5., 5.)), &line((0., 10.), (10., 0.))), [(5., 5.)], "кінець на лінії");
    assert_eq!(hits(&line((0., 0.), (10., 0.)), &line((3., 0.), (20., 0.))), [], "накладені — без окремих точок");
    assert_eq!(hits(&line((-10., 3.), (10., 3.)), &circle(0., 0., 5.)), [(-4., 3.), (4., 3.)]);
    assert_eq!(hits(&line((-10., 5.), (10., 5.)), &circle(0., 0., 5.)), [(0., 5.)], "дотична");
    assert_eq!(hits(&line((-10., 5.1), (10., 5.1)), &circle(0., 0., 5.)), []);
    assert_eq!(hits(&line((0., 3.), (10., 3.)), &circle(0., 0., 5.)), [(4., 3.)], "пів прямої");
    assert_eq!(hits(&circle(0., 0., 5.), &circle(6., 0., 5.)), [(3., -4.), (3., 4.)]);
    assert_eq!(hits(&circle(0., 0., 5.), &circle(10., 0., 5.)), [(5., 0.)], "кола торкаються");
    assert_eq!(hits(&circle(0., 0., 5.), &circle(1., 0., 2.)), [], "одне в одному");
    assert_eq!(hits(&circle(0., 0., 5.), &circle(0., 0., 5.)), [], "те саме коло");
    // дуга лише у верхній половині: нижній перетин не її
    let top = Shape::Arc { c: pt(0., 0.), r: 5., start: 0., sweep: PI };
    assert_eq!(hits(&top, &circle(6., 0., 5.)), [(3., 4.)]);
    assert_eq!(hits(&top, &line((-3., -10.), (-3., 10.))), [(-3., 4.)]);
    let back = Shape::Arc { c: pt(0., 0.), r: 5., start: 0., sweep: -PI };
    assert_eq!(hits(&back, &line((-3., -10.), (-3., 10.))), [(-3., -4.)], "дуга за годинниковою");
    // контур із дугами й прямими
    let rounded = Shape::rounded_rect(pt(0., 0.), pt(20., 10.), 3.).unwrap();
    assert_eq!(hits(&rounded, &line((-5., 5.), (25., 5.))), [(0., 5.), (20., 5.)]);
    let k = 3. - 3. / 2f64.sqrt();
    let diagonal = intersections(&rounded, &line((-1., -1.), (4., 4.)));
    assert_eq!(diagonal.len(), 1);
    near(diagonal[0].x, k);
    near(diagonal[0].y, k);
    // квадрат і коло: вісім точок
    assert_eq!(intersections(&square(), &circle(5., 5., 6.)).len(), 8);
    // крива й еліпс — як ламана, до 0,0001 мм
    let e = Shape::ellipse(pt(0., 0.), 8., 3., 0.).unwrap();
    let got = intersections(&e, &line((-20., 0.), (20., 0.)));
    assert_eq!(got.len(), 2);
    assert!(got.iter().all(|p| (p.x.abs() - 8.).abs() < 1e-4 && p.y.abs() < 1e-9));
    assert_eq!(intersections(&line((0., 0.), (f64::NAN, 1.)), &square()), []);
}

#[test]
fn split_keeps_every_millimetre() {
    let cross = [pt(10., 3.), pt(0., 7.), pt(4., 0.)];
    let parts = split_at(&square(), &cross).unwrap();
    assert_eq!(parts.len(), 3);
    near(total(&parts), 40.);
    // шматки стикуються кінцями в точках розрізу
    for (i, p) in parts.iter().enumerate() {
        let (a, b) = p.ends().unwrap();
        assert!(cross.iter().any(|c| c.dist(a) < 1e-9) && cross.iter().any(|c| c.dist(b) < 1e-9));
        assert!(b.dist(parts[(i + 1) % 3].ends().unwrap().0) < 1e-9);
    }
    // кілька розрізів на одній стороні, у довільному порядку, з повтором
    let side = split_at(&line((0., 0.), (10., 0.)), &[pt(7., 0.), pt(2., 0.), pt(5., 0.), pt(2., 0.)]).unwrap();
    assert_eq!(side, [line((0., 0.), (2., 0.)), line((2., 0.), (5., 0.)), line((5., 0.), (7., 0.)), line((7., 0.), (10., 0.))]);
    // коло у двох точках — дві дуги, разом повне коло
    let arcs = split_at(&circle(0., 0., 5.), &[pt(5., 0.), pt(-5., 0.)]).unwrap();
    assert_eq!(arcs.len(), 2);
    near(total(&arcs), TAU * 5.);
    assert!(arcs.iter().all(|a| a.flatten(0.01).iter().all(|p| (p.len() - 5.).abs() < 1e-9)));
    // дуга: шматки лишаються дугами того ж кола
    let arc = Shape::Arc { c: pt(1., 1.), r: 4., start: 0.3, sweep: 2.0 };
    let two = split_at(&arc, &[pt(1., 1.) + Pt::polar(1.0) * 4.]).unwrap();
    assert_eq!(two.len(), 2);
    near(two[0].length(), 0.7 * 4.);
    near(two[1].length(), 1.3 * 4.);
    // у вершині, на кінці, повз контур
    assert_eq!(split_at(&square(), &[pt(10., 10.)]).unwrap().len(), 1);
    assert!(split_at(&line((0., 0.), (10., 0.)), &[pt(0., 0.), pt(10., 0.)]).is_none());
    assert!(split_at(&square(), &[pt(5., 5.)]).is_none() && split_at(&square(), &[]).is_none());
    assert!(split_at(&Shape::ellipse(pt(0., 0.), 4., 2., 0.).unwrap(), &[pt(4., 0.)]).is_none());
}

#[test]
fn trim_removes_only_the_clicked_piece() {
    // решітка: дві вертикальні й одна горизонтальна; обрізаємо середину горизонтальної
    let d = doc(vec![line((0., 5.), (30., 5.)), line((10., 0.), (10., 10.)), line((20., 0.), (20., 10.))]);
    let e = trim(&d, 0, pt(15., 6.)).unwrap();
    assert_eq!(e.doc.objects.len(), 4);
    assert_eq!(e.doc.objects[0].shape, line((0., 5.), (10., 5.)));
    assert_eq!(e.doc.objects[1].shape, line((20., 5.), (30., 5.)));
    assert_eq!(e.sel, [0, 1]);
    assert_eq!(&e.doc.objects[2..], &d.objects[1..]);
    // хвостик за перетином
    let e = trim(&d, 0, pt(28., 5.)).unwrap();
    assert_eq!(e.doc.objects[0].shape, line((0., 5.), (20., 5.)));
    // два кола: прибираємо лінзу з першого
    let d = doc(vec![circle(0., 0., 5.), circle(6., 0., 5.)]);
    let e = trim(&d, 0, pt(5., 0.)).unwrap();
    assert_eq!(e.doc.objects.len(), 2);
    let left = &e.doc.objects[0].shape;
    near(left.length(), 5. * (TAU - 2. * (4f64 / 3.).atan()));
    assert!(left.flatten(0.01).iter().all(|p| p.x < 3. + 1e-9));
    // нема з чим перетинатися; схований шар не ріже; еліпс не обрізається
    assert!(trim(&doc(vec![square(), circle(50., 50., 1.)]), 0, pt(0., 0.)).is_err());
    let mut hidden = doc(vec![line((0., 5.), (30., 5.)), line((10., 0.), (10., 10.))]);
    let off = hidden.layer("Схований");
    hidden.layers[off].visible = false;
    hidden.objects[1].layer = off;
    assert!(trim(&hidden, 0, pt(1., 5.)).is_err());
    assert!(trim(&doc(vec![Shape::ellipse(pt(0., 0.), 4., 2., 0.).unwrap(), line((-9., 0.), (9., 0.))]), 0, pt(4., 0.)).is_err());
    assert!(trim(&d, 9, pt(0., 0.)).is_err());
    // групи й шар шматків — як у цілого
    let mut g = doc(vec![line((0., 5.), (30., 5.)), line((10., 0.), (10., 10.))]);
    g.objects[0].groups = vec![4];
    assert!(trim(&g, 0, pt(1., 5.)).unwrap().doc.objects[0].groups == [4]);
}

#[test]
fn knife_and_divide() {
    let d = doc(vec![square(), circle(30., 5., 4.), line((50., 0.), (50., 10.))]);
    // ніж через квадрат і коло; третій об'єкт не вибрано
    let e = knife(&d, &[0, 1], pt(-5., 5.), pt(40., 5.)).unwrap();
    assert_eq!(e.doc.objects.len(), 5);
    assert_eq!(e.sel, [0, 1, 2, 3]);
    near(total(&e.doc.objects[..2].iter().map(|o| o.shape.clone()).collect::<Vec<_>>()), 40.);
    near(total(&e.doc.objects[2..4].iter().map(|o| o.shape.clone()).collect::<Vec<_>>()), TAU * 4.);
    assert_eq!(e.doc.objects[4], d.objects[2]);
    assert!(e.doc.objects[..4].iter().all(|o| !o.shape.is_closed()));
    assert!(knife(&d, &[0], pt(-5., 50.), pt(40., 50.)).is_err() && knife(&d, &[0], pt(1., 1.), pt(1., 1.)).is_err() && knife(&d, &[], pt(-5., 5.), pt(40., 5.)).is_err());
    assert!(knife(&d, &[0], pt(f64::NAN, 5.), pt(40., 5.)).is_err());
    // взаємний поділ: хрест дає чотири відрізки
    let x = doc(vec![line((0., 0.), (10., 10.)), line((0., 10.), (10., 0.)), line((20., 0.), (20., 10.))]);
    let e = divide(&x, &[0, 1, 2]).unwrap();
    assert_eq!(e.doc.objects.len(), 5);
    assert_eq!(e.sel, [0, 1, 2, 3]);
    assert!(e.doc.objects[..4].iter().all(|o| (o.shape.length() - 50f64.sqrt()).abs() < 1e-9));
    assert!(divide(&x, &[0, 2]).is_err());
    // чверть кола й радіус: перетин у спільній кінцевій точці нічого не ріже
    let touch = doc(vec![Shape::Arc { c: pt(0., 0.), r: 5., start: 0., sweep: FRAC_PI_2 }, line((0., 0.), (5., 0.))]);
    assert!(divide(&touch, &[0, 1]).is_err());
}

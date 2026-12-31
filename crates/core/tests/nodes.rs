//! Правка вузлів, групи, порядок: фігура після дії — саме та, яку просили, і нічого зайвого не зрушило.
use rizak_core::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}
fn same(a: Pt, b: Pt) {
    assert!(a.dist(b) < 1e-9, "{a:?} != {b:?}");
}
fn path(p: &[(f64, f64, f64)], closed: bool) -> Shape {
    Shape::Path { v: p.iter().map(|&(x, y, bulge)| Vertex { p: pt(x, y), bulge }).collect(), closed }
}
fn square() -> Shape {
    Shape::rect(pt(0., 0.), pt(10., 10.)).unwrap()
}
fn kinds(s: &Shape) -> Vec<NodeKind> {
    nodes(s).iter().map(|n| n.kind).collect()
}
/// Найбільша відстань від точок ламаної a до фігури b.
fn off(a: &Shape, b: &Shape) -> f64 {
    let poly = b.flatten(1e-5);
    a.flatten(1e-3).iter().map(|p| poly.windows(2).map(|w| p.dist_to_segment(w[0], w[1])).fold(f64::MAX, f64::min)).fold(0.0, f64::max)
}
fn wave() -> Shape {
    Shape::curve(
        &[CurveNode::corner(pt(0., 0.)), CurveNode::smooth(pt(10., 10.), pt(15., 10.)), CurveNode::smooth(pt(30., 0.), pt(30., -5.)), CurveNode::corner(pt(40., 0.))],
        false,
    )
    .unwrap()
}

#[test]
fn every_shape_has_handles() {
    use NodeKind::*;
    assert_eq!(kinds(&Shape::Line { a: pt(0., 0.), b: pt(4., 0.) }), [End, End, Mid]);
    assert_eq!(kinds(&Shape::Arc { c: pt(0., 0.), r: 2., start: 0., sweep: 1. }), [End, End, Mid, Center]);
    assert_eq!(kinds(&Shape::Circle { c: pt(0., 0.), r: 2. }), [Center, Radius, Radius, Radius, Radius]);
    assert_eq!(kinds(&Shape::ellipse(pt(0., 0.), 4., 2., 0.3).unwrap()), [Center, Axis, Axis]);
    assert_eq!(kinds(&square()), [Vertex, Vertex, Vertex, Vertex, Mid, Mid, Mid, Mid]);
    assert_eq!(kinds(&path(&[(0., 0., 0.), (5., 0., 0.5), (9., 3., 0.)], false)), [End, Vertex, End, Mid, Mid]);
    assert_eq!(kinds(&wave()), [End, Handle, Handle, Vertex, Handle, Handle, Vertex, Handle, Handle, End]);
    // середина дуги контуру лежить на самій дузі
    let p = path(&[(0., 0., 1.), (10., 0., 0.)], false);
    same(nodes(&p)[2].p, pt(5., -5.));
}

#[test]
fn dragging_a_vertex_moves_only_it() {
    let s = move_node(&square(), 2, pt(14., 13.)).unwrap();
    let Shape::Path { v, closed: true } = &s else { panic!() };
    assert_eq!(v.iter().map(|v| v.p).collect::<Vec<_>>(), [pt(0., 0.), pt(10., 0.), pt(14., 13.), pt(0., 10.)]);
    assert!(move_node(&square(), 8, pt(1., 1.)).is_none());
    assert!(move_node(&square(), 0, pt(f64::NAN, 1.)).is_none());
    assert!(move_node(&square(), 0, pt(1e13, 1.)).is_none());
    // кілька вузлів разом
    let s = move_nodes(&square(), &[1, 2, 2], pt(5., 0.)).unwrap();
    near(s.bounds().unwrap().width(), 15.);
}

#[test]
fn dragging_the_middle_bends_a_side_into_an_exact_arc() {
    for to in [pt(5., -3.), pt(5., 4.), pt(2., -7.), pt(12., 2.)] {
        let line = Shape::Line { a: pt(0., 0.), b: pt(10., 0.) };
        let bent = move_node(&line, 2, to).unwrap();
        assert!(nearest(&bent, to).unwrap().dist < 1e-9, "дуга проходить через точку {to:?}");
        assert_eq!(bent.ends(), line.ends());
        let Shape::Path { v, .. } = &bent else { panic!() };
        assert_eq!(v[0].bulge > 0.0, to.y < 0.0, "праворуч від напрямку — проти годинникової");
    }
    // назад на хорду — знову пряма; на продовження хорди — відмова
    let line = Shape::Line { a: pt(0., 0.), b: pt(10., 0.) };
    assert_eq!(move_node(&line, 2, pt(3., 0.)).unwrap(), line);
    assert!(move_node(&line, 2, pt(13., 0.)).is_none());
    let side = move_node(&square(), 5, pt(13., 5.)).unwrap();
    assert!(nearest(&side, pt(13., 5.)).unwrap().dist < 1e-9);
    near(side.bounds().unwrap().max.x, 13.);
    assert_eq!(straighten(&side, 1).unwrap(), square());
}

#[test]
fn arc_circle_and_ellipse_handles() {
    let arc = Shape::Arc { c: pt(1., 2.), r: 5., start: 0.5, sweep: 2.0 };
    let n = nodes(&arc);
    // кінець ковзає по колу: центр, радіус і другий кінець на місці
    let moved = move_node(&arc, 1, pt(1., 2.) + Pt::polar(3.0) * 9.0).unwrap();
    assert_eq!(moved, Shape::Arc { c: pt(1., 2.), r: 5., start: 0.5, sweep: 2.5 });
    let moved = move_node(&arc, 0, pt(1., 2.) + Pt::polar(0.2) * 0.1).unwrap();
    let Shape::Arc { start, sweep, .. } = moved else { panic!() };
    near(start, 0.2);
    near(sweep, 2.3);
    // середина міняє вигин, кінці на місці
    let bent = move_node(&arc, 2, n[2].p + pt(0.3, 1.0)).unwrap();
    let (a, b) = bent.ends().unwrap();
    same(a, n[0].p);
    same(b, n[1].p);
    assert!(nearest(&bent, n[2].p + pt(0.3, 1.0)).unwrap().dist < 1e-9);
    assert_eq!(move_node(&arc, 3, pt(7., 7.)).unwrap(), Shape::Arc { c: pt(7., 7.), r: 5., start: 0.5, sweep: 2.0 });
    // дуга за годинниковою лишається за годинниковою
    let back = Shape::Arc { c: pt(0., 0.), r: 1., start: 1.0, sweep: -0.5 };
    let Shape::Arc { sweep, .. } = move_node(&back, 1, Pt::polar(0.2)).unwrap() else { panic!() };
    near(sweep, -0.8);

    let circle = Shape::Circle { c: pt(0., 0.), r: 2. };
    assert_eq!(move_node(&circle, 3, pt(-3., 4.)).unwrap(), Shape::Circle { c: pt(0., 0.), r: 5. });
    assert_eq!(move_node(&circle, 0, pt(1., 1.)).unwrap(), Shape::Circle { c: pt(1., 1.), r: 2. });
    assert!(move_node(&circle, 1, pt(0., 0.)).is_none());

    // піввісь тягне за собою другу: еліпс лишається прямим, друга піввісь не міняє довжини
    let e = Shape::ellipse(pt(0., 0.), 4., 2., 0.0).unwrap();
    let Shape::Ellipse { u, v, .. } = move_node(&e, 1, pt(0., 6.)).unwrap() else { panic!() };
    same(u, pt(0., 6.));
    same(v, pt(-2., 0.));
    let Shape::Ellipse { u, v, .. } = move_node(&e, 2, pt(3., 0.)).unwrap() else { panic!() };
    same(v, pt(3., 0.));
    same(u, pt(0., -4.));
    let part = Shape::Ellipse { c: pt(0., 0.), u: pt(4., 0.), v: pt(0., 2.), start: 0.0, sweep: FRAC_PI_2 };
    assert_eq!(nodes(&part).len(), 5);
    let Shape::Ellipse { sweep, .. } = move_node(&part, 4, pt(-8., 0.)).unwrap() else { panic!() };
    near(sweep, PI);
}

#[test]
fn inserting_a_node_keeps_the_shape_and_deleting_it_restores() {
    let shapes = [square(), path(&[(0., 0., 0.4), (10., 0., -1.2), (10., 10., 0.)], false), Shape::Circle { c: pt(3., 3.), r: 4. }, Shape::Line { a: pt(0., 0.), b: pt(4., 2.) }];
    for s in &shapes {
        for (seg, t) in [(0, 0.25), (1, 0.5), (0, 0.9)] {
            let Some(more) = insert_node(s, seg, t) else { continue };
            near(more.length(), s.length());
            assert!(off(&more, s) < 2e-5 && off(s, &more) < 2e-5);
            assert_eq!(more.is_closed(), s.is_closed());
        }
    }
    let more = insert_node(&square(), 1, 0.3).unwrap();
    same(nodes(&more)[2].p, pt(10., 3.));
    assert_eq!(delete_node(&more, 2).unwrap(), [square()]);
    assert!(insert_node(&square(), 4, 0.5).is_none() && insert_node(&square(), 0, 0.0).is_none() && insert_node(&square(), 0, f64::NAN).is_none());
    // найближче місце: на стороні й на дузі
    let hit = nearest(&square(), pt(12., 4.)).unwrap();
    assert_eq!((hit.seg, hit.p), (1, pt(10., 4.)));
    near(hit.t, 0.4);
    near(hit.dist, 2.);
    let hit = nearest(&Shape::Circle { c: pt(0., 0.), r: 5. }, pt(0., 9.)).unwrap();
    same(hit.p, pt(0., 5.));
}

#[test]
fn deleting_nodes() {
    // кут квадрата — лишається трикутник
    let tri = delete_node(&square(), 2).unwrap();
    assert_eq!(tri, [path(&[(0., 0., 0.), (10., 0., 0.), (0., 10., 0.)], true)]);
    // сусідня дуга стає прямою
    let p = path(&[(0., 0., 0.5), (5., 0., 0.5), (9., 3., 0.)], false);
    assert_eq!(delete_node(&p, 1).unwrap(), [Shape::Line { a: pt(0., 0.), b: pt(9., 3.) }]);
    assert_eq!(delete_node(&p, 2).unwrap(), [path(&[(0., 0., 0.5), (5., 0., 0.)], false)], "дуга перед останнім вузлом лишається");
    assert_eq!(delete_node(&Shape::Line { a: pt(0., 0.), b: pt(1., 0.) }, 0).unwrap(), []);
    let line = delete_node(&path(&[(0., 0., 0.), (10., 0., 0.), (0., 10., 0.)], true), 0).unwrap();
    assert_eq!(line, [Shape::Line { a: pt(10., 0.), b: pt(0., 10.) }]);
    assert!(delete_node(&square(), 4).is_none());
}

#[test]
fn breaking_closing_and_start_point() {
    let open = break_node(&square(), 2).unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].ends(), Some((pt(10., 10.), pt(10., 10.))));
    near(open[0].length(), 40.);
    assert_eq!(set_start(&close_path(&open[0]).unwrap(), 2).unwrap(), square());
    let p = path(&[(0., 0., 0.5), (5., 0., 0.3), (9., 3., 0.), (9., 9., 0.)], false);
    let two = break_node(&p, 1).unwrap();
    assert_eq!(two.len(), 2);
    near(two[0].length() + two[1].length(), p.length());
    assert_eq!(two[0].ends().unwrap().1, two[1].ends().unwrap().0);
    assert!(break_node(&p, 0).is_none() && break_node(&p, 3).is_none() && break_node(&p, 4).is_none());
    // початок різання: той самий контур, перша вершина інша
    let from = set_start(&square(), 3).unwrap();
    assert_eq!(nodes(&from)[0].p, pt(0., 10.));
    near(from.length(), 40.);
    assert!(off(&from, &square()) < 1e-9);
    assert!(set_start(&p, 1).is_none());
    // замикання прямою
    let closed = close_path(&path(&[(0., 0., 0.), (10., 0., 0.), (10., 10., 0.)], false)).unwrap();
    near(closed.length(), 20. + 200f64.sqrt());
    assert!(close_path(&square()).is_none() && close_path(&Shape::Line { a: pt(0., 0.), b: pt(1., 0.) }).is_none());
}

#[test]
fn fillet_and_chamfer() {
    let one = fillet(&square(), 1, 2.).unwrap();
    near(one.length(), 40. - 4. + PI);
    let b = one.bounds().unwrap();
    near(b.width(), 10.);
    near(b.height(), 10.);
    // дуга дотична до обох сторін: кут (10, 0) тепер за √2·r − r від контуру
    near(nearest(&one, pt(10., 0.)).unwrap().dist, 2. * (2f64.sqrt() - 1.));
    let all = fillet_all(&square(), 2.).unwrap();
    near(all.length(), 4. * 6. + TAU * 2.);
    let ready = Shape::rounded_rect(pt(0., 0.), pt(10., 10.), 2.).unwrap();
    assert!(off(&ready, &all) < 2e-5 && off(&all, &ready) < 2e-5, "те саме, що готовий заокруглений прямокутник");
    // радіус на пів сторони — виходить коло
    assert_eq!(fillet_all(&square(), 5.).unwrap().to_circle(), Some(Shape::Circle { c: pt(5., 5.), r: 5. }));
    assert!(fillet(&square(), 0, 10.1).is_none() && fillet(&square(), 0, 0.).is_none() && fillet(&square(), 0, f64::NAN).is_none());
    let cut = chamfer(&square(), 0, 3.).unwrap();
    near(cut.length(), 40. - 6. + 18f64.sqrt());
    near(chamfer_all(&square(), 1.).unwrap().length(), 4. * 8. + 4. * 2f64.sqrt());
    // у незамкненому контурі кінці — не кути; кут із дугою не скруглюється
    let open = path(&[(0., 0., 0.), (10., 0., 0.), (10., 10., 0.5), (0., 10., 0.)], false);
    assert!(fillet(&open, 0, 1.).is_none() && fillet(&open, 2, 1.).is_none());
    near(fillet_all(&open, 1.).unwrap().length(), open.length() - 2. + FRAC_PI_2);
    // тупий і гострий кути: дуга дотична, тож довжина зменшується рівно на 2·r·tan(кут/2) − r·кут
    let tri = path(&[(0., 0., 0.), (20., 0., 0.), (0., 15., 0.)], true);
    let turn = PI - (15f64 / 20.).atan();
    near(fillet(&tri, 1, 1.5).unwrap().length(), tri.length() - 2. * 1.5 * (turn / 2.).tan() + 1.5 * turn);
}

#[test]
fn curves_from_the_pen() {
    let s = wave();
    assert_eq!(s.ends(), Some((pt(0., 0.), pt(40., 0.))));
    // вузол тягне свої ручки
    let moved = move_node(&s, 3, pt(10., 14.)).unwrap();
    let n = nodes(&moved);
    assert_eq!((n[2].p, n[3].p, n[4].p), (pt(5., 14.), pt(10., 14.), pt(15., 14.)));
    assert_eq!(n[6].p, nodes(&s)[6].p);
    // ручка рухається сама
    assert_eq!(nodes(&move_node(&s, 4, pt(17., 12.)).unwrap())[3].p, pt(10., 10.));
    // новий вузол не міняє кривої
    let hit = nearest(&s, pt(20., 8.)).unwrap();
    let more = insert_node(&s, hit.seg, hit.t).unwrap();
    assert_eq!(nodes(&more).len(), nodes(&s).len() + 3);
    assert!(off(&more, &s) < 2e-5 && off(&s, &more) < 2e-5);
    assert!(nearest(&more, hit.p).unwrap().dist < 1e-9, "новий вузол — точно там, де клацнули");
    // без вузла крива йде повз нього, кінці на місці
    let less = delete_node(&s, 3).unwrap();
    assert_eq!((less.len(), less[0].ends()), (1, s.ends()));
    assert_eq!(nodes(&less[0]).len(), 7);
    assert!(delete_node(&s, 1).is_none(), "ручку не видаляють");
    // без ручок — ламана; замкнена крива замикається
    assert_eq!(
        Shape::curve(&[CurveNode::corner(pt(0., 0.)), CurveNode::corner(pt(5., 0.)), CurveNode::corner(pt(5., 5.))], true).unwrap(),
        path(&[(0., 0., 0.), (5., 0., 0.), (5., 5., 0.)], true)
    );
    let ring =
        Shape::curve(&[CurveNode::smooth(pt(0., 0.), pt(0., 5.)), CurveNode::smooth(pt(10., 10.), pt(15., 10.)), CurveNode::smooth(pt(20., 0.), pt(20., -5.))], true).unwrap();
    assert!(ring.is_closed());
    let turned = move_node(&ring, 0, pt(-3., 1.)).unwrap();
    assert!(turned.is_closed(), "перший вузол замкненої кривої тягне й останній");
}

#[test]
fn replace_keeps_layer_and_groups_and_reorder_keeps_everything() {
    let mut d = Document::default();
    let (cut, mark) = (d.layer("Різ"), d.layer("Гравіювання"));
    d.objects = vec![
        Object::new(cut, square()),
        Object { layer: mark, shape: Shape::Circle { c: pt(5., 5.), r: 2. }, groups: vec![7, 9] },
        Object::new(cut, Shape::Line { a: pt(0., 0.), b: pt(1., 1.) }),
    ];
    let parts = break_node(&path(&[(0., 0., 0.), (5., 0., 0.), (9., 3., 0.)], false), 1).unwrap();
    let e = replace(&d, 1, parts).unwrap();
    assert_eq!(e.sel, [1, 2]);
    assert_eq!(e.doc.objects.len(), 4);
    assert!(e.sel.iter().all(|&i| e.doc.objects[i].layer == mark && e.doc.objects[i].groups == [7, 9]));
    assert_eq!((&e.doc.objects[0], &e.doc.objects[3]), (&d.objects[0], &d.objects[2]));
    assert!(replace(&d, 3, vec![]).is_err() && replace(&d, 0, vec![Shape::Circle { c: pt(0., 0.), r: f64::NAN }]).is_err());
    assert_eq!(replace(&d, 0, vec![]).unwrap().doc.objects.len(), 2);

    let order = |e: &Edited| e.doc.objects.iter().map(|o| d.objects.iter().position(|x| x == o).unwrap()).collect::<Vec<_>>();
    let e = reorder(&d, &[0], Order::Front).unwrap();
    assert_eq!((order(&e), e.sel), (vec![1, 2, 0], vec![2]));
    let e = reorder(&d, &[1, 2], Order::Back).unwrap();
    assert_eq!((order(&e), e.sel), (vec![1, 2, 0], vec![0, 1]));
    let e = reorder(&d, &[0, 1], Order::Up).unwrap();
    assert_eq!((order(&e), e.sel), (vec![2, 0, 1], vec![1, 2]));
    let e = reorder(&d, &[2], Order::Down).unwrap();
    assert_eq!((order(&e), e.sel), (vec![0, 2, 1], vec![1]));
    assert_eq!(order(&reorder(&d, &[0], Order::Down).unwrap()), [0, 1, 2]);
    assert!(reorder(&d, &[], Order::Up).is_err() && reorder(&d, &[9], Order::Up).is_err());
}

#[test]
fn groups() {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    d.objects = (0..6).map(|i| Object::new(layer, Shape::Circle { c: pt(10. * i as f64, 0.), r: 2. })).collect();
    let g = group(&d, &[0, 1]).unwrap();
    assert_eq!(g.sel, [0, 1]);
    assert_eq!(with_groups(&g.doc, &[1, 4]), [0, 1, 4]);
    assert_eq!(group_count(&g.doc, &[0, 1, 4]), 1);
    assert!(group(&g.doc, &[0]).is_err(), "уже одна група");
    assert!(group(&d, &[3]).is_err() && group(&d, &[]).is_err() && group(&d, &[3, 99]).is_err());
    // група в групі: вибір одного члена бере все, розгрупування знімає лише зовнішню
    let outer = group(&g.doc, &[1, 2]).unwrap();
    assert_eq!(outer.sel, [0, 1, 2]);
    assert_eq!(units(&outer.doc, &[0, 5, 3]), [vec![0, 1, 2], vec![3], vec![5]]);
    let back = ungroup(&outer.doc, &[2]).unwrap();
    assert_eq!(back.doc, g.doc);
    assert_eq!(ungroup(&back.doc, &[0]).unwrap().doc, d);
    assert_eq!(ungroup_all(&outer.doc, &[0]).unwrap().doc, d);
    assert!(ungroup(&d, &[0, 1]).is_err());
    // копія групи — окрема група, а не продовження старої
    let copy = duplicate(&outer.doc, &with_groups(&outer.doc, &[0]), pt(0., 50.)).unwrap();
    assert_eq!(copy.sel, [6, 7, 8]);
    assert_eq!(with_groups(&copy.doc, &[6]), [6, 7, 8]);
    assert_eq!(with_groups(&copy.doc, &[0]), [0, 1, 2]);
    assert_eq!(with_groups(&ungroup(&copy.doc, &[6]).unwrap().doc, &[6]), [6, 7], "внутрішня група копії теж своя");
    let grid = array_grid(&g.doc, &[0, 1], 3, 1, pt(100., 0.)).unwrap();
    assert_eq!(group_count(&grid.doc, &grid.sel), 3);
    // правка не руйнує груп
    let moved = move_by(&outer.doc, &[0, 1, 2], pt(3., 3.)).unwrap();
    assert_eq!(with_groups(&moved.doc, &[2]), [0, 1, 2]);
    let fewer = remove(&outer.doc, &[1]);
    assert_eq!(with_groups(&fewer.doc, &[0]), [0, 1]);
    // вставка з буфера
    let mut pasted = outer.doc.objects[..3].to_vec();
    renew_groups(&outer.doc, &mut pasted);
    assert!(pasted.iter().all(|o| o.groups.iter().all(|g| *g > 2)));
    assert_eq!(pasted[0].groups.len(), 2);
    assert_eq!(pasted[0].groups, pasted[1].groups);
    assert_eq!(pasted[2].groups, pasted[0].groups[1..]);
    // деталь з отвором стає групою
    let mut d = Document::default();
    let layer = d.layer("Різ");
    d.objects = vec![
        Object::new(layer, Shape::rect(pt(0., 0.), pt(50., 50.)).unwrap()),
        Object::new(layer, Shape::Circle { c: pt(25., 25.), r: 5. }),
        Object::new(layer, Shape::Circle { c: pt(100., 0.), r: 5. }),
    ];
    let parts = split_parts(&d, &[true]);
    let (grouped, made) = group_parts(&d, &parts);
    assert_eq!(made, 1);
    assert_eq!(with_groups(&grouped, &[1]), [0, 1]);
    assert_eq!(group_parts(&grouped, &split_parts(&grouped, &[true])), (grouped, 0), "вдруге нічого не додає");
}

#[test]
fn all_corners_of_the_selection_at_once() {
    let mut d = Document::default();
    let cut = d.layer("Різ");
    // у другому контурі остання сторона — 0,5 мм: кут біля неї для радіуса 2 закороткий
    let short = path(&[(0., 20., 0.), (10., 20., 0.), (10., 30., 0.), (10.5, 30., 0.)], false);
    let circle = Shape::Circle { c: pt(50., 50.), r: 5. };
    d.objects = [square(), short.clone(), circle.clone(), square()].into_iter().map(|s| Object::new(cut, s)).collect();
    d.objects[0].groups = vec![3];

    let (e, done, skipped) = round_corners(&d, &[0, 1, 2], 2., false).unwrap();
    assert_eq!((done, skipped, &e.sel[..]), (5, 1, &[0, 1, 2][..]));
    assert_eq!(e.doc.objects[0].shape, fillet_all(&square(), 2.).unwrap());
    assert_eq!(e.doc.objects[0].groups, [3]);
    near(e.doc.objects[1].shape.length(), short.length() - 4. + PI);
    assert_eq!((&e.doc.objects[2].shape, &e.doc.objects[3].shape), (&circle, &square()), "коло й невибране не змінилися");

    let (e, done, skipped) = round_corners(&d, &[0, 3], 1., true).unwrap();
    assert_eq!((done, skipped), (8, 0));
    assert_eq!(e.doc.objects[3].shape, chamfer_all(&square(), 1.).unwrap());

    // нічого не вийшло — документ не чіпаємо й кажемо чому
    assert!(round_corners(&d, &[0], 10.1, false).unwrap_err().contains("закороткі"));
    // радіус 5,1 вміщається лише на двох кутах квадрата з чотирьох
    assert_eq!(round_corners(&d, &[0], 5.1, false).map(|r| (r.1, r.2)), Ok((2, 2)));
    assert!(round_corners(&d, &[2], 1., false).unwrap_err().contains("немає кутів"));
    assert!(round_corners(&d, &[0], 0., false).is_err() && round_corners(&d, &[0], f64::NAN, true).is_err());
}

#[test]
fn closing_selected_contours() {
    let mut d = Document::default();
    let cut = d.layer("Різ");
    let open = path(&[(0., 0., 0.), (10., 0., 0.), (10., 10., 0.)], false);
    d.objects = [open.clone(), square(), Shape::Line { a: pt(0., 0.), b: pt(1., 0.) }].into_iter().map(|s| Object::new(cut, s)).collect();
    let e = close_paths(&d, &[0, 1, 2]).unwrap();
    assert_eq!(e.doc.objects[0].shape, close_path(&open).unwrap());
    assert_eq!(e.doc.objects[1..], d.objects[1..]);
    assert_eq!(e.sel, [0, 1, 2]);
    assert!(close_paths(&d, &[1, 2]).is_err());
}

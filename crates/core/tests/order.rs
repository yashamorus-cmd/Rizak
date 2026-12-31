//! Порядок різання: що всередині деталі — раніше за її контур, далі — найближче; нічого не губиться.
use rizak_core::*;

fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
    Shape::rect(pt(x, y), pt(x + w, y + h)).unwrap()
}
fn circle(x: f64, y: f64, r: f64) -> Shape {
    Shape::Circle { c: pt(x, y), r }
}
fn line(a: (f64, f64), b: (f64, f64)) -> Shape {
    Shape::Line { a: pt(a.0, a.1), b: pt(b.0, b.1) }
}
/// Усе на шарі різу, крім фігур із engraved.
fn doc(shapes: Vec<Shape>, engraved: &[usize]) -> Document {
    let mut d = Document::default();
    let (cut, engrave) = (d.layer("Різ"), d.layer("Гравіювання"));
    d.objects = shapes.into_iter().enumerate().map(|(i, s)| Object::new(if engraved.contains(&i) { engrave } else { cut }, s)).collect();
    d
}
fn all(d: &Document) -> Vec<usize> {
    (0..d.objects.len()).collect()
}
/// Куди потрапили об'єкти: на кожному місці — старий номер.
fn order(before: &Document, after: &Document) -> Vec<usize> {
    after.objects.iter().map(|o| before.objects.iter().position(|b| b == o).unwrap()).collect()
}
const HOME: Pt = pt(0., 0.);

#[test]
fn holes_and_engraving_go_before_the_outline() {
    let d = doc(vec![rect(0., 0., 100., 100.), circle(50., 50., 10.), line((10., 10.), (20., 10.))], &[2]);
    let e = cut_order(&d, &all(&d), HOME).unwrap();
    assert_eq!(order(&d, &e.doc), [2, 1, 0], "гравіювання, отвір, зовнішній контур");
    assert_eq!(e.sel, [0, 1, 2]);
    assert_eq!(e.doc.layers, d.layers);
}

#[test]
fn the_nearest_part_is_cut_first() {
    let d = doc(vec![rect(200., 0., 20., 20.), circle(210., 10., 3.), rect(10., 0., 20., 20.), circle(20., 10., 3.)], &[]);
    let e = cut_order(&d, &all(&d), HOME).unwrap();
    assert_eq!(order(&d, &e.doc), [3, 2, 1, 0]);
    // якщо верстат стоїть праворуч, він почне з правої деталі
    assert_eq!(order(&d, &cut_order(&d, &all(&d), pt(300., 0.)).unwrap().doc), [1, 0, 3, 2]);
}

#[test]
fn a_part_inside_a_hole_is_cut_before_the_part_around_it() {
    let d = doc(vec![rect(0., 0., 100., 100.), rect(20., 20., 60., 60.), rect(40., 40., 20., 20.), circle(50., 50., 3.)], &[]);
    let e = cut_order(&d, &all(&d), HOME).unwrap();
    assert_eq!(order(&d, &e.doc), [3, 2, 1, 0], "отвір острівця, острівець, отвір великої деталі, велика деталь");
}

#[test]
fn unselected_objects_keep_their_places() {
    let d = doc(vec![rect(0., 0., 100., 100.), line((500., 0.), (600., 0.)), circle(50., 50., 10.)], &[]);
    let e = cut_order(&d, &[2, 0, 0, 77], HOME).unwrap();
    assert_eq!(order(&d, &e.doc), [2, 1, 0]);
    assert_eq!(e.sel, [0, 2]);
}

#[test]
fn groups_and_layers_travel_with_their_objects() {
    let mut d = doc(vec![rect(0., 0., 100., 100.), circle(50., 50., 10.)], &[]);
    d.objects[0].groups = vec![7];
    d.objects[1].groups = vec![7, 9];
    let e = cut_order(&d, &all(&d), HOME).unwrap();
    assert_eq!(e.doc.objects, [d.objects[1].clone(), d.objects[0].clone()]);
}

#[test]
fn idle_travel_is_measured_and_gets_shorter() {
    let two = doc(vec![line((0., 0.), (10., 0.)), line((10., 5.), (20., 5.))], &[]);
    assert_eq!(idle_travel(&two, &all(&two), HOME), 5.0);
    assert_eq!(idle_travel(&two, &[1], HOME), 10f64.hypot(5.));
    // замкнена фігура починається й закінчується в одній точці
    let ring = doc(vec![circle(10., 0., 5.), line((15., 0.), (30., 0.))], &[]);
    assert_eq!(idle_travel(&ring, &all(&ring), HOME), 15.0);

    // дев'ять квадратів з отворами, перемішані
    let cells = [4, 8, 0, 6, 2, 7, 1, 5, 3];
    let shapes = cells.iter().flat_map(|c| {
        let (x, y) = ((c % 3) as f64 * 50., (c / 3) as f64 * 50.);
        [rect(x, y, 30., 30.), circle(x + 15., y + 15., 5.)]
    });
    let d = doc(shapes.collect(), &[]);
    let e = cut_order(&d, &all(&d), HOME).unwrap();
    let (before, after) = (idle_travel(&d, &all(&d), HOME), idle_travel(&e.doc, &e.sel, HOME));
    assert!(after < before * 0.7, "було {before}, стало {after}");
    // кожен отвір — одразу перед своїм квадратом
    for pair in e.doc.objects.chunks(2) {
        let (Shape::Circle { c, .. }, Some(b)) = (&pair[0].shape, pair[1].shape.bounds()) else { panic!("{pair:?}") };
        assert!(b.contains(*c, 0.0));
    }
    let mut sorted = order(&d, &e.doc);
    sorted.sort_unstable();
    assert_eq!(sorted, all(&d), "нічого не загублено й не подвоєно");
}

#[test]
fn ordered_drawing_stays_as_it_is() {
    let d = doc(vec![rect(200., 0., 20., 20.), circle(210., 10., 3.), line((5., 5.), (8., 5.)), rect(10., 0., 20., 20.), circle(20., 10., 3.)], &[]);
    let once = cut_order(&d, &all(&d), HOME).unwrap();
    assert_ne!(once.doc, d);
    assert_eq!(cut_order(&once.doc, &once.sel, HOME).unwrap().doc, once.doc);
}

#[test]
fn nothing_to_order_is_an_error() {
    let d = doc(vec![circle(0., 0., 1.)], &[]);
    assert!(cut_order(&d, &[], HOME).is_err() && cut_order(&d, &[5], HOME).is_err());
    assert_eq!(cut_order(&d, &[0], HOME).unwrap().doc, d);
    assert_eq!(idle_travel(&d, &[], HOME), 0.0);
}

#[test]
fn turns_go_before_everything() {
    // дві деталі з отворами й гравіюванням; черга: гравіювання — усюди першим
    let d =
        doc(vec![rect(0., 0., 40., 30.), circle(20., 15., 5.), line((5., 5.), (9., 5.)), rect(100., 0., 40., 30.), circle(120., 15., 5.), line((105., 5.), (109., 5.))], &[2, 5]);
    let e = cut_order_by(&d, &all(&d), HOME, &[2, 1], &[]).unwrap();
    assert_eq!(order(&d, &e.doc), [2, 5, 4, 3, 1, 0], "різ починається там, де закінчилося гравіювання; отвір — раніше за контур");
    // навпаки: спершу весь різ
    let e = cut_order_by(&d, &all(&d), HOME, &[1, 2], &[]).unwrap();
    assert_eq!(order(&d, &e.doc)[4..], [5, 2]);
    // однакові номери — як без черги; шар без номера — останній
    assert_eq!(cut_order_by(&d, &all(&d), HOME, &[7, 7], &[]).unwrap(), cut_order(&d, &all(&d), HOME).unwrap());
    assert_eq!(order(&d, &by_turn(&d, &all(&d), &[1]).doc), [0, 1, 3, 4, 2, 5]);
    // невибране не рухається
    assert_eq!(order(&d, &by_turn(&d, &[0, 1, 2], &[2, 1]).doc), [2, 0, 1, 3, 4, 5]);
    assert!(cut_order_by(&d, &[], HOME, &[], &[]).is_err());
}

/// Прямокутник із лініями через 0,1 мм на шарі гравіювання.
fn filled(shapes: Vec<Shape>, angle: f64) -> Document {
    let mut d = doc(shapes, &[]);
    let made = hatch(&d, &all(&d), 1, &HatchOptions { step: 0.1, angle, cross: false }).unwrap();
    d.objects.extend(made.objects);
    d
}

#[test]
fn a_big_fill_is_not_reordered() {
    // отвір робить у рядку по дві лінії; разом — понад 200 тисяч
    let d = filled(vec![rect(0., 0., 10., 10100.), rect(2., 1., 6., 10098.)], 0.);
    assert!(d.objects.len() > 200_000);
    let start = std::time::Instant::now();
    let e = cut_order_by(&d, &all(&d), HOME, &[2, 1], &[false, true]).unwrap();
    assert!(start.elapsed().as_secs_f64() < 5.0, "{:?}", start.elapsed());
    assert!(e.doc.objects[..d.objects.len() - 2] == d.objects[2..], "заливка як була, без перестановок");
    assert_eq!(e.doc.objects[d.objects.len() - 2..], [d.objects[1].clone(), d.objects[0].clone()]);
    assert!(cut_order_by(&d, &all(&d), HOME, &[2, 1], &[]).is_err(), "на шарах різу межа лишається");
}

#[test]
fn a_fill_stays_whole_and_ordinary_lines_are_ordered() {
    // дальня заливка, ближня під кутом, між ними три гравійовані лінії навперемішку
    let (far, near) = (filled(vec![rect(200., 0., 9., 9.)], 0.), filled(vec![rect(10., 0., 9., 9.)], 30.));
    let marks = [line((60., 0.), (61., 0.)), line((40., 0.), (41., 0.)), line((50., 0.), (51., 0.))].map(|s| Object::new(1, s));
    let d = Document { objects: [&far.objects[1..], &marks, &near.objects[1..]].concat(), ..far.clone() };
    let e = cut_order_by(&d, &all(&d), HOME, &[], &[false, true]).unwrap();
    let want = [&near.objects[1..], &far.objects[1..], &[marks[0].clone(), marks[2].clone(), marks[1].clone()]].concat();
    assert!(e.doc.objects == want, "ближня заливка, дальня, далі лінії — від найближчої");
    assert!(cut_order_by(&e.doc, &e.sel, HOME, &[], &[false, true]).unwrap().doc == e.doc);
    // мало паралельних ліній — ще не заливка
    let few = doc((0..10).map(|i| line((100. - i as f64, 0.), (100. - i as f64, 5.))).collect(), &(0..10).collect::<Vec<_>>());
    let e = cut_order_by(&few, &all(&few), HOME, &[], &[false, true]).unwrap();
    assert_eq!(order(&few, &e.doc), (0..10).rev().collect::<Vec<_>>());
}

#[test]
fn holes_cut_after_their_outline_are_counted() {
    // шари: 0 — різ, 1 — отвори, 2 — рамка довкола всього
    let mut d = doc(
        vec![
            rect(0., 0., 40., 30.),
            circle(20., 15., 5.),
            rect(100., 0., 40., 30.),
            circle(120., 15., 5.),
            circle(130., 15., 1.),
            line((105., 5.), (109., 5.)),
            rect(200., 0., 9., 9.),
        ],
        &[1, 3, 4, 5],
    );
    let on = [true; 3];
    assert_eq!(holes_after_outline(&d, &[3, 2], &on), 0);
    assert_eq!(holes_after_outline(&d, &[3, 3], &on), 0, "однакова черга: отвори перші й так");
    assert_eq!(holes_after_outline(&d, &[1, 2], &on), 2, "деталі, а не отвори");
    assert_eq!(holes_after_outline(&d, &[1], &on), 2, "без номера — останній");
    assert_eq!(holes_after_outline(&d, &[1, 2], &[true, false]), 0, "сховане й гравіювання не рахуємо");
    d.objects.remove(1);
    assert_eq!(holes_after_outline(&d, &[1, 2], &on), 1);
    // рамка не ховає деталей, яким номером її не познач
    d.layer("Рамка");
    d.objects.push(Object::new(2, rect(-10., -10., 300., 100.)));
    assert_eq!(holes_after_outline(&d, &[1, 2], &on), 1);
    assert_eq!(holes_after_outline(&d, &[1, 2, 5], &on), 1);
    // незамкнена лінія — не отвір
    d.objects.retain(|o| !matches!(o.shape, Shape::Circle { .. }));
    assert_eq!(holes_after_outline(&d, &[1, 2], &on), 0);
    assert_eq!(holes_after_outline(&Document::default(), &[], &[]), 0);
}

//! Завдання верстату: що, в якому порядку й з яким режимом палити; сумнівне — відмова, а не здогад.
use rizak_core::*;

const CORNER: (Anchor, Anchor) = (Anchor::Min, Anchor::Min);
const FIELD: Pt = pt(1600.0, 1000.0);

fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
    Shape::rect(pt(x, y), pt(x + w, y + h)).unwrap()
}
fn circle(x: f64, y: f64, r: f64) -> Shape {
    Shape::Circle { c: pt(x, y), r }
}
fn line(a: (f64, f64), b: (f64, f64)) -> Shape {
    Shape::Line { a: pt(a.0, a.1), b: pt(b.0, b.1) }
}
/// Кожна фігура — на шарі зі своїм номером.
fn doc(shapes: Vec<(usize, Shape)>) -> Document {
    let n = shapes.iter().map(|s| s.0 + 1).max().unwrap_or(0);
    let layers = (0..n).map(|i| Layer { name: format!("Шар {i}"), color: [i as u8; 3], visible: true }).collect();
    Document { layers, objects: shapes.into_iter().map(|(l, s)| Object::new(l, s)).collect() }
}
fn mode(speed: f64) -> LaserMode {
    LaserMode { power: 60.0, min_power: 40.0, speed, passes: 1, air: None }
}
fn cut(turn: u32, speed: f64) -> Option<LayerJob> {
    Some(LayerJob { mode: Some(mode(speed)), turn, through: true })
}
fn make(d: &Document, layers: &[Option<LayerJob>]) -> Result<Task, String> {
    task(d, layers, Some(FIELD), CORNER)
}
fn starts(t: &Task) -> Vec<Pt> {
    t.stages.iter().flat_map(|s| &s.strokes).map(|s| s[0]).collect()
}

#[test]
fn colours_go_by_turn_not_by_place_in_the_drawing() {
    let d = doc(vec![(0, rect(10.0, 10.0, 50.0, 50.0)), (1, line((20.0, 20.0), (40.0, 20.0)))]);
    let t = make(&d, &[cut(3, 20.0), cut(1, 200.0)]).unwrap();
    assert_eq!(t.stages.iter().map(|s| (s.layers.clone(), s.mode.unwrap().speed)).collect::<Vec<_>>(), [(vec![1], 200.0), (vec![0], 20.0)]);
    assert_eq!(t.bounds, Bounds { min: pt(10.0, 10.0), max: pt(60.0, 60.0) });
    assert_eq!(t.early, 0);
}

/// Два кольори з одним режимом і чергою ділити не можна: отвір другого кольору став би після контуру.
#[test]
fn same_turn_and_mode_keep_the_drawing_order() {
    let d = doc(vec![(1, circle(30.0, 30.0, 5.0)), (0, rect(10.0, 10.0, 50.0, 50.0)), (1, rect(100.0, 10.0, 5.0, 5.0))]);
    let t = make(&d, &[cut(3, 20.0), cut(3, 20.0)]).unwrap();
    assert_eq!((t.stages.len(), t.stages[0].strokes.len(), t.early), (1, 3, 0));
    assert_eq!(t.stages[0].layers, [1, 0]);
    assert_eq!(starts(&t), [pt(35.0, 30.0), pt(10.0, 10.0), pt(100.0, 10.0)]);
}

#[test]
fn outline_before_its_hole_is_noticed() {
    let d = doc(vec![(0, rect(10.0, 10.0, 50.0, 50.0)), (1, circle(30.0, 30.0, 5.0)), (0, rect(100.0, 10.0, 5.0, 5.0))]);
    assert_eq!(make(&d, &[cut(1, 20.0), cut(2, 20.0)]).unwrap().early, 1);
    assert_eq!(make(&d, &[cut(2, 20.0), cut(1, 20.0)]).unwrap().early, 0);
    // той самий шар, але контур стоїть у кресленні першим
    assert_eq!(make(&doc(vec![(0, rect(10.0, 10.0, 50.0, 50.0)), (0, circle(30.0, 30.0, 5.0))]), &[cut(1, 20.0)]).unwrap().early, 1);
    // недоріз деталь не звільняє
    let score = Some(LayerJob { through: false, ..cut(1, 20.0).unwrap() });
    assert_eq!(make(&d, &[score, cut(2, 20.0)]).unwrap().early, 0);
    // отвір, якого не ріжуть, зсунутися не може
    assert_eq!(make(&d, &[cut(1, 20.0), None]).unwrap().early, 0);
}

/// Рамка листа чи гравійована рамка довкола деталі не ховає помилки.
#[test]
fn frame_does_not_hide_an_early_outline() {
    let (part, hole, frame) = (rect(20.0, 20.0, 50.0, 50.0), rect(30.0, 30.0, 10.0, 10.0), rect(5.0, 5.0, 90.0, 90.0));
    let early = |shapes: Vec<(usize, Shape)>, frame: Option<LayerJob>| make(&doc(shapes), &[cut(2, 20.0), frame]).unwrap().early;
    let engraved = Some(LayerJob { through: false, ..cut(1, 90.0).unwrap() });
    assert_eq!(early(vec![(0, part.clone()), (0, hole.clone()), (0, frame.clone())], None), 1);
    assert_eq!(early(vec![(1, frame.clone()), (0, part.clone()), (0, hole.clone())], engraved), 1);
    assert_eq!(early(vec![(0, hole.clone()), (0, part.clone()), (0, frame.clone())], None), 0);
    // рамку вирізали першою — зсунеться все
    assert_eq!(early(vec![(0, frame), (0, hole), (0, part)], None), 1);
}

#[test]
fn repeated_lines_are_counted() {
    let l = line((0.0, 0.0), (50.0, 0.0));
    let t = make(&doc(vec![(0, l.clone()), (0, l.clone()), (0, line((0.0, 9.0), (50.0, 9.0)))]), &[cut(1, 20.0)]).unwrap();
    assert_eq!((t.doubled, t.early), (1, 0));
    let r = rect(10.0, 10.0, 5.0, 5.0);
    let t = make(&doc(vec![(0, r.clone()), (0, r)]), &[cut(1, 20.0)]).unwrap();
    assert_eq!((t.doubled, t.early), (1, 0));
}

#[test]
fn hidden_and_skipped_layers_stay_out() {
    let mut d = doc(vec![(0, rect(10.0, 10.0, 5.0, 5.0)), (1, rect(-900.0, 10.0, 5.0, 5.0)), (2, rect(-900.0, 10.0, 5.0, 5.0))]);
    d.layers[2].visible = false;
    let t = make(&d, &[cut(1, 20.0), None, cut(1, 20.0)]).unwrap();
    assert_eq!(starts(&t), [pt(10.0, 10.0)]);
    assert_eq!(make(&d, &[None, None, cut(1, 20.0)]).unwrap_err(), "Немає чого різати");
    // шар, про який не сказали нічого, теж не ріжемо
    assert_eq!(make(&d, &[cut(1, 20.0)]).unwrap().stages.len(), 1);
}

/// Контур з окремих відрізків, намальованих у різні боки, — один прохід без вимикання променя.
#[test]
fn touching_lines_become_one_stroke() {
    let d = doc(vec![
        (0, line((10.0, 0.0), (0.0, 0.0))),
        (0, line((10.0, 0.0), (10.0, 10.0))),
        (0, line((0.0, 10.0), (10.0, 10.0))),
        (0, line((0.0, 10.0), (0.0, 0.0))),
        (0, line((0.0, 0.0), (-0.0, 30.0))),
    ]);
    let t = make(&d, &[cut(1, 20.0)]).unwrap();
    // замкнений контур закінчено: наступна лінія з того самого кута — вже інший прохід
    assert_eq!(t.stages[0].strokes, [vec![pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0), pt(0.0, 10.0), pt(0.0, 0.0)], vec![pt(0.0, 0.0), pt(0.0, 30.0)]]);
}

#[test]
fn curves_stay_within_tolerance_and_points_are_reported() {
    let d = doc(vec![(0, circle(100.0, 100.0, 80.0)), (0, line((5.0, 5.0), (5.0, 5.0)))]);
    let t = make(&d, &[cut(1, 20.0)]).unwrap();
    let s = &t.stages[0].strokes[0];
    assert!(s.windows(2).all(|w| ((w[0] + w[1]) * 0.5).dist(pt(100.0, 100.0)) > 80.0 - 0.01));
    assert_eq!((t.stages[0].strokes.len(), t.dots), (1, 1));
}

#[test]
fn length_and_time() {
    let d = doc(vec![(0, line((0.0, 0.0), (100.0, 0.0))), (0, line((100.0, 30.0), (0.0, 30.0)))]);
    let layers = [Some(LayerJob { mode: Some(LaserMode { passes: 2, ..mode(20.0) }), turn: 1, through: true })];
    let t = make(&d, &layers).unwrap();
    assert_eq!(t.burn(), 400.0);
    assert_eq!(t.burn_seconds(), Some(20.0));
    // від початку: 0, між лініями 30, назад до першої 30, між лініями 30
    assert_eq!(t.idle(), 90.0);
    // без режиму шлях є, а часу немає
    let blank = make(&d, &[Some(LayerJob { mode: None, turn: 1, through: true })]).unwrap();
    assert_eq!((blank.burn(), blank.burn_seconds(), blank.stages[0].mode), (200.0, None, None));
}

#[test]
fn nine_anchors() {
    let d = doc(vec![(0, rect(10.0, 20.0, 100.0, 50.0))]);
    let at = |x, y| task(&d, &[cut(1, 20.0)], Some(FIELD), (x, y)).unwrap().origin;
    use Anchor::*;
    assert_eq!([at(Min, Min), at(Mid, Min), at(Max, Min)], [pt(10.0, 20.0), pt(60.0, 20.0), pt(110.0, 20.0)]);
    assert_eq!([at(Min, Mid), at(Mid, Mid), at(Max, Mid)], [pt(10.0, 45.0), pt(60.0, 45.0), pt(110.0, 45.0)]);
    assert_eq!([at(Min, Max), at(Mid, Max), at(Max, Max)], [pt(10.0, 70.0), pt(60.0, 70.0), pt(110.0, 70.0)]);
}

#[test]
fn refuses_instead_of_guessing() {
    let ok = doc(vec![(0, rect(10.0, 10.0, 50.0, 50.0))]);
    let with = |m: LaserMode| make(&ok, &[Some(LayerJob { mode: Some(m), turn: 1, through: true })]).unwrap_err();
    let m = mode(20.0);
    for bad in [0.0, -5.0, f64::NAN, f64::INFINITY] {
        assert!(with(LaserMode { speed: bad, ..m }).contains("«Шар 0»: швидкість"), "{bad}");
    }
    for bad in [0.0, 100.5, f64::NAN] {
        assert!(with(LaserMode { power: bad, min_power: 0.0, ..m }).contains("«Шар 0»: потужність"), "{bad}");
    }
    for bad in [61.0, -1.0, f64::NAN] {
        assert!(with(LaserMode { min_power: bad, ..m }).contains("мінімальна потужність"), "{bad}");
    }
    assert!(with(LaserMode { passes: 0, ..m }).contains("проходи"));
    let outside = |s| make(&doc(vec![(0, s)]), &[cut(1, 20.0)]).unwrap_err();
    for s in [rect(-1.0, 0.0, 5.0, 5.0), rect(1590.0, 0.0, 11.0, 5.0), rect(0.0, 990.0, 5.0, 11.0), rect(0.0, -1.0, 5.0, 5.0)] {
        assert!(outside(s).contains("за межі поля"));
    }
    assert!(outside(line((0.0, 0.0), (f64::NAN, 1.0))).contains("неправильні координати"));
    // точно по краю — ще в полі; без поля межі не перевіряємо
    assert!(make(&doc(vec![(0, rect(0.0, 0.0, FIELD.x, FIELD.y))]), &[cut(1, 20.0)]).is_ok());
    assert!(task(&doc(vec![(0, rect(-5.0, 0.0, 5.0, 5.0))]), &[cut(1, 20.0)], None, CORNER).is_ok());
    assert_eq!(make(&Document::default(), &[]).unwrap_err(), "Немає чого різати");
}

/// Велика заливка — звичайна річ: завдання не повинно рахуватися хвилинами.
#[test]
fn big_hatch_is_quick() {
    let shapes = (0..150_000).map(|i| (0, line((10.0, 10.0 + i as f64 * 0.005), (300.0, 10.0 + i as f64 * 0.005)))).chain([(1, rect(5.0, 5.0, 400.0, 900.0))]).collect();
    let d = doc(shapes);
    let start = std::time::Instant::now();
    let t = make(&d, &[Some(LayerJob { through: false, ..cut(1, 300.0).unwrap() }), cut(2, 20.0)]).unwrap();
    println!("150 тисяч ліній: {:?}", start.elapsed());
    assert_eq!(t.stages[0].strokes.len(), 150_000);
    assert!(start.elapsed().as_secs() < 10);
}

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
    Some(LayerJob { mode: Some(mode(speed)), turn, through: true, leads: Leads::default() })
}
/// Різ із входом 3 мм.
fn led(leads: Leads) -> Option<LayerJob> {
    Some(LayerJob { leads, ..cut(1, 20.0).unwrap() })
}
const IN: Leads = Leads { lead_in: 3.0, lead_out: 0.0, overlap: 0.0, tabs: 0, tab: 0.0 };
fn near(a: Pt, b: Pt) {
    assert!(a.dist(b) < 1e-6, "{a:?} != {b:?}");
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
    let layers = [Some(LayerJob { mode: Some(LaserMode { passes: 2, ..mode(20.0) }), ..cut(1, 20.0).unwrap() })];
    let t = make(&d, &layers).unwrap();
    assert_eq!(t.burn(), 400.0);
    assert_eq!(t.burn_seconds(), Some(20.0));
    // від початку: 0, між лініями 30, назад до першої 30, між лініями 30
    assert_eq!(t.idle(), 90.0);
    // без режиму шлях є, а часу немає
    let blank = make(&d, &[Some(LayerJob { mode: None, ..cut(1, 20.0).unwrap() })]).unwrap();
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
    let with = |m: LaserMode| make(&ok, &[Some(LayerJob { mode: Some(m), ..cut(1, 20.0).unwrap() })]).unwrap_err();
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

/// Вхід — у відході: у деталі зовні, в отворі всередині, у деталі в отворі знову зовні.
#[test]
fn lead_in_goes_into_the_waste() {
    let d = doc(vec![(0, circle(30.0, 30.0, 8.0)), (0, rect(27.0, 29.0, 2.0, 2.0)), (0, rect(10.0, 10.0, 50.0, 50.0))]);
    let t = make(&d, &[led(IN)]).unwrap();
    let s = &t.stages[0].strokes;
    let side = 3.0 / 2f64.sqrt();
    assert_eq!((s.len(), t.tight), (3, 0));
    // коло починається в (38; 30): вхід від центру
    near(s[0][0], pt(35.0, 30.0));
    near(s[0][1], pt(38.0, 30.0));
    near(s[1][0], pt(27.0 - side, 29.0 - side));
    near(s[2][0], pt(10.0 - side, 10.0 - side));
    // голова заходить за контур, тож і габарит росте
    near(t.bounds.min, pt(10.0 - side, 10.0 - side));
    assert_eq!(t.bounds.max, pt(60.0, 60.0));
    assert_eq!(make(&d, &[cut(1, 20.0)]).unwrap().stages[0].strokes[2][0], pt(10.0, 10.0), "без входу — як було");
}

/// Вхід за краєм поля — відмова, а не обрізання.
#[test]
fn lead_outside_the_field_is_refused() {
    let d = doc(vec![(0, rect(1.0, 1.0, 50.0, 50.0))]);
    assert!(make(&d, &[cut(1, 20.0)]).is_ok());
    assert!(make(&d, &[led(IN)]).unwrap_err().contains("за межі поля"));
}

/// Недоріз і незамкнені лінії входу не мають: відходу там немає.
#[test]
fn only_closed_through_cuts_get_leads() {
    let d = doc(vec![(0, rect(10.0, 10.0, 50.0, 50.0)), (1, line((70.0, 10.0), (90.0, 10.0)))]);
    let plain = make(&d, &[cut(1, 20.0), cut(2, 20.0)]).unwrap();
    let score = Some(LayerJob { through: false, ..led(IN).unwrap() });
    let t = make(&d, &[score, Some(LayerJob { turn: 2, ..led(IN).unwrap() })]).unwrap();
    assert_eq!((t.stages.clone(), t.tight), (plain.stages, 0));
}

/// Не вмістилося — контур лишається цілим, а людина про це дізнається.
#[test]
fn what_does_not_fit_is_counted() {
    let d = doc(vec![(0, circle(30.0, 30.0, 1.0)), (0, rect(10.0, 10.0, 50.0, 50.0))]);
    let t = make(&d, &[led(IN)]).unwrap();
    assert_eq!(t.tight, 1);
    assert_eq!(t.stages[0].strokes[0], make(&d, &[cut(1, 20.0)]).unwrap().stages[0].strokes[0]);
    // сусідня деталь за 1 мм: вхід у неї врізався б
    let d = doc(vec![(0, rect(10.0, 10.0, 20.0, 20.0)), (0, rect(31.0, 20.0, 20.0, 20.0))]);
    assert_eq!(make(&d, &[led(IN)]).unwrap().tight, 1);
}

/// Контур, намальований двічі, — не отвір сам у собі: вхід обох лишається зовні.
#[test]
fn doubled_outline_keeps_the_lead_outside() {
    let d = doc(vec![(0, rect(10.0, 10.0, 50.0, 50.0)), (0, rect(10.0, 10.0, 50.0, 50.0))]);
    let t = make(&d, &[led(IN)]).unwrap();
    let side = 3.0 / 2f64.sqrt();
    assert_eq!(t.doubled, 1);
    for s in &t.stages[0].strokes {
        near(s[0], pt(10.0 - side, 10.0 - side));
    }
}

/// Лінії контуру в кресленні бувають у будь-якому порядку: отвір у такій деталі все одно отвір.
#[test]
fn outline_drawn_out_of_order_still_has_holes() {
    let sides = [((10.0, 10.0), (60.0, 10.0)), ((10.0, 60.0), (60.0, 60.0)), ((60.0, 10.0), (60.0, 60.0)), ((10.0, 60.0), (10.0, 10.0))];
    let d = doc(sides.iter().map(|s| (0, line(s.0, s.1))).chain([(0, circle(35.0, 35.0, 8.0))]).collect());
    let t = make(&d, &[led(IN)]).unwrap();
    let hole = t.stages[0].strokes.last().unwrap();
    near(hole[0], pt(40.0, 35.0));
    near(hole[1], pt(43.0, 35.0));
    // сам квадрат промінь проходить кількома проходами: входу в нього немає, і про це сказано
    assert_eq!(t.tight, 1);
    assert!(t.bounds.min == pt(10.0, 10.0));
}

/// Дві деталі зі спільним різом: друга — не контур, тож де в ній відхід, невідомо. Краще без входу, ніж у деталь.
#[test]
fn shared_cut_gets_no_lead() {
    let u = [((60.0, 10.0), (110.0, 10.0)), ((110.0, 10.0), (110.0, 60.0)), ((110.0, 60.0), (60.0, 60.0))];
    let d = doc([(0, rect(10.0, 10.0, 50.0, 50.0))].into_iter().chain(u.iter().map(|s| (0, line(s.0, s.1)))).chain([(0, circle(85.0, 35.0, 8.0))]).collect());
    let t = make(&d, &[led(IN)]).unwrap();
    let side = 3.0 / 2f64.sqrt();
    near(t.stages[0].strokes[0][0], pt(10.0 - side, 10.0 - side));
    assert_eq!((t.stages[0].strokes.last().unwrap()[0], t.tight), (pt(93.0, 35.0), 1));
}

/// Острів торкається стінки отвору: вхід пройшов би крізь неї в зовнішню деталь.
#[test]
fn island_touching_the_hole_edge_gets_no_lead() {
    let d = doc(vec![(0, rect(30.0, 50.0, 20.0, 20.0)), (0, rect(30.0, 30.0, 60.0, 60.0)), (0, rect(10.0, 10.0, 100.0, 100.0))]);
    let t = make(&d, &[led(IN)]).unwrap();
    let s = &t.stages[0].strokes;
    let side = 3.0 / 2f64.sqrt();
    assert_eq!((s[0][0], t.tight), (pt(30.0, 50.0), 1));
    near(s[1][0], pt(30.0 + side, 30.0 + side));
    near(s[2][0], pt(10.0 - side, 10.0 - side));
}

/// Отвір, накреслений двічі, лишається отвором, а коло, вписане у квадрат, — не його двійник.
#[test]
fn doubled_and_inscribed_holes_are_holes() {
    let d = doc(vec![(0, circle(60.0, 60.0, 20.0)), (0, circle(60.0, 60.0, 20.0)), (0, rect(10.0, 10.0, 100.0, 100.0))]);
    let t = make(&d, &[led(IN)]).unwrap();
    assert_eq!((t.tight, t.doubled), (0, 1));
    near(t.stages[0].strokes[0][0], pt(77.0, 60.0));
    near(t.stages[0].strokes[1][0], pt(77.0, 60.0));
    let d = doc(vec![(0, circle(30.0, 30.0, 20.0)), (0, rect(10.0, 10.0, 40.0, 40.0))]);
    let t = make(&d, &[led(IN)]).unwrap();
    near(t.stages[0].strokes[0][0], pt(47.0, 30.0));
}

/// Зовнішній контур сховано, ріжемо лише отвори: вони однаково отвори, і вхід — усередині.
#[test]
fn hidden_outline_still_tells_holes_from_parts() {
    let mut d = doc(vec![(0, rect(10.0, 10.0, 50.0, 50.0)), (1, circle(35.0, 35.0, 8.0))]);
    d.layers[0].visible = false;
    let t = make(&d, &[led(IN), led(IN)]).unwrap();
    assert_eq!((t.stages.len(), t.stages[0].strokes.len(), t.tight), (1, 1, 0));
    near(t.stages[0].strokes[0][0], pt(40.0, 35.0));
    // а зі схованого шару, якого не різатимуть зовсім, контур деталлю не стає
    let t = make(&d, &[None, led(IN)]).unwrap();
    near(t.stages[0].strokes[0][0], pt(46.0, 35.0));
}

#[test]
fn tabs_split_the_outline_and_shorten_the_cut() {
    let d = doc(vec![(0, rect(10.0, 10.0, 50.0, 50.0))]);
    let t = make(&d, &[led(Leads { tabs: 4, tab: 0.5, ..Leads::default() })]).unwrap();
    assert_eq!((t.stages[0].strokes.len(), t.tight), (4, 0));
    assert!((t.burn() - 198.0).abs() < 1e-9, "{}", t.burn());
    assert_eq!(t.bounds, Bounds { min: pt(10.0, 10.0), max: pt(60.0, 60.0) });
}

#[test]
fn wrong_leads_are_refused() {
    let d = doc(vec![(0, rect(10.0, 10.0, 50.0, 50.0))]);
    for bad in [Leads { lead_in: f64::NAN, ..IN }, Leads { lead_out: -1.0, ..IN }, Leads { overlap: f64::INFINITY, ..IN }, Leads { tabs: 2, ..IN }] {
        assert!(make(&d, &[led(bad)]).unwrap_err().starts_with("«Шар 0»: "), "{bad:?}");
    }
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

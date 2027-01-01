//! Панелі «Розкладка», «Відступ і різ», масиви й групи: справжні події, точні числа.
use crate::app::Cmd;
use crate::tabs::Tab;
use crate::testing::{CTRL, CTRL_SHIFT, NONE, Window};
use crate::tools::Tool;
use eframe::egui::{Event, Key, PointerButton};
use rizak_core::{Bounds, Document, Object, Pt, Shape, group_count, pt};
use std::f64::consts::PI;

fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
    Shape::rect(pt(x, y), pt(x + w, y + h)).unwrap()
}
fn circle(x: f64, y: f64, r: f64) -> Shape {
    Shape::Circle { c: pt(x, y), r }
}
fn window(shapes: Vec<Shape>) -> Window {
    let mut w = Window::new();
    w.height = 1400.0; // щоб у вкладках нічого не треба було прокручувати
    w.frame(vec![]);
    let mut doc = w.doc().clone();
    doc.objects = shapes.into_iter().map(|s| Object::new(0, s)).collect();
    let all = (0..doc.objects.len()).collect();
    w.opened().insert(doc, all);
    w.home();
    w
}
fn near(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() <= eps, "{a} != {b}");
}
fn near_box(s: &Shape, want: [f64; 4]) {
    let Bounds { min, max } = s.bounds().unwrap();
    [min.x, min.y, max.x, max.y].into_iter().zip(want).for_each(|(a, b)| near(a, b, 1e-6));
}
/// Скільки разів можна скасувати; вибір і документ лишаються.
fn steps(w: &mut Window) -> usize {
    let (mut n, selected) = (0, w.opened().selected.clone());
    while w.opened().history.can_undo() {
        w.key(CTRL, Key::Z);
        n += 1;
    }
    (0..n).for_each(|_| w.key(CTRL_SHIFT, Key::Z));
    w.opened().select(selected);
    n
}
/// Площа за точками контуру.
fn area(s: &Shape) -> f64 {
    let p = s.flatten(1e-4);
    p.iter().zip(p.iter().cycle().skip(1)).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>().abs() / 2.0
}
/// Відстань від точки до контуру.
fn away(p: Pt, s: &Shape) -> f64 {
    let mut line = s.flatten(1e-5);
    line.push(line[0]);
    line.windows(2).map(|w| p.dist_to_segment(w[0], w[1])).fold(f64::INFINITY, f64::min)
}
/// Відстань між контурами, жоден з яких не в іншому.
fn between(a: &Shape, b: &Shape) -> f64 {
    a.flatten(0.01).into_iter().map(|p| away(p, b)).chain(b.flatten(0.01).into_iter().map(|p| away(p, a))).fold(f64::INFINITY, f64::min)
}

// ---------- вкладки ----------

#[test]
fn every_tab_opens_by_click() {
    let mut w = window(vec![rect(10.0, 10.0, 20.0, 10.0), circle(60.0, 60.0, 5.0)]);
    for t in &crate::tabs::TABS {
        w.press(t.name);
        assert_eq!(w.app.tab, t.tab, "{}", t.name);
        w.settle();
    }
    assert!(w.app.error.is_none());
}

/// У панелі звичайної ширини нічого не обрізано справа.
#[test]
fn nothing_sticks_out_of_the_side_panel() {
    let mut w = grouped();
    w.app.run(&w.ctx.clone(), Cmd::All);
    w.press("Масив");
    for t in &crate::tabs::TABS {
        w.app.tab = t.tab;
        w.opened().want_split = true;
        w.settle();
        assert!(w.side_right() <= 1280.0, "{}: {}", t.name, w.side_right());
    }
    w.press("По колу");
    assert!(w.side_right() <= 1280.0);
    w.press("Контур");
    let found = w.find("Останнім");
    assert!(found.is_some() && w.side_right() <= 1280.0, "{found:?} {}", w.side_right());
    w.app.tab = Tab::Nest;
    w.press("Свій крок");
    w.fill("Час пошуку, с", "0,1");
    w.press("Розкласти");
    w.settle();
    assert!(w.opened().laid.layout.is_some() && w.side_right() <= 1280.0);
}

// ---------- розкладка ----------

/// Деталі: 60×40 з отвором, 50×30 і коло Ø 30; аркуш 100×80.
fn nest_window() -> Window {
    let mut w = window(vec![rect(300.0, 10.0, 60.0, 40.0), circle(330.0, 30.0, 8.0), rect(400.0, 0.0, 50.0, 30.0), circle(500.0, 40.0, 15.0)]);
    w.app.tab = Tab::Nest;
    w.fill("Ширина аркуша, мм", "100");
    w.fill("Висота аркуша, мм", "80,0");
    w.fill("Між деталями, мм", "2,5");
    w.fill("Від краю аркуша, мм", "4");
    w.fill("Час пошуку, с", "0,3");
    w.press("Розбити на деталі");
    w.settle();
    w
}

/// Кожна деталь у межах якогось аркуша, на одному аркуші — не ближче за проміжок. Деталь — перший об'єкт групи номерів.
fn verify(w: &mut Window, outlines: &[usize], margin: f64, gap: f64) {
    let sheets: Vec<Bounds> = w.opened().laid.layout.as_ref().unwrap().sheets.iter().map(|s| s.0).collect();
    let shapes = w.shapes();
    let home = |s: &Shape| {
        let b = s.bounds().unwrap();
        sheets.iter().position(|a| a.contains(b.min, 1e-6 - margin) && a.contains(b.max, 1e-6 - margin)).unwrap_or_else(|| panic!("поза аркушем: {b:?}"))
    };
    for (n, &i) in outlines.iter().enumerate() {
        for &j in &outlines[..n] {
            let far = between(&shapes[i], &shapes[j]);
            assert!(home(&shapes[i]) != home(&shapes[j]) || far >= gap - 1e-4, "{i} і {j}: {far}");
        }
    }
}

#[test]
fn nesting_fills_sheets_and_undoes_exactly() {
    let mut w = nest_window();
    let before = w.opened().doc().clone();
    let old = steps(&mut w);
    w.press("Розкласти");
    assert!(w.app.work().is_some() && w.app.opened.as_ref().unwrap().doc().objects == before.objects, "рахується у фоні");
    w.settle();
    assert!(w.app.error.is_none(), "{:?}", w.app.error);
    let l = w.opened().laid.layout.clone().unwrap();
    assert_eq!((l.placed, l.missing, l.stayed), (3, 0, 0));
    assert_eq!(l.sheets[0].0, Bounds { min: pt(0.0, 0.0), max: pt(100.0, 80.0) }, "перший аркуш — у куті робочого поля");
    verify(&mut w, &[0, 2, 3], 4.0, 2.5);
    let s = w.shapes();
    let (plate, Shape::Circle { c, r }) = (s[0].bounds().unwrap(), &s[1]) else { panic!() };
    assert!(plate.center().dist(*c) < 1e-9 && *r == 8.0, "отвір поїхав разом із деталлю");
    // площі: 60·40 − π·8² + 50·30 + π·15²
    near(l.fill * l.sheets.len() as f64 * 80.0, 2400.0 - 64.0 * PI + 1500.0 + 225.0 * PI, 1.0);
    assert_eq!(steps(&mut w), old + 1, "один крок");
    w.key(CTRL, Key::Z);
    assert!(std::sync::Arc::ptr_eq(&before, w.opened().doc()) && w.opened().laid.layout.is_none(), "скасування прибирає й рамки");
    w.key(CTRL, Key::Y);
    assert!(w.opened().laid.layout.is_some() && w.opened().laid.fresh);
    w.app.run(&w.ctx.clone(), Cmd::All);
    w.key(NONE, Key::ArrowRight);
    assert!(w.opened().laid.layout.is_some() && !w.opened().laid.fresh, "після правки числа застарілі, а рамки лишаються");
    w.settle(); // фонова робота після правки міняє висоту панелі, і кнопка втекла б з-під курсора
    w.press("Прибрати рамки");
    assert!(w.opened().laid.layout.is_none());
}

#[test]
fn copies_turns_and_what_did_not_fit() {
    let mut w = nest_window();
    w.fill("Копій кожної", "3");
    w.fill("Копій деталі 3", "0");
    assert_eq!(w.opened().split.as_ref().unwrap().copies, [3, 3, 0]);
    for bad in ["-1", "2,5", "абв", "999999999"] {
        w.fill("Копій кожної", bad);
        assert_eq!(w.opened().split.as_ref().unwrap().copies, [3, 3, 0], "{bad}");
    }
    w.press("За габаритами");
    w.press("Розкласти");
    w.settle();
    let l = w.opened().laid.layout.clone().unwrap();
    assert_eq!((l.placed, l.stayed, w.shapes().len()), (6, 1, 1 + 3 * 2 + 3));
    assert_eq!(w.shapes()[0], circle(500.0, 40.0, 15.0), "нуль копій — деталь на місці");
    verify(&mut w, &[1, 3, 5, 7, 8, 9], 4.0, 2.5);
    // скасування повертає й кількість копій
    w.key(CTRL, Key::Z);
    assert!(w.opened().split_ready() && w.opened().split.as_ref().unwrap().copies == [3, 3, 0]);
    // найбільша на такий аркуш не лізе й лишається на місці, помітна
    w.fill("Копій кожної", "1");
    w.fill("Висота аркуша, мм", "40");
    w.press("Ні");
    w.press("Розкласти");
    w.settle();
    let l = w.opened().laid.layout.clone().unwrap();
    assert_eq!((l.placed, l.missing, l.stayed, l.too_big.clone()), (2, 1, 2, vec![(60.0, 40.0)]));
    w.press("Вибрати завеликі");
    assert_eq!(w.opened().selected, [0, 1]);
    near_box(&w.shapes()[0], [300.0, 10.0, 360.0, 50.0]);
}

#[test]
fn nesting_refuses_and_cancels_without_touching_the_drawing() {
    let mut w = nest_window();
    let before = w.opened().doc().clone();
    let untouched = |w: &mut Window| std::sync::Arc::ptr_eq(&before, w.opened().doc()) && w.opened().laid.layout.is_none();
    w.fill("Від краю аркуша, мм", "60");
    w.press("Розкласти");
    w.settle();
    assert!(w.app.error.take().is_some_and(|e| e.contains("Поля більші")) && untouched(&mut w));
    w.fill("Від краю аркуша, мм", "35");
    w.press("Розкласти");
    w.settle();
    assert!(w.app.error.take().is_some_and(|e| e.contains("Жодна")) && untouched(&mut w));
    w.fill("Від краю аркуша, мм", "4");
    w.fill("Час пошуку, с", "60");
    w.press("Розкласти");
    w.press("Скасувати");
    w.settle();
    assert!(untouched(&mut w) && w.app.error.is_none() && w.app.nesting.note.is_some_and(|n| n.contains("скасовано")));
    // креслення змінили посеред розкладки
    w.press("Розкласти");
    w.app.run(&w.ctx.clone(), Cmd::All);
    w.key(NONE, Key::ArrowUp);
    w.settle();
    assert!(w.app.nesting.note.is_some_and(|n| n.contains("змінилося")) && w.opened().laid.layout.is_none());
    near_box(&w.shapes()[0], [300.0, 11.0, 360.0, 51.0]);
    for bad in ["0", "-5", "абв", ""] {
        w.fill("Ширина аркуша, мм", bad);
        assert_eq!(w.app.nesting.options.width, 100.0, "{bad}");
    }
    w.fill("Ширина поля", "350");
    assert_eq!((w.app.nesting.options.width, w.app.nesting.options.height), (350.0, 200.0), "аркуш — за робочим полем");
}

// ---------- відступ, фігури, різ ----------

#[test]
fn offset_keeps_distance_and_goes_to_the_chosen_layer() {
    let mut w = window(vec![rect(20.0, 20.0, 40.0, 30.0)]);
    w.app.tab = Tab::Cut;
    let source = w.shapes()[0].clone();
    w.opened().active = 1;
    w.fill("Відстань, мм", "2,5");
    w.press("Зробити відступ");
    w.settle();
    assert_eq!((w.shapes().len(), w.doc().objects[1].layer, w.opened().selected.clone()), (2, 1, vec![1]));
    near_box(&w.shapes()[1], [17.5, 17.5, 62.5, 52.5]);
    w.shapes()[1].flatten(0.001).into_iter().for_each(|p| near(away(p, &source), 2.5, 1e-3));
    w.key(CTRL, Key::Z);
    assert_eq!(w.shapes(), std::slice::from_ref(&source));
    // всередину, два проходи
    w.opened().select(vec![0]);
    w.press("Всередину");
    w.fill("Проходів", "2");
    w.fill("Між проходами, мм", "4");
    w.press("Зробити відступ");
    w.settle();
    near_box(&w.shapes()[1], [22.5, 22.5, 57.5, 47.5]);
    near_box(&w.shapes()[2], [26.5, 26.5, 53.5, 43.5]);
    w.key(CTRL, Key::Z);
    w.opened().select(vec![0]);
    w.press("В обидва боки");
    w.fill("Проходів", "1");
    for bad in ["0", "-1", "абв"] {
        w.fill("Відстань, мм", bad);
    }
    w.press("Зробити відступ");
    w.settle();
    near_box(&w.shapes()[1], [17.5, 17.5, 62.5, 52.5]);
    near_box(&w.shapes()[2], [22.5, 22.5, 57.5, 47.5]);
    // завеликий відступ нічого не робить і каже чому
    w.key(CTRL, Key::Z);
    w.opened().select(vec![0]);
    w.press("Всередину");
    w.fill("Відстань, мм", "15");
    w.press("Зробити відступ");
    w.settle();
    assert!(w.app.error.take().is_some_and(|e| e.contains("завеликий")) && w.shapes().len() == 1);
}

#[test]
fn fill_goes_to_the_engraving_layer() {
    let mut w = window(vec![rect(20.0, 20.0, 40.0, 30.0), circle(40.0, 35.0, 5.0)]);
    w.app.tab = Tab::Cut;
    w.opened().select(vec![0, 1]);
    w.fill("Крок ліній, мм", "0,5");
    w.press("Залити вибране");
    w.settle();
    assert!(w.app.error.is_none(), "{:?}", w.app.error);
    let engrave = w.doc().layers.iter().position(|l| l.color == crate::opened::ENGRAVE).unwrap();
    let (n, first) = (w.doc().objects.len(), w.doc().objects[..2].to_vec());
    assert!(w.doc().objects[2..].iter().all(|o| o.layer == engrave) && w.opened().selected == (2..n).collect::<Vec<_>>());
    // площа ≈ довжина ліній × крок; отвір порожній
    let inked: f64 = w.shapes()[2..].iter().map(|s| s.length() * 0.5).sum();
    near(inked, 1200.0 - std::f64::consts::PI * 25.0, 15.0);
    w.key(CTRL, Key::Z);
    assert_eq!(w.doc().objects, first);
    // шару гравіювання немає — з'являється
    w.opened().color_layer(engrave, [255, 0, 0]);
    let layers = w.doc().layers.len();
    w.opened().select(vec![0]);
    w.press("Залити вибране");
    w.settle();
    let l = w.doc().objects.last().unwrap().layer;
    assert_eq!((w.doc().layers.len(), w.doc().layers[l].name.as_str(), w.doc().layers[l].color), (layers + 1, "Гравіювання 2", crate::opened::ENGRAVE));
    assert_eq!(w.doc().layers[engrave].color, [255, 0, 0], "чужий шар не перефарбовано");
}

#[test]
fn unite_subtract_intersect() {
    let make = || {
        let mut w = window(vec![rect(10.0, 10.0, 40.0, 20.0), rect(40.0, 15.0, 20.0, 10.0)]);
        w.app.tab = Tab::Cut;
        w
    };
    for (name, want, bounds) in [("Об'єднати", 900.0, [10.0, 10.0, 60.0, 30.0]), ("Відняти", 700.0, [10.0, 10.0, 50.0, 30.0]), ("Перетин", 100.0, [40.0, 15.0, 50.0, 25.0])]
    {
        let mut w = make();
        let old = steps(&mut w);
        w.press(name);
        w.settle();
        assert_eq!(w.shapes().len(), 1, "{name}: {:?}", w.app.error);
        near(area(&w.shapes()[0]), want, 1e-6);
        near_box(&w.shapes()[0], bounds);
        assert_eq!(steps(&mut w), old + 1);
        w.key(CTRL, Key::Z);
        assert_eq!(w.shapes().len(), 2);
    }
    let mut w = make();
    w.press("найменшої");
    w.press("Лишити вихідні");
    w.press("Відняти");
    w.settle();
    assert_eq!(w.shapes().len(), 3, "вихідні лишилися");
    near_box(&w.shapes()[2], [50.0, 15.0, 60.0, 25.0]);
    // коло посеред пластини на іншому шарі, поряд — незамкнена лінія: її не чіпаємо
    let mut w = window(vec![rect(10.0, 10.0, 40.0, 20.0), circle(30.0, 20.0, 5.0), Shape::Line { a: pt(0.0, 0.0), b: pt(5.0, 0.0) }]);
    let mut doc = w.doc().clone();
    doc.objects[1].layer = 1;
    w.opened().insert(doc, vec![0, 1, 2]);
    w.app.tab = Tab::Cut;
    w.press("Перетин");
    w.settle();
    assert_eq!(w.shapes().len(), 2);
    near(area(&w.shapes()[1]), 25.0 * PI, 0.01);
    assert!(w.app.cutting.report.as_ref().unwrap().1.iter().any(|l| l.1 && l.0.ends_with(": 1")), "про лінію сказано");
    // нічого спільного — помилка, креслення ціле
    let mut w = window(vec![rect(0.0, 0.0, 10.0, 10.0), rect(50.0, 50.0, 10.0, 10.0)]);
    w.app.tab = Tab::Cut;
    w.press("Перетин");
    w.settle();
    assert!(w.app.error.take().is_some_and(|e| e.contains("спільної")) && w.shapes().len() == 2);
}

#[test]
fn kerf_grows_parts_and_shrinks_holes() {
    let mut w = window(vec![rect(10.0, 10.0, 40.0, 20.0), circle(30.0, 20.0, 5.0), circle(15.0, 15.0, 0.05), circle(80.0, 80.0, 3.0)]);
    let mut doc = w.doc().clone();
    doc.objects[3].layer = 1;
    w.opened().insert(doc, vec![]);
    w.opened().show_layers(|i, _| i == 0);
    w.app.tab = Tab::Cut;
    w.fill("Ширина різу, мм", "0,3");
    w.press("Розбити на деталі");
    w.settle();
    w.press("Врахувати різ: 1 деталь");
    w.settle();
    assert_eq!(w.shapes().len(), 3, "{:?}", w.app.error);
    near_box(&w.shapes()[0], [9.85, 9.85, 50.15, 30.15]);
    near_box(&w.shapes()[1], [25.15, 15.15, 34.85, 24.85]);
    assert_eq!(w.shapes()[2], circle(80.0, 80.0, 3.0), "схований шар не чіпаємо");
    let lines = w.app.cutting.report.as_ref().unwrap().1.clone();
    assert!(lines.iter().any(|l| l.1 && l.0 == "Прибрано отвори, менші за ширину різу: 1"), "{lines:?}");
    w.key(CTRL, Key::Z);
    assert_eq!(w.shapes().len(), 4);
    let report = &w.app.cutting.report.as_ref().unwrap().0;
    assert!(!std::sync::Arc::ptr_eq(report, w.app.opened.as_ref().unwrap().doc()), "звіт застарів і не показується");
}

// ---------- масиви й решта властивостей ----------

#[test]
fn arrays_from_the_panel() {
    let mut w = window(vec![rect(10.0, 10.0, 20.0, 10.0)]);
    let old = steps(&mut w);
    w.press("Масив");
    w.fill("Стовпців", "3");
    w.fill("Рядків", "2");
    w.fill("По X, мм", "2,5");
    w.fill("По Y, мм", "5");
    w.fill("Рядків", "1,5");
    w.fill("Рядків", "0");
    w.press("Розмножити");
    let s = w.shapes();
    assert_eq!((s.len(), w.opened().selected.len()), (6, 6));
    near_box(&s[2], [55.0, 10.0, 75.0, 20.0]);
    near_box(&s[5], [55.0, 25.0, 75.0, 35.0]);
    assert_eq!(steps(&mut w), old + 1);
    w.key(CTRL, Key::Z);
    w.opened().select(vec![0]);
    w.press("Крок");
    w.press("Розмножити");
    near_box(&w.shapes()[1], [12.5, 10.0, 32.5, 20.0]);
    // по колу навколо центра іншої фігури
    let mut w = window(vec![circle(50.0, 50.0, 30.0), circle(70.0, 50.0, 2.0)]);
    w.opened().select(vec![0]);
    w.press("Масив");
    w.press("По колу");
    w.press("Центр — звідси");
    w.opened().select(vec![1]);
    w.fill("Разом", "4");
    w.press("Розмножити");
    let centers: Vec<Pt> = w.shapes().iter().map(|s| if let Shape::Circle { c, .. } = s { *c } else { panic!() }).collect();
    assert_eq!(centers.len(), 5);
    for (c, want) in centers[1..].iter().zip([(70.0, 50.0), (50.0, 70.0), (30.0, 50.0), (50.0, 30.0)]) {
        assert!(c.dist(pt(want.0, want.1)) < 1e-9, "{c:?}");
    }
}

#[test]
fn mirrors_anchor_and_layer() {
    let corner = |s: &Shape| if let Shape::Path { v, .. } = s { v.iter().map(|v| v.p).collect::<Vec<_>>() } else { panic!() };
    let triangle = Shape::Path { v: [(10.0, 10.0), (40.0, 10.0), (10.0, 20.0)].map(|p| rizak_core::Vertex { p: pt(p.0, p.1), bulge: 0.0 }).to_vec(), closed: true };
    let mut w = window(vec![triangle]);
    w.press("Дзеркало по горизонталі");
    assert!(corner(&w.shapes()[0]).contains(&pt(40.0, 20.0)));
    w.press("Дзеркало по вертикалі");
    assert!(corner(&w.shapes()[0]).contains(&pt(40.0, 10.0)) && corner(&w.shapes()[0]).contains(&pt(40.0, 20.0)));
    w.press("Повернути на 90° ліворуч");
    near_box(&w.shapes()[0], [20.0, 0.0, 30.0, 30.0]);
    // шар зі списку в панелі
    w.press("Різ");
    w.press("Гравіювання");
    assert_eq!((w.doc().objects[0].layer, w.opened().selected.clone()), (2, vec![0]));
}

// ---------- групи ----------

/// Дві пластини з отворами: (0, 1) — група, (2, 3) — ні.
fn grouped() -> Window {
    let mut w = window(vec![rect(10.0, 10.0, 20.0, 10.0), circle(20.0, 15.0, 3.0), rect(50.0, 50.0, 20.0, 10.0), circle(60.0, 55.0, 3.0)]);
    w.opened().select(vec![0, 1]);
    w.key(CTRL, Key::G);
    w.opened().select(vec![]);
    w
}
fn groups(w: &Window) -> usize {
    group_count(w.doc(), &(0..w.doc().objects.len()).collect::<Vec<_>>())
}
fn ctrl_click(w: &mut Window, p: Pt) {
    let pos = w.at(p);
    w.frame(vec![Event::ModifiersChanged(CTRL), Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        w.frame(vec![Event::ModifiersChanged(CTRL), Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: CTRL }]);
    }
}
fn right_click(w: &mut Window, p: Pt) {
    let pos = w.at(p);
    w.frame(vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        w.frame(vec![Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers: NONE }]);
    }
}

#[test]
fn group_is_picked_and_moved_whole() {
    let mut w = grouped();
    w.click(10.0, 13.0);
    assert_eq!(w.opened().selected, [0, 1]);
    assert!(w.opened().summary.as_ref().unwrap().one_group);
    w.shift = true;
    w.click(50.0, 53.0);
    assert_eq!(w.opened().selected, [0, 1, 2]);
    w.click(20.0, 12.0);
    assert_eq!(w.opened().selected, [2], "Shift по члену знімає всю групу");
    w.shift = false;
    w.click(80.0, 80.0);
    // рамка справа наліво зачепила лише край пластини
    w.drag((13.0, 25.0), (5.0, 5.0));
    assert_eq!(w.opened().selected, [0, 1]);
    w.click(80.0, 80.0);
    w.drag((10.0, 13.0), (15.0, 13.0));
    near_box(&w.shapes()[0], [15.0, 10.0, 35.0, 20.0]);
    assert_eq!(w.shapes()[1], circle(25.0, 15.0, 3.0));
    // Ctrl — один об'єкт усередині групи, і далі його тягнуть без групи
    ctrl_click(&mut w, pt(25.0, 12.0));
    assert_eq!(w.opened().selected, [1]);
    w.key(NONE, Key::ArrowUp);
    assert_eq!((w.shapes()[1].clone(), groups(&w)), (circle(25.0, 16.0, 3.0), 1));
    near_box(&w.shapes()[0], [15.0, 10.0, 35.0, 20.0]);
    w.click(25.0, 13.0);
    assert_eq!(w.opened().selected, [0, 1]);
}

#[test]
fn group_keys_buttons_and_menu() {
    let mut w = grouped();
    assert_eq!(groups(&w), 1);
    w.app.run(&w.ctx.clone(), Cmd::All);
    w.press("Згрупувати (Ctrl+G)");
    assert_eq!((groups(&w), w.doc().objects[0].groups.len(), w.doc().objects[2].groups.len()), (1, 2, 1), "група в групі");
    w.key(CTRL, Key::U);
    assert_eq!((groups(&w), w.doc().objects[2].groups.len()), (1, 0));
    w.key(CTRL, Key::Z);
    assert_eq!(w.doc().objects[0].groups.len(), 2, "один крок");
    w.app.run(&w.ctx.clone(), Cmd::All);
    w.press("Розгрупувати все");
    assert_eq!(groups(&w), 0);
    w.key(CTRL, Key::G);
    w.key(CTRL_SHIFT, Key::G);
    assert_eq!(groups(&w), 0, "Ctrl+Shift+G розгруповує, а не групує");
    // меню правої кнопки вибирає те, що під курсором
    w.opened().select(vec![2, 3]);
    w.key(CTRL, Key::G);
    w.opened().select(vec![]);
    right_click(&mut w, pt(50.0, 53.0));
    assert_eq!(w.opened().selected, [2, 3]);
    w.press("Розгрупувати Ctrl+U");
    assert_eq!((groups(&w), w.opened().selected.clone()), (0, vec![2, 3]));
    right_click(&mut w, pt(50.0, 53.0));
    w.key(NONE, Key::Escape);
    assert_eq!(w.opened().selected, [2, 3], "Esc закриває меню, а не скидає вибір");
    right_click(&mut w, pt(50.0, 53.0));
    w.press("Видалити Delete");
    assert_eq!(w.shapes().len(), 2);
}

#[test]
fn copies_of_groups_are_separate_groups() {
    let mut w = grouped();
    w.click(10.0, 13.0);
    w.frame(vec![Event::Copy]);
    w.frame(vec![Event::Paste("щось".into())]);
    w.frame(vec![Event::Paste("щось".into())]);
    assert_eq!((w.shapes().len(), groups(&w), w.opened().selected.clone()), (8, 3, vec![6, 7]));
    // один об'єкт із групи копіюється сам по собі
    ctrl_click(&mut w, pt(20.0, 12.0));
    w.frame(vec![Event::Copy]);
    w.frame(vec![Event::Paste("щось".into())]);
    assert_eq!((groups(&w), w.doc().objects[8].groups.len()), (3, 0));
    assert!(w.opened().differences(rizak_formats::Format::Dxf).iter().any(|d| d.contains("Груп: 3")), "про втрату груп сказано");
}

#[test]
fn align_counts_a_group_as_one() {
    // у групі два окремі кола: без групи вони вирівнялися б кожне саме
    let mut w = window(vec![circle(10.0, 10.0, 2.0), circle(20.0, 30.0, 2.0), rect(50.0, 50.0, 10.0, 10.0)]);
    w.opened().select(vec![0, 1]);
    w.key(CTRL, Key::G);
    w.app.run(&w.ctx.clone(), Cmd::All);
    w.press("Вирівняти праві краї");
    let s = w.shapes();
    assert_eq!((s[0].clone(), s[1].clone()), (circle(48.0, 10.0, 2.0), circle(58.0, 30.0, 2.0)));
    // двоє всередині групи — кожне саме
    w.opened().select(vec![0, 1, 2]);
    w.key(CTRL, Key::G);
    w.opened().select(vec![0, 1]);
    w.press("Вирівняти ліві краї");
    assert_eq!((w.shapes()[0].clone(), w.shapes()[1].clone()), (circle(48.0, 10.0, 2.0), circle(48.0, 30.0, 2.0)));
}

#[test]
fn parts_become_groups() {
    let mut w = window(vec![rect(10.0, 10.0, 20.0, 10.0), circle(20.0, 15.0, 3.0), rect(50.0, 50.0, 20.0, 10.0), circle(60.0, 55.0, 3.0), circle(80.0, 20.0, 5.0)]);
    let old = steps(&mut w);
    w.app.tab = Tab::Parts;
    w.press("Розбити на деталі");
    w.settle();
    w.press("Згрупувати деталі");
    w.settle();
    assert_eq!((w.opened().grouped, groups(&w)), (Some(2), 2));
    assert_eq!(steps(&mut w), old + 1);
    w.settle();
    w.press("Згрупувати деталі");
    assert_eq!((w.opened().grouped, groups(&w)), (Some(0), 2), "вдруге нових груп немає");
    // розкладка копій: кожна копія деталі — своя група
    w.app.tab = Tab::Nest;
    w.fill("Час пошуку, с", "0,2");
    w.settle();
    w.fill("Копій кожної", "3");
    w.press("Розкласти");
    w.settle();
    assert_eq!((w.shapes().len(), groups(&w)), (15, 6));
}

/// Контури груп після поправки на різ або лишаються в групах, або про це сказано.
#[test]
fn kerf_never_drops_groups_silently() {
    let mut w = grouped();
    w.app.tab = Tab::Cut;
    w.press("Розбити на деталі");
    w.settle();
    w.press("Врахувати різ: 2 деталі");
    w.settle();
    let told = w.app.cutting.report.as_ref().unwrap().1.iter().any(|l| l.0.contains("вийшли з груп"));
    assert!(told != (groups(&w) == 1 && w.doc().objects[..2].iter().all(|o| !o.groups.is_empty())), "{told}");
}

/// Правка групи не заважає іншим інструментам: Ctrl під час малювання нічого не вибирає.
#[test]
fn drawing_ignores_groups() {
    let mut w = grouped();
    w.key(NONE, Key::L);
    assert_eq!(w.app.tool, Tool::Line);
    ctrl_click(&mut w, pt(80.0, 20.0));
    w.click(90.0, 20.0);
    let doc: &Document = w.doc();
    assert_eq!(doc.objects.last().unwrap(), &Object::new(0, Shape::Line { a: pt(80.0, 20.0), b: pt(90.0, 20.0) }));
}

#[test]
fn size_fields_stay_wide() {
    let mut w = Window::new();
    for s in [Shape::rect(pt(10.0, 10.0), pt(110.0, 51.0)), Shape::circle(pt(5.0, 5.0), 1.0), Shape::rect(pt(10.0, 10.0), pt(1110.125, 51.0))] {
        w.opened().create(s.unwrap());
        for name in ["X", "Y", "Ш", "В"] {
            for _ in 0..5 {
                assert!(w.width(name) > 55.0, "«{name}» завузьке: {}", w.width(name));
            }
        }
    }
}

// ---------- контур і порядок різання ----------

fn line(a: (f64, f64), b: (f64, f64)) -> Shape {
    Shape::Line { a: pt(a.0, a.1), b: pt(b.0, b.1) }
}

#[test]
fn corners_of_everything_selected() {
    let mut w = window(vec![rect(10.0, 10.0, 20.0, 10.0), circle(60.0, 60.0, 5.0)]);
    let old = steps(&mut w);
    w.press("Контур");
    w.fill("Кут, мм", "2");
    w.press("Скруглити");
    assert_eq!(w.shapes(), [rizak_core::fillet_all(&rect(10.0, 10.0, 20.0, 10.0), 2.0).unwrap(), circle(60.0, 60.0, 5.0)]);
    near_box(&w.shapes()[0], [10.0, 10.0, 30.0, 20.0]);
    near(w.shapes()[0].length(), 60.0 - 16.0 + 4.0 * PI, 1e-9);
    assert_eq!((steps(&mut w), w.opened().selected.clone()), (old + 1, vec![0, 1]));
    let said = |w: &Window| w.app.props.contour.said.as_ref().map(|s| s.1.clone()).unwrap();
    assert_eq!(said(&w), ("Скруглено: 4 кути".to_string(), false));
    w.key(CTRL, Key::Z);
    // фаска 6 мм на коротких сторонах з'їдає їх цілком, тож на всі кути сторін не вистачає
    w.fill("Кут, мм", "6");
    w.press("Фаска");
    near(w.shapes()[0].length(), 60.0 - 24.0 + 2.0 * 72f64.sqrt(), 1e-9);
    assert_eq!(said(&w), ("Знято фаску: 2 кути; пропущено 2 кути: сторони закороткі для 6 мм".to_string(), true));
    w.key(CTRL, Key::Z);
    // жоден кут не вийшов — креслення те саме, а людина знає чому
    for bad in ["0", "-3", "абв"] {
        w.fill("Кут, мм", bad);
    }
    w.fill("Кут, мм", "40");
    w.press("Скруглити");
    assert!(w.app.error.take().is_some_and(|e| e.contains("закороткі")) && w.shapes()[0] == rect(10.0, 10.0, 20.0, 10.0));
    assert_eq!(steps(&mut w), old);
}

#[test]
fn divide_close_and_reverse() {
    let mut w = window(vec![line((0.0, 50.0), (100.0, 50.0)), line((50.0, 0.0), (50.0, 100.0))]);
    w.press("Контур");
    w.press("Розрізати в перетинах");
    assert_eq!(w.shapes(), [line((0.0, 50.0), (50.0, 50.0)), line((50.0, 50.0), (100.0, 50.0)), line((50.0, 0.0), (50.0, 50.0)), line((50.0, 50.0), (50.0, 100.0))]);
    assert_eq!(w.opened().selected.len(), 4);
    // далі різати нема де
    w.press("Розрізати в перетинах");
    assert!(w.app.error.take().is_some_and(|e| e.contains("не перетинаються")) && w.shapes().len() == 4);
    w.opened().select(vec![3]);
    w.press("Змінити напрямок");
    assert_eq!(w.shapes()[3], line((50.0, 100.0), (50.0, 50.0)));
    w.press("Замкнути");
    assert!(w.app.error.take().is_some_and(|e| e.contains("немає незамкнених")));

    let open = Shape::Path { v: [(10.0, 10.0), (40.0, 10.0), (40.0, 30.0)].map(|(x, y)| rizak_core::Vertex { p: pt(x, y), bulge: 0.0 }).to_vec(), closed: false };
    let mut w = window(vec![open, circle(70.0, 70.0, 5.0)]);
    w.press("Контур");
    w.press("Замкнути");
    assert!(w.shapes()[0].is_closed() && w.app.error.is_none());
    near(w.shapes()[0].length(), 30.0 + 20.0 + 1300f64.sqrt(), 1e-9);
    assert_eq!(w.shapes()[1], circle(70.0, 70.0, 5.0));
}

#[test]
fn place_in_the_cutting_order() {
    let shapes = [circle(20.0, 20.0, 1.0), circle(40.0, 20.0, 2.0), circle(60.0, 20.0, 3.0)];
    let mut w = window(shapes.to_vec());
    let radii = |w: &Window| w.shapes().iter().map(|s| if let Shape::Circle { r, .. } = s { *r as u8 } else { 0 }).collect::<Vec<_>>();
    w.opened().select(vec![2]);
    w.press("Контур");
    w.press("Першим");
    assert_eq!((radii(&w), w.opened().selected.clone()), (vec![3, 1, 2], vec![0]));
    w.press("Пізніше");
    assert_eq!((radii(&w), w.opened().selected.clone()), (vec![1, 3, 2], vec![1]));
    w.press("Останнім");
    assert_eq!(radii(&w), [1, 2, 3]);
    w.press("Раніше");
    assert_eq!(radii(&w), [1, 3, 2]);
    // те саме клавішами
    w.key(CTRL, Key::Home);
    assert_eq!(radii(&w), [3, 1, 2]);
    w.key(CTRL, Key::PageDown);
    assert_eq!(radii(&w), [1, 3, 2]);
    w.key(CTRL, Key::End);
    assert_eq!(radii(&w), [1, 2, 3]);
    w.key(CTRL, Key::PageUp);
    assert_eq!((radii(&w), w.opened().selected.clone()), (vec![1, 3, 2], vec![1]));
    // уже перший — кроку скасування немає
    w.key(CTRL, Key::Home);
    let n = steps(&mut w);
    w.key(CTRL, Key::Home);
    assert_eq!(steps(&mut w), n);
}

#[test]
fn inner_contours_are_cut_first() {
    // далека деталь з отвором, ближча з отвором і гравіюванням, і сховане коло, якого порядок не стосується
    let mut w = window(vec![
        rect(150.0, 10.0, 40.0, 30.0),
        circle(170.0, 25.0, 5.0),
        rect(10.0, 10.0, 40.0, 30.0),
        circle(30.0, 25.0, 5.0),
        line((15.0, 15.0), (25.0, 15.0)),
        circle(500.0, 500.0, 9.0),
    ]);
    let mut doc = w.doc().clone();
    (doc.objects[4].layer, doc.objects[5].layer) = (1, 2);
    w.opened().insert(doc, vec![]);
    w.opened().show_layers(|i, _| i != 2);
    let before = w.shapes();
    w.app.tab = Tab::Cut;
    let old = steps(&mut w);
    w.press("Впорядкувати все");
    w.settle();
    assert_eq!(w.shapes(), [4, 3, 2, 1, 0, 5].map(|i| before[i].clone()), "{:?}", w.app.error);
    assert_eq!(w.doc().objects.iter().map(|o| o.layer).collect::<Vec<_>>(), [1, 0, 0, 0, 0, 2]);
    assert_eq!((steps(&mut w), w.opened().selected.len()), (old + 1, 0));
    let said = |w: &Window| w.app.cutting.report.as_ref().unwrap().1[0].0.clone();
    assert!(said(&w).starts_with("Холостий хід: було ") && said(&w).contains(", стало "), "{}", said(&w));
    // удруге міняти нічого
    w.press("Впорядкувати все");
    w.settle();
    assert!(said(&w).starts_with("Порядок уже такий") && steps(&mut w) == old + 1, "{}", said(&w));
    // лише вибране: одна деталь, решта на своїх місцях
    w.key(CTRL, Key::Z);
    assert_eq!(w.shapes(), before);
    w.opened().select(vec![0, 1]);
    w.press("Впорядкувати вибране");
    w.settle();
    assert_eq!(w.shapes(), [1, 0, 2, 3, 4, 5].map(|i| before[i].clone()));
    assert_eq!(w.opened().selected, [0, 1]);
    // сховане не чіпаємо
    w.key(CTRL, Key::Z);
    w.opened().select(vec![]);
    w.opened().show_layers(|i, _| i == 0);
    w.press("Впорядкувати все");
    w.settle();
    assert_eq!(w.shapes(), [3, 2, 1, 0, 4, 5].map(|i| before[i].clone()));
}

/// Рядки звіту вкладки «Відступ і різ».
fn told(w: &Window) -> Vec<(String, bool)> {
    w.app.cutting.report.as_ref().unwrap().1.clone()
}

#[test]
fn late_holes_are_told_but_not_moved() {
    // отвори на шарі без роботи: він останній у черзі
    let mut w = window(vec![rect(10.0, 10.0, 40.0, 30.0), circle(30.0, 25.0, 5.0), rect(60.0, 10.0, 40.0, 30.0), circle(80.0, 25.0, 5.0)]);
    let mut doc = w.doc().clone();
    let red = doc.layer("Отвори");
    doc.layers[red].color = [255, 0, 0];
    (doc.objects[1].layer, doc.objects[3].layer) = (red, red);
    w.opened().insert(doc, vec![]);
    let before = w.shapes();
    w.app.tab = Tab::Cut;
    w.press("Впорядкувати все");
    w.settle();
    assert_eq!(w.shapes()[..2], [before[0].clone(), before[2].clone()], "чергу вибрала людина");
    assert_eq!(told(&w)[1..], [("Контур раніше за отвори: 2 деталі. Змініть чергу".to_owned(), true)]);
    w.opened().show_layers(|i, _| i != red);
    w.press("Впорядкувати все");
    w.settle();
    assert_eq!(told(&w).len(), 1, "сховане не ріжеться");
}

#[test]
fn fill_skips_a_hidden_layer() {
    let mut w = window(vec![rect(20.0, 20.0, 40.0, 30.0)]);
    let old = w.doc().layers.iter().position(|l| l.color == crate::opened::ENGRAVE).unwrap();
    let layers = w.doc().layers.len();
    w.app.tab = Tab::Cut;
    w.opened().show_layers(|i, _| i != old);
    w.press("Залити вибране");
    w.settle();
    assert_eq!((w.doc().layers.len(), w.doc().objects.last().unwrap().layer), (layers + 1, layers));
    assert!(!w.opened().visible[old], "сховане лишилося схованим");
    // обидва сховані, один показали — на нього
    w.opened().show_layers(|i, _| i != layers);
    w.opened().select(vec![0]);
    w.press("Залити вибране");
    w.settle();
    assert_eq!((w.doc().layers.len(), w.doc().objects.last().unwrap().layer), (layers + 1, old));
}

#[test]
fn the_same_fill_is_not_added_twice() {
    let mut w = window(vec![rect(20.0, 20.0, 40.0, 30.0), rect(80.0, 20.0, 10.0, 10.0)]);
    w.app.tab = Tab::Cut;
    let fill = |w: &mut Window, sel: &[usize]| {
        w.opened().select(sel.to_vec());
        w.press("Залити вибране");
        w.settle();
        assert!(w.app.error.is_none(), "{:?}", w.app.error);
        w.doc().objects.len() - 2
    };
    assert_eq!(fill(&mut w, &[0]), 300);
    let n = steps(&mut w);
    assert_eq!(fill(&mut w, &[0]), 300);
    assert_eq!((steps(&mut w), told(&w)), (n, vec![("Уже залито".to_owned(), false)]));
    // друга фігура нова, перша — ні
    assert_eq!(fill(&mut w, &[0, 1]), 400);
    assert_eq!(told(&w), [("Заливка: 100 ліній".to_owned(), false), ("Уже були: 300 ліній".to_owned(), false)]);
    // інший кут — інші лінії
    w.fill("Кут, °", "90");
    assert_eq!(fill(&mut w, &[1]), 500);
}

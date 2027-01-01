//! Малювання й правка справжніми подіями миші та клавіатури, без вікна.
use crate::app::Cmd;
use crate::opened::{CUT, ENGRAVE, SCORE};
use crate::tabs::Tab;
use crate::testing::{CTRL, NONE, Window};
use crate::tools::Tool;
use eframe::egui::{self, Event, Key, vec2};
use rizak_core::{Bounds, Document, Pt, Shape, pt};
use std::f64::consts::PI;

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}
fn near_pt(a: Pt, b: (f64, f64)) {
    assert!(a.dist(pt(b.0, b.1)) < 1e-9, "{a:?} != {b:?}");
}
fn bounds(s: &Shape) -> [f64; 4] {
    let Bounds { min, max } = s.bounds().unwrap();
    [min.x, min.y, max.x, max.y]
}
fn near_box(s: &Shape, want: [f64; 4]) {
    bounds(s).into_iter().zip(want).for_each(|(a, b)| near(a, b));
}
fn only(w: &Window) -> Shape {
    let s = w.shapes();
    assert_eq!(s.len(), 1, "{s:?}");
    s[0].clone()
}
fn corners(s: &Shape) -> Vec<Pt> {
    let Shape::Path { v, .. } = s else { panic!("{s:?}") };
    v.iter().map(|v| v.p).collect()
}
/// Один відрізок від a до b на активному шарі.
fn with_line(a: (f64, f64), b: (f64, f64)) -> Window {
    let mut w = Window::new();
    w.opened().create(Shape::Line { a: pt(a.0, a.1), b: pt(b.0, b.1) });
    w
}
/// Прямокутник 20 × 10 з кутом (40, 40), вибраний.
fn with_rect() -> Window {
    let mut w = Window::new();
    w.opened().create(Shape::rect(pt(40.0, 40.0), pt(60.0, 50.0)).unwrap());
    w
}

#[test]
fn starts_with_blank_sheet() {
    let mut w = Window::new();
    let layers: Vec<_> = w.doc().layers.iter().map(|l| (l.name.clone(), l.color)).collect();
    assert_eq!(layers, [("Різ".to_owned(), CUT), ("Недоріз".to_owned(), SCORE), ("Гравіювання".to_owned(), ENGRAVE)]);
    assert!(w.doc().objects.is_empty() && !w.opened().dirty());
    w.opened().view = None;
    w.frame(vec![]);
    let v = w.opened().view.unwrap();
    assert!(v.center == pt(100.0, 100.0) && v.zoom > 1.0, "видно весь аркуш: {v:?}");
    w.home();
    w.key(NONE, Key::R);
    w.drag((10.0, 10.0), (30.0, 20.0));
    w.key(CTRL, Key::N);
    assert!(w.app.ask.is_some() && w.doc().objects.len() == 1, "спершу питаємо про незбережене");
    w.app.ask = None;
    let ctx = w.ctx.clone();
    w.app.go(&ctx, crate::app::Next::New);
    assert!(w.doc().objects.is_empty() && !w.opened().history.can_undo());
}

#[test]
fn every_tool_by_its_key() {
    for t in &crate::tools::TOOLS {
        let mut w = Window::tool(if t.tool == Tool::Select { Tool::Hand } else { Tool::Select });
        w.key(NONE, t.key);
        assert_eq!(w.app.tool, t.tool, "{}", t.tip);
        assert!(t.tip.contains(&format!("({})", t.key.name())), "{}", t.tip);
    }
}

/// Після кліку по кнопці клавіші далі належать полотну; усі символи підказок є у шрифті.
#[test]
fn buttons_do_not_steal_keys() {
    let mut w = Window::new();
    w.press("Відрізок (L)");
    assert_eq!(w.app.tool, Tool::Line);
    w.click(10.0, 10.0);
    w.hover(20.0, 10.0);
    w.text("5");
    w.enter();
    assert_eq!(only(&w), Shape::Line { a: pt(10.0, 10.0), b: pt(15.0, 10.0) });
    w.press("Коло (C)");
    w.key(NONE, Key::R);
    assert_eq!(w.app.tool, Tool::Rect);
    let text: String = crate::tools::TOOLS.iter().flat_map(|t| [t.tip, t.hint]).chain(["ØΔ°×|«»—"]).collect();
    let font = eframe::egui::FontId::proportional(14.0);
    assert!(text.chars().all(|c| w.ctx.fonts_mut(|f| f.has_glyph(&font, c))));
}

#[test]
fn line_by_clicks_and_by_drag() {
    let mut w = Window::tool(Tool::Line);
    w.click(10.0, 20.0);
    w.click(40.0, 60.0);
    assert_eq!(only(&w), Shape::Line { a: pt(10.0, 20.0), b: pt(40.0, 60.0) });
    assert_eq!((w.opened().selected.clone(), w.app.tool), (vec![0], Tool::Line), "вибрана, а інструмент лишився");
    w.drag((70.0, 20.0), (90.0, 30.0));
    assert_eq!(w.shapes()[1], Shape::Line { a: pt(70.0, 20.0), b: pt(90.0, 30.0) });
    w.click(10.0, 90.0);
    w.click(10.0, 90.0);
    assert_eq!(w.shapes().len(), 2, "нульової довжини не буває");
    w.key(NONE, Key::Escape);
    w.click(30.0, 90.0);
    assert_eq!(w.shapes().len(), 2, "Esc скасував початок");
}

#[test]
fn typed_length_and_angle() {
    let mut w = Window::tool(Tool::Line);
    w.click(10.0, 20.0);
    w.hover(30.0, 20.0);
    w.text("12,5");
    w.enter();
    w.click(10.0, 20.0);
    w.text("100 90");
    w.enter();
    let s = w.shapes();
    assert_eq!(s[0], Shape::Line { a: pt(10.0, 20.0), b: pt(22.5, 20.0) });
    assert_eq!(s[1], Shape::Line { a: pt(10.0, 20.0), b: pt(10.0, 120.0) });
    // хибне число нічого не створює й не ламає
    w.click(50.0, 50.0);
    w.text("1,2,3");
    w.enter();
    assert_eq!(w.shapes().len(), 2);
    (0..5).for_each(|_| w.key(NONE, Key::Backspace));
    w.text("7");
    w.enter();
    near(w.shapes()[2].length(), 7.0);
}

#[test]
fn polyline_ways_to_finish() {
    let points = [(10.0, 10.0), (40.0, 10.0), (40.0, 40.0)];
    let start = || {
        let mut w = Window::tool(Tool::Polyline);
        points.iter().for_each(|p| w.click(p.0, p.1));
        assert!(w.shapes().is_empty());
        w
    };
    let check = |w: &Window, n: usize, closed: bool| {
        let s = only(w);
        assert!(matches!(s, Shape::Path { closed: c, .. } if c == closed));
        assert_eq!(corners(&s), points[..n].iter().map(|p| pt(p.0, p.1)).collect::<Vec<_>>());
    };
    let mut w = start();
    w.enter();
    check(&w, 3, false);
    let mut w = start();
    w.click(10.5, 10.5);
    check(&w, 3, true);
    let mut w = start();
    w.key(NONE, Key::C);
    check(&w, 3, true);
    assert_eq!(w.app.tool, Tool::Polyline, "C замкнула, а не ввімкнула коло");
    w.key(NONE, Key::C);
    assert_eq!(w.app.tool, Tool::Circle);
    let mut w = start();
    w.key(NONE, Key::Backspace);
    w.enter();
    check(&w, 2, false);
    let mut w = start();
    w.key(CTRL, Key::Z);
    w.enter();
    check(&w, 2, false);
    let mut w = Window::tool(Tool::Polyline);
    w.click(10.0, 10.0);
    w.click(40.0, 10.0);
    w.double_click(40.0, 40.0);
    check(&w, 3, false);
    assert!(w.app.canvas.draft.points.is_empty(), "подвійний клік не починає нової");
    // вписана довжина в напрямку курсора
    let mut w = Window::tool(Tool::Polyline);
    w.click(0.0, 0.0);
    w.hover(20.0, 0.0);
    w.text("30");
    w.enter();
    w.hover(30.0, 20.0);
    w.text("15.5");
    w.enter();
    w.enter();
    assert_eq!(corners(&only(&w)), [pt(0.0, 0.0), pt(30.0, 0.0), pt(30.0, 15.5)]);
}

#[test]
fn rectangles() {
    let mut w = Window::tool(Tool::Rect);
    w.click(10.0, 10.0);
    w.click(50.0, 30.0);
    assert_eq!(only(&w), Shape::rect(pt(10.0, 10.0), pt(50.0, 30.0)).unwrap());
    w.shift = true;
    w.click(10.0, 40.0);
    w.click(30.0, 50.0);
    w.shift = false;
    near_box(&w.shapes()[1], [10.0, 40.0, 30.0, 60.0]);
    for text in ["100,50", "100 50", "100х50", "100;50"] {
        w.click(0.0, 0.0);
        w.text(text);
        w.enter();
        near_box(w.shapes().last().unwrap(), [0.0, 0.0, 100.0, 50.0]);
    }
    // ліворуч і вниз — куди дивиться курсор
    w.click(60.0, 60.0);
    w.hover(50.0, 50.0);
    w.text("10,5 20,5");
    w.enter();
    near_box(w.shapes().last().unwrap(), [49.5, 39.5, 60.0, 60.0]);
}

#[test]
fn rounded_rect_polygon_star_from_fields() {
    let mut w = Window::tool(Tool::Rounded);
    w.app.canvas.set.radius = 3.0;
    w.drag((10.0, 10.0), (50.0, 30.0));
    assert_eq!(only(&w), Shape::rounded_rect(pt(10.0, 10.0), pt(50.0, 30.0), 3.0).unwrap());
    let mut w = Window::tool(Tool::Polygon);
    w.app.canvas.set.corners = 8;
    w.click(50.0, 50.0);
    w.hover(50.0, 70.0);
    w.text("25");
    w.enter();
    let v = corners(&only(&w));
    assert!(v.len() == 8 && v.iter().all(|p| (p.dist(pt(50.0, 50.0)) - 25.0).abs() < 1e-9));
    near_pt(v[0], (50.0, 75.0));
    let mut w = Window::tool(Tool::Star);
    w.click(50.0, 50.0);
    w.click(50.0, 70.0);
    let v = corners(&only(&w));
    assert_eq!(v.len(), 10);
    near_pt(v[0], (50.0, 70.0));
    near(v[1].dist(pt(50.0, 50.0)), 8.0);
}

#[test]
fn circles_ellipse_arc() {
    let mut w = Window::tool(Tool::Circle);
    w.click(50.0, 50.0);
    w.click(53.0, 54.0);
    assert_eq!(only(&w), Shape::Circle { c: pt(50.0, 50.0), r: 5.0 });
    w.click(20.0, 20.0);
    w.hover(27.0, 26.0);
    w.text("12,7");
    w.enter();
    assert_eq!(w.shapes()[1], Shape::Circle { c: pt(20.0, 20.0), r: 12.7 }, "радіус точно вписаний");
    let mut w = Window::tool(Tool::Circle3);
    [(60.0, 50.0), (50.0, 60.0), (40.0, 50.0)].iter().for_each(|p| w.click(p.0, p.1));
    let Shape::Circle { c, r } = only(&w) else { panic!() };
    near_pt(c, (50.0, 50.0));
    near(r, 10.0);
    let mut w = Window::tool(Tool::Ellipse);
    w.drag((10.0, 10.0), (50.0, 30.0));
    assert_eq!(only(&w), Shape::ellipse(pt(30.0, 20.0), 20.0, 10.0, 0.0).unwrap());
    w.shift = true;
    w.drag((60.0, 10.0), (80.0, 20.0));
    assert_eq!(w.shapes()[1], Shape::Circle { c: pt(70.0, 20.0), r: 10.0 });
    let mut w = Window::tool(Tool::Arc);
    [(40.0, 50.0), (60.0, 50.0), (50.0, 60.0)].iter().for_each(|p| w.click(p.0, p.1));
    let Shape::Arc { c, r, start, sweep } = only(&w) else { panic!() };
    near_pt(c, (50.0, 50.0));
    near(r, 10.0);
    near(sweep, -PI);
    near(start.abs(), PI);
    w.click(0.0, 0.0);
    w.click(30.0, 0.0);
    w.hover(15.0, 5.0);
    w.text("25");
    w.enter();
    let Shape::Arc { c, r, .. } = w.shapes()[1] else { panic!() };
    near_pt(c, (15.0, -20.0));
    assert_eq!(r, 25.0);
}

#[test]
fn snapping() {
    // точки, яких немає в сітці: прилипання видно за дробовою частиною
    let mut w = with_line((10.3, 10.3), (30.3, 20.7));
    w.opened().create(Shape::Circle { c: pt(60.4, 60.4), r: 8.0 });
    w.key(NONE, Key::L);
    let aim = |x, y, w: &mut Window| {
        w.hover(x, y);
        w.app.cursor.unwrap()
    };
    near_pt(aim(11.0, 9.5, &mut w), (10.3, 10.3));
    near_pt(aim(20.0, 16.5, &mut w), (20.3, 15.5));
    near_pt(aim(61.0, 59.0, &mut w), (60.4, 60.4));
    near_pt(aim(40.2, 39.9, &mut w), (40.0, 40.0));
    w.app.canvas.set.step = 2.5;
    near_pt(aim(42.0, 38.0, &mut w), (42.5, 37.5));
    w.key(NONE, Key::F3);
    let p = aim(42.0, 38.0, &mut w);
    assert!(p.dist(pt(42.0, 38.0)) < 0.01 && !w.app.canvas.set.snaps, "вимкнені прив'язки: {p:?}");
    // Shift — кут кратний 15°
    let mut w = Window::tool(Tool::Line);
    w.click(10.0, 10.0);
    w.shift = true;
    w.click(50.0, 13.0);
    assert_eq!(only(&w), Shape::Line { a: pt(10.0, 10.0), b: pt(50.0, 10.0) });
    w.shift = false;
    w.click(10.0, 50.0);
    w.shift = true;
    w.click(30.0, 63.0);
    let Shape::Line { a, b } = w.shapes()[1] else { panic!() };
    near((b - a).angle().to_degrees(), 30.0);
    // лінійка прилипає так само
    let mut w = with_line((10.3, 10.3), (30.3, 20.7));
    w.key(NONE, Key::M);
    w.click(10.0, 10.0);
    w.click(30.0, 21.0);
    assert_eq!(w.app.canvas.ruler, Some((pt(10.3, 10.3), Some(pt(30.3, 20.7)))));
}

#[test]
fn active_layer_gets_shapes() {
    let mut w = Window::tool(Tool::Line);
    w.opened().active = 1;
    w.opened().show_layers(|_, _| false);
    w.drag((10.0, 10.0), (20.0, 10.0));
    assert!(w.doc().objects[0].layer == 1 && w.opened().visible == [false, true, false], "нове на схованому шарі не зникає");
}

#[test]
fn layers_tab() {
    let mut w = with_rect();
    w.press("Додати");
    assert_eq!((w.doc().layers.len(), w.opened().active, w.opened().selected.len()), (4, 3, 1), "вибране лишилося вибраним");
    w.fill("Назва шару", "Згин");
    assert_eq!(w.doc().layers[3].name, "Згин");
    w.fill("Назва шару", "Різ");
    assert_eq!(w.doc().layers[3].name, "Згин", "зайнята назва");
    w.opened().color_layer(3, [1, 2, 3]);
    w.opened().show_layers(|i, _| i != 3);
    w.opened().active = 1;
    w.press("Видалити");
    assert_eq!(w.doc().layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Різ", "Гравіювання", "Згин"]);
    assert_eq!(w.opened().visible, [true, true, false], "видимість пересунулася разом із шарами");
    w.opened().active = 0;
    w.opened().remove_layer(0);
    assert_eq!(w.doc().layers.len(), 3, "шар з об'єктами не видаляємо");
    w.key(CTRL, Key::Z);
    assert_eq!((w.doc().layers.len(), w.opened().visible.clone()), (4, vec![true, true, true, false]));
    (0..3).for_each(|_| w.key(CTRL, Key::Z));
    assert_eq!(w.doc().layers.len(), 3);
}

#[test]
fn drag_moves_in_one_step_and_undo_is_exact() {
    let mut w = with_rect();
    let before = w.opened().doc().clone();
    w.key(NONE, Key::V);
    // за сторону; проміжні кадри документа не чіпають
    let (a, b) = (w.at(pt(43.0, 40.0)), w.at(pt(50.0, 45.0)));
    w.hold(a, b);
    assert!(std::sync::Arc::ptr_eq(&before, w.opened().doc()), "поки тягнемо — лише попередній вигляд");
    w.button(b, false);
    near_box(&only(&w), [47.0, 45.0, 67.0, 55.0]);
    assert_eq!(w.opened().selected, [0]);
    w.key(CTRL, Key::Z);
    assert_eq!(**w.opened().doc(), *before);
    assert!(w.opened().history.can_undo(), "лишилося створення фігури");
    // Esc посеред руху нічого не змінює
    w.opened().select(vec![0]);
    w.hold(a, b);
    w.key(NONE, Key::Escape);
    w.button(b, false);
    assert_eq!(**w.opened().doc(), *before);
    // рух туди й назад не створює кроку
    let steps = w.opened().history.can_redo();
    w.opened().select(vec![0]);
    w.hold(a, b);
    w.frame(vec![Event::PointerMoved(a)]);
    w.button(a, false);
    assert_eq!((w.opened().history.can_redo(), w.doc()), (steps, &*before));
}

#[test]
fn moving_snaps_by_grabbed_point() {
    let mut w = with_rect();
    w.opened().create(Shape::Line { a: pt(80.3, 70.7), b: pt(95.0, 90.0) });
    w.key(NONE, Key::V);
    w.key(NONE, Key::Escape);
    // невибраний об'єкт береться одразу, кут прямокутника сідає на кінець відрізка
    w.drag((60.0, 50.0), (80.0, 71.0));
    near_box(&w.shapes()[0], [60.3, 60.7, 80.3, 70.7]);
    assert_eq!(w.opened().selected, [0]);
    w.key(CTRL, Key::Z);
    w.opened().select(vec![0]);
    w.shift = true;
    w.drag((45.0, 45.0), (60.0, 46.0));
    near_box(&w.shapes()[0], [40.0, 40.0, 60.0, 50.0]); // Shift усередині — рамка, а не рух
    w.shift = false;
    w.opened().select(vec![0]);
    let (a, b) = (w.at(pt(43.0, 40.0)), w.at(pt(60.0, 41.0)));
    w.hold(a, b);
    w.shift = true;
    w.frame(vec![]);
    w.button(b, false);
    w.shift = false;
    near_box(&w.shapes()[0], [57.0, 40.0, 77.0, 50.0]);
}

/// Точка ручки: рамка на 9 точок більша за габарит.
fn grip(w: &Window, x: f32, y: f32, at: (f64, f64)) -> eframe::egui::Pos2 {
    w.at(pt(at.0, at.1)) + vec2(x, -y) * 9.0
}

#[test]
fn handles_scale_and_turn() {
    let mut w = with_rect();
    w.key(NONE, Key::V);
    let a = grip(&w, 1.0, 1.0, (60.0, 50.0));
    w.drag_at(a, a + vec2(40.0, -20.0));
    near_box(&only(&w), [40.0, 40.0, 70.0, 55.0]);
    w.key(CTRL, Key::Z);
    // Shift — пропорційно, протилежний кут на місці
    w.opened().select(vec![0]);
    w.shift = true;
    let a = grip(&w, -1.0, -1.0, (40.0, 40.0));
    w.drag_at(a, a + vec2(-80.0, 0.0));
    near_box(&only(&w), [20.0, 30.0, 60.0, 50.0]);
    w.shift = false;
    w.key(CTRL, Key::Z);
    w.opened().select(vec![0]);
    let a = grip(&w, 1.0, 0.0, (60.0, 45.0));
    w.drag_at(a, a + vec2(20.0, 50.0));
    near_box(&only(&w), [40.0, 40.0, 65.0, 50.0]);
    w.key(CTRL, Key::Z);
    // поворот: ручка над серединою, 90° за годинниковою
    w.opened().select(vec![0]);
    let top = grip(&w, 0.0, 1.0, (50.0, 50.0)) - vec2(0.0, 24.0);
    let c = w.at(pt(50.0, 45.0));
    w.shift = true;
    w.drag_at(top, c + vec2(100.0, 7.0));
    w.shift = false;
    near_box(&only(&w), [45.0, 35.0, 55.0, 55.0]);
    w.key(CTRL, Key::Z);
    near_box(&only(&w), [40.0, 40.0, 60.0, 50.0]);
    // клік по ручці не знімає вибору
    w.opened().select(vec![0]);
    w.click_at(top);
    assert_eq!(w.opened().selected, [0]);
    // плаский відрізок ручками не псується
    let mut w = with_line((40.0, 40.0), (60.0, 40.0));
    w.key(NONE, Key::V);
    let a = grip(&w, 1.0, 1.0, (60.0, 40.0));
    w.drag_at(a, a + vec2(40.0, -40.0));
    assert_eq!(only(&w), Shape::Line { a: pt(40.0, 40.0), b: pt(70.0, 40.0) });
}

#[test]
fn keyboard_editing() {
    let mut w = with_rect();
    w.key(NONE, Key::ArrowRight);
    w.key(NONE, Key::ArrowUp);
    near_box(&only(&w), [41.0, 41.0, 61.0, 51.0]);
    w.shift = true;
    w.key(eframe::egui::Modifiers::SHIFT, Key::ArrowLeft);
    w.shift = false;
    near_box(&only(&w), [31.0, 41.0, 51.0, 51.0]);
    w.app.canvas.set.step = 0.5;
    w.key(NONE, Key::ArrowDown);
    near_box(&only(&w), [31.0, 40.5, 51.0, 50.5]);
    w.app.canvas.set.step = 1.0;
    w.key(CTRL, Key::D);
    assert_eq!(w.opened().selected, [1]);
    near_box(&w.shapes()[1], [41.0, 30.5, 61.0, 40.5]);
    w.key(NONE, Key::Delete);
    assert_eq!(w.shapes().len(), 1);
    w.opened().select(vec![0]);
    w.frame(vec![Event::Copy]);
    w.frame(vec![Event::Paste("щось".into())]);
    w.frame(vec![Event::Paste("щось".into())]);
    near_box(&w.shapes()[1], [41.0, 30.5, 61.0, 40.5]);
    near_box(&w.shapes()[2], [51.0, 20.5, 71.0, 30.5]);
    w.frame(vec![Event::Cut]);
    assert_eq!(w.shapes().len(), 2);
    // в інше креслення, де такого шару немає
    w.app.opened = Some(crate::opened::tests::opened());
    w.frame(vec![Event::Paste("щось".into())]);
    assert_eq!((w.doc().layers.len(), w.doc().layers[2].name.as_str(), w.doc().objects[3].layer), (3, "Різ", 2));
}

#[test]
fn exact_fields() {
    let mut w = with_rect();
    w.app.props.anchor = (rizak_core::Anchor::Min, rizak_core::Anchor::Min);
    w.fill("X", "12,5");
    near_box(&only(&w), [12.5, 40.0, 32.5, 50.0]);
    w.fill("Y", "-3.25");
    near_box(&only(&w), [12.5, -3.25, 32.5, 6.75]);
    w.fill("Ш", "40");
    near_box(&only(&w), [12.5, -3.25, 52.5, 16.75]);
    w.app.props.keep = false;
    w.fill("В", "10");
    near_box(&only(&w), [12.5, -3.25, 52.5, 6.75]);
    let before = only(&w);
    for bad in ["абв", "0", "-5", "1e400"] {
        w.fill("Ш", bad);
        assert_eq!(only(&w), before, "{bad}");
        w.app.error = None;
    }
    // порожнє поле
    w.press("Ш");
    w.key(NONE, Key::Backspace);
    w.enter();
    assert_eq!(only(&w), before);
    assert!(w.app.error.is_none());
    // Esc у полі — передумали, вибір лишається
    w.press("X");
    w.text("99");
    w.key(NONE, Key::Escape);
    assert_eq!((only(&w), w.opened().selected.len()), (before, 1));
    w.fill("Поворот, °", "90");
    near_box(&only(&w), [2.5, -3.25, 12.5, 36.75]);
    w.press("Повернути на 90° праворуч");
    near_box(&only(&w), [2.5, -13.25, 42.5, -3.25]);
    // клік деінде теж застосовує
    w.press("X");
    w.text("0");
    w.press("Зберігати пропорції");
    near(bounds(&only(&w))[0], 0.0);
}

#[test]
fn own_parameters_of_circle_and_line() {
    let mut w = Window::new();
    w.opened().create(Shape::circle(pt(10.0, 20.0), 5.0).unwrap());
    w.fill("Діаметр", "12,7");
    assert_eq!(only(&w), Shape::Circle { c: pt(10.0, 20.0), r: 6.35 });
    w.fill("Діаметр", "0");
    assert_eq!(only(&w), Shape::Circle { c: pt(10.0, 20.0), r: 6.35 });
    w.app.error = None;
    let mut w = with_line((10.0, 10.0), (13.0, 14.0));
    w.fill("Довжина", "10");
    assert_eq!(only(&w), Shape::Line { a: pt(10.0, 10.0), b: pt(16.0, 18.0) });
    w.fill("Кут, °", "90");
    assert_eq!(only(&w), Shape::Line { a: pt(10.0, 10.0), b: pt(10.0, 20.0) });
}

#[test]
fn align_distribute_join_explode_layer() {
    let mut w = Window::new();
    for (x, y) in [(0.0, 0.0), (15.0, 7.0), (60.0, 30.0)] {
        w.opened().create(Shape::rect(pt(x, y), pt(x + 10.0, y + 10.0)).unwrap());
    }
    w.opened().select(vec![0, 1, 2]);
    w.press("Вирівняти нижні краї");
    w.press("Однакові проміжки по горизонталі");
    let s = w.shapes();
    near_box(&s[0], [0.0, 0.0, 10.0, 10.0]);
    near_box(&s[1], [30.0, 0.0, 40.0, 10.0]);
    near_box(&s[2], [60.0, 0.0, 70.0, 10.0]);
    // отвір посеред пластини: одна деталь — рухаємо її частини
    let mut w = with_rect();
    w.opened().create(Shape::circle(pt(43.0, 43.0), 2.0).unwrap());
    w.opened().select(vec![0, 1]);
    w.press("Вирівняти центри по вертикальній лінії");
    w.press("Вирівняти центри по горизонтальній лінії");
    assert_eq!(w.shapes()[1], Shape::Circle { c: pt(50.0, 45.0), r: 2.0 });
    // дві деталі з отворами вирівнюються цілими
    w.opened().select(vec![0, 1]);
    w.key(CTRL, Key::D);
    w.app.run(&w.ctx.clone(), Cmd::All);
    w.press("Вирівняти ліві краї");
    let s = w.shapes();
    near_box(&s[2], [40.0, 30.0, 60.0, 40.0]);
    assert_eq!(s[3], Shape::Circle { c: pt(50.0, 35.0), r: 2.0 });
    let mut w = with_rect();
    w.press("Розбити на відрізки");
    assert_eq!((w.shapes().len(), w.opened().selected.len()), (4, 4));
    w.press("З'єднати в контур");
    assert!(matches!(only(&w), Shape::Path { closed: true, ref v } if v.len() == 4));
    let mut w = with_line((0.0, 0.0), (10.0, 0.0));
    w.opened().create(Shape::Line { a: pt(50.0, 50.0), b: pt(60.0, 50.0) });
    w.opened().select(vec![0, 1]);
    w.press("З'єднати в контур");
    assert!(w.app.error.as_ref().is_some_and(|e| e.contains("не сходяться")));
}

#[test]
fn results_go_stale_after_drawing() {
    let mut w = with_rect();
    w.app.tab = Tab::Check;
    w.settle();
    assert!(w.opened().check.is_some());
    w.key(NONE, Key::ArrowUp);
    assert!(w.opened().check.is_none() || !w.opened().needs_check(0.1), "старих результатів немає");
    w.settle();
    assert!(w.opened().check.as_ref().is_some_and(|c| c.problems.is_empty()));
}

/// Усе намальоване переживає запис у DXF.
#[test]
fn drawn_shapes_survive_dxf() {
    let mut w = Window::new();
    let clicks: [(Key, &[(f64, f64)]); 9] = [
        (Key::L, &[(0.0, 0.0), (10.0, 0.0)]),
        (Key::R, &[(20.0, 0.0), (30.0, 10.0)]),
        (Key::U, &[(40.0, 0.0), (60.0, 15.0)]),
        (Key::C, &[(10.0, 30.0), (15.0, 30.0)]),
        (Key::O, &[(30.0, 30.0), (35.0, 35.0), (40.0, 30.0)]),
        (Key::E, &[(50.0, 25.0), (70.0, 35.0)]),
        (Key::A, &[(0.0, 50.0), (20.0, 50.0), (10.0, 55.0)]),
        (Key::G, &[(40.0, 60.0), (48.0, 60.0)]),
        (Key::S, &[(70.0, 60.0), (70.0, 70.0)]),
    ];
    for (key, points) in clicks {
        w.key(NONE, key);
        points.iter().for_each(|p| w.click(p.0, p.1));
    }
    let doc = w.opened().to_write();
    assert_eq!(doc.objects.len(), 9);
    let written = rizak_formats::Format::Dxf.write(&doc).unwrap();
    assert!(written.notes.is_empty(), "{:?}", written.notes);
    let back: Document = rizak_formats::Format::Dxf.read(written.bytes).unwrap().into_mm(rizak_formats::Units::Mm).0;
    assert_eq!(back.objects.len(), 9);
    for (a, b) in doc.objects.iter().zip(&back.objects) {
        let (a, b) = (bounds(&a.shape), bounds(&b.shape));
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6), "{a:?} {b:?}");
    }
    let layers: Vec<_> = back.layers.iter().filter(|l| l.name != "0").map(|l| (l.name.as_str(), l.color)).collect();
    assert_eq!(layers, [("Різ", CUT), ("Недоріз", SCORE), ("Гравіювання", ENGRAVE)]);
}

/// Рух тисяч об'єктів: сітка вибраного не перебудовується, а документ міняється один раз.
#[test]
fn big_selection_moves_without_rebuilding() {
    let mut w = Window::new();
    let mut doc = w.doc().clone();
    doc.objects =
        (0..100_000).map(|i| rizak_core::Object { layer: 0, shape: Shape::Circle { c: pt((i % 400) as f64 * 0.25, (i / 400) as f64 * 0.4), r: 0.1 }, groups: vec![] }).collect();
    w.opened().insert(doc, (0..100_000).collect());
    w.key(NONE, Key::V);
    let (a, b) = (w.at(pt(20.0, 20.0)), w.at(pt(27.0, 25.0)));
    w.hold(a, b);
    let version = w.opened().marked_version();
    let start = std::time::Instant::now();
    for i in 0..20 {
        w.frame(vec![Event::PointerMoved(b + vec2(i as f32, 0.0))]);
    }
    println!("кадр руху 100 тис. об'єктів (без оптимізації): {:.1} мс", start.elapsed().as_secs_f64() * 50.0);
    assert_eq!(w.opened().marked_version(), version);
    w.frame(vec![Event::PointerMoved(b)]);
    w.button(b, false);
    let Shape::Circle { c, .. } = w.doc().objects[0].shape else { panic!() };
    near_pt(c, (7.0, 5.0));
}

#[test]
fn desk_size_from_fields_and_presets() {
    let mut w = Window::new();
    let desk = |w: &Window| (w.app.canvas.set.desk.width, w.app.canvas.set.desk.height);
    assert_eq!(desk(&w), (200.0, 200.0));
    w.fill("Ширина поля", "420,5");
    w.fill("Висота поля", "150.25");
    assert_eq!(desk(&w), (420.5, 150.25));
    for bad in ["абв", "0", "-20", "1e9", "1,2,3"] {
        w.fill("Ширина поля", bad);
        assert!(desk(&w) == (420.5, 150.25) && w.app.error.is_none(), "{bad}");
    }
    let v = w.opened().view.unwrap();
    assert_eq!(v.center, pt(210.25, 75.125), "нове поле видно цілим");
    w.press("Розміри");
    w.press("A4: 210 × 297 мм");
    assert_eq!(desk(&w), (210.0, 297.0));
    assert!(w.doc().objects.is_empty() && !w.opened().dirty(), "поле — не частина креслення");
    // фігури на полі — разом із ним, далекі — без нього
    w.opened().create(Shape::circle(pt(10.0, 10.0), 5.0).unwrap());
    w.key(NONE, Key::F);
    assert_eq!(w.opened().view.unwrap().center, pt(105.0, 148.5));
    w.press("Поле");
    w.key(NONE, Key::F);
    assert!(!w.app.canvas.set.desk.show && w.opened().view.unwrap().center == pt(10.0, 10.0));
}

#[test]
fn desk_snaps_and_counts_what_is_outside() {
    let mut w = Window::tool(Tool::Line);
    w.app.canvas.set.desk = crate::desk::Desk { width: 90.3, height: 80.7, show: true };
    let aim = |x, y, w: &mut Window| {
        w.hover(x, y);
        w.app.cursor.unwrap()
    };
    near_pt(aim(89.5, 81.5, &mut w), (90.3, 80.7));
    near_pt(aim(89.5, 40.2, &mut w), (90.3, 40.0));
    near_pt(aim(30.2, 81.0, &mut w), (30.0, 80.7));
    w.app.canvas.set.desk.show = false;
    near_pt(aim(89.5, 40.2, &mut w), (90.0, 40.0));
    w.app.canvas.set.desk.show = true;
    w.click(0.0, 10.0);
    w.click(90.3, 10.0);
    let desk = w.app.canvas.set.desk;
    assert!(w.opened().outside(&desk).is_empty(), "по краю — ще на полі");
    w.click(80.0, 20.0);
    w.click(100.0, 20.0);
    assert_eq!(w.opened().outside(&desk), [1]);
    // по одному габариту видно, що ціле креслення ширше за поле
    assert!(w.opened().to_desk(&desk).is_none());
    // ні в перевірці, ні в поділі поля немає
    w.app.tab = Tab::Check;
    w.settle();
    assert!(w.opened().check.as_ref().unwrap().problems.iter().all(|p| p.objects.iter().all(|i| *i < 2)));
    let dxf = rizak_formats::Format::Dxf.write(&w.opened().to_write()).unwrap().bytes;
    assert_eq!(rizak_formats::Format::Dxf.read(dxf).unwrap().doc.objects.len(), 2);
}

#[test]
fn drawing_is_put_on_the_desk() {
    let mut w = Window::tool(Tool::Line);
    w.app.canvas.set.desk = crate::desk::Desk { width: 60.0, height: 40.0, show: true };
    w.click(30.0, 20.0);
    w.click(80.0, 50.0);
    w.opened().add_layer();
    w.click(20.0, 10.0);
    w.click(30.0, 10.0);
    w.opened().show_layers(|i, _| i == 0);
    w.opened().select(vec![0]);
    let min = |w: &mut Window, i: usize| w.opened().scene.bounds[i].unwrap().min;
    w.press("Поставити на поле");
    let (a, b) = (min(&mut w, 0), min(&mut w, 1));
    near_pt(a, (0.0, 0.0));
    near_pt(b, (-10.0, -10.0)); // схований шар їде разом
    assert_eq!(w.opened().selected, [0]);
    assert!(w.find("Поставити на поле").is_none(), "усе на полі — кнопки немає");
    w.opened().undo();
    let back = min(&mut w, 0);
    near_pt(back, (30.0, 20.0));
    // завелике зсувом не вмістити
    w.app.canvas.set.desk.width = 40.0;
    w.press("Поставити на поле");
    let same = min(&mut w, 0);
    near_pt(same, (30.0, 20.0));
}

#[test]
fn grid_stays_on_the_desk() {
    let mut w = Window::new();
    w.app.canvas.set.desk = crate::desk::Desk { width: 60.0, height: 40.0, show: true };
    let ends = |w: &mut Window| -> Vec<egui::Pos2> {
        let shapes = w.frame(vec![]).shapes;
        let grid = crate::theme::palette(w.ctx.global_style().visuals.dark_mode).grid;
        shapes.iter().filter_map(|s| if let egui::Shape::LineSegment { points, stroke } = &s.shape { grid.contains(&stroke.color).then_some(*points) } else { None }).flatten().collect()
    };
    let field = egui::Rect::from_two_pos(w.at(pt(0.0, 0.0)), w.at(pt(60.0, 40.0))).expand(0.6);
    let inside = ends(&mut w);
    assert!(inside.len() > 20 && inside.iter().all(|p| field.contains(*p)), "сітка лише на полі");
    // поле поза екраном — сітки немає зовсім
    w.opened().view = Some(crate::scene::View { center: pt(5000.0, 5000.0), zoom: 4.0 });
    assert!(ends(&mut w).is_empty());
    w.home();
    w.app.canvas.set.desk.show = false;
    assert!(ends(&mut w).iter().any(|p| !field.contains(*p)), "без поля сітка всюди");
}

/// Два вікна Rizak пишуть в один файл налаштувань: кожне додає своє й не затирає чужого.
#[test]
fn two_windows_share_the_settings_file() {
    let file = std::env::temp_dir().join(format!("rizak-two-{}.txt", std::process::id()));
    let start = || crate::app::App::new(&eframe::egui::Context::default(), None).remember(Some(file.clone()));
    let (mut a, mut b) = (start(), start());
    a.take_key(Ok(crate::export::RdKey(0x5a)));
    b.set_desk(crate::desk::Desk { width: 300.0, ..Default::default() });
    // друге вікно, записуючи своє, побачило чужу зміну й узяло її до себе
    assert_eq!((b.rd_key, b.error.take()), (crate::export::RdKey(0x5a), None));
    a.take_key(Ok(crate::export::RdKey(0x11)));
    let c = start();
    std::fs::remove_file(&file).unwrap();
    assert_eq!((c.rd_key, c.canvas.set.desk.width, a.canvas.set.desk.width), (crate::export::RdKey(0x11), 300.0, 300.0));
}

#[test]
fn desk_is_remembered() {
    let dir = std::env::temp_dir().join(format!("rizak-desk-{}", std::process::id()));
    let file = dir.join("вкладена").join("settings.txt");
    let start = |file: &std::path::Path| {
        let mut w = Window::new();
        w.app = crate::app::App::new(&w.ctx, None).remember(Some(file.to_owned()));
        w.frame(vec![]);
        w
    };
    assert!(Window::new().app.settings.path().is_none(), "решта тестів справжніх налаштувань не чіпає");
    let mut w = start(&file);
    assert!(w.app.canvas.set.desk == Default::default() && !file.exists());
    w.fill("Висота поля", "123,4");
    w.press("Поле");
    let mut again = start(&file);
    assert_eq!(again.app.canvas.set.desk, crate::desk::Desk { width: 200.0, height: 123.4, show: false });
    assert_eq!(again.opened().view.unwrap().center, pt(100.0, 61.7));
    // зіпсований файл: типові значення, а людина знає про це й має копію
    std::fs::write(&file, [0xff, 0x00, b'=', 0xfe]).unwrap();
    assert!(start(&file).app.canvas.set.desk == Default::default() && start(&file).app.error.is_some());
    assert_eq!(std::fs::read(file.with_extension("txt.bak")).unwrap(), [0xff, 0x00, b'=', 0xfe]);
    let _ = std::fs::remove_dir_all(&dir);
    // файл недоступний: людина знає про це одразу, розмір діє, але нічого не пишеться
    std::fs::create_dir_all(&file).unwrap(); // тека на місці файла не читається на жодній системі
    let mut w = start(&file);
    assert!(w.app.error.take().is_some_and(|e| e.contains("не запам'ятаються")));
    w.fill("Ширина поля", "50");
    assert!(w.app.canvas.set.desk.width == 50.0 && w.app.error.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

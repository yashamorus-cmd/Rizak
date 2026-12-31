//! Вузли, ніж і обрізка справжніми подіями миші та клавіатури, без вікна.
use crate::testing::{CTRL, NONE, Window};
use crate::tools::Tool;
use eframe::egui::Key;
use rizak_core::{CurveNode, Pt, Shape, group, pt};

fn with(tool: Tool, shapes: Vec<Shape>) -> Window {
    let mut w = Window::tool(tool);
    shapes.into_iter().for_each(|s| w.opened().create(s));
    w.frame(vec![]);
    w
}
/// Прямокутник 20 × 10 з кутом (40, 40).
fn rect() -> Shape {
    Shape::rect(pt(40.0, 40.0), pt(60.0, 50.0)).unwrap()
}
fn line(a: (f64, f64), b: (f64, f64)) -> Shape {
    Shape::Line { a: pt(a.0, a.1), b: pt(b.0, b.1) }
}
fn verts(s: &Shape) -> Vec<Pt> {
    let Shape::Path { v, .. } = s else { panic!("{s:?}") };
    v.iter().map(|v| v.p).collect()
}
fn has(s: &Shape, x: f64, y: f64) -> bool {
    verts(s).iter().any(|p| p.dist(pt(x, y)) < 1e-9)
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

#[test]
fn drag_vertex_and_undo() {
    let mut w = with(Tool::Node, vec![rect()]);
    w.drag((60.0, 50.0), (70.0, 58.0));
    let s = w.shapes().remove(0);
    assert!(has(&s, 70.0, 58.0) && !has(&s, 60.0, 50.0) && has(&s, 40.0, 40.0), "{s:?}");
    assert_eq!(w.app.canvas.nodes.ids.len(), 1, "вузол лишився вибраним");
    w.key(NONE, Key::ArrowLeft);
    assert!(has(&w.shapes()[0], 69.0, 58.0), "стрілка рухає вузол, а не об'єкт");
    w.key(CTRL, Key::Z);
    w.key(CTRL, Key::Z);
    assert_eq!(w.shapes(), [rect()]);
    assert!(w.app.canvas.nodes.ids.is_empty(), "після скасування вузли вже інші");
    assert_eq!(w.opened().selected, [0], "а сам об'єкт лишається вибраним");
}

#[test]
fn drag_is_cancelled_by_escape() {
    let mut w = with(Tool::Node, vec![rect()]);
    let (a, b) = (w.at(pt(60.0, 50.0)), w.at(pt(70.0, 58.0)));
    w.hold(a, b);
    assert!(w.app.canvas.nodes.preview.is_some());
    w.key(NONE, Key::Escape);
    w.button(b, false);
    assert_eq!(w.shapes(), [rect()]);
    assert!(w.app.canvas.nodes.preview.is_none());
}

#[test]
fn middle_bends_side_into_arc() {
    let mut w = with(Tool::Node, vec![rect()]);
    w.drag((50.0, 50.0), (50.0, 60.0));
    let s = w.shapes().remove(0);
    // над стороною 20 мм стало півколо радіуса 10
    close(s.length(), 40.0 + std::f64::consts::PI * 10.0);
    close(s.bounds().unwrap().max.y, 60.0);
    let mut w = with(Tool::Node, vec![line((20.0, 20.0), (40.0, 20.0))]);
    w.drag((40.0, 20.0), (40.0, 30.0));
    assert_eq!(w.shapes(), [line((20.0, 20.0), (40.0, 30.0))]);
}

#[test]
fn several_vertices_move_together() {
    let mut w = with(Tool::Node, vec![rect()]);
    w.click(60.0, 40.0);
    w.shift = true;
    w.click(60.0, 50.0);
    w.shift = false;
    assert_eq!(w.app.canvas.nodes.ids.len(), 2);
    w.drag((60.0, 50.0), (75.0, 50.0));
    assert_eq!(w.shapes(), [Shape::rect(pt(40.0, 40.0), pt(75.0, 50.0)).unwrap()]);
    // те саме рамкою
    let mut w = with(Tool::Node, vec![rect()]);
    w.drag((55.0, 35.0), (65.0, 55.0));
    assert_eq!(w.app.canvas.nodes.ids.len(), 2, "рамка бере вершини, а не середини");
}

#[test]
fn insert_and_delete() {
    let mut w = with(Tool::Node, vec![rect()]);
    w.double_click(45.0, 50.0);
    let s = w.shapes().remove(0);
    assert!(verts(&s).len() == 5 && has(&s, 45.0, 50.0), "{s:?}");
    close(s.length(), 60.0);
    w.key(NONE, Key::Delete);
    assert_eq!(verts(&w.shapes()[0]).len(), 4, "новий вузол одразу вибраний");
    w.click(60.0, 50.0);
    w.key(NONE, Key::Delete);
    assert!(verts(&w.shapes()[0]).len() == 3 && !has(&w.shapes()[0], 60.0, 50.0));
    // без вибраних вузлів Delete, як завжди, видаляє об'єкт
    w.key(NONE, Key::Delete);
    assert!(w.shapes().is_empty());
}

#[test]
fn double_click_on_middle_adds_node_there() {
    let mut w = with(Tool::Node, vec![rect()]);
    w.double_click(50.0, 50.0);
    assert!(verts(&w.shapes()[0]).len() == 5 && has(&w.shapes()[0], 50.0, 50.0));
}

#[test]
fn deleting_every_vertex_removes_object() {
    let mut w = with(Tool::Node, vec![rect(), line((10.0, 10.0), (20.0, 10.0))]);
    w.click(45.0, 40.0);
    w.drag((35.0, 35.0), (65.0, 55.0));
    assert_eq!(w.app.canvas.nodes.ids.len(), 4);
    w.key(NONE, Key::Delete);
    assert_eq!(w.shapes(), [line((10.0, 10.0), (20.0, 10.0))]);
}

#[test]
fn break_close_and_start() {
    let mut w = with(Tool::Node, vec![rect()]);
    w.key(NONE, Key::B);
    assert!(w.app.error.take().is_some(), "нічого не вибрано — кажемо про це");
    w.click(60.0, 50.0);
    w.key(NONE, Key::B);
    let s = w.shapes().remove(0);
    assert!(!s.is_closed() && s.ends().unwrap().0.dist(pt(60.0, 50.0)) < 1e-9);
    close(s.length(), 60.0);
    let act = |w: &mut Window, a| {
        let ctx = w.ctx.clone();
        w.app.run(&ctx, crate::app::Cmd::Node(a));
    };
    act(&mut w, crate::tools::NodeAct::Close);
    assert!(w.shapes()[0].is_closed() && verts(&w.shapes()[0]).len() == 4);
    w.click(40.0, 50.0);
    act(&mut w, crate::tools::NodeAct::Start);
    assert_eq!(verts(&w.shapes()[0])[0], pt(40.0, 50.0));
}

#[test]
fn fillet_buttons() {
    let mut w = with(Tool::Node, vec![rect()]);
    w.app.canvas.set.radius = 2.0;
    w.drag((35.0, 35.0), (65.0, 55.0));
    w.press("Скруглити");
    let s = w.shapes().remove(0);
    close(s.length(), 60.0 - 16.0 + std::f64::consts::PI * 4.0);
    assert!(w.app.error.is_none());
    w.key(CTRL, Key::Z);
    assert_eq!(w.shapes(), [rect()], "усі кути — один крок");
    w.click(60.0, 50.0);
    w.press("Фаска");
    assert!(has(&w.shapes()[0], 58.0, 50.0) && has(&w.shapes()[0], 60.0, 48.0));
    w.key(CTRL, Key::Z);
    w.app.canvas.set.radius = 50.0;
    w.click(60.0, 50.0);
    w.press("Скруглити");
    assert!(w.app.error.is_some() && w.shapes() == [rect()]);
}

#[test]
fn curve_handles() {
    let nodes = [CurveNode::smooth(pt(20.0, 20.0), pt(25.0, 35.0)), CurveNode::smooth(pt(60.0, 20.0), pt(65.0, 5.0))];
    let mut w = with(Tool::Node, vec![Shape::curve(&nodes, false).unwrap()]);
    let before = w.shapes().remove(0);
    w.drag((25.0, 35.0), (25.0, 50.0));
    let after = w.shapes().remove(0);
    assert!(after != before && after.ends() == before.ends(), "ручка міняє вигин, а не кінці");
    w.drag((60.0, 20.0), (70.0, 20.0));
    assert_eq!(w.shapes()[0].ends().unwrap().1, pt(70.0, 20.0));
}

#[test]
fn circle_radius_and_member_of_group() {
    let mut w = with(Tool::Node, vec![Shape::circle(pt(50.0, 50.0), 10.0).unwrap(), line((10.0, 10.0), (20.0, 10.0))]);
    let grouped = group(w.doc(), &[0, 1]);
    w.opened().edit(grouped);
    w.click(50.0, 60.0);
    assert_eq!(w.opened().selected, [0], "вузли правлять один об'єкт групи");
    w.drag((60.0, 50.0), (65.0, 50.0));
    assert_eq!(w.shapes()[0], Shape::Circle { c: pt(50.0, 50.0), r: 15.0 });
    assert!(!w.doc().objects[0].groups.is_empty());
    w.click(50.0, 10.0);
    w.click(50.0, 10.0);
    assert!(w.opened().selected.is_empty());
}

#[test]
fn knife_by_clicks_and_by_drag() {
    let mut w = with(Tool::Knife, vec![rect(), line((10.0, 10.0), (20.0, 10.0))]);
    w.opened().select(vec![]);
    w.click(50.0, 30.0);
    assert_eq!(w.shapes().len(), 2, "поки лише початок");
    w.click(50.0, 60.0);
    let s = w.shapes();
    assert!(s.len() == 3 && !s[0].is_closed() && !s[1].is_closed(), "{s:?}");
    close(s[0].length() + s[1].length(), 60.0);
    assert!(w.opened().selected.is_empty(), "наступний розріз теж для всього");
    w.drag((15.0, 5.0), (15.0, 15.0));
    assert_eq!(w.shapes().len(), 4);
    w.key(CTRL, Key::Z);
    w.key(CTRL, Key::Z);
    assert_eq!(w.shapes(), [rect(), line((10.0, 10.0), (20.0, 10.0))]);
}

#[test]
fn knife_cuts_only_selected_and_can_be_cancelled() {
    let mut w = with(Tool::Knife, vec![line((10.0, 40.0), (30.0, 40.0)), line((10.0, 50.0), (30.0, 50.0))]);
    w.opened().select(vec![1]);
    w.click(20.0, 30.0);
    w.key(NONE, Key::Escape);
    assert_eq!(w.app.tool, Tool::Knife, "Esc спершу скидає початок розрізу");
    w.drag((20.0, 30.0), (20.0, 60.0));
    let s = w.shapes();
    assert!(s.len() == 3 && s[0] == line((10.0, 40.0), (30.0, 40.0)), "{s:?}");
    w.drag((80.0, 30.0), (80.0, 60.0));
    assert!(w.app.error.take().is_some() && w.shapes().len() == 3);
}

#[test]
fn trim_removes_piece_between_crossings() {
    let cross = || vec![line((10.0, 50.0), (90.0, 50.0)), line((30.0, 40.0), (30.0, 60.0)), line((60.0, 40.0), (60.0, 60.0))];
    let mut w = with(Tool::Trim, cross());
    w.click(45.0, 50.0);
    let s = w.shapes();
    assert!(s.len() == 4 && s.contains(&line((10.0, 50.0), (30.0, 50.0))) && s.contains(&line((60.0, 50.0), (90.0, 50.0))), "{s:?}");
    // схований шар не ріже й лишається схованим
    let mut w = with(Tool::Trim, cross());
    w.opened().select(vec![2]);
    let o = w.opened();
    let mut doc = (**o.doc()).clone();
    doc.objects[2].layer = 1;
    o.apply(doc);
    o.show_layers(|i, on| on && i != 1);
    w.click(45.0, 50.0);
    assert!(w.shapes().contains(&line((10.0, 50.0), (30.0, 50.0))) && !w.shapes().iter().any(|s| *s == line((60.0, 50.0), (90.0, 50.0))));
    assert!(!w.opened().visible[1] && w.doc().layers[1].visible);
}

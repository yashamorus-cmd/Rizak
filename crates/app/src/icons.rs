//! Іконки простими лініями: поле 20×20, товщина одна для всіх.
use crate::theme;
use eframe::egui::{self, Color32, Pos2, Rect, Response, Role, Sense, Stroke, TextStyle, Vec2, WidgetInfo, pos2, vec2};
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    New,
    Open,
    Save,
    SaveAs,
    Undo,
    Redo,
    Fit,
    Select,
    Node,
    Knife,
    Trim,
    Hand,
    Ruler,
    Line,
    Polyline,
    Rect,
    Rounded,
    Circle,
    Circle3,
    Ellipse,
    Arc,
    Polygon,
    Star,
    MirrorX,
    MirrorY,
    TurnLeft,
    TurnRight,
    /// Край: 0 — ліво чи низ, 1 — середина, 2 — право чи верх.
    AlignX(u8),
    AlignY(u8),
    SpreadX,
    SpreadY,
    Group,
    Ungroup,
    UngroupAll,
    Machine,
    Material,
    Preview,
    Text,
    Sun,
    Moon,
    Minimize,
    Maximize,
    /// Вікно назад до меншого розміру: два квадрати.
    Restore,
    Close,
}

type Line = Vec<(f32, f32)>;

fn arc(c: (f32, f32), r: f32, from: f32, to: f32) -> Line {
    (0..=24).map(|i| (from + (to - from) * i as f32 / 24.0) * TAU).map(|a| (c.0 + r * a.cos(), c.1 + r * a.sin())).collect()
}

/// Позначка точки.
fn dot(x: f32, y: f32) -> Line {
    vec![(x - 1.2, y - 1.2), (x + 1.2, y - 1.2), (x + 1.2, y + 1.2), (x - 1.2, y + 1.2), (x - 1.2, y - 1.2)]
}

fn frame(x: f32, y: f32, x2: f32, y2: f32) -> Line {
    vec![(x, y), (x2, y), (x2, y2), (x, y2), (x, y)]
}

/// Вершини на колах, почергово r; перша — вгорі.
fn ring(n: usize, r: [f32; 2]) -> Line {
    (0..=n).map(|i| (i as f32 / n as f32 * TAU, r[i % 2])).map(|(a, r)| (10. + r * a.sin(), 10. - r * a.cos())).collect()
}

fn swap(l: Vec<Line>) -> Vec<Line> {
    l.into_iter().map(|l| l.into_iter().map(|(x, y)| (y, x)).collect()).collect()
}

fn lines(icon: Icon) -> Vec<Line> {
    match icon {
        Icon::New => vec![
            vec![(16., 9.), (16., 6.5), (11.5, 2.), (4., 2.), (4., 18.), (9., 18.)],
            vec![(11., 2.), (11., 7.), (16., 7.)],
            vec![(14.5, 12.), (14.5, 19.)],
            vec![(11., 15.5), (18., 15.5)],
        ],
        Icon::Node => vec![vec![(3., 16.), (5., 8.), (10., 5.), (17., 4.)], frame(7.5, 2.5, 12.5, 7.5), dot(3., 16.), dot(17., 4.)],
        Icon::Knife => vec![vec![(3., 17.), (9., 11.)], vec![(9., 11.), (15.5, 2.5), (17.5, 4.5), (11., 13.), (9., 11.)]],
        Icon::Trim => vec![
            vec![(6., 2.), (6., 18.)],
            vec![(14., 2.), (14., 18.)],
            vec![(1.5, 10.), (6., 10.)],
            vec![(14., 10.), (18.5, 10.)],
            vec![(8., 8.), (12., 12.)],
            vec![(12., 8.), (8., 12.)],
        ],
        Icon::Line => vec![vec![(4.2, 15.8), (15.8, 4.2)], dot(3., 17.), dot(17., 3.)],
        Icon::Polyline => vec![vec![(2.5, 16.), (7., 5.), (12., 14.), (17.5, 4.)], dot(2.5, 16.), dot(7., 5.), dot(12., 14.), dot(17.5, 4.)],
        // портал із головкою над столом
        Icon::Machine => vec![frame(2., 3., 18., 17.), vec![(2., 8.), (18., 8.)], frame(8., 6., 12., 10.), vec![(10., 10.), (10., 13.5)]],
        // плита з товщиною
        Icon::Material => {
            vec![vec![(2., 8.), (10., 4.), (18., 8.), (10., 12.), (2., 8.)], vec![(2., 8.), (2., 12.), (10., 16.), (18., 12.), (18., 8.)], vec![(10., 12.), (10., 16.)]]
        }
        // шлях зі стрілкою й холостим ходом під нею
        Icon::Preview => {
            vec![vec![(2., 16.), (6., 16.), (6., 5.), (12., 5.)], vec![(12., 1.5), (18., 5.), (12., 8.5), (12., 1.5)], vec![(9., 16.), (11.5, 16.)], vec![(14.5, 16.), (17., 16.)]]
        }
        Icon::Text => vec![vec![(3., 6.5), (3., 3.), (17., 3.), (17., 6.5)], vec![(10., 3.), (10., 17.)], vec![(7., 17.), (13., 17.)]],
        Icon::Rect => vec![frame(2.5, 4.5, 17.5, 15.5)],
        Icon::Rounded => {
            let mut l: Line = [((13.5, 8.5), -0.25), ((13.5, 11.5), 0.0), ((6.5, 11.5), 0.25), ((6.5, 8.5), 0.5)].into_iter().flat_map(|(c, a)| arc(c, 4.0, a, a + 0.25)).collect();
            l.push(l[0]);
            vec![l]
        }
        Icon::Circle => vec![arc((10., 10.), 7.5, 0.0, 1.0), dot(10., 10.)],
        Icon::Circle3 => vec![arc((10., 10.), 7., 0.0, 1.0), dot(10., 3.), dot(4., 13.5), dot(16., 13.5)],
        Icon::Ellipse => vec![arc((10., 10.), 8., 0.0, 1.0).into_iter().map(|(x, y)| (x, 10. + (y - 10.) * 0.6)).collect()],
        Icon::Arc => vec![arc((10., 14.), 7.5, 0.5, 1.0), dot(2.5, 14.), dot(17.5, 14.), dot(10., 6.5)],
        Icon::Polygon => vec![ring(6, [8.; 2])],
        Icon::Star => vec![ring(10, [8.5, 3.6])],
        Icon::MirrorX => vec![vec![(10., 2.), (10., 18.)], vec![(7., 5.), (7., 15.), (1.5, 15.), (7., 5.)], vec![(13., 5.), (13., 15.), (18.5, 15.), (13., 5.)]],
        Icon::MirrorY => swap(lines(Icon::MirrorX)),
        Icon::TurnLeft | Icon::TurnRight => {
            let mut l = vec![arc((10., 11.), 6.5, -0.38, 0.3), vec![(4.5, 2.5), (5.3, 6.6), (9.5, 6.)]];
            if icon == Icon::TurnRight {
                l.iter_mut().flatten().for_each(|p| p.0 = 20.0 - p.0);
            }
            l
        }
        Icon::AlignX(side) => {
            let at = |w: f32| [4.5, 10.0 - w / 2.0, 15.5 - w][side as usize];
            let edge = [2., 10., 18.][side as usize];
            let mut l = vec![frame(at(11.), 4., at(11.) + 11., 8.), frame(at(6.), 12., at(6.) + 6., 16.)];
            if side == 1 {
                l.extend([vec![(10., 1.), (10., 4.)], vec![(10., 8.), (10., 12.)], vec![(10., 16.), (10., 19.)]])
            } else {
                l.push(vec![(edge, 2.), (edge, 18.)])
            }
            l
        }
        // на екрані вісь Y дивиться вниз
        Icon::AlignY(side) => swap(lines(Icon::AlignX(2 - side))),
        Icon::SpreadX => vec![vec![(2., 2.), (2., 18.)], frame(4.5, 6., 7.5, 14.), frame(12.5, 6., 15.5, 14.), vec![(18., 2.), (18., 18.)], vec![(10., 8.), (10., 12.)]],
        Icon::SpreadY => swap(lines(Icon::SpreadX)),
        Icon::Group => vec![frame(4.5, 4.5, 10.5, 10.5), frame(8., 8., 15.5, 15.5), dot(2., 2.), dot(18., 2.), dot(2., 18.), dot(18., 18.)],
        Icon::Ungroup => vec![frame(2., 2., 9., 9.), frame(11., 11., 18., 18.), vec![(13., 7.), (17.5, 2.5)], vec![(7., 13.), (2.5, 17.5)]],
        Icon::UngroupAll => vec![frame(2., 2., 7.5, 7.5), frame(12.5, 2., 18., 7.5), frame(2., 12.5, 7.5, 18.), frame(12.5, 12.5, 18., 18.)],
        Icon::Open => vec![vec![(2., 16.), (2., 4.), (8., 4.), (10., 6.5), (16.5, 6.5), (16.5, 9.)], vec![(2., 16.), (5., 9.), (19., 9.), (16., 16.), (2., 16.)]],
        Icon::Save => vec![
            vec![(3., 3.), (14., 3.), (17., 6.), (17., 17.), (3., 17.), (3., 3.)],
            vec![(6.5, 3.), (6.5, 7.5), (13., 7.5), (13., 3.)],
            vec![(6., 17.), (6., 11.5), (14., 11.5), (14., 17.)],
        ],
        Icon::SaveAs => vec![
            vec![(16., 7.), (16., 5.5), (13.5, 3.), (3., 3.), (3., 17.), (8., 17.)],
            vec![(6.5, 3.), (6.5, 7.5), (12.5, 7.5), (12.5, 3.)],
            vec![(10.5, 17.5), (11.3, 14.3), (16.7, 8.9), (19., 11.2), (13.6, 16.6), (10.5, 17.5)],
        ],
        Icon::Undo | Icon::Redo => {
            let mut hook = vec![(3.5, 7.5), (12.5, 7.5)];
            hook.extend(arc((12.5, 11.75), 4.25, -0.25, 0.25));
            hook.push((7., 16.));
            let mut l = vec![hook, vec![(7.5, 3.5), (3.5, 7.5), (7.5, 11.5)]];
            if icon == Icon::Redo {
                l.iter_mut().flatten().for_each(|p| p.0 = 20.0 - p.0);
            }
            l
        }
        Icon::Fit => {
            let corner = [(3., 7.), (3., 3.), (7., 3.)];
            let turn = |x: bool, y: bool| corner.iter().map(|p| (if x { 20.0 - p.0 } else { p.0 }, if y { 20.0 - p.1 } else { p.1 })).collect();
            vec![turn(false, false), turn(true, false), turn(true, true), turn(false, true), vec![(7., 7.), (13., 7.), (13., 13.), (7., 13.), (7., 7.)]]
        }
        Icon::Select => vec![vec![(5., 2.), (5., 16.), (8.6, 12.7), (11., 18.), (13.4, 17.), (11., 11.8), (15.8, 11.5), (5., 2.)]],
        Icon::Hand => {
            let head = [(7.5, 4.5), (10., 2.), (12.5, 4.5)];
            let turn = |f: fn((f32, f32)) -> (f32, f32)| head.iter().map(|p| f(*p)).collect();
            vec![vec![(10., 2.), (10., 18.)], vec![(2., 10.), (18., 10.)], head.to_vec(), turn(|p| (p.0, 20.0 - p.1)), turn(|p| (p.1, p.0)), turn(|p| (20.0 - p.1, p.0))]
        }
        Icon::Ruler => vec![
            vec![(1.5, 13.5), (13.5, 1.5), (18.5, 6.5), (6.5, 18.5), (1.5, 13.5)],
            vec![(4.5, 10.5), (6.5, 12.5)],
            vec![(7.5, 7.5), (10.5, 10.5)],
            vec![(10.5, 4.5), (12.5, 6.5)],
        ],
        Icon::Sun => {
            let ray = |i: usize| (i as f32 / 8.0 * TAU).sin_cos();
            let mut l: Vec<Line> = (0..8).map(ray).map(|(s, c)| vec![(10. + 6.3 * c, 10. + 6.3 * s), (10. + 8.6 * c, 10. + 8.6 * s)]).collect();
            l.push(arc((10., 10.), 3.8, 0.0, 1.0));
            l
        }
        Icon::Moon => {
            // зовнішня дуга й внутрішня, що сходяться в тих самих точках
            let mut l = arc((9.5, 10.5), 7.0, 0.02, 0.73);
            l.extend(arc((13.3, 6.7), 5.2, 0.60, 0.16));
            l.push(l[0]);
            vec![l]
        }
        Icon::Minimize => vec![vec![(5.5, 14.0), (14.5, 14.0)]],
        Icon::Maximize => vec![vec![(5.5, 5.5), (14.5, 5.5), (14.5, 14.5), (5.5, 14.5), (5.5, 5.5)]],
        Icon::Restore => vec![vec![(5.0, 8.0), (12.0, 8.0), (12.0, 15.0), (5.0, 15.0), (5.0, 8.0)], vec![(8.0, 8.0), (8.0, 5.0), (15.0, 5.0), (15.0, 12.0), (12.0, 12.0)]],
        Icon::Close => vec![vec![(5.5, 5.5), (14.5, 14.5)], vec![(14.5, 5.5), (5.5, 14.5)]],
    }
}

pub fn paint(p: &egui::Painter, r: Rect, icon: Icon, color: Color32) {
    let k = r.width() / 20.0;
    for l in lines(icon) {
        let points: Vec<Pos2> = l.into_iter().map(|(x, y)| r.min + vec2(x, y) * k).collect();
        p.add(egui::Shape::line(points, Stroke::new(1.5, color)));
    }
}

/// Кнопка з іконкою, за потреби з підписом. on — активний інструмент.
pub fn button(ui: &mut egui::Ui, icon: Icon, label: &str, tip: &str, enabled: bool, on: bool) -> bool {
    show(ui, icon, label, tip, enabled, on).clicked()
}

/// Те саме, але з повною відповіддю: щоб прикріпити до кнопки меню.
pub fn show(ui: &mut egui::Ui, icon: Icon, label: &str, tip: &str, enabled: bool, on: bool) -> Response {
    let tip = &*crate::text::keys(tip);
    let draw = |ui: &mut egui::Ui| -> Response {
        let p = theme::of(ui);
        let text = (!label.is_empty()).then(|| ui.painter().layout_no_wrap(label.into(), TextStyle::Button.resolve(ui.style()), p.text));
        let width = 34.0 + text.as_ref().map_or(0.0, |t| t.size().x + 8.0);
        let (r, resp) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
        let (fill, ink) = match (on, resp.is_pointer_button_down_on() || resp.hovered()) {
            (true, _) => (p.accent, p.on_accent),
            (_, true) => (p.hover, p.text),
            _ => (Color32::TRANSPARENT, p.text),
        };
        let line = if resp.has_focus() { Stroke::new(1.5, p.accent) } else { Stroke::NONE };
        ui.painter().rect(r, 7.0, fill, line, egui::StrokeKind::Inside);
        paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 17.0, r.center().y), Vec2::splat(18.0)), icon, ink);
        if let Some(t) = text {
            let at = pos2(r.left() + 32.0, r.center().y - t.size().y / 2.0);
            ui.painter().galley(at, t, ink);
        }
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, tip));
        resp
    };
    ui.add_enabled(enabled, draw).on_hover_text(tip).on_disabled_hover_text(tip)
}

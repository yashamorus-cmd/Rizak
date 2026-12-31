//! Інструменти полотна: перелік, підказки й спільна арифметика.
mod draft;
mod grip;
mod node;

pub use draft::Draft;
pub use grip::{Change, Grab, Grip};
pub use node::{NodeAct, NodeEdit, cut_off, slice};

use crate::desk::Desk;
use crate::icons::Icon;
use eframe::egui::Key;
use rizak_core::{Pt, pt};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Select,
    Node,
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
    Knife,
    Trim,
}

pub struct Info {
    pub tool: Tool,
    pub icon: Icon,
    pub key: Key,
    pub tip: &'static str,
    pub hint: &'static str,
}

const fn info(tool: Tool, icon: Icon, key: Key, tip: &'static str, hint: &'static str) -> Info {
    Info { tool, icon, key, tip, hint }
}

pub const TOOLS: [Info; 16] = [
    info(Tool::Select, Icon::Select, Key::V, "Вибір (V)", "Shift — додати до вибраного; квадратики — розмір, кружок — поворот"),
    info(
        Tool::Node,
        Icon::Node,
        Key::N,
        "Вузли (N)",
        "За середину — вигнути, подвійний клік — новий вузол, Delete — прибрати, B — розірвати",
    ),
    info(Tool::Hand, Icon::Hand, Key::H, "Рухати полотно (H)", "Коліщатко — масштаб"),
    info(Tool::Ruler, Icon::Ruler, Key::M, "Лінійка (M)", "Дві точки; Shift — крок 15°, Esc — скинути"),
    info(Tool::Line, Icon::Line, Key::L, "Відрізок (L)", "Дві точки або довжина й кут («100 30») і Enter; Shift — крок 15°"),
    info(Tool::Polyline, Icon::Polyline, Key::P, "Ламана (P)", "Enter — кінець, C — замкнути, Backspace — прибрати вершину"),
    info(Tool::Rect, Icon::Rect, Key::R, "Прямокутник (R)", "Два кути або «100 50» і Enter; Shift — квадрат"),
    info(Tool::Rounded, Icon::Rounded, Key::U, "Заокруглений прямокутник (U)", "Два кути або «100 50» і Enter; Shift — квадрат"),
    info(Tool::Circle, Icon::Circle, Key::C, "Коло (C)", "Центр і точка або радіус і Enter"),
    info(Tool::Circle3, Icon::Circle3, Key::O, "Коло за трьома точками (O)", "Три точки; замість третьої — радіус і Enter"),
    info(Tool::Ellipse, Icon::Ellipse, Key::E, "Еліпс (E)", "Два кути рамки або «100 50» і Enter; Shift — коло"),
    info(Tool::Arc, Icon::Arc, Key::A, "Дуга за трьома точками (A)", "Початок, кінець і вигин; замість вигину — радіус і Enter"),
    info(Tool::Polygon, Icon::Polygon, Key::G, "Багатокутник (G)", "Центр і вершина або радіус і Enter"),
    info(Tool::Star, Icon::Star, Key::S, "Зірка (S)", "Центр і промінь або радіус і Enter"),
    info(Tool::Knife, Icon::Knife, Key::K, "Ніж (K)", "Ріже вибране, а без вибору — усе видиме; Shift — крок 15°"),
    info(Tool::Trim, Icon::Trim, Key::X, "Обрізати до перетину (X)", "Клік прибирає шматок між перетинами"),
];

impl Tool {
    pub fn info(self) -> &'static Info {
        TOOLS.iter().find(|i| i.tool == self).unwrap_or(&TOOLS[0])
    }
    pub fn draws(self) -> bool {
        !matches!(self, Tool::Select | Tool::Node | Tool::Hand | Tool::Ruler | Tool::Knife | Tool::Trim)
    }
    /// Скільки точок задають фігуру; у ламаної — скільки завгодно.
    fn points(self) -> usize {
        match self {
            Tool::Circle3 | Tool::Arc => 3,
            Tool::Polyline => usize::MAX,
            _ => 2,
        }
    }
    /// Фігуру задає рамка: ширина й висота.
    fn boxed(self) -> bool {
        matches!(self, Tool::Rect | Tool::Rounded | Tool::Ellipse)
    }
}

/// Налаштування малювання.
pub struct Setup {
    pub desk: Desk,
    pub snaps: bool,
    /// Крок сітки, мм.
    pub step: f64,
    pub radius: f64,
    pub corners: usize,
    pub rays: usize,
    /// Внутрішній радіус зірки, частка зовнішнього.
    pub inner: f64,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup { desk: Desk::default(), snaps: true, step: 1.0, radius: 5.0, corners: 6, rays: 5, inner: 0.4 }
    }
}

/// До чого прилипли.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Snap {
    End,
    Mid,
    Center,
    Grid,
    /// Край робочого поля.
    Edge,
}

/// Напрямок кута в градусах; для кратних 90° — точний.
pub fn compass(deg: f64) -> Pt {
    match deg.rem_euclid(360.0) {
        0.0 => pt(1.0, 0.0),
        90.0 => pt(0.0, 1.0),
        180.0 => pt(-1.0, 0.0),
        270.0 => pt(0.0, -1.0),
        d => Pt::polar(d.to_radians()),
    }
}

/// Точка на найближчому промені з from під кутом, кратним 15°.
pub fn every15(from: Pt, p: Pt) -> Pt {
    let d = p - from;
    let dir = compass((d.angle().to_degrees() / 15.0).round() * 15.0);
    from + dir * d.dot(dir)
}

/// Найближчий вузол сітки, якщо до нього не далі ніж reach.
pub fn grid_node(p: Pt, step: f64, reach: f64) -> Option<Pt> {
    let q = pt((p.x / step).round() * step, (p.y / step).round() * step);
    (q.dist(p) <= reach).then_some(q)
}

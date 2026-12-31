//! Вікно без екрана й відеокарти: справжні події egui для тестів.
use crate::app::{App, Cmd};
use crate::opened::Opened;
use crate::scene::View;
use crate::tools::Tool;
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, pos2, vec2};
use rizak_core::{Document, Pt, Shape, pt};

pub const CTRL: Modifiers = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
pub const CTRL_SHIFT: Modifiers = Modifiers { shift: true, ..CTRL };
pub const NONE: Modifiers = Modifiers::NONE;

pub struct Window {
    pub ctx: egui::Context,
    pub app: App,
    time: f64,
    pub shift: bool,
    /// Секунд між кадрами; мале — для подвійних кліків.
    pub pace: f64,
    /// Висота вікна, точок.
    pub height: f32,
}

impl Window {
    /// Порожній аркуш, як після запуску. Масштаб: 4 точки на мм, у центрі полотна — точка (50, 50) мм.
    pub fn new() -> Window {
        let ctx = egui::Context::default();
        let app = App::new(&ctx, None);
        let mut w = Window { ctx, app, time: 0.0, shift: false, pace: 0.4, height: 800.0 };
        w.home();
        // розміри панелей усталюються з другого кадру
        w.frame(vec![]);
        w.frame(vec![]);
        w
    }
    pub fn with(o: Opened) -> Window {
        let mut w = Window::new();
        w.app.opened = Some(o);
        w.home();
        w
    }
    pub fn home(&mut self) {
        self.opened().view = Some(View { center: pt(50.0, 50.0), zoom: 4.0 });
    }
    pub fn tool(t: Tool) -> Window {
        let mut w = Window::new();
        let ctx = w.ctx.clone();
        w.app.run(&ctx, Cmd::Tool(t));
        w
    }

    fn mods(&self) -> Modifiers {
        Modifiers { shift: self.shift, ..NONE }
    }
    pub fn frame(&mut self, mut events: Vec<Event>) -> egui::FullOutput {
        self.time += self.pace;
        if !events.iter().any(|e| matches!(e, Event::ModifiersChanged(_))) {
            events.insert(0, Event::ModifiersChanged(self.mods()));
        }
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Default::default(), vec2(1280.0, self.height))), time: Some(self.time), events, ..Default::default() };
        let mut out = self.ctx.run_ui(input, |ui| self.app.frame(ui));
        out.textures_delta.clear();
        out
    }
    /// Те, що egui-winit надсилає в українській розкладці: логічної латинської клавіші немає, тож key = physical_key.
    pub fn key(&mut self, modifiers: Modifiers, key: Key) {
        let event = |pressed| Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers };
        self.frame(vec![Event::ModifiersChanged(modifiers), event(true)]);
        self.frame(vec![Event::ModifiersChanged(modifiers), event(false)]);
    }
    /// Символи з клавіатури, по одному.
    pub fn text(&mut self, text: &str) {
        for c in text.chars() {
            self.frame(vec![Event::Text(c.into())]);
        }
    }
    pub fn enter(&mut self) {
        self.key(NONE, Key::Enter);
    }

    pub fn at(&self, p: Pt) -> Pos2 {
        let (r, v) = (self.app.canvas.area.unwrap(), self.app.opened.as_ref().unwrap().view.unwrap());
        r.center() + vec2(((p.x - v.center.x) * v.zoom) as f32, ((v.center.y - p.y) * v.zoom) as f32)
    }
    pub fn button(&mut self, pos: Pos2, pressed: bool) {
        let modifiers = self.mods();
        self.frame(vec![Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers }]);
    }
    pub fn hover(&mut self, x: f64, y: f64) {
        let p = self.at(pt(x, y));
        self.frame(vec![Event::PointerMoved(p)]);
    }
    pub fn click(&mut self, x: f64, y: f64) {
        self.click_at(self.at(pt(x, y)));
    }
    pub fn click_at(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        self.button(p, true);
        self.button(p, false);
    }
    pub fn double_click(&mut self, x: f64, y: f64) {
        self.pace = 0.02;
        self.click(x, y);
        self.click(x, y);
        self.pace = 0.4;
    }
    /// Тягне повільно, кількома кадрами; без відпускання — hold.
    pub fn hold(&mut self, a: Pos2, b: Pos2) {
        self.frame(vec![Event::PointerMoved(a)]);
        self.button(a, true);
        for i in 1..=5 {
            self.frame(vec![Event::PointerMoved(a + (b - a) * (i as f32 / 5.0))]);
        }
    }
    pub fn drag_at(&mut self, a: Pos2, b: Pos2) {
        self.hold(a, b);
        self.button(b, false);
    }
    pub fn drag(&mut self, a: (f64, f64), b: (f64, f64)) {
        self.drag_at(self.at(pt(a.0, a.1)), self.at(pt(b.0, b.1)));
    }

    /// Клік по кнопці чи полю з такою підказкою або назвою.
    pub fn press(&mut self, name: &str) {
        let p = self.find(name).unwrap_or_else(|| panic!("немає «{name}»"));
        self.click_at(p);
    }
    pub fn find(&mut self, name: &str) -> Option<Pos2> {
        self.ctx.enable_accesskit();
        // панель, що змінила вміст, стає на місце лише за кадр-два
        self.frame(vec![]);
        self.frame(vec![]);
        let out = self.frame(vec![]);
        let tree = out.platform_output.accesskit_update?;
        let named = |n: &egui::accesskit::Node| n.label().or(n.value()) == Some(name) && !matches!(n.role(), egui::accesskit::Role::Label | egui::accesskit::Role::TextRun);
        tree.nodes.iter().find(|(_, n)| named(n)).and_then(|(_, n)| n.bounds()).map(|b| pos2((b.x0 + b.x1) as f32 * 0.5, (b.y0 + b.y1) as f32 * 0.5))
    }
    /// Ширина поля чи кнопки з такою назвою.
    pub fn width(&mut self, name: &str) -> f64 {
        self.ctx.enable_accesskit();
        let tree = self.frame(vec![]).platform_output.accesskit_update.unwrap();
        let found = tree.nodes.iter().find(|(_, n)| n.label() == Some(name) && n.role() == egui::accesskit::Role::TextInput);
        found.and_then(|(_, n)| n.bounds()).map(|b| b.x1 - b.x0).unwrap_or_else(|| panic!("немає «{name}»"))
    }
    /// Найправіша точка віджетів бічної панелі.
    pub fn side_right(&mut self) -> f64 {
        self.ctx.enable_accesskit();
        self.frame(vec![]);
        self.frame(vec![]);
        let out = self.frame(vec![]);
        let left = self.app.canvas.area.unwrap().right() as f64;
        assert!(left >= 1280.0 - 335.0, "панель розсунулася: {}", 1280.0 - left);
        let nodes = out.platform_output.accesskit_update.unwrap().nodes;
        nodes.iter().filter_map(|(_, n)| n.bounds()).filter(|b| b.x0 >= left && b.y0 > 45.0 && b.y1 < self.height as f64 - 40.0).map(|b| b.x1).fold(0.0, f64::max)
    }
    /// Замінює вміст поля й підтверджує.
    pub fn fill(&mut self, name: &str, text: &str) {
        self.press(name);
        self.frame(vec![]);
        self.text(text);
        self.enter();
    }

    pub fn opened(&mut self) -> &mut Opened {
        self.app.opened.as_mut().unwrap()
    }
    pub fn doc(&self) -> &Document {
        self.app.opened.as_ref().unwrap().doc()
    }
    pub fn shapes(&self) -> Vec<Shape> {
        self.doc().objects.iter().map(|o| o.shape.clone()).collect()
    }
    /// Чекає, поки фонова робота закінчиться.
    pub fn settle(&mut self) {
        for _ in 0..500 {
            self.frame(vec![]);
            if self.app.work().is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("фонова робота не закінчилася: {:?}", self.app.work());
    }
}

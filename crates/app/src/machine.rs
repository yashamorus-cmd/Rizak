//! Вибір станка: робоче поле одразу бере його розмір. Свої станки зберігаються поруч із розміром поля.
use crate::app::App;
use crate::desk::side;
use crate::dialogs::modal;
use crate::icons::{self, Icon};
use crate::panels::note;
use crate::text::{num, size};
use crate::theme;
use eframe::egui::{self, Frame, Key, Popup, Response, Role, ScrollArea, TextEdit, WidgetInfo, vec2};
use rizak_core::{tf, tr};

#[derive(Clone, PartialEq, Debug)]
pub struct Machine {
    pub name: String,
    pub width: f64,
    pub height: f64,
}

/// Поля з описів виробників і продавців (31.12.2026). Де джерела розходяться — менше, щоб деталь точно вмістилася.
/// Порядок нейтральний: спершу поширені розміри від меншого до більшого, далі моделі за абеткою — жодна не «головна».
const KNOWN: [(&str, f64, f64); 11] = [
    ("K40", 300.0, 200.0),
    ("CO₂ 6040", 600.0, 400.0),
    ("CO₂ 9060", 900.0, 600.0),
    ("CO₂ 1390", 1300.0, 900.0),
    ("CO₂ 1610", 1600.0, 1000.0),
    ("Glowforge Pro", 495.0, 279.0),
    ("Ortur Laser Master 3", 400.0, 400.0),
    ("STO Laser 1610", 1600.0, 1000.0),
    ("xTool D1 Pro", 430.0, 390.0),
    ("xTool P2", 600.0, 305.0),
    ("xTool S1", 498.0, 319.0),
];
/// Довша назва не вміститься на кнопці.
const MAX_NAME: usize = 40;

#[derive(Default)]
pub struct Machines {
    /// Назва вибраного; діє, поки розмір поля такий самий, як у нього.
    chosen: String,
    own: Vec<Machine>,
    /// Відкрите вікно «Свій станок»: назва, ширина, висота.
    adding: Option<[String; 3]>,
}

fn known() -> impl Iterator<Item = Machine> {
    KNOWN.iter().map(|&(name, width, height)| Machine { name: name.into(), width, height })
}

fn clean(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    words.join(" ").chars().take(MAX_NAME).collect::<String>().trim_end().to_owned()
}

/// Станок із того, що вписала людина або що записано у файлі.
fn machine([name, width, height]: [&str; 3]) -> Option<Machine> {
    let name = clean(name);
    (!name.is_empty()).then_some(())?;
    Some(Machine { name, width: side(width)?, height: side(height)? })
}

/// Станок із рядка «1350 1000 Назва».
fn read(line: &str) -> Option<Machine> {
    let mut v = line.trim().splitn(3, ' ');
    let (w, h, name) = (v.next()?, v.next()?, v.next()?);
    machine([name, w, h])
}

/// Назва, за якою `add` впізнає той самий станок; за нею зводяться налаштування двох вікон.
pub fn entry_name(line: &str) -> Option<String> {
    read(line).map(|m| m.name)
}

impl Machines {
    pub fn open(&self) -> bool {
        self.adding.is_some()
    }
    fn all(&self) -> impl Iterator<Item = Machine> {
        self.own.iter().cloned().chain(known())
    }
    /// Вибраний станок; None — розмір поля вписали самі.
    fn current(&self, width: f64, height: f64) -> Option<Machine> {
        self.all().find(|m| m.name == self.chosen && (m.width, m.height) == (width, height))
    }
    /// Нова назва — новий станок, та сама — виправлений розмір.
    fn add(&mut self, m: Machine) {
        match self.own.iter_mut().find(|o| o.name == m.name) {
            Some(old) => *old = m,
            None => self.own.push(m),
        }
    }

    pub fn parse(text: &str) -> Machines {
        let mut out = Machines::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match key.trim() {
                "machine" => out.chosen = clean(value),
                "own_machine" => read(value).into_iter().for_each(|m| out.add(m)),
                _ => {}
            }
        }
        out
    }
    /// Перечитує налаштування, не чіпаючи відкритого вікна «Свій станок».
    pub fn reread(&mut self, text: &str) {
        *self = Machines { adding: self.adding.take(), ..Machines::parse(text) };
    }
    pub fn text(&self) -> String {
        let own = self.own.iter().map(|m| format!("own_machine={} {} {}\n", m.width, m.height, m.name));
        [format!("machine={}\n", self.chosen)].into_iter().chain(own).collect()
    }
}

/// Поле вікна «Свій станок».
fn input(ui: &mut egui::Ui, name: &str, text: &mut String, width: f32) -> Response {
    ui.vertical(|ui| {
        ui.label(name);
        let r = ui.add(TextEdit::singleline(text).desired_width(width).margin(vec2(6.0, 5.0)));
        r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, name));
        r
    })
    .inner
}

impl App {
    fn choose_machine(&mut self, m: &Machine) {
        self.machines.chosen = m.name.clone();
        let mut desk = self.canvas.set.desk;
        (desk.width, desk.height, desk.show) = (m.width, m.height, true);
        self.set_desk(desk);
        self.save_settings();
    }

    /// Кнопка над розміром поля й список станків під нею.
    pub fn machine_button(&mut self, ui: &mut egui::Ui) {
        let desk = self.canvas.set.desk;
        let now = self.machines.current(desk.width, desk.height);
        let label = now.as_ref().map_or(tr("Вибрати станок…").into(), |m| tf!("Станок: {}", m.name));
        // рамка — щоб було видно, що це кнопка, а не напис
        let look = ui.visuals().widgets.inactive;
        let frame = Frame::new().fill(look.weak_bg_fill).stroke(look.bg_stroke).corner_radius(7);
        let button = frame.show(ui, |ui| icons::show(ui, Icon::Machine, &label, tr("Розмір поля — зі станка"), true, false)).inner;
        let (mut picked, mut gone, mut add) = (None, None, false);
        Popup::menu(&button).show(|ui| {
            ui.set_min_width(270.0);
            let row = |ui: &mut egui::Ui, m: &Machine| ui.selectable_label(now.as_ref() == Some(m), format!("{} — {}", m.name, size(m.width, m.height))).clicked();
            ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for (i, m) in self.machines.own.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if row(ui, m) {
                            picked = Some(m.clone());
                        }
                        let tip = tf!("Прибрати «{}» зі списку", m.name);
                        let x = ui.small_button("×").on_hover_text(&tip);
                        x.widget_info(|| WidgetInfo::labeled(Role::Button, true, &tip));
                        if x.clicked() {
                            gone = Some(i);
                        }
                    });
                }
                if !self.machines.own.is_empty() {
                    ui.separator();
                }
                for m in known() {
                    if row(ui, &m) {
                        picked = Some(m);
                    }
                }
            });
            ui.separator();
            add = ui.button(tr("Додати свій станок…")).clicked();
        });
        if let Some(m) = picked {
            self.choose_machine(&m);
        }
        if let Some(i) = gone {
            self.machines.own.remove(i);
            self.save_settings();
        }
        if add {
            self.machines.adding = Some([String::new(), num(desk.width), num(desk.height)]);
        }
    }

    pub fn ask_machine(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.machines.adding.take() else { return };
        let (answer, close) = modal(ctx, "machine", tr("Свій станок"), |ui| {
            let [name, width, height] = &mut form;
            let first = input(ui, tr("Назва станка"), name, 300.0);
            if ui.memory(|m| m.focused().is_none()) {
                first.request_focus(); // вікно щойно відкрилося
            }
            ui.horizontal(|ui| {
                input(ui, tr("Ширина, мм"), width, 120.0);
                input(ui, tr("Висота, мм"), height, 120.0);
            });
            note(ui, tr("Розмір робочого поля, а не корпусу."));
            let made = machine([name, width, height]);
            if made.is_none() && !name.trim().is_empty() {
                ui.colored_label(theme::of(ui).bad, tr("Ширина й висота — від 1 до 100 000 мм."));
            }
            ui.horizontal(|ui| {
                let enter = made.is_some() && ui.input(|i| i.key_pressed(Key::Enter));
                let yes = self.primary(ui, tr("Додати станок"), made.is_some()) || enter;
                (ui.button(tr("Скасувати")).clicked() || yes).then_some(made.filter(|_| yes))
            })
            .inner
        });
        match answer {
            Some(Some(m)) => {
                self.machines.add(m.clone());
                self.choose_machine(&m);
            }
            None if !close => self.machines.adding = Some(form),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{NONE, Window};

    fn desk(w: &Window) -> (f64, f64) {
        (w.app.canvas.set.desk.width, w.app.canvas.set.desk.height)
    }
    const BUTTON: &str = "Розмір поля — зі станка";

    fn name(w: &Window) -> Option<String> {
        w.app.machines.current(desk(w).0, desk(w).1).map(|m| m.name)
    }

    #[test]
    fn known_machines_are_usable() {
        for (i, m) in known().enumerate() {
            assert_eq!(machine([&m.name, &m.width.to_string(), &m.height.to_string()]).as_ref(), Some(&m));
            assert!(known().skip(i + 1).all(|o| o.name != m.name), "{} двічі", m.name);
        }
    }

    #[test]
    fn picking_sets_the_desk() {
        let mut w = Window::new();
        w.app.canvas.set.desk.show = false;
        w.press(BUTTON);
        w.press("CO₂ 1390 — 1300 × 900 мм");
        assert!(desk(&w) == (1300.0, 900.0) && w.app.canvas.set.desk.show);
        assert_eq!(name(&w).as_deref(), Some("CO₂ 1390"));
        assert_eq!((w.app.nesting.options.width, w.app.nesting.options.height), (1300.0, 900.0), "аркуш розкладки — теж");
        assert!(!w.opened().dirty(), "станок — не частина креслення");
        w.fill("Ширина поля", "1250");
        assert_eq!(name(&w), None, "розмір уже не цього станка");
    }

    #[test]
    fn own_machine_is_added_and_removed() {
        let mut w = Window::new();
        w.press(BUTTON);
        w.press("Додати свій станок…");
        w.frame(vec![]);
        w.text("  Лазер   у майстерні ");
        w.press("Додати станок");
        assert_eq!(name(&w).as_deref(), Some("Лазер у майстерні"));
        assert!(!w.app.machines.open());
        w.press(BUTTON);
        w.press("Прибрати «Лазер у майстерні» зі списку");
        assert!(w.app.machines.own.is_empty() && desk(&w) == (200.0, 200.0));
        // Esc закриває вікно й нічого не додає
        w.key(NONE, Key::Escape);
        w.press(BUTTON);
        w.press("Додати свій станок…");
        w.key(NONE, Key::Escape);
        w.frame(vec![]);
        assert!(!w.app.machines.open() && w.app.machines.own.is_empty());
    }

    #[test]
    fn bad_size_is_refused() {
        for bad in ["", "0", "-5", "абв", "1e9", "NaN"] {
            assert_eq!(machine(["Мій", bad, "100"]), None, "{bad}");
        }
        assert_eq!(machine([" \n ", "100", "100"]), None);
        assert_eq!(machine(["а\nб=в", "100,5", "50"]).unwrap(), Machine { name: "а б=в".into(), width: 100.5, height: 50.0 });
    }

    #[test]
    fn settings_survive_restart() {
        let mut m = Machines::default();
        m.add(machine(["Лазер = великий", "1350", "1000"]).unwrap());
        m.add(machine(["Малий", "400", "300"]).unwrap());
        m.add(machine(["Малий", "410", "300"]).unwrap());
        m.chosen = "Малий".into();
        let again = Machines::parse(&m.text());
        assert_eq!(again.own, m.own);
        assert_eq!((again.own.len(), again.current(410.0, 300.0)), (2, Some(m.own[1].clone())));
        assert!(Machines::parse("own_machine=\nown_machine=5\nown_machine=1 2\nown_machine=x y Назва\n=\nсміття").own.is_empty());
    }

    #[test]
    fn foreign_change_keeps_the_open_window() {
        let path = std::env::temp_dir().join(format!("rizak-machine-form-{}.txt", std::process::id()));
        let mut w = Window::new();
        w.app = App::new(&w.ctx, None).remember(Some(path.clone()));
        w.press(BUTTON);
        w.press("Додати свій станок…");
        w.frame(vec![]);
        w.text("Малий");
        let mut other = App::new(&egui::Context::default(), None).remember(Some(path.clone()));
        other.machines.add(machine(["Великий", "1350", "1000"]).unwrap());
        other.save_settings();
        w.app.save_settings();
        assert_eq!((w.app.machines.own.len(), w.app.machines.adding.as_ref().map(|f| f[0].as_str())), (1, Some("Малий")));
        w.press("Додати станок");
        let again = App::new(&egui::Context::default(), None).remember(Some(path.clone()));
        std::fs::remove_file(&path).unwrap();
        assert_eq!((again.machines.own.len(), again.machines.own), (2, w.app.machines.own));
    }
}

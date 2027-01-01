//! Матеріали й режими лазера для них. Готових чисел немає навмисно: хибна потужність псує матеріал і може спричинити пожежу.
use crate::app::App;
use crate::dialogs::modal;
use crate::icons::{self, Icon};
use crate::jobs::Job;
use crate::text::{num, parse_num};
use crate::theme;
use eframe::egui::{self, CollapsingHeader, Color32, ComboBox, Frame, Grid, Key, Popup, Response, Role, ScrollArea, TextEdit, TextStyle, WidgetInfo, vec2};
use rizak_core::{tf, tr};

/// Порожнє значення — людина його ще не вписала.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Mode {
    /// Найбільша потужність, відсотки.
    pub power: Option<f64>,
    /// Потужність на малій швидкості (у кутах), відсотки; порожньо — як найбільша.
    pub min: Option<f64>,
    /// Міліметри за секунду.
    pub speed: Option<f64>,
    pub passes: Option<u32>,
    /// Обдув. None — не вказано: без нього деревина може зайнятися, тож замість людини не вирішуємо.
    pub air: Option<bool>,
}

/// Режим, у якому є все, щоб різати.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ready {
    pub power: f64,
    pub min: f64,
    pub speed: f64,
    pub passes: u32,
    /// None — людина не вказала.
    pub air: Option<bool>,
}

#[derive(Clone, Default, PartialEq, Debug)]
struct Material {
    name: String,
    modes: [Mode; JOBS.len()],
}

/// Роботи, що мають режим; у цьому порядку вони йдуть у таблиці й у файлі налаштувань.
const JOBS: [Job; 3] = [Job::Cut, Job::Score, Job::Engrave];
const COLUMNS: [&str; 3] = ["Потужність, %", "Швидкість, мм/с", "Проходи"];
const MIN_POWER: &str = "Мін. потужність, %";
const AIR: &str = "Обдув";
const AIRS: [(Option<bool>, &str); 3] = [(None, "—"), (Some(true), "Так"), (Some(false), "Ні")];
/// Необов'язкові частини режиму у файлі налаштувань.
const MIN_KEY: &str = "min";
const AIR_KEY: &str = "air";
const ON: &str = "on";
const OFF: &str = "off";
const MAX_POWER: f64 = 100.0;
const MAX_SPEED: f64 = 2000.0;
const MAX_PASSES: u32 = 99;
const MAX_NAME: usize = 40;
/// Іконка й відступи кнопки, точок екрана.
const BUTTON_EXTRA: f32 = 44.0;

type Cells = [[String; COLUMNS.len()]; JOBS.len()];

/// Відкрите вікно матеріалу: текст лишається таким, як його вписали.
#[derive(Clone, Default)]
struct Form {
    /// Котрий матеріал змінюємо; None — новий.
    at: Option<usize>,
    name: String,
    cells: Cells,
    mins: [String; JOBS.len()],
    airs: [Option<bool>; JOBS.len()],
    /// Вікно вже показували: курсор у назву ставимо лише раз.
    shown: bool,
    /// «Видалити» натиснули вперше.
    sure: bool,
}

enum Answer {
    Cancel,
    Save,
    Remove,
}

#[derive(Default)]
pub struct Materials {
    /// Назва вибраного.
    chosen: String,
    own: Vec<Material>,
    form: Option<Form>,
}

fn clean(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    words.join(" ").chars().take(MAX_NAME).collect::<String>().trim_end().to_owned()
}

/// Назва для кнопки: довга губить середину, бо наприкінці зазвичай товщина.
fn brief(name: &str, fits: impl Fn(&str) -> bool) -> String {
    let c: Vec<char> = name.chars().collect();
    let cut = |edge: usize| c[..edge].iter().chain(&['…']).chain(&c[c.len() - edge..]).collect::<String>();
    if fits(name) { name.to_owned() } else { (0..=c.len() / 2).rev().map(cut).find(|s| fits(s)).unwrap_or_default() }
}

/// Число з поля; порожньо — Some(None). None — це не число або воно поза межами.
fn real(text: &str, max: f64) -> Option<Option<f64>> {
    if text.trim().is_empty() {
        return Some(None);
    }
    // до тисячних, бо саме так число потім покажеться
    parse_num(text).map(|v| (v * 1000.0).round() / 1000.0).filter(|v| *v > 0.0 && *v <= max).map(Some)
}

fn passes(text: &str) -> Option<Option<u32>> {
    let text = text.trim();
    if text.is_empty() { Some(None) } else { text.parse().ok().filter(|n| (1..=MAX_PASSES).contains(n)).map(Some) }
}

fn above(text: &str, max: f64) -> Option<String> {
    real(text, max).is_none().then(|| tf!("Більше 0, до {}", num(max)))
}

/// Що не так із полем цієї колонки.
fn problem(column: usize, text: &str) -> Option<String> {
    match column {
        0 => above(text, MAX_POWER),
        1 => above(text, MAX_SPEED),
        _ => passes(text).is_none().then(|| tf!("Ціле, 1–{}", MAX_PASSES)),
    }
}

/// Мінімальна потужність не може перевищити найбільшу, вписану поруч.
fn min_problem(min: &str, power: &str) -> Option<String> {
    let above = above(min, MAX_POWER);
    if above.is_some() || min.trim().is_empty() {
        return above;
    }
    match real(power, MAX_POWER) {
        Some(None) => Some(tr("Спершу потужність").into()),
        Some(Some(max)) if real(min, max).is_none() => Some(tr("Не більше за потужність").into()),
        _ => None, // про хибну потужність уже сказано під її полем
    }
}

impl Mode {
    /// Неправильне значення стає порожнім.
    fn read([power, speed, count]: [&str; 3]) -> Mode {
        Mode { power: real(power, MAX_POWER).flatten(), speed: real(speed, MAX_SPEED).flatten(), passes: passes(count).flatten(), ..Mode::default() }
    }
    /// «65/20/2» або «65/20/2/min=30/air=on». None — це взагалі не режим.
    fn parse(word: &str) -> Option<Mode> {
        let parts: Vec<&str> = word.split('/').collect();
        if parts.len() == 1 {
            return None;
        }
        let Some((head, rest)) = parts.split_first_chunk::<3>() else { return Some(Mode::default()) };
        let mut out = Mode::read(*head);
        for part in rest {
            // зайва частина без назви — числа могли зсунутися, тож не віримо жодному
            let Some((key, value)) = part.split_once('=') else { return Some(Mode::default()) };
            match key {
                MIN_KEY => out.min = real(value, MAX_POWER).flatten(),
                AIR_KEY => out.air = [(ON, true), (OFF, false)].iter().find(|a| a.0 == value).map(|a| a.1),
                _ => {} // записала новіша версія
            }
        }
        Some(out)
    }
    /// Додаткові частини пишемо, лише коли вони є: такий рядок прочитає й старіша версія.
    fn text(&self) -> String {
        let min = self.min.map(|v| format!("/{MIN_KEY}={}", num(v))).unwrap_or_default();
        let air = self.air.map(|on| format!("/{AIR_KEY}={}", if on { ON } else { OFF })).unwrap_or_default();
        self.cells().join("/") + &min + &air
    }
    fn cells(&self) -> [String; 3] {
        let real = |v: Option<f64>| v.map_or(String::new(), num);
        [real(self.power), real(self.speed), self.passes.map_or(String::new(), |n| n.to_string())]
    }

    /// Усе для різання або чого бракує.
    pub fn ready(&self) -> Result<Ready, &'static str> {
        let (power, speed) = match (self.power, self.speed) {
            (Some(power), Some(speed)) => (power, speed),
            (None, None) => return Err(tr("Впишіть потужність і швидкість")),
            (None, _) => return Err(tr("Впишіть потужність")),
            (_, None) => return Err(tr("Впишіть швидкість")),
        };
        let min = self.min.unwrap_or(power);
        if min > power {
            return Err(tr("Мін. потужність більша за найбільшу"));
        }
        Ok(Ready { power, min, speed, passes: self.passes.unwrap_or(1), air: self.air })
    }

    /// Одним рядком, без порожніх значень.
    pub fn short(&self) -> String {
        let min = self.min.map_or(String::new(), |v| format!("{}–", num(v)));
        let parts = [self.power.map(|v| format!("{min}{} %", num(v))), self.speed.map(|v| tf!("{} мм/с", num(v))), self.passes.map(|n| format!("×{n}"))];
        parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }
}

impl Material {
    /// «65/20/2 // 30/200/1 Назва». Зіпсований режим стає порожнім, а матеріал лишається.
    fn parse(line: &str) -> Option<Material> {
        let mut words = line.trim().splitn(JOBS.len() + 1, ' ');
        let mut modes = [Mode::default(); JOBS.len()];
        for m in &mut modes {
            *m = Mode::parse(words.next()?)?;
        }
        let name = clean(words.next()?);
        (!name.is_empty()).then_some(Material { name, modes })
    }
    fn text(&self) -> String {
        let modes = self.modes.map(|m| m.text());
        format!("own_material={} {}\n", modes.join(" "), self.name)
    }
}

/// Назва без різниці між великими й малими літерами, як у `taken`; за нею зводяться налаштування двох вікон.
pub fn entry_name(line: &str) -> Option<String> {
    Material::parse(line).map(|m| m.name.to_lowercase())
}

impl Form {
    fn wrong_min(&self) -> bool {
        self.mins.iter().zip(&self.cells).any(|(min, row)| min_problem(min, &row[0]).is_some())
    }

    /// Те, що вписують рідко, — згорнуте, доки порожнє.
    fn more(&mut self, ui: &mut egui::Ui, first: bool) {
        let used = self.mins.iter().any(|m| !m.trim().is_empty()) || self.airs.iter().any(Option::is_some);
        // помилку не можна сховати: інакше не видно, чому не зберігається
        let open = if self.wrong_min() { Some(true) } else { first.then_some(used) };
        CollapsingHeader::new(tr("Ще")).open(open).show_unindented(ui, |ui| {
            Grid::new("more").num_columns(3).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("");
                ui.label(tr(MIN_POWER)).on_hover_text(tr("На поворотах. Порожньо — як потужність"));
                ui.label(tr(AIR));
                ui.end_row();
                for (i, job) in JOBS.iter().enumerate() {
                    ui.label(job.name());
                    let wrong = min_problem(&self.mins[i], &self.cells[i][0]);
                    ui.vertical(|ui| input(ui, &format!("{}: {}", job.name(), tr(MIN_POWER)), &mut self.mins[i], 90.0, wrong.as_deref()));
                    let air = &mut self.airs[i];
                    let now = AIRS.iter().find(|a| a.0 == *air).map_or("", |a| tr(a.1));
                    let list = ComboBox::from_id_salt(("air", i)).selected_text(now).show_ui(ui, |ui| {
                        for (value, name) in AIRS {
                            ui.selectable_value(air, value, tr(name));
                        }
                    });
                    list.response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, format!("{}: {}", job.name(), tr(AIR))));
                    ui.end_row();
                }
            });
        });
    }
}

impl Materials {
    pub fn open(&self) -> bool {
        self.form.is_some()
    }
    pub fn name(&self) -> &str {
        &self.chosen
    }
    fn current(&self) -> Option<usize> {
        self.own.iter().position(|m| m.name == self.chosen)
    }
    /// Режим вибраного матеріалу для цієї роботи.
    pub fn mode(&self, job: Job) -> Option<&Mode> {
        let row = JOBS.iter().position(|j| *j == job)?;
        Some(&self.own[self.current()?].modes[row])
    }
    /// Чи зайнята назва іншим матеріалом; великі й малі літери не розрізняємо.
    fn taken(&self, name: &str, at: Option<usize>) -> bool {
        self.own.iter().enumerate().any(|(i, m)| Some(i) != at && m.name.to_lowercase() == name.to_lowercase())
    }

    fn form(&self, at: Option<usize>) -> Form {
        let m = at.map(|i| self.own[i].clone()).unwrap_or_default();
        let mins = m.modes.map(|m| m.min.map_or(String::new(), num));
        Form { at, name: m.name, cells: m.modes.map(|m| m.cells()), mins, airs: m.modes.map(|m| m.air), ..Form::default() }
    }
    fn touched(&self, f: &Form) -> bool {
        let old = self.form(f.at);
        (&f.name, &f.cells, &f.mins, f.airs) != (&old.name, &old.cells, &old.mins, old.airs)
    }
    fn name_problem(&self, f: &Form) -> Option<&'static str> {
        let name = clean(&f.name);
        if name.is_empty() { Some(tr("Впишіть назву")) } else { self.taken(&name, f.at).then_some(tr("Така назва вже є")) }
    }
    fn ready(&self, f: &Form) -> bool {
        self.name_problem(f).is_none() && !f.wrong_min() && f.cells.iter().all(|row| row.iter().enumerate().all(|(c, text)| problem(c, text).is_none()))
    }
    /// Новий матеріал одразу стає вибраним.
    fn put(&mut self, f: &Form) {
        let mode = |i: usize| Mode { min: real(&f.mins[i], MAX_POWER).flatten(), air: f.airs[i], ..Mode::read(f.cells[i].each_ref().map(String::as_str)) };
        let m = Material { name: clean(&f.name), modes: std::array::from_fn(mode) };
        self.chosen = m.name.clone();
        match f.at {
            Some(i) => self.own[i] = m,
            None => self.own.push(m),
        }
    }
    fn remove(&mut self, at: usize) {
        if self.own.remove(at).name == self.chosen {
            self.chosen.clear();
        }
    }

    pub fn parse(text: &str) -> Materials {
        let mut out = Materials::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match key.trim() {
                "material" => out.chosen = clean(value),
                "own_material" => {
                    if let Some(m) = Material::parse(value).filter(|m| !out.taken(&m.name, None)) {
                        out.own.push(m);
                    }
                }
                _ => {}
            }
        }
        out
    }
    /// Перечитує налаштування, не чіпаючи вписаного у відкрите вікно. Матеріал, якого вже немає, стає в ньому новим.
    pub fn reread(&mut self, text: &str) {
        let (new, mut form) = (Materials::parse(text), self.form.take());
        if let Some(f) = &mut form {
            let name = f.at.and_then(|i| self.own.get(i)).map(|m| m.name.to_lowercase());
            f.at = name.and_then(|name| new.own.iter().position(|m| m.name.to_lowercase() == name));
            f.sure &= f.at.is_some();
        }
        *self = Materials { form, ..new };
    }
    pub fn text(&self) -> String {
        [format!("material={}\n", self.chosen)].into_iter().chain(self.own.iter().map(Material::text)).collect()
    }
}

/// Поле вікна з поясненням під ним, якщо вписане не підходить.
fn input(ui: &mut egui::Ui, name: &str, text: &mut String, width: f32, problem: Option<&str>) -> Response {
    let r = ui.add(TextEdit::singleline(text).desired_width(width).char_limit(MAX_NAME).margin(vec2(6.0, 5.0)));
    r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, name));
    if let Some(p) = problem {
        ui.colored_label(theme::of(ui).bad, p);
    }
    r
}

impl App {
    /// Кнопка й список матеріалів під нею.
    pub fn material_button(&mut self, ui: &mut egui::Ui) {
        let now = self.materials.current();
        let room = ui.available_width() - BUTTON_EXTRA;
        let full = |name: &str| tf!("Матеріал: {}", name);
        let fits = |name: &str| ui.painter().layout_no_wrap(full(name), TextStyle::Button.resolve(ui.style()), Color32::PLACEHOLDER).size().x <= room;
        let label = now.map_or(tr("Вибрати матеріал…").into(), |i| full(&brief(&self.materials.own[i].name, fits)));
        // рамка — щоб було видно, що це кнопка, а не напис
        let look = ui.visuals().widgets.inactive;
        let frame = Frame::new().fill(look.weak_bg_fill).stroke(look.bg_stroke).corner_radius(7);
        let button = frame.show(ui, |ui| icons::show(ui, Icon::Material, &label, tr("Режими лазера — з матеріалу"), true, false)).inner;
        let (mut picked, mut form) = (None, None);
        Popup::menu(&button).show(|ui| {
            ui.set_min_width(270.0);
            if !self.materials.own.is_empty() {
                if ui.selectable_label(now.is_none(), tr("Без матеріалу")).clicked() {
                    picked = Some(String::new());
                }
                ui.separator();
            }
            ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for (i, m) in self.materials.own.iter().enumerate() {
                    if ui.selectable_label(now == Some(i), &m.name).clicked() {
                        picked = Some(m.name.clone());
                    }
                }
            });
            if !self.materials.own.is_empty() {
                ui.separator();
            }
            if ui.button(tr("Додати…")).clicked() {
                form = Some(self.materials.form(None));
            }
            if now.is_some() && ui.button(tr("Змінити…")).clicked() {
                form = Some(self.materials.form(now));
            }
        });
        if let Some(name) = picked {
            self.materials.chosen = name;
            self.save_settings();
        }
        if form.is_some() {
            self.materials.form = form;
        }
    }

    pub fn ask_material(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.materials.form.take() else { return };
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        let title = if form.at.is_some() { tr("Змінити матеріал") } else { tr("Новий матеріал") };
        let (answer, close) = modal(ctx, "material", title, |ui| {
            ui.label(tr("Назва"));
            let wrong = self.materials.name_problem(&form).filter(|_| self.materials.touched(&form));
            let first = input(ui, tr("Назва матеріалу"), &mut form.name, 300.0, wrong);
            let opened = !std::mem::replace(&mut form.shown, true);
            if opened {
                first.request_focus();
            }
            Grid::new("modes").num_columns(COLUMNS.len() + 1).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("");
                for title in COLUMNS {
                    ui.label(tr(title));
                }
                ui.end_row();
                for (job, row) in JOBS.iter().zip(&mut form.cells) {
                    ui.label(job.name());
                    for (c, text) in row.iter_mut().enumerate() {
                        let wrong = problem(c, text);
                        ui.vertical(|ui| input(ui, &format!("{}: {}", job.name(), tr(COLUMNS[c])), text, 90.0, wrong.as_deref()));
                    }
                    ui.end_row();
                }
            });
            form.more(ui, opened);
            ui.horizontal(|ui| {
                let mut answer = self.primary(ui, tr("Зберегти"), self.materials.ready(&form)).then_some(Answer::Save);
                if ui.button(tr("Скасувати")).clicked() {
                    answer = Some(Answer::Cancel);
                }
                if form.at.is_some() {
                    let r = ui.button(if form.sure { tr("Точно видалити?") } else { tr("Видалити") });
                    // подвійний клік — це ще не підтвердження
                    if r.clicked() && !r.double_clicked() {
                        answer = form.sure.then_some(Answer::Remove);
                        form.sure = true;
                    }
                }
                answer
            })
            .inner
        });
        match (answer, form.at) {
            (Some(Answer::Save), _) => self.materials.put(&form),
            (Some(Answer::Remove), Some(at)) => self.materials.remove(at),
            (Some(_), _) => return,
            (None, _) => {
                // випадковий клік повз вікно не повинен стерти вписані числа
                if !close || (!esc && self.materials.touched(&form)) {
                    self.materials.form = Some(form);
                }
                return;
            }
        }
        self.save_settings();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{CTRL, NONE, Window};
    use eframe::egui::{Event, PointerButton, Pos2, accesskit, pos2};

    const BUTTON: &str = "Режими лазера — з матеріалу";
    /// Найвужча бічна панель без відступів.
    const PANEL: f32 = 246.0;
    const CUT_POWER: &str = "Різати: Потужність, %";
    const CUT_SPEED: &str = "Різати: Швидкість, мм/с";

    /// Кадр із самою лише кнопкою матеріалу.
    fn menu_frame(w: &mut Window, events: Vec<Event>) -> egui::FullOutput {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Default::default(), vec2(1280.0, 800.0))), events, ..Default::default() };
        let mut out = w.ctx.run_ui(input, |ui| {
            ui.set_max_width(PANEL);
            w.app.material_button(ui);
        });
        out.textures_delta.clear();
        out
    }
    fn menu_find(w: &mut Window, name: &str) -> Option<accesskit::Rect> {
        w.ctx.enable_accesskit();
        menu_frame(w, vec![]);
        let nodes = menu_frame(w, vec![]).platform_output.accesskit_update?.nodes;
        nodes.iter().find(|(_, n)| n.label() == Some(name) && n.role() == Role::Button).and_then(|(_, n)| n.bounds())
    }
    fn menu(w: &mut Window, name: &str) {
        let b = menu_find(w, name).unwrap_or_else(|| panic!("немає «{name}»"));
        let pos: Pos2 = pos2((b.x0 + b.x1) as f32 * 0.5, (b.y0 + b.y1) as f32 * 0.5);
        menu_frame(w, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            menu_frame(w, vec![Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: NONE }]);
        }
    }
    fn retype(w: &mut Window, name: &str, text: &str) {
        w.press(name);
        w.key(CTRL, Key::A);
        w.key(NONE, Key::Backspace);
        w.text(text);
    }
    fn add(w: &mut Window, name: &str) {
        menu(w, BUTTON);
        menu(w, "Додати…");
        w.frame(vec![]);
        w.text(name);
    }
    fn names(w: &Window) -> Vec<&str> {
        w.app.materials.own.iter().map(|m| m.name.as_str()).collect()
    }
    fn mode(power: f64, speed: f64, passes: u32) -> Mode {
        Mode { power: Some(power), speed: Some(speed), passes: Some(passes), ..Mode::default() }
    }
    fn plywood() -> Material {
        Material { name: "Фанера 4 мм".into(), modes: [mode(65.5, 20.0, 2), Mode::default(), Mode { passes: None, ..mode(30.0, 200.0, 1) }] }
    }
    fn with(own: Vec<Material>) -> Window {
        let mut w = Window::new();
        w.app.materials = Materials { chosen: own[0].name.clone(), own, form: None };
        w
    }

    #[test]
    fn list_starts_empty() {
        let m = Materials::default();
        assert!(m.own.is_empty() && JOBS.iter().all(|j| m.mode(*j).is_none()));
    }

    #[test]
    fn material_is_added_and_chosen() {
        let mut w = Window::new();
        add(&mut w, "  Фанера   4 мм ");
        retype(&mut w, CUT_POWER, "65,5");
        retype(&mut w, CUT_SPEED, "20.25");
        retype(&mut w, "Гравіювати: Проходи", "3");
        w.press("Зберегти");
        assert!(!w.app.materials.open());
        assert_eq!(names(&w), ["Фанера 4 мм"]);
        let m = &w.app.materials;
        assert_eq!(m.mode(Job::Cut), Some(&Mode { power: Some(65.5), speed: Some(20.25), ..Mode::default() }));
        assert_eq!((m.mode(Job::Score), m.mode(Job::Engrave).unwrap().passes), (Some(&Mode::default()), Some(3)));
        assert_eq!((m.mode(Job::Frame), m.mode(Job::None)), (None, None));
        assert!(!w.opened().dirty(), "матеріал — не частина креслення");
    }

    #[test]
    fn list_switches_materials() {
        let mut w = with(vec![plywood(), Material { name: "Акрил".into(), ..Material::default() }]);
        menu(&mut w, BUTTON);
        menu(&mut w, "Акрил");
        assert_eq!(w.app.materials.mode(Job::Cut), Some(&Mode::default()));
    }

    #[test]
    fn material_is_changed() {
        let mut w = with(vec![plywood(), Material { name: "Акрил".into(), ..Material::default() }]);
        menu(&mut w, BUTTON);
        menu(&mut w, "Змінити…");
        retype(&mut w, "Назва матеріалу", "Фанера 6 мм");
        retype(&mut w, CUT_POWER, "80");
        retype(&mut w, "Гравіювати: Швидкість, мм/с", "");
        w.press("Зберегти");
        assert_eq!(names(&w), ["Фанера 6 мм", "Акрил"]);
        assert_eq!(w.app.materials.mode(Job::Cut), Some(&mode(80.0, 20.0, 2)), "після нової назви лишається вибраним");
        assert_eq!(w.app.materials.mode(Job::Engrave).unwrap().short(), "30 %");
    }

    #[test]
    fn removing_needs_a_second_click() {
        let mut w = with(vec![plywood()]);
        menu(&mut w, BUTTON);
        menu(&mut w, "Змінити…");
        w.press("Видалити");
        assert_eq!((names(&w).len(), w.app.materials.open()), (1, true));
        w.press("Точно видалити?");
        assert!(names(&w).is_empty() && !w.app.materials.open() && w.app.materials.mode(Job::Cut).is_none());
        // подвійний клік не видаляє
        let mut w = with(vec![plywood()]);
        w.app.materials.form = Some(w.app.materials.form(Some(0)));
        let p = w.find("Видалити").unwrap();
        w.pace = 0.02;
        w.click_at(p);
        w.click_at(p);
        assert_eq!(names(&w), ["Фанера 4 мм"]);
    }

    #[test]
    fn same_name_is_refused() {
        let mut w = with(vec![plywood()]);
        add(&mut w, "фанера  4 ММ");
        w.press("Зберегти");
        assert!(w.app.materials.open(), "вікно лишається з усім вписаним");
        assert_eq!(w.app.materials.own, [plywood()]);
        let m = &w.app.materials;
        assert_eq!(m.name_problem(m.form.as_ref().unwrap()), Some("Така назва вже є"));
        assert_eq!(m.name_problem(&m.form(Some(0))), None, "власна назва не заважає змінювати");
        retype(&mut w, "Назва матеріалу", "Фанера 6 мм");
        w.press("Зберегти");
        assert_eq!(names(&w), ["Фанера 4 мм", "Фанера 6 мм"]);
    }

    #[test]
    fn wrong_number_keeps_the_window() {
        let mut w = Window::new();
        add(&mut w, "Акрил");
        retype(&mut w, CUT_SPEED, "15");
        retype(&mut w, CUT_POWER, "120");
        w.press("Зберегти");
        let f = w.app.materials.form.as_ref().unwrap();
        assert_eq!((f.cells[0][0].as_str(), f.cells[0][1].as_str()), ("120", "15"));
        // клік повз вікно не стирає вписаного, Esc — закриває
        w.click_at(pos2(5.0, 790.0));
        assert!(w.app.materials.open());
        w.key(NONE, Key::Escape);
        w.frame(vec![]);
        assert!(!w.app.materials.open() && names(&w).is_empty());
        // порожнє вікно закриває й клік
        add(&mut w, "");
        w.click_at(pos2(5.0, 790.0));
        assert!(!w.app.materials.open());
    }

    #[test]
    fn limits() {
        for good in ["0,001", "65.5", "100", " 7 "] {
            assert_eq!(problem(0, good), None, "{good}");
        }
        for bad in ["0", "0,0001", "-5", "100,1", "абв", "NaN", "inf", "5 5", "1,2,3"] {
            assert_eq!(problem(0, bad).as_deref(), Some("Більше 0, до 100"), "{bad}");
        }
        assert_eq!((problem(1, "2000"), problem(1, "2000,5").as_deref()), (None, Some("Більше 0, до 2000")));
        for bad in ["0", "100", "1,5", "-1", "два"] {
            assert_eq!(problem(2, bad).as_deref(), Some("Ціле, 1–99"), "{bad}");
        }
        assert!((0..3).all(|c| problem(c, " ").is_none()) && problem(2, "99").is_none(), "порожнє — можна");
    }

    #[test]
    fn mode_in_one_line() {
        assert_eq!(mode(65.0, 20.0, 2).short(), "65 % · 20 мм/с · ×2");
        assert_eq!(Mode { speed: Some(12.5), ..Mode::default() }.short(), "12,5 мм/с");
        assert_eq!(Mode::default().short(), "");
    }

    #[test]
    fn min_power_and_air_are_under_more() {
        const MIN: &str = "Різати: Мін. потужність, %";
        let mut w = with(vec![plywood()]);
        menu(&mut w, BUTTON);
        menu(&mut w, "Змінити…");
        assert!(w.find(MIN).is_none(), "порожнє — згорнуте");
        w.press("Ще");
        retype(&mut w, MIN, "70");
        w.press("Зберегти");
        assert!(w.app.materials.open(), "більша за найбільшу 65,5");
        for (min, power, want) in [
            ("70", "65,5", Some("Не більше за потужність")),
            ("65,5", "65,5", None),
            ("", "", None),
            ("30", " ", Some("Спершу потужність")),
            ("0", "", Some("Більше 0, до 100")),
            ("30", "абв", None),
        ] {
            assert_eq!(min_problem(min, power).as_deref(), want, "{min} / {power}");
        }
        w.press("Ще");
        assert!(w.find(MIN).is_some(), "помилку не сховати");
        retype(&mut w, MIN, "30");
        w.press("Різати: Обдув");
        w.press("Так");
        w.press("Зберегти");
        assert!(!w.app.materials.open());
        let m = *w.app.materials.mode(Job::Cut).unwrap();
        assert_eq!(m, Mode { min: Some(30.0), air: Some(true), ..mode(65.5, 20.0, 2) });
        assert_eq!(m.short(), "30–65,5 % · 20 мм/с · ×2");
        assert_eq!(w.app.materials.mode(Job::Engrave).unwrap().air, None);
        // вписане видно одразу
        menu(&mut w, BUTTON);
        menu(&mut w, "Змінити…");
        assert!(w.find(MIN).is_some());
    }

    #[test]
    fn material_is_unchosen() {
        let mut w = with(vec![plywood()]);
        menu(&mut w, BUTTON);
        menu(&mut w, "Без матеріалу");
        assert_eq!((w.app.materials.mode(Job::Cut), names(&w).len()), (None, 1));
        assert!(Materials::parse(&w.app.materials.text()).current().is_none());
    }

    #[test]
    fn ready_says_what_is_missing() {
        let full = Ready { power: 65.0, min: 65.0, speed: 20.0, passes: 1, air: None };
        assert_eq!(Mode { passes: None, ..mode(65.0, 20.0, 1) }.ready(), Ok(full));
        assert_eq!(Mode { min: Some(30.0), air: Some(false), ..mode(65.0, 20.0, 3) }.ready(), Ok(Ready { min: 30.0, passes: 3, air: Some(false), ..full }));
        assert_eq!(Mode::default().ready(), Err("Впишіть потужність і швидкість"));
        assert_eq!(Mode { power: None, ..mode(65.0, 20.0, 1) }.ready(), Err("Впишіть потужність"));
        assert_eq!(Mode { speed: None, ..mode(65.0, 20.0, 1) }.ready(), Err("Впишіть швидкість"));
        assert_eq!(Mode { min: Some(70.0), ..mode(65.0, 20.0, 1) }.ready(), Err("Мін. потужність більша за найбільшу"));
    }

    #[test]
    fn old_new_and_future_settings_are_read() {
        let old = "65,5/20/2 // 30/200/ Фанера 4 мм";
        assert_eq!(Material::parse(old), Some(plywood()));
        assert_eq!(plywood().text(), format!("own_material={old}\n"), "без нових значень рядок такий, як був");
        let mut m = plywood();
        m.modes[0] = Mode { min: Some(30.5), air: Some(true), ..m.modes[0] };
        m.modes[1].air = Some(false);
        m.modes[2].min = Some(5.0);
        assert_eq!(m.text(), "own_material=65,5/20/2/min=30,5/air=on ///air=off 30/200//min=5 Фанера 4 мм\n");
        assert_eq!(Materials::parse(&m.text()).own, [m]);
        let full = Mode { min: Some(30.0), air: Some(true), ..mode(65.0, 20.0, 2) };
        for (word, want) in [
            ("65/20/2/min=30/fan=7/air=on/x=", full),
            ("65/20/2/min=abc/air=maybe", mode(65.0, 20.0, 2)),
            ("650/20/2/min=30/air=on", Mode { power: None, ..full }),
            // зсув: краще порожньо, ніж хибна потужність
            ("20/2", Mode::default()),
            ("65//20/2", Mode::default()),
            ("65/20/2/30/on", Mode::default()),
            ("20/2/min=30/air=on", Mode { power: Some(20.0), speed: Some(2.0), air: Some(true), ..Mode::default() }),
        ] {
            assert_eq!(Material::parse(&format!("{word} // 30/200/ Дуб")).map(|m| (m.modes[0], m.modes[2], m.name)), Some((want, plywood().modes[2], "Дуб".into())), "{word}");
        }
    }

    #[test]
    fn long_name_keeps_the_button_narrow() {
        let name = format!("{} 4 мм", "Ш".repeat(35));
        assert_eq!(brief(&name, |s| s.chars().count() <= 12), "ШШШШШ… 4 мм");
        assert_eq!((brief("Дуб", |_| true), brief("Дуб", |_| false)), ("Дуб".into(), String::new()));
        let mut w = with(vec![Material { name, ..Material::default() }]);
        let b = menu_find(&mut w, BUTTON).unwrap();
        assert!(b.x1 - b.x0 <= PANEL as f64, "ширша за панель: {}", b.x1 - b.x0);
    }

    #[test]
    fn settings_survive_restart() {
        let path = std::env::temp_dir().join(format!("rizak-materials-{}.txt", std::process::id()));
        let start = || App::new(&egui::Context::default(), None).remember(Some(path.clone()));
        let mut app = start();
        for name in ["Фанера = 4/5 мм", " Акрил\r\n\tматовий\u{2028}", "material=5"] {
            let form = Form { name: name.into(), cells: plywood().modes.map(|m| m.cells()), ..Form::default() };
            app.materials.put(&form);
        }
        app.materials.chosen = "Акрил матовий".into();
        app.save_settings();
        let again = start();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(again.materials.own, app.materials.own);
        assert_eq!(again.materials.own.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["Фанера = 4/5 мм", "Акрил матовий", "material=5"]);
        assert_eq!(again.materials.mode(Job::Cut), Some(&mode(65.5, 20.0, 2)));
        assert_eq!((again.canvas.set.desk, again.error), (app.canvas.set.desk, None), "решта налаштувань на місці");
    }

    #[test]
    fn broken_settings_are_ignored() {
        for bad in ["", "own_material=", "own_material=65/20/2 // Назва", "own_material=// // //", "own_material=65 // // Назва", "=\n==="] {
            assert!(Materials::parse(bad).own.is_empty(), "{bad}");
        }
        let m = Materials::parse("material=Нема\nown_material=650/20/2 x/-1/0 NaN/inf/1,5 Дуб\nсміття\nown_material=1/1/1 // // дуб\n own_material = 5,5/7/1 // // Бук \r\n");
        assert_eq!(m.own.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["Дуб", "Бук"]);
        assert_eq!(m.own[0].modes, [Mode { power: None, ..mode(1.0, 20.0, 2) }, Mode::default(), Mode::default()], "хибна потужність — порожньо, а не найближча");
        assert_eq!((m.own[1].modes[0], m.mode(Job::Cut)), (mode(5.5, 7.0, 1), None));
    }

    #[test]
    fn foreign_change_keeps_the_open_window() {
        let path = std::env::temp_dir().join(format!("rizak-material-form-{}.txt", std::process::id()));
        let acrylic = || Material { name: "Акрил".into(), ..Material::default() };
        let start = || App::new(&egui::Context::default(), None).remember(Some(path.clone()));
        let mut w = with(vec![acrylic(), plywood()]);
        w.app = App::new(&w.ctx, None).remember(Some(path.clone()));
        w.app.materials.own = vec![acrylic(), plywood()];
        w.app.materials.chosen = plywood().name;
        w.app.save_settings();
        menu(&mut w, BUTTON);
        menu(&mut w, "Змінити…");
        retype(&mut w, CUT_POWER, "77");
        // інше вікно прибрало матеріал перед цим: номер зсунувся
        let mut other = start();
        other.materials.remove(0);
        other.save_settings();
        w.app.save_settings();
        let f = w.app.materials.form.as_ref().unwrap();
        assert_eq!((f.at, f.cells[0][0].as_str(), names(&w)), (Some(0), "77", vec!["Фанера 4 мм"]));
        // а тепер і той, який змінюють
        w.press("Видалити");
        other.materials.remove(0);
        other.save_settings();
        w.app.save_settings();
        let f = w.app.materials.form.as_ref().unwrap();
        assert_eq!((f.at, f.sure, f.cells[0][0].as_str()), (None, false, "77"));
        w.press("Зберегти");
        let again = start();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((names(&w), again.materials.own), (vec!["Фанера 4 мм"], w.app.materials.own.clone()));
        assert_eq!(w.app.materials.mode(Job::Cut), Some(&mode(77.0, 20.0, 2)));
    }
}

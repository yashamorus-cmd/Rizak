//! Перегляд шляху променя: що, в якому порядку й приблизно як довго робитиме верстат. Креслення тут не змінюється.
use crate::app::{App, Event, Slot};
use crate::canvas::{Film, plate, to_screen};
use crate::gpu::Look;
use crate::jobs::Job;
use crate::props::{anchors, side_name};
use crate::scene::{Mesh, touches};
use crate::theme::{self, Palette};
use eframe::egui::{self, Align, Align2, Color32, Key, Layout, Modifiers, Popup, Pos2, Rect, Shape, Slider, Stroke, StrokeKind, WidgetInfo, pos2, vec2};
use rizak_core::{Anchor, Bounds, Document, LaserMode, LayerJob, Leads, Pt, Task, pt, task, tf, tr};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

/// Більше холостих ходів пунктиром — уже суцільна пляма, а кадр гальмує.
const MAX_DASHED: usize = 1500;
const MAX_NUMBERS: usize = 300;
/// Контур, менший за це на екрані, точок, номера не дістає.
const NUMBERED: f32 = 24.0;
/// Так пишуть зразки RDWorks: координати ростуть від лівого верхнього кута роботи. Інших точок старту запис не вміє.
const FILE_START: (Anchor, Anchor) = (Anchor::Min, Anchor::Max);
/// З чого рахували шлях; змінилося — рахуємо знову.
#[derive(Clone)]
struct Source {
    doc: Arc<Document>,
    visible: Vec<bool>,
    layers: Vec<Option<LayerJob>>,
    field: Option<Pt>,
    anchor: (Anchor, Anchor),
}

impl Source {
    fn same(&self, o: &Source) -> bool {
        Arc::ptr_eq(&self.doc, &o.doc) && (&self.visible, &self.layers, self.field, self.anchor) == (&o.visible, &o.layers, o.field, o.anchor)
    }
}

/// Один прохід без вимикання променя.
struct Beam {
    stage: usize,
    /// Котрий у своєму етапі.
    nth: usize,
    /// Котрим відрізком сітки починається й скільки їх.
    first: usize,
    count: usize,
    /// Довжина всього шляху разом із ним, мм.
    end: f64,
    bounds: Bounds,
}

/// Шлях, готовий до показу.
pub struct Route {
    pub task: Task,
    strokes: Vec<Beam>,
    burn: Arc<Mesh>,
    idle: Arc<Mesh>,
}

pub struct Preview {
    pub on: bool,
    /// Точка габариту, з якої верстат стартує.
    anchor: (Anchor, Anchor),
    /// Скільки міліметрів різу вже пройдено; None — увесь шлях.
    at: Option<f64>,
    /// Шлях, який людина зараз підтверджує для запису у файл станка.
    pub recording: Option<Arc<Route>>,
    /// Людина позначила, що знає: файл на станку не перевірено. Діє лише на одне вікно запису.
    pub consent: bool,
    /// Назва щойно записаного файла станка.
    pub saved: Option<String>,
    ready: Option<(Source, Result<Arc<Route>, String>)>,
}

impl Default for Preview {
    fn default() -> Preview {
        Preview { on: false, anchor: FILE_START, at: None, recording: None, consent: false, saved: None, ready: None }
    }
}

impl Route {
    fn new(task: Task) -> Route {
        let origin = task.bounds.center();
        let near = |p: Pt| [(p.x - origin.x) as f32, (p.y - origin.y) as f32];
        let (mut points, mut hops, mut strokes, mut end, mut pos) = (vec![], vec![], vec![], 0.0, task.origin);
        for (stage, s) in task.stages.iter().enumerate() {
            for (nth, line) in s.strokes.iter().enumerate() {
                let first = points.len() / 2;
                for w in line.windows(2) {
                    end += w[0].dist(w[1]);
                    points.extend([near(w[0]), near(w[1])]);
                }
                hops.extend([near(pos), near(line[0])]);
                pos = line[line.len() - 1];
                let bounds = Bounds::of(line.iter().copied()).unwrap_or(task.bounds);
                strokes.push(Beam { stage, nth, first, count: line.len() - 1, end, bounds });
            }
        }
        Route { burn: Arc::new(Mesh::whole(origin, points, vec![])), idle: Arc::new(Mesh::whole(origin, hops, vec![])), strokes, task }
    }

    fn length(&self) -> f64 {
        self.strokes.last().map_or(0.0, |s| s.end)
    }
    fn line(&self, n: usize) -> &[Pt] {
        let s = &self.strokes[n];
        &self.task.stages[s.stage].strokes[s.nth]
    }
    /// Де промінь, пройшовши at мм: котрий прохід, скільки відрізків сітки позаду й точка.
    fn spot(&self, at: f64) -> (usize, usize, Pt) {
        let n = self.strokes.partition_point(|s| s.end < at).min(self.strokes.len() - 1);
        let line = self.line(n);
        let mut left = at - if n == 0 { 0.0 } else { self.strokes[n - 1].end };
        for (i, w) in line.windows(2).enumerate() {
            let d = w[0].dist(w[1]);
            if left <= d {
                return (n, self.strokes[n].first + i, w[0] + (w[1] - w[0]) * (left / d.max(1e-12)).clamp(0.0, 1.0));
            }
            left -= d;
        }
        (n, self.strokes[n].first + self.strokes[n].count, line[line.len() - 1])
    }
}

/// «45 с», «12 хв 40 с», «1 год 5 хв».
fn spell(seconds: f64) -> String {
    let s = seconds.round().max(1.0) as u64;
    match (s / 3600, s / 60 % 60, s % 60) {
        (0, 0, s) => tf!("{} с", s),
        (0, m, 0) => tf!("{} хв", m),
        (0, m, s) => tf!("{} хв {} с", m, s),
        (h, 0, _) => tf!("{} год", h),
        (h, m, _) => tf!("{} год {} хв", h, m),
    }
}

impl App {
    /// Що робити з кожним шаром. Без роботи, сховане й вимкнене людиною — нічого.
    pub fn layer_jobs(&self) -> Vec<Option<LayerJob>> {
        let Some(o) = &self.opened else { return vec![] };
        self.all_jobs().into_iter().zip(self.sent()).zip(&o.visible).map(|((job, sent), on)| job.filter(|_| sent && *on)).collect()
    }

    /// Чи не вимкнула людина вивід кольору кожного шару.
    fn sent(&self) -> Vec<bool> {
        self.opened.as_ref().map_or(vec![], |o| o.doc().layers.iter().map(|l| !self.jobs.skipped(l.color)).collect())
    }

    /// Що робив би верстат із кожним шаром, якби його виводили. Без роботи — нічого.
    fn all_jobs(&self) -> Vec<Option<LayerJob>> {
        let Some(o) = &self.opened else { return vec![] };
        let job = |l: &rizak_core::Layer| {
            let job = self.jobs.of(l.color);
            if matches!(job, Job::Frame | Job::None) {
                return None;
            }
            let ready = self.materials.mode(job).and_then(|m| m.ready().ok());
            let mode = ready.map(|m| LaserMode { power: m.power, min_power: m.min, speed: m.speed, passes: m.passes, air: m.air });
            // відхід є лише там, де ріжуть наскрізь
            let leads = if job == Job::Cut { self.leads.leads() } else { Leads::default() };
            Some(LayerJob { mode, turn: self.jobs.turn(l.color).unwrap_or(u32::MAX), through: job == Job::Cut, leads })
        };
        o.doc().layers.iter().map(job).collect()
    }

    /// Непорожні шари, які не потраплять у завдання: колір, чому, скільки фігур.
    pub fn left_out(&self) -> Vec<([u8; 3], String, usize)> {
        let Some(o) = &self.opened else { return vec![] };
        let jobs = self.layer_jobs();
        let why = |l: usize, color| match self.jobs.of(color) {
            _ if !o.visible[l] => tr("сховано"),
            Job::None => tr("без роботи"),
            Job::Frame => tr("рамка аркуша"),
            _ => tr("без виводу"),
        };
        let layers = o.doc().layers.iter().enumerate().filter(|(l, _)| jobs[*l].is_none() && !o.scene.layers[*l].is_empty());
        layers.map(|(l, layer)| (layer.color, format!("{} — {}", layer.name, why(l, layer.color)), o.scene.layers[l].len())).collect()
    }

    /// Роботи, які є в кресленні, але з якими щось не так.
    fn unset(&self, wrong: impl Fn(&LayerJob) -> bool) -> Vec<&'static str> {
        let Some(o) = &self.opened else { return vec![] };
        let mut names = vec![];
        for (l, j) in self.layer_jobs().iter().enumerate().filter(|(l, _)| !o.scene.layers[*l].is_empty()) {
            let name = self.jobs.of(o.doc().layers[l].color).name();
            if j.as_ref().is_some_and(&wrong) && !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    fn source(&self) -> Option<Source> {
        let o = self.opened.as_ref()?;
        let desk = &self.canvas.set.desk;
        // різ, якого зараз не виводимо, іде в завдання схованим: за ним ядро бачить, де деталь, а де отвір
        Some(Source {
            doc: o.doc().clone(),
            visible: o.visible.iter().zip(self.sent()).map(|(on, sent)| *on && sent).collect(),
            layers: self.all_jobs(),
            field: desk.show.then(|| pt(desk.width, desk.height)),
            anchor: self.preview.anchor,
        })
    }

    /// Шлях для теперішнього креслення; None — ще рахується.
    pub fn route(&self) -> Option<&Result<Arc<Route>, String>> {
        let (now, (source, result)) = (self.source()?, self.preview.ready.as_ref()?);
        source.same(&now).then_some(result)
    }

    pub fn toggle_preview(&mut self) {
        self.preview.on = !self.preview.on && self.opened.is_some();
        self.preview.at = None;
        if self.preview.on {
            self.canvas.cancel();
            if let Some(o) = &mut self.opened {
                o.select(vec![]);
            }
        } else {
            self.preview.ready = None;
        }
    }

    /// Рахує шлях, якщо його показано, а він застарів.
    pub fn refresh_route(&mut self, ctx: &egui::Context) {
        if !self.preview.on || self.runs(Slot::Route) || self.route().is_some() {
            return;
        }
        let Some(s) = self.source() else { return };
        self.background(ctx, Slot::Route, tr("Рахую шлях…"), move || {
            let mut doc = (*s.doc).clone();
            doc.layers.iter_mut().zip(&s.visible).for_each(|(l, on)| l.visible = *on);
            let result = task(&doc, &s.layers, s.field, s.anchor).map(|t| Arc::new(Route::new(t)));
            Event::Done(Box::new(move |app| {
                app.preview.saved = None;
                app.preview.ready = Some((s, result));
            }))
        });
    }

    /// Чому файл станка ще не записати; None — усе готове.
    pub fn trouble(&self) -> Option<String> {
        let Some(route) = self.route() else { return Some(tr("Рахую шлях…").into()) };
        if let Err(e) = route {
            return Some(e.clone());
        }
        // без поля нема з чим звірити межі, а голова вдариться в край
        if !self.canvas.set.desk.show {
            return Some(tr("Увімкніть поле станка").into());
        }
        if self.preview.anchor != FILE_START {
            return Some(tf!("Для .rd старт — лише {}", side_name(FILE_START)));
        }
        if self.materials.mode(Job::Cut).is_none() {
            return Some(tr("Виберіть матеріал").into());
        }
        let list = |names: Vec<&str>, what: &str| (!names.is_empty()).then(|| tf!(what, names.join(", ")));
        let air = |j: &LayerJob| j.mode.is_some_and(|m| m.air.is_none());
        list(self.unset(|j| j.mode.is_none()), "Режим не вписано: {}").or_else(|| list(self.unset(air), "Обдув не вказано: {}"))
    }

    pub fn drawn(&self) -> Option<Arc<Route>> {
        self.route()?.as_ref().ok().cloned()
    }
    /// На початок котрогось проходу; за останнім — кінець шляху.
    fn go_to(&mut self, r: &Route, n: usize) {
        self.preview.at = (n < r.strokes.len()).then(|| r.strokes[n].end);
    }

    pub fn preview_keys(&mut self, ctx: &egui::Context) {
        let Some(r) = self.drawn() else { return };
        let now = r.spot(self.preview.at.unwrap_or(r.length())).0;
        let steps = [(Modifiers::SHIFT, 10), (Modifiers::NONE, 1)];
        let pressed = |m, k| ctx.input_mut(|i| i.consume_key(m, k));
        for (m, by) in steps {
            if pressed(m, Key::ArrowLeft) {
                self.go_to(&r, now.saturating_sub(by));
            } else if pressed(m, Key::ArrowRight) {
                self.go_to(&r, now + by);
            }
        }
        if pressed(Modifiers::NONE, Key::Home) {
            self.preview.at = Some(0.0);
        } else if pressed(Modifiers::NONE, Key::End) {
            self.preview.at = None;
        }
    }

    /// Смуга під полотном.
    pub fn preview_bar(&mut self, ui: &mut egui::Ui) {
        let p = theme::of(ui);
        let route = self.drawn();
        ui.horizontal(|ui| {
            ui.label(tr("Шлях"));
            let Some(r) = &route else { return drop(ui.add_enabled(false, Slider::new(&mut 0.0, 0.0..=1.0).show_value(false))) };
            let (total, mut at) = (r.length(), self.preview.at.unwrap_or(r.length()));
            let now = r.spot(at).0;
            // шлях малюємо раз, а станок пройде його стільки разів
            let passes = r.task.stages[r.strokes[now].stage].mode.map_or(1, |m| m.passes);
            let times = if passes > 1 { format!(" · ×{passes}") } else { String::new() };
            let count = tf!("{} з {}{}", now + 1, r.strokes.len(), times);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(count);
                ui.spacing_mut().slider_width = (ui.available_width() - 8.0).max(80.0);
                let s = ui.add(Slider::new(&mut at, 0.0..=total).show_value(false));
                s.widget_info(|| WidgetInfo::slider(true, at, tr("Шлях")));
                if s.changed() {
                    self.preview.at = (at < total).then_some(at);
                }
            });
        });
        ui.horizontal(|ui| {
            let trouble = self.trouble();
            match self.route() {
                None => {
                    ui.spinner();
                    ui.label(tr("Рахую шлях…"));
                }
                Some(Err(e)) => drop(ui.colored_label(p.bad, e)),
                Some(Ok(r)) => {
                    if let Some(t) = &trouble {
                        ui.colored_label(p.weak, t);
                    } else if let Some(name) = &self.preview.saved {
                        ui.colored_label(p.good, tf!("Записано: {}", name)).on_hover_text(tr("Перший запуск — з вимкненим лазером"));
                        // назву вибирала людина, тож лише радимо
                        if let Some(d) = Path::new(name).file_stem().and_then(|s| rizak_rd::name::doubt(&s.to_string_lossy())) {
                            ui.colored_label(p.weak, d);
                        }
                    }
                    let time = r.task.burn_seconds().map(|s| tf!("Приблизно {}, без холостого ходу", spell(s)));
                    ui.label(time.unwrap_or_default()).on_hover_text(tr("Без розгону й гальмування: насправді довше"));
                }
            }
            if let Some(r) = &route {
                if r.task.early > 0 {
                    let text = tf!("Контур раніше за отвір: {}", r.task.early);
                    ui.colored_label(p.bad, text).on_hover_text(tr("Деталь може зсунутися. Змініть чергу або впорядкуйте"));
                }
                if r.task.doubled > 0 {
                    ui.colored_label(p.bad, tf!("Дублів: {}", r.task.doubled)).on_hover_text(tr("Промінь пройде там двічі. Прибрати — вкладка «Перевірка»"));
                }
                if r.task.dots > 0 {
                    ui.colored_label(p.weak, tf!("Точок пропущено: {}", r.task.dots));
                }
                if r.task.tight > 0 {
                    let why = tr("Вхід чи перемички не вмістилися, або контур зібрано з окремих ліній, або поруч незамкнений різ");
                    ui.colored_label(p.bad, tf!("Без входу чи перемичок: {}", r.task.tight)).on_hover_text(why);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(tr("Закрити")).on_hover_text(tr("Esc або F5")).clicked() {
                    self.toggle_preview();
                }
                let free = trouble.is_none() && !self.runs(Slot::File);
                let button = ui.add_enabled(free, egui::Button::new(tr(".rd (проба)")));
                if button.on_hover_text(tr("Файл для станка")).on_disabled_hover_text(trouble.unwrap_or_default()).clicked() {
                    self.preview.recording = self.drawn();
                }
                let b = ui.button(tf!("Старт: {}", side_name(self.preview.anchor))).on_hover_text(tr("Де на роботі стоїть голова на старті"));
                Popup::menu(&b).show(|ui| anchors(ui, &mut self.preview.anchor, tr("Звідси стартує голова")));
            });
        });
    }

    /// Полотно в режимі перегляду.
    pub fn preview_canvas(&mut self, ui: &mut egui::Ui) {
        let (p, route) = (theme::of(ui), self.drawn());
        let Some(o) = &mut self.opened else { return };
        let Some(route) = route else { return drop(self.canvas.watch(ui, o, None)) };
        let layers = o.doc().layers.clone();
        let ink = |stage: usize| p.layer(layers[route.task.stages[stage].layers[0]].color);
        let (now, done, beam) = route.spot(self.preview.at.unwrap_or(route.length()));
        let part = |from: usize, to: usize| (2 * from as i32, 2 * to.saturating_sub(from) as i32);
        let (mut rest, mut past): (Vec<_>, Vec<_>) = (vec![], vec![]);
        for run in route.strokes.chunk_by(|a, b| a.stage == b.stage) {
            let (first, last) = (run[0].first, run.last().map_or(0, |s| s.first + s.count));
            let split = done.clamp(first, last);
            past.push((ink(run[0].stage), part(first, split)));
            rest.push((ink(run[0].stage).gamma_multiply(0.45), part(split, last)));
        }
        let drawn = |d: Vec<(Color32, (i32, i32))>| d.into_iter().filter(|d| d.1.1 > 0).collect::<Vec<_>>();
        // чотири проходи товстої лінії загальмували б стару відеокарту
        let look = if route.burn.points.len() > 100_000 { Look::Lines } else { Look::Thick };
        let dashed = now < MAX_DASHED;
        let hops = if dashed { vec![] } else { vec![(p.weak.gamma_multiply(0.5), part(0, now + 1))] };
        let films = vec![
            Film { mesh: route.idle.clone(), draws: hops, look: Look::Lines },
            Film { mesh: route.burn.clone(), draws: drawn(rest), look: Look::Lines },
            Film { mesh: route.burn.clone(), draws: drawn(past), look },
        ];
        let (painter, r, v) = self.canvas.watch(ui, o, Some(films));
        let screen = |q: Pt| to_screen(&v, r, q);
        if dashed {
            let mut pos = route.task.origin;
            for n in 0..=now {
                let line = route.line(n);
                hop(&painter, screen(pos), screen(line[0]), r, p);
                pos = line[line.len() - 1];
            }
        }
        numbers(&painter, &route, now, r, screen, v.region(r.width() as f64, r.height() as f64, 1.0), p);
        let start = Rect::from_center_size(screen(route.task.origin), vec2(10.0, 10.0));
        painter.rect_stroke(start, 0.0, Stroke::new(2.0, p.accent), StrokeKind::Middle);
        painter.text(start.left_bottom() + vec2(0.0, 3.0), Align2::LEFT_TOP, tr("Старт"), egui::FontId::proportional(13.0), p.accent);
        let b = screen(beam);
        painter.circle_stroke(b, 5.0, Stroke::new(2.0, p.accent));
        painter.hline(b.x - 9.0..=b.x + 9.0, b.y, Stroke::new(1.0, p.accent));
        painter.vline(b.x, b.y - 9.0..=b.y + 9.0, Stroke::new(1.0, p.accent));
    }
}

/// Холостий хід: пунктир, а на довгому — ще й стрілка.
fn hop(painter: &egui::Painter, a: Pos2, b: Pos2, r: Rect, p: &Palette) {
    let long = a.distance(b);
    if long < 2.0 || !Rect::from_two_pos(a, b).intersects(r) {
        return;
    }
    // сильно наближений відрізок тягнеться далеко за екран: пунктир на мільйони рисок завісив би вікно
    if long > 20_000.0 {
        painter.line_segment([a, b], Stroke::new(1.0, p.weak));
        return;
    }
    painter.extend(Shape::dashed_line(&[a, b], Stroke::new(1.0, p.weak), 5.0, 4.0));
    if long > 40.0 {
        let (mid, along) = (a + (b - a) * 0.5, (b - a).normalized());
        let side = along.rot90() * 4.0;
        painter.add(Shape::convex_polygon(vec![mid + along * 5.0, mid - along * 4.0 + side, mid - along * 4.0 - side], p.weak, Stroke::NONE));
    }
}

/// Номери проходів біля їхнього початку, без накладання; теперішній — завжди.
fn numbers(painter: &egui::Painter, route: &Route, now: usize, r: Rect, screen: impl Fn(Pt) -> Pos2, see: Bounds, p: &Palette) {
    let (mut taken, mut shown) = (HashSet::new(), 0);
    let mut show = |n: usize, must: bool| {
        let at = screen(route.line(n)[0]) + vec2(0.0, -12.0);
        let (x, y) = ((at.x / 40.0) as i32, (at.y / 24.0) as i32);
        let free = !(-1..=1).any(|i| (-1..=1).any(|j| taken.contains(&(x + i, y + j))));
        if r.contains(at) && (free || must) {
            taken.insert((x, y));
            shown += 1;
            plate(painter, pos2(at.x, at.y), Align2::CENTER_BOTTOM, (n + 1).to_string(), 12.5, p, if must { p.accent } else { p.border });
        }
        shown < MAX_NUMBERS
    };
    show(now, true);
    for (n, s) in route.strokes.iter().enumerate().filter(|(n, s)| *n != now && touches(s.bounds, see)) {
        let (a, b) = (screen(s.bounds.min), screen(s.bounds.max));
        if (b.x - a.x).max(a.y - b.y) >= NUMBERED && !show(n, false) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{NONE, Window};
    use rizak_core::Shape;

    /// Квадрат на шарі різу й дві лінії гравіювання; матеріал — на вибір.
    fn window(material: &str) -> Window {
        let mut w = Window::new();
        let rect = Shape::rect(pt(10.0, 10.0), pt(60.0, 60.0)).unwrap();
        w.opened().create(rect);
        w.opened().active = 2;
        w.opened().create(Shape::Line { a: pt(20.0, 20.0), b: pt(50.0, 20.0) });
        w.opened().create(Shape::Line { a: pt(50.0, 30.0), b: pt(20.0, 30.0) });
        w.app.materials = crate::materials::Materials::parse(material);
        w.home();
        w.key(NONE, Key::F5);
        w.settle();
        w
    }
    const PLY: &str = "material=Проба\nown_material=60/20/1 // 30/100/1 Проба\n";

    #[test]
    fn path_follows_the_turns() {
        let mut w = window(PLY);
        let r = w.app.drawn().unwrap();
        assert_eq!((r.strokes.len(), r.length(), r.task.origin), (3, 260.0, pt(10.0, 60.0)));
        // гравіювання — першим; 60 мм на 100 мм/с і 200 мм на 20 мм/с
        assert_eq!(r.line(0), [pt(20.0, 20.0), pt(50.0, 20.0)]);
        assert!((r.task.burn_seconds().unwrap() - 10.6).abs() < 1e-9);
        assert!(w.opened().selected.is_empty());
        assert_eq!(r.spot(15.0), (0, 0, pt(35.0, 20.0)));
        assert_eq!(r.spot(30.0).0, 0);
        assert_eq!(r.spot(31.0), (1, 1, pt(49.0, 30.0)));
        assert_eq!(r.spot(260.0), (2, 5, pt(10.0, 10.0)));
    }

    #[test]
    fn arrows_walk_along_the_path_and_do_not_move_the_drawing() {
        let mut w = window(PLY);
        let before = w.shapes();
        w.key(NONE, Key::ArrowLeft);
        assert_eq!(w.app.preview.at, Some(60.0));
        w.key(NONE, Key::Home);
        assert_eq!(w.app.preview.at, Some(0.0));
        w.key(NONE, Key::ArrowRight);
        assert_eq!(w.app.preview.at, Some(60.0));
        w.key(NONE, Key::End);
        assert_eq!(w.app.preview.at, None);
        w.key(NONE, Key::Delete);
        w.key(crate::testing::CTRL, Key::Z);
        w.key(crate::testing::CTRL, Key::A);
        assert_eq!((w.shapes(), w.opened().selected.len()), (before, 0));
        w.key(NONE, Key::Escape);
        assert!(!w.app.preview.on && w.app.preview.ready.is_none());
        w.key(crate::testing::CTRL, Key::Z);
        assert_eq!(w.shapes().len(), 2);
    }

    /// Зміна роботи, черги чи поля одразу видна на шляху.
    #[test]
    fn path_is_never_stale() {
        let mut w = window(PLY);
        let cut = w.doc().layers[0].color;
        w.app.jobs.set_skipped(cut, true);
        w.settle();
        w.settle();
        assert_eq!(w.app.drawn().unwrap().strokes.len(), 2);
        w.app.canvas.set.desk.width = 40.0;
        w.settle();
        w.settle();
        assert_eq!(w.app.route().unwrap().as_ref().err().unwrap(), "Креслення виходить за межі поля");
        w.app.canvas.set.desk.width = 200.0;
        w.settle();
        w.settle();
        w.press("Старт: ліворуч угорі");
        w.press("праворуч унизу");
        w.settle();
        w.settle();
        assert_eq!(w.app.drawn().unwrap().task.origin, pt(50.0, 20.0));
    }

    #[test]
    fn without_a_mode_the_path_is_shown_but_unset() {
        let w = window("");
        assert!(w.app.drawn().unwrap().task.stages.iter().all(|s| s.mode.is_none()));
        assert_eq!(w.app.unset(|j| j.mode.is_none()), ["Різати", "Гравіювати"]);
        let w = window("material=Проба\nown_material=60/20/1 // // Проба\n");
        assert_eq!(w.app.unset(|j| j.mode.is_none()), ["Гравіювати"]);
    }

    #[test]
    fn time_in_words() {
        let words = [0.2, 45.0, 60.0, 760.0, 3600.0, 3900.4].map(spell);
        assert_eq!(words, ["1 с", "45 с", "1 хв", "12 хв 40 с", "1 год", "1 год 5 хв"]);
    }
}

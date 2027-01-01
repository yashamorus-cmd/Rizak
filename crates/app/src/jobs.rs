//! Що верстат робить лініями кожного кольору (ріже, надрізає чи гравіює) і в якій черзі, а що пропускає. До документа не належить.
use crate::app::App;
use crate::props::field;
use crate::theme;
use eframe::egui::{self, Checkbox, ComboBox, RichText, Role, Sense, Stroke, TextStyle, WidgetInfo, vec2};
use rizak_core::{Document, color_name, tf, tr};

type Rgb = [u8; 3];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Job {
    Cut,
    Score,
    Engrave,
    Frame,
    None,
}

/// Робота, її назва й слово у файлі налаштувань.
const JOBS: [(Job, &str, &str); 5] = [
    (Job::Cut, "Різати", "cut"),
    (Job::Score, "Недоріз", "score"),
    (Job::Engrave, "Гравіювати", "engrave"),
    (Job::Frame, "Рамка аркуша", "frame"),
    (Job::None, "Не вказано", "none"),
];
const SEND: &str = "Виводити";
const MAX_TURN: u32 = 99;
/// «Без номера» у файлі налаштувань.
const NO_TURN: &str = "none";
const MAX_NAME: usize = 24;
/// Легенда, точок екрана: риска кольору, проміжок і місце для «ще N».
const LINE: f32 = 18.0;
const GAP: f32 = 7.0;
const MORE: f32 = 50.0;

impl Job {
    /// Порожньо — роботу не вказано.
    pub fn name(self) -> &'static str {
        JOBS.iter().find(|j| j.0 == self && self != Job::None).map_or("", |j| tr(j.1))
    }
}

/// Лише те, що вибрала людина; решта — за назвою кольору.
#[derive(Default)]
pub struct Jobs {
    works: Vec<(Rgb, Job)>,
    /// None — людина прибрала номер.
    turns: Vec<(Rgb, Option<u32>)>,
    /// Кольори, які на верстат не виводимо.
    skips: Vec<Rgb>,
}

/// Номер черги з тексту; порожньо — без номера. None — це не номер.
fn turn(text: &str) -> Option<Option<u32>> {
    let text = text.trim();
    if text.is_empty() { Some(None) } else { text.parse().ok().filter(|n| (1..=MAX_TURN).contains(n)).map(Some) }
}

fn rgb(hex: &str) -> Option<Rgb> {
    let c = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6 && !hex.starts_with('+'))?;
    let [_, r, g, b] = c.to_be_bytes();
    Some([r, g, b])
}

impl Jobs {
    pub fn of(&self, color: Rgb) -> Job {
        // так пофарбовані справжні креслення, на яких перевіряємо Rizak
        self.works.iter().find(|j| j.0 == color).map_or_else(
            || match color_name(color) {
                "чорний" | "сірий" => Job::Cut,
                "зелений" => Job::Score,
                "помаранчевий" => Job::Engrave,
                _ => Job::None,
            },
            |j| j.1,
        )
    }
    fn set(&mut self, color: Rgb, job: Job) {
        self.works.retain(|j| j.0 != color);
        self.works.push((color, job));
    }

    /// Яким за чергою робити цей колір. Без вибору людини: гравіювання, недоріз, різ — щоб деталь не випала раніше.
    pub fn turn(&self, color: Rgb) -> Option<u32> {
        self.turns.iter().find(|t| t.0 == color).map_or_else(
            || match self.of(color) {
                Job::Engrave => Some(1),
                Job::Score => Some(2),
                Job::Cut => Some(3),
                Job::Frame | Job::None => None,
            },
            |t| t.1,
        )
    }
    fn set_turn(&mut self, color: Rgb, turn: Option<u32>) {
        self.turns.retain(|t| t.0 != color);
        self.turns.push((color, turn));
    }
    /// Черга кожного шару; без номера — останні.
    pub fn turns(&self, doc: &Document) -> Vec<u32> {
        doc.layers.iter().map(|l| self.turn(l.color).unwrap_or(u32::MAX)).collect()
    }

    /// Чи не виводити цей колір на верстат.
    pub fn skipped(&self, color: Rgb) -> bool {
        self.skips.contains(&color)
    }
    pub fn set_skipped(&mut self, color: Rgb, skip: bool) {
        self.skips.retain(|c| *c != color);
        if skip {
            self.skips.push(color);
        }
    }

    pub fn parse(text: &str) -> Jobs {
        let mut out = Jobs::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            if key.trim() == "skip" {
                rgb(value.trim()).into_iter().for_each(|c| out.set_skipped(c, true));
                continue;
            }
            let Some((hex, word)) = value.trim().split_once(' ') else { continue };
            let (Some(color), word) = (rgb(hex), word.trim()) else { continue };
            match key.trim() {
                "job" => JOBS.iter().filter(|j| j.2 == word).for_each(|j| out.set(color, j.0)),
                "turn" if word == NO_TURN => out.set_turn(color, None),
                "turn" => turn(word).into_iter().for_each(|t| out.set_turn(color, t)),
                _ => {}
            }
        }
        out
    }
    pub fn text(&self) -> String {
        let word = |job| JOBS.iter().find(|j| j.0 == job).map_or("none", |j| j.2);
        let hex = |[r, g, b]: Rgb| format!("{r:02x}{g:02x}{b:02x}");
        let works = self.works.iter().map(|(c, job)| format!("job={} {}\n", hex(*c), word(*job)));
        let turns = self.turns.iter().map(|(c, turn)| format!("turn={} {}\n", hex(*c), turn.map_or(NO_TURN.to_owned(), |t| t.to_string())));
        let skips = self.skips.iter().map(|c| format!("skip={}\n", hex(*c)));
        works.chain(turns).chain(skips).collect()
    }
}

/// Напис із номером черги попереду.
pub fn numbered(turn: Option<u32>, name: &str) -> String {
    turn.map_or_else(|| name.to_owned(), |n| format!("{n} {name}"))
}

impl App {
    /// Чи виводити, робота й черга для кольору активного шару — одразу для всіх шарів цього кольору.
    pub fn job_choice(&mut self, ui: &mut egui::Ui, color: Rgb) {
        let mut job = self.jobs.of(color);
        let old = job;
        let now = self.jobs.turn(color);
        let mut typed = None;
        let mut on = !self.jobs.skipped(color);
        let was = on;
        let title = |job| JOBS.iter().find(|j| j.0 == job).map_or("", |j| tr(j.1));
        ui.horizontal(|ui| {
            ui.label(tr("Робота"));
            let width = ui.available_width() - 8.0;
            let list = ComboBox::from_id_salt("job").selected_text(title(job)).truncate().width(width).show_ui(ui, |ui| {
                for (j, name, _) in JOBS {
                    ui.selectable_value(&mut job, j, tr(name));
                }
            });
            list.response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, tr("Робота")));
            list.response.on_hover_text(tr("Для всіх шарів цього кольору"));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Черга")).on_hover_text(tr("1 — першим, порожньо — останнім"));
            typed = field(ui, tr("Черга"), &now.map_or(String::new(), |n| n.to_string()), 34.0).and_then(|t| turn(&t));
            if matches!(old, Job::Frame | Job::None) {
                // такі лінії на верстат не йдуть і без прапорця
                ui.add_enabled(false, Checkbox::new(&mut false, tr(SEND))).on_disabled_hover_text(tr("Спершу виберіть роботу"));
            } else {
                ui.checkbox(&mut on, tr(SEND)).on_hover_text(tr("Чи потрапить цей колір у файл станка"));
            }
        });
        if on != was {
            self.jobs.set_skipped(color, !on);
            self.save_settings();
        }
        if job != old {
            self.jobs.set(color, job);
            self.save_settings();
        }
        if let Some(turn) = typed.filter(|t| *t != now) {
            self.jobs.set_turn(color, turn);
            self.save_settings();
        }
    }

    /// Рядки легенди за чергою: колір, номер і що ним роблять, а якщо невідомо — назва шару. Лише видимі шари, на яких щось є.
    fn legend_rows(&self) -> Vec<(Rgb, String)> {
        let Some(o) = &self.opened else { return vec![] };
        let mut out: Vec<(Rgb, Job, &str)> = vec![];
        for (l, layer) in o.doc().layers.iter().enumerate() {
            if o.visible[l] && !o.scene.layers[l].is_empty() && out.iter().all(|r| r.0 != layer.color) {
                out.push((layer.color, self.jobs.of(layer.color), &layer.name));
            }
        }
        out.sort_by_key(|r| (self.jobs.turn(r.0).unwrap_or(u32::MAX), JOBS.iter().position(|j| j.0 == r.1)));
        let name = |j: Job, layer: &str| if j == Job::None { layer.chars().take(MAX_NAME).collect() } else { j.name().to_owned() };
        out.into_iter().map(|(c, j, layer)| (c, numbered(self.jobs.turn(c), &name(j, layer)))).collect()
    }

    /// Легенда в рядку стану. Що не вміщається — у підказці.
    pub fn legend(&self, ui: &mut egui::Ui) {
        let p = theme::of(ui);
        let rows = self.legend_rows();
        let texts: Vec<_> = rows.iter().map(|r| ui.painter().layout_no_wrap(r.1.clone(), TextStyle::Body.resolve(ui.style()), p.text)).collect();
        let room = ui.available_width();
        let mut used = 0.0;
        let fits = texts.iter().enumerate().take_while(|(i, t)| {
            used += LINE + 2.0 * GAP + t.size().x;
            used + if i + 1 < rows.len() { MORE } else { 0.0 } <= room
        });
        let shown = fits.count();
        ui.spacing_mut().item_spacing.x = GAP;
        for (row, text) in rows.iter().zip(texts).take(shown) {
            let (r, _) = ui.allocate_exact_size(vec2(LINE, 14.0), Sense::hover());
            ui.painter().hline(r.x_range(), r.center().y, Stroke::new(3.0, p.layer(row.0)));
            ui.label(text);
        }
        if shown < rows.len() {
            let rest: Vec<&str> = rows[shown..].iter().map(|r| r.1.as_str()).collect();
            ui.label(RichText::new(tf!("ще {}", rest.len())).color(p.weak)).on_hover_text(rest.join("\n"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opened::Opened;
    use crate::testing::Window;
    use rizak_core::{Document, Layer, Object, Shape, pt};
    use rizak_formats::{Report, Units};

    const BLACK: Rgb = [51, 51, 51];
    const GREEN: Rgb = [0, 127, 63];
    const ORANGE: Rgb = [255, 127, 0];

    fn window(colors: &[Rgb]) -> Window {
        let layers = colors.iter().enumerate().map(|(i, c)| Layer { name: format!("Шар {i}"), color: *c, visible: true }).collect();
        let objects = (0..colors.len()).map(|i| Object::new(i, Shape::circle(pt(10.0 * i as f64, 0.0), 3.0).unwrap())).collect();
        Window::with(Opened::new(None, Units::Mm, Document { layers, objects }, Report::default()))
    }
    fn names(w: &Window) -> Vec<String> {
        w.app.legend_rows().into_iter().map(|r| r.1).collect()
    }

    #[test]
    fn legend_names_jobs_of_visible_layers() {
        let mut w = window(&[ORANGE, [255, 0, 0], BLACK, GREEN, BLACK]);
        assert_eq!(names(&w), ["1 Гравіювати", "2 Недоріз", "3 Різати", "Шар 1"]);
        w.opened().show_layers(|i, _| i == 3);
        assert_eq!(names(&w), ["2 Недоріз"]);
        assert!(names(&Window::new()).is_empty(), "на порожньому кресленні легенди немає");
    }

    #[test]
    fn new_drawing_has_all_jobs() {
        let mut w = Window::new();
        let doc = w.opened().doc().clone();
        assert_eq!(doc.layers.iter().map(|l| Jobs::default().of(l.color)).collect::<Vec<_>>(), [Job::Cut, Job::Score, Job::Engrave]);
        let dxf = String::from_utf8(rizak_formats::Format::Dxf.write(&doc).unwrap().bytes).unwrap().replace('\r', "");
        assert!([250, 114, 30].iter().all(|n| dxf.contains(&format!("\n 62\n{n:>6}\n"))), "номери кольорів для верстата");
    }

    #[test]
    fn job_is_chosen_for_the_color() {
        let mut w = window(&[[255, 0, 0], [255, 0, 0], BLACK]);
        w.press("Робота");
        w.press("Рамка аркуша");
        assert_eq!(names(&w), ["3 Різати", "Рамка аркуша"]);
        assert!(!w.opened().dirty(), "робота — не частина креслення");
    }

    #[test]
    fn turn_is_typed_and_rules_the_file() {
        let mut w = window(&[BLACK, GREEN, ORANGE, [255, 0, 0]]);
        let order = |w: &mut Window| {
            let path = std::env::temp_dir().join(format!("rizak-turn-{}.dxf", std::process::id()));
            let ctx = w.ctx.clone();
            w.app.write(&ctx, path.clone());
            w.settle();
            let doc = rizak_formats::read_any(&path, std::fs::read(&path).unwrap()).unwrap().doc;
            std::fs::remove_file(path).unwrap();
            doc.objects.iter().map(|o| doc.layers[o.layer].name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(order(&mut w), ["Шар 2", "Шар 1", "Шар 0", "Шар 3"], "гравіювання, недоріз, різ, решта");
        w.fill("Черга", "1");
        w.opened().active = 2;
        w.fill("Черга", "5");
        for bad in ["0", "сім", "1000"] {
            w.fill("Черга", bad);
        }
        assert_eq!(names(&w), ["1 Різати", "2 Недоріз", "5 Гравіювати", "Шар 3"]);
        assert_eq!(order(&mut w), ["Шар 0", "Шар 1", "Шар 2", "Шар 3"]);
        assert_eq!(w.doc().objects[0].layer, 0, "саме креслення не переставлено");
    }

    #[test]
    fn color_is_not_sent_when_unchecked() {
        let mut w = window(&[BLACK, GREEN]);
        assert!(!w.app.jobs.skipped(BLACK));
        w.press("Виводити");
        assert_eq!((w.app.jobs.skipped(BLACK), w.app.jobs.skipped(GREEN), w.opened().dirty()), (true, false, false));
        w.press("Виводити");
        assert!(!w.app.jobs.skipped(BLACK));
        w.app.jobs.set(BLACK, Job::Frame);
        w.press("Виводити");
        assert!(!w.app.jobs.skipped(BLACK), "рамку вимикати нема чого");
    }

    #[test]
    fn row_fits_the_narrowest_panel() {
        let mut w = Window::new();
        w.app.jobs.set(BLACK, Job::Frame);
        let mut width = 0.0;
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Default::default(), vec2(1280.0, 800.0))), ..Default::default() };
            let mut out = w.ctx.run_ui(input, |ui| {
                width = ui
                    .scope(|ui| {
                        ui.set_max_width(246.0);
                        w.app.job_choice(ui, BLACK);
                    })
                    .response
                    .rect
                    .width();
            });
            out.textures_delta.clear();
        }
        assert!(width <= 246.0, "ширший за панель: {width}");
    }

    #[test]
    fn settings_survive_restart() {
        let mut j = Jobs::default();
        j.set([255, 0, 0], Job::Frame);
        j.set(BLACK, Job::Engrave);
        j.set(BLACK, Job::None);
        j.set_turn(GREEN, Some(1));
        j.set_turn(ORANGE, None);
        j.set_skipped(ORANGE, true);
        j.set_skipped(GREEN, true);
        j.set_skipped(GREEN, false);
        let again = Jobs::parse(&j.text());
        assert_eq!((again.works, again.turns, again.skips), (j.works.clone(), j.turns.clone(), vec![ORANGE]));
        assert_eq!((again_of(&j), j.turn(GREEN), j.turn(ORANGE), j.turn(BLACK)), ([Job::Frame, Job::None, Job::Score], Some(1), None, None));
        for bad in [
            "job=",
            "job=ff0000",
            "job=ff0000 fly",
            "job=zzzzzz cut",
            "job=+f0000 cut",
            "job=ї cut",
            "job=ff00001 cut",
            "turn=ff0000 0",
            "turn=ff0000 -1",
            "turn=ff0000 100",
            "turn=ff0000 1,5",
            "turn=ff0000",
            "skip=",
            "skip=ff00",
            "skip=чорний",
        ] {
            let j = Jobs::parse(bad);
            assert!(j.works.is_empty() && j.turns.is_empty() && j.skips.is_empty(), "{bad}");
        }
    }
    fn again_of(j: &Jobs) -> [Job; 3] {
        [j.of([255, 0, 0]), j.of(BLACK), j.of(GREEN)]
    }
}

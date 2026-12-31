//! Що верстат робить лініями кожного кольору: ріже, надрізає чи гравіює. До документа не належить.
use crate::app::App;
use crate::theme;
use eframe::egui::{self, Align2, ComboBox, FontId, Rect, Role, Stroke, StrokeKind, WidgetInfo, pos2, vec2};
use rizak_core::color_name;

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
/// Більше рядків легенди закривали б креслення.
const MAX_ROWS: usize = 8;
const MAX_NAME: usize = 24;

impl Job {
    /// Порожньо — роботу не вказано.
    pub fn name(self) -> &'static str {
        JOBS.iter().find(|j| j.0 == self && self != Job::None).map_or("", |j| j.1)
    }
}

/// Лише те, що вибрала людина; решта — за назвою кольору.
#[derive(Default)]
pub struct Jobs(Vec<(Rgb, Job)>);

impl Jobs {
    pub fn of(&self, color: Rgb) -> Job {
        // так пофарбовані справжні креслення, на яких перевіряємо Rizak
        self.0.iter().find(|j| j.0 == color).map_or_else(
            || match color_name(color) {
                "чорний" => Job::Cut,
                "зелений" => Job::Score,
                "помаранчевий" => Job::Engrave,
                _ => Job::None,
            },
            |j| j.1,
        )
    }
    fn set(&mut self, color: Rgb, job: Job) {
        self.0.retain(|j| j.0 != color);
        self.0.push((color, job));
    }

    pub fn parse(text: &str) -> Jobs {
        let mut out = Jobs::default();
        for value in text.lines().filter_map(|l| l.split_once('=')).filter(|(k, _)| k.trim() == "job").map(|(_, v)| v.trim()) {
            let Some((hex, word)) = value.split_once(' ') else { continue };
            let color = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6 && !hex.starts_with('+'));
            if let (Some(c), Some(j)) = (color, JOBS.iter().find(|j| j.2 == word.trim())) {
                let [_, r, g, b] = c.to_be_bytes();
                out.set([r, g, b], j.0);
            }
        }
        out
    }
    pub fn text(&self) -> String {
        let word = |job| JOBS.iter().find(|j| j.0 == job).map_or("none", |j| j.2);
        self.0.iter().map(|([r, g, b], job)| format!("job={r:02x}{g:02x}{b:02x} {}\n", word(*job))).collect()
    }
}

impl App {
    /// Робота для кольору активного шару — одразу для всіх шарів цього кольору.
    pub fn job_choice(&mut self, ui: &mut egui::Ui, color: Rgb) {
        let mut job = self.jobs.of(color);
        let old = job;
        let title = |job| JOBS.iter().find(|j| j.0 == job).map_or("", |j| j.1);
        ui.horizontal(|ui| {
            ui.label("Робота");
            let list = ComboBox::from_id_salt("job").selected_text(title(job)).show_ui(ui, |ui| {
                for (j, name, _) in JOBS {
                    ui.selectable_value(&mut job, j, name);
                }
            });
            list.response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, "Робота"));
            list.response.on_hover_text("Для всіх шарів цього кольору");
        });
        if job != old {
            self.jobs.set(color, job);
            self.save_settings();
        }
    }

    /// Рядки легенди: колір і що ним роблять, а якщо невідомо — назва шару. Лише видимі шари, на яких щось є.
    fn legend_rows(&self) -> Vec<(Rgb, String)> {
        let Some(o) = &self.opened else { return vec![] };
        let mut out: Vec<(Rgb, Job, &str)> = vec![];
        for (l, layer) in o.doc().layers.iter().enumerate() {
            if o.visible[l] && !o.scene.layers[l].is_empty() && out.iter().all(|r| r.0 != layer.color) {
                out.push((layer.color, self.jobs.of(layer.color), &layer.name));
            }
        }
        out.sort_by_key(|r| JOBS.iter().position(|j| j.0 == r.1));
        out.into_iter().map(|(c, j, layer)| (c, if j == Job::None { layer.chars().take(MAX_NAME).collect() } else { j.name().to_owned() })).collect()
    }

    /// Легенда в куті полотна.
    pub fn legend(&self, ui: &egui::Ui, area: Rect) {
        let mut rows = self.legend_rows();
        if rows.is_empty() {
            return;
        }
        let more = rows.len().saturating_sub(MAX_ROWS);
        rows.truncate(MAX_ROWS);
        let p = theme::of(ui);
        let painter = ui.painter_at(area);
        let texts: Vec<_> = rows.iter().map(|r| painter.layout_no_wrap(r.1.clone(), FontId::proportional(14.0), p.text)).collect();
        let width = texts.iter().map(|t| t.size().x).fold(0.0, f32::max) + 46.0;
        let lines = rows.len() + usize::from(more > 0);
        let r = Rect::from_min_size(area.min + vec2(12.0, 12.0), vec2(width, lines as f32 * 22.0 + 10.0));
        painter.rect(r, 7.0, p.panel, Stroke::new(1.0, p.border), StrokeKind::Outside);
        for (i, ((color, _), text)) in rows.iter().zip(texts).enumerate() {
            let y = r.top() + 16.0 + i as f32 * 22.0;
            painter.hline(r.left() + 10.0..=r.left() + 28.0, y, Stroke::new(3.0, p.layer(*color)));
            painter.galley(pos2(r.left() + 36.0, y - text.size().y / 2.0), text, p.text);
        }
        if more > 0 {
            painter.text(pos2(r.left() + 36.0, r.bottom() - 16.0), Align2::LEFT_CENTER, format!("ще {more}"), FontId::proportional(14.0), p.weak);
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
        assert_eq!(names(&w), ["Різати", "Недоріз", "Гравіювати", "Шар 1"]);
        w.opened().show_layers(|i, _| i == 3);
        assert_eq!(names(&w), ["Недоріз"]);
        assert!(names(&Window::new()).is_empty(), "на порожньому кресленні легенди немає");
    }

    #[test]
    fn job_is_chosen_for_the_color() {
        let mut w = window(&[[255, 0, 0], [255, 0, 0], BLACK]);
        w.press("Робота");
        w.press("Рамка аркуша");
        assert_eq!(names(&w), ["Різати", "Рамка аркуша"]);
        assert!(!w.opened().dirty(), "робота — не частина креслення");
    }

    #[test]
    fn settings_survive_restart() {
        let mut j = Jobs::default();
        j.set([255, 0, 0], Job::Frame);
        j.set(BLACK, Job::Engrave);
        j.set(BLACK, Job::None);
        let again = Jobs::parse(&j.text());
        assert_eq!((again.0, again_of(&j)), (j.0.clone(), [Job::Frame, Job::None, Job::Score]));
        for bad in ["job=", "job=ff0000", "job=ff0000 fly", "job=zzzzzz cut", "job=+f0000 cut", "job=ї cut", "job=ff00001 cut"] {
            assert!(Jobs::parse(bad).0.is_empty(), "{bad}");
        }
    }
    fn again_of(j: &Jobs) -> [Job; 3] {
        [j.of([255, 0, 0]), j.of(BLACK), j.of(GREEN)]
    }
}

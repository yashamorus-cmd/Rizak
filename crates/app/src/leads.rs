//! Вхід і вихід променя, перекриття й перемички для різу. Типово вимкнено; до креслення не належить.
use crate::app::App;
use crate::panels::note;
use crate::props::field;
use crate::text::{num, parse_num};
use eframe::egui::{self, CollapsingHeader};
use rizak_core::{Leads, tf, tr};

pub const TITLE: &str = "Вхід і перемички";
const IN: &str = "Вхід, мм";
const OUT: &str = "Вихід, мм";
const OVERLAP: &str = "Перекриття, мм";
const TABS: &str = "Перемичок";
const TAB: &str = "Ширина перемички, мм";
/// Рядок у файлі налаштувань: вхід/вихід/перекриття/перемичок/ширина.
const KEY: &str = "leads";
const PARTS: usize = 5;
const WIDE: f32 = 46.0;
const NARROW: f32 = 34.0;

/// Те, що вписала людина. Перемички діють, лише коли є і кількість, і ширина.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct LeadSet(Leads);

/// Довжина з тексту; порожньо — 0. None — не число або ядро такого не прийме.
fn length(text: &str, put: impl Fn(f64) -> Leads) -> Option<f64> {
    // до тисячних, бо саме так число потім покажеться
    let v = if text.trim().is_empty() { 0.0 } else { (parse_num(text)? * 1000.0).round() / 1000.0 };
    put(v).check().is_ok().then_some(v)
}

fn tabs(text: &str) -> Option<u32> {
    let n = if text.trim().is_empty() { 0 } else { text.trim().parse().ok()? };
    // ширина тут будь-яка, аби не нуль: перевіряємо лише кількість
    Leads { tabs: n, tab: 1.0, ..Leads::default() }.check().is_ok().then_some(n)
}

/// Нуль показуємо порожнім полем: так видно, що вимкнено.
fn shown(v: f64) -> String {
    if v == 0.0 { String::new() } else { num(v) }
}

impl LeadSet {
    /// Що піде в завдання станка.
    pub fn leads(&self) -> Leads {
        let l = self.0;
        if l.tabs > 0 && l.tab > 0.0 { l } else { Leads { tabs: 0, tab: 0.0, ..l } }
    }

    /// Одним рядком, лише ввімкнене; порожньо — усе вимкнено.
    pub fn short(&self) -> String {
        let l = self.leads();
        let mm = |text: &str, v: f64| (v > 0.0).then(|| tf!(text, num(v)));
        let tabs = (l.tabs > 0).then(|| tf!("перемички {} × {}", l.tabs, num(l.tab)));
        let parts: Vec<String> = [mm("вхід {}", l.lead_in), mm("вихід {}", l.lead_out), mm("перекриття {}", l.overlap), tabs].into_iter().flatten().collect();
        if parts.is_empty() { String::new() } else { tf!("{} мм", parts.join(" · ")) }
    }

    pub fn parse(text: &str) -> LeadSet {
        let line = text.lines().filter_map(|l| l.split_once('=')).rfind(|l| l.0.trim() == KEY);
        let parts: Vec<&str> = line.map_or(vec![], |l| l.1.trim().split('/').collect());
        // зсунуті числа гірші за порожні: або весь рядок, або нічого
        let Ok([a, b, c, n, w]) = <[&str; PARTS]>::try_from(parts) else { return LeadSet::default() };
        let read = || {
            let none = Leads::default();
            Some(Leads {
                lead_in: length(a, |v| Leads { lead_in: v, ..none })?,
                lead_out: length(b, |v| Leads { lead_out: v, ..none })?,
                overlap: length(c, |v| Leads { overlap: v, ..none })?,
                tabs: tabs(n)?,
                tab: length(w, |v| Leads { tab: v, ..none })?,
            })
        };
        LeadSet(read().unwrap_or_default())
    }

    pub fn text(&self) -> String {
        let l = self.0;
        format!("{KEY}={}/{}/{}/{}/{}\n", num(l.lead_in), num(l.lead_out), num(l.overlap), l.tabs, num(l.tab))
    }
}

impl App {
    /// Поля у вкладці «Шари». Діють на всі кольори з роботою «Різати».
    pub fn lead_fields(&mut self, ui: &mut egui::Ui) {
        let (mut l, none) = (self.leads.0, Leads::default());
        let head = CollapsingHeader::new(tr(TITLE)).show_unindented(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Вхід"));
                if let Some(v) = field(ui, tr(IN), &shown(l.lead_in), WIDE).and_then(|t| length(&t, |v| Leads { lead_in: v, ..none })) {
                    l.lead_in = v;
                }
                ui.label(tr("Вихід"));
                if let Some(v) = field(ui, tr(OUT), &shown(l.lead_out), WIDE).and_then(|t| length(&t, |v| Leads { lead_out: v, ..none })) {
                    l.lead_out = v;
                }
                ui.label(tr("мм"));
            });
            ui.horizontal(|ui| {
                ui.label(tr("Перекриття")).on_hover_text(tr("Наскільки промінь проходить за місце замикання"));
                if let Some(v) = field(ui, tr(OVERLAP), &shown(l.overlap), WIDE).and_then(|t| length(&t, |v| Leads { overlap: v, ..none })) {
                    l.overlap = v;
                }
                ui.label(tr("мм"));
            });
            ui.horizontal(|ui| {
                ui.label(tr("Перемички")).on_hover_text(tr("Скільки на контур і якої ширини. З ними перекриття не робиться"));
                if let Some(n) = field(ui, tr(TABS), &if l.tabs == 0 { String::new() } else { l.tabs.to_string() }, NARROW).and_then(|t| tabs(&t)) {
                    l.tabs = n;
                }
                ui.label("×");
                if let Some(v) = field(ui, tr(TAB), &shown(l.tab), WIDE).and_then(|t| length(&t, |v| Leads { tab: v, ..none })) {
                    l.tab = v;
                }
                ui.label(tr("мм"));
            });
        });
        head.header_response.on_hover_text(tr("Для всіх ліній «Різати». Порожньо — вимкнено"));
        if l != self.leads.0 {
            self.leads = LeadSet(l);
            self.save_settings();
        }
        let short = self.leads.short();
        if !short.is_empty() {
            note(ui, short);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::Materials;
    use crate::testing::{CTRL, NONE, Window};
    use eframe::egui::Key;
    use rizak_core::{Shape, pt};

    fn set(lead_in: f64, lead_out: f64, overlap: f64, tabs: u32, tab: f64) -> LeadSet {
        LeadSet(Leads { lead_in, lead_out, overlap, tabs, tab })
    }
    fn retype(w: &mut Window, name: &str, text: &str) {
        w.press(name);
        w.key(CTRL, Key::A);
        w.key(NONE, Key::Backspace);
        w.text(text);
        w.enter();
    }

    #[test]
    fn off_until_typed() {
        let l = LeadSet::default();
        assert!(l.leads().is_off() && l.short().is_empty());
        assert!(App::new(&egui::Context::default(), None).leads.leads().is_off());
    }

    #[test]
    fn tabs_need_both_count_and_width() {
        assert!(set(0.0, 0.0, 0.0, 4, 0.0).leads().is_off());
        assert!(set(0.0, 0.0, 0.0, 0, 0.5).leads().is_off());
        assert_eq!(set(3.0, 0.0, 0.0, 4, 0.0).leads(), Leads { lead_in: 3.0, ..Leads::default() });
        let both = set(0.0, 0.0, 0.0, 4, 0.5);
        assert_eq!((both.leads(), both.short()), (both.0, "перемички 4 × 0,5 мм".into()));
        assert_eq!(set(3.0, 2.5, 0.5, 4, 0.3).short(), "вхід 3 · вихід 2,5 · перекриття 0,5 · перемички 4 × 0,3 мм");
    }

    #[test]
    fn settings_are_read_whole_or_not_at_all() {
        let l = set(3.0, 2.5, 0.5, 4, 0.3);
        assert_eq!(l.text(), "leads=3/2,5/0,5/4/0,3\n");
        assert_eq!(LeadSet::parse(&l.text()), l);
        assert_eq!(LeadSet::parse(&LeadSet::default().text()), LeadSet::default());
        assert_eq!(LeadSet::parse("сміття\n leads = 3////0.5 \r\nleads"), set(3.0, 0.0, 0.0, 0, 0.5), "порожнє — нуль");
        for bad in ["", "leads=", "leads=3", "leads=3/2/1/4", "leads=3/2/1/4/0,3/7", "leads=-1/0/0/0/0", "leads=3/NaN/0/0/0", "leads=3/0/0/1,5/0", "leads=1e9/0/0/0/0", "leads=3/0/0/-2/1"] {
            assert_eq!(LeadSet::parse(bad), LeadSet::default(), "{bad}");
        }
    }

    #[test]
    fn settings_survive_restart() {
        let path = std::env::temp_dir().join(format!("rizak-leads-{}.txt", std::process::id()));
        let start = || App::new(&egui::Context::default(), None).remember(Some(path.clone()));
        let mut app = start();
        app.leads = set(3.0, 0.0, 0.5, 2, 0.4);
        app.save_settings();
        let again = start();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((again.leads, again.canvas.set.desk, again.error), (app.leads, app.canvas.set.desk, None));
    }

    /// Вписане у вкладці «Шари» одразу видно на шляху променя, а креслення лишається тим самим.
    #[test]
    fn typed_lead_reaches_the_path() {
        let mut w = Window::new();
        w.height = 1400.0; // щоб у вкладці нічого не треба було прокручувати
        w.opened().create(Shape::rect(pt(10.0, 10.0), pt(60.0, 60.0)).unwrap());
        w.app.materials = Materials::parse("material=Проба\nown_material=60/20/1 // // Проба\n");
        w.home();
        let before = w.shapes();
        w.press(TITLE);
        retype(&mut w, IN, "3");
        retype(&mut w, OVERLAP, "абв");
        retype(&mut w, OUT, "500");
        retype(&mut w, TABS, "2");
        assert_eq!(w.app.leads, set(3.0, 0.0, 0.0, 2, 0.0), "хибне не застосовується");
        w.key(NONE, Key::F5);
        w.settle();
        let task = &w.app.drawn().unwrap().task;
        let side = 3.0 / 2f64.sqrt();
        assert_eq!((task.stages[0].strokes.len(), task.tight), (1, 0), "без ширини перемичок немає");
        assert!(task.stages[0].strokes[0][0].dist(pt(10.0 - side, 10.0 - side)) < 1e-6);
        assert_eq!(w.shapes(), before);
        w.key(NONE, Key::Escape);
        retype(&mut w, TAB, "0,5");
        retype(&mut w, IN, "");
        assert_eq!(w.app.leads, set(0.0, 0.0, 0.0, 2, 0.5));
        w.key(NONE, Key::F5);
        w.settle();
        assert_eq!(w.app.drawn().unwrap().task.stages[0].strokes.len(), 2);
    }

    /// Недоріз і гравіювання відходу не мають: полів там немає й у завдання нічого не йде.
    #[test]
    fn only_cutting_has_leads() {
        let mut w = Window::new();
        w.app.leads = set(3.0, 0.0, 0.0, 0, 0.0);
        assert!(w.find(TITLE).is_some());
        w.opened().active = 2;
        assert!(w.find(TITLE).is_none());
        let jobs = w.app.layer_jobs();
        assert_eq!(jobs.iter().map(|j| j.unwrap().leads.is_off()).collect::<Vec<_>>(), [false, true, true]);
    }
}

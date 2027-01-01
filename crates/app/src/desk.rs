//! Робоче поле — стіл верстата: розмір, готові розміри й файл налаштувань. До документа не належить.
use crate::app::App;
use crate::export::RdKey;
use crate::jobs::Jobs;
use crate::leads::LeadSet;
use crate::props::field;
use crate::recent::Recent;
use crate::settings::Store;
use crate::text::{num, parse_num, size};
use crate::tools::Snap;
use eframe::egui;
use rizak_core::{Bounds, Pt, pt, tf, tr};
use std::path::PathBuf;

/// Лівий нижній кут поля — завжди (0, 0).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Desk {
    pub width: f64,
    pub height: f64,
    pub show: bool,
}

impl Default for Desk {
    fn default() -> Desk {
        Desk { width: 200.0, height: 200.0, show: true }
    }
}

const PRESETS: [(&str, f64, f64); 7] =
    [("", 100.0, 100.0), ("", 200.0, 200.0), ("", 300.0, 200.0), ("", 400.0, 400.0), ("", 600.0, 400.0), ("A4: ", 210.0, 297.0), ("A3: ", 297.0, 420.0)];
/// Лінія, що виходить за поле на стільки, ще вважається в ньому, мм.
const SLACK: f64 = 0.01;

/// Розмір поля з тексту: від 1 мм до 100 м.
pub fn side(text: &str) -> Option<f64> {
    parse_num(text).filter(|v| (1.0..=1e5).contains(v))
}

impl Desk {
    pub fn bounds(&self) -> Bounds {
        Bounds { min: pt(0.0, 0.0), max: pt(self.width, self.height) }
    }
    pub fn holds(&self, b: &Bounds) -> bool {
        self.bounds().contains(b.min, SLACK) && self.bounds().contains(b.max, SLACK)
    }

    pub fn corner(&self, p: Pt, reach: f64) -> Option<(Pt, Snap)> {
        let near = |v: f64, max: f64| if v < max * 0.5 { 0.0 } else { max };
        let q = pt(near(p.x, self.width), near(p.y, self.height));
        (self.show && q.dist(p) <= reach).then_some((q, Snap::End))
    }
    /// Точка на краю поля; along — прилипання вздовж нього.
    pub fn edge(&self, p: Pt, reach: f64, along: impl Fn(f64) -> f64) -> Option<(Pt, Snap)> {
        let near = |v: f64, max: f64| [0.0, max].into_iter().find(|e| (v - e).abs() <= reach);
        let within = |v: f64, max: f64| (0.0..=max).contains(&v);
        let q = match (near(p.x, self.width), near(p.y, self.height)) {
            (Some(x), _) if within(p.y, self.height) => pt(x, along(p.y).clamp(0.0, self.height)),
            (_, Some(y)) if within(p.x, self.width) => pt(along(p.x).clamp(0.0, self.width), y),
            _ => return None,
        };
        self.show.then_some((q, Snap::Edge))
    }

    /// Чуже, зіпсоване чи відсутнє значення лишається типовим.
    fn parse(text: &str) -> Desk {
        let mut d = Desk::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match key.trim() {
                "desk_width" => d.width = side(value).unwrap_or(d.width),
                "desk_height" => d.height = side(value).unwrap_or(d.height),
                "desk_show" => d.show = value.trim().parse().unwrap_or(d.show),
                _ => {}
            }
        }
        d
    }
    fn text(&self) -> String {
        format!("desk_width={}\ndesk_height={}\ndesk_show={}\n", self.width, self.height, self.show)
    }
}

/// Файл налаштувань у теці, прийнятій у цій системі.
pub fn settings_file() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let dir = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
    };
    dir.map(|d| d.join("rizak").join("settings.txt"))
}

impl App {
    /// Читає налаштування й далі пише в цей файл кожну їх зміну.
    pub fn remember(mut self, path: Option<PathBuf>) -> App {
        let (store, text, trouble) = Store::open(path);
        self.read_settings(&text);
        self.settings = store;
        self.settings.settle(&self.settings_text());
        self.error = trouble.or(self.error);
        self
    }

    /// Налаштування з тексту файла — у пам'ять, без запису назад. Відкриті вікна матеріалу й станка лишаються.
    fn read_settings(&mut self, text: &str) {
        self.place_desk(Desk::parse(text));
        self.machines.reread(text);
        self.materials.reread(text);
        self.jobs = Jobs::parse(text);
        self.leads = LeadSet::parse(text);
        self.rd_key = RdKey::parse(text);
        self.recent = Recent::parse(text);
        self.language = crate::language::chosen(text).or(self.language);
        if let Some(lang) = self.language {
            rizak_core::set_lang(lang);
        }
    }
    fn settings_text(&self) -> String {
        let language = self.language.map(crate::language::line).unwrap_or_default();
        self.canvas.set.desk.text() + &self.machines.text() + &self.materials.text() + &self.jobs.text() + &self.leads.text() + &self.rd_key.text() + &self.recent.text() + &language
    }

    /// Нове поле; чи воно справді змінилося.
    fn place_desk(&mut self, desk: Desk) -> bool {
        let old = std::mem::replace(&mut self.canvas.set.desk, desk);
        if (old.width, old.height) != (desk.width, desk.height) {
            (self.nesting.options.width, self.nesting.options.height) = (desk.width, desk.height);
            if let Some(o) = &mut self.opened {
                o.view = None; // щоб нове поле було видно цілим
            }
        }
        old != desk
    }
    pub fn set_desk(&mut self, desk: Desk) {
        if self.place_desk(desk) {
            self.save_settings();
        }
    }

    pub fn save_settings(&mut self) {
        match self.settings.save(&self.settings_text()) {
            Ok(None) => {}
            // інше вікно Rizak теж щось змінило: беремо його зміни до себе, щоб наступний запис їх не затер
            Ok(Some(text)) => {
                self.read_settings(&text);
                self.settings.settle(&self.settings_text());
            }
            Err(e) => self.error = Some(tf!("Не вдалося запам'ятати налаштування: {}", e)),
        }
    }

    /// Рядок над вкладками.
    pub fn desk_row(&mut self, ui: &mut egui::Ui) {
        let mut d = self.canvas.set.desk;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.checkbox(&mut d.show, tr("Поле")).on_hover_text(tr("Робоче поле, у файл не записується"));
            if let Some(w) = field(ui, tr("Ширина поля"), &num(d.width), 46.0).and_then(|t| side(&t)) {
                d.width = w;
            }
            ui.label("×");
            if let Some(h) = field(ui, tr("Висота поля"), &num(d.height), 46.0).and_then(|t| side(&t)) {
                d.height = h;
            }
            ui.label(tr("мм"));
            ui.menu_button(tr("Розміри"), |ui| {
                for (name, w, h) in PRESETS {
                    if ui.selectable_label((d.width, d.height) == (w, h), format!("{name}{}", size(w, h))).clicked() {
                        (d.width, d.height) = (w, h);
                        ui.close();
                    }
                }
            });
        });
        self.set_desk(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_settings_are_ignored() {
        let d = Desk { width: 210.5, height: 297.0, show: false };
        assert_eq!(Desk::parse(&d.text()), d);
        for bad in ["", "сміття", "desk_width=abc\ndesk_height=-5\ndesk_show=так", "desk_width=NaN\ndesk_height=1e999", "desk_width=0\n=\n==="] {
            assert_eq!(Desk::parse(bad), Desk::default(), "{bad}");
        }
        assert_eq!(Desk::parse("desk_width=зле\r\ndesk_height = 50,5\r\n"), Desk { height: 50.5, ..Desk::default() }, "решта лишається");
    }

    #[test]
    fn corners_and_edges() {
        let d = Desk::default();
        let whole = |v: f64| v.round();
        assert_eq!(d.corner(pt(199.0, 1.0), 2.0), Some((pt(200.0, 0.0), Snap::End)));
        assert_eq!(d.corner(pt(190.0, 1.0), 2.0), None);
        assert_eq!(d.edge(pt(201.0, 50.2), 2.0, whole), Some((pt(200.0, 50.0), Snap::Edge)));
        assert_eq!(d.edge(pt(70.4, -1.0), 2.0, whole), Some((pt(70.0, 0.0), Snap::Edge)));
        assert_eq!(d.edge(pt(200.0, 260.0), 2.0, whole), None, "за кутом краю немає");
        assert_eq!(Desk { show: false, ..d }.edge(pt(200.0, 50.0), 2.0, whole), None);
    }
}

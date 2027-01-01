//! Останні файли: найновіший — перший. Зберігаються у файлі налаштувань, один рядок на файл.
use crate::app::{App, Slot};
use crate::panels::note;
use crate::text::file_name;
use eframe::egui::{self, Button};
use rizak_core::tr;
use std::path::{Path, PathBuf, absolute};

pub const KEY: &str = "recent";
const MAX_RECENT: usize = 10;

#[derive(Default, PartialEq, Debug)]
pub struct Recent {
    files: Vec<PathBuf>,
}

/// Чи прочитається шлях назад таким самим: у файлі налаштувань на нього є один рядок тексту.
fn fits_line(path: &Path) -> bool {
    path.to_str().is_some_and(|s| !s.contains(['\n', '\r']))
}

impl Recent {
    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }
    /// Файл, який щойно відкрили чи зберегли, стає першим.
    pub fn push(&mut self, path: &Path) {
        // наступного разу програму можуть запустити з іншої теки
        let Some(path) = absolute(path).ok().filter(|p| fits_line(p)) else { return };
        self.files.retain(|f| *f != path);
        self.files.insert(0, path);
        self.files.truncate(MAX_RECENT);
    }
    pub fn forget(&mut self, path: &Path) {
        let path = absolute(path).unwrap_or_else(|_| path.to_owned());
        self.files.retain(|f| *f != path);
    }

    /// Пробіли на краях значення — частина назви файла, тому їх не обрізаємо.
    pub fn parse(text: &str) -> Recent {
        let mut out = Recent::default();
        let lines = text.lines().filter_map(|l| l.split_once('=')).filter(|l| l.0.trim() == KEY);
        for path in lines.map(|l| Path::new(l.1)).filter(|p| p.is_absolute() && fits_line(p)) {
            if out.files.len() < MAX_RECENT && !out.files.iter().any(|f| f == path) {
                out.files.push(path.to_owned());
            }
        }
        out
    }
    pub fn text(&self) -> String {
        self.files.iter().filter_map(|f| f.to_str()).map(|f| format!("{KEY}={f}\n")).collect()
    }
}

impl App {
    /// Список останніх файлів; віддає той, який вибрали. Чи файл іще є, тут не перевіряється: диск щокадру не чіпаємо.
    pub fn recent_list(&self, ui: &mut egui::Ui) -> Option<PathBuf> {
        let files = self.recent.files();
        if files.is_empty() {
            return None;
        }
        note(ui, tr("Останні файли"));
        let idle = !self.runs(Slot::File);
        let row = |ui: &mut egui::Ui, f: &Path| {
            let button = Button::new(file_name(f)).truncate().frame_when_inactive(false);
            ui.add_enabled(idle, button).on_hover_text(f.display().to_string()).clicked()
        };
        files.iter().filter(|f| row(ui, f)).last().cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{NONE, Window};
    use eframe::egui::{Event, PointerButton, Pos2, accesskit::Role, pos2, vec2};

    /// Абсолютний шлях у цій системі; самого файла немає.
    fn at(name: &str) -> PathBuf {
        std::env::temp_dir().join("rizak-recent").join(name)
    }
    fn list(names: &[&str]) -> Recent {
        let mut r = Recent::default();
        names.iter().rev().for_each(|n| r.push(&at(n)));
        r
    }

    #[test]
    fn newest_is_first_without_repeats() {
        let mut r = list(&["б.dxf", "а.dxf"]);
        assert_eq!(r.files(), [at("б.dxf"), at("а.dxf")]);
        r.push(&at("а.dxf"));
        assert_eq!(r, list(&["а.dxf", "б.dxf"]));
        r.forget(&at("а.dxf"));
        r.forget(&at("немає.dxf"));
        assert_eq!(r, list(&["б.dxf"]));
    }

    #[test]
    fn oldest_falls_out() {
        let mut r = Recent::default();
        (0..=MAX_RECENT).for_each(|i| r.push(&at(&i.to_string())));
        assert_eq!(r.files().len(), MAX_RECENT);
        assert_eq!((&r.files()[0], r.files().last()), (&at(&MAX_RECENT.to_string()), Some(&at("1"))));
        let long: String = (0..2 * MAX_RECENT).map(|i| format!("{KEY}={}\n", at(&i.to_string()).display())).collect();
        assert_eq!(Recent::parse(&long).files().len(), MAX_RECENT, "і з файла — не більше");
    }

    #[test]
    fn relative_path_becomes_absolute() {
        let mut r = Recent::default();
        r.push(Path::new("деталь.dxf"));
        assert_eq!(r.files(), [std::env::current_dir().unwrap().join("деталь.dxf")]);
        r.push(&r.files()[0].clone());
        assert_eq!(r.files().len(), 1);
        r.forget(Path::new("деталь.dxf"));
        r.push(Path::new(""));
        assert_eq!(r, Recent::default());
    }

    #[test]
    fn strange_names_survive_restart() {
        let r = list(&["a=b=c.dxf", " з пробілами .dxf ", "креслення №1.dxf", "recent=x"]);
        assert_eq!(r.files().len(), 4);
        assert_eq!(Recent::parse(&r.text()), r);
        #[cfg(unix)]
        assert!(r.text().contains(" з пробілами .dxf \n"));
        assert_eq!(Recent::parse(&Recent::default().text()), Recent::default());
    }

    #[test]
    fn unwritable_names_are_skipped() {
        let mut r = list(&["а.dxf"]);
        ["два\nрядки.dxf", "кінець.dxf\r", "\r\n"].iter().for_each(|n| r.push(&at(n)));
        #[cfg(unix)]
        r.push(Path::new(<std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(b"/tmp/\xff.dxf")));
        assert_eq!(r, list(&["а.dxf"]));
    }

    #[test]
    fn broken_settings_are_ignored() {
        for bad in ["", "сміття", "recent", "recent=", "recent=відносний.dxf", "=\n===", "\0recent=\u{fffd}", "recently=/x"] {
            assert_eq!(Recent::parse(bad), Recent::default(), "{bad:?}");
        }
        let (a, b) = (at("а.dxf"), at("б.dxf"));
        let text = format!("machine=K40\r\n recent ={}\r\nсміття\nrecent=\nrecent={1}\nrecent={1}\n", a.display(), b.display());
        assert_eq!(Recent::parse(&text).files(), [a, b]);
    }

    /// Лише список, без решти вікна: де його показано, тут не важить.
    fn frame(w: &mut Window, events: Vec<Event>) -> (Option<PathBuf>, Vec<(String, Pos2)>) {
        w.ctx.enable_accesskit();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Default::default(), vec2(330.0, 800.0))), events, ..Default::default() };
        let mut picked = None;
        let mut out = w.ctx.run_ui(input, |ui| picked = w.app.recent_list(ui).or(picked.take()));
        out.textures_delta.clear();
        let nodes = out.platform_output.accesskit_update.map(|t| t.nodes).unwrap_or_default();
        let center = |b: egui::accesskit::Rect| pos2((b.x0 + b.x1) as f32 * 0.5, (b.y0 + b.y1) as f32 * 0.5);
        let buttons = nodes.iter().filter(|n| n.1.role() == Role::Button);
        let mut rows: Vec<_> = buttons.filter_map(|(_, n)| Some((n.label()?.to_owned(), center(n.bounds()?)))).collect();
        rows.sort_by(|a, b| a.1.y.total_cmp(&b.1.y)); // порядок вузлів не обіцяний
        (picked, rows)
    }
    fn click(w: &mut Window, pos: Pos2) -> Option<PathBuf> {
        frame(w, vec![Event::PointerMoved(pos)]);
        let press = |pressed| vec![Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: NONE }];
        frame(w, press(true));
        frame(w, press(false)).0
    }

    #[test]
    fn click_returns_the_file() {
        let mut w = Window::new();
        assert_eq!(frame(&mut w, vec![]), (None, vec![]), "порожній список нічого не малює");
        // однакові назви з різних тек — різні файли
        w.app.recent = list(&["перша.dxf", "друга.dxf", "тека/перша.dxf"]);
        frame(&mut w, vec![]);
        let (picked, rows) = frame(&mut w, vec![]);
        assert_eq!(picked, None);
        assert_eq!(rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["перша.dxf", "друга.dxf", "перша.dxf"]);
        for (row, file) in rows.iter().zip(w.app.recent.files().to_vec()) {
            assert_eq!(click(&mut w, row.1), Some(file));
        }
        assert_eq!(frame(&mut w, vec![]).0, None, "клік діє один раз");
    }
}

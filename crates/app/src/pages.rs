//! PDF із кількома сторінками: спершу питаємо, котру відкрити.
use crate::app::{App, Event, Slot};
use crate::dialogs::modal;
use crate::text::file_name;
use crate::theme;
use eframe::egui::{self, Key, Role, TextEdit, WidgetInfo, vec2};
use rizak_core::{tf, tr};
use rizak_formats::{Format, pdf_pages, read_any, read_pdf_page};
use std::path::PathBuf;

pub struct Pages {
    path: PathBuf,
    /// Чи перепитати потім одиниці.
    ask: bool,
    /// Файл уже прочитано: поки людина вибирає, він міг би змінитися.
    bytes: Vec<u8>,
    count: usize,
    /// Номер таким, як його вписали.
    page: String,
    /// Вікно вже показували: курсор у поле ставимо лише раз.
    shown: bool,
}

impl Pages {
    fn chosen(&self) -> Option<usize> {
        self.page.trim().parse().ok().filter(|n| (1..=self.count).contains(n))
    }
}

/// Читає креслення у фоні; якщо сторінок кілька — замість нього відкриває запитання.
pub fn read(path: PathBuf, ask: bool, bytes: Result<Vec<u8>, String>) -> Event {
    let bytes = match bytes {
        Ok(b) => b,
        Err(e) => return Event::Read { path, ask, result: Err(e) },
    };
    // зіпсований чи замкнений PDF пояснить саме читання
    let count = if Format::of(&path, &bytes) == Format::Pdf { pdf_pages(&bytes).unwrap_or(1) } else { 1 };
    if count < 2 {
        return Event::Read { result: read_any(&path, bytes), path, ask };
    }
    Event::Done(Box::new(move |app| app.pages = Some(Pages { path, ask, bytes, count, page: "1".into(), shown: false })))
}

impl App {
    pub fn ask_page(&mut self, ctx: &egui::Context) {
        let Some(mut q) = self.pages.take() else { return };
        let (answer, close) = modal(ctx, "pages", tr("Яку сторінку відкрити?"), |ui| {
            let mut enter = false;
            ui.horizontal(|ui| {
                let r = ui.add(TextEdit::singleline(&mut q.page).desired_width(70.0).char_limit(9).margin(vec2(6.0, 5.0)));
                r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, tr("Сторінка")));
                if !std::mem::replace(&mut q.shown, true) {
                    r.request_focus();
                }
                enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let color = if q.chosen().is_some() { theme::of(ui).weak } else { theme::of(ui).bad };
                ui.colored_label(color, tf!("із {}", q.count));
            });
            ui.horizontal(|ui| {
                let open = (self.primary(ui, tr("Відкрити"), q.chosen().is_some()) || enter).then(|| q.chosen()).flatten();
                if ui.button(tr("Скасувати")).clicked() { Some(None) } else { open.map(Some) }
            })
            .inner
        });
        match answer {
            Some(Some(page)) => {
                let what = tf!("Читаю «{}»…", file_name(&q.path));
                self.background(ctx, Slot::File, what, move || Event::Read { result: read_pdf_page(q.bytes, page), path: q.path, ask: q.ask });
            }
            None if !close => self.pages = Some(q),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{CTRL, NONE, Window};
    use rizak_core::Bounds;

    fn pdf(name: &str) -> PathBuf {
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../formats/tests/pdf")).join(name)
    }
    fn open(name: &str) -> Window {
        let ctx = egui::Context::default();
        let app = App::new(&ctx, Some(pdf(name)));
        let mut w = Window::new();
        (w.ctx, w.app) = (ctx, app);
        w.settle();
        w
    }
    fn retype(w: &mut Window, page: &str) {
        w.press("Сторінка");
        w.key(CTRL, Key::A);
        w.key(NONE, Key::Backspace);
        w.text(page);
    }
    fn bounds(page: usize) -> Option<Bounds> {
        read_pdf_page(std::fs::read(pdf("cairo_pages.pdf")).unwrap(), page).unwrap().doc.bounds()
    }

    #[test]
    fn single_page_opens_at_once_and_saves_as_dxf() {
        let mut w = open("ink_shapes_mm.pdf");
        assert!(w.app.pages.is_none() && w.app.error.is_none(), "{:?}", w.app.error);
        assert_eq!(w.opened().format, Format::Dxf);
        assert!(w.opened().suggested().ends_with("ink_shapes_mm — Rizak.dxf"));
    }

    #[test]
    fn chosen_page_is_opened() {
        let mut w = open("cairo_pages.pdf");
        assert!(w.app.pages.is_some() && w.app.opened.is_none(), "спершу питаємо");
        retype(&mut w, "4");
        w.press("Відкрити");
        assert!(w.app.pages.is_some(), "сторінок лише три");
        retype(&mut w, "2");
        w.press("Відкрити");
        w.settle();
        assert!(w.app.pages.is_none() && w.app.error.is_none(), "{:?}", w.app.error);
        assert_eq!(w.doc().bounds(), bounds(2));
        assert_ne!(bounds(1), bounds(2), "інакше перевірка нічого не доводить");
    }

    #[test]
    fn enter_opens_and_cancel_does_not() {
        let mut w = open("cairo_pages.pdf");
        w.frame(vec![]);
        w.enter();
        w.settle();
        assert_eq!(w.doc().bounds(), bounds(1));
        let mut w = open("cairo_pages.pdf");
        w.press("Скасувати");
        w.settle();
        assert!(w.app.pages.is_none() && w.app.opened.is_none());
    }

    #[test]
    fn locked_file_is_explained() {
        let w = open("gs_locked.pdf");
        assert!(w.app.pages.is_none() && w.app.error.as_ref().is_some_and(|e| e.contains("шифруванням")), "{:?}", w.app.error);
    }
}

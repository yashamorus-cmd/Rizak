//! Запитання й повідомлення поверх вікна.
use crate::app::{App, Ask};
use crate::text::{OBJECTS, count, file_name, num, size};
use crate::theme;
use eframe::egui::{self, Button, Id, Modal, RichText};
use rizak_core::{tf, tr};
use rizak_formats::Units;

/// Esc або клік повз вікно — те саме, що «Скасувати» (None).
pub fn modal<T>(ctx: &egui::Context, id: &str, title: &str, body: impl FnOnce(&mut egui::Ui) -> Option<T>) -> (Option<T>, bool) {
    let m = Modal::new(Id::unique(id)).frame(egui::Frame::window(&ctx.global_style()).inner_margin(18)).show(ctx, |ui| {
        ui.set_max_width(460.0);
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.heading(title);
        body(ui)
    });
    let close = m.should_close();
    (m.inner, close)
}

impl App {
    pub fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(e) = &self.error {
            let (ok, close) = modal(ctx, "error", tr("Не вийшло"), |ui| {
                ui.label(e);
                self.primary(ui, tr("Гаразд"), true).then_some(())
            });
            if ok.is_some() || close {
                self.error = None;
            }
            return;
        }
        self.ask_page(ctx);
        self.ask_units(ctx);
        self.ask_fix(ctx);
        self.ask_save(ctx);
        self.ask_machine(ctx);
        self.ask_material(ctx);
        self.ask_text(ctx);
        self.ask_record(ctx);
        self.ask_recover(ctx);
        self.help_window(ctx);
    }

    fn ask_units(&mut self, ctx: &egui::Context) {
        let Some(mut q) = self.question.take() else { return };
        let (answer, close) = modal(ctx, "units", tr("У яких одиницях це креслення?"), |ui| {
            if !q.why.is_empty() {
                ui.label(&q.why);
            }
            ui.label(tr("Виберіть справжній розмір:"));
            for u in Units::ALL {
                let size = q.size.map_or(String::new(), |(w, h)| format!(" — {}", size(w * u.to_mm(), h * u.to_mm())));
                ui.radio_value(&mut q.units, Some(u), format!("{}{size}", u.name()));
            }
            ui.horizontal(|ui| {
                let open = self.primary(ui, tr("Відкрити"), q.units.is_some());
                let cancel = ui.button(tr("Скасувати")).clicked();
                (open || cancel).then_some(q.units.filter(|_| open))
            })
            .inner
        });
        match answer {
            Some(Some(u)) => self.show_doc(q.path, q.import, u),
            Some(None) => {}
            None if close => {}
            None => self.question = Some(q),
        }
    }

    fn ask_fix(&mut self, ctx: &egui::Context) {
        let Some(fix) = self.fix.take() else { return };
        let r = &fix.repaired;
        let nothing = r.removed + r.joined == 0;
        let (answer, close) = modal(ctx, "fix", tr("Що зміниться"), |ui| {
            if nothing {
                ui.label(tr("Виправити не вдалося, креслення без змін."));
                return ui.button(tr("Закрити")).clicked().then_some(false);
            }
            egui::Grid::new("fix").num_columns(2).spacing([24.0, 8.0]).show(ui, |ui| {
                for (name, value) in [
                    (tr("Прибрано зайвого"), count(r.removed, OBJECTS)),
                    (tr("З'єднано розривів"), r.joined.to_string()),
                    (tr("Найбільше зміщення"), tf!("{} мм", num(r.max_shift))),
                ] {
                    ui.label(name);
                    ui.label(RichText::new(value).strong());
                    ui.end_row();
                }
            });
            ui.label(RichText::new(&*crate::text::keys(tr("Скасувати можна через Ctrl+Z."))).color(theme::of(ui).weak));
            ui.horizontal(|ui| {
                let yes = self.primary(ui, tr("Застосувати"), true);
                (ui.button(tr("Скасувати")).clicked() || yes).then_some(yes)
            })
            .inner
        });
        match answer {
            Some(true) => {
                if let Some(o) = &mut self.opened {
                    o.apply(fix.repaired.doc);
                }
            }
            None if !close => self.fix = Some(fix),
            _ => {}
        }
    }

    fn ask_save(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.ask.take() else { return };
        let title = match &ask {
            Ask::Unsaved(_) => tr("Зберегти зміни?"),
            Ask::Differs(..) => tr("Файл відрізнятиметься від креслення"),
            Ask::Overwrite(_) => tr("Замінити наявний файл?"),
        };
        // Some(true) — головна дія, Some(false) — «Не зберігати»
        let (answer, close) = modal(ctx, "save", title, |ui| {
            let (text, yes) = match &ask {
                Ask::Unsaved(_) => (tr("Без збереження зміни зникнуть.").into(), tr("Зберегти")),
                Ask::Differs(_, list) => (list.join("\n\n"), tr("Зберегти")),
                Ask::Overwrite(path) => (tf!("«{}» уже існує. Повернути старий вміст не вийде.", file_name(path)), tr("Замінити")),
            };
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| ui.label(text));
            ui.horizontal(|ui| {
                let mut answer = self.primary(ui, yes, true).then_some(Some(true));
                if matches!(ask, Ask::Unsaved(_)) && ui.add(Button::new(tr("Не зберігати"))).clicked() {
                    answer = Some(Some(false));
                }
                if ui.button(tr("Скасувати")).clicked() {
                    answer = Some(None);
                }
                answer
            })
            .inner
        });
        match (answer, ask) {
            (Some(Some(true)), Ask::Unsaved(next)) => self.save_then(ctx, next),
            (Some(Some(false)), Ask::Unsaved(next)) => self.go(ctx, next),
            (Some(Some(true)), Ask::Differs(ready, _)) => self.store(ctx, ready),
            (Some(Some(true)), Ask::Overwrite(path)) => self.write(ctx, path),
            (None, ask) if !close => self.ask = Some(ask),
            _ => self.stay(),
        }
    }
}

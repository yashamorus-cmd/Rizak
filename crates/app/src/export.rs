//! Запис файла станка .rd. Перед записом людина бачить, що саме робитиме кожен колір.
use crate::app::{App, Event, Slot};
use crate::dialogs::modal;
use crate::panels::swatch;
use crate::preview::Route;
use crate::text::{file_name, size};
use crate::theme;
use eframe::egui::{self, ComboBox, Grid, Role, ScrollArea, WidgetInfo};
use rizak_core::{tf, tr};
use rizak_formats::save_atomic;
use rizak_rd::codec::{DEFAULT_MAGIC, MAGIC_634XG};
use rizak_rd::name::suggest;
use rizak_rd::{Options, detect_magic, write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const EXTENSION: &str = "rd";
const LIST_HEIGHT: f32 = 240.0;
const CONTROLLER: &str = "Контролер";
const CONSENT: &str = "Розумію";
/// Ключі, відомі з джерел. Для решти контролерів ключ береться з файла, зробленого для станка.
const KEYS: [(u8, &str); 2] = [(DEFAULT_MAGIC, "Типовий"), (MAGIC_634XG, "RDC634XG")];
/// Рядок у файлі налаштувань: ключ двома шістнадцятковими цифрами.
const KEY: &str = "rd_key";
/// Більшого файла станка не буває, а читати його довелося б довго.
const MAX_SAMPLE: u64 = 64 << 20;

/// Ключ, яким перемішано байти файла станка. У різних контролерів він різний, тож жодної моделі не зашито.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RdKey(pub u8);

impl Default for RdKey {
    fn default() -> RdKey {
        RdKey(DEFAULT_MAGIC)
    }
}

impl RdKey {
    pub fn parse(text: &str) -> RdKey {
        let value = text.lines().filter_map(|l| l.split_once('=')).rfind(|l| l.0.trim() == KEY).map(|l| l.1.trim());
        let hex = value.filter(|v| v.len() == 2 && v.chars().all(|c| c.is_ascii_hexdigit()));
        hex.and_then(|v| u8::from_str_radix(v, 16).ok()).map_or(RdKey::default(), RdKey)
    }
    pub fn text(&self) -> String {
        format!("{KEY}={:02x}\n", self.0)
    }
    fn name(&self) -> String {
        KEYS.iter().find(|k| k.0 == self.0).map_or_else(|| tf!("Ключ {}", format!("{:02X}", self.0)), |k| tr(k.1).to_owned())
    }
    /// Ключ файла, який для цього станка зробила інша програма.
    fn of(bytes: &[u8]) -> Result<RdKey, String> {
        detect_magic(bytes).map(RdKey).ok_or_else(|| tr("Це не файл .rd: ключа в ньому не видно.").into())
    }
}

fn sample_key(path: &Path) -> Result<RdKey, String> {
    let fail = |e: std::io::Error| tf!("Не вдалося відкрити «{}»: {}", file_name(path), e);
    if std::fs::metadata(path).map_err(fail)?.len() > MAX_SAMPLE {
        return Err(tf!("«{}» завеликий для файла станка.", file_name(path)));
    }
    RdKey::of(&std::fs::read(path).map_err(fail)?)
}

/// Файл станка має свою назву: креслення він не замінює.
fn target(mut path: PathBuf) -> Result<PathBuf, String> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION)) {
        return Ok(path);
    }
    path.as_mut_os_string().push(format!(".{EXTENSION}"));
    // про дописане нами розширення діалог не питав, тож могли влучити в чужий файл
    if path.exists() { Err(tf!("«{}» уже існує. Виберіть іншу назву.", file_name(&path))) } else { Ok(path) }
}

impl App {
    /// Таблиця перед записом.
    pub fn ask_record(&mut self, ctx: &egui::Context) {
        let Some(route) = self.preview.recording.clone() else { return };
        // поки вікно відкрите, креслення могло змінитися
        if !self.confirmed(&route) {
            self.preview.recording = None;
            return;
        }
        let left = self.left_out();
        let (mut key, mut sample) = (self.rd_key, false);
        let (answer, close) = modal(ctx, "record", tr("Файл станка .rd (проба)"), |ui| {
            let p = theme::of(ui);
            ui.horizontal(|ui| {
                ui.label(tr(CONTROLLER));
                let list = ComboBox::from_id_salt("rd key").selected_text(key.name()).show_ui(ui, |ui| {
                    for (k, name) in KEYS {
                        ui.selectable_value(&mut key, RdKey(k), tr(name));
                    }
                });
                list.response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, tr(CONTROLLER)));
                list.response.on_hover_text(tr("Ключ файла .rd: у різних контролерів він різний"));
                sample = ui.button(tr("З файла…")).on_hover_text(tr("Узяти ключ із файла .rd, зробленого для цього станка")).clicked();
            });
            ui.label(tf!("Матеріал: {}", self.materials.name()));
            let leads = self.leads.short();
            if !leads.is_empty() {
                ui.label(tf!("Різ: {}", leads));
            }
            ScrollArea::vertical().max_height(LIST_HEIGHT).show(ui, |ui| {
                self.stages(ui, &route);
                if !left.is_empty() {
                    ui.colored_label(p.bad, tr("Не піде у файл:"));
                    Grid::new("left out").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                        for (color, why, n) in &left {
                            ui.horizontal(|ui| {
                                swatch(ui, p.layer(*color));
                                ui.label(why);
                            });
                            ui.label(n.to_string());
                            ui.end_row();
                        }
                    });
                }
            });
            if route.task.early > 0 {
                ui.colored_label(p.bad, tf!("Контур раніше за отвір: {}", route.task.early));
            }
            if route.task.doubled > 0 {
                ui.colored_label(p.bad, tf!("Дублів: {} — там пропалить глибше", route.task.doubled));
            }
            if route.task.tight > 0 {
                ui.colored_label(p.bad, tf!("Без входу чи перемичок: {}", route.task.tight));
            }
            let b = route.task.bounds;
            // файл відлічує від голови, а не від нуля поля, тож межі креслення від краю не вбережуть
            ui.label(tf!("Поставте голову в лівий верхній кут роботи. Від неї треба {} праворуч і вниз.", size(b.width(), b.height())));
            ui.colored_label(p.bad, tr("На станку цей файл ще не перевірено. Спершу — рамка й запуск із вимкненим лазером, рука на кнопці зупинки."));
            ui.checkbox(&mut self.preview.consent, tr(CONSENT));
            ui.horizontal(|ui| {
                let yes = self.primary(ui, tr("Записати…"), self.preview.consent);
                (ui.button(tr("Скасувати")).clicked() || yes).then_some(yes)
            })
            .inner
        });
        if key != self.rd_key {
            self.rd_key = key;
            self.save_settings();
        }
        if sample {
            self.pick_sample(ctx);
        }
        if answer.is_some() || close {
            self.preview.recording = None;
            self.preview.consent = false;
        }
        if answer == Some(true) {
            self.pick_record(ctx, route);
        }
    }

    /// Питає файл, який для цього станка зробила інша програма, і бере з нього ключ.
    fn pick_sample(&mut self, ctx: &egui::Context) {
        if self.runs(Slot::File) {
            return;
        }
        let dialog = rfd::AsyncFileDialog::new().set_title(tr("Файл .rd для цього станка")).add_filter(tr("Файл станка (.rd)"), &[EXTENSION]).pick_file();
        self.background(ctx, Slot::File, tr("Вибір файла…"), move || {
            let found = pollster::block_on(dialog).map(|f| sample_key(f.path()));
            Event::Done(Box::new(move |app| found.into_iter().for_each(|key| app.take_key(key))))
        });
    }

    pub fn take_key(&mut self, found: Result<RdKey, String>) {
        match found {
            Ok(key) => {
                self.rd_key = key;
                self.save_settings();
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Колір → робота → режим, у порядку різання.
    fn stages(&self, ui: &mut egui::Ui, route: &Route) {
        let (p, Some(o)) = (theme::of(ui), &self.opened) else { return };
        Grid::new("record").num_columns(3).spacing([16.0, 8.0]).show(ui, |ui| {
            for s in &route.task.stages {
                // кілька кольорів з однаковим режимом і чергою — один етап
                for color in s.layers.iter().map(|&l| o.doc().layers[l].color) {
                    let job = self.jobs.of(color);
                    ui.horizontal(|ui| {
                        swatch(ui, p.layer(color));
                        ui.label(job.name());
                    });
                    if let Some(m) = &s.mode {
                        ui.label(self.materials.mode(job).map(|m| m.short()).unwrap_or_default());
                        ui.label(if m.air == Some(true) { tr("обдув") } else { tr("без обдуву") });
                    }
                    ui.end_row();
                }
            }
        });
    }

    /// Чи це той самий шлях, який людина бачила, і чи його ще можна писати.
    fn confirmed(&self, route: &Arc<Route>) -> bool {
        self.trouble().is_none() && self.drawn().is_some_and(|now| Arc::ptr_eq(&now, route))
    }

    fn pick_record(&mut self, ctx: &egui::Context, route: Arc<Route>) {
        let Some(o) = self.opened.as_ref().filter(|_| !self.runs(Slot::File)) else { return };
        let to = o.suggested();
        let name = o.path.as_ref().unwrap_or(&to).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let mut dialog = rfd::AsyncFileDialog::new().set_title(tr("Записати файл станка")).set_file_name(format!("{}.{EXTENSION}", suggest(&name)));
        if crate::app::save_kinds() {
            dialog = dialog.add_filter(tr("Файл станка (.rd)"), &[EXTENSION]);
        }
        if let Some(dir) = to.parent().and_then(|d| std::path::absolute(d).ok()) {
            dialog = dialog.set_directory(dir);
        }
        let dialog = dialog.save_file();
        let ctx2 = ctx.clone();
        self.background(ctx, Slot::File, tr("Вибір файла…"), move || {
            let path = pollster::block_on(dialog).map(|f| f.path().to_owned());
            Event::Done(Box::new(move |app| {
                if let Some(path) = path {
                    app.record(&ctx2, &path, route);
                }
            }))
        });
    }

    /// Записує підтверджений шлях. Креслення лишається незбереженим, якщо було таким.
    pub fn record(&mut self, ctx: &egui::Context, path: &Path, route: Arc<Route>) {
        // поки вибирали файл, могли змінити матеріал чи черги
        if !self.confirmed(&route) {
            self.error = Some(tr("Креслення чи режими змінилися. Перевірте шлях і запишіть ще раз.").into());
            return;
        }
        let path = match target(path.to_owned()) {
            Ok(p) => p,
            Err(e) => return self.error = Some(e),
        };
        let layers = self.opened.as_ref().map(|o| o.doc().layers.clone()).unwrap_or_default();
        let options = Options { magic: self.rd_key.0, ..Options::default() };
        let ctx2 = ctx.clone();
        // флешка буває повільною: закрите посеред запису вікно лишило б людину без файла
        self.hold();
        self.background(ctx, Slot::File, tf!("Записую «{}»…", file_name(&path)), move || {
            let colors: Vec<[u8; 3]> = route.task.stages.iter().map(|s| layers[s.layers[0]].color).collect();
            let result = write(&route.task, &colors, &options).and_then(|bytes| save_atomic(&path, &bytes));
            Event::Done(Box::new(move |app| {
                app.release(&ctx2, result.is_ok());
                match result {
                    Ok(()) => app.preview.saved = Some(file_name(&path)),
                    Err(e) => app.error = Some(tf!("Не вдалося записати «{}»: {}", file_name(&path), e)),
                }
            }))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::materials::Materials;
    use crate::testing::{NONE, Window};
    use eframe::egui::Key;
    use rizak_core::{Shape, pt};
    use rizak_rd::RdFile;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rizak-rd-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn window(material: &str) -> Window {
        let mut w = Window::new();
        w.opened().create(Shape::rect(pt(10.0, 10.0), pt(60.0, 60.0)).unwrap());
        w.app.materials = Materials::parse(material);
        w.key(NONE, Key::F5);
        w.settle();
        w
    }

    /// Те, що у вікні, — те й у файлі.
    #[test]
    fn square_reaches_the_file() {
        let mut w = window("material=Проба\nown_material=60/20/1/min=40/air=on // // Проба\n");
        assert_eq!(w.app.trouble(), None);
        w.app.canvas.set.desk.show = false;
        w.settle();
        w.settle();
        assert_eq!(w.app.trouble().as_deref(), Some("Увімкніть поле станка"));
        w.app.canvas.set.desk.show = true;
        w.settle();
        w.settle();
        w.press(".rd (проба)");
        let route = w.app.preview.recording.take().unwrap();
        let (dir, ctx) = (temp("square"), w.ctx.clone());
        w.app.record(&ctx, &dir.join("квадрат"), route.clone());
        w.settle();
        assert_eq!((w.app.error.take(), w.app.preview.saved.as_deref()), (None, Some("квадрат.rd")));
        let job = RdFile::parse(&std::fs::read(dir.join("квадрат.rd")).unwrap()).unwrap().job().unwrap();
        assert_eq!(job.layers.len(), 1);
        let far = job.moves.iter().fold((0.0f64, 0.0f64), |m, p| (m.0.max(p.to.x), m.1.max(p.to.y)));
        assert_eq!(far, (50.0, 50.0));
        // удруге дописана назва влучила б у вже наявний файл
        w.app.record(&ctx, &dir.join("квадрат"), route.clone());
        assert!(w.app.error.take().unwrap().contains("уже існує"));
        // після підтвердження змінили режим: пишемо лише те, що бачила людина
        w.app.materials = Materials::parse("material=Проба\nown_material=90/20/1/air=on // // Проба\n");
        w.settle();
        w.settle();
        assert_eq!(w.app.trouble(), None);
        w.app.record(&ctx, &dir.join("інший.rd"), route);
        assert!(w.app.error.take().unwrap().contains("змінилися") && !dir.join("інший.rd").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Жодної моделі не зашито: ключ вибирають або беруть із файла, зробленого для станка.
    #[test]
    fn key_is_chosen_or_taken_from_a_machine_file() {
        let mut w = window("material=Проба\nown_material=60/20/1/min=40/air=on // // Проба\n");
        assert_eq!((w.app.rd_key, w.app.rd_key.name()), (RdKey(DEFAULT_MAGIC), "Типовий".into()));
        w.press(".rd (проба)");
        w.press(CONTROLLER);
        w.press("RDC634XG");
        assert_eq!(w.app.rd_key, RdKey(MAGIC_634XG));
        let route = w.app.preview.recording.take().unwrap();
        let (dir, ctx) = (temp("key"), w.ctx.clone());
        w.app.record(&ctx, &dir.join("ключ.rd"), route.clone());
        w.settle();
        assert_eq!(w.app.error.take(), None);
        let bytes = std::fs::read(dir.join("ключ.rd")).unwrap();
        assert_eq!((detect_magic(&bytes), RdFile::parse(&bytes).unwrap().job().unwrap().layers.len()), (Some(MAGIC_634XG), 1));
        std::fs::remove_dir_all(dir).unwrap();
        // файл іншого станка: ключ, якого немає в списку
        let other = write(&route.task, &[[0, 0, 0]], &Options { magic: 0x5A, ..Options::default() }).unwrap();
        w.app.take_key(RdKey::of(&other));
        assert_eq!((w.app.rd_key, w.app.rd_key.name(), w.app.error.take()), (RdKey(0x5A), "Ключ 5A".into(), None));
        w.app.take_key(RdKey::of("не файл станка".as_bytes()));
        assert!(w.app.error.take().unwrap().contains("не файл .rd") && w.app.rd_key == RdKey(0x5A));
    }

    /// Файл не перевірено на станку: без позначки «Розумію» його не записати, і позначка не запам'ятовується.
    #[test]
    fn nothing_is_written_without_consent() {
        let mut w = window("material=Проба\nown_material=60/20/1/air=on // // Проба\n");
        w.press(".rd (проба)");
        w.press("Записати…");
        assert!(w.app.preview.recording.is_some() && !w.app.runs(Slot::File), "кнопка ще не діє");
        w.press(CONSENT);
        assert!(w.app.preview.consent);
        w.press("Скасувати");
        assert!(w.app.preview.recording.is_none() && !w.app.preview.consent);
        w.press(".rd (проба)");
        w.press("Записати…");
        assert!(w.app.preview.recording.is_some() && !w.app.runs(Slot::File), "удруге треба погодитися знову");
    }

    #[test]
    fn key_setting_is_read_or_default() {
        assert_eq!(RdKey(0x5A).text(), "rd_key=5a\n");
        assert_eq!(RdKey::parse("сміття\n rd_key = 11 \r\n"), RdKey(MAGIC_634XG));
        for bad in ["", "rd_key=", "rd_key=8", "rd_key=zz", "rd_key=+8", "rd_key=188", "rd_key=0x88"] {
            assert_eq!(RdKey::parse(bad), RdKey::default(), "{bad}");
        }
        let path = std::env::temp_dir().join(format!("rizak-key-{}.txt", std::process::id()));
        let start = || App::new(&egui::Context::default(), None).remember(Some(path.clone()));
        let mut app = start();
        app.take_key(Ok(RdKey(0x5A)));
        let again = start();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((again.rd_key, again.leads, again.error), (RdKey(0x5A), app.leads, None));
    }

    #[test]
    fn nothing_is_written_until_everything_is_set() {
        for (material, why) in [
            ("", "Виберіть матеріал"),
            ("material=Проба\nown_material=// // // Проба\n", "Режим не вписано: Різати"),
            ("material=Проба\nown_material=60/20/1 // // Проба\n", "Обдув не вказано: Різати"),
        ] {
            let mut w = window(material);
            assert_eq!(w.app.trouble().as_deref(), Some(why));
            w.press(".rd (проба)");
            assert!(w.app.preview.recording.is_none());
            let route = w.app.drawn().unwrap();
            let (dir, ctx) = (temp("unset"), w.ctx.clone());
            w.app.record(&ctx, &dir.join("a.rd"), route);
            assert!(w.app.error.is_some() && !dir.join("a.rd").exists());
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn what_stays_out_is_named() {
        let mut w = window("material=Проба\nown_material=60/20/1/air=on // // Проба\n");
        assert!(w.app.left_out().is_empty(), "порожні шари не згадуємо");
        let active = w.opened().active;
        let color = w.doc().layers[active].color;
        w.app.jobs.set_skipped(color, true);
        let left = w.app.left_out();
        assert!(left.len() == 1 && left[0].1.contains("без виводу") && left[0].2 == 1, "{left:?}");
    }
}

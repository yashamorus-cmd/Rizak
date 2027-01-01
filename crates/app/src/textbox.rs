//! Вікно «Текст»: рядок і шрифт стають контурами на кресленні.
use crate::app::{App, Event, Slot};
use crate::dialogs::modal;
use crate::opened::{CUT, Opened};
use crate::panels::{ROW, note, rows};
use crate::text::{parse_num, size};
use crate::theme;
use eframe::egui::{
    self, Button, Color32, Key, Modifiers, Popup, PopupCloseBehavior, Rect, Response, Role, ScrollArea, Sense, Shape as Mark, Stroke, TextEdit, WidgetInfo, pos2, vec2,
};
use rizak_core::{Bounds, Layer, Object, Pt, Shape, move_by, next_group, tf, tr};
use rizak_text::{Align, Font, FontInfo, TextOptions, system_fonts, text_to_shapes};

const MAX_HEIGHT: f64 = 1000.0;
/// Розмір вигляду й поле всередині нього, точок екрана.
const VIEW: egui::Vec2 = vec2(424.0, 110.0);
const MARGIN: f32 = 10.0;
/// Більше точок малювати щокадру задорого.
const MAX_VIEW_POINTS: usize = 60_000;
/// Відсутніх символів у поясненні.
const MAX_MISSING: usize = 12;
/// Шрифт на перший раз: рівні літери без засічок. Немає — перший з українськими.
const USUAL: [&str; 3] = ["Arial", "Liberation Sans", "DejaVu Sans"];

/// З чого рахуємо контури.
#[derive(Clone, PartialEq)]
struct Wanted {
    text: String,
    font: FontInfo,
    height: f64,
    align: Align,
}

struct Sketch {
    shapes: Vec<Shape>,
    bounds: Option<Bounds>,
    missing: Vec<char>,
    /// Ламані для вигляду; None — їх забагато.
    lines: Option<Vec<Vec<Pt>>>,
}

pub struct TextBox {
    /// Де починається текст; None — вікно закрите.
    at: Option<Pt>,
    text: String,
    search: String,
    /// Рядок списку, на якому стоять стрілки.
    row: usize,
    height: String,
    align: Align,
    font: Option<FontInfo>,
    /// Шрифти системи; None — ще не шукали.
    fonts: Option<Vec<FontInfo>>,
    /// Прочитаний файл шрифту: шрифт-пастку вдруге не запускаємо.
    loaded: Option<(FontInfo, Font)>,
    /// Останнє запущене у фоні: після збою не повторюємо того самого.
    asked: Option<Wanted>,
    made: Option<(Wanted, Result<Sketch, String>)>,
    /// Вікно вже показували: курсор у текст ставимо лише раз.
    shown: bool,
}

impl Default for TextBox {
    fn default() -> TextBox {
        TextBox {
            at: None,
            text: String::new(),
            search: String::new(),
            row: 0,
            height: "20".into(),
            align: Align::Left,
            font: None,
            fonts: None,
            loaded: None,
            asked: None,
            made: None,
            shown: false,
        }
    }
}

fn title(f: &FontInfo) -> String {
    format!("{} {}", f.family, f.style)
}

fn sketch(font: &Font, w: &Wanted) -> Result<Sketch, String> {
    let options = TextOptions { size: font.size_for_cap_height(w.height)?, align: w.align, ..TextOptions::default() };
    let made = text_to_shapes(font, &w.text, &options)?;
    // чверть точки екрана: дрібніших зламів у вигляді не видно
    let tol = made.bounds.map_or(1.0, |b| (b.width() / VIEW.x as f64).max(b.height() / VIEW.y as f64) * 0.25);
    let (mut lines, mut left) = (Some(vec![]), MAX_VIEW_POINTS);
    for s in &made.shapes {
        let line = s.flatten(tol);
        let Some(rest) = left.checked_sub(line.len()) else {
            lines = None;
            break;
        };
        left = rest;
        lines.iter_mut().for_each(|l| l.push(line.clone()));
    }
    Ok(Sketch { shapes: made.shapes, bounds: made.bounds, missing: made.missing, lines })
}

/// Контури однією групою на активному шарі; лівий край першого рядка — в точці at.
fn put(o: &mut Opened, shapes: &[Shape], at: Pt) {
    let mut doc = (**o.doc()).clone();
    if doc.layers.is_empty() {
        doc.layers.push(Layer { name: tr("Різ").into(), color: CUT, visible: true });
    }
    let first = doc.objects.len();
    // з одного контуру групи не буває
    let groups = if shapes.len() > 1 { vec![next_group(&doc)] } else { vec![] };
    doc.objects.extend(shapes.iter().map(|s| Object { layer: o.active, shape: s.clone(), groups: groups.clone() }));
    match move_by(&doc, &(first..doc.objects.len()).collect::<Vec<_>>(), at) {
        Ok(e) => o.insert(e.doc, e.sel),
        Err(e) => o.failed = Some(e),
    }
}

impl TextBox {
    pub fn open(&self) -> bool {
        self.at.is_some()
    }
    /// Шрифт, висота й вирівнювання лишаються з минулого разу.
    pub fn start(&mut self, at: Pt) {
        (self.at, self.shown) = (Some(at), false);
        self.text.clear();
    }

    fn height(&self) -> Option<f64> {
        parse_num(&self.height).filter(|h| *h > 0.0 && *h <= MAX_HEIGHT)
    }
    fn wanted(&self) -> Option<Wanted> {
        let (font, height) = (self.font.clone()?, self.height()?);
        (!self.text.trim().is_empty()).then(|| Wanted { text: self.text.clone(), font, height, align: self.align })
    }
    /// Контури саме того, що зараз вписано.
    fn ready(&self) -> Option<&Sketch> {
        let (made, sketch) = self.made.as_ref()?;
        sketch.as_ref().ok().filter(|s| !s.shapes.is_empty() && self.wanted().as_ref() == Some(made))
    }

    fn found(&mut self, mut fonts: Vec<FontInfo>) {
        fonts.sort_by_key(|f| !f.ukrainian);
        let plain = |f: &&FontInfo| f.ukrainian && !f.bold && !f.italic;
        let usual = USUAL.iter().find_map(|name| fonts.iter().filter(plain).find(|f| f.family == *name));
        self.font = usual.or(fonts.iter().find(plain)).or(fonts.first()).cloned();
        self.fonts = Some(fonts);
    }

    /// Кнопка з назвою шрифту й список із пошуком під нею.
    fn font_picker(&mut self, ui: &mut egui::Ui) {
        let name = self.font.as_ref().map_or(tr("Немає").into(), title);
        let button = ui.add(Button::new(&name).truncate().right_text("   ").min_size(vec2(300.0, 32.0)));
        // такого трикутника у шрифті немає
        let c = button.rect.right_center() - vec2(14.0, 0.0);
        ui.painter().add(Mark::convex_polygon(vec![c + vec2(-4.0, -2.5), c + vec2(4.0, -2.5), c + vec2(0.0, 3.0)], theme::of(ui).weak, Stroke::NONE));
        button.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, tf!("Шрифт: {}", name)));
        if button.clicked() {
            self.search.clear();
            self.row = 0;
        }
        // не menu: там стрілки забирають фокус із пошуку
        Popup::from_toggle_button_response(&button).close_behavior(PopupCloseBehavior::CloseOnClickOutside).width(button.rect.width()).show(|ui| {
            // однорядкове поле саме забрало б стрілки собі
            let (up, down, enter) = ui.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::ArrowDown), i.key_pressed(Key::Enter)));
            let search = ui.add(TextEdit::singleline(&mut self.search).hint_text(tr("Пошук")).desired_width(f32::INFINITY).margin(vec2(6.0, 5.0)));
            search.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, tr("Пошук шрифту")));
            if button.clicked() {
                search.request_focus();
            }
            let part = self.search.trim().to_lowercase();
            let list: Vec<&FontInfo> = self.fonts.iter().flatten().filter(|f| title(f).to_lowercase().contains(&part)).collect();
            if search.changed() {
                self.row = 0;
            }
            self.row = (self.row + usize::from(down)).saturating_sub(usize::from(up)).min(list.len().saturating_sub(1));
            if list.is_empty() {
                note(ui, tr("Не знайдено"));
                return;
            }
            let (now, row) = (&self.font, self.row);
            let clicked = ScrollArea::vertical().max_height(8.0 * ROW).show(ui, |ui| {
                if up || down || search.changed() {
                    let top = ui.next_widget_position() + vec2(0.0, row as f32 * ROW);
                    ui.scroll_to_rect(Rect::from_min_size(top, vec2(1.0, ROW)), None);
                }
                rows(
                    ui,
                    list.len(),
                    |i| i == row,
                    |ui, i| {
                        let name = egui::RichText::new(title(list[i]));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if !list[i].ukrainian {
                                note(ui, tr("без укр."));
                            }
                            let name = if now.as_ref() == Some(list[i]) { name.strong() } else { name };
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(name).truncate()));
                        });
                    },
                )
            });
            if let Some(i) = clicked.inner.or(enter.then_some(row)) {
                self.font = Some(list[i].clone());
                ui.close();
            }
        });
    }

    fn view(&self, ui: &mut egui::Ui, ink: Color32) {
        let p = theme::of(ui);
        let (r, resp) = ui.allocate_exact_size(VIEW, Sense::hover());
        resp.widget_info(|| WidgetInfo::labeled(Role::Image, true, tr("Вигляд тексту")));
        ui.painter().rect(r, 5.0, p.canvas, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
        // поки рахується нове, лишається попередній вигляд — інакше він блимав би від кожної літери
        let made = self.made.as_ref().filter(|_| self.wanted().is_some()).and_then(|m| m.1.as_ref().ok());
        let Some((s, b)) = made.and_then(|s| Some((s, s.bounds?))) else { return };
        let Some(lines) = &s.lines else {
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, tr("Забагато для вигляду"), egui::TextStyle::Body.resolve(ui.style()), p.weak);
            return;
        };
        let room = r.shrink(MARGIN);
        let k = (room.width() as f64 / b.width().max(1e-9)).min(room.height() as f64 / b.height().max(1e-9));
        let c = b.center();
        let place = |q: &Pt| pos2(r.center().x + ((q.x - c.x) * k) as f32, r.center().y - ((q.y - c.y) * k) as f32);
        ui.painter().extend(lines.iter().map(|l| Mark::line(l.iter().map(place).collect(), Stroke::new(1.0, ink))));
    }

    /// Розмір напису або що з ним не так.
    fn state(&self, ui: &mut egui::Ui) {
        let p = theme::of(ui);
        let made = self.made.as_ref().filter(|_| self.wanted().is_some());
        match made.map(|m| &m.1) {
            Some(Ok(s)) => {
                ui.label(s.bounds.map_or(" ".into(), |b| size(b.width(), b.height())));
                if !s.missing.is_empty() {
                    let some: Vec<String> = s.missing.iter().take(MAX_MISSING).map(char::to_string).collect();
                    ui.colored_label(p.bad, tf!("Немає в шрифті: {}{}", some.join(", "), if s.missing.len() > MAX_MISSING { "…" } else { "" }));
                }
            }
            Some(Err(e)) => drop(ui.colored_label(p.bad, e)),
            // рядок лишається, щоб кнопки не стрибали
            None => drop(ui.label(" ")),
        }
    }

    fn body(&mut self, ui: &mut egui::Ui, ink: Color32) {
        let p = theme::of(ui);
        let named = |r: &Response, name: &str| r.widget_info(|| WidgetInfo::labeled(Role::TextInput, true, name));
        let first = ScrollArea::vertical()
            .id_salt("text")
            .max_height(66.0)
            .show(ui, |ui| ui.add(TextEdit::multiline(&mut self.text).id(egui::Id::unique("text field")).desired_rows(3).desired_width(f32::INFINITY).margin(vec2(6.0, 5.0))));
        named(&first.inner, tr("Напис"));
        if !std::mem::replace(&mut self.shown, true) {
            first.inner.request_focus();
        }
        self.font_picker(ui);
        ui.horizontal(|ui| {
            ui.label(tr("Висота, мм"));
            let r = ui.add(TextEdit::singleline(&mut self.height).desired_width(60.0).char_limit(12).margin(vec2(6.0, 5.0)));
            named(&r, tr("Висота, мм"));
            r.on_hover_text(tr("Великих літер"));
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.add_enabled_ui(self.text.trim_end().lines().count() > 1, |ui| {
                for (align, name) in [(Align::Left, tr("Ліворуч")), (Align::Center, tr("Посередині")), (Align::Right, tr("Праворуч"))] {
                    ui.selectable_value(&mut self.align, align, name);
                }
            });
        });
        if self.height().is_none() {
            ui.colored_label(p.bad, tf!("Більше 0, до {}", MAX_HEIGHT));
        }
        self.view(ui, ink);
        self.state(ui);
    }
}

impl App {
    /// Шрифти й контури рахуються у фоні, щоб вікно не завмирало.
    fn refresh_text(&mut self, ctx: &egui::Context) {
        if self.runs(Slot::Text) {
            return;
        }
        let t = &mut self.textbox;
        if t.fonts.is_none() {
            // порожній список і після збою: інакше пошук починався б щокадру
            t.fonts = Some(vec![]);
            return self.background(ctx, Slot::Text, tr("Шукаю шрифти…"), || {
                let fonts = system_fonts();
                Event::Done(Box::new(move |app| app.textbox.found(fonts)))
            });
        }
        let Some(w) = t.wanted().filter(|w| t.asked.as_ref() != Some(w)) else { return };
        t.asked = Some(w.clone());
        let known = t.loaded.as_ref().filter(|l| l.0 == w.font).map(|l| l.1.clone());
        self.background(ctx, Slot::Text, tr("Готую текст…"), move || {
            let font = known.map_or_else(|| Font::load(&w.font).map_err(|_| tr("Шрифт не відкрився").to_owned()), Ok);
            let made = font.as_ref().map_err(Clone::clone).and_then(|f| sketch(f, &w));
            Event::Done(Box::new(move |app| {
                app.textbox.loaded = font.ok().map(|f| (w.font.clone(), f));
                app.textbox.made = Some((w, made));
            }))
        });
    }

    pub fn ask_text(&mut self, ctx: &egui::Context) {
        let (Some(at), Some(o)) = (self.textbox.at, &self.opened) else { return };
        let ink = o.doc().layers.get(o.active).map_or(CUT, |l| l.color);
        self.refresh_text(ctx);
        let searching = self.runs(Slot::Text) && self.textbox.font.is_none();
        let mut t = std::mem::take(&mut self.textbox);
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        let quick = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter));
        let (add, close) = modal(ctx, "text", tr("Текст"), |ui| {
            ui.set_width(VIEW.x);
            if searching {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Шукаю шрифти…"));
                });
            }
            let ink = theme::of(ui).layer(ink);
            t.body(ui, ink);
            ui.horizontal(|ui| {
                let ready = t.ready().is_some();
                let add = self.primary(ui, tr("Додати текст"), ready) || quick && ready;
                (ui.button(tr("Скасувати")).clicked() || add).then_some(add)
            })
            .inner
        });
        if add == Some(true)
            && let (Some(o), Some(s)) = (&mut self.opened, t.ready())
        {
            put(o, &s.shapes, at);
        }
        // випадковий клік повз вікно не повинен стерти вписане
        if add.is_some() || close && (esc || t.text.is_empty()) {
            t.at = None;
        }
        self.textbox = t;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{CTRL, NONE, Window};
    use crate::tools::Tool;

    fn font(name: &str, ukrainian: bool) -> FontInfo {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../text/tests/fonts/DejaVuSans.ttf").into();
        FontInfo { family: name.into(), style: "Book".into(), bold: false, italic: false, ukrainian, path, index: 0 }
    }
    /// Вікно, відкрите кліком у точці (30, 40); шрифти — з тестів, а не з системи.
    fn open() -> Window {
        let mut w = Window::tool(Tool::Text);
        w.app.textbox.found(vec![font("Akut", false), font("DejaVu Sans", true), font("Ярмарок", true)]);
        w.click(30.0, 40.0);
        w.frame(vec![]);
        w
    }
    fn bounds(w: &Window) -> Bounds {
        w.doc().bounds().unwrap()
    }
    #[track_caller]
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} замість {b}");
    }

    #[test]
    fn word_becomes_a_group_of_closed_contours() {
        let mut w = open();
        w.opened().active = 2;
        w.text("Їжак");
        w.settle();
        w.press("Додати текст");
        assert!(!w.app.textbox.open() && w.app.error.is_none(), "{:?}", w.app.error);
        let objects = &w.doc().objects;
        assert!(objects.len() > 5, "дві крапки, літери й отвір в «а»: {}", objects.len());
        assert!(objects.iter().all(|o| o.shape.is_closed() && o.layer == 2 && o.groups == objects[0].groups && o.groups.len() == 1));
        assert_eq!(w.opened().selected.len(), w.doc().objects.len(), "нове — вибране");
        // «Ж» і «к» стоять на базовій лінії, «а» ледь нижче
        assert!((38.0..=40.0).contains(&bounds(&w).min.y) && (30.0..34.0).contains(&bounds(&w).min.x), "{:?}", bounds(&w));
        w.key(CTRL, Key::Z);
        assert!(w.doc().objects.is_empty() && !w.opened().history.can_undo(), "один крок скасування");
    }

    #[test]
    fn height_is_of_capital_letters() {
        let mut w = open();
        w.text("Н");
        w.press("Висота, мм");
        w.key(CTRL, Key::A);
        w.text("0");
        w.settle();
        w.press("Додати текст");
        assert!(w.app.textbox.open(), "нульової висоти не буває");
        w.press("Висота, мм");
        w.key(CTRL, Key::A);
        w.text("12,5");
        w.settle();
        w.press("Додати текст");
        near(bounds(&w).height(), 12.5);
        near(bounds(&w).min.y, 40.0);
        assert!(w.doc().objects[0].groups.is_empty(), "один контур — без групи");
    }

    /// Поки шукаються шрифти, над полем є ще один рядок; коли він зникає, курсор має лишитися в полі.
    #[test]
    fn cursor_stays_while_fonts_are_found() {
        let mut w = Window::tool(Tool::Text);
        w.click(30.0, 40.0);
        w.settle();
        w.frame(vec![]);
        w.text("Н");
        assert_eq!(w.app.textbox.text, "Н");
    }

    #[test]
    fn empty_text_is_not_added() {
        let mut w = open();
        for text in ["", "  "] {
            w.text(text);
            w.settle();
            w.press("Додати текст");
            assert!(w.app.textbox.open() && w.doc().objects.is_empty());
        }
        w.key(NONE, Key::Escape);
        assert!(!w.app.textbox.open());
    }

    #[test]
    fn missing_letters_are_named() {
        let mut w = open();
        w.text("Н漢");
        w.settle();
        assert_eq!(w.app.textbox.ready().unwrap().missing, ['漢']);
        w.press("Напис");
        w.key(CTRL, Key::A);
        w.text("漢");
        w.settle();
        w.press("Додати текст");
        assert!(w.app.textbox.open(), "самих лише відсутніх літер додати не можна");
    }

    #[test]
    fn keyboard_only() {
        let mut w = open();
        w.text("Н");
        w.enter();
        w.text("НН");
        w.settle();
        w.press("Праворуч");
        w.settle();
        w.key(CTRL, Key::Enter);
        assert!(!w.app.textbox.open());
        assert_eq!(w.doc().objects.len(), 3);
        let right: Vec<f64> = w.doc().objects.iter().map(|o| o.shape.bounds().unwrap().max.x).collect();
        near(right[0], right[2]);
    }

    #[test]
    fn font_is_searched_and_remembered() {
        let mut w = open();
        let font = |w: &Window| w.app.textbox.font.as_ref().map(title);
        let list: Vec<&str> = w.app.textbox.fonts.iter().flatten().map(|f| f.family.as_str()).collect();
        assert_eq!(list, ["DejaVu Sans", "Ярмарок", "Akut"], "без українських літер — останні");
        w.press("Шрифт: DejaVu Sans Book");
        w.text("ЯРМ");
        w.enter();
        assert!(w.find("Шрифт: Ярмарок Book").is_some() && w.app.textbox.open());
        w.press("Шрифт: Ярмарок Book");
        w.frame(vec![]);
        w.key(NONE, Key::ArrowDown);
        w.key(NONE, Key::ArrowDown);
        w.key(NONE, Key::ArrowUp);
        w.key(NONE, Key::ArrowDown);
        w.enter();
        assert_eq!(font(&w).as_deref(), Some("Akut Book"));
        w.press("Шрифт: Akut Book");
        w.key(NONE, Key::Escape);
        assert!(w.app.textbox.open(), "Esc закриває спершу список");
        w.key(NONE, Key::Escape);
        assert!(!w.app.textbox.open());
        w.click(10.0, 10.0);
        assert_eq!(font(&w).as_deref(), Some("Akut Book"));
    }

    #[test]
    fn stray_click_keeps_the_text() {
        let mut w = open();
        w.text("Н");
        w.click_at(pos2(300.0, 700.0));
        assert!(w.app.textbox.open() && w.app.textbox.text == "Н");
    }

    #[test]
    fn broken_font_is_explained_once() {
        let mut w = open();
        w.app.textbox.font = Some(FontInfo { path: "/немає.ttf".into(), ..font("Зниклий", true) });
        w.text("Н");
        w.settle();
        assert_eq!(w.app.textbox.made.as_ref().unwrap().1.as_ref().err().map(String::as_str), Some("Шрифт не відкрився"));
        w.press("Додати текст");
        assert!(w.app.textbox.open() && w.app.work().is_none());
    }

    #[test]
    fn fits_the_smallest_window() {
        let mut w = open();
        w.height = 480.0;
        w.text("Н");
        w.settle();
        assert!(w.find("Додати текст").is_some_and(|p| p.y < 470.0), "{:?}", w.find("Додати"));
    }

    #[test]
    fn long_text_is_not_drawn_but_added() {
        let f = Font::load(&font("DejaVu Sans", true)).unwrap();
        let w = Wanted { text: "Жаба ".repeat(4000), font: font("DejaVu Sans", true), height: 10.0, align: Align::Left };
        let s = sketch(&f, &w).unwrap();
        assert!(s.lines.is_none() && s.shapes.len() > 4000);
        assert!(sketch(&f, &Wanted { text: "Жаба".into(), ..w }).unwrap().lines.is_some());
    }
}

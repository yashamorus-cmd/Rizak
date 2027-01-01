//! Довідка: клавіші, перші кроки, «Про програму».
use crate::app::{App, Cmd, KEYS};
use crate::dialogs::modal;
use crate::theme;
use crate::tools::{NodeAct, TOOLS};
use eframe::egui::{self, Grid, Key, KeyboardShortcut, Modifiers, RichText, ScrollArea};
use rizak_core::{Order, tf, tr};

const SOURCE: &str = "https://github.com/yashamorus-cmd/Rizak";
/// Адреса переліку ліцензій бібліотек; None — рядка у вікні немає.
const LIBRARIES: Option<&str> = None;

const WIDTH: f32 = 440.0;
/// Висота сторінки: однакова для всіх, щоб перемикач не стрибав.
const HEIGHT: f32 = 420.0;
/// Скільки висоти вікна забирають заголовок, перемикач, кнопка й поля.
const AROUND: f32 = 180.0;

/// Ctrl+C, X і V приходять від egui готовими подіями, тому в KEYS їх немає.
const CLIP: [(Modifiers, Key, Cmd); 3] = [(Modifiers::COMMAND, Key::C, Cmd::Copy), (Modifiers::COMMAND, Key::X, Cmd::Cut), (Modifiers::COMMAND, Key::V, Cmd::Paste)];

const STEPS: [&str; 7] = [
    "Відкрийте файл або намалюйте інструментами ліворуч.",
    "«Перевірка» — знайдіть і виправте розриви та повтори.",
    "«Вибрати станок…» — поле візьме його розмір. Креслення поза полем — «Поставити на поле».",
    "«Шари» — робота для кожного кольору й матеріал.",
    "F5 — що й у якому порядку різатиметься.",
    "«Зберегти» — креслення.",
    "«.rd (проба)» у перегляді — файл для контролера Ruida.",
];
const WARNING: &str = "Файл .rd на станку ще не перевірено. Перший запуск — з вимкненим лазером.";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Keys,
    Steps,
    About,
}

const PAGES: [(Page, &str); 3] = [(Page::Keys, "Клавіші"), (Page::Steps, "Перші кроки"), (Page::About, "Про програму")];

#[derive(Default)]
pub struct Help {
    page: Option<Page>,
}

impl Help {
    pub fn open(&mut self, page: Page) {
        self.page = Some(page);
    }
    pub fn is_open(&self) -> bool {
        self.page.is_some()
    }
}

/// Підказка кнопки закінчується клавішею в дужках, а в довідці у клавіш своя колонка.
fn bare(tip: &'static str) -> &'static str {
    let tip = tr(tip);
    tip.rsplit_once(" (").map_or(tip, |x| x.0)
}

/// Назва команди — та сама, що на кнопках і в меню.
fn title(cmd: Cmd) -> &'static str {
    match cmd {
        Cmd::New => tr("Нове креслення"),
        Cmd::Open => tr("Відкрити"),
        Cmd::Save => tr("Зберегти"),
        Cmd::SaveAs => tr("Зберегти як…"),
        Cmd::Undo => bare("Скасувати (Ctrl+Z)"),
        Cmd::Redo => tr("Повернути"),
        Cmd::All => tr("Вибрати все"),
        Cmd::Fit => tr("Показати все"),
        Cmd::Preview => tr("Перегляд шляху"),
        Cmd::Escape => tr("Перервати або зняти вибір"),
        Cmd::Tool(t) => TOOLS.iter().find(|i| i.tool == t).map_or("", |i| bare(i.tip)),
        Cmd::Units => tr("Змінити одиниці"),
        Cmd::Repair => tr("Виправити"),
        Cmd::Snaps => tr("Прив'язки"),
        Cmd::Help => tr("Довідка"),
        Cmd::Fullscreen => tr("На весь екран"),
        Cmd::Quit => tr("Вийти"),
        Cmd::Delete => tr("Видалити"),
        Cmd::Duplicate => tr("Дублювати"),
        Cmd::Copy => tr("Копіювати"),
        Cmd::Cut => tr("Вирізати"),
        Cmd::Paste => tr("Вставити"),
        Cmd::Group => tr("Згрупувати"),
        Cmd::Ungroup => tr("Розгрупувати"),
        Cmd::UngroupAll => tr("Розгрупувати все"),
        Cmd::Nudge(..) => tr("Зсув на крок сітки, Shift — на 10"),
        Cmd::Node(act) => match act {
            NodeAct::Delete => tr("Прибрати вузол"),
            NodeAct::Break => tr("Розірвати контур у вузлі"),
            NodeAct::Start => tr("Почати різ звідси"),
            NodeAct::Close => tr("Замкнути контур"),
            NodeAct::Fillet => tr("Скруглити"),
            NodeAct::Chamfer => tr("Фаска"),
        },
        Cmd::Order(to) => match to {
            Order::Back => tr("Різати першим"),
            Order::Down => tr("Різати раніше"),
            Order::Up => tr("Різати пізніше"),
            Order::Front => tr("Різати останнім"),
        },
    }
}

/// Рядок сторінки «Клавіші»: сполучення й що воно робить.
type Row = (String, &'static str);

/// Сполучення звичними словами; на macOS замість Ctrl — ⌘.
fn keys(ctx: &egui::Context, modifiers: Modifiers, key: Key, cmd: Cmd) -> String {
    match cmd {
        Cmd::Nudge(..) => tr("Стрілки").into(),
        _ => ctx.format_shortcut(&KeyboardShortcut::new(modifiers, key)).replace("Escape", "Esc"),
    }
}

/// Кілька сполучень однієї команди — в одному рядку.
fn commands(ctx: &egui::Context) -> Vec<Row> {
    let mut rows: Vec<(Vec<String>, &str)> = vec![];
    for (modifiers, key, cmd) in KEYS.into_iter().chain(CLIP) {
        let (keys, name) = (keys(ctx, modifiers, key, cmd), title(cmd));
        match rows.iter_mut().find(|r| r.1 == name) {
            Some(row) if row.0.contains(&keys) => {}
            Some(row) => row.0.push(keys),
            None => rows.push((vec![keys], name)),
        }
    }
    rows.into_iter().map(|(keys, name)| (keys.join(tr(" або ")), name)).collect()
}

/// Усе, що є на сторінці «Клавіші». Останні розділи — клавіші, які полотно й вікна обробляють самі.
fn sections(ctx: &egui::Context) -> Vec<(&'static str, Vec<Row>)> {
    let ctrl = ctx.format_modifiers(Modifiers::COMMAND);
    let own = |rows: &[(&str, &'static str)]| rows.iter().map(|r| (r.0.to_owned(), r.1)).collect();
    vec![
        (tr("Інструменти"), TOOLS.iter().map(|t| (keys(ctx, Modifiers::NONE, t.key, Cmd::Tool(t.tool)), title(Cmd::Tool(t.tool)))).collect()),
        (tr("Команди"), commands(ctx)),
        (tr("Вибір"), vec![(tr("Shift+клік").into(), tr("Додати до вибраного або зняти")), (tf!("{}+клік", ctrl), tr("Один об'єкт із групи"))]),
        (
            tr("Малювання"),
            own(&[
                ("Enter", tr("Прийняти розмір, закінчити ламану")),
                ("C", tr("Замкнути ламану")),
                ("Backspace", tr("Стерти цифру або вершину ламаної")),
                ("Shift", tr("Крок 15°, квадрат, коло")),
                (tr("Пробіл"), tr("Тримати й тягнути — рухати полотно")),
            ]),
        ),
        (tr("Вікно «Текст»"), vec![(ctx.format_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Enter)), tr("Додати текст"))]),
        (tr("Перегляд шляху"), own(&[("← →", tr("Сусідня лінія, Shift — через 10")), ("Home", tr("На початок")), ("End", tr("У кінець"))])),
    ]
}

fn keys_page(ui: &mut egui::Ui) {
    let p = theme::of(ui);
    for (name, rows) in sections(ui.ctx()) {
        ui.label(RichText::new(name).strong());
        Grid::new(name).num_columns(2).min_col_width(150.0).spacing([16.0, 4.0]).show(ui, |ui| {
            for (keys, what) in rows {
                ui.label(RichText::new(keys).color(p.accent));
                ui.label(what);
                ui.end_row();
            }
        });
        ui.add_space(6.0);
    }
}

fn steps_page(ui: &mut egui::Ui) {
    for (i, step) in STEPS.iter().enumerate() {
        ui.label(format!("{}. {}", i + 1, tr(step)));
    }
    ui.add_space(6.0);
    ui.colored_label(theme::of(ui).bad, tr(WARNING));
}

fn about_page(ui: &mut egui::Ui) {
    ui.label(RichText::new("Rizak").size(28.0).strong().color(theme::of(ui).accent));
    ui.label(tf!("Версія {}", env!("CARGO_PKG_VERSION")));
    ui.label(tr("Відкритий редактор креслень для лазера, ЧПК і плотера."));
    ui.label(tr("Ліцензія GPL-3.0-or-later: вільна програма, без гарантій."));
    ui.hyperlink(SOURCE);
    if let Some(url) = LIBRARIES {
        ui.hyperlink_to(tr("Ліцензії бібліотек"), url);
    }
    ui.label(tr("Не пов'язано з виробниками станків, контролерів і інших програм."));
}

impl App {
    pub fn help_window(&mut self, ctx: &egui::Context) {
        let Some(mut page) = self.help.page else { return };
        // клавіша, що відкрила довідку, її ж і закриває
        let again = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F1));
        let height = (ctx.content_rect().height() - AROUND).clamp(80.0, HEIGHT);
        let (done, close) = modal(ctx, "help", tr("Довідка"), |ui| {
            ui.set_width(WIDTH);
            ui.horizontal(|ui| PAGES.iter().for_each(|(p, name)| drop(ui.selectable_value(&mut page, *p, tr(name)))));
            ui.separator();
            ScrollArea::vertical().id_salt(PAGES.iter().position(|p| p.0 == page)).max_height(height).min_scrolled_height(height).auto_shrink(false).show(ui, |ui| match page {
                Page::Keys => keys_page(ui),
                Page::Steps => steps_page(ui),
                Page::About => about_page(ui),
            });
            ui.button(tr("Закрити")).clicked().then_some(())
        });
        self.help.page = (done.is_none() && !close && !again).then_some(page);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{NONE, Window};
    use eframe::egui::{Event, PointerButton, Rect, accesskit::Role, pos2, vec2};

    /// Лише довідка, без решти вікна.
    fn frame(w: &mut Window, events: Vec<Event>) -> Vec<(Role, String, Rect)> {
        w.ctx.enable_accesskit();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Default::default(), vec2(1280.0, w.height))), events, ..Default::default() };
        let mut out = w.ctx.run_ui(input, |ui| w.app.help_window(&ui.ctx().clone()));
        out.textures_delta.clear();
        let nodes = out.platform_output.accesskit_update.map(|t| t.nodes).unwrap_or_default();
        let rect = |b: egui::accesskit::Rect| Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32));
        nodes.iter().filter_map(|(_, n)| Some((n.role(), n.label().or(n.value())?.to_owned(), rect(n.bounds()?)))).collect()
    }
    fn shown(w: &mut Window) -> Vec<(Role, String, Rect)> {
        frame(w, vec![]);
        frame(w, vec![])
    }
    fn sees(w: &mut Window, text: &str) -> bool {
        shown(w).iter().any(|n| n.1 == text)
    }
    fn press(w: &mut Window, name: &str) {
        let pos = shown(w).iter().find(|n| n.0 != Role::Label && n.1 == name).unwrap_or_else(|| panic!("немає «{name}»")).2.center();
        frame(w, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(w, vec![Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: NONE }]);
        }
    }
    fn key(w: &mut Window, key: Key) {
        frame(w, vec![Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers: NONE }]);
    }

    /// Рядки зводяться за назвою команди: однаковий переклад двох команд склеїв би їх.
    #[test]
    fn translation_keeps_every_row() {
        rizak_core::add_translations(crate::en_window::EN);
        let ctx = Window::new().ctx;
        let lengths = || sections(&ctx).iter().map(|s| s.1.len()).collect::<Vec<_>>();
        let uk = lengths();
        rizak_core::set_lang(rizak_core::Lang::En);
        let (en, undo) = (lengths(), title(Cmd::Undo));
        rizak_core::set_lang(rizak_core::Lang::Uk);
        assert_eq!((en, undo, title(Cmd::Undo)), (uk, "Undo", "Скасувати"));
    }

    #[test]
    fn every_key_is_listed_once() {
        let ctx = Window::new().ctx;
        let all = sections(&ctx);
        let rows = |name: &str| all.iter().find(|s| s.0 == name).unwrap().1.clone();
        let (commands, tools) = (rows("Команди"), rows("Інструменти"));
        for (m, k, cmd) in KEYS.into_iter().chain(CLIP) {
            let found = commands.iter().filter(|r| r.0.split(" або ").any(|x| x == keys(&ctx, m, k, cmd))).collect::<Vec<_>>();
            assert!(found.len() == 1 && found[0].1 == title(cmd), "{cmd:?}: {found:?}");
        }
        for t in &TOOLS {
            assert!(tools.contains(&(t.key.name().into(), title(Cmd::Tool(t.tool)))), "{:?}", t.tool);
        }
        let mut names = vec![];
        for (section, rows) in &all {
            assert!(!section.is_empty() && !rows.is_empty());
            for (i, (keys, name)) in rows.iter().enumerate() {
                assert!(!keys.trim().is_empty() && !name.trim().is_empty() && !name.contains('('), "{keys}: {name}");
                assert!(rows[i + 1..].iter().all(|r| r.0 != *keys), "{section}: {keys} двічі");
                assert!(!names.contains(name), "«{name}» двічі");
                names.push(name);
            }
        }
    }

    #[test]
    fn same_command_shares_a_row() {
        let rows = commands(&Window::new().ctx);
        let keys = |name| rows.iter().find(|r| r.1 == name).unwrap().0.as_str();
        if !cfg!(target_os = "macos") {
            assert_eq!(keys("Повернути"), "Ctrl+Shift+Z або Ctrl+Y");
            assert_eq!((keys("Копіювати"), keys(title(Cmd::Escape))), ("Ctrl+C", "Esc"));
        }
        assert_eq!(keys(title(Cmd::Nudge(1, 0))), "Стрілки");
        // під однією назвою не сховалися різні команди
        for (i, a) in KEYS.iter().enumerate() {
            let nudges = |b: Cmd| matches!((a.2, b), (Cmd::Nudge(..), Cmd::Nudge(..)));
            assert!(KEYS[i + 1..].iter().all(|b| a.2 == b.2 || nudges(b.2) || title(a.2) != title(b.2)), "{:?}", a.2);
        }
        for (m, _, cmd) in KEYS {
            if let Cmd::Nudge(x, y) = cmd {
                assert_eq!(x.abs() + y.abs(), if m.shift { 10 } else { 1 }, "довідка обіцяє крок і 10 кроків");
            }
        }
    }

    /// Кнопки й вкладки, на які посилаються кроки, справді так називаються.
    #[test]
    fn steps_name_real_buttons() {
        let code = [include_str!("panels.rs"), include_str!("tabs.rs"), include_str!("machine.rs"), include_str!("preview.rs")].concat();
        for name in STEPS.iter().flat_map(|s| s.split('«').skip(1)).filter_map(|s| s.split_once('»')).map(|s| s.0) {
            assert!(code.contains(&format!("\"{name}\"")), "немає «{name}»");
        }
    }

    #[test]
    fn pages_switch_and_window_closes() {
        let version = format!("Версія {}", env!("CARGO_PKG_VERSION"));
        let mut w = Window::new();
        assert!(!w.app.help.is_open() && !sees(&mut w, "Довідка"));
        w.app.help.open(Page::Keys);
        assert!(sees(&mut w, "Лінійка") && !sees(&mut w, &version));
        press(&mut w, "Перші кроки");
        assert!(sees(&mut w, WARNING) && !sees(&mut w, "Лінійка"));
        press(&mut w, "Про програму");
        assert!(sees(&mut w, &version) && sees(&mut w, SOURCE) && !sees(&mut w, WARNING));
        press(&mut w, "Закрити");
        assert!(!w.app.help.is_open() && !sees(&mut w, "Довідка"));
        for k in [Key::Escape, Key::F1] {
            w.app.help.open(Page::About);
            assert!(sees(&mut w, &version));
            key(&mut w, k);
            assert!(!w.app.help.is_open(), "{k:?}");
        }
    }

    #[test]
    fn pages_fit_the_window() {
        for height in [360.0, 800.0] {
            let mut w = Window::new();
            w.height = height;
            for (page, _) in PAGES {
                w.app.help.open(page);
                let nodes = shown(&mut w);
                let close = nodes.iter().find(|n| n.1 == "Закрити").unwrap().2;
                assert!(close.top() > 0.0 && close.bottom() < height, "{page:?}, {height}: {close}");
                let right = close.left() + WIDTH;
                for (_, text, r) in nodes.iter().filter(|n| n.0 == Role::Label) {
                    assert!(r.right() <= right, "«{text}» ширше за вікно на {}", r.right() - right);
                }
            }
        }
    }
}

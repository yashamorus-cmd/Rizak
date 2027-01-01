//! Панелі навколо полотна. Кожна повертає команду, якщо її вибрали.
use crate::app::{App, Cmd, Slot};
use crate::icons::{self, Icon};
use crate::opened::{Opened, Summary};
use crate::tabs::TABS;
use crate::text::{OBJECTS, PARTS, PROBLEMS, count, describe, num, parse_num, size};
use crate::theme::{self, Palette};
use crate::tools::{Info, NodeAct, TOOLS, Tool};
use eframe::egui::{
    self, Align, Button, Color32, DragValue, Frame, Label, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke, UiBuilder, Vec2, collapsing_header::CollapsingState, pos2,
    vec2,
};
use rizak_core::{Kind, tf, tr};
use rizak_formats::Level;

pub const ROW: f32 = 27.0;

/// Список будь-якої довжини: будуємо лише видимі рядки. Повертає рядок, по якому клікнули.
pub fn rows(ui: &mut egui::Ui, n: usize, active: impl Fn(usize) -> bool, mut draw: impl FnMut(&mut egui::Ui, usize)) -> Option<usize> {
    let p = theme::of(ui);
    let (id, all) = ui.allocate_space(vec2(ui.available_width(), n as f32 * ROW));
    let row = |y: f32| ((y - all.top()) / ROW).max(0.0) as usize;
    let mut clicked = None;
    for i in row(ui.clip_rect().top())..(row(ui.clip_rect().bottom()) + 1).min(n) {
        let r = Rect::from_min_size(pos2(all.left(), all.top() + i as f32 * ROW), vec2(all.width(), ROW));
        let resp = ui.interact(r, id.with(i), Sense::click());
        if active(i) {
            ui.painter().rect_filled(r, 5.0, p.accent.gamma_multiply(0.22));
        } else if resp.hovered() {
            ui.painter().rect_filled(r, 5.0, p.raised);
        }
        if resp.clicked() {
            clicked = Some(i);
        }
        let mut line = ui.new_child(UiBuilder::new().id_salt(i).max_rect(r.shrink2(vec2(6.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
        line.style_mut().interaction.selectable_labels = false;
        draw(&mut line, i);
    }
    clicked
}

pub fn right(ui: &mut egui::Ui, text: impl Into<String>) {
    let p = theme::of(ui);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(text).color(p.weak)));
}

pub fn note(ui: &mut egui::Ui, text: impl Into<String>) {
    let p = theme::of(ui);
    ui.label(RichText::new(text).small().color(p.weak));
}

pub fn swatch(ui: &mut egui::Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
    ui.painter().rect_filled(r, 3.0, color);
}

/// Мала відстань не повинна виглядати як нуль.
fn small(v: f64) -> String {
    if v > 0.0 && v < 0.001 { tr("менше 0,001").into() } else { num(v) }
}

/// Поле налаштування: число тягнуть або вписують, з комою чи крапкою.
fn real(v: &mut f64, range: std::ops::RangeInclusive<f64>, speed: f64) -> DragValue<'_> {
    DragValue::new(v).range(range).speed(speed).max_decimals(3).update_while_editing(false).custom_formatter(|v, _| num(v)).custom_parser(parse_num)
}

impl App {
    pub fn toolbar(&mut self, ui: &mut egui::Ui) -> Option<Cmd> {
        let mut cmd = None;
        crate::window::handle(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let idle = !self.runs(Slot::File);
            let o = self.opened.as_ref();
            let mut add = |ui: &mut egui::Ui, icon, label, tip, enabled, c| {
                if icons::button(ui, icon, label, tip, enabled, false) {
                    cmd = Some(c);
                }
            };
            add(ui, Icon::New, "", tr("Нове креслення (Ctrl+N)"), idle, Cmd::New);
            add(ui, Icon::Open, tr("Відкрити"), tr("Відкрити DXF, SVG, PLT або PDF (Ctrl+O)"), idle, Cmd::Open);
            add(ui, Icon::Save, tr("Зберегти"), tr("Зберегти (Ctrl+S)"), idle && o.is_some(), Cmd::Save);
            add(ui, Icon::SaveAs, "", tr("Зберегти як… (Ctrl+Shift+S)"), idle && o.is_some(), Cmd::SaveAs);
            ui.separator();
            let edit = !self.preview.on;
            add(ui, Icon::Undo, "", tr("Скасувати (Ctrl+Z)"), edit && o.is_some_and(|o| o.history.can_undo()), Cmd::Undo);
            add(ui, Icon::Redo, "", tr("Повернути (Ctrl+Shift+Z або Ctrl+Y)"), edit && o.is_some_and(|o| o.history.can_redo()), Cmd::Redo);
            ui.separator();
            add(ui, Icon::Fit, "", tr("Показати все (F)"), o.is_some(), Cmd::Fit);
            if icons::button(ui, Icon::Preview, "", tr("Перегляд шляху (F5)"), self.opened.is_some(), self.preview.on) {
                cmd = Some(Cmd::Preview);
            }
            if edit {
                cmd = self.options(ui).or(cmd);
            }
            if let Some(w) = self.work() {
                ui.add_space(8.0);
                ui.spinner();
                ui.add_space(4.0);
                ui.label(w);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                crate::window::buttons(ui);
                let (icon, tip, to) = match ui.visuals().dark_mode {
                    true => (Icon::Sun, tr("Світла тема"), egui::Theme::Light),
                    false => (Icon::Moon, tr("Темна тема"), egui::Theme::Dark),
                };
                if icons::button(ui, icon, "", tip, true, false) {
                    ui.ctx().set_theme(to);
                }
                if ui.button("?").on_hover_text(tr("Довідка (F1)")).clicked() {
                    cmd = Some(Cmd::Help);
                }
                // на кнопці — мова, на яку перемкне: її впізнає й той, хто нинішньої не читає
                let now = rizak_core::lang();
                for other in rizak_core::Lang::ALL.into_iter().filter(|l| *l != now) {
                    if ui.button(other.code().to_uppercase()).on_hover_text(other.name()).clicked() {
                        self.set_language(other);
                    }
                }
            });
        });
        cmd
    }

    /// Поля активного інструмента.
    fn options(&mut self, ui: &mut egui::Ui) -> Option<Cmd> {
        let (tool, set) = (self.tool, &mut self.canvas.set);
        let mut act = None;
        if !matches!(tool, Tool::Rounded | Tool::Polygon | Tool::Star | Tool::Node) {
            return None;
        }
        ui.separator();
        ui.spacing_mut().item_spacing.x = 6.0;
        match tool {
            Tool::Node => {
                let (some, open) = (!self.canvas.nodes.ids.is_empty(), self.canvas.nodes.object().is_some());
                ui.label(tr("Кут"));
                ui.add(real(&mut set.radius, 0.0..=10_000.0, 0.1).suffix(tr(" мм")));
                let mut add = |ui: &mut egui::Ui, on, name, tip, a| {
                    if ui.add_enabled(on, Button::new(name)).on_hover_text(tip).clicked() {
                        act = Some(Cmd::Node(a));
                        ui.close();
                    }
                };
                add(ui, some, tr("Скруглити"), tr("Дуга такого радіуса"), NodeAct::Fillet);
                add(ui, some, tr("Фаска"), tr("Стільки мм уздовж кожної сторони"), NodeAct::Chamfer);
                ui.menu_button(tr("Ще"), |ui| {
                    add(ui, some, tr("Прибрати вузол (Delete)"), tr("Сусіди з'єднаються прямою"), NodeAct::Delete);
                    add(ui, some, tr("Розірвати контур (B)"), tr("Замкнений контур стане лінією, а лінія — двома"), NodeAct::Break);
                    add(ui, some, tr("Почати різ звідси"), tr("Лише для замкненого контуру"), NodeAct::Start);
                    add(ui, open, tr("Замкнути контур"), tr("З'єднати кінці прямою"), NodeAct::Close);
                });
            }
            Tool::Rounded => {
                ui.label(tr("Радіус"));
                ui.add(real(&mut set.radius, 0.0..=10_000.0, 0.1).suffix(tr(" мм")));
            }
            Tool::Polygon => {
                ui.label(tr("Кутів"));
                ui.add(DragValue::new(&mut set.corners).range(3..=1000).speed(0.1).update_while_editing(false));
            }
            _ => {
                ui.label(tr("Променів"));
                ui.add(DragValue::new(&mut set.rays).range(3..=1000).speed(0.1).update_while_editing(false));
                ui.label(tr("Внутрішній радіус"));
                let mut percent = set.inner * 100.0;
                if ui.add(real(&mut percent, 1.0..=99.0, 0.5).suffix(" %")).changed() {
                    set.inner = percent / 100.0;
                }
            }
        }
        act
    }

    pub fn tools(&self, ui: &mut egui::Ui) -> Option<Cmd> {
        ui.spacing_mut().item_spacing.y = 4.0;
        // у низькому вікні всі інструменти не вміщаються
        let button = |ui: &mut egui::Ui, t: &Info| icons::show(ui, t.icon, "", tr(t.tip), true, self.tool == t.tool).on_hover_text(tr(t.hint)).clicked();
        let list = |ui: &mut egui::Ui| TOOLS.iter().filter(|t| button(ui, t)).map(|t| Cmd::Tool(t.tool)).last();
        ScrollArea::vertical().show(ui, list).inner
    }

    /// Меню полотна по правій кнопці.
    pub fn menu(&self, ui: &mut egui::Ui) -> Option<Cmd> {
        let sum = self.opened.as_ref().and_then(|o| o.summary.as_ref());
        let (some, groups) = (sum.is_some(), sum.is_some_and(|s| s.grouped));
        let items = [
            Some((tr("Вирізати"), "Ctrl+X", some, Cmd::Cut)),
            Some((tr("Копіювати"), "Ctrl+C", some, Cmd::Copy)),
            Some((tr("Вставити"), "Ctrl+V", !self.clip.doc.objects.is_empty(), Cmd::Paste)),
            Some((tr("Дублювати"), "Ctrl+D", some, Cmd::Duplicate)),
            Some((tr("Видалити"), "Delete", some, Cmd::Delete)),
            None,
            Some((tr("Згрупувати"), "Ctrl+G", sum.is_some_and(Summary::can_group), Cmd::Group)),
            Some((tr("Розгрупувати"), "Ctrl+U", groups, Cmd::Ungroup)),
            Some((tr("Розгрупувати все"), "", groups, Cmd::UngroupAll)),
        ];
        let mut cmd = None;
        ui.set_min_width(210.0);
        for item in items {
            match item {
                None => drop(ui.separator()),
                Some((name, keys, on, c)) => {
                    if ui.add_enabled(on, Button::new(name).shortcut_text(&*crate::text::keys(keys))).clicked() {
                        cmd = Some(c);
                        ui.close();
                    }
                }
            }
        }
        cmd
    }

    pub fn status(&mut self, ui: &mut egui::Ui) {
        let p = theme::of(ui);
        let mut put = None;
        ui.horizontal(|ui| {
            let Some(o) = &self.opened else { return drop(ui.label(RichText::new(tr("Файл не відкрито")).color(p.weak))) };
            if let Some(b) = o.scene.total {
                ui.label(tf!("Креслення {}", size(b.width(), b.height())));
                ui.separator();
            }
            let out = o.outside(&self.canvas.set.desk);
            if !out.is_empty() {
                let by = o.to_desk(&self.canvas.set.desk);
                let button = ui.add_enabled(by.is_some(), Button::new(tr("Поставити на поле")));
                let tip = tf!("{} поза полем", count(out.len(), OBJECTS));
                if button.on_hover_text(tip).on_disabled_hover_text(tr("Креслення більше за поле")).clicked() {
                    put = by;
                }
                ui.separator();
            }
            // координати — справа й на сталому місці, легенда займає решту
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(c) = self.cursor {
                    ui.monospace(format!("X {:>9}  Y {:>9}", num((c.x * 100.0).round() / 100.0), num((c.y * 100.0).round() / 100.0)));
                }
                ui.separator();
                let set = &mut self.canvas.set;
                ui.add(real(&mut set.step, 0.01..=1000.0, 0.05).suffix(tr(" мм"))).on_hover_text(tr("Крок сітки й стрілок"));
                ui.label(tr("Сітка"));
                ui.toggle_value(&mut set.snaps, tr("Прив'язки")).on_hover_text(tr("Кінці, середини, центри й сітка (F3)"));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.legend(ui));
            });
        });
        if let (Some(by), Some(o)) = (put, &mut self.opened) {
            o.put_on_desk(by);
        }
    }

    pub fn side(&mut self, ui: &mut egui::Ui) -> Option<Cmd> {
        let p = theme::of(ui);
        let mut cmd = None;
        Frame::new().inner_margin(Margin { left: 12, right: 12, top: 8, bottom: 4 }).show(ui, |ui| {
            self.machine_button(ui);
            self.desk_row(ui);
        });
        ui.spacing_mut().item_spacing.y = 0.0;
        for row in TABS.chunks(3) {
            ui.columns(3, |c| {
                for (ui, t) in c.iter_mut().zip(row) {
                    let (tab, name) = (t.tab, tr(t.name));
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                    let on = self.tab == tab;
                    let ink = if on || resp.hovered() { p.text } else { p.weak };
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, name, egui::TextStyle::Button.resolve(ui.style()), ink);
                    if on {
                        ui.painter().hline(r.x_range(), r.bottom() - 1.0, Stroke::new(2.0, p.accent));
                    }
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, name));
                    if resp.clicked() {
                        self.tab = tab;
                    }
                }
            });
        }
        let line = ui.cursor().top();
        ui.painter().hline(ui.max_rect().x_range(), line, Stroke::new(1.0, p.border));
        let inner = Frame::new().inner_margin(Margin::symmetric(12, 10));
        if self.opened.as_ref().is_some_and(|o| !o.selected.is_empty()) {
            // у низькому вікні властивості прокручуються, а не витісняють вкладку
            let height = (self.picked_height + 20.0).min(ui.available_height() * 0.5);
            egui::Panel::bottom("picked").frame(inner.fill(p.raised)).exact_size(height).show(ui, |ui| {
                let out = ScrollArea::vertical().id_salt("picked").auto_shrink(false).show(ui, |ui| self.picked(ui));
                (self.picked_height, cmd) = (out.content_size.y, out.inner);
            });
        }
        egui::CentralPanel::no_frame().frame(inner).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            cmd = (self.tab.info().show)(self, ui).or(cmd);
        });
        cmd
    }

    pub fn check(&mut self, ui: &mut egui::Ui) -> Option<Cmd> {
        let p = theme::of(ui);
        let checking = self.runs(Slot::Check);
        ui.horizontal(|ui| {
            ui.label(tr("Допуск"));
            ui.add(real(&mut self.tol, 0.001..=10.0, 0.005).suffix(tr(" мм")));
        });
        note(ui, tr("Менші розриви — помилка, більші — задум."));
        let ready = self.opened.as_ref().and_then(|o| o.check.as_ref()).map(|c| c.groups.iter().all(Vec::is_empty));
        let chosen = self.opened.as_ref().and_then(|o| o.check.as_ref()).map_or(0, |c| c.groups.iter().flatten().filter(|&&i| c.chosen[i]).count());
        let mut cmd = None;
        match ready {
            None if checking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Перевіряю…"));
                });
            }
            None => {
                if self.primary(ui, tr("Перевірити"), true)
                    && let Some(o) = &mut self.opened
                {
                    o.want_check = true;
                }
            }
            Some(true) => drop(ui.label(RichText::new(tr("Проблем не знайдено")).strong().color(p.good))),
            Some(false) => {
                let stale = self.opened.as_ref().is_some_and(|o| o.needs_check(self.tol));
                if self.primary(ui, &tf!("Виправити: {}", chosen), chosen > 0 && !stale && !self.runs(Slot::Repair)) {
                    cmd = Some(Cmd::Repair);
                }
            }
        }
        let o = self.opened.as_mut()?;
        if o.visible.contains(&false) {
            note(ui, tr("Проблеми схованих шарів не показано."));
        }
        ui.separator();
        let mut focus = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let doc = o.history.doc();
            let Some(c) = &mut o.check else { return };
            for (g, list) in c.groups.iter().enumerate().filter(|g| !g.1.is_empty()) {
                let fixable = c.problems[list[0]].fixable();
                let on = list.iter().filter(|&&i| c.chosen[i]).count();
                let head = CollapsingState::load_with_default_open(ui.ctx(), ui.make_persistent_id(("problems", g)), list.len() <= 30);
                head.show_header(ui, |ui| {
                    if fixable {
                        let (mut all, part) = (on == list.len(), on > 0 && on < list.len());
                        if ui.add(egui::Checkbox::without_text(&mut all).indeterminate(part)).on_hover_text(tr("Позначити всі")).changed() {
                            list.iter().for_each(|&i| c.chosen[i] = all);
                        }
                    }
                    ui.label(RichText::new(tr(PROBLEMS[g].0)).strong());
                    right(ui, list.len().to_string());
                })
                .body_unindented(|ui| {
                    note(ui, tr(PROBLEMS[g].1));
                    let clicked = rows(
                        ui,
                        list.len(),
                        |n| c.focused == Some(list[n]),
                        |ui, n| {
                            let i = list[n];
                            let problem = &c.problems[i];
                            if fixable {
                                ui.checkbox(&mut c.chosen[i], "");
                            }
                            let object = problem.objects.first().map(|&i| &doc.objects[i]);
                            ui.label(match problem.kind {
                                Kind::Gap { dist } => tf!("Розрив {} мм", small(dist)),
                                Kind::Overlap { length } => tf!("Збіг на {} мм", small(length)),
                                _ => object.map_or(String::new(), |o| describe(&o.shape)),
                            });
                            right(ui, object.map_or("", |o| doc.layers[o.layer].name.as_str()));
                        },
                    );
                    focus = focus.or(clicked.map(|n| list[n]));
                });
                ui.add_space(4.0);
            }
        });
        if let Some(i) = focus {
            o.focus_problem(i);
        }
        cmd
    }

    /// Чи є свіжий поділ; якщо ні — пропонує поділити або показує, що він рахується.
    pub fn split_first(&mut self, ui: &mut egui::Ui) -> bool {
        let running = self.runs(Slot::Parts);
        let Some(o) = &self.opened else { return false };
        if o.split_ready() {
            return true;
        }
        if o.want_split {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Шукаю деталі…"));
            });
        } else if self.primary(ui, tr("Розбити на деталі"), !running)
            && let Some(o) = &mut self.opened
        {
            o.want_split = true;
        }
        false
    }

    pub fn parts(&mut self, ui: &mut egui::Ui) {
        let p = theme::of(ui);
        let ready = self.split_first(ui);
        note(ui, tr("Шари з рамкою аркуша й розмірами спершу сховайте."));
        let Some(o) = &mut self.opened else { return };
        let Some(s) = o.split.as_ref().filter(|_| ready) else { return };
        ui.separator();
        ui.label(
            RichText::new(match s.parts.parts.len() {
                0 => tr("Замкнених деталей немає").into(),
                n => count(n, PARTS),
            })
            .strong(),
        );
        if let Some(n) = o.grouped {
            let text = if n > 0 {
                tf!("Створено груп: {}", n)
            } else {
                tr("Нових груп немає: деталі вже згруповано або з одного контуру.").into()
            };
            ui.label(RichText::new(text).color(p.good));
        }
        let mut focus = None;
        let mut tie = false;
        if !s.parts.parts.is_empty() {
            tie = ui.button(tr("Згрупувати деталі")).on_hover_text(tr("Деталь з отворами й гравіюванням — одна група")).clicked();
        }
        let loose = s.parts.loose.len();
        if loose > 0 {
            let clicked = rows(
                ui,
                1,
                |_| false,
                |ui, _| {
                    swatch(ui, p.weak);
                    ui.label(tr("Поза деталями"));
                    right(ui, count(loose, OBJECTS));
                },
            );
            focus = clicked.map(|_| None);
        }
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let clicked = rows(
                ui,
                s.parts.parts.len(),
                |i| s.focused == Some(i),
                |ui, i| {
                    let part = &s.parts.parts[i];
                    swatch(ui, p.part(i));
                    ui.label(RichText::new((i + 1).to_string()).strong());
                    ui.label(size(part.bounds.width(), part.bounds.height()));
                    if !part.holes.is_empty() {
                        right(ui, count(part.holes.len(), ["отвір", "отвори", "отворів"]));
                    }
                },
            );
            focus = focus.or(clicked.map(Some));
        });
        if let Some(f) = focus {
            o.focus_part(f);
        }
        if tie {
            o.group_parts();
        }
    }

    pub fn file(&mut self, ui: &mut egui::Ui) -> Option<Cmd> {
        let p = theme::of(ui);
        let busy = self.runs(Slot::File);
        let o = self.opened.as_ref()?;
        let (mut cmd, mut recent) = (None, None);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let path = |ui: &mut egui::Ui, name: &str, path: &std::path::Path| {
                note(ui, name);
                ui.add(Label::new(path.display().to_string()).wrap());
            };
            if let Some(from) = &o.path {
                path(ui, tr("Відкрито з"), from);
            }
            if let Some(to) = &o.saved_to {
                path(ui, tr("Збережено в"), to);
            }
            if o.path.is_none() {
                ui.label(tr("Нове креслення, розміри в мм"));
                recent = self.recent_list(ui);
                return;
            }
            ui.add_space(4.0);
            note(ui, tr("Одиниці у файлі"));
            ui.horizontal(|ui| {
                ui.label(o.units.name());
                if ui.add_enabled(!busy, Button::new(tr("Змінити…"))).on_hover_text(tr("Якщо розмір неправильний")).clicked() {
                    cmd = Some(Cmd::Units);
                }
            });
            ui.separator();
            report(ui, o, p);
            recent = self.recent_list(ui);
        });
        if let Some(path) = recent {
            self.open_recent(&ui.ctx().clone(), path);
        }
        cmd
    }
}

fn report(ui: &mut egui::Ui, o: &Opened, p: &Palette) {
    let r = &o.report;
    ui.label(RichText::new(tf!("Перенесено {} з {} об'єктів", r.imported, r.seen)).strong());
    if r.skipped == 0 && r.of(Level::Changed).next().is_none() {
        ui.label(RichText::new(tr("Без втрат і змін")).color(p.good));
    }
    for (level, title) in [(Level::Skipped, tr("Не перенесено")), (Level::Changed, tr("Змінено")), (Level::Note, tr("До відома"))] {
        let mut items = r.of(level).peekable();
        if items.peek().is_none() {
            continue;
        }
        ui.add_space(6.0);
        let title = RichText::new(title).strong();
        ui.label(if level == Level::Note { title } else { title.color(p.bad) });
        for i in items {
            let place = if i.layer.is_empty() { String::new() } else { tf!(" — шар «{}»", i.layer) };
            ui.label(format!("• {}{place}: {}", i.text, i.count));
        }
    }
}

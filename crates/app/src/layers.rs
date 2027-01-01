//! Вкладка «Шари»: видимість, активний шар, назви й кольори.
use crate::app::App;
use crate::jobs::{Job, numbered};
use crate::opened::COLORS;
use crate::panels::{ROW, note, right, rows, swatch};
use crate::props::field;
use crate::theme;
use eframe::egui::{self, Align, Label, Layout, Rect, RichText, ScrollArea, Sense, Stroke, UiBuilder, Vec2, pos2};
use rizak_core::tr;

/// Скільки рядків списку видно завжди, хоч би як мало було місця.
const MIN_ROWS: f32 = 3.0;
/// Менше за це, точок, верхній частині не лишаємо: інакше в ній не видно й одного поля.
const MIN_HEAD: f32 = 80.0;

impl App {
    pub fn layers(&mut self, ui: &mut egui::Ui) {
        // у низькому вікні панель вибраного займає пів висоти: верх прокручується, а список лишається видним
        let room = (ui.available_height() - MIN_ROWS * ROW).max(MIN_HEAD);
        ScrollArea::vertical().id_salt("layer head").max_height(room).show(ui, |ui| self.layer_head(ui));
        self.layer_list(ui);
    }

    /// Кнопки, активний шар і що верстат робить його кольором.
    fn layer_head(&mut self, ui: &mut egui::Ui) {
        let p = theme::of(ui);
        let Some(o) = &mut self.opened else { return };
        ui.horizontal(|ui| {
            if ui.button(tr("Показати всі")).clicked() {
                o.show_layers(|_, _| true);
            }
            if ui.button(tr("Сховати всі")).clicked() {
                o.show_layers(|_, _| false);
            }
            if ui.button(tr("Додати")).on_hover_text(tr("Новий шар")).clicked() {
                o.add_layer();
            }
        });
        let l = o.active;
        let color = o.doc().layers.get(l).map(|l| l.color);
        if let Some(layer) = o.doc().layers.get(l).cloned() {
            ui.separator();
            note(ui, tr("Активний шар"));
            if let Some(name) = field(ui, tr("Назва шару"), &layer.name, f32::INFINITY) {
                o.rename_layer(l, &name);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for c in COLORS {
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                    let line = if c == layer.color { Stroke::new(2.0, p.text) } else { Stroke::new(1.0, p.border) };
                    ui.painter().rect(r.shrink(2.0), 4.0, p.layer(c), line, egui::StrokeKind::Outside);
                    if resp.on_hover_text(tr("Колір шару")).clicked() {
                        o.color_layer(l, c);
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(o.visible[l] && !o.scene.layers[l].is_empty(), egui::Button::new(tr("Вибрати все"))).clicked() {
                    o.select(o.scene.layers[l].clone());
                }
                let tip = tr("Видалити можна лише порожній шар");
                if ui.add_enabled(o.can_remove_layer(l), egui::Button::new(tr("Видалити"))).on_disabled_hover_text(tip).clicked() {
                    o.remove_layer(l);
                }
            });
        }
        if let Some(c) = color {
            self.job_choice(ui, c);
            self.material_button(ui);
            let mode = self.materials.mode(self.jobs.of(c)).map(|m| m.short()).unwrap_or_default();
            if !mode.is_empty() {
                note(ui, mode);
            }
            if self.jobs.of(c) == Job::Cut {
                self.lead_fields(ui);
            }
            ui.separator();
        }
    }

    fn layer_list(&mut self, ui: &mut egui::Ui) {
        let p = theme::of(ui);
        let Some(o) = &mut self.opened else { return };
        let doc = o.doc().clone();
        ScrollArea::vertical().id_salt("layer list").auto_shrink(false).show(ui, |ui| {
            let mut toggle = None;
            let clicked = rows(
                ui,
                doc.layers.len(),
                |l| l == o.active,
                |ui, l| {
                    let mut on = o.visible[l];
                    if ui.checkbox(&mut on, "").on_hover_text(tr("Показати або сховати")).changed() {
                        toggle = Some(l);
                    }
                    swatch(ui, p.layer(doc.layers[l].color));
                    let color = doc.layers[l].color;
                    let job = self.jobs.of(color);
                    let work = if self.jobs.skipped(color) && !job.name().is_empty() { tr("без виводу").into() } else { numbered(self.jobs.turn(color), job.name()) };
                    right(ui, format!("{work}   {}", o.scene.layers[l].len()));
                    let place = Rect::from_min_max(pos2(ui.min_rect().left() + 58.0, ui.max_rect().top()), pos2(ui.max_rect().right() - 142.0, ui.max_rect().bottom()));
                    let name = RichText::new(&doc.layers[l].name).color(if on { p.text } else { p.weak });
                    ui.new_child(UiBuilder::new().max_rect(place).layout(Layout::left_to_right(Align::Center))).add(Label::new(name).truncate());
                },
            );
            if let Some(l) = toggle {
                o.show_layers(|i, on| on != (i == l));
            } else if let Some(l) = clicked {
                o.active = l;
            }
        });
    }
}

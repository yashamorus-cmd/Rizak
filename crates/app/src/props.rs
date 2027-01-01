//! Властивості вибраного: точне місце, розмір, поворот, вирівнювання.
use crate::app::{App, Cmd};
use crate::arrays::Arrays;
use crate::commands::{groups, replace};
use crate::contour::Contour;
use crate::icons::{self, Icon};
use crate::text::{OBJECTS, count, describe, num, parse_num};
use crate::theme;
use crate::tools::compass;
use eframe::egui::{self, Align, ComboBox, Event, Key, Layout, RichText, Sense, Stroke, TextEdit, Vec2, vec2};
use rizak_core::{Anchor, Axis, Bounds, Pt, Shape, Spread, align, distribute, explode, join, mirror_x, mirror_y, place, pt, resize, rotate, set_layer, tf, tr};

pub struct Props {
    /// Опорна точка: від неї міряємо X і Y, вона нерухома при зміні розміру й повороті.
    pub anchor: (Anchor, Anchor),
    pub keep: bool,
    pub arrays: Arrays,
    pub contour: Contour,
}

impl Default for Props {
    fn default() -> Props {
        Props { anchor: (Anchor::Mid, Anchor::Mid), keep: true, arrays: Arrays::default(), contour: Contour::default() }
    }
}

const ANCHORS: [Anchor; 3] = [Anchor::Min, Anchor::Mid, Anchor::Max];

fn spot(b: &Bounds, a: (Anchor, Anchor)) -> Pt {
    let at = |a, min, max| match a {
        Anchor::Min => min,
        Anchor::Mid => (min + max) * 0.5,
        Anchor::Max => max,
    };
    pt(at(a.0, b.min.x, b.max.x), at(a.1, b.min.y, b.max.y))
}

/// Текстове поле, що віддає новий текст після Enter чи коли з нього вийшли; Esc — передумали.
pub fn field(ui: &mut egui::Ui, name: &str, shown: &str, width: f32) -> Option<String> {
    let id = egui::Id::unique(("field", name));
    let (now, lost) = ui.memory(|m| (m.has_focus(id), m.had_focus_last_frame(id)));
    let mut text = (!now && !lost).then(|| shown.to_owned()).or_else(|| ui.data(|d| d.get_temp(id))).unwrap_or_else(|| shown.to_owned());
    // таблиця дає полю ширину своєї колонки з минулого кадру: раз звузившись, воно вже не розширилося б і ховало цифри
    let edit = |ui: &mut egui::Ui| {
        if width.is_finite() {
            ui.set_min_width(width);
        }
        TextEdit::singleline(&mut text).id(id).desired_width(width).margin(vec2(5.0, 3.0)).show(ui)
    };
    let mut out = ui.scope(edit).inner;
    out.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, name));
    if out.response.gained_focus() {
        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()));
        out.state.cursor.set_char_range(Some(all));
        out.state.store(ui.ctx(), id);
    }
    if ui.memory(|m| m.has_focus(id)) {
        ui.data_mut(|d| d.insert_temp(id, text));
        return None;
    }
    if !(now || lost) {
        return None;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    let esc = ui.input(|i| i.events.iter().any(|e| matches!(e, Event::Key { key: Key::Escape, pressed: true, .. })));
    Some(text).filter(|t| !esc && t != shown)
}

/// Поле з числом; порожнє чи хибне не застосовується.
pub fn number(ui: &mut egui::Ui, name: &str, value: f64, width: f32) -> Option<f64> {
    let p = theme::of(ui);
    ui.label(RichText::new(name).color(p.weak));
    field(ui, name, &num(value), width).and_then(|t| parse_num(&t))
}

/// Налаштування з числом: значення поза межами не приймається.
pub fn setting(ui: &mut egui::Ui, name: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>) {
    if let Some(new) = number(ui, name, *v, 70.0).filter(|n| range.contains(n)) {
        *v = new;
    }
}
/// Те саме для цілих.
pub fn whole(ui: &mut egui::Ui, name: &str, v: &mut usize, range: std::ops::RangeInclusive<usize>) {
    if let Some(new) = number(ui, name, *v as f64, 70.0).filter(|n| n.fract() == 0.0 && *n >= 0.0 && range.contains(&(*n as usize))) {
        *v = new as usize;
    }
}

/// Назви точок: рядок — знизу вгору, у ньому — зліва направо.
const SIDES: [[&str; 3]; 3] = [["ліворуч унизу", "унизу", "праворуч унизу"], ["ліворуч", "посередині", "праворуч"], ["ліворуч угорі", "угорі", "праворуч угорі"]];

pub fn side_name((x, y): (Anchor, Anchor)) -> &'static str {
    let at = |a| ANCHORS.iter().position(|o| *o == a).unwrap_or(0);
    SIDES[at(y)][at(x)]
}

/// Дев'ять точок: яка з них вибрана.
pub fn anchors(ui: &mut egui::Ui, a: &mut (Anchor, Anchor), tip: &str) {
    let p = theme::of(ui);
    let (r, _) = ui.allocate_exact_size(Vec2::splat(54.0), Sense::hover());
    ui.painter().rect_stroke(r.shrink(9.0), 0.0, Stroke::new(1.0, p.weak), egui::StrokeKind::Middle);
    for (x, ax) in ANCHORS.into_iter().enumerate() {
        for (y, ay) in ANCHORS.into_iter().enumerate() {
            let c = egui::Rect::from_min_size(r.min + vec2(x as f32, 2.0 - y as f32) * 18.0, Vec2::splat(18.0));
            let resp = ui.interact(c, ui.scope_id().with(("anchor", x, y)), Sense::click()).on_hover_text(tip);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, *a == (ax, ay), tr(side_name((ax, ay)))));
            let (on, hot) = (*a == (ax, ay), resp.hovered());
            let (size, fill) = if on { (10.0, p.accent) } else { (7.0, if hot { p.hover } else { p.panel }) };
            ui.painter().rect(
                egui::Rect::from_center_size(c.center(), Vec2::splat(size)),
                1.0,
                fill,
                Stroke::new(1.0, if on { p.accent } else { p.weak }),
                egui::StrokeKind::Middle,
            );
            if resp.clicked() {
                *a = (ax, ay);
            }
        }
    }
}

impl App {
    pub fn picked(&mut self, ui: &mut egui::Ui) -> Option<Cmd> {
        let p = theme::of(ui);
        let o = self.opened.as_mut()?;
        let s = o.summary.as_ref()?;
        let mut cmd = None;
        let (doc, sel, many) = (o.doc(), &o.selected[..], o.selected.len() > 1);
        let mut out = None;
        ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
        let title = match sel {
            [i] => describe(&doc.objects[*i].shape),
            _ if s.one_group => tf!("Група: {}", count(sel.len(), OBJECTS)),
            _ if s.groups > 0 => tf!("Вибрано {}, груп: {}", count(sel.len(), OBJECTS), s.groups),
            _ => tf!("Вибрано {}", count(sel.len(), OBJECTS)),
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).strong().color(p.accent));
            let length = tf!(if many { "разом {} мм" } else { "довжина {} мм" }, num(s.length));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add(egui::Label::new(RichText::new(length).color(p.weak)).truncate()));
        });
        if let Some(b) = s.bounds {
            let (a, keep) = (self.props.anchor, &mut self.props.keep);
            let at = spot(&b, a);
            let width = ((ui.available_width() - 130.0) * 0.5).clamp(50.0, 100.0);
            ui.horizontal(|ui| {
                anchors(ui, &mut self.props.anchor, tr("Опорна точка: відлік X і Y, лишається на місці"));
                egui::Grid::new("place").num_columns(4).min_col_width(0.0).spacing([6.0, 5.0]).show(ui, |ui| {
                    if let Some(x) = number(ui, "X", at.x, width) {
                        out = Some(place(doc, sel, a, pt(x, at.y)));
                    }
                    if let Some(y) = number(ui, "Y", at.y, width) {
                        out = Some(place(doc, sel, a, pt(at.x, y)));
                    }
                    ui.end_row();
                    if let Some(w) = number(ui, tr("Ш"), b.width(), width) {
                        out = Some(resize(doc, sel, Some(w), None, a, *keep));
                    }
                    if let Some(h) = number(ui, tr("В"), b.height(), width) {
                        out = Some(resize(doc, sel, None, Some(h), a, *keep));
                    }
                    ui.end_row();
                });
            });
            ui.checkbox(keep, tr("Зберігати пропорції")).on_hover_text(tr("Інакше кола стануть еліпсами, а контури з дугами розпадуться"));
            // розміри самої фігури
            if let [i] = *sel {
                ui.horizontal(|ui| match doc.objects[i].shape {
                    Shape::Circle { c, r } => {
                        if let Some(d) = number(ui, tr("Діаметр"), r * 2.0, width) {
                            out = Some(replace(doc, i, Shape::Circle { c, r: d * 0.5 }));
                        }
                    }
                    Shape::Line { a, b } => {
                        let (len, deg) = (a.dist(b), (b - a).angle().to_degrees());
                        let line = |len: f64, dir: Pt| replace(doc, i, Shape::Line { a, b: a + dir * len });
                        if let Some(l) = number(ui, tr("Довжина"), len, width).filter(|l| *l > 0.0 && len > 0.0) {
                            out = Some(line(l, (b - a) * (1.0 / len)));
                        }
                        if let Some(d) = number(ui, tr("Кут, °"), deg, width) {
                            out = Some(line(len, compass(d)));
                        }
                    }
                    _ => {}
                });
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let mut act = |icon, tip, make: &dyn Fn() -> Result<rizak_core::Edited, String>| {
                    if icons::button(ui, icon, "", tip, true, false) {
                        out = Some(make());
                    }
                };
                act(Icon::TurnLeft, tr("Повернути на 90° ліворуч"), &|| rotate(doc, sel, 90f64.to_radians(), at));
                act(Icon::TurnRight, tr("Повернути на 90° праворуч"), &|| rotate(doc, sel, -90f64.to_radians(), at));
                act(Icon::MirrorX, tr("Дзеркало по горизонталі"), &|| mirror_x(doc, sel, b.center().x));
                act(Icon::MirrorY, tr("Дзеркало по вертикалі"), &|| mirror_y(doc, sel, b.center().y));
                ui.add_space(4.0);
                if let Some(deg) = number(ui, tr("Поворот, °"), 0.0, 46.0) {
                    out = Some(rotate(doc, sel, deg.to_radians(), at));
                }
            });
        }
        if many {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let sides = [
                    (Icon::AlignX(0), tr("Вирівняти ліві краї"), Some(Anchor::Min), None),
                    (Icon::AlignX(1), tr("Вирівняти центри по вертикальній лінії"), Some(Anchor::Mid), None),
                    (Icon::AlignX(2), tr("Вирівняти праві краї"), Some(Anchor::Max), None),
                    (Icon::AlignY(2), tr("Вирівняти верхні краї"), None, Some(Anchor::Max)),
                    (Icon::AlignY(1), tr("Вирівняти центри по горизонтальній лінії"), None, Some(Anchor::Mid)),
                    (Icon::AlignY(0), tr("Вирівняти нижні краї"), None, Some(Anchor::Min)),
                ];
                for (icon, tip, x, y) in sides {
                    if icons::button(ui, icon, "", tip, true, false) {
                        out = Some(align(doc, &groups(doc, sel), x, y, None));
                    }
                }
                for (icon, tip, axis) in [(Icon::SpreadX, tr("Однакові проміжки по горизонталі"), Axis::X), (Icon::SpreadY, tr("Однакові проміжки по вертикалі"), Axis::Y)]
                {
                    if icons::button(ui, icon, "", tip, sel.len() > 2, false) {
                        out = Some(distribute(doc, &groups(doc, sel), axis, Spread::Gaps));
                    }
                }
            });
        }
        if many || s.grouped {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (icon, label, tip, on, c) in [
                    (Icon::Group, tr("Згрупувати"), tr("Згрупувати (Ctrl+G)"), s.can_group(), Cmd::Group),
                    (Icon::Ungroup, "", tr("Розгрупувати (Ctrl+U)"), s.grouped, Cmd::Ungroup),
                    (Icon::UngroupAll, "", tr("Розгрупувати все"), s.grouped, Cmd::UngroupAll),
                ] {
                    if icons::button(ui, icon, label, tip, on, false) {
                        cmd = Some(c);
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            let tip = tf!("Допуск {} мм — у вкладці «Перевірка»", num(self.tol));
            if ui.add_enabled(many, egui::Button::new(tr("З'єднати в контур"))).on_hover_text(&tip).on_disabled_hover_text(tip).clicked() {
                out = Some(join(doc, sel, self.tol).and_then(|e| {
                    if e.doc == **doc {
                        Err(tf!("Кінці ліній не сходяться ближче ніж на {} мм або лінії на різних шарах.", num(self.tol)))
                    } else {
                        Ok(e)
                    }
                }));
            }
            if ui.add_enabled(s.paths, egui::Button::new(tr("Розбити на відрізки"))).clicked() {
                out = Some(explode(doc, sel));
            }
        });
        out = self.props.contour.show(ui, doc, sel).or(out);
        if let Some(b) = s.bounds {
            out = self.props.arrays.show(ui, doc, sel, &b, spot(&b, self.props.anchor)).or(out);
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Шар")).color(p.weak));
            let now = s.layer.map_or(tr("різні"), |l| doc.layers[l].name.as_str());
            ComboBox::from_id_salt("layer").selected_text(now).truncate().width(ui.available_width() - 8.0).show_ui(ui, |ui| {
                for (l, layer) in doc.layers.iter().enumerate() {
                    if ui.selectable_label(s.layer == Some(l), &layer.name).clicked() {
                        out = Some(set_layer(doc, sel, l));
                    }
                }
            });
        });
        if let Some(edited) = out {
            o.edit(edited);
            self.props.contour.applied(o.doc());
        }
        cmd
    }
}

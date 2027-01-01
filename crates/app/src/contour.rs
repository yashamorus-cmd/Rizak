//! Секція «Контур» у властивостях вибраного: кути, розріз у перетинах, замикання, напрямок і місце в порядку різання.
use crate::panels::note;
use crate::props::setting;
use crate::text::{count, num};
use crate::theme;
use eframe::egui::{self, Button, CollapsingHeader, RichText};
use rizak_core::{Document, Edited, Order, close_paths, divide, reorder, reverse, round_corners, tf, tr};
use std::sync::Arc;

const CORNERS: [&str; 3] = ["кут", "кути", "кутів"];

/// Назва, клавіші й куди пересунути. Список об'єктів верстат проходить від початку до кінця.
const PLACES: [(&str, &str, Order); 4] =
    [("Першим", "Ctrl+Home", Order::Back), ("Раніше", "Ctrl+PageUp", Order::Down), ("Пізніше", "Ctrl+PageDown", Order::Up), ("Останнім", "Ctrl+End", Order::Front)];

pub struct Contour {
    /// Радіус скруглення або довжина фаски, мм.
    corner: f64,
    /// Що сказати про останню дію, щойно вона застосується.
    pending: Option<Line>,
    /// Що сталося з кутами; показуємо, поки документ той самий.
    pub said: Option<(Arc<Document>, Line)>,
}

/// Зауваження; true — на нього варто зважити.
type Line = (String, bool);

impl Default for Contour {
    fn default() -> Contour {
        Contour { corner: 2.0, pending: None, said: None }
    }
}

impl Contour {
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &Arc<Document>, sel: &[usize]) -> Option<Result<Edited, String>> {
        CollapsingHeader::new(tr("Контур")).show_unindented(ui, |ui| self.body(ui, doc, sel)).body_returned.flatten()
    }

    /// Після правки: зауваження стосується нового документа.
    pub fn applied(&mut self, doc: &Arc<Document>) {
        if let Some(line) = self.pending.take() {
            self.said = Some((doc.clone(), line));
        }
    }

    fn corners(&mut self, doc: &Document, sel: &[usize], chamfer: bool) -> Result<Edited, String> {
        let (edited, done, skipped) = round_corners(doc, sel, self.corner, chamfer)?;
        let mut text = tf!(if chamfer { "Знято фаску: {}" } else { "Скруглено: {}" }, count(done, CORNERS));
        if skipped > 0 {
            text = tf!("{}; пропущено {}: сторони закороткі для {} мм", text, count(skipped, CORNERS), num(self.corner));
        }
        self.pending = Some((text, skipped > 0));
        Ok(edited)
    }

    fn body(&mut self, ui: &mut egui::Ui, doc: &Arc<Document>, sel: &[usize]) -> Option<Result<Edited, String>> {
        let p = theme::of(ui);
        let mut out = None;
        self.pending = None;
        ui.horizontal(|ui| {
            setting(ui, tr("Кут, мм"), &mut self.corner, 0.001..=1e6);
            if ui.button(tr("Скруглити")).on_hover_text(tr("Дуга такого радіуса на кутах між прямими")).clicked() {
                out = Some(self.corners(doc, sel, false));
            }
            if ui.button(tr("Фаска")).on_hover_text(tr("Стільки мм уздовж кожної сторони")).clicked() {
                out = Some(self.corners(doc, sel, true));
            }
        });
        if let Some((_, (text, warn))) = self.said.as_ref().filter(|s| Arc::ptr_eq(&s.0, doc)) {
            ui.label(RichText::new(text).color(if *warn { p.bad } else { p.good }));
        }
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(sel.len() > 1, Button::new(tr("Розрізати в перетинах"))).on_disabled_hover_text(tr("Виберіть щонайменше дві лінії")).clicked()
            {
                out = Some(divide(doc, sel).and_then(|e| if e.doc == **doc { Err(tr("Вибрані лінії не перетинаються.").into()) } else { Ok(e) }));
            }
            if ui.button(tr("Замкнути")).on_hover_text(tr("З'єднати кінці прямою")).clicked() {
                out = Some(close_paths(doc, sel));
            }
            if ui.button(tr("Змінити напрямок")).clicked() {
                out = Some(reverse(doc, sel));
            }
        });
        note(ui, tr("Порядок різання"));
        ui.horizontal_wrapped(|ui| {
            // чотири кнопки зі звичайними полями не вміщаються у вузьку панель
            (ui.spacing_mut().item_spacing.x, ui.spacing_mut().button_padding.x) = (4.0, 8.0);
            for (name, tip, to) in PLACES {
                if ui.button(tr(name)).on_hover_text(&*crate::text::keys(tip)).clicked() {
                    out = Some(reorder(doc, sel, to));
                }
            }
        });
        out
    }
}

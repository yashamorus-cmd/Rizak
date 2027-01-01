//! Масиви вибраного: сітка й по колу. Секція в панелі властивостей.
use crate::panels::note;
use crate::props::{setting, whole};
use crate::text::{num, size};
use eframe::egui::{self, CollapsingHeader, Grid};
use rizak_core::{Bounds, Document, Edited, Pt, array_grid, array_polar, pt, tf, tr};

pub struct Arrays {
    polar: bool,
    cols: usize,
    rows: usize,
    by: Pt,
    /// by — проміжок між копіями, а не крок.
    gap: bool,
    count: usize,
    center: Pt,
    degrees: f64,
    turned: bool,
}

impl Default for Arrays {
    fn default() -> Arrays {
        Arrays { polar: false, cols: 2, rows: 2, by: pt(5.0, 5.0), gap: true, count: 6, center: pt(0.0, 0.0), degrees: 360.0, turned: true }
    }
}

const MANY: usize = 100_000;
const FAR: f64 = 1e6;

impl Arrays {
    /// at — опорна точка вибраного.
    pub fn show(&mut self, ui: &mut egui::Ui, doc: &Document, sel: &[usize], b: &Bounds, at: Pt) -> Option<Result<Edited, String>> {
        CollapsingHeader::new(tr("Масив")).show_unindented(ui, |ui| self.body(ui, doc, sel, b, at)).body_returned.flatten()
    }

    fn body(&mut self, ui: &mut egui::Ui, doc: &Document, sel: &[usize], b: &Bounds, at: Pt) -> Option<Result<Edited, String>> {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.polar, false, tr("Сіткою"));
            ui.selectable_value(&mut self.polar, true, tr("По колу"));
        });
        let grid = Grid::new(("array", self.polar)).num_columns(4).min_col_width(0.0).spacing([6.0, 5.0]);
        if self.polar {
            grid.show(ui, |ui| {
                whole(ui, tr("Разом"), &mut self.count, 1..=MANY);
                setting(ui, tr("На куті, °"), &mut self.degrees, -360.0..=360.0);
                ui.end_row();
                setting(ui, tr("Центр X"), &mut self.center.x, -FAR..=FAR);
                setting(ui, tr("Центр Y"), &mut self.center.y, -FAR..=FAR);
                ui.end_row();
            });
            ui.checkbox(&mut self.turned, tr("Повертати копії"));
            let row = ui.horizontal(|ui| {
                if ui.button(tr("Центр — звідси")).on_hover_text(tr("Центр — опорна точка вибраного")).clicked() {
                    self.center = at;
                }
                ui.button(tr("Розмножити")).clicked()
            });
            return row.inner.then(|| array_polar(doc, sel, self.count, self.center, self.degrees.to_radians(), self.turned));
        }
        grid.show(ui, |ui| {
            whole(ui, tr("Стовпців"), &mut self.cols, 1..=MANY);
            whole(ui, tr("Рядків"), &mut self.rows, 1..=MANY);
            ui.end_row();
            setting(ui, tr("По X, мм"), &mut self.by.x, -FAR..=FAR);
            setting(ui, tr("По Y, мм"), &mut self.by.y, -FAR..=FAR);
            ui.end_row();
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.gap, true, tr("Проміжок")).on_hover_text(tr("Між краями сусідніх копій"));
            ui.selectable_value(&mut self.gap, false, tr("Крок")).on_hover_text(tr("Зсув копії; від'ємний — ліворуч або вниз"));
        });
        let step = if self.gap { pt(b.width(), b.height()) + self.by } else { self.by };
        let all = |size: f64, n: usize, step: f64| size + step.abs() * (n - 1) as f64;
        note(ui, tf!("Крок {} × {}, разом {}", num(step.x), num(step.y), size(all(b.width(), self.cols, step.x), all(b.height(), self.rows, step.y))));
        ui.button(tr("Розмножити")).clicked().then(|| array_grid(doc, sel, self.cols, self.rows, step))
    }
}

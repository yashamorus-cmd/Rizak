//! Вкладка «Розкладка»: деталі на аркуші. Рахуємо у фоні, результат — один крок скасування.
use crate::app::{App, Event, Slot};
use crate::desk::Desk;
use crate::opened::{Laid, members};
use crate::panels::{note, right, rows, swatch};
use crate::props::{field, setting};
use crate::text::{OBJECTS, PARTS, count, percent, size};
use crate::theme;
use eframe::egui::{self, Align, Button, Grid, ProgressBar, RichText, ScrollArea};
use rizak_core::{Bounds, Document, NestOptions, Nested, NestedDoc, Parts, Sheet, Turns, apply_nest, move_by, nest, next_group, tf, tr};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// Відстань між аркушами на полотні, мм.
const SPACING: f64 = 20.0;
const MANY: usize = 100_000;

/// Що вийшло з розкладки.
pub struct Layout {
    /// Місце аркуша на кресленні й що на ньому.
    pub sheets: Vec<(Bounds, Sheet)>,
    pub placed: usize,
    /// Заповнення всіх аркушів разом, %.
    pub fill: f64,
    /// Розміри деталей, більших за аркуш.
    pub too_big: Vec<(f64, f64)>,
    /// Скільки їх разом із копіями.
    pub missing: usize,
    /// Їхні об'єкти в новому документі.
    left: Vec<usize>,
    /// Скільки об'єктів лишилося на своїх місцях.
    pub stayed: usize,
    late: bool,
}

/// Розкладка, яка зараз рахується.
struct Job {
    doc: Arc<Document>,
    /// Поступ, тисячні.
    done: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
}

pub struct Nesting {
    pub options: NestOptions,
    /// Свій крок повороту, градусів.
    step: f64,
    job: Option<Job>,
    /// Чому розкладки немає.
    pub note: Option<&'static str>,
}

impl Default for Nesting {
    fn default() -> Nesting {
        let Desk { width, height, .. } = Desk::default();
        Nesting { options: NestOptions { width, height, ..NestOptions::default() }, step: 15.0, job: None, note: None }
    }
}

impl App {
    fn nest(&mut self, ctx: &egui::Context) {
        let Some(o) = self.opened.as_ref().filter(|o| o.split_ready()) else { return };
        let Some(s) = &o.split else { return };
        let options = NestOptions { copies: s.copies.clone(), ..self.nesting.options.clone() };
        let (doc, parts) = (o.doc().clone(), s.parts.clone());
        let job = Job { doc: doc.clone(), done: Arc::default(), stop: Arc::default() };
        let (done, stop) = (job.done.clone(), job.stop.clone());
        (self.nesting.job, self.nesting.note) = (Some(job), None);
        self.background(ctx, Slot::Nest, tr("Розкладаю…"), move || {
            let progress = |f: f64| {
                done.store((f * 1000.0) as u32, Relaxed);
                !stop.load(Relaxed)
            };
            let result = nest(&doc, &parts, &options, progress).and_then(|n| {
                let new = lay(&doc, &parts, &n, &options)?;
                let layout = summary(&parts, &options, &n, &new);
                Ok((new.doc, layout))
            });
            Event::Done(Box::new(move |app| app.nested(&doc, result)))
        });
    }

    fn nested(&mut self, doc: &Arc<Document>, result: Result<(Document, Layout), String>) {
        // зупинена чи застаріла розкладка креслення не чіпає
        let stopped = self.nesting.job.take().is_none_or(|j| j.stop.load(Relaxed));
        let Some(o) = self.opened.as_mut().filter(|o| !stopped && Arc::ptr_eq(doc, o.doc())) else { return };
        match result {
            Err(e) => self.error = Some(e),
            Ok((_, l)) if l.placed == 0 => {
                self.error = Some(match l.missing {
                    0 => tr("Немає що розкладати: усюди 0 копій.").into(),
                    n => tf!("Жодна деталь не вмістилася ({}). Збільште аркуш, зменште відступ від краю або дозвольте повороти.", count(n, PARTS)),
                });
            }
            Ok((new, l)) => {
                o.apply(new);
                o.laid = Laid { layout: Some(Arc::new(l)), fresh: true };
                o.view = None;
            }
        }
    }

    /// Креслення змінили посеред розкладки: далі рахувати немає сенсу.
    pub fn watch_nest(&mut self) {
        let Some(j) = &self.nesting.job else { return };
        if !j.stop.load(Relaxed) && self.opened.as_ref().is_none_or(|o| !Arc::ptr_eq(&j.doc, o.doc())) {
            j.stop.store(true, Relaxed);
            self.nesting.note = Some("Креслення змінилося, розкладку зупинено.");
        }
    }

    pub fn nest_tab(&mut self, ui: &mut egui::Ui) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if self.runs(Slot::Nest) {
                self.nest_progress(ui);
            } else if self.split_first(ui) {
                let any = self.opened.as_ref().and_then(|o| o.split.as_ref()).is_some_and(|s| !s.parts.parts.is_empty());
                if self.primary(ui, tr("Розкласти"), any) {
                    self.nest(&ui.ctx().clone());
                }
                if !any {
                    note(ui, tr("Замкнених деталей на видимих шарах немає."));
                }
            } else {
                note(ui, tr("Шари з рамкою аркуша й розмірами спершу сховайте."));
            }
            if let Some(n) = self.nesting.note {
                note(ui, tr(n));
            }
            self.nest_result(ui);
            ui.separator();
            self.nest_options(ui);
            self.nest_parts(ui);
        });
    }

    fn nest_options(&mut self, ui: &mut egui::Ui) {
        let Nesting { options: o, step, .. } = &mut self.nesting;
        Grid::new("nest").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
            for (name, v, range) in [
                (tr("Ширина аркуша, мм"), &mut o.width, 1.0..=1e6),
                (tr("Висота аркуша, мм"), &mut o.height, 1.0..=1e6),
                (tr("Між деталями, мм"), &mut o.gap, 0.0..=1e5),
                (tr("Від краю аркуша, мм"), &mut o.margin, 0.0..=1e5),
                (tr("Час пошуку, с"), &mut o.seconds, 0.0..=3600.0),
            ] {
                setting(ui, name, v, range);
                ui.end_row();
            }
        });
        note(ui, tr("Повороти"));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (name, t) in [(tr("Ні"), Turns::None), ("180°", Turns::Half), ("90°", Turns::Quarter), (tr("Свій крок"), Turns::Step(*step))] {
                let on = std::mem::discriminant(&o.turns) == std::mem::discriminant(&t);
                if ui.selectable_label(on, name).clicked() {
                    o.turns = t;
                }
            }
        });
        if let Turns::Step(deg) = &mut o.turns {
            ui.horizontal(|ui| setting(ui, tr("Крок повороту, °"), deg, 0.1..=360.0));
            *step = *deg;
        }
        note(ui, tr("Пошук місця"));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut o.by_shape, true, tr("За формою")).on_hover_text(tr("Щільніше, але довше"));
            ui.selectable_value(&mut o.by_shape, false, tr("За габаритами")).on_hover_text(tr("Швидко: кожна деталь — прямокутник"));
        });
        ui.add_enabled(o.by_shape, egui::Checkbox::new(&mut o.in_holes, tr("Дрібні — в отвори більших")));
    }

    fn nest_progress(&mut self, ui: &mut egui::Ui) {
        let Some(j) = &self.nesting.job else { return };
        let done = j.done.load(Relaxed) as f32 / 1000.0;
        ui.add(ProgressBar::new(done).text(format!("{} %", (done * 100.0).round())));
        if ui.add_enabled(!j.stop.load(Relaxed), Button::new(tr("Скасувати"))).clicked() {
            j.stop.store(true, Relaxed);
            self.nesting.note = Some("Розкладку скасовано.");
        }
    }

    fn nest_result(&mut self, ui: &mut egui::Ui) {
        let p = theme::of(ui);
        let Some(o) = &mut self.opened else { return };
        let Laid { layout: Some(l), fresh } = o.laid.clone() else { return };
        ui.label(RichText::new(format!("{}, {}", count(l.sheets.len(), ["аркуш", "аркуші", "аркушів"]), count(l.placed, PARTS))).strong());
        ui.label(tf!("Заповнено {} %", percent(l.fill)));
        if l.missing > 0 {
            let sizes: Vec<_> = l.too_big.iter().take(5).map(|s| size(s.0, s.1)).collect();
            let text = if l.too_big.len() > sizes.len() { "Не вмістилося: {} — {} та інші" } else { "Не вмістилося: {} — {}" };
            ui.label(RichText::new(tf!(text, count(l.missing, PARTS), sizes.join("; "))).color(p.bad));
        } else {
            ui.label(RichText::new(tr("Вмістилися всі деталі")).color(p.good));
        }
        if l.stayed > 0 {
            note(ui, tf!("Не переміщено {}: поза деталями, сховані, завеликі або 0 копій.", count(l.stayed, OBJECTS)));
        }
        if l.late {
            note(ui, tr("Час вийшов: довший пошук може дати щільніше."));
        }
        if !fresh {
            ui.label(RichText::new(tr("Креслення змінилося: числа застаріли.")).color(p.bad));
        }
        ui.horizontal(|ui| {
            if !l.left.is_empty() && ui.add_enabled(fresh, Button::new(tr("Вибрати завеликі"))).clicked() {
                o.select(l.left.clone());
                o.focus = o.summary.as_ref().and_then(|s| s.bounds);
            }
            if ui.button(tr("Прибрати рамки")).on_hover_text(tr("У файл рамки не потрапляють")).clicked() {
                o.laid = Laid::default();
            }
        });
        let clicked = rows(
            ui,
            l.sheets.len(),
            |_| false,
            |ui, i| {
                let s = &l.sheets[i].1;
                ui.label(RichText::new(tf!("Аркуш {}", i + 1)).strong());
                ui.label(count(s.parts, PARTS));
                right(ui, format!("{} %", percent(s.fill)));
            },
        );
        if let Some(i) = clicked {
            o.focus = Some(l.sheets[i].0);
        }
    }

    /// Деталі з кількістю копій.
    fn nest_parts(&mut self, ui: &mut egui::Ui) {
        let p = theme::of(ui);
        let Some(o) = self.opened.as_mut().filter(|o| o.split_ready()) else { return };
        let Some(s) = o.split.as_mut().filter(|s| !s.parts.parts.is_empty()) else { return };
        ui.separator();
        let copies = &mut s.copies;
        ui.horizontal(|ui| {
            ui.label(RichText::new(count(copies.len(), PARTS)).strong());
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let shown = if copies.iter().all(|c| *c == copies[0]) { copies[0].to_string() } else { tr("різна").into() };
                if let Some(n) = field(ui, tr("Копій кожної"), &shown, 46.0).and_then(|t| amount(&t)) {
                    copies.fill(n);
                }
                ui.label(RichText::new(tr("Копій кожної")).color(p.weak)).on_hover_text(tr("0 — деталь лишиться на місці"));
            });
        });
        let clicked = rows(
            ui,
            copies.len(),
            |i| s.focused == Some(i),
            |ui, i| {
                let b = &s.parts.parts[i].bounds;
                swatch(ui, p.part(i));
                ui.label(RichText::new((i + 1).to_string()).strong());
                ui.label(size(b.width(), b.height()));
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if let Some(n) = field(ui, &tf!("Копій деталі {}", i + 1), &copies[i].to_string(), 46.0).and_then(|t| amount(&t)) {
                        copies[i] = n;
                    }
                });
            },
        );
        if clicked.is_some() {
            o.focus_part(clicked);
        }
    }
}

fn amount(text: &str) -> Option<usize> {
    text.trim().parse().ok().filter(|n| *n <= MANY)
}

/// Кожна копія згрупованої деталі — окрема група.
fn part_copies(new: &mut NestedDoc, parts: &Parts, n: &Nested) {
    let sizes: Vec<usize> = n.placed.iter().map(|p| members(&parts.parts[p.part]).count()).collect();
    if new.kept.len() + sizes.iter().sum::<usize>() != new.doc.objects.len() {
        return;
    }
    let (mut next, mut fresh, mut at) = (next_group(&new.doc), HashMap::new(), new.kept.len());
    for (p, size) in n.placed.iter().zip(sizes) {
        for g in new.doc.objects[at..at + size].iter_mut().flat_map(|o| &mut o.groups).filter(|_| p.copy > 0) {
            *g = *fresh.entry((p.copy, *g)).or_insert_with(|| {
                next = next.saturating_add(1);
                next - 1
            });
        }
        at += size;
    }
}

/// Новий документ. Якщо на місці нічого не лишилося, перший аркуш лягає на робоче поле.
fn lay(doc: &Document, parts: &Parts, n: &Nested, o: &NestOptions) -> Result<NestedDoc, String> {
    let mut new = apply_nest(doc, parts, n, o, SPACING);
    part_copies(&mut new, parts, n);
    if let Some(first) = new.sheets.first().filter(|_| new.kept.is_empty()) {
        let by = first.min * -1.0;
        let all: Vec<usize> = (0..new.doc.objects.len()).collect();
        new.doc = move_by(&new.doc, &all, by)?.doc;
        new.sheets.iter_mut().for_each(|s| *s = Bounds { min: s.min + by, max: s.max + by });
    }
    Ok(new)
}

fn summary(parts: &Parts, o: &NestOptions, n: &Nested, new: &NestedDoc) -> Layout {
    let big = || n.too_big.iter().map(|&i| &parts.parts[i]);
    Layout {
        sheets: new.sheets.iter().copied().zip(n.sheets.iter().copied()).collect(),
        placed: n.placed.len(),
        fill: 100.0 * n.area / (o.width * o.height * n.sheets.len().max(1) as f64),
        too_big: big().map(|p| (p.bounds.width(), p.bounds.height())).collect(),
        missing: n.too_big.iter().map(|&i| o.copies.get(i).copied().unwrap_or(1)).sum(),
        // те, що лишилося, у новому документі стоїть першим
        left: big().flat_map(members).filter_map(|i| new.kept.binary_search(&i).ok()).collect(),
        stayed: new.kept.len(),
        late: n.interrupted,
    }
}

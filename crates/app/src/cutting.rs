//! Вкладка «Відступ і різ»: відступ вибраного, дії над фігурами, поправка на ширину різу.
use crate::app::{App, Event, Slot};
use crate::jobs::Job;
use crate::opened::ENGRAVE;
use crate::panels::note;
use crate::props::{setting, whole};
use crate::text::{PARTS, count, num};
use crate::theme;
use eframe::egui::{self, Button, ComboBox, Grid, RichText, ScrollArea};
use rizak_core::{
    BoolOp, Bounds, Document, HatchOptions, KerfStats, Layer, Object, OffsetOptions, Parts, Pt, Shape, boolean, cut_order_by, hatch, holes_after_outline, idle_travel, kerf,
    offset, pt, remove, split_parts, tf, tr,
};
use std::collections::HashMap;
use std::sync::Arc;

const CONTOURS: [&str; 3] = ["контур", "контури", "контурів"];
const LINES: [&str; 3] = ["лінія", "лінії", "ліній"];
/// Допуск, з яким криві стають дугами, мм.
const TOL: f64 = 0.01;
/// Звідки верстат починає: лівий нижній кут поля.
const HOME: Pt = pt(0.0, 0.0);
/// Ближчі лінії заливки, мм, — та сама лінія; удесятеро менше за найменший крок.
const SAME: f64 = 1e-3;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Side {
    Out,
    In,
    Both,
}

pub struct Cutting {
    options: OffsetOptions,
    side: Side,
    kerf: f64,
    fill: HatchOptions,
    /// Дії над фігурами: лишити вихідні.
    keep: bool,
    /// Віднімати від найменшої фігури, а не від найбільшої.
    smallest: bool,
    /// Що сталося; показуємо, поки документ той самий.
    pub report: Option<(Arc<Document>, Vec<Line>)>,
    lost: bool,
}

impl Default for Cutting {
    fn default() -> Cutting {
        Cutting {
            options: OffsetOptions::default(),
            side: Side::Out,
            kerf: 0.2,
            fill: HatchOptions { step: 0.1, angle: 0.0, cross: false },
            keep: false,
            smallest: false,
            report: None,
            lost: false,
        }
    }
}

/// Рядок звіту; true — на це варто зважити.
type Line = (String, bool);

/// Новий документ, що в ньому вибрати й що про це сказати.
type Made = Result<(Document, Vec<usize>, Vec<Line>), String>;

impl App {
    /// Рахує у фоні й застосовує одним кроком, якщо креслення тим часом не змінили.
    fn derive(&mut self, ctx: &egui::Context, what: &str, job: impl FnOnce(&Document) -> Made + Send + 'static) {
        let Some(doc) = self.opened.as_ref().map(|o| o.doc().clone()).filter(|_| !self.runs(Slot::Cut)) else { return };
        self.cutting.lost = false;
        self.background(ctx, Slot::Cut, what, move || {
            let made = job(&doc);
            Event::Done(Box::new(move |app| {
                let Some(o) = &mut app.opened else { return };
                app.cutting.lost = !Arc::ptr_eq(&doc, o.doc());
                match made {
                    _ if app.cutting.lost => {}
                    Err(e) => app.error = Some(e),
                    Ok((new, sel, lines)) => {
                        // без змін кроку скасування немає
                        if new != **o.doc() {
                            o.insert(new, sel);
                        }
                        app.cutting.report = Some((o.doc().clone(), lines));
                    }
                }
            }))
        });
    }

    pub fn cut_tab(&mut self, ui: &mut egui::Ui) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            self.cut_report(ui);
            self.offset_section(ui);
            ui.separator();
            self.shapes_section(ui);
            ui.separator();
            self.fill_section(ui);
            ui.separator();
            self.kerf_section(ui);
            ui.separator();
            self.order_section(ui);
        });
    }

    fn cut_report(&self, ui: &mut egui::Ui) {
        let p = theme::of(ui);
        let Some(o) = &self.opened else { return };
        if self.cutting.lost {
            ui.label(RichText::new(tr("Креслення змінилося під час розрахунку, результат відкинуто. Повторіть.")).color(p.bad));
        }
        if let Some((_, lines)) = self.cutting.report.as_ref().filter(|r| Arc::ptr_eq(&r.0, o.doc())) {
            for (text, warn) in lines {
                ui.label(RichText::new(text).color(if *warn { p.bad } else { p.good }));
            }
            ui.separator();
        }
    }

    fn offset_section(&mut self, ui: &mut egui::Ui) {
        let p = theme::of(ui);
        let idle = !self.runs(Slot::Cut);
        ui.label(RichText::new(tr("Відступ")).strong());
        let c = &mut self.cutting;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (side, name) in [(Side::Out, tr("Назовні")), (Side::In, tr("Всередину")), (Side::Both, tr("В обидва боки"))] {
                ui.selectable_value(&mut c.side, side, name).on_hover_text(tr("Незамкнені лінії: назовні — ліворуч за напрямком, всередину — праворуч"));
            }
        });
        Grid::new("offset").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
            setting(ui, tr("Відстань, мм"), &mut c.options.distance, 0.001..=1e6);
            ui.end_row();
            whole(ui, tr("Проходів"), &mut c.options.passes, 1..=10_000);
            ui.end_row();
            if c.options.passes > 1 {
                setting(ui, tr("Між проходами, мм"), &mut c.options.step, 0.001..=1e6);
                ui.end_row();
            }
        });
        ui.checkbox(&mut c.options.region, tr("Отвори — частина фігури")).on_hover_text(tr("Назовні контур більшає, а отвори меншають"));
        let Some(o) = &mut self.opened else { return };
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("На шар")).color(p.weak)).on_hover_text(tr("Це активний шар"));
            let layers = o.doc().layers.clone();
            ComboBox::from_id_salt("result").selected_text(layers.get(o.active).map_or("", |l| l.name.as_str())).truncate().width(ui.available_width() - 8.0).show_ui(ui, |ui| {
                for (l, layer) in layers.iter().enumerate() {
                    ui.selectable_value(&mut o.active, l, &layer.name);
                }
            });
        });
        let (sel, layer, options, side) = (o.selected.clone(), o.active, c.options.clone(), c.side);
        if sel.is_empty() {
            note(ui, tr("Виберіть контури."));
        }
        if self.primary(ui, tr("Зробити відступ"), idle && !sel.is_empty()) {
            self.derive(&ui.ctx().clone(), tr("Рахую відступ…"), move |doc| step_aside(doc, &sel, layer, &options, side));
        }
    }

    fn shapes_section(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("Дії з фігурами")).strong());
        let ready = !self.runs(Slot::Cut) && self.opened.as_ref().is_some_and(|o| o.selected.len() > 1);
        let mut op = None;
        ui.horizontal(|ui| {
            for (name, what) in [(tr("Об'єднати"), BoolOp::Unite), (tr("Відняти"), BoolOp::Subtract), (tr("Перетин"), BoolOp::Intersect)] {
                if ui.add_enabled(ready, Button::new(name)).on_disabled_hover_text(tr("Виберіть щонайменше дві замкнені фігури")).clicked() {
                    op = Some(what);
                }
            }
        });
        let c = &mut self.cutting;
        ui.horizontal(|ui| {
            ui.label(tr("Віднімати від"));
            ui.selectable_value(&mut c.smallest, false, tr("найбільшої"));
            ui.selectable_value(&mut c.smallest, true, tr("найменшої"));
        });
        ui.checkbox(&mut c.keep, tr("Лишити вихідні"));
        if let (Some(op), Some(o)) = (op, &self.opened) {
            let (sel, layer, keep, smallest) = (o.selected.clone(), o.active, c.keep, c.smallest);
            self.derive(&ui.ctx().clone(), tr("Складаю контури…"), move |doc| combine(doc, &sel, op, layer, smallest, keep));
        }
    }

    fn fill_section(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("Заливка")).strong());
        let f = &mut self.cutting.fill;
        Grid::new("fill").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
            setting(ui, tr("Крок ліній, мм"), &mut f.step, 0.01..=1e3);
            ui.end_row();
            setting(ui, tr("Кут, °"), &mut f.angle, -360.0..=360.0);
            ui.end_row();
        });
        ui.checkbox(&mut f.cross, tr("Навхрест"));
        let Some(o) = &self.opened else { return };
        let (sel, options) = (o.selected.clone(), f.clone());
        // лінії гравіюють, хоч би який шар був активним: на шарі різу вони порізали б деталь
        let layer = o.doc().layers.iter().zip(&o.visible).position(|(l, on)| *on && self.jobs.of(l.color) == Job::Engrave);
        if self.primary(ui, tr("Залити вибране"), !self.runs(Slot::Cut) && !sel.is_empty()) {
            self.derive(&ui.ctx().clone(), tr("Заливаю…"), move |doc| filled(doc, &sel, layer, &options));
        }
    }

    fn kerf_section(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("Поправка на різ")).strong());
        note(ui, tr("Деталі більшають, отвори меншають на пів різу. Гравіювання й сховані шари не змінюються."));
        ui.horizontal(|ui| setting(ui, tr("Ширина різу, мм"), &mut self.cutting.kerf, 0.002..=1e6));
        if !self.split_first(ui) {
            return;
        }
        let Some(s) = self.opened.as_ref().and_then(|o| o.split.as_ref()) else { return };
        let (parts, width) = (s.parts.clone(), self.cutting.kerf);
        let n = parts.parts.len();
        if self.primary(ui, &tf!("Врахувати різ: {}", count(n, PARTS)), n > 0 && !self.runs(Slot::Cut)) {
            self.derive(&ui.ctx().clone(), tr("Враховую ширину різу…"), move |doc| widen(doc, &parts, width));
        }
    }

    fn order_section(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("Порядок різання")).strong());
        note(ui, tr("За чергою кольорів; у деталі отвори — раніше за контур."));
        let Some(o) = &self.opened else { return };
        let picked = !o.selected.is_empty();
        let ids: Vec<usize> = if picked { o.selected.clone() } else { o.scene.layers.iter().zip(&o.visible).filter(|l| *l.1).flat_map(|l| l.0.iter().copied()).collect() };
        let name = if picked { tr("Впорядкувати вибране") } else { tr("Впорядкувати все") };
        if self.primary(ui, name, !self.runs(Slot::Cut) && !ids.is_empty()) {
            let job = |l: &Layer| self.jobs.of(l.color);
            let layers = &o.doc().layers;
            let queue = Queue {
                turns: self.jobs.turns(o.doc()),
                fill: layers.iter().map(|l| job(l) == Job::Engrave).collect(),
                // колір без роботи теж може бути отвором, про який забули
                cuts: layers.iter().zip(&o.visible).map(|(l, on)| *on && matches!(job(l), Job::Cut | Job::None)).collect(),
            };
            self.derive(&ui.ctx().clone(), tr("Шукаю порядок різання…"), move |doc| in_cut_order(doc, &ids, &queue, picked));
        }
    }
}

/// Що порядок різання має знати про кожен шар.
struct Queue {
    turns: Vec<u32>,
    /// Гравіюють: тут шукаємо заливку.
    fill: Vec<bool>,
    /// Видимі, на яких можуть бути контури й отвори.
    cuts: Vec<bool>,
}

/// keep — лишити впорядковане вибраним.
fn in_cut_order(doc: &Document, ids: &[usize], q: &Queue, keep: bool) -> Made {
    let e = cut_order_by(doc, ids, HOME, &q.turns, &q.fill)?;
    let mm = |d: f64| num(d.round());
    let line = if e.doc == *doc {
        tf!("Порядок уже такий. Холостий хід — {} мм", mm(idle_travel(doc, ids, HOME)))
    } else {
        tf!("Холостий хід: було {} мм, стало {} мм", mm(idle_travel(doc, ids, HOME)), mm(idle_travel(&e.doc, &e.sel, HOME)))
    };
    let mut lines = vec![(line, false)];
    // черга діє на весь файл, тож і перевіряємо все креслення, а не лише вибране
    let late = holes_after_outline(&e.doc, &q.turns, &q.cuts);
    if late > 0 {
        lines.push((tf!("Контур раніше за отвори: {}. Змініть чергу", count(late, PARTS)), true));
    }
    Ok((e.doc, if keep { e.sel } else { vec![] }, lines))
}

fn remarks(lines: &mut Vec<Line>, approximated: usize, skipped: usize) {
    if approximated > 0 {
        lines.push((tf!("Еліпси й криві замінено дугами з точністю {} мм: {}", num(TOL), count(approximated, CONTOURS)), false));
    }
    if skipped > 0 {
        lines.push((tf!("Не вдалося обробити: {}", count(skipped, CONTOURS)), true));
    }
}

fn step_aside(doc: &Document, sel: &[usize], layer: usize, o: &OffsetOptions, side: Side) -> Made {
    let by = |sign: f64| offset(doc, sel, layer, &OffsetOptions { distance: o.distance * sign, tol: TOL, ..o.clone() });
    let mut made = by(if side == Side::In { -1.0 } else { 1.0 })?;
    if side == Side::Both {
        let inner = by(-1.0)?;
        made.objects.extend(inner.objects);
        made.vanished += inner.vanished;
        // той самий контур пропущено чи наближено обидва рази
        made.skipped = made.skipped.max(inner.skipped);
        made.approximated = made.approximated.max(inner.approximated);
    }
    if made.objects.is_empty() {
        return Err(if made.vanished > 0 {
            tr("Відступ завеликий: від контурів нічого не лишилося.")
        } else {
            tr("Серед вибраного немає контурів, від яких можна відступити.")
        }
        .into());
    }
    let mut lines = vec![(tf!("Відступ {} мм: {}", num(o.distance), count(made.objects.len(), CONTOURS)), false)];
    remarks(&mut lines, made.approximated, made.skipped);
    if made.vanished > 0 {
        lines.push((tf!("Відступ завеликий, нічого не лишилося: {}", count(made.vanished, CONTOURS)), true));
    }
    let mut new = doc.clone();
    new.objects.extend(made.objects);
    let sel = (doc.objects.len()..new.objects.len()).collect();
    Ok((new, sel, lines))
}

/// layer — None, якщо шару гравіювання в кресленні ще немає.
fn filled(doc: &Document, sel: &[usize], layer: Option<usize>, o: &HatchOptions) -> Made {
    let mut new = doc.clone();
    let layer = layer.unwrap_or_else(|| {
        // назву могли дати шарові іншого кольору: його не перефарбовуємо
        let free = |n: &String| doc.layers.iter().all(|l| l.name != *n);
        let name = (1..).map(|n| if n == 1 { tr("Гравіювання").into() } else { tf!("Гравіювання {}", n) }).find(free).unwrap_or_default();
        new.layers.push(Layer { name, color: ENGRAVE, visible: true });
        new.layers.len() - 1
    });
    let mut made = hatch(&new, sel, layer, o)?;
    if made.objects.is_empty() {
        return Err(tr("Серед вибраного немає замкнених контурів, які можна залити.").into());
    }
    let all = made.objects.len();
    drop_drawn(doc, layer, &mut made.objects);
    if made.objects.is_empty() {
        return Ok((doc.clone(), sel.to_vec(), vec![(tr("Уже залито").into(), false)]));
    }
    let mut lines = vec![(tf!("Заливка: {}", count(made.objects.len(), LINES)), false)];
    if made.objects.len() < all {
        lines.push((tf!("Уже були: {}", count(all - made.objects.len(), LINES)), false));
    }
    if made.open > 0 {
        lines.push((tf!("Незамкнені не залито: {}", made.open), true));
    }
    remarks(&mut lines, 0, made.skipped);
    new.objects.extend(made.objects);
    let sel = (doc.objects.len()..new.objects.len()).collect();
    Ok((new, sel, lines))
}

/// Прибирає з lines ті, що вже є на шарі layer: удруге тим самим місцем промінь пропалив би глибше.
fn drop_drawn(doc: &Document, layer: usize, lines: &mut Vec<Object>) {
    let ends = |o: &Object| if let Shape::Line { a, b } = o.shape { Some((a, b)) } else { None };
    // шукаємо за серединою: вона не залежить від напрямку лінії
    let cell = |(a, b): (Pt, Pt)| (((a.x + b.x) / 2.0 / SAME).round() as i64, ((a.y + b.y) / 2.0 / SAME).round() as i64);
    let mut drawn: HashMap<_, Vec<_>> = HashMap::new();
    doc.objects.iter().filter(|o| o.layer == layer).filter_map(ends).for_each(|l| drawn.entry(cell(l)).or_default().push(l));
    let near = |(a, b): (Pt, Pt), (c, d): (Pt, Pt)| a.dist(c).max(b.dist(d)).min(a.dist(d).max(b.dist(c))) < SAME;
    lines.retain(|o| {
        let Some(line) = ends(o) else { return true };
        let (x, y) = cell(line);
        let mut around = (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y)));
        !around.any(|k| drawn.get(&k).is_some_and(|l| l.iter().any(|l| near(*l, line))))
    });
}

/// Замкнені фігури серед вибраного, від найбільшої. Кілька деталей — кожна з отворами; одна деталь — її контур
/// і кожен отвір окремо: коло посеред пластини можна й відняти, і перетнути з нею.
fn figures(doc: &Document, sel: &[usize]) -> Vec<Vec<usize>> {
    let find = |flat: bool| -> Vec<Vec<usize>> {
        let object = |&i: &usize| Object::new(if flat { 0 } else { doc.objects[i].layer }, doc.objects[i].shape.clone());
        let part = Document { layers: doc.layers.clone(), objects: sel.iter().map(object).collect() };
        match &split_parts(&part, &vec![true; doc.layers.len()]).parts[..] {
            [p] => [p.outline.clone()].into_iter().chain(p.holes.iter().cloned()).collect(),
            parts => parts.iter().map(|p| p.outline.iter().chain(p.holes.iter().flatten()).copied().collect()).collect(),
        }
    };
    // одна фігура в одній, але на різних шарах: тоді шар ролі не грає
    let mut list = Some(find(false)).filter(|l| l.len() > 1).unwrap_or_else(|| find(true));
    list.iter_mut().flatten().for_each(|i| *i = sel[*i]);
    let area = |f: &Vec<usize>| f.iter().filter_map(|&i| doc.objects[i].shape.bounds()).reduce(Bounds::union).map_or(0.0, |b| b.width() * b.height());
    list.sort_by(|a, b| area(b).total_cmp(&area(a)));
    list
}

fn combine(doc: &Document, sel: &[usize], op: BoolOp, layer: usize, smallest: bool, keep: bool) -> Made {
    let mut figures = figures(doc, sel);
    if smallest && op == BoolOp::Subtract {
        figures.reverse();
    }
    let [first, rest @ ..] = &figures[..] else { return Err(tr("Серед вибраного немає замкнених фігур.").into()) };
    if rest.is_empty() {
        return Err(tr("Потрібні щонайменше дві замкнені фігури, а вибрано одну.").into());
    }
    // по одній: перша з другою, результат — з третьою…
    let (mut work, mut now, mut approximated, mut skipped) = (doc.clone(), first.clone(), 0, 0);
    for f in rest {
        let d = boolean(&work, &now, f, op, layer, TOL)?;
        (approximated, skipped) = (approximated + d.approximated, skipped + d.skipped);
        let from = work.objects.len();
        work.objects.extend(d.objects);
        now = (from..work.objects.len()).collect();
        if now.is_empty() {
            return Err(if op == BoolOp::Intersect {
                tr("Фігури не мають спільної частини.")
            } else {
                tr("Після віднімання нічого не лишилося.")
            }
            .into());
        }
    }
    let used = figures.concat();
    let mut lines = vec![(tf!("Готово: {}", count(now.len(), CONTOURS)), false)];
    remarks(&mut lines, approximated, skipped);
    if used.len() < sel.len() {
        lines.push((tf!("Лишено як є (незамкнене, гравіювання, повтори): {}", sel.len() - used.len()), true));
    }
    let mut new = if keep { doc.clone() } else { remove(doc, &used).doc };
    let from = new.objects.len();
    new.objects.extend(work.objects.drain(now[0]..));
    let sel = (from..new.objects.len()).collect();
    Ok((new, sel, lines))
}

fn widen(doc: &Document, parts: &Parts, width: f64) -> Made {
    let (new, KerfStats { shifted, approximated, vanished, open, skipped, duplicates }) = kerf(doc, parts, width, TOL)?;
    if shifted + vanished == 0 {
        return Err(tr("Жоден контур не вдалося змістити: виправте креслення у вкладці «Перевірка».").into());
    }
    let mut lines = vec![(tf!("Різ {} мм враховано: {}. Повторне натискання додасть його ще раз", num(width), count(shifted, CONTOURS)), false)];
    remarks(&mut lines, approximated, skipped);
    let rest = [(vanished, "Прибрано отвори, менші за ширину різу: {}"), (open, "Незамкнені лінії без змін: {}"), (duplicates, "Прибрано повтори старих контурів: {}")];
    lines.extend(rest.into_iter().filter(|r| r.0 > 0).map(|(n, text)| (tf!(text, n), true)));
    // ядро може не перенести групу на зміщений контур: про це краще сказати, ніж мовчати
    let tied = |i: &usize| !doc.objects[*i].groups.is_empty();
    let rings: Vec<&Vec<usize>> = parts.parts.iter().flat_map(|p| [&p.outline].into_iter().chain(&p.holes)).collect();
    let lone = (0..doc.objects.len()).filter(tied).count() - rings.iter().flat_map(|r| r.iter()).filter(|i| tied(i)).count();
    let least = lone + rings.iter().filter(|r| r.iter().any(&tied)).count();
    if new.objects.iter().filter(|o| !o.groups.is_empty()).count() + vanished + duplicates < least {
        lines.push((tr("Зміщені контури вийшли з груп: згрупуйте їх ще раз у вкладці «Деталі»").into(), true));
    }
    Ok((new, vec![], lines))
}

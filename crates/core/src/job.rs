//! Завдання верстату: з креслення, черги й режимів — послідовність проходів променя в міліметрах.
//! Сумнівне не виправляємо й не обрізаємо, а відмовляємо: помилка тут — зіпсований матеріал або пожежа.
use crate::contour::duplicates;
use crate::edit::corner;
use crate::parts::early;
use crate::{Anchor, Bounds, Document, Pt, pt};

/// Відхилення відрізків від кривої, мм.
const CURVE_TOL: f64 = 0.005;
/// Кінці, ближчі за це, мм, — одна точка: верстат рахує в мікрометрах.
const JOIN: f64 = 1e-3;
/// Найбільше точок у завданні: файл верстата вже був би на десятки мегабайтів.
const MAX_POINTS: usize = 5_000_000;
const MAX_POWER: f64 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaserMode {
    /// Потужність на прямій, %.
    pub power: f64,
    /// Потужність там, де голова сповільнюється, — у кутах і на старті, %.
    pub min_power: f64,
    /// Мм за секунду.
    pub speed: f64,
    pub passes: u32,
    /// None — людина не вказала.
    pub air: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerJob {
    /// None — режим ще не вписано: шлях показати можна, а записати файл верстата — ні.
    pub mode: Option<LaserMode>,
    /// Менший — раніше.
    pub turn: u32,
    /// Ріже наскрізь: після такого контуру деталь уже не закріплена.
    pub through: bool,
}

/// Усе, що робиться одним режимом підряд.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    /// Шари креслення, з яких це зібрано; першим — той, що перший у роботі.
    pub layers: Vec<usize>,
    pub mode: Option<LaserMode>,
    /// Ламані, які промінь проходить не вимикаючись; між ними — холостий хід.
    pub strokes: Vec<Vec<Pt>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub stages: Vec<Stage>,
    pub bounds: Bounds,
    /// Точка креслення, що збігається зі стартом верстата.
    pub origin: Pt,
    /// Деталі, чий контур прорізається раніше за те, що в ньому: вони зсунуться.
    pub early: usize,
    /// Фігури, що повторюють інші: промінь пройде там ще раз, і пропалить глибше.
    pub doubled: usize,
    /// Фігури без довжини: пропущено.
    pub dots: usize,
}

fn length(s: &[Pt]) -> f64 {
    s.windows(2).map(|w| w[0].dist(w[1])).sum()
}

impl Stage {
    /// Шлях променя за всі проходи, мм.
    pub fn burn(&self) -> f64 {
        self.strokes.iter().map(|s| length(s)).sum::<f64>() * self.passes() as f64
    }
    fn passes(&self) -> u32 {
        self.mode.map_or(1, |m| m.passes)
    }
}

impl Task {
    pub fn burn(&self) -> f64 {
        self.stages.iter().map(Stage::burn).sum()
    }
    /// Без розгону й гальмування, тож насправді довше. None — десь не вписано швидкості.
    pub fn burn_seconds(&self) -> Option<f64> {
        self.stages.iter().map(|s| s.mode.map(|m| s.burn() / m.speed)).sum()
    }
    /// Холостий хід, мм: від старту через усі проходи, без повернення наприкінці.
    pub fn idle(&self) -> f64 {
        let (mut pos, mut total) = (self.origin, 0.0);
        for s in self.stages.iter().flat_map(|s| (0..s.passes()).flat_map(|_| &s.strokes)) {
            total += pos.dist(s[0]);
            pos = s[s.len() - 1];
        }
        total
    }
}

fn check(name: &str, m: &LaserMode) -> Result<(), String> {
    let wrong = if !(m.speed > 0.0 && m.speed.is_finite()) {
        "швидкість має бути більшою за 0"
    } else if !(m.power > 0.0 && m.power <= MAX_POWER) {
        "потужність має бути більшою за 0 і до 100 %"
    } else if !(0.0..=m.power).contains(&m.min_power) {
        "мінімальна потужність має бути від 0 до максимальної"
    } else if m.passes == 0 {
        "проходи — щонайменше один"
    } else {
        return Ok(());
    };
    Err(format!("«{name}»: {wrong}"))
}

/// Додає ламану до проходів; якщо вона продовжує попередню — промінь не вимикаємо.
fn append(strokes: &mut Vec<Vec<Pt>>, single: &mut bool, mut next: Vec<Pt>) {
    let meet = |a: Pt, b: Pt| a.dist(b) < JOIN;
    let ends = |s: &[Pt]| (s[0], s[s.len() - 1]);
    if let Some(last) = strokes.last_mut() {
        let ((start, end), (a, b)) = (ends(last), ends(&next));
        if !meet(start, end) && !meet(a, b) {
            // попередню ще можна розвернути, лише поки вона сама: інакше розійдеться з тим, до чого приєднана
            if *single && !meet(end, a) && !meet(end, b) && (meet(start, a) || meet(start, b)) {
                last.reverse();
            }
            let end = last[last.len() - 1];
            if meet(end, b) && !meet(end, a) {
                next.reverse();
            }
            if meet(end, next[0]) {
                last.extend_from_slice(&next[1..]);
                *single = false;
                return;
            }
        }
    }
    strokes.push(next);
    *single = true;
}

/// layers — що робити з кожним шаром; None чи немає в списку — не різати. Сховані шари теж не ріжемо.
/// anchor — точка габариту, з якої верстат стартує: ліворуч чи праворуч, унизу чи вгорі.
/// field — розмір поля верстата від нуля координат; None — не перевіряти.
/// Порядок: черга шарів, далі — як у кресленні.
pub fn task(doc: &Document, layers: &[Option<LayerJob>], field: Option<Pt>, anchor: (Anchor, Anchor)) -> Result<Task, String> {
    let job = |layer: usize| layers.get(layer).copied().flatten().filter(|_| doc.layers.get(layer).is_some_and(|l| l.visible));
    let mut ids: Vec<usize> = (0..doc.objects.len()).filter(|&i| job(doc.objects[i].layer).is_some()).collect();
    ids.sort_by_key(|&i| job(doc.objects[i].layer).map(|j| j.turn));
    let (mut stages, mut dots, mut points): (Vec<(u32, Stage)>, _, _) = (vec![], 0, 0);
    let mut members: Vec<Vec<usize>> = vec![];
    let mut singles: Vec<bool> = vec![];
    for i in ids {
        let o = &doc.objects[i];
        let Some(j) = job(o.layer) else { continue };
        // шари з однаковим режимом і чергою — разом: порядок фігур у кресленні тут важливіший за колір
        let place = stages.iter().position(|s| s.0 == j.turn && s.1.mode == j.mode).map_or_else(
            || {
                j.mode.map_or(Ok(()), |m| check(&doc.layers[o.layer].name, &m))?;
                stages.push((j.turn, Stage { layers: vec![], mode: j.mode, strokes: vec![] }));
                members.push(vec![]);
                singles.push(false);
                Ok::<_, String>(stages.len() - 1)
            },
            Ok,
        )?;
        if !o.shape.is_finite() {
            return Err(format!("«{}»: у фігури неправильні координати", doc.layers[o.layer].name));
        }
        let line = o.shape.flatten(CURVE_TOL);
        points += line.len();
        if points > MAX_POINTS {
            return Err("Завдання завелике для верстата: розділіть креслення".into());
        }
        if length(&line) < JOIN {
            dots += 1;
            continue;
        }
        let stage = &mut stages[place].1;
        if !stage.layers.contains(&o.layer) {
            stage.layers.push(o.layer);
        }
        append(&mut stage.strokes, &mut singles[place], line);
        members[place].push(i);
    }
    let stages: Vec<Stage> = stages.into_iter().map(|s| s.1).filter(|s| !s.strokes.is_empty()).collect();
    let bounds = Bounds::of(stages.iter().flat_map(|s| s.strokes.iter().flatten().copied())).ok_or("Немає чого різати")?;
    if let Some(f) = field
        && !(Bounds { min: pt(0.0, 0.0), max: f }.contains(bounds.min, JOIN) && Bounds { min: pt(0.0, 0.0), max: f }.contains(bounds.max, JOIN))
    {
        return Err("Креслення виходить за межі поля".into());
    }
    let used = members.concat();
    let made = Document { layers: doc.layers.clone(), objects: used.iter().map(|&i| doc.objects[i].clone()).collect() };
    let through: Vec<bool> = made.objects.iter().map(|o| job(o.layer).is_some_and(|j| j.through)).collect();
    Ok(Task { origin: corner(&bounds, anchor), stages, bounds, early: early(&made, &through), doubled: duplicates(&made).len(), dots })
}

//! Завдання верстату: з креслення, черги й режимів — послідовність проходів променя в міліметрах.
//! Сумнівне не виправляємо й не обрізаємо, а відмовляємо: помилка тут — зіпсований матеріал або пожежа.
use crate::contour::{contours, duplicates, outline};
use crate::edit::corner;
use crate::leads::{Fence, Leads, Led, lead};
use crate::parts::early;
use crate::{Anchor, Bounds, Document, Pt, pt, tf, tr};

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
    /// Вхід, вихід, перекриття й перемички. Діють лише на замкнені контури наскрізного різу: більше ніде відходу немає.
    pub leads: Leads,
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
    /// Контури, де вхід, вихід, перекриття чи перемички не вмістилися: там їх немає.
    pub tight: usize,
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
        tr("швидкість має бути більшою за 0")
    } else if !(m.power > 0.0 && m.power <= MAX_POWER) {
        tr("потужність має бути більшою за 0 і до 100 %")
    } else if !(0.0..=m.power).contains(&m.min_power) {
        tr("мінімальна потужність має бути від 0 до максимальної")
    } else if m.passes == 0 {
        tr("проходи — щонайменше один")
    } else {
        return Ok(());
    };
    Err(tf!("«{}»: {}", name, wrong))
}

/// Додає ламану до проходів; якщо вона продовжує попередню — промінь не вимикаємо. true — почався новий прохід.
fn append(strokes: &mut Vec<Vec<Pt>>, single: &mut bool, mut next: Vec<Pt>) -> bool {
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
                return false;
            }
        }
    }
    strokes.push(next);
    *single = true;
    true
}

/// Додає вхід, вихід, перекриття й перемички. solid — чи ріже наскрізь кожен прохід кожного етапу цілком;
/// home — у який прохід якого етапу пішла кожна фігура креслення. Повертає, скільки контурів лишилося без них.
fn add_leads(doc: &Document, layers: &[Option<LayerJob>], stages: &mut [(u32, Stage)], solid: &[Vec<bool>], home: &[Option<(usize, usize)>]) -> usize {
    let asked = |layer: usize| layers.get(layer).copied().flatten().filter(|j| j.through && !j.leads.is_off() && doc.layers[layer].visible).map(|j| j.leads);
    if !home.iter().enumerate().any(|(i, h)| h.is_some() && asked(doc.objects[i].layer).is_some()) {
        return 0;
    }
    // різ зі схованих шарів теж тут: його виріжуть іншим разом, а де деталь і де отвір, видно вже зараз
    let through = |i: &usize| layers.get(doc.objects[*i].layer).copied().flatten().is_some_and(|j| j.through) && doc.objects[*i].shape.is_finite();
    let cut: Vec<usize> = (0..doc.objects.len()).filter(through).collect();
    let ground = Document { layers: doc.layers.clone(), objects: cut.iter().map(|&i| doc.objects[i].clone()).collect() };
    // лінії контуру в кресленні бувають у будь-якому порядку, тож зшиваємо за кінцями, а не за проходами
    let chains = contours(&ground, &vec![false; cut.len()]);
    let lines: Vec<Vec<Pt>> = chains.iter().map(|c| outline(&ground, c, CURVE_TOL)).collect();
    let fence = Fence::new(lines.iter().map(Vec::as_slice));
    let mut count: Vec<Vec<usize>> = solid.iter().map(|s| vec![0; s.len()]).collect();
    home.iter().flatten().for_each(|&(n, i)| count[n][i] += 1);
    let (mut changed, mut tight): (Vec<(usize, usize, Led)>, _) = (vec![], 0);
    for c in chains.iter().filter(|c| c.closed) {
        let first = cut[c.parts[0].0];
        let (Some(leads), Some((n, i))) = (asked(doc.objects[first].layer), home[first]) else { continue };
        let line = &stages[n].1.strokes[i];
        // контур, який промінь проходить не одним замкненим проходом, лишається як є, але людина має про це знати
        let whole = solid[n][i] && count[n][i] == c.parts.len() && c.parts.iter().all(|p| home[cut[p.0]] == Some((n, i))) && line[0].dist(line[line.len() - 1]) < JOIN;
        if whole {
            changed.push((n, i, lead(line, fence.depth(line) % 2 == 1, &leads, &fence)));
        } else {
            tight += 1;
        }
    }
    tight += changed.iter().filter(|c| c.2.tight).count();
    // з кінця: перемички дають кілька проходів замість одного й зсунули б номери наступних
    changed.sort_by_key(|c| (c.0, c.1));
    for (n, i, led) in changed.into_iter().rev() {
        stages[n].1.strokes.splice(i..=i, led.strokes);
    }
    tight
}

/// layers — що робити з кожним шаром; None чи немає в списку — не різати. Сховані шари теж не ріжемо,
/// але наскрізний різ на них лишається контурами деталей: від нього залежить, де відхід.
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
    let mut solid: Vec<Vec<bool>> = vec![];
    let mut home: Vec<Option<(usize, usize)>> = vec![None; doc.objects.len()];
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
                solid.push(vec![]);
                Ok::<_, String>(stages.len() - 1)
            },
            Ok,
        )?;
        if !o.shape.is_finite() {
            return Err(tf!("«{}»: у фігури неправильні координати", doc.layers[o.layer].name));
        }
        j.leads.check().map_err(|e| tf!("«{}»: {}", doc.layers[o.layer].name, e))?;
        let line = o.shape.flatten(CURVE_TOL);
        points += line.len();
        if points > MAX_POINTS {
            return Err(tr("Завдання завелике для верстата: розділіть креслення").into());
        }
        if length(&line) < JOIN {
            dots += 1;
            continue;
        }
        let stage = &mut stages[place].1;
        if !stage.layers.contains(&o.layer) {
            stage.layers.push(o.layer);
        }
        if append(&mut stage.strokes, &mut singles[place], line) {
            solid[place].push(j.through);
        } else if let Some(whole) = solid[place].last_mut() {
            *whole &= j.through;
        }
        home[i] = Some((place, stage.strokes.len() - 1));
        members[place].push(i);
    }
    let tight = add_leads(doc, layers, &mut stages, &solid, &home);
    let stages: Vec<Stage> = stages.into_iter().map(|s| s.1).filter(|s| !s.strokes.is_empty()).collect();
    let bounds = Bounds::of(stages.iter().flat_map(|s| s.strokes.iter().flatten().copied())).ok_or(tr("Немає чого різати"))?;
    if let Some(f) = field
        && !(Bounds { min: pt(0.0, 0.0), max: f }.contains(bounds.min, JOIN) && Bounds { min: pt(0.0, 0.0), max: f }.contains(bounds.max, JOIN))
    {
        return Err(tr("Креслення виходить за межі поля").into());
    }
    let used = members.concat();
    let made = Document { layers: doc.layers.clone(), objects: used.iter().map(|&i| doc.objects[i].clone()).collect() };
    let through: Vec<bool> = made.objects.iter().map(|o| job(o.layer).is_some_and(|j| j.through)).collect();
    Ok(Task { origin: corner(&bounds, anchor), stages, bounds, early: early(&made, &through), doubled: duplicates(&made).len(), dots, tight })
}

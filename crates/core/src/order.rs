//! Порядок різання: усе, що всередині деталі, — раніше за її контур, інакше деталь випаде до того,
//! як у ній виріжуть отвори. Далі — щоразу найближче, щоб верстат менше їздив даремно.
use crate::edit::picks;
use crate::{Bounds, Document, Edited, Object, Pt, Shape, pt, split_parts, tf, tr};

/// Більше об'єктів не впорядковуємо: пошук найближчого росте квадратично.
const MAX_OBJECTS: usize = 30_000;
/// Стільки паралельних ліній рядок за рядком — уже заливка. Менше — звичайні лінії: їх варто впорядкувати.
const MIN_FILL: usize = 20;
/// Лінії заливки, ближчі поперек, мм, — в одному рядку. Найменший крок заливки вдесятеро більший.
const SAME_ROW: f64 = 1e-3;
/// Скільки рамок одна в одній знімаємо, шукаючи деталі всередині.
const MAX_FRAMES: usize = 8;

/// Де верстат починає фігуру й де закінчує; замкнену — в одній точці.
fn ends(s: &Shape) -> Option<(Pt, Pt)> {
    s.ends().or_else(|| {
        let start = match s {
            Shape::Circle { c, r } => *c + pt(*r, 0.0),
            Shape::Path { v, .. } => v.first()?.p,
            _ => *s.flatten(1.0).first()?,
        };
        Some((start, start))
    })
}

/// Те, що верстат проходить без зупинки: об'єкт або контур із кількох.
struct Piece {
    objects: Vec<usize>,
    start: Pt,
    end: Pt,
}

/// Забирає найближчий до pos шматок; за рівної відстані — той, що раніше в кресленні.
fn take_nearest(pieces: &mut Vec<Piece>, pos: Pt) -> Option<Piece> {
    let key = |p: &Piece| (pos.dist(p.start), p.objects[0]);
    let best = (0..pieces.len()).min_by(|&a, &b| {
        let ((da, ia), (db, ib)) = (key(&pieces[a]), key(&pieces[b]));
        da.total_cmp(&db).then(ia.cmp(&ib))
    })?;
    Some(pieces.swap_remove(best))
}

/// Холостий хід у мм: скільки верстат проїде між фігурами, якщо різатиме вибране в теперішньому порядку, почавши з from.
pub fn idle_travel(doc: &Document, sel: &[usize], from: Pt) -> f64 {
    let (mut pos, mut total) = (from, 0.0);
    for (start, end) in picks(doc, sel).into_iter().filter_map(|i| ends(&doc.objects[i].shape)) {
        total += pos.dist(start);
        pos = end;
    }
    total
}

/// Розставляє вибране за чергою його шарів (менший номер — раніше); з однаковим номером порядок не змінюється.
/// Шар, якого в turns немає, — останній. Невибрані об'єкти лишаються на своїх місцях.
pub fn by_turn(doc: &Document, sel: &[usize], turns: &[u32]) -> Edited {
    let ids = picks(doc, sel);
    let mut order = ids.clone();
    order.sort_by_key(|&i| turn(doc, i, turns));
    let mut out = doc.clone();
    ids.iter().zip(&order).for_each(|(&slot, &i)| out.objects[slot] = doc.objects[i].clone());
    Edited { doc: out, sel: ids }
}

fn turn(doc: &Document, i: usize, turns: &[u32]) -> u32 {
    turns.get(doc.objects[i].layer).copied().unwrap_or(u32::MAX)
}

/// Скільки деталей випаде до того, як у них виріжуть отвори: шар отвору за чергою пізніший за шар контуру.
/// turns — як у by_turn. cuts — шари, які справді ріжуть: сховані, рамка й гравіювання дали б хибну тривогу.
pub fn holes_after_outline(doc: &Document, turns: &[u32], cuts: &[bool]) -> usize {
    let mut ids: Vec<usize> = (0..doc.objects.len()).filter(|&i| cuts.get(doc.objects[i].layer).copied().unwrap_or(false)).collect();
    let part = |ids: &[usize]| {
        let part = Document { layers: vec![], objects: ids.iter().map(|&i| doc.objects[i].clone()).collect() };
        split_parts(&part, &[]).parts
    };
    let turn = |i: usize| turn(doc, i, turns);
    let last = ids.iter().map(|&i| turn(i)).max();
    let mut found = 0;
    for _ in 0..MAX_FRAMES {
        // з однією чергою на всіх cut_order сам ставить отвори першими
        if ids.iter().all(|&i| Some(turn(i)) == last) {
            break;
        }
        let mut inside = vec![];
        // отвір на іншому шарі split_parts вважає гравіюванням, тому шукаємо серед inner
        for p in part(&ids).into_iter().filter(|p| !p.inner.is_empty()) {
            let own = turn(ids[p.outline[0]]);
            if Some(own) == last {
                // контур, що ріжеться останнім, нікому не шкодить, але може бути рамкою, за якою деталей не видно
                inside.extend(p.holes.iter().flatten().chain(&p.inner).map(|&i| ids[i]));
                continue;
            }
            let late: Vec<usize> = p.inner.iter().map(|&i| ids[i]).filter(|&i| turn(i) > own).collect();
            found += usize::from(!part(&late).is_empty());
        }
        inside.sort_unstable();
        ids = inside;
    }
    found
}

/// Заливка, яку верстат проходить рядок за рядком.
struct Sweep {
    layer: usize,
    /// Найдовша лінія: за нею напрямок найточніший.
    long: Pt,
    last: (Pt, Pt),
    /// У який бік ідуть рядки; 0 — поки що один рядок.
    up: f64,
}

impl Sweep {
    /// Чи продовжує лінія заливку: паралельна й лежить далі в тому самому рядку або в наступному.
    fn take(&mut self, layer: usize, (a, b): (Pt, Pt)) -> bool {
        let v = b - a;
        let (long, short) = if v.len() <= self.long.len() { (self.long, v) } else { (if v.dot(self.long) < 0.0 { v * -1.0 } else { v }, self.long) };
        let across = |p: Pt| p.dot(pt(-long.y, long.x)) / long.len();
        let rise = across(a - self.last.1);
        let next = if rise.abs() <= SAME_ROW { v.dot(self.last.1 - self.last.0) > 0.0 && v.dot(a - self.last.1) >= 0.0 } else { rise * self.up >= 0.0 };
        if layer != self.layer || across(short).abs() > SAME_ROW || !next {
            return false;
        }
        if rise.abs() > SAME_ROW {
            self.up = rise.signum();
        }
        (self.long, self.last) = (long, (a, b));
        true
    }
}

/// Відділяє заливки від решти. Заливка вже йде змійкою, а ліній у ній сотні тисяч: шукати для кожної найближчу довго й ні до чого.
fn split_fills(doc: &Document, ids: &[usize], fill: &[bool]) -> (Vec<Piece>, Vec<usize>) {
    let (mut runs, mut now): (Vec<Vec<usize>>, Option<Sweep>) = (vec![], None);
    for &i in ids {
        let o = &doc.objects[i];
        let line = match o.shape {
            Shape::Line { a, b } if fill.get(o.layer) == Some(&true) => Some((a, b)),
            _ => None,
        };
        let goes_on = line.zip(now.as_mut()).is_some_and(|(line, sweep)| sweep.take(o.layer, line));
        match runs.last_mut().filter(|_| goes_on) {
            Some(run) => run.push(i),
            None => {
                now = line.map(|(a, b)| Sweep { layer: o.layer, long: b - a, last: (a, b), up: 0.0 });
                runs.push(vec![i]);
            }
        }
    }
    let (fills, rest): (Vec<_>, Vec<_>) = runs.into_iter().partition(|r| r.len() >= MIN_FILL);
    let end = |i: usize| ends(&doc.objects[i].shape).unwrap_or_default();
    (fills.into_iter().map(|r| Piece { start: end(r[0]).0, end: end(r[r.len() - 1]).1, objects: r }).collect(), rest.concat())
}

/// Порядок різання за чергою шарів: спершу на всьому кресленні все з найменшим номером, потім наступне;
/// усередині одного номера — заливки, далі як у cut_order. fill — шари, на яких гравіюють: лише там шукаємо заливку,
/// і лінії в ній лишаються підряд, як були.
pub fn cut_order_by(doc: &Document, sel: &[usize], from: Pt, turns: &[u32], fill: &[bool]) -> Result<Edited, String> {
    let mut e = by_turn(doc, sel, turns);
    if e.sel.is_empty() {
        return Err(tr("Нічого не вибрано").into());
    }
    let mut pos = from;
    for group in e.sel.chunk_by(|&a, &b| turn(&e.doc, a, turns) == turn(&e.doc, b, turns)).map(<[usize]>::to_vec).collect::<Vec<_>>() {
        let (mut fills, rest) = split_fills(&e.doc, &group, fill);
        let mut order = vec![];
        while let Some(p) = take_nearest(&mut fills, pos) {
            pos = p.end;
            order.extend(p.objects);
        }
        let others = &group[order.len()..];
        order.extend(rest);
        let objects: Vec<Object> = order.iter().map(|&i| e.doc.objects[i].clone()).collect();
        group.iter().zip(objects).for_each(|(&slot, o)| e.doc.objects[slot] = o);
        if let Some(&last) = others.last() {
            e.doc = cut_order(&e.doc, others, pos)?.doc;
            pos = ends(&e.doc.objects[last].shape).map_or(pos, |p| p.1);
        }
    }
    Ok(e)
}

/// Переставляє вибране в порядок різання: у кожній деталі спершу гравіювання, потім отвори, наприкінці зовнішній контур;
/// деталь в отворі іншої — раніше за неї; з рівноправного — найближче до місця, де верстат зупинився (спочатку — from).
/// Невибрані об'єкти лишаються на своїх місцях, самі фігури не змінюються.
pub fn cut_order(doc: &Document, sel: &[usize], from: Pt) -> Result<Edited, String> {
    let ids = picks(doc, sel);
    if ids.is_empty() {
        return Err(tr("Нічого не вибрано").into());
    }
    if ids.len() > MAX_OBJECTS {
        return Err(tf!("Забагато об'єктів, щоб шукати найкоротший шлях: {}. Виберіть частину креслення — не більше ніж {}.", ids.len(), MAX_OBJECTS));
    }
    let part = Document { layers: doc.layers.clone(), objects: ids.iter().map(|&i| doc.objects[i].clone()).collect() };
    let parts = split_parts(&part, &vec![true; part.layers.len()]);
    let piece = |objects: Vec<usize>| {
        let at = |i: Option<&usize>| i.and_then(|&i| ends(&part.objects[i].shape)).unwrap_or_default();
        Piece { start: at(objects.first()).0, end: at(objects.last()).1, objects }
    };
    // одиниця — деталь або об'єкт поза деталями; її черги: гравіювання, отвори, зовнішній контур
    let mut units: Vec<[Vec<Piece>; 3]> = vec![];
    let mut bounds: Vec<Option<Bounds>> = vec![];
    for p in &parts.parts {
        units.push([p.inner.iter().map(|&i| piece(vec![i])).collect(), p.holes.iter().cloned().map(piece).collect(), vec![piece(p.outline.clone())]]);
        bounds.push(Some(p.bounds));
    }
    for &i in &parts.loose {
        units.push([vec![], vec![], vec![piece(vec![i])]]);
        bounds.push(None);
    }
    let n = units.len();
    let first: Vec<usize> = units.iter().map(|u| u.iter().flatten().map(|p| p.objects[0]).min().unwrap_or(usize::MAX)).collect();
    // деталь, чий габарит лежить у габариті іншої, ріжемо раніше: вона може бути в її отворі
    let within = |a: usize, b: usize| match (bounds[a], bounds[b]) {
        (Some(a), Some(b)) => a != b && b.contains(a.min, 0.0) && b.contains(a.max, 0.0),
        _ => false,
    };
    let mut waits: Vec<usize> = (0..n).map(|u| (0..n).filter(|&v| within(v, u)).count()).collect();
    let (mut pos, mut left, mut order) = (from, vec![true; n], Vec::with_capacity(ids.len()));
    for _ in 0..n {
        let reach = |u: usize| units[u].iter().find(|q| !q.is_empty()).into_iter().flatten().map(|p| pos.dist(p.start)).fold(f64::INFINITY, f64::min);
        let ready = (0..n).filter(|&u| left[u] && waits[u] == 0).map(|u| (reach(u), first[u], u));
        let Some((_, _, u)) = ready.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))) else { break };
        left[u] = false;
        (0..n).filter(|&v| left[v] && within(u, v)).for_each(|v| waits[v] -= 1);
        for queue in &mut units[u] {
            while let Some(p) = take_nearest(queue, pos) {
                pos = p.end;
                order.extend(p.objects);
            }
        }
    }
    // нічого не губимо, навіть якщо поділ на деталі когось пропустив
    let mut seen = vec![false; ids.len()];
    order.retain(|&i| !std::mem::replace(&mut seen[i], true));
    order.extend((0..ids.len()).filter(|&i| !seen[i]));
    let mut out = doc.clone();
    ids.iter().zip(&order).for_each(|(&slot, &i)| out.objects[slot] = part.objects[i].clone());
    Ok(Edited { doc: out, sel: ids })
}

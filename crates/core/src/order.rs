//! Порядок різання: усе, що всередині деталі, — раніше за її контур, інакше деталь випаде до того,
//! як у ній виріжуть отвори. Далі — щоразу найближче, щоб верстат менше їздив даремно.
use crate::edit::picks;
use crate::{Bounds, Document, Edited, Pt, Shape, pt, split_parts};

/// Більше об'єктів не впорядковуємо: пошук найближчого росте квадратично.
const MAX_OBJECTS: usize = 30_000;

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

/// Порядок різання за чергою шарів: спершу на всьому кресленні все з найменшим номером, потім наступне;
/// усередині одного номера — як у cut_order.
pub fn cut_order_by(doc: &Document, sel: &[usize], from: Pt, turns: &[u32]) -> Result<Edited, String> {
    let mut e = by_turn(doc, sel, turns);
    if e.sel.is_empty() {
        return Err("Нічого не вибрано".into());
    }
    let mut pos = from;
    for group in e.sel.chunk_by(|&a, &b| turn(&e.doc, a, turns) == turn(&e.doc, b, turns)).map(<[usize]>::to_vec).collect::<Vec<_>>() {
        e.doc = cut_order(&e.doc, &group, pos)?.doc;
        pos = group.last().and_then(|&i| ends(&e.doc.objects[i].shape)).map_or(pos, |p| p.1);
    }
    Ok(e)
}

/// Переставляє вибране в порядок різання: у кожній деталі спершу гравіювання, потім отвори, наприкінці зовнішній контур;
/// деталь в отворі іншої — раніше за неї; з рівноправного — найближче до місця, де верстат зупинився (спочатку — from).
/// Невибрані об'єкти лишаються на своїх місцях, самі фігури не змінюються.
pub fn cut_order(doc: &Document, sel: &[usize], from: Pt) -> Result<Edited, String> {
    let ids = picks(doc, sel);
    if ids.is_empty() {
        return Err("Нічого не вибрано".into());
    }
    if ids.len() > MAX_OBJECTS {
        return Err(format!("Забагато об'єктів, щоб шукати найкоротший шлях: {}. Виберіть частину креслення — не більше ніж {MAX_OBJECTS}.", ids.len()));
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

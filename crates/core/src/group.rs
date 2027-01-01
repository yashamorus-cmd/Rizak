//! Групи: кілька об'єктів, що вибираються, рухаються й копіюються як один. Група може лежати в групі.
//! Номери груп зберігаються в самих об'єктах (`Object::groups`, від внутрішньої до зовнішньої), тож переживають будь-яку правку.
use crate::{Document, Edited, Parts, tr};
use std::collections::{HashMap, HashSet};

/// Більше вкладень не робимо: глибше не буває в жодному справжньому кресленні.
const MAX_DEPTH: usize = 64;

/// Вільний номер для нової групи.
pub fn next_group(doc: &Document) -> u32 {
    doc.objects.iter().flat_map(|o| &o.groups).max().map_or(1, |g| g.saturating_add(1))
}

/// Зовнішня група об'єкта.
pub fn group_of(doc: &Document, i: usize) -> Option<u32> {
    doc.objects.get(i)?.groups.last().copied()
}

/// Вибір разом з усіма членами зовнішніх груп вибраних об'єктів: за зростанням, без повторів і зайвих номерів.
pub fn with_groups(doc: &Document, sel: &[usize]) -> Vec<usize> {
    let groups: HashSet<u32> = sel.iter().filter_map(|&i| group_of(doc, i)).collect();
    let mut picked = vec![false; doc.objects.len()];
    sel.iter().for_each(|&i| picked.get_mut(i).into_iter().for_each(|p| *p = true));
    (0..doc.objects.len()).filter(|&i| picked[i] || group_of(doc, i).is_some_and(|g| groups.contains(&g))).collect()
}

/// Цілі одиниці вибору: кожна зовнішня група — один список, об'єкт поза групами — сам. Для вирівнювання й розподілу.
pub fn units(doc: &Document, sel: &[usize]) -> Vec<Vec<usize>> {
    let (mut out, mut place): (Vec<Vec<usize>>, HashMap<u32, usize>) = (vec![], HashMap::new());
    for i in with_groups(doc, sel) {
        match group_of(doc, i) {
            Some(g) => {
                let at = *place.entry(g).or_insert_with(|| {
                    out.push(vec![]);
                    out.len() - 1
                });
                out[at].push(i);
            }
            None => out.push(vec![i]),
        }
    }
    out
}

/// Об'єднує вибране (разом із групами, до яких воно належить) в одну нову групу. Вибраною стає вся група.
pub fn group(doc: &Document, sel: &[usize]) -> Result<Edited, String> {
    let ids = with_groups(doc, sel);
    if ids.len() < 2 {
        return Err(tr("Щоб згрупувати, виберіть щонайменше два об'єкти").into());
    }
    if ids.iter().map(|&i| group_of(doc, i)).collect::<HashSet<_>>().len() == 1 && group_of(doc, ids[0]).is_some() {
        return Err(tr("Вибране вже є однією групою").into());
    }
    if ids.iter().any(|&i| doc.objects[i].groups.len() >= MAX_DEPTH) {
        return Err(tr("Забагато груп одна в одній").into());
    }
    let (mut out, id) = (doc.clone(), next_group(doc));
    ids.iter().for_each(|&i| out.objects[i].groups.push(id));
    Ok(Edited { doc: out, sel: ids })
}

/// Розбирає зовнішні групи вибраного; вкладені групи лишаються групами.
pub fn ungroup(doc: &Document, sel: &[usize]) -> Result<Edited, String> {
    let ids = with_groups(doc, sel);
    if ids.iter().all(|&i| doc.objects[i].groups.is_empty()) {
        return Err(tr("У вибраному немає груп").into());
    }
    let mut out = doc.clone();
    for &i in &ids {
        out.objects[i].groups.pop();
    }
    Ok(Edited { doc: out, sel: ids })
}

/// Розбирає всі групи вибраного до окремих об'єктів.
pub fn ungroup_all(doc: &Document, sel: &[usize]) -> Result<Edited, String> {
    let ids = with_groups(doc, sel);
    if ids.iter().all(|&i| doc.objects[i].groups.is_empty()) {
        return Err(tr("У вибраному немає груп").into());
    }
    let mut out = doc.clone();
    ids.iter().for_each(|&i| out.objects[i].groups.clear());
    Ok(Edited { doc: out, sel: ids })
}

/// Кожна деталь (зовнішній контур з отворами й гравіюванням) стає групою. Деталь з одного об'єкта групи не потребує;
/// деталь, що вже є рівно однією групою, лишається як є. Повертає документ і кількість нових груп.
pub fn group_parts(doc: &Document, parts: &Parts) -> (Document, usize) {
    let (mut out, mut id, mut made) = (doc.clone(), next_group(doc), 0);
    for p in &parts.parts {
        let ids: Vec<usize> = p.outline.iter().chain(p.holes.iter().flatten()).chain(&p.inner).copied().filter(|&i| i < doc.objects.len()).collect();
        let whole = group_of(doc, ids.first().copied().unwrap_or(usize::MAX))
            .is_some_and(|g| ids.iter().all(|&i| group_of(doc, i) == Some(g)) && doc.objects.iter().filter(|o| o.groups.last() == Some(&g)).count() == ids.len());
        if ids.len() < 2 || whole || ids.iter().any(|&i| doc.objects[i].groups.len() >= MAX_DEPTH) {
            continue;
        }
        ids.iter().for_each(|&i| out.objects[i].groups.push(id));
        id = id.saturating_add(1);
        made += 1;
    }
    (out, made)
}

/// Замінює номери груп у вставлених об'єктах на вільні, зберігаючи їхню будову: вставлена копія групи — окрема група.
pub fn renew_groups(doc: &Document, pasted: &mut [crate::Object]) {
    let (mut next, mut fresh) = (next_group(doc), HashMap::new());
    for g in pasted.iter_mut().flat_map(|o| &mut o.groups) {
        *g = *fresh.entry(*g).or_insert_with(|| {
            next = next.saturating_add(1);
            next - 1
        });
    }
}

/// Скільки зовнішніх груп у вибраному.
pub fn group_count(doc: &Document, sel: &[usize]) -> usize {
    sel.iter().filter_map(|&i| group_of(doc, i)).collect::<HashSet<_>>().len()
}

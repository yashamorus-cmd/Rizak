//! Перетини фігур і все, що на них тримається: розрізати в точках перетину, обрізати зайвий шматок, провести ножем.
//! Відрізки, дуги, кола й контури перетинаються точно; еліпси та криві — як ламана з кроком до 0,0001 мм і самі не ріжуться.
use crate::nodes::{cross, insert_vertex, nearest, path_of, shape_of};
use crate::{Bounds, Document, Edited, Object, Pt, Shape, Vertex, tr};
use std::f64::consts::TAU;

/// Точки ближче одна до одної вважаються однією, мм.
const SAME: f64 = 1e-7;
/// Більше перетинів однієї пари фігур не шукаємо.
const MAX_HITS: usize = 100_000;

/// Чи проходить дуга через кут a (з запасом у SAME уздовж дуги).
fn covers(r: f64, start: f64, sweep: f64, a: f64) -> bool {
    let d = if sweep >= 0.0 { a - start } else { start - a }.rem_euclid(TAU);
    let slack = SAME / r.max(SAME);
    d <= sweep.abs() + slack || d >= TAU - slack
}

/// Перетини двох простих частин (відрізок або дуга).
fn edge_hits(a: &Shape, b: &Shape, out: &mut Vec<Pt>) {
    match (a, b) {
        (Shape::Line { a: p, b: q }, Shape::Line { a: s, b: t }) => {
            let (d, e) = (*q - *p, *t - *s);
            let den = cross(d, e);
            if den.abs() <= 1e-12 * d.len() * e.len() {
                return; // паралельні або накладені: окремих точок перетину немає
            }
            let (u, w) = (cross(*s - *p, e) / den, cross(*s - *p, d) / den);
            let (su, sw) = (SAME / d.len(), SAME / e.len());
            if u >= -su && u <= 1.0 + su && w >= -sw && w <= 1.0 + sw {
                out.push(*p + d * u.clamp(0.0, 1.0));
            }
        }
        (Shape::Line { a: p, b: q }, Shape::Arc { c, r, start, sweep }) => {
            let (d, f) = (*q - *p, *p - *c);
            let len = d.len();
            if len < 1e-12 {
                return;
            }
            // найближча до центру точка прямої та пів хорди
            let mid = -f.dot(d) / (len * len);
            let gap = (f + d * mid).len();
            if gap > r + SAME {
                return;
            }
            let half = (r * r - gap * gap).max(0.0).sqrt() / len;
            let slack = SAME / len;
            for u in if half * len < SAME { vec![mid] } else { vec![mid - half, mid + half] } {
                let hit = *p + d * u.clamp(0.0, 1.0);
                if u >= -slack && u <= 1.0 + slack && covers(*r, *start, *sweep, (hit - *c).angle()) {
                    out.push(hit);
                }
            }
        }
        (Shape::Arc { .. }, Shape::Line { .. }) => edge_hits(b, a, out),
        (Shape::Arc { c, r, start, sweep }, Shape::Arc { c: c2, r: r2, start: start2, sweep: sweep2 }) => {
            let d = c.dist(*c2);
            if d < 1e-12 || d > r + r2 + SAME || d < (r - r2).abs() - SAME {
                return; // спільний центр, далеко одне від одного або одне в одному
            }
            let along = (r * r - r2 * r2 + d * d) / (2.0 * d);
            let across = (r * r - along * along).max(0.0).sqrt();
            let u = (*c2 - *c) * (1.0 / d);
            let base = *c + u * along;
            let side = Pt { x: -u.y, y: u.x } * across;
            for hit in if across < SAME { vec![base] } else { vec![base + side, base - side] } {
                if covers(*r, *start, *sweep, (hit - *c).angle()) && covers(*r2, *start2, *sweep2, (hit - *c2).angle()) {
                    out.push(hit);
                }
            }
        }
        _ => {}
    }
}

/// Прості частини фігури з їхніми габаритами: точні для відрізків, дуг і контурів, ламана — для решти.
fn pieces(s: &Shape) -> Vec<(Shape, Bounds)> {
    let exact = s.edges();
    let list = if exact.is_empty() && s.is_finite() { s.flatten(1e-4).windows(2).map(|w| Shape::Line { a: w[0], b: w[1] }).collect() } else { exact };
    list.into_iter().filter_map(|e| e.bounds().map(|b| (e, b))).collect()
}

fn apart(a: &Bounds, b: &Bounds) -> bool {
    a.min.x > b.max.x + SAME || b.min.x > a.max.x + SAME || a.min.y > b.max.y + SAME || b.min.y > a.max.y + SAME
}

fn merge(mut hits: Vec<Pt>) -> Vec<Pt> {
    hits.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    let mut out: Vec<Pt> = Vec::with_capacity(hits.len());
    for p in hits {
        // сусіди за x: однакові точки стоять поруч або за кілька місць
        if !out.iter().rev().take_while(|q| p.x - q.x <= SAME).any(|q| q.dist(p) <= SAME) {
            out.push(p);
        }
    }
    out
}

/// Точки, де перетинаються дві фігури. Дотик теж рахується; накладені одна на одну частини — ні.
pub fn intersections(a: &Shape, b: &Shape) -> Vec<Pt> {
    let (Some(ba), Some(bb)) = (a.bounds(), b.bounds()) else { return vec![] };
    if !a.is_finite() || !b.is_finite() || apart(&ba, &bb) {
        return vec![];
    }
    let (pa, mut pb) = (pieces(a), pieces(b));
    pb.retain(|(_, b)| !apart(b, &ba));
    pb.sort_by(|x, y| x.1.min.x.total_cmp(&y.1.min.x));
    let mut out = vec![];
    for (e, be) in pa.iter().filter(|(_, b)| !apart(b, &bb)) {
        // частини b, що починаються лівіше правого краю e
        let upto = pb.partition_point(|(_, b)| b.min.x <= be.max.x + SAME);
        for (f, _) in pb[..upto].iter().filter(|(_, bf)| !apart(be, bf)) {
            edge_hits(e, f, &mut out);
            if out.len() > MAX_HITS {
                return merge(out);
            }
        }
    }
    merge(out)
}

/// Розрізає відрізок, дугу, коло чи контур у заданих точках на ньому. None — фігура не ріжеться або різати нема де.
pub fn split_at(s: &Shape, points: &[Pt]) -> Option<Vec<Shape>> {
    let (mut v, closed) = path_of(s)?;
    let mut cuts: Vec<(usize, f64, Pt)> = points.iter().filter_map(|&p| nearest(s, p).filter(|h| h.dist <= 1e-5).map(|h| (h.seg, h.t, h.p))).collect();
    // nearest рахує по тих самих вершинах, що й path_of, лише для контуру; для кола й дуги звіряємося ще раз
    if !matches!(s, Shape::Path { .. } | Shape::Line { .. }) {
        let as_path = Shape::Path { v: v.clone(), closed };
        cuts = points.iter().filter_map(|&p| nearest(&as_path, p).filter(|h| h.dist <= 1e-5).map(|h| (h.seg, h.t, h.p))).collect();
    }
    cuts.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
    let mut cut_here = vec![false; v.len()];
    // від кінця контуру до початку: вставлена вершина не зсуває номерів попереду
    let mut last: Option<(usize, f64)> = None;
    for (seg, t, p) in cuts {
        let n = v.len();
        let (from, to) = (seg, (seg + 1) % n);
        if p.dist(v[from].p) <= SAME {
            cut_here[from] = true;
        } else if p.dist(v[to].p) <= SAME {
            cut_here[to] = true;
        } else {
            // після попереднього розрізу відрізок коротший: частку рахуємо від того, що лишилося
            let t = match last {
                Some((s, cut)) if s == seg && cut > 0.0 => t / cut,
                _ => t,
            };
            if t > 0.0 && t < 1.0 {
                let at = insert_vertex(&mut v, seg, t);
                cut_here.insert(at, true);
                last = Some((seg, match last {
                    Some((s, cut)) if s == seg => cut * t,
                    _ => t,
                }));
            }
        }
    }
    let n = v.len();
    let marks: Vec<usize> = (0..n).filter(|&i| cut_here[i] && (closed || i > 0 && i + 1 < n)).collect();
    if marks.is_empty() {
        return None;
    }
    let piece = |from: usize, to: usize| {
        let mut part: Vec<Vertex> = if from < to { v[from..=to].to_vec() } else { v[from..].iter().chain(&v[..=to]).copied().collect() };
        part.last_mut().into_iter().for_each(|v| v.bulge = 0.0);
        shape_of(part, false)
    };
    let out: Vec<Shape> = if closed {
        (0..marks.len()).filter_map(|k| piece(marks[k], marks[(k + 1) % marks.len()])).collect()
    } else {
        let stops: Vec<usize> = std::iter::once(0).chain(marks).chain([n - 1]).collect();
        stops.windows(2).filter_map(|w| piece(w[0], w[1])).collect()
    };
    Some(out)
}

/// Збирає новий документ: об'єкт i замінюється на f(i) (None — лишається як є). Вибраними стають усі шматки розрізаних.
fn rebuild(doc: &Document, mut f: impl FnMut(usize) -> Option<Vec<Shape>>) -> Edited {
    let (mut objects, mut sel) = (Vec::with_capacity(doc.objects.len()), vec![]);
    for (i, o) in doc.objects.iter().enumerate() {
        match f(i).filter(|parts| parts.iter().all(Shape::is_finite)) {
            Some(parts) => {
                sel.extend(objects.len()..objects.len() + parts.len());
                objects.extend(parts.into_iter().map(|shape| Object { layer: o.layer, shape, groups: o.groups.clone() }));
            }
            None => objects.push(o.clone()),
        }
    }
    Edited { doc: Document { layers: doc.layers.clone(), objects }, sel }
}

fn visible(doc: &Document, i: usize) -> bool {
    doc.layers.get(doc.objects[i].layer).is_none_or(|l| l.visible)
}

/// Точки, де об'єкт i перетинають інші видимі об'єкти з others.
fn crossings(doc: &Document, i: usize, others: impl Iterator<Item = usize>) -> Vec<Pt> {
    let s = &doc.objects[i].shape;
    let Some(b) = s.bounds() else { return vec![] };
    let near = others.filter(|&j| j != i && visible(doc, j) && doc.objects[j].shape.bounds().is_some_and(|bj| !apart(&b, &bj)));
    merge(near.flat_map(|j| intersections(s, &doc.objects[j].shape)).collect())
}

/// Обрізає об'єкт: прибирає той його шматок між перетинами з іншими видимими об'єктами, який найближчий до точки click.
pub fn trim(doc: &Document, i: usize, click: Pt) -> Result<Edited, String> {
    let s = &doc.objects.get(i).ok_or(tr("Немає такого об'єкта"))?.shape;
    if path_of(s).is_none() {
        return Err(tr("Обрізати можна відрізки, дуги, кола й контури; криву чи еліпс спершу розбийте на вузли").into());
    }
    let cuts = crossings(doc, i, 0..doc.objects.len());
    let all = split_at(s, &cuts).filter(|p| p.len() > 1 || s.is_closed()).ok_or(tr("Тут нема чого обрізати: об'єкт ні з чим не перетинається"))?;
    let far = |parts: &[Shape], k: usize| nearest(&parts[k], click).map_or(f64::MAX, |h| h.dist);
    let pick = |parts: &[Shape]| (0..parts.len()).min_by(|&a, &b| far(parts, a).total_cmp(&far(parts, b)));
    // ріжемо лише по краях шматка, що зникає: решта лишається цілою, а не дробиться на кожному перетині
    let (a, b) = pick(&all).and_then(|k| all[k].ends()).ok_or(tr("Тут нема чого обрізати"))?;
    let mut parts = split_at(s, &[a, b]).ok_or(tr("Тут нема чого обрізати"))?;
    parts.remove(pick(&parts).ok_or(tr("Тут нема чого обрізати"))?);
    let mut out = rebuild(doc, |k| (k == i).then(|| parts.clone()));
    if parts.is_empty() {
        out.sel.clear();
    }
    Ok(out)
}

/// Ніж: розрізає вибрані об'єкти там, де їх перетинає відрізок a–b. Нічого не видаляє.
pub fn knife(doc: &Document, sel: &[usize], a: Pt, b: Pt) -> Result<Edited, String> {
    if ![a.x, a.y, b.x, b.y].iter().all(|v| v.abs() < 1e12) || a.dist(b) < SAME {
        return Err(tr("Проведіть лінію розрізу").into());
    }
    let blade = Shape::Line { a, b };
    let mut on = vec![false; doc.objects.len()];
    sel.iter().for_each(|&i| on.get_mut(i).into_iter().for_each(|on| *on = true));
    let mut done = 0;
    let out = rebuild(doc, |i| {
        let s = &doc.objects[i].shape;
        let parts = on[i].then(|| split_at(s, &intersections(s, &blade))).flatten()?;
        done += 1;
        Some(parts)
    });
    if done == 0 { Err(tr("Лінія розрізу нічого не перетнула").into()) } else { Ok(out) }
}

/// Розрізає вибрані об'єкти в усіх точках, де вони перетинають один одного.
pub fn divide(doc: &Document, sel: &[usize]) -> Result<Edited, String> {
    let mut ids: Vec<usize> = sel.iter().copied().filter(|&i| i < doc.objects.len()).collect();
    ids.sort_unstable();
    ids.dedup();
    let mut done = 0;
    let out = rebuild(doc, |i| {
        ids.binary_search(&i).ok()?;
        let parts = split_at(&doc.objects[i].shape, &crossings(doc, i, ids.iter().copied()))?;
        done += 1;
        Some(parts)
    });
    if done == 0 { Err(tr("Вибрані об'єкти не перетинаються").into()) } else { Ok(out) }
}

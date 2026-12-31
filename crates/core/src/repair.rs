use crate::{Document, Kind, Object, Problem, Pt, Shape};

#[derive(Clone, Debug, PartialEq)]
pub struct Repaired {
    pub doc: Document,
    pub removed: usize,
    pub joined: usize,
    /// Найбільше зміщення точки, мм.
    pub max_shift: f64,
}

/// Кінець, який можна посунути, не зіпсувавши дугу чи криву.
fn movable(s: &mut Shape, end: usize) -> Option<&mut Pt> {
    match s {
        Shape::Line { a, b } => Some(if end == 0 { a } else { b }),
        Shape::Path { v, closed: false } if v.len() > 1 => {
            let last = v.len() - 1;
            let (point, edge) = if end == 0 { (0, 0) } else { (last, last - 1) };
            (v[edge].bulge == 0.0).then(|| &mut v[point].p)
        }
        _ => None,
    }
}

/// Виправляє лише передані проблеми (ті, що вибрала людина) з `check` цього ж документа.
pub fn repair(doc: &Document, problems: &[Problem]) -> Repaired {
    let mut out = Repaired { doc: doc.clone(), removed: 0, joined: 0, max_shift: 0.0 };
    let objects = &mut out.doc.objects;
    let mut drop = vec![false; objects.len()];
    let mut bridges = vec![];
    for p in problems.iter().filter(|p| p.objects.iter().all(|&i| i < doc.objects.len())) {
        match (p.kind, &p.objects[..]) {
            (Kind::Duplicate | Kind::Tiny, [i, ..]) => drop[*i] = true,
            (Kind::Gap { dist }, [i, ..]) => {
                let j = *p.objects.last().unwrap();
                let (Some(a), Some(b)) = (doc.objects[*i].shape.ends(), doc.objects[j].shape.ends()) else { continue };
                let ([a, b], own) = ([[a.0, a.1], [b.0, b.1]], *i == j);
                // саме та пара кінців, про яку йдеться в проблемі
                let miss = |&(x, y): &(usize, usize)| (a[x].dist(b[y]) - dist).abs() + ((a[x] + b[y]) * 0.5).dist(p.at);
                let pairs: &[(usize, usize)] = if own { &[(0, 1)] } else { &[(0, 0), (0, 1), (1, 0), (1, 1)] };
                let Some(&(x, y)) = pairs.iter().min_by(|p, q| miss(p).total_cmp(&miss(q))) else { continue };
                let free = [movable(&mut objects[*i].shape, x).is_some(), movable(&mut objects[j].shape, y).is_some()];
                let meet = match free {
                    [true, true] => (a[x] + b[y]) * 0.5,
                    [true, false] => b[y],
                    [false, true] => a[x],
                    [false, false] => {
                        // дуги й криві не чіпаємо: між ними — короткий відрізок
                        bridges.push(Object { layer: objects[*i].layer, shape: Shape::Line { a: a[x], b: b[y] }, groups: vec![] });
                        out.joined += 1;
                        continue;
                    }
                };
                for (n, end, from) in [(*i, x, a[x]), (j, y, b[y])] {
                    if let Some(q) = movable(&mut objects[n].shape, end) {
                        *q = meet;
                        out.max_shift = out.max_shift.max(from.dist(meet));
                    }
                }
                out.joined += 1;
            }
            _ => {}
        }
    }
    out.removed = drop.iter().filter(|d| **d).count();
    let mut keep = drop.iter().map(|d| !d);
    objects.retain(|_| keep.next().unwrap());
    objects.extend(bridges);
    out
}

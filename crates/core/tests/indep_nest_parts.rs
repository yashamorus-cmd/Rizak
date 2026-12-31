//! Незалежна перевірка розкладки (nest.rs), поділу на деталі (parts.rs) і перевірки з ремонтом (check.rs, repair.rs).
//! Точки, відстані й площі рахуємо самі.
use rizak_core::*;
use std::f64::consts::TAU;

type P = (f64, f64);

struct Rng(u64);
impl Rng {
    fn u(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn r(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.u()
    }
    fn n(&mut self, k: usize) -> usize {
        ((self.u() * k as f64) as usize).min(k - 1)
    }
    fn coin(&mut self) -> bool {
        self.u() < 0.5
    }
}

fn dist(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
fn seg_dist(p: P, a: P, b: P) -> f64 {
    let (d, e) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let l2 = d.0 * d.0 + d.1 * d.1;
    let t = if l2 > 0.0 { ((e.0 * d.0 + e.1 * d.1) / l2).clamp(0.0, 1.0) } else { 0.0 };
    dist(p, (a.0 + d.0 * t, a.1 + d.1 * t))
}
/// Власна дискретизація контуру (замкненого: з повтором першої точки).
fn samples(s: &Shape) -> Vec<P> {
    let curve = |c: P, r: f64, a0: f64, sw: f64| {
        let n = ((sw.abs() / 0.01).ceil() as usize).max(2);
        (0..=n).map(|i| { let t = a0 + sw * i as f64 / n as f64; (c.0 + r * t.cos(), c.1 + r * t.sin()) }).collect::<Vec<P>>()
    };
    match s {
        Shape::Line { a, b } => vec![(a.x, a.y), (b.x, b.y)],
        Shape::Circle { c, r } => curve((c.x, c.y), *r, 0.0, TAU),
        Shape::Path { v, closed } => {
            let n = v.len();
            let mut out: Vec<P> = v.iter().map(|x| (x.p.x, x.p.y)).collect();
            if *closed {
                out.push(out[0]);
            }
            let _ = n;
            out
        }
        _ => panic!("тут не генерується"),
    }
}
fn area(pts: &[P]) -> f64 {
    (pts.windows(2).map(|w| w[0].0 * w[1].1 - w[1].0 * w[0].1).sum::<f64>() / 2.0).abs()
}
fn inside(poly: &[P], p: P) -> bool {
    let mut c = false;
    for w in poly.windows(2) {
        let ((x1, y1), (x2, y2)) = (w[0], w[1]);
        if (y1 > p.1) != (y2 > p.1) && p.0 < x1 + (p.1 - y1) * (x2 - x1) / (y2 - y1) {
            c = !c;
        }
    }
    c
}
fn edge_gap(a: &[P], b: &[P]) -> f64 {
    a.windows(2).flat_map(|u| b.windows(2).map(move |v| (u, v))).map(|(u, v)| {
        [seg_dist(u[0], v[0], v[1]), seg_dist(u[1], v[0], v[1]), seg_dist(v[0], u[0], u[1]), seg_dist(v[1], u[0], u[1])].into_iter().fold(f64::INFINITY, f64::min)
    }).fold(f64::INFINITY, f64::min)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Shape {
    Shape::rect(pt(x, y), pt(x + w, y + h)).unwrap()
}
fn doc_of(shapes: Vec<Shape>) -> Document {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    d.objects = shapes.into_iter().map(|shape| Object::new(layer, shape)).collect();
    d
}
fn gen_part(r: &mut Rng) -> Shape {
    match r.n(3) {
        0 => rect(0.0, 0.0, r.r(5.0, 60.0), r.r(5.0, 40.0)),
        1 => Shape::Circle { c: pt(0.0, 0.0), r: r.r(3.0, 25.0) },
        _ => {
            let (w, h) = (r.r(5.0, 50.0), r.r(5.0, 50.0));
            Shape::Path { v: [(0.0, 0.0), (w, 0.0), (w, h / 3.0), (w / 2.0, h), (0.0, h / 2.0)].iter().map(|&(x, y)| Vertex { p: pt(x, y), bulge: 0.0 }).collect(), closed: true }
        }
    }
}
fn check_all(cases: usize, mut f: impl FnMut(usize, &mut Rng) -> Result<(), String>) {
    let mut r = Rng(0x7E57_0042);
    let mut fails = vec![];
    for c in 0..cases {
        if let Err(e) = f(c, &mut r) {
            fails.push(format!("випадок {c}: {e}"));
            if fails.len() >= 3 {
                break;
            }
        }
    }
    assert!(fails.is_empty(), "{}", fails.join("\n"));
}

// ---------- розкладка ----------

/// Деталі в межах аркуша з полем; не перетинаються й відстань між ними не менша за проміжок; кожна розкладена або названа.
#[test]
fn nest_places_inside_sheet_without_overlap() {
    check_all(40, |_, r| {
        let k = 2 + r.n(6);
        // кожна деталь — у своєму місці, інакше контури злипнуться в одну деталь
        let shapes: Vec<Shape> = (0..k).map(|i| gen_part(r).transform(&Affine::translate(pt(i as f64 * 100.0, 0.0))).remove(0)).collect();
        let copies: Vec<usize> = (0..k).map(|_| 1 + r.n(3)).collect();
        let (margin, gap) = (r.r(1.0, 8.0), r.r(0.5, 5.0));
        let doc = doc_of(shapes.clone());
        let parts = split_parts(&doc, &[true]);
        let o = NestOptions { width: 200.0, height: 150.0, margin, gap, copies: copies.clone(), seconds: 0.3, ..NestOptions::default() };
        let nested = nest(&doc, &parts, &o, |_| true).map_err(|e| e.to_string())?;
        // кількість: розкладені + ті, що не вмістились (за деталями), = усі копії
        let total: usize = copies.iter().sum();
        let placed = nested.placed.len();
        let missing: usize = nested.too_big.iter().map(|&i| copies[i]).sum();
        if placed + missing != total {
            return Err(format!("розкладено {placed}, названо не вмістилось {missing}, усього {total}, interrupted={} копії={copies:?} margin={margin} gap={gap} фігури={:?}", nested.interrupted, shapes.iter().map(|s| format!("{:.2}", s.bounds().map_or(0.0, |b| b.width()))).collect::<Vec<_>>()));
        }
        let mut seen = std::collections::HashSet::new();
        for p in &nested.placed {
            if !seen.insert((p.part, p.copy)) {
                return Err(format!("копія {} деталі {} подвоєна", p.copy, p.part));
            }
            if ![0.0, 90.0, 180.0, 270.0].contains(&p.angle) {
                return Err(format!("недозволений кут {}", p.angle));
            }
        }
        let polys: Vec<(usize, Vec<P>, f64)> = nested
            .placed
            .iter()
            .map(|p| {
                let outline = &parts.parts[p.part].outline;
                let mut pts = vec![];
                for &i in outline {
                    for q in samples(&doc.objects[i].shape) {
                        pts.push(q);
                    }
                }
                let m = pts.iter().map(|q| { let t = p.at.apply(pt(q.0, q.1)); (t.x, t.y) }).collect::<Vec<P>>();
                let a0 = area(&samples(&doc.objects[outline[0]].shape));
                (p.sheet, m, a0)
            })
            .collect();
        for (sheet, pts, a0) in &polys {
            let _ = sheet;
            for q in pts {
                if q.0 < margin - 1e-6 || q.0 > 200.0 - margin + 1e-6 || q.1 < margin - 1e-6 || q.1 > 150.0 - margin + 1e-6 {
                    return Err(format!("точка {q:?} поза полем {margin}"));
                }
            }
            let _ = a0;
        }
        for i in 0..polys.len() {
            for j in i + 1..polys.len() {
                if polys[i].0 != polys[j].0 {
                    continue;
                }
                let (a, b) = (&polys[i].1, &polys[j].1);
                let g = edge_gap(a, b);
                if g < gap - 1e-3 {
                    return Err(format!("деталі {i} і {j} ближче за проміжок: {g} < {gap}"));
                }
                if inside(a, b[0]) || inside(b, a[0]) {
                    return Err(format!("деталь {i} або {j} всередині іншої"));
                }
            }
        }
        Ok(())
    });
}

/// Розкладка зберігає площу деталі й не змінює її вигляду (поворот і зсув).
#[test]
fn nest_keeps_part_area() {
    check_all(40, |_, r| {
        let doc = doc_of(vec![gen_part(r), gen_part(r)]);
        let parts = split_parts(&doc, &[true]);
        let o = NestOptions { width: 300.0, height: 300.0, seconds: 0.3, ..NestOptions::default() };
        let nested = nest(&doc, &parts, &o, |_| true).map_err(|e| e.to_string())?;
        for p in &nested.placed {
            let pts: Vec<P> = samples(&doc.objects[parts.parts[p.part].outline[0]].shape).into_iter().map(|q| { let t = p.at.apply(pt(q.0, q.1)); (t.x, t.y) }).collect();
            let want = area(&samples(&doc.objects[parts.parts[p.part].outline[0]].shape));
            let got = area(&pts);
            if (got - want).abs() > 1e-6 * (1.0 + want) {
                return Err(format!("площа {got} ≠ {want}"));
            }
        }
        Ok(())
    });
}

/// Скасування через progress справді зупиняє пошук.
#[test]
fn nest_cancel_stops_search() {
    let doc = doc_of((0..30).map(|i| rect(0.0, 0.0, 10.0 + i as f64, 12.0)).collect());
    let parts = split_parts(&doc, &[true]);
    let o = NestOptions { width: 500.0, height: 500.0, seconds: 5.0, ..NestOptions::default() };
    let mut calls = 0;
    let res = nest(&doc, &parts, &o, |_| {
        calls += 1;
        calls < 3
    });
    match res {
        Err(_) => {}
        Ok(n) => assert!(n.interrupted, "скасовано, але interrupted = false"),
    }
    assert!(calls < 100, "після скасування ще {calls} викликів");
}

// ---------- поділ на деталі ----------

#[test]
fn nested_concentric_circles_alternate_parts_and_holes() {
    check_all(60, |_, r| {
        let n = 1 + r.n(7);
        let shapes: Vec<Shape> = (0..n).map(|i| Shape::Circle { c: pt(0.0, 0.0), r: 100.0 - i as f64 * 10.0 - r.r(0.0, 1.0) }).collect();
        let doc = doc_of(shapes);
        let parts = split_parts(&doc, &[true]);
        let want_parts = n.div_ceil(2);
        if parts.parts.len() != want_parts {
            return Err(format!("{n} кіл: деталей {} замість {want_parts}", parts.parts.len()));
        }
        let placed: usize = parts.parts.iter().map(|p| 1 + p.holes.len() + p.inner.len()).sum::<usize>() + parts.loose.len();
        if placed != n {
            return Err(format!("об'єкти загубились або подвоїлись: {placed} з {n}"));
        }
        Ok(())
    });
}

#[test]
fn separate_and_touching_parts_are_each_own_part() {
    check_all(60, |_, r| {
        let n = 2 + r.n(20);
        let mut shapes = vec![];
        for i in 0..n {
            // сусідні квадрати стоять впритул (спільна сторона): це різні деталі
            shapes.push(rect(i as f64 * 10.0, 0.0, 10.0, 10.0));
        }
        let doc = doc_of(shapes);
        let parts = split_parts(&doc, &[true]);
        if parts.parts.len() != n || !parts.loose.is_empty() {
            return Err(format!("{n} дотичних квадратів: деталей {}", parts.parts.len()));
        }
        Ok(())
    });
}

// ---------- перевірка й ремонт ----------

#[test]
fn clean_drawing_has_no_findings() {
    check_all(80, |_, r| {
        // розставляємо непересічні фігури в сітці
        let mut shapes = vec![];
        for i in 0..(2 + r.n(6)) {
            let x = (i % 4) as f64 * 40.0;
            let y = (i / 4) as f64 * 40.0;
            shapes.push(if r.coin() { Shape::Circle { c: pt(x + 15.0, y + 15.0), r: r.r(2.0, 12.0) } } else { rect(x, y, r.r(5.0, 25.0), r.r(5.0, 25.0)) });
        }
        let doc = doc_of(shapes);
        let probs = check(&doc, 0.1);
        if !probs.is_empty() {
            return Err(format!("чисте креслення дало {}: {:?}", probs.len(), probs[0].kind));
        }
        Ok(())
    });
}

#[test]
fn repair_removes_duplicates_and_joins_gaps() {
    check_all(120, |_, r| {
        let base = rect(0.0, 0.0, r.r(10.0, 50.0), r.r(10.0, 50.0));
        let gap = r.r(0.001, 0.08);
        let line_a = Shape::Line { a: pt(100.0, 0.0), b: pt(110.0, 0.0) };
        let line_b = Shape::Line { a: pt(110.0 + gap, 0.0), b: pt(130.0, 0.0) };
        let mut doc = doc_of(vec![base.clone(), base.clone(), line_a, line_b]);
        let probs = check(&doc, 0.1);
        let dup_found = probs.iter().any(|p| matches!(p.kind, Kind::Duplicate));
        let gap_found = probs.iter().any(|p| matches!(p.kind, Kind::Gap { .. }));
        if !dup_found || !gap_found {
            return Err(format!("дубль {dup_found}, розрив {gap_found}: {:?}", probs.iter().map(|p| p.kind).collect::<Vec<_>>()));
        }
        let fixable: Vec<Problem> = probs.iter().filter(|p| p.fixable()).cloned().collect();
        let rep = repair(&doc, &fixable);
        if rep.removed != 1 || rep.joined < 1 {
            return Err(format!("ремонт: прибрано {}, з'єднано {}", rep.removed, rep.joined));
        }
        if rep.max_shift > 0.1 {
            return Err(format!("точка зсунута на {} — більше допуску", rep.max_shift));
        }
        doc = rep.doc;
        let after = check(&doc, 0.1);
        if after.iter().any(|p| matches!(p.kind, Kind::Duplicate | Kind::Gap { .. } | Kind::Tiny)) {
            return Err(format!("після ремонту лишились проблеми: {:?}", after.iter().map(|p| p.kind).collect::<Vec<_>>()));
        }
        Ok(())
    });
}

#[test]
fn check_tiny_and_degenerate_do_not_panic() {
    let doc = doc_of(vec![Shape::Line { a: pt(1.0, 1.0), b: pt(1.0, 1.0) }, Shape::Circle { c: pt(0.0, 0.0), r: 1e-9 }]);
    let probs = check(&doc, 0.1);
    assert!(probs.iter().any(|p| matches!(p.kind, Kind::Tiny)), "нульова довжина не знайдена: {probs:?}");
    let rep = repair(&doc, &probs);
    let _ = rep;
    let empty = Document::default();
    assert!(check(&empty, 0.1).is_empty());
    let _ = repair(&empty, &[]);
}

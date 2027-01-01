//! Незалежна перевірка правки: властивості на випадкових фігурах. Геометрію рахуємо самі (точки обходу,
//! довжина й площа власними формулами), а не функціями ядра.
use rizak_core::*;
use std::f64::consts::{PI, TAU};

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
    fn p(&mut self, s: f64) -> Pt {
        pt(self.r(-s, s), self.r(-s, s))
    }
    fn coin(&mut self) -> bool {
        self.u() < 0.5
    }
}

fn q(a: Pt) -> P {
    (a.x, a.y)
}
fn dist(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Дуга за bulge a→b: (центр, радіус, початковий кут, розмах). Виведено самостійно: центр зліва від a→b при bulge > 0.
fn bulge_arc(a: Pt, b: Pt, bulge: f64) -> (P, f64, f64, f64) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = dx.hypot(dy);
    let h = len / 2.0;
    let dc = h * (1.0 - bulge * bulge) / (2.0 * bulge);
    let m = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let c = (m.0 - dy / len * dc, m.1 + dx / len * dc);
    let r = (h * h + dc * dc).sqrt();
    (c, r, (a.y - c.1).atan2(a.x - c.0), 4.0 * bulge.atan())
}

/// Точки обходу з кроком кута step. Замкнений контур закінчується першою точкою.
fn curve(c: P, u: P, v: P, a0: f64, sw: f64, step: f64) -> Vec<P> {
    let n = ((sw.abs() / step).ceil() as usize).max(2);
    (0..=n)
        .map(|i| {
            let t = a0 + sw * i as f64 / n as f64;
            (c.0 + u.0 * t.cos() + v.0 * t.sin(), c.1 + u.1 * t.cos() + v.1 * t.sin())
        })
        .collect()
}

/// (точки, замкнена) — власна дискретизація фігури.
fn samples(s: &Shape, step: f64) -> (Vec<P>, bool) {
    match s {
        Shape::Line { a, b } => (vec![q(*a), q(*b)], false),
        Shape::Arc { c, r, start, sweep } => (curve(q(*c), (*r, 0.0), (0.0, *r), *start, *sweep, step), false),
        Shape::Circle { c, r } => (curve(q(*c), (*r, 0.0), (0.0, *r), 0.0, TAU, step), true),
        Shape::Ellipse { c, u, v, start, sweep } => (curve(q(*c), q(*u), q(*v), *start, *sweep, step), (sweep.abs() - TAU).abs() < 1e-9),
        Shape::Path { v, closed } => {
            let n = v.len();
            let segs = if *closed { n } else { n - 1 };
            let mut out = vec![];
            for i in 0..segs {
                let (a, b, bulge) = (v[i].p, v[(i + 1) % n].p, v[i].bulge);
                if bulge == 0.0 {
                    out.push(q(a));
                } else {
                    let (c, r, a0, th) = bulge_arc(a, b, bulge);
                    let mut pts = curve(c, (r, 0.0), (0.0, r), a0, th, step);
                    pts.pop();
                    out.extend(pts);
                }
            }
            if *closed {
                out.push(out[0]);
            } else {
                out.push(q(v[n - 1].p));
            }
            (out, *closed)
        }
        Shape::Spline(_) => panic!("сплайни тут не генеруються"),
    }
}

fn length(pts: &[P]) -> f64 {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum()
}
/// Площа замкненого контуру (модуль), формула шнурування.
fn area(pts: &[P]) -> f64 {
    (pts.windows(2).map(|w| w[0].0 * w[1].1 - w[1].0 * w[0].1).sum::<f64>() / 2.0).abs()
}
fn seg_dist(p: P, a: P, b: P) -> f64 {
    let (d, e) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let l2 = d.0 * d.0 + d.1 * d.1;
    let t = if l2 > 0.0 { ((e.0 * d.0 + e.1 * d.1) / l2).clamp(0.0, 1.0) } else { 0.0 };
    dist(p, (a.0 + d.0 * t, a.1 + d.1 * t))
}
/// Кожна точка a лежить від ламаної b не далі tol.
fn covered(a: &[P], b: &[P], tol: f64) -> Result<(), String> {
    for &p in a {
        let d = b.windows(2).map(|w| seg_dist(p, w[0], w[1])).fold(f64::INFINITY, f64::min);
        if d > tol {
            return Err(format!("точка {p:?} далеко від результату: {d}"));
        }
    }
    Ok(())
}
fn bounds(pts: &[P]) -> (P, P) {
    pts.iter().fold(((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)), |(a, b), p| ((a.0.min(p.0), a.1.min(p.1)), (b.0.max(p.0), b.1.max(p.1))))
}
fn doc_samples(d: &Document, sel: &[usize], step: f64) -> Vec<P> {
    sel.iter().flat_map(|&i| samples(&d.objects[i].shape, step).0).collect()
}
fn total_len(d: &Document, step: f64) -> f64 {
    (0..d.objects.len()).map(|i| length(&samples(&d.objects[i].shape, step).0)).sum()
}
fn total_area(d: &Document, step: f64) -> f64 {
    (0..d.objects.len()).filter_map(|i| {
        let (pts, closed) = samples(&d.objects[i].shape, step);
        closed.then(|| area(&pts))
    }).sum()
}

fn gen_shape(r: &mut Rng) -> Shape {
    let sign = if r.coin() { 1.0 } else { -1.0 };
    match r.n(6) {
        0 => Shape::Line { a: r.p(50.0), b: r.p(50.0) },
        1 => Shape::Arc { c: r.p(50.0), r: r.r(1.0, 40.0), start: r.r(-PI, PI), sweep: sign * r.r(0.05, TAU - 0.05) },
        2 => Shape::Circle { c: r.p(50.0), r: r.r(1.0, 40.0) },
        3 => {
            let sweep = if r.coin() { TAU } else { sign * r.r(0.1, TAU - 0.1) };
            Shape::Ellipse { c: r.p(50.0), u: r.p(20.0), v: r.p(20.0), start: r.r(-PI, PI), sweep }
        }
        _ => {
            let n = 2 + r.n(6);
            let v = (0..n).map(|_| Vertex { p: r.p(50.0), bulge: if r.coin() { 0.0 } else { r.r(-1.5, 1.5) } }).collect();
            Shape::Path { v, closed: r.coin() }
        }
    }
}

fn gen_doc(r: &mut Rng) -> (Document, Vec<usize>) {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    let k = 1 + r.n(4);
    d.objects = (0..k).map(|_| Object::new(layer, gen_shape(r))).collect();
    (d, (0..k).collect())
}

fn ok<T>(r: Result<T, String>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => panic!("неочікувана помилка: {e}"),
    }
}

/// Прогін випадків з фіксованим зерном; показує перші три провали.
fn check_all(cases: usize, mut f: impl FnMut(usize, &mut Rng) -> Result<(), String>) {
    let mut r = Rng(0x5EED_0001);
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

fn rel(a: f64, b: f64, tol: f64) -> Result<(), String> {
    if (a - b).abs() <= tol * (1.0 + a.abs().max(b.abs())) { Ok(()) } else { Err(format!("очікувано {b}, отримано {a}")) }
}

// ---------- перетворення ----------

#[test]
fn rigid_motions_keep_length_and_area() {
    check_all(600, |_, r| {
        let (d, sel) = gen_doc(r);
        let c = r.p(30.0);
        let op = r.n(4);
        let out = match op {
            0 => rotate(&d, &sel, r.r(-7.0, 7.0), c),
            1 => mirror_x(&d, &sel, c.x),
            2 => mirror(&d, &sel, c, r.p(30.0)),
            _ => move_by(&d, &sel, c),
        };
        let Ok(e) = out else { return Err(format!("op {op} відмовив на звичайній фігурі")) };
        rel(total_len(&e.doc, 1e-3), total_len(&d, 1e-3), 1e-5).map_err(|m| format!("довжина, op {op}: {m}"))?;
        rel(total_area(&e.doc, 1e-3), total_area(&d, 1e-3), 1e-5).map_err(|m| format!("площа, op {op}: {m}"))
    });
}

#[test]
fn uniform_scale_multiplies_length_and_area() {
    check_all(600, |_, r| {
        let (d, sel) = gen_doc(r);
        let k = r.r(0.01, 1000.0);
        let e = ok(scale(&d, &sel, k, k, r.p(20.0)));
        rel(total_len(&e.doc, 1e-3), k * total_len(&d, 1e-3), 1e-5).map_err(|m| format!("довжина k={k}: {m}"))?;
        rel(total_area(&e.doc, 1e-3), k * k * total_area(&d, 1e-3), 1e-5).map_err(|m| format!("площа k={k}: {m}"))
    });
}

#[test]
fn nonuniform_scale_multiplies_area_by_product() {
    check_all(400, |_, r| {
        let (d, _sel) = gen_doc(r);
        let (kx, ky) = (r.r(0.1, 5.0), -r.r(0.1, 5.0));
        let c = r.p(20.0);
        let m = Affine::scale(kx, ky);
        // контур з дугами розпадається на шматки (за документом); площу міряємо за їх зшитим обходом
        let mut want = 0.0;
        let mut got = 0.0;
        for (i, o) in d.objects.iter().enumerate() {
            let (pts, closed) = samples(&o.shape, 1e-3);
            if !closed {
                continue;
            }
            want += area(&pts) * kx.abs() * ky.abs();
            let one = Document { layers: d.layers.clone(), objects: vec![o.clone()] };
            let _ = i;
            let t = ok(scale(&one, &[0], kx, ky, c));
            let walk: Vec<P> = t.doc.objects.iter().flat_map(|x| samples(&x.shape, 1e-3).0).collect();
            got += area(&walk);
        }
        let _ = m;
        rel(got, want, 1e-5).map_err(|m| format!("площа kx={kx} ky={ky}: {m}"))
    });
}

/// Результат дорівнює образу вихідної фігури: кожна точка одного лежить на іншому (і навпаки), з допуском на дискретизацію.
#[test]
fn affine_result_traces_mapped_curve() {
    check_all(150, |_, r| {
        let (d, _) = gen_doc(r);
        let m = Affine { a: r.r(-2.0, 2.0), b: r.r(-2.0, 2.0), c: r.r(-2.0, 2.0), d: r.r(-2.0, 2.0), e: r.r(-30.0, 30.0), f: r.r(-30.0, 30.0) };
        if m.det().abs() < 0.2 {
            return Ok(());
        }
        let step = 0.02;
        // кожен об'єкт окремо: результат transform має бути образом його дискретизації
        for (i, o) in d.objects.iter().enumerate() {
            let one = Document { layers: d.layers.clone(), objects: vec![o.clone()] };
            let t = transform(&one, &[0], &m).map_err(|e| format!("transform відмовив: {e}"))?;
            let (src, _) = samples(&o.shape, step);
            let mapped: Vec<P> = src.iter().map(|&p| q(m.apply(pt(p.0, p.1)))).collect();
            let res: Vec<P> = t.doc.objects.iter().flat_map(|x| samples(&x.shape, step).0).collect();
            let (lo, hi) = bounds(&mapped);
            let tol = 2e-3 * (1.0 + lo.0.abs().max(lo.1.abs()).max(hi.0.abs()).max(hi.1.abs()));
            covered(&mapped, &res, tol).map_err(|m| format!("образ об'єкта {i}: {m}"))?;
            covered(&res, &mapped, tol).map_err(|m| format!("результат об'єкта {i} поза образом: {m}"))?;
        }
        Ok(())
    });
}

#[test]
fn mirror_twice_and_rotate_back_are_identity() {
    check_all(250, |_, r| {
        let (d, sel) = gen_doc(r);
        let (x, a) = (r.r(-30.0, 30.0), r.r(-7.0, 7.0));
        let c = r.p(20.0);
        let m2 = ok(mirror_x(&ok(mirror_x(&d, &sel, x)).doc, &sel, x)).doc;
        let back = ok(rotate(&ok(rotate(&d, &sel, a, c)).doc, &sel, -a, c)).doc;
        for (name, e) in [("дзеркало двічі", m2), ("поворот туди й назад", back)] {
            for i in 0..d.objects.len() {
                let (s0, _) = samples(&d.objects[i].shape, 0.01);
                let (s1, _) = samples(&e.objects[i].shape, 0.01);
                if s0.len() != s1.len() {
                    return Err(format!("{name}: об'єкт {i} змінив вид ({} → {} точок)", s0.len(), s1.len()));
                }
                for (p, q) in s0.iter().zip(&s1) {
                    if dist(*p, *q) > 1e-6 * (1.0 + p.0.abs() + p.1.abs()) {
                        return Err(format!("{name}: об'єкт {i}: {p:?} → {q:?}"));
                    }
                }
            }
        }
        Ok(())
    });
}

#[test]
fn similarity_keeps_arcs_and_paths_as_arcs() {
    check_all(250, |_, r| {
        let (d, sel) = gen_doc(r);
        let k = r.r(0.2, 5.0);
        let e = ok(scale(&d, &sel, k, k, r.p(10.0)));
        let e2 = ok(rotate(&e.doc, &sel, r.r(-3.0, 3.0), r.p(10.0)));
        let e3 = ok(mirror_y(&e2.doc, &sel, r.r(-10.0, 10.0)));
        if e3.doc.objects.len() != d.objects.len() {
            return Err(format!("кількість об'єктів {} → {}", d.objects.len(), e3.doc.objects.len()));
        }
        for (a, b) in d.objects.iter().zip(&e3.doc.objects) {
            let same = matches!(
                (&a.shape, &b.shape),
                (Shape::Line { .. }, Shape::Line { .. })
                    | (Shape::Arc { .. }, Shape::Arc { .. })
                    | (Shape::Circle { .. }, Shape::Circle { .. })
                    | (Shape::Ellipse { .. }, Shape::Ellipse { .. })
                    | (Shape::Path { .. }, Shape::Path { .. })
            );
            if !same {
                return Err(format!("вид змінився: {:?} → {:?}", a.shape, b.shape));
            }
        }
        Ok(())
    });
}

// ---------- точне задання ----------

#[test]
fn place_puts_chosen_anchor_exactly_at_point() {
    let anchors = [Anchor::Min, Anchor::Mid, Anchor::Max];
    check_all(300, |_, r| {
        let (d, sel) = gen_doc(r);
        let (ax, ay) = (anchors[r.n(3)], anchors[r.n(3)]);
        let at = r.p(200.0);
        let e = ok(place(&d, &sel, (ax, ay), at));
        let pts = doc_samples(&e.doc, &e.sel, 0.001);
        let (lo, hi) = bounds(&pts);
        let f = |a: Anchor, lo: f64, hi: f64| match a {
            Anchor::Min => lo,
            Anchor::Mid => (lo + hi) / 2.0,
            Anchor::Max => hi,
        };
        rel(f(ax, lo.0, hi.0), at.x, 1e-5).map_err(|m| format!("X: {m}"))?;
        rel(f(ay, lo.1, hi.1), at.y, 1e-5).map_err(|m| format!("Y: {m}"))
    });
}

#[test]
fn resize_gives_requested_size_and_keeps_anchor() {
    check_all(300, |_, r| {
        let (d, sel) = gen_doc(r);
        let before = bounds(&doc_samples(&d, &sel, 0.001));
        let (w, h) = (r.r(1.0, 200.0), r.r(1.0, 200.0));
        let anchor = (Anchor::Min, Anchor::Max);
        if (before.1.0 - before.0.0) < 1e-3 || (before.1.1 - before.0.1) < 1e-3 {
            return Ok(());
        }
        let e = ok(resize(&d, &sel, Some(w), Some(h), anchor, false));
        let (lo, hi) = bounds(&doc_samples(&e.doc, &e.sel, 0.001));
        rel(hi.0 - lo.0, w, 1e-5).map_err(|m| format!("ширина: {m}"))?;
        rel(hi.1 - lo.1, h, 1e-5).map_err(|m| format!("висота: {m}"))?;
        rel(lo.0, before.0.0, 1e-5).map_err(|m| format!("ліва точка зсунулась: {m}"))?;
        rel(hi.1, before.1.1, 1e-5).map_err(|m| format!("верхня точка зсунулась: {m}"))?;
        // з keep обидві сторони вписуються, пропорції зберігаються
        let k = ok(resize(&d, &sel, Some(w), Some(h), anchor, true));
        let (lo2, hi2) = bounds(&doc_samples(&k.doc, &k.sel, 0.001));
        let (ow, oh) = (before.1.0 - before.0.0, before.1.1 - before.0.1);
        let (kw, kh) = (hi2.0 - lo2.0, hi2.1 - lo2.1);
        if kw > w * (1.0 + 1e-5) || kh > h * (1.0 + 1e-5) {
            return Err(format!("keep: не вписалось у {w}x{h}: {kw}x{kh}"));
        }
        rel(kw / kh, ow / oh, 1e-5).map_err(|m| format!("keep: пропорції: {m}"))?;
        let fit = (w / ow).min(h / oh);
        rel(kw, ow * fit, 1e-5).map_err(|m| format!("keep: ширина не максимальна: {m}"))
    });
}

#[test]
fn align_gives_equal_edges_and_distribute_equal_gaps() {
    check_all(250, |_, r| {
        let n = 3 + r.n(4);
        let mut d = Document::default();
        let layer = d.layer("Різ");
        let mut x = r.r(-100.0, -50.0);
        let mut boxes = vec![];
        for _ in 0..n {
            let w = r.r(1.0, 20.0);
            let h = r.r(1.0, 20.0);
            let y = r.r(-30.0, 30.0);
            boxes.push((x, x + w, y, y + h));
            x += w + r.r(0.5, 15.0);
        }
        let mut order: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            order.swap(i, r.n(i + 1));
        }
        for &i in &order {
            let (x0, x1, y0, y1) = boxes[i];
            d.objects.push(Object::new(layer, Shape::rect(pt(x0, y0), pt(x1, y1)).unwrap()));
        }
        let groups: Vec<Vec<usize>> = (0..n).map(|i| vec![i]).collect();
        let e = ok(distribute(&d, &groups, Axis::X, Spread::Gaps));
        let mut span: Vec<(f64, f64)> = (0..n).map(|i| bounds(&samples(&e.doc.objects[i].shape, 0.01).0)).map(|(a, b)| (a.0, b.0)).collect();
        span.sort_by(|a, b| a.0.total_cmp(&b.0));
        let gap0 = span[1].0 - span[0].1;
        for w in span.windows(2) {
            rel(w[1].0 - w[0].1, gap0, 1e-6).map_err(|m| format!("проміжки: {m}"))?;
        }
        rel(span[0].0, boxes.iter().map(|b| b.0).fold(f64::MAX, f64::min), 1e-9).map_err(|m| format!("крайня ліва зрушилась: {m}"))?;
        let e2 = ok(distribute(&d, &groups, Axis::X, Spread::Centers));
        let mut cs: Vec<f64> = (0..n).map(|i| {
            let (a, b) = bounds(&samples(&e2.doc.objects[i].shape, 0.01).0);
            (a.0 + b.0) / 2.0
        }).collect();
        cs.sort_by(f64::total_cmp);
        let step = cs[1] - cs[0];
        for w in cs.windows(2) {
            rel(w[1] - w[0], step, 1e-6).map_err(|m| format!("відстані між центрами: {m}"))?;
        }
        let a = ok(align(&d, &groups, None, Some(Anchor::Mid), None));
        let mids: Vec<f64> = (0..n).map(|i| {
            let (a, b) = bounds(&samples(&a.doc.objects[i].shape, 0.01).0);
            (a.1 + b.1) / 2.0
        }).collect();
        for m in &mids {
            rel(*m, mids[0], 1e-6).map_err(|m| format!("вирівнювання за серединою Y: {m}"))?;
        }
        Ok(())
    });
}

// ---------- копії й масиви ----------

#[test]
fn grid_array_has_every_copy_in_place() {
    check_all(300, |_, r| {
        let (d, sel) = gen_doc(r);
        let (cols, rows) = (1 + r.n(5), 1 + r.n(5));
        let step = r.p(40.0);
        let e = ok(array_grid(&d, &sel, cols, rows, step));
        let n = d.objects.len();
        if e.doc.objects.len() != n * cols * rows {
            return Err(format!("кількість {} ≠ {}", e.doc.objects.len(), n * cols * rows));
        }
        for j in 0..rows {
            for i in 0..cols {
                let off = pt(step.x * i as f64, step.y * j as f64);
                for (k, o) in d.objects.iter().enumerate() {
                    let idx = (j * cols + i) * n + k;
                    let base = samples(&o.shape, 0.01).0;
                    let got = samples(&e.doc.objects[idx].shape, 0.01).0;
                    let want: Vec<P> = base.iter().map(|p| (p.0 + off.x, p.1 + off.y)).collect();
                    if want.len() != got.len() {
                        return Err("інший вигляд копії".into());
                    }
                    for (a, b) in want.iter().zip(&got) {
                        if dist(*a, *b) > 1e-7 * (1.0 + a.0.abs() + a.1.abs()) {
                            return Err(format!("копія ({i},{j}) об'єкта {k} не на місці"));
                        }
                    }
                }
            }
        }
        Ok(())
    });
}

// ---------- нові фігури ----------

#[test]
fn constructors_have_textbook_area() {
    check_all(250, |_, r| {
        let (w, h) = (r.r(0.5, 100.0), r.r(0.5, 100.0));
        let a = pt(r.r(-50.0, 50.0), r.r(-50.0, 50.0));
        let rect = Shape::rect(a, a + pt(w, h)).unwrap();
        rel(area(&samples(&rect, 0.01).0), w * h, 1e-9).map_err(|m| format!("прямокутник: {m}"))?;
        let rr = r.r(0.0, w.min(h) / 2.0);
        let rounded = Shape::rounded_rect(a, a + pt(w, h), rr).unwrap();
        rel(area(&samples(&rounded, 0.002).0), w * h - (4.0 - PI) * rr * rr, 1e-5).map_err(|m| format!("заокруглений, r={rr}: {m}"))?;
        let n = 3 + r.n(12);
        let rad = r.r(1.0, 50.0);
        let poly = Shape::polygon(pt(0.0, 0.0), rad, n, r.r(-PI, PI)).unwrap();
        rel(area(&samples(&poly, 0.01).0), n as f64 * rad * rad * (TAU / n as f64).sin() / 2.0, 1e-9).map_err(|m| format!("{n}-кутник: {m}"))?;
        let (ro, ri) = (r.r(1.0, 50.0), r.r(0.5, 50.0));
        let m = 3 + r.n(10);
        let star = Shape::star(pt(0.0, 0.0), ro, ri, m, 0.0).unwrap();
        rel(area(&samples(&star, 0.01).0), m as f64 * ro * ri * (PI / m as f64).sin(), 1e-9).map_err(|x| format!("зірка {m}: {x}"))?;
        let (rx, ry) = (r.r(1.0, 50.0), r.r(1.0, 50.0));
        let el = Shape::ellipse(pt(1.0, 2.0), rx, ry, r.r(-PI, PI)).unwrap();
        rel(area(&samples(&el, 0.001).0), PI * rx * ry, 1e-6).map_err(|m| format!("еліпс: {m}"))
    });
}

#[test]
fn circle_and_arc_through_three_points() {
    check_all(250, |_, r| {
        let (a, b, c) = (r.p(40.0), r.p(40.0), r.p(40.0));
        let Some(circ) = Shape::circle3(a, b, c) else { return Ok(()) };
        let Shape::Circle { c: o, r: rad } = circ else { return Err("не коло".into()) };
        for p in [a, b, c] {
            rel(p.dist(o), rad, 1e-7).map_err(|m| format!("точка не на колі: {m}"))?;
        }
        let Some(arc) = Shape::arc3(a, b, c) else { return Ok(()) };
        let ends = arc.ends().unwrap();
        if ends.0.dist(a) > 1e-7 || ends.1.dist(c) > 1e-7 {
            return Err(format!("дуга не починається/закінчується в a і c: {ends:?}"));
        }
        // b має лежати на колі й усередині проміжку дуги (за кутом від початку)
        let Shape::Arc { c: oc, r: ar, start, sweep } = arc else { return Err("не дуга".into()) };
        let t = if sweep >= 0.0 { (b.y - oc.y).atan2(b.x - oc.x) - start } else { start - (b.y - oc.y).atan2(b.x - oc.x) };
        if t.rem_euclid(TAU) > sweep.abs() + 1e-9 || (b.dist(oc) - ar).abs() > 1e-7 * (1.0 + ar) {
            return Err(format!("дуга не проходить через b: кут {t}, розмах {sweep}"));
        }
        rel(arc.length(), samples(&arc, 0.0005).0.windows(2).map(|w| dist(w[0], w[1])).sum(), 1e-5).map_err(|m| format!("довжина дуги: {m}"))
    });
}

// ---------- відтворення й зміна виду ----------

#[test]
fn reversed_is_same_figure_walked_backwards() {
    check_all(250, |_, r| {
        let s = gen_shape(r);
        let rv = s.reversed();
        let (p0, c0) = samples(&s, 0.02);
        let (p1, _) = samples(&rv, 0.02);
        rel(length(&p1), length(&p0), 1e-9).map_err(|m| format!("довжина: {m}"))?;
        covered(&p0, &p1, 1e-6).and(covered(&p1, &p0, 1e-6)).map_err(|m| format!("інший слід: {m}"))?;
        if c0 {
            rel(area(&p1), area(&p0), 1e-9).map_err(|m| format!("площа: {m}"))?;
        }
        if let (Some((a, b)), Some((c, d))) = (s.ends(), rv.ends())
            && (a.dist(d) > 1e-9 || b.dist(c) > 1e-9)
        {
            return Err(format!("кінці не помінялись місцями: {a:?},{b:?} → {c:?},{d:?}"));
        }
        Ok(())
    });
}

#[test]
fn to_path_keeps_length_and_full_circle_becomes_circle() {
    check_all(150, |_, r| {
        let s = match r.n(3) {
            0 => Shape::Circle { c: r.p(30.0), r: r.r(0.5, 40.0) },
            1 => Shape::Arc { c: r.p(30.0), r: r.r(0.5, 40.0), start: r.r(-PI, PI), sweep: r.r(-6.0, 6.0) },
            _ => Shape::Line { a: r.p(30.0), b: r.p(30.0) },
        };
        let Some(p) = s.to_path() else { return Err("to_path відмовив".into()) };
        rel(p.length(), s.length(), 1e-9).map_err(|m| format!("довжина after to_path: {m}"))?;
        covered(&samples(&s, 0.002).0, &samples(&p, 0.002).0, 1e-4).map_err(|m| format!("слід: {m}"))?;
        if let Shape::Circle { .. } = s {
            let back = p.to_circle().ok_or("коло з контуру не вийшло")?;
            let Shape::Circle { c, r: rr } = back else { return Err("не коло".into()) };
            let Shape::Circle { c: c0, r: r0 } = s else { unreachable!() };
            if c.dist(c0) > 1e-9 || (rr - r0).abs() > 1e-9 {
                return Err(format!("коло після to_circle: {c:?} r={rr}"));
            }
        }
        Ok(())
    });
}

/// Ламана, розрізана на шматки, перемішана й частково розвернута, має з'єднатися в один контур тієї самої довжини.
#[test]
fn join_reassembles_shuffled_pieces() {
    check_all(300, |_, r| {
        let n = 3 + r.n(8);
        let closed = r.coin();
        let v: Vec<Vertex> = (0..n).map(|_| Vertex { p: r.p(40.0), bulge: if r.coin() { 0.0 } else { r.r(-0.8, 0.8) } }).collect();
        let whole = Shape::Path { v: v.clone(), closed };
        let segs = if closed { n } else { n - 1 };
        let mut pieces: Vec<Shape> = vec![];
        let mut i = 0;
        while i < segs {
            let len = (1 + r.n(3)).min(segs - i);
            let k = (i + len).min(segs);
            let mut pv: Vec<Vertex> = (i..=k).map(|j| v[j % n]).collect();
            let last = pv.len() - 1;
            pv[last].bulge = 0.0;
            if pv.len() >= 2 && pv[0].p.dist(pv[last].p) > 1e-9 {
                pieces.push(Shape::Path { v: pv, closed: false });
            }
            i = k;
        }
        if pieces.is_empty() {
            return Ok(());
        }
        for p in pieces.iter_mut() {
            if r.coin() {
                *p = p.reversed();
            }
        }
        for j in (1..pieces.len()).rev() {
            pieces.swap(j, r.n(j + 1));
        }
        let mut d = Document::default();
        let layer = d.layer("Різ");
        d.objects = pieces.into_iter().map(|shape| Object::new(layer, shape)).collect();
        let sel: Vec<usize> = (0..d.objects.len()).collect();
        let e = ok(join(&d, &sel, 1e-6));
        if e.doc.objects.len() != 1 {
            return Err(format!("очікувався 1 контур, вийшло {} (закритий={closed})", e.doc.objects.len()));
        }
        rel(e.doc.objects[0].shape.length(), whole.length(), 1e-7).map_err(|m| format!("довжина: {m}"))?;
        let got_closed = e.doc.objects[0].shape.is_closed();
        if closed != got_closed {
            return Err(format!("замкненість: очікувано {closed}, отримано {got_closed}"));
        }
        Ok(())
    });
}

#[test]
fn explode_keeps_total_length() {
    check_all(300, |_, r| {
        let (d, sel) = gen_doc(r);
        let e = ok(explode(&d, &sel));
        rel(total_len(&e.doc, 1e-3), total_len(&d, 1e-3), 1e-6).map_err(|m| format!("довжина: {m}"))
    });
}

// ---------- крайні випадки ----------

#[test]
fn empty_and_degenerate_inputs() {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    assert_eq!(selection_bounds(&d, &[]), None);
    assert!(move_by(&d, &[], pt(5.0, 5.0)).is_ok());
    assert!(rotate(&d, &[], 1.0, pt(0.0, 0.0)).is_ok());
    assert!(join(&d, &[], 0.1).is_ok());
    assert!(place(&d, &[], (Anchor::Min, Anchor::Min), pt(1.0, 1.0)).is_ok());
    assert!(array_grid(&d, &[], 2, 2, pt(1.0, 1.0)).is_ok());
    assert!(mirror(&d, &[], pt(1.0, 1.0), pt(1.0, 1.0)).is_err());
    d.objects.push(Object::new(layer, Shape::Line { a: pt(1.0, 1.0), b: pt(1.0, 1.0) }));
    assert!(scale(&d, &[0], 0.0, 1.0, pt(0.0, 0.0)).is_err(), "нульовий масштаб має бути помилкою");
    assert!(move_by(&d, &[0], pt(f64::NAN, 0.0)).is_err());
    assert!(rotate(&d, &[0], f64::INFINITY, pt(0.0, 0.0)).is_err());
    // одна точка: рамка вироджена, розмір задати не можна
    assert!(resize(&d, &[0], Some(10.0), None, (Anchor::Min, Anchor::Min), false).is_err());
    // відсутні номери у виборі ігноруються
    let e = ok(move_by(&d, &[0, 99], pt(1.0, 0.0)));
    assert_eq!(e.sel, vec![0]);
}

#[test]
fn huge_and_tiny_coordinates() {
    check_all(150, |_, r| {
        let (mut d, sel) = gen_doc(r);
        let big = 1e6;
        let pos = [big, 1e-6];
        let s = pos[r.n(2)];
        // масштабуємо фігури до цього порядку: довжина має лишитися пропорційною
        let e = ok(scale(&d, &sel, s, s, pt(0.0, 0.0)));
        rel(total_len(&e.doc, 1e-3), s * total_len(&d, 1e-3), 1e-4).map_err(|m| format!("масштаб {s}: {m}"))?;
        d = e.doc;
        let e2 = ok(move_by(&d, &sel, pt(1e6, -1e6)));
        rel(total_len(&e2.doc, 1e-3), total_len(&d, 1e-3), 1e-4).map_err(|m| format!("зсув: {m}"))
    });
}

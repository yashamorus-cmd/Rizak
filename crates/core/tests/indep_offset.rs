//! Незалежна перевірка відступу, поправки на ширину різу та булевих операцій. Відстані, площі й належність точок
//! рахуємо самі, по власній дискретизації фігур; функцій ядра для перевірки не беремо.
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
fn seg_dist(p: P, a: P, b: P) -> f64 {
    let (d, e) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let l2 = d.0 * d.0 + d.1 * d.1;
    let t = if l2 > 0.0 { ((e.0 * d.0 + e.1 * d.1) / l2).clamp(0.0, 1.0) } else { 0.0 };
    dist(p, (a.0 + d.0 * t, a.1 + d.1 * t))
}
/// Відстань від точки до ламаної (власний розрахунок).
fn to_curve(p: P, pts: &[P]) -> f64 {
    pts.windows(2).map(|w| seg_dist(p, w[0], w[1])).fold(f64::INFINITY, f64::min)
}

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

fn curve(c: P, u: P, v: P, a0: f64, sw: f64, step: f64) -> Vec<P> {
    let n = ((sw.abs() / step).ceil() as usize).max(2);
    (0..=n)
        .map(|i| {
            let t = a0 + sw * i as f64 / n as f64;
            (c.0 + u.0 * t.cos() + v.0 * t.sin(), c.1 + u.1 * t.cos() + v.1 * t.sin())
        })
        .collect()
}

/// (точки, замкнена) — власна дискретизація; замкнений контур закінчується першою точкою.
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

fn area(pts: &[P]) -> f64 {
    (pts.windows(2).map(|w| w[0].0 * w[1].1 - w[1].0 * w[0].1).sum::<f64>() / 2.0).abs()
}
/// Парність перетинів променем: точка всередині полігону (ламана з замиканням).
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
/// Чи точка близько до межі (її не перевіряємо, щоб не ловити похибку дискретизації).
fn near_edge(poly: &[P], p: P, eps: f64) -> bool {
    to_curve(p, poly) < eps
}

/// Площа області, заданої замкненими контурами без перетинів: контур усередині парного числа інших — матеріал, непарного — отвір.
fn region_area(loops: &[Vec<P>]) -> f64 {
    loops
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let depth = loops.iter().enumerate().filter(|(j, o)| *j != i && inside(o, l[0])).count();
            let s = if depth % 2 == 0 { 1.0 } else { -1.0 };
            s * area(l)
        })
        .sum()
}
fn closed_loops(d: &Document, step: f64) -> Vec<Vec<P>> {
    d.objects.iter().filter_map(|o| {
        let (p, closed) = samples(&o.shape, step);
        closed.then_some(p)
    }).collect()
}
fn all_pts(d: &Document, step: f64) -> Vec<P> {
    d.objects.iter().flat_map(|o| samples(&o.shape, step).0).collect()
}
fn wrap(objects: Vec<Object>) -> Document {
    Document { layers: vec![], objects }
}
fn doc_of(shapes: Vec<Shape>) -> Document {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    d.objects = shapes.into_iter().map(|shape| Object::new(layer, shape)).collect();
    d
}
fn rel(a: f64, b: f64, tol: f64) -> Result<(), String> {
    if (a - b).abs() <= tol * (1.0 + a.abs().max(b.abs())) { Ok(()) } else { Err(format!("очікувано {b}, отримано {a}")) }
}

/// Прості, без самоперетинів фігури: зірчасті многокутники, кола, прямокутники, заокруглені прямокутники.
fn gen_simple(r: &mut Rng) -> Shape {
    match r.n(4) {
        0 => {
            let n = 3 + r.n(9);
            let mut angles: Vec<f64> = (0..n).map(|i| TAU * (i as f64 + r.r(0.1, 0.9)) / n as f64).collect();
            angles.sort_by(f64::total_cmp);
            let c = pt(r.r(-20.0, 20.0), r.r(-20.0, 20.0));
            let v = angles.iter().map(|&a| Vertex { p: c + Pt::polar(a) * r.r(5.0, 25.0), bulge: 0.0 }).collect();
            Shape::Path { v, closed: true }
        }
        1 => Shape::Circle { c: pt(r.r(-20.0, 20.0), r.r(-20.0, 20.0)), r: r.r(2.0, 30.0) },
        2 => {
            let a = pt(r.r(-20.0, 0.0), r.r(-20.0, 0.0));
            Shape::rect(a, a + pt(r.r(4.0, 40.0), r.r(4.0, 40.0))).unwrap()
        }
        _ => {
            let a = pt(r.r(-20.0, 0.0), r.r(-20.0, 0.0));
            let (w, h) = (r.r(6.0, 40.0), r.r(6.0, 40.0));
            Shape::rounded_rect(a, a + pt(w, h), r.r(0.5, w.min(h) / 2.0)).unwrap()
        }
    }
}

fn check_all(cases: usize, mut f: impl FnMut(usize, &mut Rng) -> Result<(), String>) {
    let mut r = Rng(0x0FF5_E701);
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

// ---------- відступ ----------

fn offset_opts(distance: f64) -> OffsetOptions {
    OffsetOptions { distance, ..OffsetOptions::default() }
}

/// Кожна точка результату лежить на відстані |d| від початкового контуру: це означення відступу.
#[test]
fn offset_points_lie_at_exact_distance() {
    check_all(200, |_, r| {
        let s = gen_simple(r);
        let d = if r.coin() { r.r(0.1, 4.0) } else { -r.r(0.1, 4.0) };
        let doc = doc_of(vec![s.clone()]);
        let Ok(out) = offset(&doc, &[0], 0, &offset_opts(d)) else { return Ok(()) };
        let (orig, _) = samples(&s, 0.01);
        for o in &out.objects {
            let (pts, _) = samples(&o.shape, 0.01);
            for &p in &pts {
                let e = to_curve(p, &orig);
                if (e - d.abs()).abs() > 2e-3 {
                    return Err(format!("d={d}: точка {p:?} від контуру на {e}"));
                }
            }
        }
        Ok(())
    });
}

/// Площа відступу коло й прямокутника — за формулою.
#[test]
fn offset_area_matches_formula() {
    check_all(400, |_, r| {
        let rad = r.r(2.0, 30.0);
        let d = r.r(0.05, 5.0);
        let out = offset(&doc_of(vec![Shape::Circle { c: pt(0.0, 0.0), r: rad }]), &[0], 0, &offset_opts(d)).map_err(|e| e.to_string())?;
        rel(region_area(&closed_loops(&wrap(out.objects.clone()), 0.002)), PI * (rad + d).powi(2), 2e-4).map_err(|m| format!("коло наружу: {m}"))?;
        let inward = r.r(0.05, rad * 0.9);
        let out = offset(&doc_of(vec![Shape::Circle { c: pt(0.0, 0.0), r: rad }]), &[0], 0, &offset_opts(-inward)).map_err(|e| e.to_string())?;
        rel(region_area(&closed_loops(&wrap(out.objects.clone()), 0.002)), PI * (rad - inward).powi(2), 2e-4).map_err(|m| format!("коло всередину: {m}"))?;
        let (w, h) = (r.r(5.0, 50.0), r.r(5.0, 50.0));
        let rect = Shape::rect(pt(0.0, 0.0), pt(w, h)).unwrap();
        let out = offset(&doc_of(vec![rect.clone()]), &[0], 0, &offset_opts(d)).map_err(|e| e.to_string())?;
        rel(region_area(&closed_loops(&wrap(out.objects.clone()), 0.002)), w * h + 2.0 * d * (w + h) + PI * d * d, 2e-4).map_err(|m| format!("прямокутник наружу: {m}"))?;
        let e = r.r(0.05, w.min(h) / 2.0 - 0.01);
        let out = offset(&doc_of(vec![rect]), &[0], 0, &offset_opts(-e)).map_err(|e| e.to_string())?;
        rel(region_area(&closed_loops(&wrap(out.objects.clone()), 0.002)), (w - 2.0 * e) * (h - 2.0 * e), 2e-4).map_err(|m| format!("прямокутник всередину: {m}"))
    });
}

/// Наружу, а потім усередину на ту саму відстань — повертає вихідну опуклу фігуру.
#[test]
fn offset_out_then_in_returns_convex_shape() {
    check_all(300, |_, r| {
        let n = 3 + r.n(7);
        let mut pts: Vec<P> = (0..n).map(|_| (r.r(-30.0, 30.0), r.r(-30.0, 30.0))).collect();
        // опукла оболонка Андрю
        pts.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let cross = |o: P, a: P, b: P| (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0);
        let mut h: Vec<P> = vec![];
        for pass in 0..2 {
            let start = h.len();
            let it: Box<dyn Iterator<Item = &P>> = if pass == 0 { Box::new(pts.iter()) } else { Box::new(pts.iter().rev()) };
            for &p in it {
                while h.len() >= start + 2 && cross(h[h.len() - 2], h[h.len() - 1], p) <= 1e-6 {
                    h.pop();
                }
                h.push(p);
            }
            h.pop();
        }
        if h.len() < 3 || region_area(&[h.clone()]).abs() < 50.0 {
            return Ok(());
        }
        let d = r.r(0.2, 3.0);
        let shape = Shape::Path { v: h.iter().map(|&p| Vertex { p: pt(p.0, p.1), bulge: 0.0 }).collect(), closed: true };
        let doc = doc_of(vec![shape]);
        let out = offset(&doc, &[0], 0, &offset_opts(d)).map_err(|e| e.to_string())?;
        let back_doc = Document { layers: doc.layers.clone(), objects: out.objects.clone() };
        let back = offset(&back_doc, &(0..out.objects.len()).collect::<Vec<_>>(), 0, &offset_opts(-d)).map_err(|e| e.to_string())?;
        let orig = samples(&doc.objects[0].shape, 0.002).0;
        let got = all_pts(&wrap(back.objects.clone()), 0.002);
        if got.is_empty() {
            return Err("назад нічого не вийшло".into());
        }
        for p in &got {
            let e = to_curve(*p, &orig);
            if e > 2e-3 {
                return Err(format!("точка {p:?} від початкового контуру на {e} (d={d})"));
            }
        }
        Ok(())
    });
}

/// Кілька проходів: кола з радіусами r + d + i·step.
#[test]
fn offset_passes_give_concentric_rings() {
    check_all(200, |_, r| {
        let rad = r.r(5.0, 20.0);
        let (d, step, passes) = (r.r(0.2, 2.0), r.r(0.2, 2.0), 1 + r.n(4));
        let o = OffsetOptions { distance: d, passes, step, ..OffsetOptions::default() };
        let out = offset(&doc_of(vec![Shape::Circle { c: pt(0.0, 0.0), r: rad }]), &[0], 0, &o).map_err(|e| e.to_string())?;
        if out.objects.len() != passes {
            return Err(format!("кілець {}, очікувано {passes}", out.objects.len()));
        }
        let mut radii: Vec<f64> = out.objects.iter().map(|o| match o.shape {
            Shape::Circle { r, .. } => r,
            _ => f64::NAN,
        }).collect();
        radii.sort_by(f64::total_cmp);
        for (i, rr) in radii.iter().enumerate() {
            rel(*rr, rad + d + step * i as f64, 1e-5).map_err(|m| format!("кільце {i}: {m}"))?;
        }
        Ok(())
    });
}

/// Регіон із отвором: зовнішній контур і отвір рухаються назустріч, площа — за формулою.
#[test]
fn region_offset_with_hole_matches_formula() {
    check_all(300, |_, r| {
        let (w, h) = (r.r(30.0, 60.0), r.r(30.0, 60.0));
        let hole_r = r.r(2.0, 8.0);
        let c = pt(w / 2.0, h / 2.0);
        let rect = Shape::rect(pt(0.0, 0.0), pt(w, h)).unwrap();
        let hole = Shape::Circle { c, r: hole_r };
        let doc = doc_of(vec![rect, hole]);
        let d = r.r(0.1, hole_r * 0.8);
        let o = OffsetOptions { region: true, ..offset_opts(d) };
        let out = offset(&doc, &[0, 1], 0, &o).map_err(|e| e.to_string())?;
        let got = region_area(&closed_loops(&wrap(out.objects.clone()), 0.002));
        // зовнішні кути круглі: площа w·h + 2d(w+h) + πd²
        rel(got, w * h + 2.0 * d * (w + h) + PI * d * d - PI * (hole_r - d).powi(2), 3e-4).map_err(|m| format!("наружу, d={d}: {m}"))?;
        // отвір, що виріс, має лишатися всередині: інакше формула неправильна (регіон розпадається)
        let limit = w.min(h) / 2.0 - 1.0;
        let e = r.r(0.1, (limit - hole_r).max(0.2));
        if hole_r + 2.0 * e >= w.min(h) / 2.0 - 0.5 {
            return Ok(());
        }
        let o = OffsetOptions { region: true, ..offset_opts(-e) };
        let out = offset(&doc, &[0, 1], 0, &o).map_err(|e| e.to_string())?;
        let got = region_area(&closed_loops(&wrap(out.objects.clone()), 0.002));
        rel(got, (w - 2.0 * e) * (h - 2.0 * e) - PI * (hole_r + e).powi(2), 3e-4).map_err(|m| format!("всередину, e={e}: {m}"))
    });
}

/// Відстань і кути незамкненої лінії: з одного боку — паралельна на відстані d.
#[test]
fn open_polyline_offset_is_parallel_at_distance() {
    check_all(300, |_, r| {
        let n = 2 + r.n(5);
        let v: Vec<Vertex> = (0..n).map(|i| Vertex { p: pt(i as f64 * r.r(5.0, 15.0), r.r(-10.0, 10.0)), bulge: 0.0 }).collect();
        let s = Shape::Path { v, closed: false };
        let d = r.r(0.2, 4.0);
        let out = offset(&doc_of(vec![s.clone()]), &[0], 0, &offset_opts(d)).map_err(|e| e.to_string())?;
        let orig = samples(&s, 0.002).0;
        for o in &out.objects {
            for p in samples(&o.shape, 0.002).0 {
                let e = to_curve(p, &orig);
                if (e - d).abs() > 2e-3 {
                    return Err(format!("точка {p:?} від лінії на {e}, d={d}"));
                }
            }
        }
        Ok(())
    });
}

// ---------- ширина різу ----------

/// Зовнішній контур більшає на w/2, отвір меншає на w/2: перевіряємо радіуси кіл і площу з отвором.
#[test]
fn kerf_grows_outer_and_shrinks_hole_by_half_width() {
    check_all(300, |_, r| {
        let (big, small) = (r.r(15.0, 40.0), r.r(2.0, 10.0));
        let w = r.r(0.1, 3.0);
        let mut d = Document::default();
        let layer = d.layer("Різ");
        d.objects = vec![Object::new(layer, Shape::Circle { c: pt(0.0, 0.0), r: big }), Object::new(layer, Shape::Circle { c: pt(0.0, 0.0), r: small })];
        let parts = split_parts(&d, &[true]);
        let (k, st) = kerf(&d, &parts, w, 1e-3).map_err(|e| e.to_string())?;
        let mut radii: Vec<f64> = k.objects.iter().filter_map(|o| match o.shape {
            Shape::Circle { r, .. } => Some(r),
            _ => None,
        }).collect();
        radii.sort_by(f64::total_cmp);
        if radii.len() != 2 {
            return Err(format!("кіл {} (stats {st:?})", radii.len()));
        }
        rel(radii[1], big + w / 2.0, 1e-6).map_err(|m| format!("зовнішнє: {m}"))?;
        rel(radii[0], small - w / 2.0, 1e-6).map_err(|m| format!("отвір: {m}"))
    });
}

/// Отвір менший за ширину різу зникає й лічиться.
#[test]
fn kerf_removes_hole_smaller_than_width() {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    d.objects = vec![Object::new(layer, Shape::rect(pt(0.0, 0.0), pt(50.0, 40.0)).unwrap()), Object::new(layer, Shape::Circle { c: pt(25.0, 20.0), r: 0.4 })];
    let parts = split_parts(&d, &[true]);
    let (k, st) = kerf(&d, &parts, 1.0, 1e-3).unwrap();
    assert_eq!(st.vanished, 1, "{st:?}");
    assert_eq!(k.objects.len(), 1, "отвір має зникнути, лишилось {}", k.objects.len());
}

/// Прямокутник із отвором: зовнішній ріжемо на w/2 назовні, отвір на w/2 всередину — перевіряємо площу мережі.
#[test]
fn kerf_area_of_rect_with_hole() {
    check_all(200, |_, r| {
        let (w, h, hr) = (r.r(30.0, 60.0), r.r(30.0, 60.0), r.r(3.0, 9.0));
        let width = r.r(0.1, 2.0);
        let mut d = Document::default();
        let layer = d.layer("Різ");
        d.objects = vec![
            Object::new(layer, Shape::rect(pt(0.0, 0.0), pt(w, h)).unwrap()),
            Object::new(layer, Shape::Circle { c: pt(w / 2.0, h / 2.0), r: hr }),
        ];
        let parts = split_parts(&d, &[true]);
        let (k, _) = kerf(&d, &parts, width, 1e-3).map_err(|e| e.to_string())?;
        let hh = width / 2.0;
        let got = region_area(&closed_loops(&k, 0.002));
        // зовнішній прямокутник на hh назовні (з круглими кутами), отвір на hh менший
        rel(got, w * h + 2.0 * hh * (w + h) + PI * hh * hh - PI * (hr - hh).powi(2), 3e-4).map_err(|m| format!("площа: {m}"))
    });
}

// ---------- булеві операції ----------

fn bool_membership(a: &[Vec<P>], b: &[Vec<P>], op: BoolOp, p: P) -> bool {
    let (ia, ib) = (a.iter().filter(|l| inside(l, p)).count() % 2 == 1, b.iter().filter(|l| inside(l, p)).count() % 2 == 1);
    match op {
        BoolOp::Unite => ia || ib,
        BoolOp::Intersect => ia && ib,
        BoolOp::Subtract => ia && !ib,
        BoolOp::Exclude => ia != ib,
    }
}

/// Площа(A∪B) + площа(A∩B) = площа(A) + площа(B); точки результату збігаються з означенням операції.
#[test]
fn boolean_area_identity_and_membership() {
    check_all(120, |_, r| {
        let (sa, sb) = (gen_simple(r), gen_simple(r));
        let doc = doc_of(vec![sa.clone(), sb.clone()]);
        let la = vec![samples(&sa, 0.005).0];
        let lb = vec![samples(&sb, 0.005).0];
        let (aa, ab) = (area(&la[0]), area(&lb[0]));
        let mut union_area = 0.0;
        let mut inter_area = 0.0;
        for op in [BoolOp::Unite, BoolOp::Intersect, BoolOp::Subtract, BoolOp::Exclude] {
            let Ok(out) = boolean(&doc, &[0], &[1], op, 0, 1e-3) else { continue };
            let res = closed_loops(&wrap(out.objects.clone()), 0.005);
            // точки для перевірки: випадкові, але далеко від меж
            for _ in 0..25 {
                let p = (r.r(-50.0, 50.0), r.r(-50.0, 50.0));
                if la.iter().chain(&lb).chain(&res).any(|l| near_edge(l, p, 1e-3)) {
                    continue;
                }
                let want = bool_membership(&la, &lb, op, p);
                let got = res.iter().filter(|l| inside(l, p)).count() % 2 == 1;
                if want != got {
                    return Err(format!("{op:?}: точка {p:?} має бути {want}, а в результаті {got}"));
                }
            }
            match op {
                BoolOp::Unite => union_area = region_area(&res),
                BoolOp::Intersect => inter_area = region_area(&res),
                _ => {}
            }
        }
        if union_area != 0.0 || inter_area != 0.0 {
            rel(union_area + inter_area, aa + ab, 5e-4).map_err(|m| format!("площа(A∪B)+площа(A∩B): {m}"))?;
        }
        Ok(())
    });
}

// ---------- крайні випадки ----------

#[test]
fn offset_rejects_bad_input_without_panic() {
    let doc = doc_of(vec![Shape::Circle { c: pt(0.0, 0.0), r: 10.0 }]);
    assert!(offset(&doc, &[0], 0, &offset_opts(0.0)).is_err());
    assert!(offset(&doc, &[0], 0, &offset_opts(f64::NAN)).is_err());
    assert!(offset(&doc, &[0], 0, &offset_opts(1e9)).is_err());
    assert!(offset(&doc, &[0], 7, &offset_opts(1.0)).is_err());
    // порожнє креслення без шарів: або порожній результат, або помилка номера шару — але не паніка
    let empty = Document::default();
    if let Ok(e) = offset(&empty, &[], 0, &offset_opts(1.0)) {
        assert!(e.objects.is_empty());
    }
    let one = doc_of(vec![Shape::Line { a: pt(1.0, 1.0), b: pt(1.0, 1.0) }]);
    let _ = offset(&one, &[0], 0, &offset_opts(1.0));
}

#[test]
fn offset_tiny_and_huge_sizes() {
    let big = doc_of(vec![Shape::Circle { c: pt(0.0, 0.0), r: 1e6 }]);
    let o = offset(&big, &[0], 0, &offset_opts(1.0)).unwrap();
    rel(region_area(&closed_loops(&wrap(o.objects.clone()), 0.0005)), PI * (1e6 + 1.0f64).powi(2), 1e-4).unwrap();
    let tiny = doc_of(vec![Shape::Circle { c: pt(0.0, 0.0), r: 1e-6 }]);
    let t = offset(&tiny, &[0], 0, &offset_opts(0.001));
    let _ = t;
}

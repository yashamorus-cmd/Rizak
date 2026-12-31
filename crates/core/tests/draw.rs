//! Готові фігури: розміри й площі за формулами, а не «схоже на правду».
use rizak_core::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() < tol, "{a} != {b}");
}
/// Площа замкненої фігури за ламаною з дрібним кроком.
fn area(s: &Shape) -> f64 {
    let p = s.flatten(1e-6);
    (p.windows(2).map(|w| w[0].x * w[1].y - w[1].x * w[0].y).sum::<f64>() * 0.5).abs()
}
fn size(s: &Shape) -> (f64, f64) {
    let b = s.bounds().unwrap();
    (b.width(), b.height())
}

#[test]
fn sector_and_segment() {
    for (start, sweep) in [(0.3, 1.0), (2.0, 4.5), (1.0, -2.5), (0.0, PI)] {
        let (c, r) = (pt(3., -2.), 7.);
        let pie = Shape::sector(c, r, start, sweep).unwrap();
        assert!(pie.is_closed());
        near(area(&pie), r * r * f64::abs(sweep) / 2., 1e-3);
        near(pie.length(), 2. * r + r * f64::abs(sweep), 1e-9);
        let cap = Shape::segment(c, r, start, sweep).unwrap();
        near(area(&cap), r * r * (f64::abs(sweep) - f64::abs(sweep).sin()) / 2., 1e-3);
        near(cap.length(), r * f64::abs(sweep) + 2. * r * (f64::abs(sweep) / 2.).sin(), 1e-9);
    }
    // чверть кола в першій чверті: габарит рівно r × r
    assert_eq!(size(&Shape::sector(pt(0., 0.), 5., 0., FRAC_PI_2).unwrap()), (5., 5.));
    assert_eq!(Shape::sector(pt(1., 1.), 2., 0.4, TAU), Some(Shape::Circle { c: pt(1., 1.), r: 2. }));
    assert_eq!(Shape::segment(pt(1., 1.), 2., 0.4, -7.), Some(Shape::Circle { c: pt(1., 1.), r: 2. }));
    for bad in [Shape::sector(pt(0., 0.), 0., 0., 1.), Shape::sector(pt(0., 0.), 1., 0., 0.), Shape::segment(pt(f64::NAN, 0.), 1., 0., 1.), Shape::sector(pt(0., 0.), 1e10, 0., 1.)] {
        assert!(bad.is_none());
    }
}

#[test]
fn slot() {
    let s = Shape::slot(pt(0., 0.), pt(30., 0.), 8.).unwrap();
    assert_eq!(size(&s), (38., 8.));
    near(s.length(), 60. + TAU * 4., 1e-9);
    near(area(&s), 30. * 8. + PI * 16., 1e-3);
    // навскіс: довжина та сама, габарит ширший
    let t = Shape::slot(pt(5., 5.), pt(5. + 18., 5. + 24.), 8.).unwrap();
    near(t.length(), 60. + TAU * 4., 1e-9);
    let (w, h) = size(&t);
    near(w, 18. + 8., 1e-9);
    near(h, 24. + 8., 1e-9);
    assert_eq!(Shape::slot(pt(1., 1.), pt(1., 1.), 6.), Some(Shape::Circle { c: pt(1., 1.), r: 3. }));
    assert!(Shape::slot(pt(0., 0.), pt(1., 0.), 0.).is_none() && Shape::slot(pt(0., 0.), pt(1., 0.), -2.).is_none());
}

#[test]
fn spiral_follows_the_formula() {
    for (r0, r1, turns, start) in [(0., 50., 5., 0.), (10., 40., 2.5, 1.0), (30., 5., -3., 0.5), (2., 3., 0.2, 0.)] {
        let c = pt(7., -3.);
        let s = Shape::spiral(c, r0, r1, turns, start).unwrap();
        let (a, b) = s.ends().unwrap();
        assert!(a.dist(c + Pt::polar(start) * r0) < 1e-9 && b.dist(c + Pt::polar(start + turns * TAU) * r1) < 1e-9);
        // кожна точка кривої — на своєму радіусі: кут набігає вздовж лінії
        let (mut angle, mut last, mut worst) = (0.0, start, 0f64);
        for p in s.flatten(1e-4).into_iter().filter(|p| p.dist(c) > 1e-6) {
            let now = (p - c).angle();
            angle += (now - last + PI).rem_euclid(TAU) - PI;
            last = now;
            worst = worst.max((p.dist(c) - (r0 + (r1 - r0) * angle / (turns * TAU))).abs());
        }
        assert!(worst < 1e-4, "відхилення від спіралі {worst} мм");
        near(angle, turns * TAU, 1e-6);
    }
    for bad in [Shape::spiral(pt(0., 0.), 0., 0., 3., 0.), Shape::spiral(pt(0., 0.), 1., 5., 0., 0.), Shape::spiral(pt(0., 0.), 1., 5., 1e6, 0.), Shape::spiral(pt(0., 0.), -1., 5., 2., 0.), Shape::spiral(pt(0., 0.), 1., f64::INFINITY, 2., 0.)] {
        assert!(bad.is_none());
    }
}

#[test]
fn freehand_drops_jitter_and_stays_within_tolerance() {
    // тремтлива пряма — один відрізок
    let shaky: Vec<Pt> = (0..=200).map(|i| pt(i as f64 * 0.5, if i % 2 == 0 { 0.02 } else { -0.02 })).collect();
    let line = Shape::freehand(&shaky, 0.05, true).unwrap();
    assert!(matches!(line, Shape::Line { .. }));
    assert_eq!(line.ends(), Some((shaky[0], shaky[200])));
    // кут лишається кутом, жодна вихідна точка не далі за допуск
    let corner: Vec<Pt> = (0..=50).map(|i| pt(i as f64, 0.)).chain((1..=50).map(|i| pt(50., i as f64))).collect();
    assert_eq!(Shape::freehand(&corner, 0.1, false).unwrap(), Shape::Path { v: [pt(0., 0.), pt(50., 0.), pt(50., 50.)].map(|p| Vertex { p, bulge: 0.0 }).to_vec(), closed: false });
    // пів кола від руки: плавна крива в межах допуску від справжнього кола, і точок стало набагато менше
    let arc: Vec<Pt> = (0..=400).map(|i| Pt::polar(PI * i as f64 / 400.) * 40.).collect();
    let smooth = Shape::freehand(&arc, 0.05, true).unwrap();
    let Shape::Spline(sp) = &smooth else { panic!() };
    assert!(sp.ctrl().len() < 300, "із 401 точки лишилася мала частка");
    assert!(smooth.flatten(1e-3).iter().all(|p| (p.len() - 40.).abs() < 0.06));
    let rough = Shape::freehand(&arc, 0.05, false).unwrap();
    assert!(arc.iter().all(|p| nearest(&rough, *p).unwrap().dist <= 0.05 + 1e-9));
    // сміття на вході
    assert!(Shape::freehand(&[], 0.1, true).is_none() && Shape::freehand(&[pt(1., 1.), pt(1., 1.)], 0.1, true).is_none());
    assert!(Shape::freehand(&[pt(0., 0.), pt(f64::NAN, 1.)], 0.1, true).is_none() && Shape::freehand(&[pt(0., 0.), pt(1., 1.)], f64::NAN, true).is_none());
}

#[test]
fn gear_has_the_right_teeth() {
    for (m, z, alpha) in [(2.0, 20usize, 20.0), (1.0, 12, 20.0), (3.0, 45, 14.5), (0.5, 100, 25.0)] {
        let c = pt(11., -4.);
        let g = Shape::gear(c, m, z, alpha).unwrap();
        assert!(g.is_closed());
        let (pitch, tip, root) = (m * z as f64 / 2., m * z as f64 / 2. + m, m * z as f64 / 2. - 1.25 * m);
        let poly = g.flatten(1e-5);
        let radii: Vec<f64> = poly.iter().map(|p| p.dist(c)).collect();
        assert!(radii.iter().all(|r| *r > root - 1e-4 && *r < tip + 1e-9), "усе між колом западин і колом вершин");
        near(radii.iter().copied().fold(0.0, f64::max), tip, 1e-9);
        near(radii.iter().copied().fold(f64::MAX, f64::min), root, 1e-4);
        // на ділильному колі зуб і западина однакові: 2z перетинів через рівні кути π/z
        let mut cross: Vec<f64> = poly
            .windows(2)
            .filter(|w| (w[0].dist(c) - pitch) * (w[1].dist(c) - pitch) < 0.0)
            .map(|w| {
                let k = (pitch - w[0].dist(c)) / (w[1].dist(c) - w[0].dist(c));
                (w[0] + (w[1] - w[0]) * k - c).angle().rem_euclid(TAU)
            })
            .collect();
        cross.sort_by(f64::total_cmp);
        assert_eq!(cross.len(), 2 * z, "m={m} z={z}");
        for i in 0..cross.len() {
            let gap = (cross[(i + 1) % cross.len()] - cross[i]).rem_euclid(TAU);
            near(gap, PI / z as f64, 1e-3 / pitch); // до 0,001 мм по дузі
        }
        // контур не перетинає сам себе: кут навколо центру лише росте
        let mut turn = 0.0;
        for w in poly.windows(2) {
            let d = ((w[1] - c).angle() - (w[0] - c).angle() + PI).rem_euclid(TAU) - PI;
            assert!(d > -1e-9, "крок назад {d}");
            turn += d;
        }
        near(turn, TAU, 1e-6);
        // одна деталь без дефектів
        let mut d = Document::default();
        let layer = d.layer("Різ");
        d.objects.push(Object::new(layer, g));
        assert_eq!(split_parts(&d, &[true]).parts.len(), 1);
    }
    // евольвента справжня: кожна точка бічної поверхні зуба — на своєму місці до 0,0001 мм
    for (m, z, alpha) in [(2.0, 20usize, 20f64), (5.0, 9, 20.0), (1.5, 60, 14.5)] {
        let (pitch, zf) = (m * z as f64 / 2., z as f64);
        let (base, tip, a) = (pitch * alpha.to_radians().cos(), pitch + m, alpha.to_radians());
        let half = PI / (2. * zf) + a.tan() - a;
        let side: Vec<Pt> = Shape::gear(pt(0., 0.), m, z, alpha).unwrap().flatten(1e-6).into_iter().filter(|p| p.len() > base.max(pitch - 1.25 * m) + 1e-3 && p.len() < tip - 1e-3).collect();
        assert!(side.len() > 20 * z);
        let worst = side.iter().map(|p| {
            let t = ((p.len() / base).powi(2) - 1.).sqrt();
            // кут від осі найближчого зуба
            let from_axis = ((p.angle() + PI / zf).rem_euclid(TAU / zf) - PI / zf).abs();
            p.len() * (from_axis - (half - (t - t.atan()))).abs()
        });
        let worst = worst.fold(0.0, f64::max);
        assert!(worst < 1e-4, "m={m} z={z}: відхилення від евольвенти {worst} мм");
    }
    for bad in [Shape::gear(pt(0., 0.), 2., 3, 20.), Shape::gear(pt(0., 0.), 0., 20, 20.), Shape::gear(pt(0., 0.), 2., 20, 60.), Shape::gear(pt(0., 0.), f64::NAN, 20, 20.), Shape::gear(pt(0., 0.), 2., 1_000_000, 20.)] {
        assert!(bad.is_none());
    }
}

//! Вхід, вихід, перекриття й перемички. Очікування — з формул фігур: сторони квадрата, радіус кола, бісектриса кута.
use rizak_core::*;
use std::f64::consts::{FRAC_1_SQRT_2, PI, TAU};
use std::time::{Duration, Instant};

const OFF: Leads = Leads { lead_in: 0.0, lead_out: 0.0, overlap: 0.0, tabs: 0, tab: 0.0 };

fn near(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() <= eps, "{a} != {b}");
}
fn at(p: Pt, x: f64, y: f64) {
    assert!(p.dist(pt(x, y)) < 1e-9, "{p:?} != ({x}, {y})");
}
fn line(p: &[(f64, f64)]) -> Vec<Pt> {
    p.iter().map(|p| pt(p.0, p.1)).collect()
}
/// Проти годинникової, старт у нижньому лівому куті.
fn square(x: f64, y: f64, a: f64) -> Vec<Pt> {
    line(&[(x, y), (x + a, y), (x + a, y + a), (x, y + a), (x, y)])
}
/// Квадрат 10×10 зі стартом посеред нижньої сторони.
fn from_side() -> Vec<Pt> {
    line(&[(5.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (0.0, 0.0), (5.0, 0.0)])
}
fn circle(x: f64, y: f64, r: f64, n: usize) -> Vec<Pt> {
    (0..=n).map(|i| pt(x, y) + Pt::polar(TAU * (i % n) as f64 / n as f64) * r).collect()
}
fn back(mut p: Vec<Pt>) -> Vec<Pt> {
    p.reverse();
    p
}
fn length(p: &[Pt]) -> f64 {
    p.windows(2).map(|w| w[0].dist(w[1])).sum()
}
fn fence(lines: &[&[Pt]]) -> Fence {
    Fence::new(lines.iter().copied())
}
/// Контур сам на листі.
fn alone(p: &[Pt], hole: bool, l: Leads) -> Led {
    lead(p, hole, &l, &fence(&[p]))
}
fn ends(led: &Led) -> (Pt, Pt) {
    assert_eq!(led.strokes.len(), 1);
    (led.strokes[0][0], *led.strokes[0].last().unwrap())
}
fn untouched(led: &Led, p: &[Pt], tight: bool) {
    assert_eq!((&led.strokes[..], led.tight), (&[p.to_vec()][..], tight));
}

#[test]
fn nothing_to_do() {
    let (s, open) = (square(0.0, 0.0, 10.0), line(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 0.002)]));
    let all = Leads { lead_in: 1.0, lead_out: 1.0, overlap: 1.0, tabs: 2, tab: 1.0 };
    untouched(&alone(&s, false, OFF), &s, false);
    for p in [open, vec![], line(&[(1.0, 1.0)]), line(&[(0.0, 0.0), (5.0, 0.0), (0.0, 0.0)]), line(&[(2.0, 2.0); 6])] {
        untouched(&alone(&p, false, all), &p, false);
    }
    // ширина без кількості нічого не просить
    untouched(&alone(&s, false, Leads { tab: 2.0, ..OFF }), &s, false);
}

#[test]
fn leads_go_into_the_waste() {
    let l = Leads { lead_in: 3.0, lead_out: 2.0, ..OFF };
    for p in [from_side(), back(from_side())] {
        for (hole, y) in [(false, -1.0), (true, 1.0)] {
            let led = alone(&p, hole, l);
            assert!(!led.tight);
            let (a, z) = ends(&led);
            at(a, 5.0, 3.0 * y);
            at(z, 5.0, 2.0 * y);
            assert_eq!(led.strokes[0][1..7], p[..]);
            near(length(&led.strokes[0]), 45.0, 1e-9);
        }
    }
}

#[test]
fn corner_start_goes_along_the_bisector() {
    let l = Leads { lead_in: 3.0, ..OFF };
    for p in [square(0.0, 0.0, 10.0), back(square(0.0, 0.0, 10.0))] {
        for (hole, k) in [(false, -3.0), (true, 3.0)] {
            let led = alone(&p, hole, l);
            assert!(!led.tight);
            at(ends(&led).0, k * FRAC_1_SQRT_2, k * FRAC_1_SQRT_2);
            at(ends(&led).1, 0.0, 0.0);
        }
    }
}

#[test]
fn circle_lead_is_radial() {
    let l = Leads { lead_in: 3.0, lead_out: 1.5, ..OFF };
    for p in [circle(50.0, 20.0, 10.0, 200), back(circle(50.0, 20.0, 10.0, 200))] {
        for (hole, k) in [(false, 1.0), (true, -1.0)] {
            let led = alone(&p, hole, l);
            assert!(!led.tight);
            at(ends(&led).0, 60.0 + 3.0 * k, 20.0);
            at(ends(&led).1, 60.0 + 1.5 * k, 20.0);
        }
    }
}

/// Г-подібна деталь, старт у внутрішньому куті (10, 10): відхід — чверть праворуч угорі.
#[test]
fn inner_corner_of_a_concave_part() {
    let p = line(&[(10.0, 10.0), (10.0, 30.0), (0.0, 30.0), (0.0, 0.0), (30.0, 0.0), (30.0, 10.0), (10.0, 10.0)]);
    for p in [p.clone(), back(p)] {
        let led = alone(&p, false, Leads { lead_in: 4.0, ..OFF });
        assert!(!led.tight);
        at(ends(&led).0, 10.0 + 4.0 * FRAC_1_SQRT_2, 10.0 + 4.0 * FRAC_1_SQRT_2);
        // отвір тієї ж форми: до протилежного кута (0, 0) — 10·√2
        assert!(!alone(&p, true, Leads { lead_in: 14.0, ..OFF }).tight);
        untouched(&alone(&p, true, Leads { lead_in: 14.2, ..OFF }), &p, true);
    }
}

#[test]
fn overlap_passes_the_start() {
    let s = square(0.0, 0.0, 10.0);
    // 2 мм — посеред сторони, 10 — рівно до кута, 13 — за кутом
    for (overlap, x, y) in [(2.0, 2.0, 0.0), (10.0, 10.0, 0.0), (13.0, 10.0, 3.0)] {
        let led = alone(&s, false, Leads { overlap, ..OFF });
        assert!(!led.tight);
        assert_eq!(led.strokes[0][..5], s[..]);
        near(length(&led.strokes[0]), 40.0 + overlap, 1e-9);
        at(ends(&led).1, x, y);
        assert!(led.strokes[0].windows(2).all(|w| w[0].dist(w[1]) > 0.5));
    }
    let led = alone(&s, false, Leads { overlap: 2.0, lead_out: 3.0, ..OFF });
    at(ends(&led).1, 2.0, -3.0);
    for overlap in [40.0, 41.0] {
        untouched(&alone(&s, false, Leads { overlap, ..OFF }), &s, true);
    }
}

#[test]
fn tabs_stand_in_the_middle_of_the_sides() {
    let led = alone(&square(0.0, 0.0, 10.0), false, Leads { tabs: 4, tab: 2.0, ..OFF });
    assert!(!led.tight);
    let want = [
        line(&[(6.0, 0.0), (10.0, 0.0), (10.0, 4.0)]),
        line(&[(10.0, 6.0), (10.0, 10.0), (6.0, 10.0)]),
        line(&[(4.0, 10.0), (0.0, 10.0), (0.0, 6.0)]),
        // через старт контуру — без розриву
        line(&[(0.0, 4.0), (0.0, 0.0), (4.0, 0.0)]),
    ];
    assert_eq!(led.strokes.len(), 4);
    for (got, want) in led.strokes.iter().zip(&want) {
        assert_eq!(got.len(), want.len());
        got.iter().zip(want).for_each(|(g, w)| at(*g, w.x, w.y));
    }
}

#[test]
fn tabs_on_a_circle() {
    let (r, n) = (20.0, 720);
    let p = circle(0.0, 0.0, r, n);
    let total = length(&p);
    near(total, TAU * r, 1e-2);
    for tabs in [1, 2, 3, 7] {
        let led = alone(&p, false, Leads { tabs, tab: 1.5, overlap: 5.0, ..OFF });
        assert!(!led.tight);
        assert_eq!(led.strokes.len(), tabs as usize);
        near(led.strokes.iter().map(|s| length(s)).sum(), total - tabs as f64 * 1.5, 1e-6);
        for k in 0..tabs as usize {
            // проміжок k — між кінцем попереднього проходу й початком цього
            let (from, to) = (*led.strokes[(k + tabs as usize - 1) % tabs as usize].last().unwrap(), led.strokes[k][0]);
            near(from.dist(to), 1.5, 1e-3);
            let angle = TAU * (k as f64 + 0.5) / tabs as f64;
            assert!(((from + to) * 0.5).dist(Pt::polar(angle) * r) < 0.05, "{k} з {tabs}");
        }
    }
}

#[test]
fn tabs_that_do_not_fit() {
    let s = square(0.0, 0.0, 10.0);
    // 40 / 4 = 10: шматок 5 мм дорівнює перемичці — ще можна
    assert_eq!(alone(&s, false, Leads { tabs: 4, tab: 5.0, ..OFF }).strokes.len(), 4);
    for (tabs, tab) in [(4, 5.01), (1, 30.0), (4, 0.0), (4, -1.0), (4, f64::NAN), (u32::MAX, 1e-12)] {
        untouched(&alone(&s, false, Leads { tabs, tab, ..OFF }), &s, true);
    }
    // решта прохання виконується, наче перемичок не просили
    let led = alone(&from_side(), false, Leads { lead_in: 3.0, lead_out: 1.0, overlap: 2.0, tabs: 9, tab: 4.0 });
    assert!(led.tight);
    at(ends(&led).0, 5.0, -3.0);
    at(ends(&led).1, 7.0, -1.0);
}

#[test]
fn every_piece_between_tabs_has_its_own_leads() {
    let l = Leads { lead_in: 3.0, lead_out: 1.0, tabs: 4, tab: 2.0, ..OFF };
    for (hole, k) in [(false, 1.0), (true, -1.0)] {
        let led = alone(&square(0.0, 0.0, 20.0), hole, l);
        assert!(!led.tight);
        assert_eq!(led.strokes.len(), 4);
        // нижня сторона, далі права, верхня, ліва
        let want = [((11.0, -3.0 * k), (20.0 + k, 9.0)), ((20.0 + 3.0 * k, 11.0), (11.0, 20.0 + k)), ((9.0, 20.0 + 3.0 * k), (-k, 11.0)), ((-3.0 * k, 9.0), (9.0, -k))];
        for (s, (a, z)) in led.strokes.iter().zip(want) {
            at(s[0], a.0, a.1);
            at(s[s.len() - 1], z.0, z.1);
            near(length(s), 18.0 + 4.0, 1e-9);
        }
    }
}

#[test]
fn hole_too_small_for_the_lead() {
    let p = circle(0.0, 0.0, 1.0, 64);
    untouched(&alone(&p, true, Leads { lead_in: 3.0, ..OFF }), &p, true);
    // рівно впритул до протилежної стінки — теж ні
    untouched(&alone(&p, true, Leads { lead_in: 2.0, ..OFF }), &p, true);
    assert!(!alone(&p, true, Leads { lead_in: 1.0, ..OFF }).tight);
    // не вміщається лише вхід — вихід лишається
    let led = alone(&p, true, Leads { lead_in: 3.0, lead_out: 0.5, ..OFF });
    assert!(led.tight);
    assert_eq!(led.strokes[0][..65], p[..]);
    at(ends(&led).1, 0.5, 0.0);
}

#[test]
fn neighbour_in_the_way() {
    let (p, l) = (from_side(), Leads { lead_in: 3.0, ..OFF });
    let beside = |gap: f64| square(0.0, -10.0 - gap, 10.0);
    let run = |other: &[Pt]| lead(&p, false, &l, &fence(&[other, &p]));
    untouched(&run(&beside(2.0)), &p, true);
    untouched(&run(&beside(3.0)), &p, true);
    assert!(!run(&beside(3.1)).tight);
    // довга сторона сусіда: його вершини далеко від входу
    untouched(&run(&line(&[(-700.0, -2.0), (700.0, -2.0)])), &p, true);
    // вихід від входу не залежить
    let led = lead(&p, false, &Leads { lead_out: 1.0, ..l }, &fence(&[&p, &beside(2.0)]));
    assert!(led.tight);
    at(ends(&led).0, 5.0, 0.0);
    at(ends(&led).1, 5.0, -1.0);
}

/// Сусід зі спільною стороною: вхід нічого не перетинає, але йде просто в готову деталь.
#[test]
fn common_side_with_a_neighbour() {
    let (p, l) = (from_side(), Leads { lead_in: 3.0, ..OFF });
    let other = square(0.0, -10.0, 10.0);
    untouched(&lead(&p, false, &l, &fence(&[&p, &other])), &p, true);
    // контур у більшому контурі зі спільною стороною — отвір: відхід у нього всередині, а назовні крізь цю сторону вхід не йде
    let sheet = line(&[(-20.0, 0.0), (40.0, 0.0), (40.0, 40.0), (-20.0, 40.0), (-20.0, 0.0)]);
    untouched(&lead(&p, false, &l, &fence(&[&p, &sheet])), &p, true);
    assert!(!lead(&p, true, &l, &fence(&[&p, &sheet])).tight);
}

/// Вісімка: знак площі каже про більшу петлю, а старт — на меншій, де бік протилежний.
#[test]
fn self_crossing_contour_never_gets_a_lead_inside() {
    let p = line(&[(2.0, 1.0), (4.0, 2.0), (-10.0, -5.0), (-10.0, 5.0), (4.0, -2.0), (4.0, 0.0), (2.0, 1.0)]);
    let inside = |q: Pt| p.windows(2).filter(|w| (w[0].y > q.y) != (w[1].y > q.y) && q.x < w[0].x + (w[1].x - w[0].x) * (q.y - w[0].y) / (w[1].y - w[0].y)).count() % 2 == 1;
    for p in [p.clone(), back(p.clone())] {
        for hole in [false, true] {
            let led = alone(&p, hole, Leads { lead_in: 0.3, ..OFF });
            assert!(led.tight || inside(ends(&led).0) == hole);
        }
    }
}

/// Чотири лінії, зшиті з похибкою менш як мікрон: напрям беремо зі сторін, а не з латки між кінцями.
#[test]
fn stitched_contour_with_a_micron_gap() {
    let p = line(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (0.0004, -0.0005)]);
    let led = alone(&p, false, Leads { lead_in: 3.0, lead_out: 3.0, ..OFF });
    assert!(!led.tight);
    for q in [ends(&led).0, ends(&led).1] {
        assert!(q.dist(pt(-3.0 * FRAC_1_SQRT_2, -3.0 * FRAC_1_SQRT_2)) < 2e-3, "{q:?}");
    }
}

#[test]
fn hostile_contours() {
    let twice: Vec<Pt> = square(0.0, 0.0, 10.0).iter().flat_map(|&p| [p; 3]).collect();
    let led = alone(&twice, false, Leads { lead_in: 3.0, overlap: 2.0, ..OFF });
    assert!(!led.tight);
    at(ends(&led).0, -3.0 * FRAC_1_SQRT_2, -3.0 * FRAC_1_SQRT_2);
    near(length(&led.strokes[0]), 45.0, 1e-9);

    // складений у лінію контур: відходу немає ні з якого боку
    let flat = line(&[(0.0, 0.0), (5.0, 0.0), (10.0, 0.0), (0.0, 0.0)]);
    untouched(&alone(&flat, false, Leads { lead_in: 1.0, ..OFF }), &flat, true);

    let far = |k: f64| square(k, -k, k.abs() * 0.5);
    let mut shapes = vec![twice, flat, line(&[(0.0, 0.0), (7.0, 1.0), (3.0, 9.0), (0.0, 0.0)])];
    shapes.extend([1e6, 1e9, 1e15, 1e18, 1e150, 1e300, -1e308].map(far));
    shapes.push(line(&[(0.0, 0.0), (1e-3, 0.0), (1e-3, 1e-3), (0.0, 0.0)]));
    shapes.push(line(&[(-1e308, 0.0), (1e308, 0.0), (0.0, 1e308), (-1e308, 0.0)]));
    let all = fence(&shapes.iter().map(Vec::as_slice).collect::<Vec<_>>());
    for p in &shapes {
        for hole in [false, true] {
            for (size, tabs, tab) in [(3.0, 0, 0.0), (3.0, 3, 1.0), (1e-9, 99, 1e-9), (100.0, 1, 100.0), (f64::INFINITY, 0, 0.0), (f64::NAN, 2, f64::NAN), (-1.0, 2, -1.0)] {
                let led = lead(p, hole, &Leads { lead_in: size, lead_out: size, overlap: size, tabs, tab }, &all);
                assert!(!led.strokes.is_empty());
                assert!(led.strokes.iter().all(|s| s.len() > 1 && s.iter().all(|p| p.x.is_finite() && p.y.is_finite())), "{p:?} {size} {tabs} {tab}");
            }
        }
    }
    // зіпсовані лінії серед перепон не заважають решті
    let bad = [line(&[(f64::NAN, 0.0), (1.0, f64::INFINITY), (2.0, 2.0)]), vec![], line(&[(1.0, 1.0)])];
    let p = from_side();
    assert!(!lead(&p, false, &Leads { lead_in: 3.0, ..OFF }, &fence(&[&bad[0], &bad[1], &p, &bad[2]])).tight);
    alone(&bad[0], false, Leads { lead_in: 3.0, ..OFF });
}

/// Далеко від нуля вхід лишається точним, скільки дозволяє f64.
#[test]
fn far_from_zero() {
    for k in [1e4, -1e6] {
        let p: Vec<Pt> = from_side().iter().map(|&p| p + pt(k, k)).collect();
        let led = alone(&p, false, Leads { lead_in: 3.0, ..OFF });
        assert!(!led.tight);
        assert!(ends(&led).0.dist(pt(k + 5.0, k - 3.0)) < 1e-6);
    }
}

#[test]
fn wrong_numbers_are_refused() {
    let good = Leads { lead_in: 3.0, lead_out: 2.0, overlap: 1.0, tabs: 4, tab: 0.5 };
    assert_eq!((good.check(), OFF.check()), (Ok(()), Ok(())));
    assert_eq!(Leads { lead_in: 100.0, tabs: 99, ..good }.check(), Ok(()));
    let set: [fn(&mut Leads, f64); 4] = [|l, v| l.lead_in = v, |l, v| l.lead_out = v, |l, v| l.overlap = v, |l, v| l.tab = v];
    let mut texts = vec![];
    for f in set {
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.1, 100.1] {
            let mut l = good;
            f(&mut l, v);
            let text = l.check().unwrap_err();
            assert!(text.chars().next().unwrap().is_lowercase());
            texts.push(text);
        }
    }
    texts.dedup();
    // про кожне число — свій текст
    assert_eq!(texts.len(), 4);
    assert!(Leads { tab: 0.0, ..good }.check().is_err());
    assert!(Leads { tabs: 100, ..good }.check().is_err());
}

/// Випадкові опуклі й увігнуті контури: вхід завжди у відході й нічого не перетинає — перевірка повним перебором.
#[test]
fn random_contours_match_brute_force() {
    let mut s: u64 = 5;
    let mut next = || {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 33) as f64 / (1u64 << 31) as f64
    };
    let side = |a: Pt, b: Pt, p: Pt| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    let (mut made, mut refused) = (0, 0);
    for _ in 0..200 {
        // зірчасті багатокутники в сітці 3×3: сусіди то заважають, то ні
        let parts: Vec<Vec<Pt>> = (0..9)
            .map(|i| {
                let (c, n) = (pt((i % 3) as f64 * 20.0, (i / 3) as f64 * 20.0), 5 + (next() * 9.0) as usize);
                let mut p: Vec<Pt> = (0..n).map(|k| c + Pt::polar(TAU * k as f64 / n as f64) * (4.0 + next() * 6.0)).collect();
                p.push(p[0]);
                if next() < 0.5 { back(p) } else { p }
            })
            .collect();
        let all = fence(&parts.iter().map(Vec::as_slice).collect::<Vec<_>>());
        for p in &parts {
            let (hole, size) = (next() < 0.5, 1.0 + next() * 14.0);
            let led = lead(p, hole, &Leads { lead_in: size, ..OFF }, &all);
            let hits = |a: Pt, b: Pt| {
                parts.iter().flat_map(|q| q.windows(2)).filter(|w| side(a, b, w[0]) * side(a, b, w[1]) < 0.0 && side(w[0], w[1], a) * side(w[0], w[1], b) < 0.0).count()
            };
            if led.tight {
                refused += 1;
                untouched(&led, p, true);
                continue;
            }
            made += 1;
            let (a, b) = (led.strokes[0][0], led.strokes[0][1]);
            near(a.dist(b), size, 1e-9);
            assert_eq!(hits(a + (b - a) * 1e-3, b + (a - b) * 1e-3), 0);
            // промінь від кінця входу вбік: непарна кількість перетинів зі своїм контуром — усередині
            let ray = pt(a.x + 1e4, a.y + 1.0);
            let own = p.windows(2).filter(|w| side(a, ray, w[0]) * side(a, ray, w[1]) < 0.0 && side(w[0], w[1], a) * side(w[0], w[1], ray) < 0.0).count();
            assert_eq!(own % 2 == 1, hole);
        }
    }
    assert!(made > 300 && refused > 300, "{made} {refused}");
}

#[test]
fn twenty_thousand_contours() {
    let mut shapes: Vec<Vec<Pt>> = (0..20_000).map(|i| circle((i % 200) as f64 * 12.0, (i / 200) as f64 * 12.0, 4.0, 40)).collect();
    // довга діагональ збоку від деталей: нікому не заважає, але не має розростися на мільйони клітинок
    shapes.push(line(&[(-1200.0, -20.0), (-100.0, 1000.0)]));
    let l = Leads { lead_in: 3.0, lead_out: 2.0, overlap: 1.0, ..OFF };
    for l in [l, Leads { tabs: 3, tab: 0.8, ..l }] {
        let start = Instant::now();
        let all = Fence::new(shapes.iter().map(Vec::as_slice));
        let built = start.elapsed();
        let made: Vec<Led> = shapes[..20_000].iter().map(|p| lead(p, false, &l, &all)).collect();
        println!("20000 контурів, перемичок {}: перепони {built:?}, разом {:?}", l.tabs, start.elapsed());
        assert!(made.iter().all(|m| !m.tight && m.strokes.len() == l.tabs.max(1) as usize));
        let cut: f64 = made[0].strokes.iter().map(|s| length(s)).sum();
        // різ без перемичок, входи й виходи на кожному шматку; перекриття — лише без перемичок
        let want = 8.0 * PI + if l.tabs == 0 { 6.0 } else { 3.0 * (5.0 - 0.8) };
        near(cut, want, 0.05);
        // без оптимізації та на зайнятому процесорі повільніше
        assert!(start.elapsed() < Duration::from_secs(if cfg!(debug_assertions) { 4 } else { 2 }));
    }
}

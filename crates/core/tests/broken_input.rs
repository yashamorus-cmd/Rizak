//! Незвичні, але дозволені креслення, на яких розкладка падала або не закінчувалась.
use rizak_core::*;

fn closed(p: &[[f64; 2]]) -> Shape {
    Shape::Path { v: p.iter().map(|p| Vertex { p: pt(p[0], p[1]), bulge: 0.0 }).collect(), closed: true }
}
fn rect(w: f64, h: f64) -> Shape {
    closed(&[[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]])
}
fn doc(shapes: Vec<Shape>) -> Document {
    let mut d = Document::default();
    let layer = d.layer("Різ");
    d.objects = shapes.into_iter().map(|shape| Object { layer, shape, groups: vec![] }).collect();
    d
}

/// Деталь рівно на межі допуску: перевірка розміру казала «вміщається», а пошук місця через округлення — «ні»,
/// і нові порожні аркуші додавалися, доки не скінчиться пам'ять.
#[test]
fn part_at_the_limit_of_the_sheet() {
    const TOUCH: f64 = 1e-7;
    let mut found = 0;
    for i in 0..400 {
        let (width, gap) = (100.0 + i as f64, 0.1 + i as f64 * 0.013);
        let w = width + TOUCH;
        if (width + gap) - (w + gap) >= -TOUCH {
            continue;
        }
        found += 1;
        let d = doc(vec![rect(w, 20.0)]);
        let o = NestOptions { width, height: 50.0, margin: 0.0, gap, turns: Turns::None, seconds: 0.1, ..NestOptions::default() };
        let n = nest(&d, &split_parts(&d, &[]), &o, |_| true).unwrap();
        assert_eq!((n.placed.len(), n.sheets.len(), n.too_big.len()), (1, 1, 0), "{width} {gap}");
    }
    assert!(found > 10, "{found}");
}

/// Голка завдовжки в кілометр і тонша за мікрон: після повороту округлення міняє знак її площі, і матеріал ставав отвором.
#[test]
fn needle_thinner_than_rounding() {
    for i in 1..40 {
        let (len, thick) = (1e6 + i as f64 * 1234.567, i as f64 * 2e-12);
        let needle = closed(&[[0.0, 0.0], [len, 0.0], [len - 5e-7, thick + 4e-12]]);
        let ell = closed(&[[0.0, 10.0], [9e5, 10.0], [9e5, 2e5], [2e5, 2e5], [2e5, 9e5], [0.0, 9e5]]);
        let d = doc(vec![needle, ell]);
        let o = NestOptions { width: 3e6, height: 3e6, turns: Turns::Step(7.0), seconds: 0.2, ..NestOptions::default() };
        let n = nest(&d, &split_parts(&d, &[]), &o, |_| true).unwrap();
        assert_eq!(n.placed.len(), 2);
    }
}

//! Збереження: DXF → документ → DXF → документ без втрат. Записані файли потім звіряє ezdxf (tools/check_saved.py).
use rizak_core::{Document, Layer, Object, Pt, Shape, Spline, Vertex, pt};
use rizak_formats::{Units, read_dxf, write_dxf};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::{collections::BTreeMap, fs, path::Path};

fn layer(name: &str) -> Layer {
    Layer { name: name.into(), color: [255, 0, 0], visible: true }
}
fn doc(shapes: Vec<Shape>) -> Document {
    Document { layers: vec![layer("0")], objects: shapes.into_iter().map(|shape| Object { layer: 0, shape, groups: vec![] }).collect() }
}
fn again(d: &Document) -> Document {
    let i = read_dxf(write_dxf(d).unwrap()).unwrap();
    assert_eq!((i.units, i.report.skipped), (Some(Units::Mm), 0));
    assert!(i.report.items.is_empty(), "{:?}", i.report.items);
    i.doc
}
fn one(s: Shape) -> Shape {
    again(&doc(vec![s])).objects.remove(0).shape
}
fn save(name: &str, d: &Document) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("saved");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(name), write_dxf(d).unwrap()).unwrap();
}

/// Та сама фігура: ті самі точки до 1e-9; напрям дуги може змінитися.
fn same(a: &Shape, b: &Shape) -> bool {
    let near = |p: Pt, q: Pt| p.dist(q) < 1e-9;
    let ends = |a: &Shape, b: &Shape| match (a.ends(), b.ends()) {
        (Some((p, q)), Some((r, s))) => near(p, r) && near(q, s) || near(p, s) && near(q, r),
        (None, None) => true,
        _ => false,
    };
    let (x, y) = (a.bounds().unwrap(), b.bounds().unwrap());
    let curve = near(x.min, y.min) && near(x.max, y.max) && ends(a, b) && (a.length() - b.length()).abs() < 1e-3;
    match (a, b) {
        (Shape::Arc { c, r, sweep, .. }, Shape::Arc { c: c2, r: r2, sweep: s2, .. }) => curve && c == c2 && r == r2 && (sweep.abs() - s2.abs()).abs() < 1e-12,
        (Shape::Ellipse { c, u, v, .. }, Shape::Ellipse { c: c2, .. }) => {
            let det = u.x * v.y - u.y * v.x;
            let on = |p: &Pt| {
                let d = *p - *c;
                ((d.x * v.y - d.y * v.x) / det).hypot((u.x * d.y - u.y * d.x) / det)
            };
            curve && c == c2 && b.flatten(0.01).iter().all(|p| (on(p) - 1.0).abs() < 1e-9)
        }
        _ => a == b,
    }
}

#[test]
fn round_trip_of_every_fixture() {
    let mut files: Vec<_> =
        fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dxf")).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "dxf")).collect();
    files.sort();
    let mut count = 0;
    for f in files {
        let name = f.file_name().unwrap().to_str().unwrap();
        let i = read_dxf(fs::read(&f).unwrap()).unwrap();
        let units = i.units.unwrap_or(Units::Mm);
        let (a, _) = i.into_mm(units);
        if a.objects.is_empty() {
            continue;
        }
        count += 1;
        let b = again(&a);
        assert_eq!(a.objects.len(), b.objects.len(), "{name}");
        for (x, y) in a.objects.iter().zip(&b.objects) {
            assert_eq!(a.layers[x.layer].name, b.layers[y.layer].name, "{name}");
            assert!(same(&x.shape, &y.shape), "{name}:\n{:?}\n{:?}", x.shape, y.shape);
        }
        for l in &a.layers {
            assert!(b.layers.contains(l), "{name}: {l:?} не знайдено в {:?}", b.layers);
        }
        let (p, q) = (a.bounds().unwrap(), b.bounds().unwrap());
        assert!(p.min.dist(q.min) < 1e-9 && p.max.dist(q.max) < 1e-9, "{name}: {p:?} {q:?}");
        let lengths = |d: &Document| {
            let mut m = BTreeMap::<String, f64>::new();
            d.objects.iter().for_each(|o| *m.entry(d.layers[o.layer].name.clone()).or_default() += o.shape.length());
            m
        };
        let (p, q) = (lengths(&a), lengths(&b));
        assert!(p.keys().eq(q.keys()) && p.values().zip(q.values()).all(|(p, q)| (p - q).abs() < 1e-3), "{name}: {p:?} {q:?}");
        save(name, &a);
    }
    assert!(count >= 18, "перевірено лише {count} файлів");
}

#[test]
fn layers_keep_name_color_and_state() {
    let mut d = Document::default();
    let colors = [[255, 0, 0], [0, 0, 0], [255, 255, 255], [12, 200, 77], [0, 0, 1]];
    for (i, name) in ["0", "Різ", "Гравіювання їєґ", "a^b ^J", "0,5 мм #1"].into_iter().enumerate() {
        d.layers.push(Layer { name: name.into(), color: colors[i], visible: i % 2 == 0 });
        d.objects.push(Object { layer: i, shape: Shape::Circle { c: pt(i as f64, 0.0), r: 1.0 }, groups: vec![] });
    }
    assert_eq!(again(&d), d);
    save("шари.dxf", &d);
    // у DXF «різ» і «Різ» — один шар, а деякі знаки заборонені: шари не мають злитися чи зіпсувати файл
    let mut d = Document::default();
    for (i, name) in ["Різ", "різ", "різ_2", "a/b", "a:b", "", "x\n0\nEOF"].into_iter().enumerate() {
        d.layers.push(layer(name));
        d.objects.push(Object { layer: i, shape: Shape::Circle { c: pt(i as f64, 0.0), r: 1.0 }, groups: vec![] });
    }
    let b = again(&d);
    assert_eq!(b.objects.iter().map(|o| b.layers[o.layer].name.as_str()).collect::<Vec<_>>(), ["Різ", "різ_3", "різ_2", "a_b", "a_b_2", "_", "x_0_EOF"]);
    save("назви.dxf", &d);
}

#[test]
fn arcs_any_direction() {
    let mut all = vec![];
    for start in [-7.0, -1e-20, 0.0, 0.3, 3.0, TAU, 20.0] {
        for sweep in [-6.2, -FRAC_PI_2, -1e-6, 1e-6, 0.5, PI, 6.27] {
            all.push(Shape::Arc { c: pt(12.5, -3.25), r: 7.1, start, sweep });
        }
    }
    let b = again(&doc(all.clone()));
    for (a, b) in all.iter().zip(&b.objects) {
        assert!(same(a, &b.shape), "{a:?}\n{:?}", b.shape);
        assert!(matches!(b.shape, Shape::Arc { sweep, .. } if sweep > 0.0));
    }
    let arc = |sweep| one(Shape::Arc { c: pt(0.0, 0.0), r: 2.0, start: 1.0, sweep });
    assert_eq!(arc(TAU), Shape::Circle { c: pt(0.0, 0.0), r: 2.0 });
    assert_eq!(arc(-TAU), Shape::Circle { c: pt(0.0, 0.0), r: 2.0 });
    // порожня дуга не має стати повним колом
    assert!(matches!(arc(0.0), Shape::Line { a, b } if a == b));
    save("дуги.dxf", &doc(all));
}

#[test]
fn ellipses_with_any_axes() {
    let mut all = vec![];
    let axes = [
        (pt(30.0, 10.0), pt(5.0, 20.0)),
        (pt(30.0, 10.0), pt(-5.0, -20.0)),
        (pt(3.0, 0.0), pt(0.0, 8.0)),
        (pt(3.0, 0.0), pt(0.0, -8.0)),
        (pt(6.0, 0.0), pt(0.0, 6.0)),
        (pt(4.0, 4.0), pt(4.0, -4.0)),
        (pt(100.0, 0.0), pt(99.0, 0.5)),
        (pt(1.0, 2.0), pt(1.0, 2.1)),
    ];
    for (u, v) in axes {
        for (start, sweep) in [(0.0, TAU), (1.0, -TAU), (0.3, 1.2), (0.3, -1.2), (-5.0, 5.9), (9.0, -4.0)] {
            all.push(Shape::Ellipse { c: pt(50.0, 40.0), u, v, start, sweep });
        }
    }
    let b = again(&doc(all.clone()));
    for (a, b) in all.iter().zip(&b.objects) {
        assert!(same(a, &b.shape), "{a:?}\n{:?}", b.shape);
        let Shape::Ellipse { u, v, .. } = b.shape else { unreachable!() };
        assert!(u.dot(v).abs() <= 1e-9 * u.len() * u.len() && v.len() <= u.len() * (1.0 + 1e-12));
    }
    save("еліпси.dxf", &doc(all));
}

#[test]
fn flat_ellipse_becomes_polyline() {
    let flat = |u, v, start, sweep| one(Shape::Ellipse { c: pt(1.0, 1.0), u, v, start, sweep });
    for (u, v) in [(pt(10.0, 0.0), pt(0.0, 0.0)), (pt(0.0, 0.0), pt(10.0, 0.0)), (pt(6.0, 0.0), pt(8.0, 0.0))] {
        let s = flat(u, v, 0.4, TAU);
        assert!(matches!(s, Shape::Path { .. }), "{s:?}");
        let b = s.bounds().unwrap();
        assert!((b.min.x + 9.0).abs() < 1e-9 && (b.max.x - 11.0).abs() < 1e-9 && (s.length() - 40.0).abs() < 1e-9, "{s:?}");
    }
    assert!((flat(pt(10.0, 0.0), pt(0.0, 0.0), 0.0, -FRAC_PI_2).length() - 10.0).abs() < 1e-9);
}

#[test]
fn paths_and_splines_are_exact_and_ordered() {
    let v = |x, y, bulge| Vertex { p: pt(x, y), bulge };
    let all = vec![
        Shape::Spline(Spline::new(2, vec![0., 0., 0., 1., 1., 1.], vec![pt(1., 0.), pt(1., 1.), pt(0., 1.)], vec![1.0, 0.5f64.sqrt(), 1.0]).unwrap()),
        Shape::Path { v: vec![v(0.1, 0.2, 1.0 / 3.0), v(10.0, 0.0, -2.5), v(1e-7, 123456.789, 0.0)], closed: false },
        Shape::Line { a: pt(0.1 + 0.2, 0.0), b: pt(-1.0 / 3.0, 1e6) },
        // незакріплена крива п'ятого степеня
        Shape::Spline(Spline::new(5, (0..14).map(f64::from).collect(), (0..8).map(|i| pt(i as f64 * 3.0, (i * i % 5) as f64)).collect(), vec![]).unwrap()),
        Shape::Path { v: vec![v(0.0, 0.0, 1.0), v(5.0, 0.0, 1.0)], closed: true },
        Shape::Spline(Spline::through(&[pt(0., 0.), pt(10., 20.), pt(30., 5.), pt(0., 0.)], None, None).unwrap()),
    ];
    let d = doc(all);
    assert_eq!(again(&d), d);
    save("криві.dxf", &d);
}

#[test]
fn broken_document_is_an_error() {
    let line = |x| Shape::Line { a: pt(0.0, 0.0), b: pt(x, 1.0) };
    for s in [line(f64::NAN), line(f64::INFINITY), Shape::Circle { c: pt(0.0, 0.0), r: f64::NAN }, Shape::Arc { c: pt(0.0, 0.0), r: 1.0, start: 0.0, sweep: f64::NAN }] {
        let e = write_dxf(&doc(vec![line(1.0), s])).unwrap_err();
        assert!(e.contains("Об'єкт 2 на шарі «0»"), "{e}");
    }
    let mut d = doc(vec![line(1.0)]);
    d.objects[0].layer = 5;
    assert!(write_dxf(&d).is_err());
    assert!(again(&Document::default()).objects.is_empty());
}

#[test]
fn renamed_layers_are_reported() {
    let mut d = Document::default();
    for n in ["Різ", "a/b", "різ", "0"] {
        d.layer(n);
    }
    let renames = rizak_formats::dxf_layer_renames(&d);
    assert_eq!(renames, [("a/b".to_owned(), "a_b".to_owned()), ("різ".to_owned(), "різ_2".to_owned())]);
    assert!(rizak_formats::dxf_layer_renames(&Document::default()).is_empty());
}

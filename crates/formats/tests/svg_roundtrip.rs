//! Запис SVG: прочитане знову креслення те саме, а Inkscape бачить його так само.
use rizak_core::{Affine, Bounds, Document, Layer, Object, Shape, Spline, Vertex, pt};
use rizak_formats::{Level, Units, read_dxf, read_svg, write_svg, write_svg_report};
use std::f64::consts::{PI, TAU};
use std::{collections::BTreeMap, fs, path::PathBuf, process::Command};

fn dir(kind: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests")).join(kind)
}
fn files(kind: &str) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<_> = fs::read_dir(dir(kind)).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == kind)).collect();
    v.sort();
    v.into_iter().map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), fs::read(p).unwrap())).collect()
}
fn reopen(doc: &Document) -> Document {
    let i = read_svg(write_svg(doc).unwrap()).unwrap();
    assert_eq!(i.units, Some(Units::Mm));
    assert_eq!(i.report.skipped, 0, "{:?}", i.report.items);
    assert!(i.report.items.iter().all(|i| i.level == Level::Note && i.text.starts_with("Шар приховано")), "{:?}", i.report.items);
    i.into_mm(Units::Mm).0
}
fn lengths(doc: &Document) -> BTreeMap<&str, f64> {
    let mut out = BTreeMap::new();
    doc.objects.iter().for_each(|o| *out.entry(doc.layers[o.layer].name.as_str()).or_default() += o.shape.length());
    out
}
/// Найбільша розбіжність габариту й довжин на шарах.
fn gap(a: &Document, b: &Document) -> (f64, f64) {
    let (la, lb) = (lengths(a), lengths(b));
    assert_eq!(la.keys().collect::<Vec<_>>(), lb.keys().collect::<Vec<_>>());
    let (p, q) = (a.bounds().unwrap(), b.bounds().unwrap());
    let size = [p.min.x - q.min.x, p.min.y - q.min.y, p.max.x - q.max.x, p.max.y - q.max.y].iter().fold(0.0, |m: f64, v| m.max(v.abs()));
    (size, la.iter().map(|(k, v)| (v - lb[k]).abs()).fold(0.0, f64::max))
}
/// Туди й назад: габарит до 1e-6 мм, довжина — кожної фігури окремо. Шостий знак округлює числа на 5e-7 мм,
/// тож коло чи еліпс законно змінює довжину щонайбільше на 2π·5e-7, а відрізок ламаної — на √2·1e-6.
fn check(name: &str, a: &Document, b: &Document) {
    let size = gap(a, b).0;
    let sorted = |d: &Document| {
        let mut v: Vec<_> = d.objects.iter().map(|o| (o.layer, o.shape.clone())).collect();
        v.sort_by_key(|v| v.0);
        v
    };
    let (a, b) = (sorted(a), sorted(b));
    assert_eq!(a.len(), b.len(), "{name}");
    let mut worst = 0.0f64;
    for ((_, s), (_, t)) in a.iter().zip(&b) {
        let limit = match s {
            Shape::Path { v, .. } => 2f64.sqrt() * 1e-6 * v.len() as f64,
            Shape::Line { .. } => 2f64.sqrt() * 1e-6,
            _ => PI * 1e-6,
        };
        let d = (s.length() - t.length()).abs();
        assert!(d < limit, "{name}: {d} {s:?} {t:?}");
        worst = worst.max(d);
    }
    println!("{name}: габарит {size:.1e}, довжина фігури {worst:.1e}");
    assert!(size < 1e-6, "{name}: {size}");
}
fn kinds(doc: &Document) -> Vec<(&str, std::mem::Discriminant<Shape>)> {
    let mut v: Vec<_> = doc.objects.iter().map(|o| (o.layer, doc.layers[o.layer].name.as_str(), std::mem::discriminant(&o.shape))).collect();
    v.sort_by_key(|v| v.0); // SVG групує фігури за шарами
    v.into_iter().map(|v| (v.1, v.2)).collect()
}

#[test]
fn svg_there_and_back() {
    for (name, bytes) in files("svg") {
        let a = read_svg(bytes).unwrap().into_mm(Units::Mm).0;
        let b = reopen(&a);
        assert_eq!(kinds(&a), kinds(&b), "{name}");
        assert_eq!(a.layers, b.layers, "{name}");
        check(&name, &a, &b);
    }
}

#[test]
fn dxf_to_svg_and_back() {
    for (name, bytes) in files("dxf") {
        let i = read_dxf(bytes).unwrap();
        let units = i.units.unwrap_or(Units::Mm);
        let a = i.into_mm(units).0;
        let (svg, report) = write_svg_report(&a).unwrap();
        let rough = report.of(Level::Changed).count() > 0;
        assert_eq!(rough, name == "spline_weights", "{name}: {:?}", report.items);
        assert_eq!(report.skipped, 0);
        let b = read_svg(svg).unwrap().into_mm(Units::Mm).0;
        if rough {
            let d = gap(&a, &b);
            println!("{name}: {d:?}");
            assert!(d.0 < 1e-3 && d.1 < 1e-3, "{name}: {d:?}");
        } else {
            check(&name, &a, &b);
        }
    }
}

fn doc(shapes: Vec<Shape>) -> Document {
    let layer = |name: &str, color, visible| Layer { name: name.into(), color, visible };
    Document {
        layers: vec![layer("Різ <&\"'> --> 1", [255, 0, 0], true), layer("схований", [0, 128, 255], false), layer("порожній", [1, 2, 3], true)],
        objects: shapes.into_iter().enumerate().map(|(i, shape)| Object { layer: i % 2, shape, groups: vec![] }).collect(),
    }
}

#[test]
fn awkward_arcs() {
    // майже нульові, рівно половинні, майже половинні й майже повні дуги та еліпси
    let mut shapes = vec![];
    for sweep in [1e-3, 0.5, PI / 2.0, 3.0, PI - 3e-6, PI, PI + 1e-4, 4.5, 6.0, TAU - 3e-3, TAU - 2e-4] {
        for sign in [1.0, -1.0] {
            let (c, start, sweep) = (pt(100.0 / 3.0, -200.0 / 7.0), sweep * 1.37, sweep * sign);
            shapes.push(Shape::Arc { c, r: 22.0 / 7.0, start, sweep });
            shapes.push(Shape::Ellipse { c, u: pt(10.1, 3.3), v: pt(-1.7, 6.1) * sign, start, sweep });
            let bulge = (sweep / 4.0).tan();
            let v = [(0.1, 0.2), (3.0 + 1.0 / 3.0, 4.1), (1.1, 9.0 / 7.0)];
            shapes.push(Shape::Path { v: v.map(|(x, y)| Vertex { p: pt(x, y), bulge }).to_vec(), closed: sign > 0.0 });
        }
    }
    shapes.push(Shape::Path { v: vec![Vertex { p: pt(0.0, 0.0), bulge: 0.0 }, Vertex { p: pt(5.0, 0.0), bulge: 0.0 }], closed: true });
    // радіус записано з похибкою до 5e-7, тож кожна майже повна дуга законно міняє довжину на 2π·5e-7;
    // центр частини до 90° за кінцями й радіусом відновлюється з похибкою до 2e-6
    let mut worst = (0.0f64, 0.0f64);
    for s in &shapes {
        let a = doc(vec![s.clone()]);
        let b = reopen(&a);
        assert_eq!(kinds(&a), kinds(&b), "{s:?}");
        let arcs = if let Shape::Path { v, closed } = s { v.len() - !closed as usize } else { 1 };
        let (size, length) = gap(&a, &b);
        assert!(size < 2.5e-6 && length < PI * 1e-6 * arcs as f64, "{size:e} {length:e} {s:?}");
        worst = (worst.0.max(size), worst.1.max(length));
    }
    println!("незручні дуги: габарит {:.1e}, довжина {:.1e}", worst.0, worst.1);
    // шари з незручними назвами, прихований і порожній — на місці, порядок той самий
    let a = doc(shapes);
    let b = reopen(&a);
    assert_eq!(a.layers, b.layers);
    assert_eq!(a.objects.len(), b.objects.len());
}

#[test]
fn splines_of_every_kind() {
    let p = [pt(0.0, 0.0), pt(10.0, 20.0), pt(30.0, -5.0), pt(41.3, 5.0), pt(50.0, 17.7), pt(60.0, 0.0)];
    let uniform = |degree: usize| (0..p.len() + degree + 1).map(|i| i as f64).collect::<Vec<_>>();
    // незатиснуті й нерівномірні вузли, степені 1–5, ваги
    let mut list = vec![Spline::new(3, vec![0., 0., 0., 0., 0.3, 0.3, 1., 1., 1., 1.], p.to_vec(), vec![]).unwrap()];
    list.extend((1..=5).map(|d| Spline::new(d, uniform(d), p.to_vec(), vec![]).unwrap()));
    list.push(Spline::new(2, uniform(2), p.to_vec(), vec![1.0, 2.0, 0.5, 1.0, 1.0, 1.0]).unwrap());
    for (i, s) in list.into_iter().enumerate() {
        let exact = s.degree() <= 3 && s.weights().is_empty();
        let a = doc(vec![Shape::Spline(s.clone())]);
        let (svg, report) = write_svg_report(&a).unwrap();
        assert_eq!(report.of(Level::Changed).count(), !exact as usize, "{i}");
        assert_eq!(String::from_utf8(svg).unwrap().contains("ламаною"), !exact, "{i}");
        let b = reopen(&a);
        if exact && s.degree() > 1 {
            assert_eq!(kinds(&a), kinds(&b), "{i}");
        }
        // точки старої кривої лежать на новій
        let line = b.objects[0].shape.flatten(1e-5);
        for q in s.flatten(0.5) {
            let d = line.windows(2).map(|w| q.dist_to_segment(w[0], w[1])).fold(f64::MAX, f64::min);
            assert!(d < if exact { 2e-5 } else { 1e-3 }, "{i}: {d}");
        }
    }
}

#[test]
fn numbers_are_plain() {
    let far = Affine::translate(pt(-123456789.123, 1e-7)) * Affine::rotate(1.0);
    let a = doc([Shape::Circle { c: pt(1.0, 2.0), r: 1e-5 }, Shape::Line { a: pt(1e-9, 0.0), b: pt(1.0 / 3.0, 1e7) }].iter().flat_map(|s| s.transform(&far)).collect());
    let text = String::from_utf8(write_svg(&a).unwrap()).unwrap();
    assert!(text.contains(r#"width=""#) && text.contains(r#"mm" viewBox="0 0 "#), "{text}");
    for n in text[text.find("viewBox").unwrap()..].split(|c: char| !(c.is_ascii_alphanumeric() || ".#".contains(c))).filter(|n| n.starts_with(|c: char| c.is_ascii_digit())) {
        assert!(n.bytes().all(|b| b.is_ascii_digit() || b == b'.') && n.split('.').nth(1).unwrap_or("").len() <= 6, "{n}");
    }
    // порожнє креслення й лише горизонтальна лінія — теж правильні файли
    assert!(reopen(&Document::default()).objects.is_empty());
    reopen(&doc(vec![Shape::Line { a: pt(0.0, 5.0), b: pt(9.0, 5.0) }]));
    assert!(write_svg(&doc(vec![Shape::Line { a: pt(f64::NAN, 5.0), b: pt(9.0, 5.0) }])).is_err());
    let (_, r) = write_svg_report(&doc(vec![Shape::Circle { c: pt(0.0, 0.0), r: 1e-9 }])).unwrap();
    assert_eq!((r.seen, r.imported, r.skipped), (1, 0, 1));
}

/// Габарит на аркуші (y донизу) проти того, що каже Inkscape; повертає розбіжність у мм.
fn against(b: Bounds, bottom: f64, said: [f64; 4]) -> f64 {
    let ours = [b.min.x, bottom - b.max.y, b.width(), b.height()];
    ours.iter().zip(said).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
}

#[test]
fn matches_inkscape() {
    let expected: BTreeMap<String, [f64; 4]> = serde_json::from_slice(&fs::read(dir("svg").join("expected.json")).unwrap()).unwrap();
    let page = BTreeMap::from([
        ("path_commands", 120.0),
        ("arcs", 80.0),
        ("transforms", 150.0),
        ("inches_fit", 101.6),
        ("stretched_pt", 254.0 / 3.0),
        ("px_no_viewbox", 79.375),
        ("layers", 60.0),
    ]);
    for (name, bytes) in files("svg") {
        let doc = read_svg(bytes).unwrap().into_mm(Units::Mm).0;
        let d = against(doc.bounds().unwrap(), page.get(name.as_str()).copied().unwrap_or(100.0), expected[&name]);
        println!("{name}: {d:.2e}");
        assert!(d < 1e-3, "{name}: {d}, {:?}, {:?}", doc.bounds(), expected[&name]);
    }
}

/// Записані файли відкриває сам Inkscape: cargo test --test svg_roundtrip -- --ignored
#[test]
#[ignore = "потрібен Inkscape"]
fn written_files_open_in_inkscape() {
    let tmp = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/svg-written"));
    fs::create_dir_all(&tmp).unwrap();
    let svg = files("svg").into_iter().map(|(n, b)| (format!("svg-{n}"), read_svg(b).unwrap().into_mm(Units::Mm).0));
    let dxf = files("dxf").into_iter().map(|(n, b)| (format!("dxf-{n}"), read_dxf(b).unwrap())).map(|(n, i)| {
        let units = i.units.unwrap_or(Units::Mm);
        (n, i.into_mm(units).0)
    });
    for (name, mut doc) in svg.chain(dxf) {
        doc.layers.iter_mut().for_each(|l| l.visible = true); // прихованого Inkscape не міряє
        // Inkscape додає до габариту товщину ліній
        let text = String::from_utf8(write_svg(&doc).unwrap()).unwrap().replace(r#"stroke-width="0.5""#, r#"stroke-width="0""#);
        let file = tmp.join(format!("{name}.svg")).canonicalize().unwrap_or(tmp.canonicalize().unwrap().join(format!("{name}.svg")));
        fs::write(&file, text).unwrap();
        let said = String::from_utf8(Command::new("inkscape").arg("--query-all").arg(&file).output().unwrap().stdout).unwrap();
        let v: Vec<f64> = said.lines().next().expect(&name).split(',').skip(1).map(|v| v.parse::<f64>().unwrap() * 25.4 / 96.0).collect();
        let b = doc.bounds().unwrap();
        // аркуш горизонтальної лінії має висоту 1 мм
        let bottom = if b.height() == 0.0 { 1.0 } else { b.height() };
        let d = against(Bounds { min: pt(0.0, 0.0), max: pt(b.width(), b.height()) }, bottom, [v[0], v[1], v[2], v[3]]);
        println!("{name}: {d:.2e} мм із {:.1} × {:.1}", b.width(), b.height());
        // Inkscape друкує шість значущих цифр
        assert!(d < 1e-3 + 1e-5 * b.width().max(b.height()), "{name}: {d} {v:?} {b:?}");
    }
}

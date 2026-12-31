//! PLT (HPGL): відомі числа для кожної команди, запис і читання назад, зіпсовані файли.
use rizak_core::{Document, Layer, Object, Shape, Spline, Vertex, pt, split_parts};
use rizak_formats::{Import, Level, Units, read_plt, write_plt};
use std::f64::consts::PI;

fn open(s: &str) -> Import {
    read_plt(s.as_bytes().to_vec()).unwrap()
}
/// (кількість об'єктів, габарит, сумарна довжина) у міліметрах.
fn facts(s: &str) -> (usize, [f64; 4], f64) {
    let i = open(s);
    assert_eq!(i.units, Some(Units::Mm), "{s}");
    assert_eq!(i.report.seen, i.report.imported + i.report.skipped);
    let b = i.doc.bounds().unwrap();
    (i.doc.objects.len(), [b.min.x, b.min.y, b.max.x, b.max.y], i.doc.objects.iter().map(|o| o.shape.length()).sum())
}
#[track_caller]
fn same(got: (usize, [f64; 4], f64), n: usize, bounds: [f64; 4], length: f64) {
    assert_eq!(got.0, n, "кількість");
    assert!(got.1.iter().zip(bounds).all(|(a, b)| (a - b).abs() < 1e-9), "габарит {:?} замість {bounds:?}", got.1);
    assert!((got.2 - length).abs() < 1e-9, "довжина {} замість {length}", got.2);
}
fn closed(i: &Import) -> Vec<bool> {
    i.doc.objects.iter().map(|o| o.shape.is_closed()).collect()
}

#[test]
fn lines_absolute_relative_and_without_separators() {
    let s = "IN;SP1;PU0,0;PD4000,0,4000,2000,0,2000,0,0;PU;";
    same(facts(s), 1, [0., 0., 100., 50.], 300.);
    assert_eq!(closed(&open(s)), [true]);
    assert_eq!(open(s).doc.layers[0].name, "Перо 1");
    assert!(open(s).doubt().is_none());
    same(facts("pu0,0pd400,0prpd0,400,-400,0pa0,0"), 1, [0., 0., 10., 10.], 40.);
    same(facts("PU 100 200 PD 500 200\nPU;PA 100,300;PD;PR 400,0;"), 2, [2.5, 5., 12.5, 7.5], 20.);
}

#[test]
fn arcs_and_circles_stay_exact() {
    let quarter = "PU1000,0;PD;AA0,0,90;PU;";
    same(facts(quarter), 1, [0., 0., 25., 25.], 25. * PI / 2.);
    let Shape::Path { v, .. } = &open(quarter).doc.objects[0].shape else { panic!() };
    assert!((v[0].bulge - (PI / 8.).tan()).abs() < 1e-12, "дуга лишилася дугою");
    same(facts("PU1000,0;PD;AA0,0,-270;"), 1, [-25., -25., 25., 25.], 25. * 1.5 * PI);
    same(facts("PU1000,0;PD;AR-1000,0,180;"), 1, [-25., 0., 25., 25.], 25. * PI);
    assert!(matches!(open("PU1000,0;PD;AA0,0,360;").doc.objects[0].shape, Shape::Circle { r, .. } if (r - 25.).abs() < 1e-9));
    // коло малюється й тоді, коли перо підняте
    same(facts("PU400,400;CI200;"), 1, [5., 5., 15., 15.], 10. * PI);
    // дуга за трьома точками: зліва через верх направо
    same(facts("PU0,0;PD;AT400,400,800,0;"), 1, [0., 0., 20., 10.], 10. * PI);
    same(facts("PU0,0;PD;AT400,0,800,0;"), 1, [0., 0., 20., 0.], 20.);
    // перо підняте — дуга лише переміщує
    same(facts("PU1000,0;AA0,0,90;PD0,0;"), 1, [0., 0., 0., 25.], 25.);
}

#[test]
fn rectangles_polygons_and_curves() {
    same(facts("PU400,400;EA800,1200;"), 1, [10., 10., 20., 30.], 60.);
    assert!(open("PU0,0;RR400,400;").report.of(Level::Changed).count() == 1);
    same(facts("PU0,0;PM0;PD400,0,400,400,0,400;PM2;EP;"), 1, [0., 0., 10., 10.], 40.);
    let holed = open("PU0,0;PM0;PD4000,0,4000,4000,0,4000;PM1;PU1000,1000;PD3000,1000,3000,3000,1000,3000;PM2;EP;");
    assert_eq!(closed(&holed), [true, true]);
    let parts = split_parts(&holed.doc, &[true]);
    assert_eq!((parts.parts.len(), parts.parts[0].holes.len()), (1, 1));
    // багатокутник без команди малювання плотер не малює
    assert!(open("PU0,0;PM0;PD400,0,400,400;PM2;").doc.objects.is_empty());
    let filled = open("PU0,0;PM0;PD400,0,400,400;PM2;FP;EP;");
    assert_eq!((filled.doc.objects.len(), filled.report.of(Level::Changed).count()), (1, 1));
    let curve = facts("PU0,0;PD;BZ0,400,400,400,400,0;");
    assert_eq!(curve.0, 1);
    assert!((curve.1[3] - 7.5).abs() < 1e-6 && (curve.1[2] - 10.).abs() < 1e-9);
    assert!(matches!(open("PU0,0;PD;BR0,400,400,400,400,0;").doc.objects[0].shape, Shape::Spline(_)));
}

#[test]
fn text_pens_and_printer_prefixes() {
    let i = open("PU0,0;LBHello;PD100,0\x03PD400,0;");
    assert_eq!((i.report.imported, i.report.skipped), (1, 1));
    assert!((i.doc.objects[0].shape.length() - 10.).abs() < 1e-9, "команди всередині напису — це текст");
    let i = open("SP1;PU0,0;PD100,0;SP2;PU0,100;PD100,100;SP1;PU0,200;PD100,200;");
    assert_eq!(i.doc.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Перо 1", "Перо 2"]);
    assert_eq!(i.doc.objects.iter().map(|o| o.layer).collect::<Vec<_>>(), [0, 1, 0]);
    assert_ne!(i.doc.layers[0].color, i.doc.layers[1].color);
    let i = open("\x1b%-1BIN;SP1;PU0,0;PD400,0;LT;VS10;\x1b%0A\x1bE");
    assert_eq!((i.doc.objects.len(), i.report.items.len()), (1, 0), "{:?}", i.report.items);
    assert!(open("PU0,0;PD400,0;QQ5;").report.of(Level::Note).any(|n| n.text.contains("QQ")));
}

#[test]
fn scaling() {
    same(facts("IP0,0,4000,4000;SC0,100,0,100;PU0,0;PD100,0,100,100;"), 1, [0., 0., 100., 100.], 200.);
    same(facts("SC0,40,0,40,2;PU0,0;PD10,0;"), 1, [0., 0., 10., 0.], 10.);
    // вісь Y перевернуто: дуга має повернути в інший бік, а не дзеркально
    same(facts("IP0,0,4000,4000;SC0,100,100,0;PU50,0;PD;AA0,0,90;"), 1, [0., 50., 50., 100.], 50. * PI / 2.);
    // без точок P1 і P2 масштаб залежить від плотера: не вгадуємо
    let i = open("SC0,100,0,100;PU0,0;PD100,0;");
    assert_eq!(i.units, None);
    assert!(i.doubt().is_some() && i.report.of(Level::Note).count() == 1);
    assert!((i.doc.bounds().unwrap().width() - 100.).abs() < 1e-9);
}

/// Число в записі PE (7 біт): по 5 біт, молодші спершу.
fn enc(v: i64) -> String {
    let mut raw = if v >= 0 { 2 * v } else { 2 * -v + 1 } as u8 as u64 | (if v >= 0 { 2 * v } else { 2 * -v + 1 } as u64 & !0xff);
    let mut out = String::new();
    loop {
        let d = (raw % 32) as u8;
        raw /= 32;
        out.push((if raw == 0 { 95 } else { 63 } + d) as char);
        if raw == 0 {
            return out;
        }
    }
}

#[test]
fn encoded_polylines() {
    let s = format!("PE7<={}{}{}{}{}{}{}{}{}{};", enc(400), enc(400), enc(400), enc(0), enc(0), enc(400), enc(-400), enc(0), enc(0), enc(-400));
    same(facts(&s), 1, [10., 10., 20., 20.], 40.);
    // 8 біт: 200 → 400 → цифри 16 і 6 за основою 64
    let mut b = b"PE".to_vec();
    b.extend([63 + 16, 191 + 6, 191]); // (200; 0)
    b.push(b';');
    let i = read_plt(b).unwrap();
    assert!((i.doc.objects[0].shape.length() - 5.).abs() < 1e-9);
}

fn sample() -> Document {
    let layer = |name: &str, visible| Layer { name: name.into(), color: [255, 0, 0], visible };
    let spline = Spline::new(3, vec![0., 0., 0., 0., 1., 1., 1., 1.], vec![pt(0., 60.), pt(0., 80.), pt(30., 80.), pt(30., 60.)], vec![]).unwrap();
    let rounded = Shape::Path { v: [(0., 0., 0.), (40., 0., 0.4142135623730951), (50., 10., 0.), (50., 30., 0.)].map(|(x, y, bulge)| Vertex { p: pt(x, y), bulge }).to_vec(), closed: true };
    let shapes = [(0, Shape::Circle { c: pt(100., 50.), r: 20. }), (0, rounded), (1, Shape::Spline(spline)), (1, Shape::Line { a: pt(-5., -5.), b: pt(5., -5.) }), (2, Shape::Circle { c: pt(500., 500.), r: 9. })];
    Document { layers: vec![layer("Різ", true), layer("Гравіювання", true), layer("Сховане", false)], objects: shapes.map(|(layer, shape)| Object { layer, shape, groups: vec![] }).to_vec() }
}

#[test]
fn written_file_reads_back_the_same() {
    let d = sample();
    let text = String::from_utf8(write_plt(&d, 0.005).unwrap()).unwrap();
    assert!(text.starts_with("IN;SP1;PU") && text.ends_with("PU;SP0;") && text.contains("SP2;") && !text.contains("SP3;"), "{}", &text[..60]);
    let back = open(&text);
    assert_eq!((back.doc.objects.len(), back.doc.layers.len()), (4, 2), "схований шар не записується");
    let shown = Document { objects: d.objects[..4].to_vec(), ..d.clone() };
    let (a, b) = (shown.bounds().unwrap(), back.doc.bounds().unwrap());
    for (x, y) in [(a.min.x, b.min.x), (a.min.y, b.min.y), (a.max.x, b.max.x), (a.max.y, b.max.y)] {
        assert!((x - y).abs() <= 0.0125 + 0.005, "{x} і {y}: відхилення більше за одиницю плотера й допуск");
    }
    for (o, n) in shown.objects.iter().zip(&back.doc.objects) {
        let (l, m) = (o.shape.length(), n.shape.length());
        assert!((l - m).abs() < 0.002 * l + 0.05, "{l} і {m}");
        assert_eq!(o.shape.is_closed(), n.shape.is_closed());
    }
    // кожна точка записаного лежить поруч зі справжньою лінією
    let fine: Vec<_> = shown.objects.iter().map(|o| o.shape.flatten(0.001)).collect();
    for (n, line) in back.doc.objects.iter().zip(&fine) {
        for p in n.shape.flatten(1.0) {
            let d = line.windows(2).map(|w| p.dist_to_segment(w[0], w[1])).fold(f64::MAX, f64::min);
            // округлення до одиниці плотера: до пів одиниці по кожній осі
            assert!(d <= 0.0125 * 2f64.sqrt() + 0.002, "точка відійшла на {d} мм");
        }
    }
}

#[test]
fn writer_refuses_what_it_cannot_write() {
    let d = sample();
    assert!(write_plt(&d, 0.0).is_err() && write_plt(&d, f64::NAN).is_err());
    let far = Document { objects: vec![Object { layer: 0, shape: Shape::Line { a: pt(0., 0.), b: pt(3e7, 0.) }, groups: vec![] }], ..d.clone() };
    assert!(write_plt(&far, 0.01).unwrap_err().contains("завелике"));
    let broken = Document { objects: vec![Object { layer: 0, shape: Shape::Circle { c: pt(f64::NAN, 0.), r: 1. }, groups: vec![] }], ..d.clone() };
    assert!(write_plt(&broken, 0.01).is_err());
    assert_eq!(write_plt(&Document::default(), 0.01).unwrap(), b"IN;PU;SP0;");
    // об'єкт, менший за одиницю плотера, не зникає
    let dot = Document { objects: vec![Object { layer: 0, shape: Shape::Circle { c: pt(10., 10.), r: 0.004 }, groups: vec![] }], ..d };
    assert_eq!(open(std::str::from_utf8(&write_plt(&dot, 0.001).unwrap()).unwrap()).report.imported, 1);
    assert!(String::from_utf8(write_plt(&dot, 0.001).unwrap()).unwrap().contains("PU400,400;PD400,400;"));
}

#[test]
fn not_plt_and_hostile_files() {
    for junk in [&b""[..], b"12345 ;;; 6", b"hello world", &[0u8; 64], &[0xff; 64]] {
        assert!(read_plt(junk.to_vec()).is_err(), "{junk:?}");
    }
    std::panic::set_hook(Box::new(|_| {}));
    let nasty = [
        "PD99999999999999999999999,0,5,5;", "PU0,0;PD;AA0,0,1e308;", "CI1e300;CI-0;CI;", "PD1,2,3;", "AA;AR1;AT1,2;EA;BZ1,2,3;", "PM0;PM1;PM1;PM2;EP;FP;EP;", "PM2;PM1;EP;",
        "SC0,0,0,0;PD5,5;", "IP0,0,0,0;SC0,1,0,1;PD5,5;", "SC0,1e-300,0,1,2;PD1,1;", "LB", "LBabc", "DT", "DT;LBx;", "CO\"abc", "PE", "PE7", "PE<<<===:::>>>", "\x1b", "\x1b.", "\x1b.@", "\x1b%",
        "PU0,0;PD;AA0,0,0;AA0,0,360;AA5,5,-720;", "PU+-.5,--3;PD...;", "SP-5;PD1,1;SP999;PD2,2;SPx;", "PU1,1;PD;AT1,1,1,1;AT2,2,1,1;",
    ];
    for s in nasty {
        if let Ok(i) = read_plt(s.as_bytes().to_vec()) {
            assert_eq!(i.report.seen, i.report.imported + i.report.skipped, "{s}");
            assert!(i.doc.objects.iter().all(|o| o.shape.is_finite() && o.shape.flatten(0.1).iter().all(|p| p.x.is_finite() && p.y.is_finite())), "{s}");
        }
    }
    // випадкове псування справжнього файла; довгий PE з сирих байтів
    let base = write_plt(&sample(), 0.01).unwrap();
    let mut seed = 0x2545f4914f6cdd1du64;
    let mut random = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as usize
    };
    let start = std::time::Instant::now();
    for round in 0..3000 {
        let mut b = base.clone();
        for _ in 0..1 + random(8) {
            let at = random(b.len());
            match round % 4 {
                0 => b[at] = random(256) as u8,
                1 => drop(b.splice(at..at, *b"PE7")),
                2 => b.truncate(at.max(1)),
                _ => drop(b.splice(at..at, [b"AA", b"PM", b"SC", b"CI", b"IP", b"BZ", b"AT", b"LB"][random(8)].iter().copied())),
            }
        }
        if let Ok(i) = read_plt(b) {
            assert_eq!(i.report.seen, i.report.imported + i.report.skipped);
            assert!(i.doc.objects.iter().all(|o| o.shape.is_finite()));
        }
    }
    // 20 МБ однієї команди не з'їдають пам'ять і час
    let long = read_plt([&b"PU0,0;PD"[..], "1,1,2,2,".repeat(2_500_000).as_bytes()].concat()).unwrap();
    assert_eq!(long.doc.objects.len(), 1);
    assert!(start.elapsed().as_secs() < 40, "{:?}", start.elapsed());
}

//! Читання SVG: кожна команда, одиниці, шари й посилання — на відомих числах.
use rizak_core::{Bounds, Shape};
use rizak_formats::{Import, Level, Units, read_svg};
use std::f64::consts::{PI, TAU};

fn open(attrs: &str, body: &str) -> Import {
    let ns = r#"xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape""#;
    let i = read_svg(format!("<svg {ns} {attrs}>{body}</svg>").into_bytes()).unwrap();
    assert_eq!(i.report.seen, i.report.imported + i.report.skipped);
    i
}
/// Аркуш 100 × 100 мм, одиниця — міліметр.
fn page(body: &str) -> Import {
    open(r#"width="100mm" height="100mm" viewBox="0 0 100 100""#, &format!(r#"<g stroke="red" fill="none">{body}</g>"#))
}
fn shapes(i: Import) -> Vec<Shape> {
    i.doc.objects.into_iter().map(|o| o.shape).collect()
}
fn path(d: &str) -> Vec<Shape> {
    shapes(page(&format!(r#"<path d="{d}"/>"#)))
}
#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} замість {b}");
}
/// Габарит у координатах SVG (y донизу) на аркуші заввишки 100.
#[track_caller]
fn bounds(b: Bounds, x0: f64, y0: f64, x1: f64, y1: f64) {
    near(b.min.x, x0);
    near(b.max.x, x1);
    near(100.0 - b.max.y, y0);
    near(100.0 - b.min.y, y1);
}
fn all(s: &[Shape]) -> Bounds {
    s.iter().filter_map(Shape::bounds).reduce(Bounds::union).unwrap()
}
fn has(i: &Import, level: Level, text: &str) -> usize {
    i.report.of(level).filter(|i| i.text.contains(text)).map(|i| i.count).sum()
}

#[test]
fn straight_commands() {
    for d in ["M10 20 L40 20 H50 V60 L10 20", "m10 20 l30 0 h10 v40 l-40 -40", "M10,20 40,20 50,20 50,60 10,20"] {
        let s = path(d);
        let [Shape::Path { v, closed: false }] = &s[..] else { panic!("{d}: {s:?}") };
        assert_eq!(v.len(), 5);
        bounds(all(&s), 10.0, 20.0, 50.0, 60.0);
        near(s[0].length(), 80.0 + 3200f64.sqrt());
    }
    // після z відносна точка відраховується від початку контуру
    let s = path("M10 10h20v20z l5 5 M1 1");
    assert!(matches!(&s[..], [Shape::Path { closed: true, .. }, Shape::Line { .. }]), "{s:?}");
    bounds(s[1].bounds().unwrap(), 10.0, 10.0, 15.0, 15.0);
    // остання точка збігається з першою: зайвої вершини не лишаємо
    assert!(matches!(&path("M0 0H9V9H0V0Z")[..], [Shape::Path { v, closed: true }] if v.len() == 4));
}

#[test]
fn arc_flags_in_all_combinations() {
    // чверть кола радіуса 10 між (20,20) і (30,30): центр (30,20) або (20,30)
    let r = 10.0;
    for (large, sweep, x0, y0, x1, y1) in [(0, 0, 20.0, 20.0, 30.0, 30.0), (0, 1, 20.0, 20.0, 30.0, 30.0), (1, 0, 10.0, 20.0, 30.0, 40.0), (1, 1, 20.0, 10.0, 40.0, 30.0)] {
        for d in [format!("M20 20A10 10 0 {large} {sweep} 30 30"), format!("M20 20a10 10 77 {large}{sweep}10 10")] {
            let s = path(&d);
            let [Shape::Arc { c, r: got, .. }] = s[0..1] else { panic!("{s:?}") };
            near(got, r);
            let center = if large == sweep { (30.0, 20.0) } else { (20.0, 30.0) };
            near(c.x, center.0);
            near(100.0 - c.y, center.1);
            near(s[0].length(), r * PI * if large == 1 { 1.5 } else { 0.5 });
            bounds(all(&s), x0, y0, x1, y1);
            let (a, b) = s[0].ends().unwrap();
            near(a.x + a.y, 100.0);
            near(b.x + b.y, 100.0);
        }
    }
}

#[test]
fn arcs_stay_arcs() {
    // замалий радіус збільшується до пів кола
    let s = path("M10 50A1 1 0 0 1 30 50");
    assert!(matches!(s[..], [Shape::Arc { .. }]));
    near(s[0].length(), 10.0 * PI);
    bounds(all(&s), 10.0, 40.0, 30.0, 50.0);
    // нульовий радіус — пряма, збіг кінців — нічого
    assert!(matches!(path("M1 1A0 5 0 0 1 9 9")[..], [Shape::Line { .. }]));
    assert!(matches!(path("M1 1A5 5 0 0 1 1 1H5")[..], [Shape::Line { .. }]));
    // коло з двох половин, як пише Inkscape
    let s = path("M60 50A10 10 0 0 1 50 60A10 10 0 0 1 40 50A10 10 0 0 1 60 50Z");
    assert!(matches!(s[..], [Shape::Circle { .. }]), "{s:?}");
    near(s[0].length(), 20.0 * PI);
    // паз: дуги всередині ламаної з правильним боком
    let s = path("M20 20H60A10 10 0 0 1 60 40H20A10 10 0 0 1 20 20Z");
    assert!(matches!(&s[..], [Shape::Path { v, closed: true }] if v.len() == 4));
    bounds(all(&s), 10.0, 20.0, 70.0, 40.0);
    near(s[0].length(), 80.0 + 20.0 * PI);
    // еліптична дуга: половина еліпса 20 × 5, повернутого на 90°
    let s = path("M50 30A20 5 90 0 1 50 70");
    let [Shape::Ellipse { u, v, .. }] = &s[..] else { panic!("{s:?}") };
    near(u.dot(*v), 0.0);
    bounds(all(&s), 50.0, 30.0, 55.0, 70.0);
}

#[test]
fn curves_are_exact_splines() {
    let degree = |s: &Shape| if let Shape::Spline(s) = s { (s.degree(), s.ctrl().len()) } else { panic!("{s:?}") };
    // S без попередньої C і T без попередньої Q беруть керівну точку в поточній
    for (d, want, y) in [
        ("M10 50C10 30 40 30 40 50", (3, 4), 35.0),
        ("M10 50c0 -20 30 -20 30 0", (3, 4), 35.0),
        ("M10 50C10 30 40 30 40 50S70 70 70 50", (3, 7), 35.0),
        ("M10 50c0 -20 30 -20 30 0s30 20 30 0", (3, 7), 35.0),
        ("M10 50Q25 30 40 50", (2, 3), 40.0),
        ("M10 50q15 -20 30 0t30 0", (2, 5), 40.0),
        ("M10 50Q25 30 40 50T70 50", (2, 5), 40.0),
        ("M10 50Q25 30 40 50C40 60 70 60 70 50", (3, 7), 40.0),
    ] {
        let s = path(d);
        assert_eq!(s.len(), 1, "{d}");
        assert_eq!(degree(&s[0]), want, "{d}");
        let b = all(&s);
        assert!((100.0 - b.max.y - y).abs() < 1e-3, "{d}: {b:?}");
        if want.1 > 4 && d.contains(['S', 's', 'T', 't']) {
            // друга половина — дзеркальна
            assert!((b.max.y + b.min.y - 100.0).abs() < 1e-3, "{d}: {b:?}");
        }
    }
    assert_eq!(degree(&path("M0 0S10 0 10 10")[0]), (3, 4));
    near(path("M0 0T10 0")[0].length(), 10.0);
    // мішаний контур: сусідні частини торкаються
    let s = path("M0 0H10C20 0 20 10 10 10H0Z");
    assert!(matches!(s[..], [Shape::Line { .. }, Shape::Spline(_), Shape::Path { .. }]), "{s:?}");
    for w in [(0, 1), (1, 2), (2, 0)] {
        near(s[w.0].ends().unwrap().1.dist(s[w.1].ends().unwrap().0), 0.0);
    }
}

#[test]
fn basic_elements() {
    let s = shapes(page(
        r#"<line x1="1" y1="2" x2="4" y2="6"/><circle cx="50" cy="40" r="5"/><ellipse cx="50" cy="40" rx="5" ry="2"/><rect x="10" y="20" width="30" height="8"/>
        <rect x="10" y="20" width="30" height="10" rx="3"/><rect x="10" y="20" width="30" height="10" rx="30" ry="2"/><polyline points="0,0 3,4 3,9"/><polygon points="0 0 3 0 3 4"/>"#,
    ));
    let len: Vec<f64> = s.iter().take(5).map(Shape::length).collect();
    near(len[0], 5.0);
    near(len[1], 10.0 * PI);
    bounds(s[2].bounds().unwrap(), 45.0, 38.0, 55.0, 42.0);
    near(len[3], 76.0);
    near(len[4], 2.0 * (24.0 + 4.0) + 6.0 * PI);
    bounds(s[4].bounds().unwrap(), 10.0, 20.0, 40.0, 30.0);
    // rx обрізано до половини ширини: верх і низ — чисті дуги, боки прямі
    assert_eq!(s[5..].iter().filter(|s| matches!(s, Shape::Ellipse { .. })).count(), 2);
    bounds(all(&s[5..9]), 10.0, 20.0, 40.0, 30.0);
    near(s[s.len() - 2].length(), 10.0);
    near(s[s.len() - 1].length(), 12.0);
}

#[test]
fn transforms_and_mirror() {
    // дзеркало лишає дугу дугою, але на іншому боці
    let s = shapes(page(r#"<g transform="translate(100 0) scale(-1 1)"><path d="M20 20A10 10 0 0 1 30 30H50"/></g>"#));
    let [Shape::Path { v, .. }] = &s[..] else { panic!("{s:?}") };
    near(v[0].p.x, 80.0);
    near(s[0].length(), 5.0 * PI + 20.0);
    bounds(all(&s), 50.0, 20.0, 80.0, 30.0);
    let mid = s[0].flatten(1e-4);
    let far = mid.iter().map(|p| p.dist(rizak_core::pt(80.0, 70.0))).fold(0.0, f64::max);
    assert!(mid.iter().filter(|p| p.x > 70.0).all(|p| (p.dist(rizak_core::pt(80.0, 70.0)) - 10.0).abs() < 1e-6), "{far}");
    let s = shapes(page(r#"<rect width="10" height="20" transform="translate(50 50) rotate(90)"/><rect width="10" height="20" transform="rotate(180 30 30)"/>"#));
    bounds(s[0].bounds().unwrap(), 30.0, 50.0, 50.0, 60.0);
    bounds(s[1].bounds().unwrap(), 50.0, 40.0, 60.0, 60.0);
    let s = shapes(page(
        r#"<circle r="10" transform="matrix(2 0 0 1 50 50)"/><rect width="10" height="10" transform="skewX(45)"/><ellipse rx="10" ry="5" transform="translate(50 50) scale(.5 1)"/>"#,
    ));
    assert!(matches!(s[..], [Shape::Ellipse { .. }, Shape::Path { .. }, Shape::Circle { .. }]), "{s:?}");
    bounds(s[0].bounds().unwrap(), 30.0, 40.0, 70.0, 60.0);
    bounds(s[1].bounds().unwrap(), 0.0, 0.0, 20.0, 10.0);
    let i = page(r#"<g transform="rotate(oops)"><path d="M0 0h1"/><path d="M0 0h1"/></g><path transform="scale(0)" d="M0 0h1"/>"#);
    assert_eq!((i.report.imported, i.report.skipped), (0, 3));
}

#[test]
fn units() {
    let width = |attrs: &str| {
        let i = open(attrs, r#"<path stroke="red" fill="none" d="M0 0H10V10"/>"#);
        assert_eq!(i.doubt().is_none(), i.units.is_some(), "{attrs}");
        (i.units, i.doc.bounds().unwrap().width())
    };
    for (attrs, want) in [
        (r#"width="2in" height="2in" viewBox="0 0 20 20""#, 25.4),
        (r#"width="10cm" height="10cm" viewBox="0 0 100 100""#, 10.0),
        (r#"width="72pt" height="72pt" viewBox="0 0 10 10""#, 25.4),
        (r#"width="6pc" height="6pc" viewBox="0 0 10 10""#, 25.4),
        (r#"width="96px" height="96px" viewBox="0 0 10 10""#, 25.4),
        (r#"width="96px" height="96px""#, 254.0 / 96.0),
        // без viewBox одиниця — піксель, у чому б не був записаний аркуш
        (r#"width="100mm" height="100mm""#, 254.0 / 96.0),
        (r#"width="50mm" viewBox="0 0 10 30""#, 50.0),
        (r#"height="50mm" width="100%" viewBox="0 0 30 10""#, 50.0),
        // різні пропорції: лишається менший масштаб, а none розтягує
        (r#"width="100mm" height="20mm" viewBox="0 0 10 10""#, 20.0),
        (r#"width="100mm" height="20mm" viewBox="0 0 10 10" preserveAspectRatio="xMidYMid slice""#, 100.0),
        (r#"width="100mm" height="20mm" viewBox="0 0 10 10" preserveAspectRatio="none""#, 100.0),
    ] {
        let (units, got) = width(attrs);
        assert_eq!(units, Some(Units::Mm), "{attrs}");
        near(got, want);
    }
    for (attrs, want) in [
        ("", 10.0),
        (r#"viewBox="0 0 10 10""#, 10.0),
        (r#"width="100%" height="100%" viewBox="0 0 10 10""#, 10.0),
        (r#"width="200" height="200" viewBox="0 0 100 100""#, 20.0),
        (r#"width="100mm" height="50" viewBox="0 0 100 50""#, 10.0),
        (r#"width="0mm" height="-5mm" viewBox="0 0 100 50""#, 10.0),
        (r#"width="100mm" height="50mm" viewBox="0 0 oops""#, 10.0),
    ] {
        let (units, got) = width(attrs);
        near(got, want);
        assert_eq!(units, None, "{attrs}");
    }
    // розміри з одиницями всередині креслення
    let s = shapes(open(r#"width="100mm" height="100mm""#, r#"<rect x="10mm" width="1in" height="2cm" stroke="red"/>"#));
    near(s[0].bounds().unwrap().min.x, 10.0);
    near(s[0].length(), 2.0 * 45.4);
    let i = open(r#"width="200" height="200""#, r#"<rect width="1" height="2"/>"#);
    assert_eq!(has(&i, Level::Note, "без одиниць"), 1);
}

#[test]
fn inkscape_layers() {
    let i = page(
        r##"<g inkscape:groupmode="layer" inkscape:label="Різ" id="a"><path style="stroke:#00ff00" d="M0 0h9"/><path stroke="blue" d="M0 0h9"/><g><path d="M0 0h9"/></g></g>
        <g inkscape:groupmode="layer" inkscape:label="Різ" id="b" style="display:none"><path stroke="blue" d="M0 0h9"/></g>
        <g inkscape:groupmode="layer" id="порожній"/><path stroke="#0f0" d="M0 0h9"/>"##,
    );
    let names: Vec<_> = i.doc.layers.iter().map(|l| (l.name.as_str(), l.color, l.visible)).collect();
    assert_eq!(names, [("Різ", [255, 0, 0], true), ("Різ (2)", [255, 0, 0], false), ("порожній", [255, 0, 0], true), ("#00ff00", [0, 255, 0], true)]);
    assert_eq!(i.doc.objects.iter().map(|o| o.layer).collect::<Vec<_>>(), [0, 0, 0, 1, 3]);
    assert_eq!(has(&i, Level::Note, "Власний колір"), 3);
}

#[test]
fn colour_layers_and_css() {
    let i = open(
        r#"width="100mm" height="100mm" viewBox="0 0 100 100""#,
        r##"<style>/* {} */ @media print { .b { stroke: green } } .a{stroke:red;fill:none} .b, line.b {stroke:rgb(0,0,255) !important;fill:none} #x{stroke:#123} g > path {stroke:lime}</style>
        <path class="a" d="M0 0h9"/><path class="a b" style="stroke:lime" d="M0 0h9"/><path id="x" class="a" d="M0 0h9"/><path class="a" style="stroke: Red" d="M0 0h9"/>
        <g color="#ff00ff" fill="none"><path stroke="currentColor" d="M0 0h9"/><path stroke="url(#g) #ff00ff" d="M0 0h9"/></g>"##,
    );
    let names: Vec<_> = i.doc.objects.iter().map(|o| i.doc.layers[o.layer].name.as_str()).collect();
    assert_eq!(names, ["#ff0000", "#0000ff", "#112233", "#ff0000", "#ff00ff", "#ff00ff"]);
    assert_eq!(i.doc.layers[1].color, [0, 0, 255]);
    assert_eq!(has(&i, Level::Note, "CSS"), 2);
    assert_eq!(has(&i, Level::Changed, "Градієнт"), 1);
}

#[test]
fn everything_lost_is_reported() {
    let i = open(
        r#"width="100mm" height="100mm" viewBox="0 0 100 100""#,
        r##"<defs><clipPath id="c"><rect width="5" height="5"/></clipPath></defs>
        <text x="5">Напис<tspan>!</tspan></text><text/><image href="file:///etc/passwd"/><use href="http://example.com/a.svg#b"/><use href="#немає"/><video/><щось/>
        <g display="none"><path d="M0 0h9"/><circle r="4"/></g><g visibility="hidden"><path d="M0 0h9"/><path visibility="visible" d="M0 0h9"/></g>
        <path stroke="none" fill="none" d="M0 0h9"/><rect width="0" height="5"/><path/><circle r="oops"/>
        <g stroke="red" fill="none"><path d="M0 0h9" stroke-dasharray="4 2" stroke-width="3" clip-path="url(#c)"/><path d="M0 0h9" stroke-dasharray="none" fill="red"/></g>
        <path d="M0 0h9 v oops"/><polygon points="0 0 5 5 9"/>"##,
    );
    for (n, text) in [
        (2, "Текст"),
        (1, "Зображення"),
        (1, "зовнішні файли"),
        (1, "немає у файлі"),
        (1, "video"),
        (1, "щось"),
        (2, "display:none"),
        (1, "visibility"),
        (1, "Невидима"),
        (2, "Порожня"),
        (1, "Зіпсовані розміри"),
    ] {
        assert_eq!(has(&i, Level::Skipped, text), n, "{text}: {:?}", i.report.items);
    }
    for (n, text) in [(3, "Заливка без обведення"), (1, "Заливку не"), (1, "Пунктир"), (1, "Обрізання"), (1, "Контур зіпсовано"), (1, "Список точок")]
    {
        assert_eq!(has(&i, Level::Changed, text), n, "{text}: {:?}", i.report.items);
    }
    assert_eq!(has(&i, Level::Note, "Товщину"), 1);
    assert_eq!(i.report.of(Level::Skipped).map(|i| i.count).sum::<usize>(), i.report.skipped);
    assert_eq!(i.report.imported, i.doc.objects.len());
}

#[test]
fn nested_views() {
    let i = page(
        r##"<symbol id="s" viewBox="0 0 10 10"><rect width="10" height="10"/></symbol><use xlink:href="#s" x="20" y="30" width="40" height="20"/>
        <svg x="10" y="10" width="20" height="20" viewBox="0 0 100 100"><circle cx="50%" cy="50" r="50"/></svg><use href="#later" x="5"/><g id="later"><path d="M0 0h9"/></g>"##,
    );
    let s = shapes(i);
    bounds(s[0].bounds().unwrap(), 30.0, 30.0, 50.0, 50.0);
    bounds(s[1].bounds().unwrap(), 10.0, 10.0, 30.0, 30.0);
    near(s[1].length(), 10.0 * TAU);
    bounds(s[2].bounds().unwrap(), 5.0, 0.0, 14.0, 0.0);
}

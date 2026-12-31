//! Читання PDF: чужі файли з відомими розмірами й звірка з poppler (tools/make_pdf_fixtures.py).
use rizak_core::{Bounds, Shape};
use rizak_formats::{Import, Level, Units, looks_like_pdf, pdf_pages, read_pdf, read_pdf_page, read_svg};
use serde_json::Value;
use std::{f64::consts::TAU, fs, path::PathBuf};

const PT: f64 = 25.4 / 72.0;

fn file(name: &str) -> Vec<u8> {
    let path = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/pdf")).join(name);
    fs::read(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"))
}
fn open(name: &str) -> Import {
    let i = read_pdf(file(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(i.report.seen, i.report.imported + i.report.skipped);
    assert_eq!(i.units, Some(Units::Mm));
    i
}
/// Сторінка 100 × 100 мм із таким вмістом; одиниця — пункт.
fn page(content: &str) -> Import {
    let i = read_pdf(raw(content.as_bytes(), "")).unwrap();
    assert_eq!(i.report.seen, i.report.imported + i.report.skipped);
    assert!(i.report.items.iter().all(|i| !i.text.contains("Файл пошкоджено")), "{:?}", i.report.items);
    i
}
fn raw(content: &[u8], resources: &str) -> Vec<u8> {
    let mut b = b"%PDF-1.4\n".to_vec();
    let mut at = vec![];
    let stream = [format!("<< /Length {} >>\nstream\n", content.len()).as_bytes(), content, b"\nendstream"].concat();
    let page = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 283.5 283.5] /Contents 4 0 R /Resources << {resources} >> >>");
    for (i, o) in [b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(), b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(), page.into_bytes(), stream].into_iter().enumerate() {
        at.push(b.len());
        b.extend([format!("{} 0 obj\n", i + 1).as_bytes(), &o, b"\nendobj\n"].concat());
    }
    let start = b.len();
    let rows: String = at.iter().map(|a| format!("{a:010} 00000 n \n")).collect();
    b.extend(format!("xref\n0 5\n0000000000 65535 f \n{rows}trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n").bytes());
    b
}
fn shapes(i: Import) -> Vec<Shape> {
    i.doc.objects.into_iter().map(|o| o.shape).collect()
}
fn has(i: &Import, level: Level, text: &str) -> usize {
    i.report.of(level).filter(|i| i.text.contains(text)).map(|i| i.count).sum()
}
fn sides(b: Bounds) -> [f64; 4] {
    [b.min.x, b.min.y, b.max.x, b.max.y]
}
/// Найбільша різниця між сторонами двох габаритів.
fn gap(a: [f64; 4], b: [f64; 4]) -> f64 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
}
#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} замість {b}");
}

/// Нахилений еліпс у PDF — чотири криві Безьє з похибкою 0,027 % радіуса; решта малюнків має збігатися до мікрометра.
fn tolerance(name: &str) -> f64 {
    if ["transforms", "ink_transforms", "gs_14", "gs_17"].contains(&name) { 3e-3 } else { 1e-3 }
}

#[test]
fn known_sizes() {
    let all: Value = serde_json::from_slice(&file("expected.json")).unwrap();
    let mut worst = 0f64;
    for (name, want) in all.as_object().unwrap() {
        let want: Vec<f64> = want.as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        let got = sides(open(&format!("{name}.pdf")).doc.bounds().unwrap());
        let d = gap(got, [want[0], want[1], want[2], want[3]]);
        println!("{name}: {d:.6} мм");
        assert!(d < tolerance(name), "{name}: {got:?} замість {want:?}");
        worst = worst.max(d);
    }
    println!("найбільша різниця {worst:.6} мм");
}

/// Той самий малюнок із SVG напряму й через Inkscape → PDF: кожна фігура на своєму місці.
#[test]
fn same_as_svg() {
    for name in ["shapes_mm", "path_commands", "arcs", "transforms", "inches_fit", "stretched_pt", "px_no_viewbox", "use_symbol", "nested_svg", "layers"] {
        let svg = fs::read(format!("{}/tests/svg/{name}.svg", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let svg = read_svg(svg).unwrap();
        let units = svg.units.unwrap_or(Units::Px);
        let (svg, _) = svg.into_mm(units);
        let pdf = open(&format!("ink_{name}.pdf"));
        // у PDF дуги стають кривими, тож фігур може бути більше, а елементів — стільки ж
        let (a, b) = (sides(svg.bounds().unwrap()), sides(pdf.doc.bounds().unwrap()));
        println!("{name}: {:.6} мм, елементів {}", gap(a, b), pdf.report.imported);
        assert!(gap(a, b) < tolerance(name), "{name}: {b:?} замість {a:?}");
        // перша фігура всюди без нахилених еліпсів
        let first = |d: &rizak_core::Document| sides(d.objects[0].shape.bounds().unwrap());
        if name == "transforms" {
            assert!(gap(first(&svg), first(&pdf.doc)) < 1e-3, "{:?} {:?}", first(&svg), first(&pdf.doc));
        }
        let length = |s: &mut dyn Iterator<Item = &Shape>| s.map(|s| s.length()).sum::<f64>();
        let (a, b) = (length(&mut svg.objects.iter().map(|o| &o.shape)), length(&mut pdf.doc.objects.iter().map(|o| &o.shape)));
        assert!((a - b).abs() < a * 3e-4, "{name}: довжина {b} замість {a}");
    }
}

/// Друга незалежна звірка: poppler перетворює ті самі PDF на SVG.
#[test]
fn same_as_poppler() {
    let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/pdf"));
    let mut n = 0;
    for path in fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "svg")) {
        let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
        // UserUnit poppler не враховує; raw_lost, raw_layers і cairo_mixed показують інакше: літери там — контури, прихованого немає
        if ["raw_userunit", "raw_lost", "raw_layers", "cairo_mixed"].contains(&name.as_str()) {
            continue;
        }
        let (svg, _) = read_svg(fs::read(&path).unwrap()).unwrap().into_mm(Units::Mm);
        let pdf = open(&format!("{name}.pdf"));
        let (a, b) = (sides(svg.bounds().unwrap()), sides(pdf.doc.bounds().unwrap()));
        println!("{name}: {:.6} мм, фігур {}", gap(a, b), pdf.doc.objects.len());
        assert!(gap(a, b) < 2e-3, "{name}: {b:?} замість {a:?}");
        assert_eq!(svg.objects.len(), pdf.doc.objects.len(), "{name}");
        n += 1;
    }
    assert!(n >= 20, "звірено лише {n}");
}

#[test]
fn circle_stays_a_curve() {
    for (n, x) in [(1, 15.0), (2, 25.0), (3, 35.0)] {
        let i = read_pdf_page(file("cairo_pages.pdf"), n).unwrap();
        assert_eq!(has(&i, Level::Note, "Сторінок у файлі: 3"), 1);
        assert_eq!(has(&i, Level::Note, &format!("лише сторінку {n}")), 1);
        let s = shapes(i);
        let [c @ Shape::Spline(_)] = &s[..] else { panic!("{s:?}") };
        assert!(gap(sides(c.bounds().unwrap()), [x, 30.0, x + 10.0, 40.0]) < 1e-3);
        assert!((c.length() - 5.0 * TAU).abs() < 0.01);
        assert!(c.is_closed());
    }
    assert_eq!(pdf_pages(&file("cairo_pages.pdf")), Ok(3));
    assert_eq!(pdf_pages(&file("raw_packed.pdf")), Ok(1));
    for n in [0, 4, usize::MAX] {
        assert!(read_pdf_page(file("cairo_pages.pdf"), n).unwrap_err().contains("усього сторінок 3"));
    }
}

#[test]
fn path_commands() {
    let s = shapes(page("10 10 m 20 10 l 20 30 l S  10 10 m 20 10 l 20 30 l s  5 6 -30 40 re S"));
    let [Shape::Path { v: a, closed: false }, Shape::Path { v: b, closed: true }, r @ Shape::Path { v: c, closed: true }] = &s[..] else { panic!("{s:?}") };
    assert_eq!((a.len(), b.len(), c.len()), (3, 3, 4));
    near(r.length(), 140.0 * PT);
    near(r.bounds().unwrap().min.x, -25.0 * PT);
    // підшляхи — окремі об'єкти; після h новий починається з початку попереднього
    let i = page("0 0 m 10 0 l h 0 10 l 50 50 m 60 60 l 99 99 m 1 1 2 2 re B*");
    assert_eq!(i.report.imported, 1);
    let s = shapes(i);
    assert!(matches!(&s[..], [Shape::Path { closed: true, .. }, Shape::Line { .. }, Shape::Line { .. }, Shape::Path { closed: true, .. }]), "{s:?}");
    near(s[1].bounds().unwrap().max.y, 10.0 * PT);
    // v: перша керівна точка — поточна; y: друга керівна — кінець
    for (d, ctrl) in [("0 0 m 1 2 3 4 5 6 c S", [1.0, 2.0, 3.0, 4.0]), ("7 8 m 3 4 5 6 v S", [7.0, 8.0, 3.0, 4.0]), ("0 0 m 1 2 5 6 y S", [1.0, 2.0, 5.0, 6.0])] {
        let s = shapes(page(d));
        let [Shape::Spline(c)] = &s[..] else { panic!("{s:?}") };
        let c = c.ctrl();
        [c[1].x, c[1].y, c[2].x, c[2].y, c[3].x, c[3].y].iter().zip(ctrl.iter().chain(&[5.0, 6.0])).for_each(|(a, b)| near(*a, b * PT));
    }
    // прямі й криві одного контуру: ламана, сплайн, ламана
    let s = shapes(page("0 0 m 9 0 l 9 9 l 9 12 3 12 0 9 c 0 5 l h S"));
    assert!(matches!(&s[..], [Shape::Path { closed: false, .. }, Shape::Spline(_), Shape::Path { closed: false, .. }]), "{s:?}");
    // заливка замикає контур сама, обведення — ні
    assert!(matches!(shapes(page("0 0 m 9 0 l 9 9 l f"))[..], [Shape::Path { closed: true, .. }]));
    assert!(matches!(shapes(page("0 0 m 9 0 l 9 9 l B"))[..], [Shape::Path { closed: false, .. }]));
}

#[test]
fn state_and_matrices() {
    let s = shapes(page("q 2 0 0 3 10 20 cm q 1 0 0 1 5 5 cm 0 0 m 1 1 l S Q 0 0 m 1 1 l S Q Q 0 0 m 1 1 l S"));
    let at: Vec<_> = s.iter().map(|s| sides(s.bounds().unwrap()).map(|v| v / PT)).collect();
    for (a, b) in at.iter().zip([[20.0, 35.0, 22.0, 38.0], [10.0, 20.0, 12.0, 23.0], [0.0, 0.0, 1.0, 1.0]]) {
        assert!(gap(*a, b) < 1e-9, "{a:?}");
    }
    // дивні, але зрозумілі числа
    let s = shapes(page("+1. -.5 m 4-2 --3 l S"));
    assert!(gap(sides(s[0].bounds().unwrap()), [PT, -3.0 * PT, 4.0 * PT, -0.5 * PT]) < 1e-9, "{s:?}");
}

#[test]
fn colours() {
    let space = "/ColorSpace << /Icc [/ICCBased 4 0 R] /Spot [/Separation /CutContour /DeviceCMYK << /FunctionType 2 /Domain [0 1] /C0 [0 0 0 0] /C1 [0 1 1 0] /N 1 >>] \
        /Idx [/Indexed /DeviceRGB 1 <00FF00 0000FF>] /Odd [/DeviceN [/A /B] /DeviceCMYK << /FunctionType 4 >>] /No [/Separation /None /DeviceGray 4 0 R] >>";
    for (set, name) in [
        ("", "#000000"),
        ("1 0 0 RG", "#ff0000"),
        ("0.5 G", "#808080"),
        ("0 1 1 0 K", "#ff0000"),
        ("0 0 0 1 K", "#000000"),
        ("/DeviceRGB CS 0 1 0 SC", "#00ff00"),
        ("/DeviceCMYK CS", "#000000"),
        ("/Icc CS 0 0 1 SCN", "#0000ff"),
        ("/Spot CS 1 SCN", "#ff0000"),
        ("/Spot CS 0 SCN", "#ffffff"),
        ("/Idx CS 1 SCN", "#0000ff"),
        ("/Odd CS 0.2 1 SCN", "#000000"),
    ] {
        let i = read_pdf(raw(format!("{set} 0 0 m 9 9 l S").as_bytes(), space)).unwrap();
        assert_eq!(i.doc.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), [name], "{set}");
        assert_eq!(has(&i, Level::Note, "Особливу фарбу"), set.starts_with("/Odd") as usize);
    }
    let i = read_pdf(raw(b"/No CS 1 SCN 0 0 m 9 9 l S", space)).unwrap();
    assert_eq!(has(&i, Level::Skipped, "Невидима"), 1);
    // колір шару — обведення, а без нього заливка
    let i = page("1 0 0 RG 0 0 1 rg 0 0 9 9 re B 0 0 9 9 re f");
    assert_eq!(i.doc.layers.iter().map(|l| l.color).collect::<Vec<_>>(), [[255, 0, 0], [0, 0, 255]]);
}

#[test]
fn layers() {
    let i = open("raw_layers.pdf");
    let names: Vec<_> = i.doc.layers.iter().map(|l| (l.name.as_str(), l.color, l.visible)).collect();
    let (red, blue) = ([255, 0, 0], [0, 0, 255]);
    let want = [("Різання — ґанок", red, true), ("Engrave – (0,5)", blue, true), ("Прихований", blue, false), ("Різання — ґанок (2)", blue, true), ("#00ff00", [0, 255, 0], true)];
    assert_eq!(names, want);
    let at: Vec<_> = i.doc.objects.iter().map(|o| ((o.shape.bounds().unwrap().min.y / PT).round() as i32, o.layer)).collect();
    // 50 — набір шарів, 80 — форма зі своїм шаром
    assert_eq!(at, [(10, 0), (20, 0), (30, 1), (35, 1), (40, 2), (45, 1), (50, 0), (60, 3), (70, 4), (80, 1), (90, 4)]);
    assert_eq!(has(&i, Level::Note, "приховано"), 1);
}

#[test]
fn everything_lost_is_reported() {
    let i = open("raw_lost.pdf");
    for (n, text) in [(2, "Текст"), (2, "Зображення"), (1, "Градієнт (sh)"), (2, "Невидима"), (1, "Примітка")] {
        assert_eq!(has(&i, Level::Skipped, text), n, "{text}: {:?}", i.report.items);
    }
    for (n, text) in [(3, "Заливка без обведення"), (1, "Заливку не"), (1, "візерунок"), (1, "Пунктир"), (1, "(oops)")] {
        assert_eq!(has(&i, Level::Changed, text), n, "{text}: {:?}", i.report.items);
    }
    assert_eq!(has(&i, Level::Note, "відсікання"), 2);
    assert_eq!((i.report.imported, i.report.skipped), (6, 8));
    assert_eq!(i.report.of(Level::Skipped).map(|i| i.count).sum::<usize>(), i.report.skipped);
    // після картинки з «EI» у даних усе на місці
    near(i.doc.objects.last().unwrap().shape.length(), 30.0 * PT);

    let i = open("cairo_mixed.pdf");
    assert_eq!((has(&i, Level::Skipped, "Текст"), has(&i, Level::Skipped, "Зображення")), (1, 1), "{:?}", i.report.items);
    assert!(has(&i, Level::Skipped, "Градієнт") + has(&i, Level::Changed, "Градієнт") == 1, "{:?}", i.report.items);
    let b: Vec<_> = i.doc.objects.iter().map(|o| sides(o.shape.bounds().unwrap())).collect();
    assert!(b.iter().any(|b| gap(*b, [10.0, 70.0, 40.0, 90.0]) < 1e-3), "{b:?}");
    assert!(b.iter().any(|b| gap(*b, [10.0, 15.0, 40.0, 30.0]) < 1e-3), "{b:?}");
}

#[test]
fn forms_and_filters() {
    let i = open("raw_forms.pdf");
    // форма намальована двічі, і у кожній копії є дві спроби намалювати саму себе
    assert_eq!((i.report.imported, has(&i, Level::Skipped, "сама себе")), (5, 4), "{:?}", i.report.items);
    let i = open("raw_filters.pdf");
    assert_eq!((i.report.imported, i.report.items.len()), (4, 1), "{:?}", i.report.items);
    for name in ["raw_packed.pdf", "gs_14.pdf", "gs_17.pdf", "raw_filters.pdf"] {
        assert_eq!(has(&open(name), Level::Changed, "пошкоджено"), 0, "{name}");
    }
}

#[test]
fn which_files_are_pdf() {
    assert!(looks_like_pdf(&file("raw_illustrator.pdf")) && looks_like_pdf(b"\xef\xbb\xbf\r\n%PDF-1.3"));
    assert!(!looks_like_pdf(&file("old_postscript.ai")) && !looks_like_pdf(b"") && !looks_like_pdf(b"<svg/>"));
    let e = read_pdf(file("old_postscript.ai")).unwrap_err();
    assert!(e.contains("PostScript") && e.contains("сумісний із PDF"), "{e}");
    let e = read_pdf(file("gs_locked.pdf")).unwrap_err();
    assert!(e.contains("шифруванням"), "{e}");
    assert_eq!(pdf_pages(&file("gs_locked.pdf")).unwrap_err(), e);
    // сміття перед заголовком зсуває всі адреси
    let i = read_pdf([b"garbage\r\n", &file("raw_packed.pdf")[..]].concat()).unwrap();
    assert_eq!(i.doc.objects.len(), 2);
}

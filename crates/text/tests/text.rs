use rizak_core::{Document, NestOptions, Object, OffsetOptions, Shape, nest, offset, split_parts};
use rizak_formats::{Format, Import, Units};
use rizak_text::{Align, Font, FontInfo, TextOptions, TextShapes, system_fonts, text_to_shapes};
use std::path::PathBuf;

const DEJAVU: &[u8] = include_bytes!("fonts/DejaVuSans.ttf");
const AWESOME: &[u8] = include_bytes!("fonts/FontAwesome.otf");
const NIMBUS: &str = "/usr/share/fonts/opentype/urw-base35/NimbusRoman-Regular.otf";
const CJK: &str = "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc";

fn dejavu() -> Font {
    Font::from_bytes(DEJAVU.to_vec(), 0).unwrap()
}
/// Шрифт системи, якого на іншій машині може не бути.
fn installed(path: &str, index: u32) -> Option<Font> {
    let info = FontInfo { family: String::new(), style: String::new(), bold: false, italic: false, ukrainian: true, path: PathBuf::from(path), index };
    if !info.path.exists() {
        println!("немає {path}, пропускаю");
        return None;
    }
    Some(Font::load(&info).unwrap())
}
fn at(size: f64) -> TextOptions {
    TextOptions { size, ..Default::default() }
}
fn set(font: &Font, text: &str, o: &TextOptions) -> TextShapes {
    text_to_shapes(font, text, o).unwrap()
}
fn doc(shapes: Vec<Shape>) -> Document {
    let mut d = Document::default();
    let layer = d.layer("Напис");
    d.objects = shapes.into_iter().map(|s| Object::new(layer, s)).collect();
    d
}
#[track_caller]
fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} != {b}");
}
fn edges(b: rizak_core::Bounds) -> [f64; 4] {
    [b.min.x, b.min.y, b.max.x, b.max.y]
}

/// Ширина, кількість контурів і габарит в одиницях шрифту — від справжнього FreeType (tools/check_text.py), а не від цього коду.
#[test]
fn matches_freetype() {
    let check = |font: &Font, em: f64, text: &str, width: f64, contours: usize, bounds: [f64; 4]| {
        let t = set(font, text, &at(100.0));
        let k = 100.0 / em;
        near(t.lines[0], width * k, 1e-6);
        assert_eq!((t.shapes.len(), t.missing.len()), (contours, 0), "{text}");
        edges(t.bounds.unwrap()).iter().zip(bounds).for_each(|(a, b)| near(*a, b * k, 0.006 * k));
        // ядро міряє криві ламаною, тому трохи грубіше
        edges(doc(t.shapes).bounds().unwrap()).iter().zip(bounds).for_each(|(a, b)| near(*a, b * k, 1e-3));
    };
    let f = dejavu();
    check(&f, 2048.0, "Їжак", 4941.0, 7, [6.0, -29.0, 4873.0, 1870.0]);
    check(&f, 2048.0, "Ґанок з'їв", 10412.0, 15, [201.0, -29.0, 10291.0, 1799.0]);
    check(&f, 2048.0, "об’єднання", 12211.0, 15, [113.0, -283.0, 12037.0, 1591.0]);
    check(&f, 2048.0, "AVATo fi", 7879.0, 10, [16.0, -29.0, 7687.0, 1556.0]);
    check(&f, 2048.0, "О о В б Д 8 & @", 16638.0, 18, [115.0, -356.0, 16495.0, 1591.0]);
    // кубічні криві (CFF)
    let f = Font::from_bytes(AWESOME.to_vec(), 0).unwrap();
    check(&f, 1792.0, "\u{f015}\u{f013}\u{f0c4}", 4992.0, 11, [25.86, -128.0, 4992.27, 1408.0]);
    check(&f, 1792.0, "\u{f004}\u{f1b2}", 3584.0, 4, [0.0, -256.0, 3456.0, 1408.0]);
    if let Some(f) = installed(NIMBUS, 0) {
        check(&f, 1000.0, "Їжак", 1954.0, 7, [18.0, -7.0, 1977.0, 835.0]);
        check(&f, 1000.0, "Ґанок з'їв", 3922.0, 15, [15.0, -7.0, 3873.0, 791.0]);
    }
}

/// Прямі — ламаною, криві — сплайном того степеня, який у шрифті; кожен контур замкнений і один.
#[test]
fn contours_are_exact_and_closed() {
    let t = set(&dejavu(), "Го", &at(2048.0));
    let [Shape::Path { v, closed: true }, Shape::Spline(outer), Shape::Spline(inner)] = &t.shapes[..] else { panic!("{:?}", t.shapes) };
    assert!(v.len() == 6 && v.iter().all(|v| v.bulge == 0.0 && v.p.x.fract() == 0.0 && v.p.y.fract() == 0.0));
    assert!(outer.degree() == 2 && inner.degree() == 2 && outer.weights().is_empty());
    let t = set(&Font::from_bytes(AWESOME.to_vec(), 0).unwrap(), "\u{f004}", &at(10.0));
    assert!(matches!(&t.shapes[..], [Shape::Spline(s)] if s.degree() == 3));
    // у «В» прямі й дуги в одному контурі: пряма ділянка сплайна справді пряма
    let t = set(&dejavu(), "В", &at(2048.0));
    assert!(t.shapes.iter().all(|s| s.is_closed() && matches!(s, Shape::Spline(_))));
    let left = t.bounds.unwrap().min.x;
    let p = t.shapes.iter().flat_map(|s| s.flatten(0.5)).filter(|p| p.x < left + 1.0).collect::<Vec<_>>();
    assert!(p.len() >= 2 && p.iter().all(|p| p.x == left));
    let t = set(&dejavu(), "Щєї ґі ЙУТ, 8&@%", &at(7.3));
    assert!(t.shapes.iter().all(Shape::is_closed));
}

#[test]
fn letters_become_parts_with_holes() {
    for (text, holes) in [("О", 1), ("о", 1), ("В", 2), ("8", 2), ("Г", 0)] {
        let parts = split_parts(&doc(set(&dejavu(), text, &at(50.0)).shapes), &[]);
        assert_eq!((parts.parts.len(), parts.parts[0].holes.len(), parts.loose.len()), (1, holes, 0), "{text}");
    }
    // ї — основа й дві крапки
    assert_eq!(split_parts(&doc(set(&dejavu(), "ї", &at(50.0)).shapes), &[]).parts.len(), 3);
}

#[test]
fn text_can_be_offset_and_nested() {
    let t = set(&dejavu(), "Обід", &at(60.0));
    let b = t.bounds.unwrap();
    let d = doc(t.shapes);
    let all: Vec<_> = (0..d.objects.len()).collect();
    let o = offset(&d, &all, 0, &OffsetOptions { distance: 1.0, region: true, ..Default::default() }).unwrap();
    assert_eq!((o.vanished, o.skipped, o.objects.len()), (0, 0, d.objects.len()));
    let grown = o.objects.iter().filter_map(|o| o.shape.bounds()).reduce(rizak_core::Bounds::union).unwrap();
    near(grown.width(), b.width() + 2.0, 0.03);
    near(grown.height(), b.height() + 2.0, 0.03);
    let parts = split_parts(&d, &[]);
    let n = nest(&d, &parts, &NestOptions { width: 200.0, height: 200.0, seconds: 1.0, ..Default::default() }, |_| true).unwrap();
    assert_eq!((n.placed.len(), n.too_big.len()), (parts.parts.len(), 0));
}

#[test]
fn survives_saving() {
    let t = set(&dejavu(), "Їжак & Ґава\n№ 8", &TextOptions { align: Align::Center, ..at(33.0) });
    let d = doc(t.shapes.clone());
    let back = |i: Import, units| i.into_mm(units).0;
    for (format, tol) in [(Format::Dxf, 1e-6), (Format::Svg, 1e-5)] {
        let bytes = format.write(&d).unwrap().bytes;
        let read = back(format.read(bytes).unwrap(), Units::Mm);
        edges(read.bounds().unwrap()).iter().zip(edges(d.bounds().unwrap())).for_each(|(a, b)| near(*a, b, tol));
        assert_eq!(split_parts(&read, &[]).parts.len(), split_parts(&d, &[]).parts.len());
    }
    // у DXF кожен контур лишається одним об'єктом
    assert_eq!(Format::Dxf.read(Format::Dxf.write(&d).unwrap().bytes).unwrap().into_mm(Units::Mm).0.objects.len(), t.shapes.len());
}

#[test]
fn lines_spacing_and_alignment() {
    let f = dejavu();
    let one = |s: &str, o: &TextOptions| set(&f, s, o);
    let (wide, narrow) = (one("Шшш", &at(20.0)).lines[0], one("і", &at(20.0)).lines[0]);
    for (align, x) in [(Align::Left, 0.0), (Align::Center, (wide - narrow) / 2.0), (Align::Right, wide - narrow)] {
        for text in ["Шшш\nі", "Шшш\r\nі", "Шшш  \nі ", "Шшш\rі"] {
            let o = TextOptions { line_spacing: 1.5, align, ..at(20.0) };
            let t = one(text, &o);
            assert_eq!(t.lines, [wide, narrow], "{text:?}");
            let (alone, second) = (one("і", &o), t.shapes[t.shapes.len() - 1].bounds().unwrap());
            let last = alone.shapes[alone.shapes.len() - 1].bounds().unwrap();
            near(second.min.x, last.min.x + x, 1e-9);
            near(second.min.y, last.min.y - 30.0, 1e-9);
        }
    }
    // між літерами — рівно стільки, скільки просили, і не після останньої
    let o = TextOptions { letter_spacing: 2.5, ..at(20.0) };
    near(one("Шшш", &o).lines[0], wide + 5.0, 1e-9);
    near(one("Ш", &o).lines[0], one("Ш", &at(20.0)).lines[0], 1e-9);
    assert_eq!(one("а\n\nб", &at(5.0)).lines.len(), 3);
    assert_eq!(one("\tі", &at(5.0)).lines, one("    і", &at(5.0)).lines);
    let empty = one("", &at(5.0));
    assert!(empty.shapes.is_empty() && empty.bounds.is_none() && empty.lines == [0.0]);
}

#[test]
fn kerning_can_be_disabled() {
    let f = dejavu();
    let width = |s: &str, kerning| set(&f, s, &TextOptions { kerning, ..at(2048.0) }).lines[0];
    // ширини літер A і V у DejaVu Sans — по 1401 одиниці, кернінг пари — мінус 131
    near(width("AV", false), 2802.0, 1e-9);
    near(width("AV", true), 2671.0, 1e-9);
}

#[test]
fn cap_height_in_millimetres() {
    let f = dejavu();
    let t = set(&f, "Н", &at(f.size_for_cap_height(20.0).unwrap()));
    near(t.bounds.unwrap().height(), 20.0, 1e-9);
    assert!(f.size_for_cap_height(0.0).is_err() && f.size_for_cap_height(f64::NAN).is_err());
    // у шрифті самих значків великих літер немає
    assert!(Font::from_bytes(AWESOME.to_vec(), 0).unwrap().size_for_cap_height(5.0).unwrap_err().contains("великих літер"));
}

/// Нічого не зникає мовчки.
#[test]
fn missing_characters_are_reported() {
    let f = dejavu();
    let t = set(&f, "Дім 漢字 漢!\u{7}", &at(10.0));
    assert_eq!(t.missing, ['漢', '字', '\u{7}']);
    assert_eq!(t.shapes.len(), set(&f, "Дім!", &at(10.0)).shapes.len());
    // пробіли й невидимі знаки — не пропажа
    assert!(set(&f, "а б\u{a0}в\u{ad}г\u{200d}ґ\u{feff}", &at(10.0)).missing.is_empty());
    let awesome = Font::from_bytes(AWESOME.to_vec(), 0).unwrap();
    assert_eq!(set(&awesome, "Їж\u{f004}", &at(10.0)).missing, ['Ї', 'ж']);
}

/// Розкладена літера (основа + надрядковий знак) — та сама, що й готова.
#[test]
fn combining_marks() {
    let f = dejavu();
    for (split, whole) in [("и\u{306}", "й"), ("і\u{308}", "ї"), ("І\u{308}", "Ї")] {
        assert_eq!(set(&f, split, &at(10.0)), set(&f, whole, &at(10.0)));
    }
    let t = set(&f, "за\u{301}мок", &at(10.0));
    assert!(t.missing.is_empty() && t.shapes.len() == set(&f, "замок", &at(10.0)).shapes.len() + 1);
}

/// За номерами вікно збирає контури однієї літери в групу.
#[test]
fn glyph_numbers() {
    let t = set(&dejavu(), "Оїа\u{301} В\n\nі", &at(10.0));
    let of = |line, letter| t.glyphs.iter().filter(|g| **g == (line, letter)).count();
    assert_eq!(t.glyphs.len(), t.shapes.len());
    // «О» — два контури, «ї» — три, «а» з наголосом — три, пробіл — жодного, «В» — три
    assert_eq!([of(0, 0), of(0, 1), of(0, 2), of(0, 3), of(0, 4), of(2, 0)], [2, 3, 3, 0, 3, 2]);
    assert!(t.glyphs.is_sorted());
}

/// Цифри в тексті справа наліво лишаються зліва направо.
#[test]
fn right_to_left() {
    let f = dejavu();
    let t = set(&f, "שלום 12", &at(10.0));
    let digits = set(&f, "12", &at(10.0));
    assert!(t.missing.is_empty());
    for (a, b) in t.shapes.iter().zip(&digits.shapes) {
        near(a.bounds().unwrap().min.x, b.bounds().unwrap().min.x, 1e-9);
    }
}

#[test]
fn collections() {
    // дві однакові гарнітури в одному файлі: зсуви таблиць рахуються від початку файла
    let mut ttc = b"ttcf\0\x01\0\0\0\0\0\x02\0\0\0\x14\0\0\0\x14".to_vec();
    let shift = ttc.len() as u32;
    ttc.extend(DEJAVU);
    for i in 0..usize::from(DEJAVU[5]) {
        let at = shift as usize + 12 + i * 16 + 8;
        let offset = u32::from_be_bytes(ttc[at..at + 4].try_into().unwrap()) + shift;
        ttc[at..at + 4].copy_from_slice(&offset.to_be_bytes());
    }
    let same = set(&dejavu(), "Їжак", &at(10.0));
    for index in [0, 1] {
        assert_eq!(set(&Font::from_bytes(ttc.clone(), index).unwrap(), "Їжак", &at(10.0)), same);
    }
    assert!(Font::from_bytes(ttc, 2).is_err());
    if let Some(f) = installed(CJK, 3) {
        assert!(set(&f, "漢字", &at(10.0)).missing.is_empty());
    }
}

#[test]
fn system_font_list() {
    let fonts = system_fonts();
    for f in &fonts {
        assert!(!f.family.is_empty() && !f.style.is_empty() && f.path.is_file(), "{f:?}");
    }
    let Some(f) = fonts.iter().find(|f| f.family == "DejaVu Sans" && f.style == "Bold") else {
        return println!("DejaVu Sans Bold не встановлено, пропускаю");
    };
    assert!(f.bold && !f.italic && f.ukrainian);
    assert!(set(&Font::load(f).unwrap(), "Щоб і ґава з’їла", &at(10.0)).missing.is_empty());
}

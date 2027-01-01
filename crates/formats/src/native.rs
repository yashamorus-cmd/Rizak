//! Власний запис креслення без втрат: для копії відновлення.
//!
//! Текст UTF-8, запис на рядок:
//! ```text
//! rizak-native 2
//! report 5 3 2
//! item skipped 2 Текст поки не переноситься
//! place Назва шару
//! layer ff7f00 1 Назва шару
//! object 0 3,7 path 1 0.0 0.0 0.5 10.0 0.0 0.0
//! end 1 1
//! ```
//! Звіт відкриття — скільки об'єктів у файлі, перенесено, пропущено. Зауваження — вид, скільки разів, текст; його шар — окремим рядком.
//! У записі версії 1 звіту немає.
//! Шар — колір, видимість, назва. Об'єкт — номер шару, групи від внутрішньої (або `-`), вид фігури, числа.
//! Останній рядок — скільки шарів і об'єктів: без нього файл обрізано.
use crate::{Item, Level, Report};
use rizak_core::{Document, Layer, Object, Shape, Spline, Vertex, pt, tf, tr};
use std::fmt::Write;
use std::str::{FromStr, Split};

const MARK: &str = "rizak-native";
const VERSION: u32 = 2;
/// Більшого не читаємо: пам'яті креслення займає в кілька разів більше, ніж файл.
pub const MAX_BYTES: usize = 1 << 30;
const NO_GROUPS: &str = "-";
/// Розділяє вузли, точки й ваги кривої.
const PART: &str = "|";
const LEVELS: [(Level, &str); 3] = [(Level::Skipped, "skipped"), (Level::Changed, "changed"), (Level::Note, "note")];

/// visible — видимість шарів у вікні: у документі вона лишається такою, як у відкритому файлі.
/// Об'єкти, яких не прийме читання (нескінченні числа, неіснуючий шар), пропускаємо: через один такий пропала б уся копія.
pub fn write_native(doc: &Document, visible: &[bool], report: &Report) -> Vec<u8> {
    let mut out = format!("{MARK} {VERSION}\n");
    write_report(&mut out, report);
    for (i, l) in doc.layers.iter().enumerate() {
        let [r, g, b] = l.color;
        put(&mut out, format_args!("layer {r:02x}{g:02x}{b:02x} {} {}\n", visible.get(i).copied().unwrap_or(l.visible) as u8, escape(&l.name)));
    }
    let mut count = 0;
    for o in doc.objects.iter().filter(|o| o.layer < doc.layers.len()) {
        let start = out.len();
        if write_object(&mut out, o) {
            count += 1;
        } else {
            out.truncate(start);
        }
    }
    put(&mut out, format_args!("end {} {count}\n", doc.layers.len()));
    out.into_bytes()
}

fn put(out: &mut String, text: std::fmt::Arguments) {
    let _ = out.write_fmt(text); // запис у рядок не буває невдалим
}

fn write_report(out: &mut String, r: &Report) {
    put(out, format_args!("report {} {} {}\n", r.seen, r.imported, r.skipped));
    for i in &r.items {
        let level = LEVELS.iter().find(|l| l.0 == i.level).map_or("note", |l| l.1);
        put(out, format_args!("item {level} {} {}\n", i.count, escape(&i.text)));
        if !i.layer.is_empty() {
            put(out, format_args!("place {}\n", escape(&i.layer)));
        }
    }
}

/// false — серед чисел є нескінченність або NaN.
fn write_object(out: &mut String, o: &Object) -> bool {
    let groups: Vec<String> = o.groups.iter().map(u32::to_string).collect();
    put(out, format_args!("object {} {} ", o.layer, if groups.is_empty() { NO_GROUPS.into() } else { groups.join(",") }));
    let ok = match &o.shape {
        Shape::Line { a, b } => write_shape(out, "line", [a.x, a.y, b.x, b.y]),
        Shape::Arc { c, r, start, sweep } => write_shape(out, "arc", [c.x, c.y, *r, *start, *sweep]),
        Shape::Circle { c, r } => write_shape(out, "circle", [c.x, c.y, *r]),
        Shape::Ellipse { c, u, v, start, sweep } => write_shape(out, "ellipse", [c.x, c.y, u.x, u.y, v.x, v.y, *start, *sweep]),
        Shape::Path { v, closed } => write_shape(out, if *closed { "path 1" } else { "path 0" }, v.iter().flat_map(|v| [v.p.x, v.p.y, v.bulge])),
        Shape::Spline(s) => {
            write_shape(out, &format!("spline {}", s.degree()), s.knots().iter().copied())
                && write_shape(out, " |", s.ctrl().iter().flat_map(|p| [p.x, p.y]))
                && write_shape(out, " |", s.weights().iter().copied())
        }
    };
    out.push('\n');
    ok
}

fn write_shape(out: &mut String, name: &str, numbers: impl IntoIterator<Item = f64>) -> bool {
    out.push_str(name);
    // {:?} — найкоротший запис, який читається назад біт у біт; великі й малі числа — зі степенем
    numbers.into_iter().all(|v| {
        put(out, format_args!(" {v:?}"));
        v.is_finite()
    })
}

/// Текст одним рядком: для назв і шляхів.
pub fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r")
}

/// None — незнайоме сполучення з `\`.
pub fn unescape(text: &str) -> Option<String> {
    let (mut out, mut chars) = (String::with_capacity(text.len()), text.chars());
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next()? {
                '\\' => '\\',
                'n' => '\n',
                'r' => '\r',
                _ => return None,
            },
            c => c,
        });
    }
    Some(out)
}

/// Файл міг зіпсуватися або бути чужим: будь-які байти дають помилку, а не паніку.
pub fn read_native(bytes: &[u8]) -> Result<(Document, Report), String> {
    if bytes.len() > MAX_BYTES {
        return Err(tr("Запис креслення завеликий.").into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| tr("Запис креслення зіпсовано: це не текст."))?;
    let mut lines = text.split('\n');
    check_version(lines.next().unwrap_or_default())?;
    let (mut doc, mut report) = (Document::default(), Report::default());
    for (i, line) in lines.by_ref().enumerate() {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let read = match word {
            "report" => read_counts(rest).map(|[seen, imported, skipped]| report = Report { seen, imported, skipped, ..std::mem::take(&mut report) }),
            "item" => read_item(rest).map(|i| report.items.push(i)),
            "place" => report.items.last_mut().zip(unescape(rest)).map(|(i, layer)| i.layer = layer),
            "layer" => read_layer(rest).map(|l| doc.layers.push(l)),
            "object" => read_object(rest, doc.layers.len()).map(|o| doc.objects.push(o)),
            "end" if rest == format!("{} {}", doc.layers.len(), doc.objects.len()) => break,
            _ => None,
        };
        // перший рядок — позначка, і людина рахує з одиниці
        read.ok_or_else(|| tf!("Запис креслення зіпсовано: рядок {}.", i + 2))?;
    }
    // після останнього запису — лише кінець його рядка
    if lines.next() != Some("") || lines.next().is_some() {
        return Err(tr("Запис креслення зіпсовано: кінець файла не на місці.").into());
    }
    Ok((doc, report))
}

fn check_version(line: &str) -> Result<(), String> {
    match line.split_once(' ').filter(|(mark, _)| *mark == MARK).and_then(|(_, v)| v.parse::<u32>().ok()) {
        Some(1..=VERSION) => Ok(()),
        Some(v) if v > VERSION => Err(tr("Запис створила новіша версія Rizak. Оновіть програму.").into()),
        _ => Err(tr("Це не запис креслення Rizak.").into()),
    }
}

fn read_counts(text: &str) -> Option<[usize; 3]> {
    text.split(' ').map(|n| n.parse().ok()).collect::<Option<Vec<_>>>()?.try_into().ok()
}

fn read_item(text: &str) -> Option<Item> {
    let mut parts = text.splitn(3, ' ');
    let word = parts.next()?;
    let level = LEVELS.iter().find(|l| l.1 == word)?.0;
    Some(Item { level, count: parts.next()?.parse().ok()?, text: unescape(parts.next()?)?, layer: String::new() })
}

fn read_layer(text: &str) -> Option<Layer> {
    let mut parts = text.splitn(3, ' ');
    let color = parts.next().filter(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let [_, r, g, b] = u32::from_str_radix(color, 16).ok()?.to_be_bytes();
    Some(Layer { color: [r, g, b], visible: flag(parts.next()?)?, name: unescape(parts.next()?)? })
}

fn read_object(text: &str, layers: usize) -> Option<Object> {
    let mut parts = text.split(' ');
    let layer = parse(&mut parts).filter(|l| *l < layers)?;
    let groups = match parts.next()? {
        NO_GROUPS => vec![],
        list => list.split(',').map(|g| g.parse().ok()).collect::<Option<_>>()?,
    };
    Some(Object { layer, shape: read_shape(parts)?, groups })
}

fn read_shape(mut parts: Split<char>) -> Option<Shape> {
    Some(match parts.next()? {
        "line" => {
            let [ax, ay, bx, by] = exactly(parts)?;
            Shape::Line { a: pt(ax, ay), b: pt(bx, by) }
        }
        "arc" => {
            let [x, y, r, start, sweep] = exactly(parts)?;
            Shape::Arc { c: pt(x, y), r, start, sweep }
        }
        "circle" => {
            let [x, y, r] = exactly(parts)?;
            Shape::Circle { c: pt(x, y), r }
        }
        "ellipse" => {
            let [x, y, ux, uy, vx, vy, start, sweep] = exactly(parts)?;
            Shape::Ellipse { c: pt(x, y), u: pt(ux, uy), v: pt(vx, vy), start, sweep }
        }
        "path" => {
            let closed = flag(parts.next()?)?;
            let v = tuples(&numbers(parts)?)?.into_iter().map(|[x, y, bulge]| Vertex { p: pt(x, y), bulge }).collect();
            Shape::Path { v, closed }
        }
        "spline" => {
            let degree = parse(&mut parts)?;
            let knots = numbers(parts.by_ref().take_while(|p| *p != PART))?;
            let ctrl = tuples(&numbers(parts.by_ref().take_while(|p| *p != PART))?)?.into_iter().map(|[x, y]| pt(x, y)).collect();
            Shape::Spline(Spline::new(degree, knots, ctrl, numbers(parts)?)?)
        }
        _ => return None,
    })
}

fn parse<T: FromStr>(parts: &mut Split<char>) -> Option<T> {
    parts.next()?.parse().ok()
}

fn flag(text: &str) -> Option<bool> {
    match text {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

fn numbers<'a>(parts: impl Iterator<Item = &'a str>) -> Option<Vec<f64>> {
    parts.map(|p| p.parse().ok().filter(|v: &f64| v.is_finite())).collect()
}

fn exactly<const N: usize>(parts: Split<char>) -> Option<[f64; N]> {
    numbers(parts)?.try_into().ok()
}

fn tuples<const N: usize>(all: &[f64]) -> Option<Vec<[f64; N]>> {
    let (tuples, rest) = all.as_chunks::<N>();
    rest.is_empty().then(|| tuples.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{PI, TAU};

    /// Лише креслення: видимість — як у ньому самому, звіт порожній.
    fn write(doc: &Document) -> Vec<u8> {
        write_native(doc, &[], &Report::default())
    }
    fn read(bytes: &[u8]) -> Result<Document, String> {
        read_native(bytes).map(|(doc, _)| doc)
    }

    /// Звіт із шарами й без, з незручним текстом.
    fn losses() -> Report {
        let mut r = Report { seen: 9, imported: 6, skipped: 3, items: vec![] };
        r.add_many(Level::Skipped, "Текст:\n\\два  рядки ", "Шар 1\r\n", 2);
        r.add(Level::Skipped, "", "");
        r.add(Level::Changed, "place end 0 0", " ");
        r.add(Level::Note, "До відома", "");
        r
    }

    /// Усі види фігур, групи й числа, на яких губиться точність.
    fn full() -> Document {
        let layer = |name: &str, color, visible| Layer { name: name.into(), color, visible };
        let v = |x, y, bulge| Vertex { p: pt(x, y), bulge };
        let knots = vec![0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0];
        let ctrl = vec![pt(0.0, 0.0), pt(1.0 / 3.0, 2.0), pt(3.0, -2.0), pt(4.0, 0.1)];
        let shapes = [
            Shape::Line { a: pt(0.1 + 0.2, -0.0), b: pt(f64::MAX, f64::MIN_POSITIVE) },
            Shape::Arc { c: pt(-1e-300, 5e-324), r: 1.0 / 3.0, start: -PI, sweep: -TAU },
            Shape::Circle { c: pt(1e15 + 0.3, 1e16), r: 12.5 },
            Shape::Ellipse { c: pt(1.0, 2.0), u: pt(3.0, 4.0), v: pt(5.0, 6.0), start: 7.0, sweep: 8.0 },
            Shape::Path { v: vec![v(0.0, 0.0, 0.5), v(10.0, 0.0, -1.0), v(10.0, 10.0, 0.0)], closed: true },
            Shape::Path { v: vec![v(1.0, 2.0, 0.0), v(3.0, 4.0, 1e-9)], closed: false },
            Shape::Path { v: vec![], closed: false },
            Shape::Spline(Spline::new(2, knots.clone(), ctrl.clone(), vec![]).unwrap()),
            Shape::Spline(Spline::new(2, knots, ctrl, vec![1.0, 0.7, 2.0, 1.0]).unwrap()),
        ];
        let groups = [vec![], vec![0], vec![1, 2, u32::MAX]];
        let objects = shapes.into_iter().enumerate().map(|(i, shape)| Object { layer: i % 2, shape, groups: groups[i % 3].clone() }).collect();
        Document { layers: vec![layer("Різ", [51, 0, 255], true), layer("Недоріз", [0, 153, 76], false)], objects }
    }

    #[test]
    fn everything_comes_back() {
        let doc = full();
        let bytes = write_native(&doc, &[], &losses());
        let (back, report) = read_native(&bytes).unwrap();
        assert!(back == doc && report == losses());
        // == не розрізняє 0.0 і -0.0, а текст розрізняє
        assert_eq!(write_native(&back, &[], &report), bytes);
        assert!(String::from_utf8(bytes).unwrap().contains("-0.0"));
    }

    #[test]
    fn window_visibility_wins() {
        let (mut doc, report) = (full(), Report::default());
        let back = read(&write_native(&doc, &[false, true], &report)).unwrap();
        doc.layers[0].visible = false;
        doc.layers[1].visible = true;
        assert_eq!(back, doc, "сховане лишається в кресленні");
    }

    #[test]
    fn first_version_is_still_read() {
        let old = "rizak-native 1\nlayer ff7f00 1 Різ\nlayer 000000 0 Б\nobject 0 3,7 circle 0.0 0.0 1.0\nend 2 1\n";
        let (doc, report) = read_native(old.as_bytes()).unwrap();
        assert!(doc.layers[0].visible && !doc.layers[1].visible && doc.objects[0].groups == [3, 7]);
        assert_eq!(report, Report::default());
    }

    #[test]
    fn empty_document() {
        assert_eq!(read(&write(&Document::default())), Ok(Document::default()));
    }

    #[test]
    fn strange_layer_names() {
        let names = ["", " ", "  два  пробіли ", "a=b", "один\nдва\r\nтри\r", "\\n", "\\", "end 0 0", "\u{feff}\0\t\u{2028}", "шар 🔥"];
        let layers = names.map(|name| Layer { name: name.into(), color: [1, 2, 3], visible: true }).to_vec();
        let doc = Document { layers, objects: vec![] };
        assert_eq!(read(&write(&doc)), Ok(doc));
    }

    #[test]
    fn one_broken_object_does_not_spoil_the_copy() {
        let good = full();
        let mut doc = good.clone();
        doc.objects.insert(1, Object::new(0, Shape::Circle { c: pt(f64::NAN, 0.0), r: 1.0 }));
        doc.objects.insert(3, Object::new(0, Shape::Line { a: pt(0.0, 0.0), b: pt(0.0, f64::INFINITY) }));
        doc.objects.push(Object::new(99, Shape::Circle { c: pt(0.0, 0.0), r: 1.0 }));
        assert_eq!(read(&write(&doc)), Ok(good));
    }

    #[test]
    fn broken_input_is_an_error() {
        let doc = |lines: &str| format!("rizak-native 1\nlayer 000000 1 A\n{lines}");
        let object = |text: &str| doc(&format!("object {text}\nend 1 1\n"));
        assert!(read_native(object("0 - circle 0 0 1").as_bytes()).is_ok(), "сам зразок правильний");
        let mut all: Vec<String> = ["", "\n", "rizak-native", "rizak-native x\nend 0 0\n", "rizak-native 0\nend 0 0\n", "rizak-native 1", "rizak-native 1\n", "0\nSECTION\n"].map(Into::into).into();
        all.extend(["end 1 0", "end 1 0\n\n", "end 1 0\nend 1 0\n", "end 2 0\n", "end 1 99999999999999999999\n", "\nend 1 0\n", "щось\nend 1 0\n", "layer\nend 1 0\n"].map(doc));
        all.extend(["layer 00000 1 A", "layer +00000 1 A", "layer яяя 1 A", "layer 000000 2 A", "layer 000000 1", "layer 000000 1 \\x", "layer 000000 1 \\"].map(|l| doc(&format!("{l}\nend 2 0\n"))));
        for text in ["report 1 2", "report 1 2 3 4", "report 1 2 -3", "item", "item lost 1 А", "item note x А", "item note 1", "item note 1 \\x", "place А"] {
            all.push(doc(&format!("{text}\nend 1 0\n")));
        }
        for text in [
            "",
            "0",
            "0 -",
            "1 - circle 0 0 1",
            "-1 - circle 0 0 1",
            "18446744073709551615 - circle 0 0 1",
            "0 , circle 0 0 1",
            "0 4294967296 circle 0 0 1",
            "0 - square 0 0 1",
            "0 - circle 0 0",
            "0 - circle 0 0 1 2",
            "0 - circle 0 0  1",
            "0 - circle 0 0 NaN",
            "0 - circle 0 0 inf",
            "0 - circle 0 0 1e999",
            "0 - path 2 0 0 0",
            "0 - path 1 0 0",
            "0 - spline",
            "0 - spline 18446744073709551615 0 1 | 0 0 |",
            "0 - spline 1 0 0 1 1 | 0 0 1 |",
            "0 - spline 1 0 0 1 1 | 0 0 1 1 | 1",
            "0 - spline 1 0 0 1 1 | 0 0 1 1 | 1 1 | 1",
            "0 - spline 1 1 1 0 0 | 0 0 1 1 |",
        ] {
            all.push(object(text));
        }
        for text in all {
            assert!(read_native(text.as_bytes()).is_err(), "{text:?}");
        }
        assert!(read_native(&[0xff, 0xfe, 0, 1]).is_err());
    }

    #[test]
    fn newer_version_is_explained() {
        assert!(read_native(b"rizak-native 3\nfuture\n").unwrap_err().contains("новіша"));
    }

    #[test]
    fn cut_or_spoiled_file_never_panics() {
        let bytes = write_native(&full(), &[], &losses());
        for end in 0..bytes.len() {
            assert!(read_native(&bytes[..end]).is_err(), "обрізано на {end}");
        }
        for i in 0..bytes.len() {
            for b in [0, b' ', b'\n', b'|', b'9', b'-', 0xff] {
                let mut bad = bytes.clone();
                bad[i] = b;
                let _ = read_native(&bad);
            }
        }
    }
}

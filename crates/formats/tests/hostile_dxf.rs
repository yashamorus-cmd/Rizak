//! Ворожі DXF: маленькі файли, що замовляють гігабайти, години роботи або аварійну зупинку процесу.
use acadrust::io::dxf::GroupCodeValueType::{self as Code, BinaryData, Bool, Byte, Double, Handle, Int16, Int32, Int64};
use rizak_core::{Document, Shape, check, split_parts};
use rizak_formats::{Import, read_dxf, write_dxf};
use std::{fmt::Display, fs, path::Path, time::Instant};

fn g(pairs: &[(i32, &dyn Display)]) -> String {
    pairs.iter().map(|(c, v)| format!("{c}\n{v}\n")).collect()
}
fn dxf(blocks: &str, entities: &str, rest: &str) -> String {
    let head = g(&[(0, &"SECTION"), (2, &"HEADER"), (9, &"$ACADVER"), (1, &"AC1027"), (9, &"$INSUNITS"), (70, &4), (0, &"ENDSEC")]);
    let section = |name: &str, body: &str| g(&[(0, &"SECTION"), (2, &name)]) + body + "0\nENDSEC\n";
    head + &section("BLOCKS", blocks) + &section("ENTITIES", entities) + rest + "0\nEOF\n"
}
fn block(name: &str, body: &str) -> String {
    g(&[(0, &"BLOCK"), (8, &0), (2, &name), (70, &0), (10, &0), (20, &0)]) + body + &g(&[(0, &"ENDBLK"), (8, &0)])
}
fn insert(name: &str, n: i32) -> String {
    g(&[(0, &"INSERT"), (8, &0), (2, &name), (10, &0), (20, &0), (70, &n), (71, &n), (44, &1), (45, &1)])
}
fn line(layer: &str, v: [f64; 4]) -> String {
    g(&[(0, &"LINE"), (8, &layer), (10, &v[0]), (20, &v[1]), (11, &v[2]), (21, &v[3])])
}
fn path(v: impl Iterator<Item = [f64; 3]>) -> String {
    let v: Vec<_> = v.collect();
    g(&[(0, &"LWPOLYLINE"), (8, &0), (90, &v.len()), (70, &0)]) + &v.iter().map(|v| g(&[(10, &v[0]), (20, &v[1]), (42, &v[2])])).collect::<String>()
}
fn spline(degree: usize, knots: &[f64], ctrl: &[[f64; 2]], weight: f64) -> String {
    let head = g(&[(0, &"SPLINE"), (8, &0), (70, &8), (71, &degree), (72, &knots.len()), (73, &ctrl.len())]);
    let weights: String = if weight == 1.0 { String::new() } else { (0..ctrl.len()).map(|i| g(&[(41, &if i == 0 { 1.0 } else { weight })])).collect() };
    head + &knots.iter().map(|k| g(&[(40, k)])).collect::<String>() + &weights + &ctrl.iter().map(|p| g(&[(10, &p[0]), (20, &p[1])])).collect::<String>()
}

fn read(name: &str, text: String) -> Import {
    let start = Instant::now();
    let i = read_dxf(text.into_bytes()).unwrap_or_else(|e| panic!("{name}: {e}"));
    println!("{name}: об'єктів {}, {:?}", i.doc.objects.len(), start.elapsed());
    assert_eq!(i.report.seen, i.report.imported + i.report.skipped, "{name}");
    assert!(i.report.items.len() <= 510, "{name}: {}", i.report.items.len());
    i
}

/// Запускає тест окремим процесом: аварійну зупинку й нестачу пам'яті catch_unwind не ловить, а решту тестів вони вбили б.
fn alone(name: &str, job: impl FnOnce()) {
    if std::env::var_os("RIZAK_HOSTILE").is_some() {
        return job();
    }
    let limit = if cfg!(target_os = "linux") { "ulimit -v 4000000; ulimit -c 0; " } else { "" };
    let mut cmd = std::process::Command::new(if cfg!(unix) { "sh".into() } else { std::env::current_exe().unwrap() });
    if cfg!(unix) {
        cmd.arg("-c").arg(format!("{limit}exec \"$0\" \"$@\"")).arg(std::env::current_exe().unwrap());
    }
    let start = Instant::now();
    let out = cmd.args(["--exact", name, "--nocapture"]).env("RIZAK_HOSTILE", "1").output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{}: {text}", out.status);
    assert!(start.elapsed().as_secs() < 60, "надто довго ({:?}): {text}", start.elapsed());
}

/// Лічильники з файла, за якими acadrust одразу виділяє пам'ять: 300 байтів → 120 ГБ → аварійна зупинка.
#[test]
fn counters_do_not_allocate() {
    alone("counters_do_not_allocate", || {
        let good = line("0", [0.0, 0.0, 1.0, 1.0]);
        let objects = |body: String| g(&[(0, &"SECTION"), (2, &"OBJECTS")]) + &body + "0\nENDSEC\n";
        let max = i32::MAX;
        let component = |kind: &str, class: &str| objects(g(&[(0, &kind), (5, &"F1"), (100, &"AcDbLSComponent"), (100, &class), (93, &max)]));
        let table = [(0, "TABLECONTENT"), (5, "F1"), (100, "AcDbLinkedTableData"), (90, "0"), (91, "1"), (301, "ROW"), (1, "LINKEDTABLEDATAROW_BEGIN"), (300, "CELL"), (1, "TABLECELL_BEGIN"), (92, "2147483647")];
        let table = table.iter().map(|(c, v)| format!("{c}\n{v}\n")).collect();
        for (name, rest) in [("точки стилю", component("LSPOINTCOMPONENT", "AcDbLSPointComponent")), ("штрихи стилю", component("LSSTROKEPATTERNCOMPONENT", "AcDbLSStrokePatternComponent")), ("таблиця", objects(table))] {
            assert_eq!(read(name, dxf("", &good, &rest)).doc.objects.len(), 1);
            // розділ без кінця попереднього теж не має пройти
            assert!(read_dxf(dxf("", &(good.clone() + &rest), "").into_bytes()).is_err());
        }
        let hatch = |tail: &str| good.clone() + &g(&[(0, &"HATCH"), (8, &0), (91, &1), (92, &1), (93, &1), (72, &4)]) + tail;
        for tail in [format!("98\n{max}\n"), format!("97\n{max}\n"), format!("94\n3\n95\n{max}\n96\n{max}\n")] {
            assert_eq!(read("штрихування", dxf("", &hatch(&tail), "")).doc.objects.len(), 1);
            // файл обірвано одразу після лічильника
            let cut = dxf("", &hatch(&tail), "").split(&tail).next().unwrap().to_owned() + &tail;
            assert!(read_dxf(cut.into_bytes()).is_err());
        }
    });
}

/// Масиви й вкладені блоки: межа має спрацювати і тоді, коли об'єктів немає зовсім.
#[test]
fn block_bombs() {
    alone("block_bombs", || {
        let empty = block("E", "");
        let nest = empty.clone() + &(1..30).map(|i| block(&format!("E{i}"), &insert(&if i == 1 { "E".into() } else { format!("E{}", i - 1) }, 1).repeat(10))).collect::<String>();
        let long = "L".repeat(100_000);
        let big = path((0..5000).map(|i| [i as f64, (i % 7) as f64, 0.0]));
        for (name, blocks, entities) in [
            ("порожній блок", empty.clone(), insert("E", 32767)),
            ("масив масивів", empty + &block("A", &insert("E", 32767)), insert("A", 32767)),
            ("вкладені порожні", nest, insert("E29", 1)),
            ("масив довгих ламаних", block("P", &big), insert("P", 1000)),
            ("довга назва шару", block("P", &line(&long, [0.0, 0.0, 1.0, 1.0])), insert("P", 1700)),
            ("масив написів", block("P", &g(&[(0, &"TEXT"), (8, &0), (1, &"a")])), insert("P", 32767)),
        ] {
            let i = read(name, dxf(&blocks, &entities, ""));
            assert!(i.report.items.iter().any(|i| i.text.contains("завелике")), "{name}: про обірване читання треба сказати");
        }
        let own = read("блок у собі", dxf(&(block("A", &(insert("B", 1) + &line("0", [0.0, 0.0, 1.0, 1.0]))) + &block("B", &insert("A", 1))), &insert("A", 1), ""));
        assert_eq!(own.doc.objects.len(), 1);
    });
}

/// Різні назви не мають робити читання квадратичним.
#[test]
fn many_names() {
    let start = Instant::now();
    let skipped: String = (0..40_000).map(|i| insert(&format!("немає{i}"), 1)).collect();
    assert_eq!(read("зниклі блоки", dxf("", &skipped, "")).report.skipped, 40_000);
    let layers: String = (0..40_000).map(|i| line(&format!("шар{i}"), [0.0, i as f64, 1.0, i as f64])).collect();
    let i = read("шари", dxf("", &layers, ""));
    assert!(i.doc.layers.len() >= 40_000 && i.doc.objects.iter().zip(0..).all(|(o, n)| i.doc.layers[o.layer].name == format!("шар{n}")));
    assert!(start.elapsed().as_secs() < 25, "{:?}", start.elapsed());
}

/// Числа на межі: читання, показ, перевірка й запис не падають і не роздуваються.
#[test]
fn extreme_numbers() {
    alone("extreme_numbers", || {
        let wave = |n: usize, k: f64| (0..n).map(|i| [(i % 2) as f64 * k, (i % 3) as f64 * k]).collect::<Vec<_>>();
        let uniform = |degree: usize, n: usize| (0..n + degree + 1).map(|i| i as f64).collect::<Vec<_>>();
        let bezier = |k: f64| [vec![-k; 4], vec![k; 4]].concat();
        let cases = [
            ("хвиляста крива", spline(3, &uniform(3, 3000), &wave(3000, 1e11), 1.0)),
            ("степінь 25", spline(25, &uniform(25, 60), &wave(60, 1e11), 1.0).repeat(20)),
            ("вузли 1e308", spline(3, &bezier(1e308), &wave(4, 5.0), 1.0)),
            ("вага 1e-320", spline(3, &bezier(1.0), &wave(4, 5.0), 1e-320)),
            ("вага 1e300", spline(3, &bezier(1.0), &wave(4, 1e11), 1e300)),
            ("степінь 26", spline(26, &uniform(26, 60), &wave(60, 1.0), 1.0)),
            ("степінь -1", spline(3, &bezier(1.0), &wave(4, 1.0), 1.0).replace("71\n3\n", "71\n-1\n")),
            ("далекі дуги", path((0..50_000).map(|i| [(i % 2) as f64, i as f64, 1e8]))),
            ("майже прямі дуги", path((0..500).map(|i| [(i % 2) as f64 * 1e6, i as f64, 2e-12]))),
            ("вигин 9e8", path([[0.0, 0.0, 9e8], [9e11, 1.0, 9e8], [5.0, 5.0, 0.0]].into_iter())),
            ("велике коло", g(&[(0, &"CIRCLE"), (8, &0), (10, &9e11), (20, &-9e11), (40, &9e11)])),
            ("нульова нормаль", g(&[(0, &"CIRCLE"), (8, &0), (10, &0), (20, &0), (40, &1), (210, &0), (220, &0), (230, &0)])),
            ("нормаль 1e300", g(&[(0, &"ARC"), (8, &0), (10, &0), (20, &0), (40, &1), (50, &1e300), (51, &-1e300), (210, &1e300), (220, &1e-300), (230, &"NaN")])),
            ("еліпс", g(&[(0, &"ELLIPSE"), (8, &0), (10, &0), (20, &0), (11, &9e11), (21, &1e-300), (40, &1e-300), (41, &1e300), (42, &-1e300)])),
        ];
        for (name, e) in cases {
            exercise(&read(name, dxf("", &e, "")).doc);
        }
        for scale in ["0", "1e300", "NaN", "1e-320", "-inf"] {
            let e = insert("P", 1) + &format!("41\n{scale}\n42\n1\n50\n1e300\n");
            exercise(&read("масштаб", dxf(&block("P", &(line("0", [0.0, 0.0, 1.0, 1.0]) + &path([[0.0, 0.0, 1.0], [1.0, 0.0, 0.0]].into_iter()))), &e, "")).doc);
        }
    });
}

/// Усе, що програма робить із прочитаним кресленням.
fn exercise(doc: &Document) {
    assert!(doc.objects.iter().all(|o| o.shape.is_finite()));
    let finite = |s: &Shape, tol| s.flatten(tol).iter().all(|p| p.x.is_finite() && p.y.is_finite());
    assert!(doc.objects.iter().all(|o| finite(&o.shape, 0.01) && o.shape.length().is_finite() && o.shape.bounds().is_some()));
    check(doc, 0.1);
    split_parts(doc, &[]);
    if let Ok(bytes) = write_dxf(doc) {
        assert_eq!(read_dxf(bytes).expect("записане нами маємо прочитати").report.skipped, 0);
    }
}

/// Перенос рядка в назві шару не може додати у збережений файл власні команди.
#[test]
fn layer_names_cannot_inject() {
    let evil = "a\\U+000A0\\U+000ALINE^J0^JSECTION^M^J8\\U+0000";
    let i = read("назва", dxf("", &line(evil, [0.0, 0.0, 1.0, 1.0]), ""));
    assert!(i.doc.layers.iter().all(|l| !l.name.contains(char::is_control)), "{:?}", i.doc.layers);
    let mut doc = i.doc;
    for name in ["x\n0\nENDSEC\n0\nEOF", "x\r\n0\r\nSECTION", "^J0^JSECTION^J", "\\U+000A0", "\u{2028}0\u{85}0", &"дуже довга ".repeat(100_000)] {
        doc.layers[doc.objects[0].layer].name = name.to_owned();
        let back = read_dxf(write_dxf(&doc).unwrap()).unwrap();
        assert_eq!((back.doc.objects.len(), back.doc.layers.len()), (1, doc.layers.len()), "{name:.40}");
    }
}

type Pair = (i32, Vec<u8>);

fn pairs(b: &[u8]) -> Vec<Pair> {
    let lines: Vec<_> = b.split(|c| *c == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l)).collect();
    lines.as_chunks().0.iter().map(|[code, value]| (std::str::from_utf8(code).unwrap().trim().parse().unwrap(), value.to_vec())).collect()
}
fn text(p: &[Pair]) -> Vec<u8> {
    p.iter().flat_map(|(c, v)| [c.to_string().as_bytes(), v, b""].join(&b'\n')).collect()
}
/// Той самий файл у двійковому DXF.
fn binary(p: &[Pair]) -> Vec<u8> {
    let mut out = b"AutoCAD Binary DXF\r\n\x1a\x00".to_vec();
    for (c, v) in p {
        let s = String::from_utf8_lossy(v);
        let (float, int) = (s.trim().parse::<f64>().unwrap_or(0.0), s.trim().parse::<f64>().unwrap_or(0.0) as i64);
        out.extend((*c as i16).to_le_bytes());
        match Code::from_raw_code(*c) {
            Double => out.extend(float.to_le_bytes()),
            Int16 | Byte => out.extend((int as i16).to_le_bytes()),
            Int32 => out.extend((int as i32).to_le_bytes()),
            Int64 => out.extend(int.to_le_bytes()),
            Bool => out.push(int as u8),
            BinaryData => {
                let n = (v.len() / 2).min(255);
                out.push(n as u8);
                out.extend(vec![0; n]);
            }
            _ => out.extend([v, &b"\0"[..]].concat()),
        }
    }
    out
}

fn fixtures() -> Vec<(String, Vec<Pair>)> {
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dxf"));
    let mut files: Vec<_> = fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "dxf")).collect();
    files.sort();
    files.iter().map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), pairs(&fs::read(p).unwrap()))).collect()
}

/// Відкидання зайвих розділів має однаково працювати для обох видів DXF.
#[test]
fn binary_reads_the_same() {
    for (name, p) in fixtures().into_iter().filter(|(n, _)| !n.contains("cp1251")) {
        let (a, b) = (read_dxf(text(&p)).unwrap(), read_dxf(binary(&p)).unwrap());
        assert_eq!(a.doc, b.doc, "{name}");
        assert_eq!(a.report, b.report, "{name}");
    }
}

/// Псує не рядки, а зміст: числа відповідних груп-кодів, лічильники, типи й порядок записів.
#[test]
fn structured_damage() {
    std::panic::set_hook(Box::new(|p| if !p.location().is_some_and(|l| l.file().contains("acadrust") || l.file().contains("alloc")) { eprintln!("{p}") }));
    let files = fixtures();
    let mut seed = 0x9e3779b97f4a7c15u64;
    let mut random = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as usize
    };
    let floats = ["NaN", "inf", "-inf", "1e308", "-1e308", "1e-320", "0", "-0", "1e11", "-9.9e11", "1e12", "1e-9", "abc", "", "0.0000001", "7"];
    let ints = ["0", "1", "-1", "2", "3", "16", "64", "127", "255", "32767", "-32768", "65535", "2147483647", "-2147483648", "99999999999", "x"];
    let names = ["", "0", "Різ", "\\U+000A", "^J0^JEOF", "\\U+D800", "\\M+18140", "*Model_Space", "*Paper_Space", "P", "%%c"];
    let kinds = ["LINE", "INSERT", "SPLINE", "LWPOLYLINE", "POLYLINE", "VERTEX", "SEQEND", "ELLIPSE", "ARC", "HATCH", "BLOCK", "ENDBLK", "ENDSEC", "SECTION", "EOF", "ATTRIB", "MTEXT", "TABLE", "LAYER", "LSPOINTCOMPONENT"];
    let (start, mut opened, mut slowest) = (Instant::now(), 0, (0.0, 0));
    let rounds = if cfg!(debug_assertions) { 3000 } else { 20_000 };
    for round in 0..rounds {
        let mut p = files[round % files.len()].1.clone();
        let from = p.iter().position(|p| p.0 == 2 && p.1 == b"ENTITIES").unwrap_or(0);
        for _ in 0..1 + random(8) {
            // двічі з трьох — самі об'єкти, інакше майже все псування дістанеться заголовку
            let i = if random(3) > 0 { from + random(p.len() - from) } else { random(p.len()) };
            match random(12) {
                0 => drop(p.remove(i)),
                1 => p.insert(i, p[random(p.len())].clone()),
                2 => p.swap(i, i.saturating_sub(1 + random(40))),
                3 => p[i].0 = [0, 2, 8, 10, 40, 41, 42, 70, 71, 90, 93, 100, 210, 330, 1001][random(15)],
                4 => {
                    let to = (i + random(200)).min(p.len());
                    let part = p[i..to].to_vec();
                    p.splice(i..i, part);
                }
                _ => {
                    let list: &[&str] = match Code::from_raw_code(p[i].0) {
                        Double => &floats,
                        _ if p[i].0 == 0 => &kinds,
                        Code::String | Handle | BinaryData | Code::None => &names,
                        _ => &ints,
                    };
                    p[i].1 = list[random(list.len())].into();
                }
            }
            if p.len() < 10 {
                break;
            }
        }
        let mut bytes = if round % 4 == 3 { binary(&p) } else { text(&p) };
        if random(10) == 0 {
            bytes.truncate(random(bytes.len()));
        }
        let one = Instant::now();
        let copy = bytes.clone();
        if let Ok(i) = read_dxf(bytes) {
            opened += 1;
            assert_eq!(i.report.seen, i.report.imported + i.report.skipped);
            let small = i.doc.objects.len() < 500;
            if small && std::panic::catch_unwind(|| exercise(&i.doc)).is_err() {
                let to = Path::new(env!("CARGO_TARGET_TMPDIR")).join("hostile.dxf");
                fs::write(&to, copy).unwrap();
                panic!("раунд {round}: файл збережено в {}", to.display());
            }
        }
        slowest = if one.elapsed().as_secs_f64() > slowest.0 { (one.elapsed().as_secs_f64(), round) } else { slowest };
    }
    println!("{rounds} раундів за {:?}, відкрито {opened}, найдовший {slowest:?}", start.elapsed());
    assert!(opened > rounds / 4, "псування надто грубе: відкрито лише {opened}");
    assert!(slowest.0 < 20.0, "раунд {} тривав {} с", slowest.1, slowest.0);
}

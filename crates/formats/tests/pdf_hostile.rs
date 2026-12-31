//! Чужий PDF може бути зіпсований або зловмисний: чекаємо помилку або звіт, але не падіння й не зависання.
use flate2::{Compression, write::ZlibEncoder};
use rizak_formats::{Import, pdf_pages, read_pdf};
use std::{
    fs,
    io::Write,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

fn sane(i: &Import) {
    assert_eq!(i.report.seen, i.report.imported + i.report.skipped);
    assert!(i.doc.objects.iter().all(|o| o.shape.is_finite() && o.layer < i.doc.layers.len()));
}
fn quick(what: &str, bytes: Vec<u8>) -> Result<Import, String> {
    let (start, size) = (Instant::now(), bytes.len());
    let r = read_pdf(bytes);
    println!("{what}: {size} Б, {:?}, {:?}", start.elapsed(), r.as_ref().map(|i| i.doc.objects.len()));
    assert!(start.elapsed().as_secs() < 90, "{what}: {:?}", start.elapsed());
    match &r {
        Ok(i) => sane(i),
        Err(e) => assert!(e.chars().any(|c| ('а'..='я').contains(&c)), "{e}"),
    }
    r
}
fn has(i: &Import, text: &str) -> bool {
    i.report.items.iter().any(|i| i.text.contains(text))
}
fn zip(data: &[u8]) -> Vec<u8> {
    let mut z = ZlibEncoder::new(vec![], Compression::fast());
    z.write_all(data).unwrap();
    z.finish().unwrap()
}
fn stream(extra: &str, data: &[u8]) -> Vec<u8> {
    [format!("<< {extra} /Length {} >>\nstream\n", data.len()).as_bytes(), data, b"\nendstream"].concat()
}
/// Об'єкти 1, 2, 3… за порядком; без таблиці, якщо table — false.
fn file(objects: &[Vec<u8>], table: bool) -> Vec<u8> {
    let (mut b, mut rows) = (b"%PDF-1.7\n".to_vec(), String::new());
    for (i, o) in objects.iter().enumerate() {
        rows += &format!("{:010} 00000 n \n", b.len());
        b.extend([format!("{} 0 obj\n", i + 1).as_bytes(), o, b"\nendobj\n"].concat());
    }
    let (start, n) = (b.len(), objects.len() + 1);
    if table {
        b.extend(format!("xref\n0 {n}\n0000000000 65535 f \n{rows}trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF").bytes());
    }
    b
}
fn page(content: Vec<u8>, resources: &str, more: Vec<Vec<u8>>) -> Vec<u8> {
    let head = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Resources << {resources} >> >>"),
    ];
    file(&[head.map(String::into_bytes).to_vec(), vec![content], more].concat(), true)
}
fn plain(content: &str) -> Vec<u8> {
    page(stream("", content.as_bytes()), "", vec![])
}

#[test]
fn compression_bombs() {
    // 1 ГБ нулів у мегабайті, а потім ще раз стиснений
    let zeros = zip(&vec![b' '; 1 << 28]);
    let twice = zip(&[&zeros[..], &zeros, &zeros, &zeros].concat());
    let filter = "/Filter /FlateDecode";
    assert!(quick("бомба", page(stream(filter, &zip(&vec![b' '; (256 << 20) + 9])), "", vec![])).unwrap_err().contains("завеликого"));
    let _ = quick("подвійна", page(stream("/Filter [/FlateDecode /FlateDecode]", &twice), "", vec![]));
    // багато форм, кожна розпаковується у 60 МБ
    let form = |i: usize| stream(&format!("/Subtype /Form {filter}"), &zip(&vec![b" \n"[i % 2]; 60 << 20]));
    let names: String = (0..12).map(|i| format!("/F{i} {} 0 R ", i + 5)).collect();
    let calls: String = (0..12).map(|i| format!("/F{i} Do ")).collect();
    let i = quick("форми", page(stream("", calls.as_bytes()), &format!("/XObject << {names} >>"), (0..12).map(form).collect())).unwrap();
    assert!(i.report.skipped > 0);
    // потік об'єктів із мільйонів вкладених дрібниць
    let pack = [b"9 0 [".to_vec(), b"0 ".repeat(20_000_000)].concat();
    let i = quick("потік об'єктів", {
        let mut f = page(stream("", b"0 0 m 9 9 l S"), "", vec![stream(&format!("/Type /ObjStm /N 1 /First 4 {filter}"), &zip(&pack))]);
        f.truncate(f.len() - 20);
        f
    });
    println!("{:?}", i.map(|i| i.report));
}

#[test]
fn form_bombs_and_cycles() {
    // форма у формі: кожен рівень повторює попередній десять разів
    for (what, leaf) in [("фігури", "0 0 m 9 9 l S "), ("порожня", " ")] {
        let form = |i: usize| {
            let body = if i == 0 { leaf.to_owned() } else { format!("/F{} Do ", i - 1).repeat(10) };
            let names = if i == 0 { String::new() } else { format!("/F{} {} 0 R", i - 1, i + 4) };
            stream(&format!("/Subtype /Form /Resources << /XObject << {names} >> >>"), body.as_bytes())
        };
        let i = quick(what, page(stream("", b"/F19 Do"), "/XObject << /F19 24 0 R >>", (0..20).map(form).collect())).unwrap();
        assert!(has(&i, "завелике"));
    }
    // ланцюг глибший за дозволений
    let form = |i: usize| stream(&format!("/Subtype /Form /Resources << /XObject << /N {} 0 R >> >>", i + 6), b"/N Do");
    let i = quick("ланцюг", page(stream("", b"/N Do"), "/XObject << /N 5 0 R >>", (0..500).map(form).collect())).unwrap();
    assert!(has(&i, "глибше"));
    // сторінки, довжини й посилання, що ведуть самі до себе
    let loops = file(
        &[
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [2 0 R 3 0 R 3 0 R 9 0 R] /Parent 2 0 R >>".to_vec(),
            b"<< /Type /Page /MediaBox 6 0 R /Contents [4 0 R 5 0 R] /Rotate 6 0 R >>".to_vec(),
            b"<< /Length 4 0 R >>\nstream\n0 0 m 9 9 l S\nendstream".to_vec(),
            b"<< /Length 5 0 R /Filter 5 0 R >>\nstream\n0 0 m 9 9 l S\nendstream".to_vec(),
            b"6 0 R".to_vec(),
        ],
        true,
    );
    assert_eq!(pdf_pages(&loops), Ok(1));
    assert_eq!(quick("кола", loops).unwrap().doc.objects.len(), 2);
    let mut prev = plain("0 0 m 9 9 l S");
    let at = prev.windows(5).rposition(|w| w == b"\nxref").unwrap() + 1;
    let tail = String::from_utf8(prev.split_off(at)).unwrap().replace("/Root", &format!("/Prev {at} /Root"));
    prev.extend(tail.bytes());
    assert_eq!(quick("таблиця веде на себе", prev).unwrap().doc.objects.len(), 1);
}

#[test]
fn nesting_and_floods() {
    let n = 300_000;
    for (what, text) in [
        ("дужки", "[".repeat(n)),
        ("словники", "<</a".repeat(n)),
        ("рядок", "(".repeat(n)),
        ("q", format!("{} 0 0 m 9 9 l S {}", "q ".repeat(n), "Q ".repeat(n))),
        ("BDC", format!("{} 0 0 m 9 9 l S {}", "/OC /a BDC ".repeat(n), "EMC ".repeat(n))),
        ("Q", "Q EMC ET h W ".repeat(n)),
        ("числа", "1 ".repeat(5_000_000)),
        ("m", "0 0 m ".repeat(n)),
        ("невідомі", (0..100_000).map(|i| format!("x{i} ")).collect()),
        ("кольори", (0..100_000).map(|i| format!("{} {} {} RG 0 0 m 9 9 l S ", i as f64 / 1e5, i % 7, i % 256 / 255)).collect()),
        ("картинка", "BI /W 1 ID EI".repeat(n)),
        ("незакінчена", "BI ID ".to_owned() + &" EI\0".repeat(n)),
    ] {
        let _ = quick(what, plain(&text)).unwrap();
        let _ = quick(what, [b"%PDF-1.4 1 0 obj ", text.as_bytes()].concat());
    }
    assert_eq!(quick("q", plain(&format!("{} 0 0 m 9 9 l S {} 0 0 m 9 9 l S", "q ".repeat(n), "Q ".repeat(n)))).unwrap().doc.objects.len(), 2);
    // таблиця обіцяє мільярди об'єктів
    for table in ["xref\n0 4294967295\n0000000000 65535 f \n", "xref\n4294967295 4294967295\n", "xref\n-1 1e9\n", "xref"] {
        let b = format!("%PDF-1.4\n{table}trailer << /Root 1 0 R /Size 99999999999 >>\nstartxref\n9\n%%EOF");
        assert!(quick("таблиця", b.into_bytes()).is_err());
    }
    let big = "obj 1 0 obj trailer endobj stream ".repeat(100_000);
    assert!(quick("obj", format!("%PDF-1.4 {big}").into_bytes()).is_err());
}

#[test]
fn nasty_numbers() {
    let huge = "9".repeat(400);
    for v in ["NaN", "inf", "-inf", "1e308", "", "0", "-", ".", "99999999999999999999", "-.0000000000000000001", &huge, "(a)", "/a", "[1]", "null"] {
        for body in [
            format!("{v} 0 m 9 {v} l {v} 1 2 {v} 3 {v} c S 0 0 {v} {v} re S {v} {v} m 1 1 2 2 v h f"),
            format!("q {v} 0 0 {v} 0 0 cm 0 0 m 9 9 l S Q 1 0 0 1 {v} {v} cm 0 0 9 9 re f"),
            format!("{v} w [{v}] {v} d {v} {v} {v} RG {v} g {v} CS {v} sc {v} gs {v} Do {v} sh /OC {v} BDC 0 0 m 9 9 l S EMC"),
        ] {
            quick(v, plain(&body)).unwrap();
        }
        let set = format!("/MediaBox [{v} 0 {v} {v}] /CropBox [0 0 {v} 5] /Rotate {v} /UserUnit {v}");
        let f = String::from_utf8(plain("0 0 m 9 9 l S")).unwrap().replace("/MediaBox [0 0 300 300]", &set);
        let _ = quick(v, f.into_bytes());
        for (a, b) in [("/Size 5", format!("/Size {v} /Prev {v} /XRefStm {v}")), ("/Length 13", format!("/Length {v} /DecodeParms << /Predictor {v} /Columns {v} >> /Filter {v}"))]
        {
            let _ = quick(v, String::from_utf8(plain("0 0 m 9 9 l S")).unwrap().replace(a, &b).into_bytes());
        }
    }
}

fn fixtures() -> Vec<(String, Vec<u8>)> {
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/pdf"));
    let mut v: Vec<_> = fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "pdf")).collect();
    v.sort();
    v.iter().map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), fs::read(p).unwrap())).collect()
}

#[test]
fn cut_files() {
    // таблиця втрачена, але сторінка й креслення вціліли: читаємо й попереджаємо
    let whole = fixtures().into_iter().find(|f| f.0 == "raw_rotate90.pdf").unwrap().1;
    let at = whole.windows(5).rposition(|w| w == b"\nxref").unwrap();
    let i = quick("без таблиці", whole[..at].to_vec()).unwrap();
    assert!(has(&i, "склад відновлено"));
    let want = read_pdf(whole.clone()).unwrap().doc;
    assert_eq!(i.doc, want);
    // таблиця бреше на кілька байтів
    let i = quick("зсунуто", [&whole[..9], b"%%%%%%%%%\n", &whole[9..]].concat()).unwrap();
    assert_eq!(i.doc, want);
    // обрізано посеред вмісту: або частина з попередженням, або зрозуміла помилка
    for (name, b) in fixtures() {
        for k in 1..12 {
            match quick(&name, b[..b.len() * k / 12].to_vec()) {
                Ok(i) => assert!(has(&i, "пошкоджено"), "{name} {k}/12: {:?}", i.report.items),
                Err(e) => assert!(e.contains("обрізано") || e.contains("пошкоджено") || e.contains("шифруванням"), "{e}"),
            }
        }
    }
    for b in [&b""[..], b"hello", b"%PDF-", b"%PDF-1.7\n%%EOF", b"%PDF-1.7 trailer << /Root 1 0 R >>", &[0xff; 3000]] {
        assert!(quick("не PDF", b.to_vec()).is_err());
    }
}

#[test]
fn damaged_files_never_crash() {
    // read_pdf ловить паніки, але тут їх не має бути взагалі
    static PANICS: AtomicUsize = AtomicUsize::new(0);
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        PANICS.fetch_add(i.location().is_some_and(|l| l.file().ends_with("pdf.rs")) as usize, Ordering::Relaxed);
        old(i);
    }));
    let files = fixtures();
    let mut seed = 0x9e3779b97f4a7c15u64;
    let mut random = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as usize
    };
    // розпаковуємо вміст, щоб псувати й команди, а не лише стиснені байти
    let open: Vec<Vec<u8>> = files
        .iter()
        .filter(|f| f.0.starts_with("raw_"))
        .map(|(_, b)| {
            let mut out = b.clone();
            while let Some(at) = out.windows(12).position(|w| w == b"/FlateDecode") {
                let (Some(from), Some(end)) = (find(&out, at, b"stream\n"), find(&out, at, b"\nendstream")) else { break };
                let mut data = vec![];
                let _ = std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(&out[from + 7..end]), &mut data);
                out.splice(from + 7..end, data);
                out.splice(at..at + 12, *b"/Crypt");
            }
            out
        })
        .collect();
    let packed: Vec<Vec<u8>> = files.into_iter().map(|f| f.1).collect();
    let nasty: [&[u8]; 20] =
        [b"NaN", b"1e308", b"-1", b"0", b"99999999999", b"-", b"", b"\xff\xfe", b"<<", b">>", b"[", b"(", b" R ", b" obj ", b"stream", b"endstream", b"/", b" Do ", b" q ", b"%"];
    let start = Instant::now();
    let (mut opened, mut rounds) = (0, 0);
    while rounds < 20_000 && (start.elapsed().as_secs() < 25 || rounds < 500) {
        let set = if rounds % 3 == 0 { &packed } else { &open };
        let mut b = set[random(set.len())].clone();
        for _ in 0..1 + random(6) {
            let i = random(b.len());
            match random(4) {
                0 => b[i] = random(256) as u8,
                1 => b[i] ^= 1 << random(8),
                2 => {
                    let to = (i + random(40)).min(b.len());
                    b.splice(i..to, nasty[random(nasty.len())].iter().copied());
                }
                _ => {
                    // число на число: найчастіше ламає посилання, адреси й розміри
                    let i = (i..b.len()).find(|&i| b[i].is_ascii_digit()).unwrap_or(i);
                    b[i] = b'0' + random(10) as u8;
                }
            }
        }
        if rounds % 40 == 0 {
            b.truncate(random(b.len()));
        }
        let one = Instant::now();
        if let Ok(i) = read_pdf(b) {
            opened += 1;
            sane(&i);
        }
        assert!(one.elapsed().as_secs() < 10, "раунд {rounds}: {:?}", one.elapsed());
        rounds += 1;
    }
    println!("раундів {rounds}, відкрито {opened}, {:?}", start.elapsed());
    assert_eq!(PANICS.load(Ordering::Relaxed), 0);
    assert!(opened > rounds / 2, "відкрито лише {opened} з {rounds}");
}

fn find(b: &[u8], from: usize, what: &[u8]) -> Option<usize> {
    b[from..].windows(what.len()).position(|w| w == what).map(|i| i + from)
}

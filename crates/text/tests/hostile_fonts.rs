//! Шрифт — чужий файл: зіпсований чи навмисно ускладнений має давати помилку, а не паніку, зависання чи гігабайти пам'яті.
use rizak_text::{Font, FontInfo, TextOptions, text_to_shapes};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const DEJAVU: &[u8] = include_bytes!("fonts/DejaVuSans.ttf");
const AWESOME: &[u8] = include_bytes!("fonts/FontAwesome.otf");
const TEXT: &str = "Їжак з'їв ґанок\nAVATo fi за\u{301}мок \u{f015}\u{f013}\u{f004}";

/// Паніки в потоці обробки перетворюються на помилку. Бібліотеки в debug подекуди падають на переповненні, наш код — не має права.
static PANICS: AtomicUsize = AtomicUsize::new(0);

fn watch() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let old = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if info.location().is_none_or(|l| l.file().contains("crates/text")) {
                PANICS.fetch_add(1, Ordering::Relaxed);
                old(info);
            } else {
                println!("паніка в бібліотеці: {}", info.location().unwrap());
            }
        }));
    });
}

/// Чи вдалося набрати текст; помилка має бути українською й не порожньою.
fn attempt(data: Vec<u8>) -> bool {
    watch();
    let start = Instant::now();
    let r = Font::from_bytes(data, 0).and_then(|f| {
        let _ = f.size_for_cap_height(10.0);
        text_to_shapes(&f, TEXT, &TextOptions::default())
    });
    assert!(start.elapsed() < Duration::from_secs(12), "{:?}", start.elapsed());
    if let Err(e) = &r {
        assert!(e.chars().any(|c| ('а'..='я').contains(&c)), "{e}");
    }
    r.is_ok()
}

struct Random(u64);
impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
}

fn word(d: &[u8], at: usize) -> usize {
    u32::from_be_bytes(d[at..at + 4].try_into().unwrap()) as usize
}
fn tables(font: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    (0..usize::from(font[5])).map(|i| 12 + i * 16).map(|r| (font[r..r + 4].try_into().unwrap(), font[word(font, r + 8)..][..word(font, r + 12)].to_vec())).collect()
}
fn build(tables: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut head = vec![0, 1, 0, 0, 0, tables.len() as u8, 0, 0, 0, 0, 0, 0];
    let mut body = vec![];
    for (tag, data) in tables {
        head.extend(tag);
        head.extend([0; 4]);
        head.extend(((12 + tables.len() * 16 + body.len()) as u32).to_be_bytes());
        head.extend((data.len() as u32).to_be_bytes());
        body.extend(data);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    head.extend(body);
    head
}

#[test]
fn truncated() {
    assert!(attempt(DEJAVU.to_vec()) && attempt(AWESOME.to_vec()));
    for font in [DEJAVU, AWESOME] {
        for i in 0..150 {
            attempt(font[..font.len() * i / 150].to_vec());
            attempt(font[..i * 3].to_vec());
        }
    }
    assert_eq!(PANICS.load(Ordering::Relaxed), 0);
}

#[test]
fn random_damage() {
    let mut r = Random(7);
    let mut good = 0;
    for font in [DEJAVU, AWESOME] {
        for round in 0..400 {
            let mut d = font.to_vec();
            for _ in 0..1 + r.below(200) {
                let at = r.below(d.len());
                d[at] = r.below(256) as u8;
            }
            // заголовки таблиць: у суцільно випадковому псуванні до них майже не доходить
            if round % 2 == 0 {
                let records = 12 + usize::from(d[5].min(font[5])) * 16;
                d[12 + r.below(records - 12)] ^= 1 << r.below(8);
            }
            good += usize::from(attempt(d));
        }
    }
    println!("пережили псування: {good} з 800");
    assert_eq!(PANICS.load(Ordering::Relaxed), 0);
}

/// Псування всередині кожної таблиці окремо, найчастіше на її початку: там кількості й зсуви.
#[test]
fn damaged_tables() {
    let mut r = Random(11);
    for font in [DEJAVU, AWESOME] {
        let t = tables(font);
        assert!(attempt(build(&t)));
        for i in 0..t.len() {
            for _ in 0..40 {
                let mut t = t.clone();
                let len = t[i].1.len();
                for _ in 0..1 + r.below(8) {
                    let at = if r.below(3) > 0 { r.below(len.min(400)) } else { r.below(len) };
                    t[i].1[at] = [0, 0xff, 0x7f, 0x80, r.below(256) as u8][r.below(5)];
                }
                attempt(build(&t));
            }
        }
    }
    assert_eq!(PANICS.load(Ordering::Relaxed), 0);
}

/// Літера з двохсот частин, кожна з яких — теж із двохсот, і так десять разів: 200¹⁰ малюнків у кількох кілобайтах.
#[test]
fn composite_bomb() {
    watch();
    let mut t = tables(DEJAVU);
    let glyphs = usize::from(u16::from_be_bytes(t.iter().find(|t| &t.0 == b"maxp").unwrap().1[4..6].try_into().unwrap()));
    // усі літери однакові; номер частини — наступний за номером літери
    let (mut glyf, mut loca) = (vec![], vec![]);
    for id in 0..glyphs {
        loca.extend((glyf.len() as u32).to_be_bytes());
        if id % 11 != 10 && id + 1 < glyphs {
            glyf.extend([0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0]);
            for k in 0..200 {
                glyf.extend([0, if k < 199 { 0x22 } else { 2 }]);
                glyf.extend((id as u16 + 1).to_be_bytes());
                glyf.extend([0, 0]);
            }
        }
    }
    loca.extend((glyf.len() as u32).to_be_bytes());
    for (tag, data) in &mut t {
        match &*tag {
            b"glyf" => *data = glyf.clone(),
            b"loca" => *data = loca.clone(),
            b"head" => data[51] = 1,
            _ => {}
        }
    }
    let font = Font::from_bytes(build(&t), 0).unwrap();
    let start = Instant::now();
    let r = text_to_shapes(&font, "Їжак", &TextOptions::default()).unwrap();
    assert!(r.shapes.is_empty() && r.missing.len() == 4, "{:?}", r.missing);
    assert!(start.elapsed() < Duration::from_secs(1), "{:?}", start.elapsed());
}

fn index(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = (items.len() as u16).to_be_bytes().to_vec();
    if items.is_empty() {
        return out;
    }
    out.push(4);
    let mut at = 1u32;
    out.extend(at.to_be_bytes());
    for i in items {
        at += i.len() as u32;
        out.extend(at.to_be_bytes());
    }
    out.extend(items.concat());
    out
}
/// Шрифт CFF, у якого кожна літера викликає підпрограму 0, а підпрограма n сто разів — підпрограму n + 1.
fn cff(last: &[u8]) -> Vec<u8> {
    let mut subrs: Vec<Vec<u8>> = (0..9u8).map(|i| [32 + i + 1, 29].repeat(100)).collect();
    subrs.push(last.to_vec());
    let (name, strings, subrs) = (index(&[b"A".to_vec()]), index(&[]), index(&subrs));
    // зсув CharStrings від початку таблиці — число з п'яти байтів, тож довжина словника відома наперед
    let top = |at: u32| index(&[[&[29][..], &at.to_be_bytes(), &[17]].concat()]);
    let at = 4 + name.len() + top(0).len() + strings.len() + subrs.len();
    let letters = index(&vec![vec![140, 140, 21, 32, 29, 14]; 7000]);
    let table = [&[1, 0, 4, 4][..], &name, &top(at as u32), &strings, &subrs, &letters].concat();
    let mut t: Vec<_> = tables(DEJAVU).into_iter().filter(|t| [b"head", b"hhea", b"maxp", b"hmtx", b"cmap"].contains(&&t.0)).collect();
    t.push((*b"CFF ", table));
    build(&t)
}

/// 100⁹ викликів підпрограм без жодної точки: такий розбір не перервати, але програма має жити далі.
#[test]
fn subroutine_bomb() {
    let error = |f: &Font| text_to_shapes(f, "Її", &TextOptions::default()).unwrap_err();
    let font = Font::from_bytes(cff(&[11]), 0).unwrap();
    let start = Instant::now();
    let e = error(&font);
    assert!(e.contains("задовго") && start.elapsed() < Duration::from_secs(8), "{e} {:?}", start.elapsed());
    // другий раз — одразу, без ще одного завислого потоку
    let start = Instant::now();
    assert!(error(&font).contains("задовго") && start.elapsed() < Duration::from_millis(100));
    // те саме, але з прямою в кожному виклику: зупиняється за кількістю точок
    let font = Font::from_bytes(cff(&[140, 140, 5, 11]), 0).unwrap();
    let start = Instant::now();
    let e = error(&font);
    assert!(e.contains("зіпсований") && start.elapsed() < Duration::from_secs(4), "{e} {:?}", start.elapsed());
}

#[test]
fn text_and_options_have_limits() {
    let f = Font::from_bytes(DEJAVU.to_vec(), 0).unwrap();
    let o = TextOptions::default();
    let start = Instant::now();
    assert!(text_to_shapes(&f, &"ї".repeat(1_000_000), &o).unwrap_err().contains("задовгий"));
    assert!(start.elapsed() < Duration::from_secs(1));
    // найдовший дозволений — встигає; складніші літери впираються в межу точок
    for text in ["і".repeat(50_000), "і\n".repeat(25_000), "Щ ".repeat(25_000)] {
        let start = Instant::now();
        assert!(text_to_shapes(&f, &text, &o).is_ok());
        println!("{} символів: {:?}", text.chars().count(), start.elapsed());
    }
    assert!(text_to_shapes(&f, &"@".repeat(50_000), &o).unwrap_err().contains("завеликий"));
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e9] {
        assert!(text_to_shapes(&f, "а", &TextOptions { size: bad, ..o }).is_err());
    }
    assert!(text_to_shapes(&f, "а", &TextOptions { line_spacing: f64::NAN, ..o }).is_err());
    assert!(text_to_shapes(&f, "а", &TextOptions { letter_spacing: f64::INFINITY, ..o }).is_err());
}

#[test]
fn not_a_font() {
    for d in [&b""[..], b"OTTO", b"<svg/>", &[0; 5000]] {
        assert!(!attempt(d.to_vec()));
    }
    let load = |path: &str| Font::load(&FontInfo { family: String::new(), style: String::new(), bold: false, italic: false, ukrainian: false, path: path.into(), index: 0 });
    assert!(load("/немає/такого.ttf").is_err() && load("/dev/zero").is_err() && load("/").is_err());
}

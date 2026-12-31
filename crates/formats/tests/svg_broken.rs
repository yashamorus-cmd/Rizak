//! Чужий SVG може бути зіпсований або зловмисний: чекаємо помилку або звіт, але не падіння й не зависання.
use rizak_formats::{Import, read_svg};
use std::{fmt::Write, fs, path::Path, time::Instant};

const HEAD: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100">"#;

fn sane(i: &Import) {
    assert_eq!(i.report.seen, i.report.imported + i.report.skipped);
    assert!(i.doc.objects.iter().all(|o| o.shape.is_finite() && o.layer < i.doc.layers.len()));
}
fn quick(what: &str, text: String) -> Result<Import, String> {
    let start = Instant::now();
    let r = read_svg(text.into_bytes());
    println!("{what}: {:?}", start.elapsed());
    assert!(start.elapsed().as_secs() < 30, "{what}: {:?}", start.elapsed());
    r.iter().for_each(sane);
    r
}
/// use в use: кожен рівень повторює попередній десять разів.
fn bomb(leaf: &str) -> String {
    let mut s = format!(r#"{HEAD}<defs><g id="u0">{leaf}</g>"#);
    for i in 1..40 {
        let _ = write!(s, r##"<g id="u{i}">{}</g>"##, format!(r##"<use href="#u{}"/>"##, i - 1).repeat(10));
    }
    s + r##"</defs><use href="#u39"/></svg>"##
}

#[test]
fn bombs_and_cycles() {
    let full = |i: &Import| i.report.items.iter().any(|i| i.text.contains("завелике"));
    assert!(full(&quick("бомба", bomb(r#"<path d="M0 0h9"/>"#)).unwrap()));
    // без жодної фігури лічильник фігур мовчить, а роботи так само багато
    assert!(full(&quick("порожня бомба", bomb("")).unwrap()));
    let long = format!(r#"<path d="M0 0{}"/>"#, "h1v1".repeat(200_000));
    assert!(full(&quick("важка бомба", bomb(&long)).unwrap()));
    let i = quick("цикл", format!(r##"{HEAD}<g id="a"><path d="M0 0h9"/><use href="#b"/></g><g id="b"><use href="#a"/></g><use id="c" href="#c"/></svg>"##)).unwrap();
    assert!(i.report.items.iter().any(|i| i.text.contains("сама себе")));
    assert!(i.doc.objects.len() < 5);
}

#[test]
fn deep_and_wide() {
    let n = 200_000;
    let i = quick("глибина", format!(r#"{HEAD}{}<path d="M0 0h9"/>{}</svg>"#, "<g>".repeat(n), "</g>".repeat(n))).unwrap();
    assert_eq!((i.report.imported, i.report.skipped), (0, 1));
    // тисячі шарів-кольорів, однакових назв і невідомих елементів
    let mut s = HEAD.to_owned();
    for i in 0..60_000 {
        let _ = write!(s, r##"<path stroke="#{i:06x}" d="M0 0h9"/><x{i}/><g xmlns:i="http://www.inkscape.org/namespaces/inkscape" i:groupmode="layer" i:label="a"/>"##);
    }
    assert_eq!(quick("шари", s + "</svg>").unwrap().doc.layers.len(), 120_000);
}

#[test]
fn entities_are_never_loaded() {
    let doc = |dtd: &str, body: &str| format!("<?xml version=\"1.0\"?><!DOCTYPE svg {dtd}>{HEAD}{body}</svg>");
    let line = r#"<path stroke="red" fill="none" d="M0 0h9"/>"#;
    // звичайний заголовок старих редакторів
    let public = r#"PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd" [<!ENTITY c "red">]"#;
    let i = quick("doctype", doc(public, r#"<path stroke="&c;" fill="none" d="M0 0h9"/>"#)).unwrap();
    assert_eq!(i.doc.layers[0].name, "#ff0000");
    let i = quick("зовнішня", doc(r#"[<!ENTITY x SYSTEM "file:///etc/passwd">]"#, &format!("{line}<text>&x;</text>")));
    assert!(i.is_err() || i.unwrap().report.items.iter().all(|i| !i.text.contains("root")));
    let laughs = r#"[<!ENTITY a "ha"><!ENTITY b "&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;">]"#;
    assert!(quick("сміх", doc(laughs, "<text>&c;</text>")).is_err());
    let big = format!(r#"[<!ENTITY a "{}">]"#, "x".repeat(1 << 20));
    assert!(quick("роздута", doc(&big, &format!("<text>{}</text>", "&a;".repeat(100_000)))).is_err());
}

#[test]
fn nasty_numbers() {
    for v in ["1e308", "-1e308", "1e999", "NaN", "inf", "", "1e-320", "0", "99999999999999999999"] {
        for body in [
            format!(r#"<path d="M0 0L{v} 5A{v} 5 {v} 0 1 9 9C{v} 0 0 {v} 1 1"/>"#),
            format!(r#"<rect width="{v}" height="{v}" rx="{v}"/><circle r="{v}"/><ellipse rx="{v}" ry="5"/><line x2="{v}"/>"#),
            format!(r#"<g transform="scale({v})"><circle r="5"/></g><g transform="matrix({v} 0 0 1 0 {v})"><rect width="5" height="5" rx="1"/></g>"#),
            format!(r#"<svg viewBox="0 0 {v} {v}" width="{v}" height="5"><circle r="5"/></svg><polygon points="{v} {v} 1 1 2 {v}"/>"#),
        ] {
            quick(v, format!("{HEAD}{body}</svg>")).unwrap();
            let _ = quick(v, format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{v}mm" height="{v}mm" viewBox="{v} 0 {v} {v}">{body}</svg>"#));
        }
    }
}

#[test]
fn not_svg() {
    for bytes in [&b""[..], b"hello", b"<svg", b"<html/>", b"<svg/>", &[0xff; 300], b"\xff\xfe<\0", b"\xfe\xff\0", b"\x1f\x8b\x08\0\0", b"0\nSECTION\n"] {
        match read_svg(bytes.to_vec()) {
            Ok(i) => assert!(i.doc.objects.is_empty(), "{bytes:?}"),
            Err(e) => assert!(e.chars().any(|c| ('а'..='я').contains(&c)), "{e}"),
        }
    }
    let wide: Vec<u8> = [0xfeffu16].into_iter().chain(format!(r#"{HEAD}<path d="M0 0h9"/></svg>"#).encode_utf16()).flat_map(u16::to_le_bytes).collect();
    assert_eq!(read_svg(wide).unwrap().doc.objects.len(), 1);
}

#[test]
fn damaged_files_never_crash() {
    std::panic::set_hook(Box::new(|_| {})); // паніки бібліотеки ловить read_svg, у журналі вони зайві
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/svg"));
    let files: Vec<Vec<u8>> = fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "svg")).map(|p| fs::read(p).unwrap()).collect();
    let mut seed = 0x9e3779b97f4a7c15u64;
    let mut random = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as usize
    };
    let nasty: [&[u8]; 12] = [b"NaN", b"1e308", b"-1", b"0", b"99999999999", b"-", b"", b"\xff\xfe", b"<", b"\"", b"A", b"%"];
    let start = Instant::now();
    let mut opened = 0;
    for round in 0..3000 {
        let mut text = files[round % files.len()].clone();
        for _ in 0..1 + random(4) {
            // псуємо переважно числа: зіпсована розмітка — це просто помилка XML
            let digits: Vec<usize> = text.iter().enumerate().filter(|(_, b)| b.is_ascii_digit()).map(|(i, _)| i).collect();
            let i = if round % 7 == 0 { random(text.len()) } else { digits[random(digits.len())] };
            text.splice(i..i + 1, nasty[random(if round % 7 == 0 { 12 } else { 6 })].iter().copied());
        }
        if round % 50 == 0 {
            text.truncate(random(text.len()));
        }
        if let Ok(i) = read_svg(text) {
            opened += 1;
            sane(&i);
            i.doc.objects.iter().for_each(|o| assert!(o.shape.flatten(1.0).iter().all(|p| p.x.is_finite() && p.y.is_finite())));
        }
    }
    assert!(opened > 1500, "відкрито лише {opened}");
    assert!(start.elapsed().as_secs() < 60, "надто довго: {:?}", start.elapsed());
}

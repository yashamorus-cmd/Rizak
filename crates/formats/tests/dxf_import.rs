//! Порівняння з незалежними розрахунками ezdxf (tools/make_fixtures.py).
use rizak_formats::{Level, Units, read_dxf};
use std::{collections::BTreeMap, fs, path::Path};

fn dir() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dxf"))
}

#[test]
fn matches_ezdxf() {
    let expected: serde_json::Value = serde_json::from_slice(&fs::read(dir().join("expected.json")).unwrap()).unwrap();
    let mut errors = vec![];
    for (name, want) in expected.as_object().unwrap() {
        let i = read_dxf(fs::read(dir().join(format!("{name}.dxf"))).unwrap()).unwrap();
        let mut check = |ok: bool, what: String| (!ok).then(|| errors.push(format!("{name}: {what}")));
        let r = &i.report;
        check(r.seen == r.imported + r.skipped, "звіт не сходиться".into());
        check(r.imported as u64 == want["imported"], format!("імпортовано {} замість {}", r.imported, want["imported"]));
        check(r.skipped as u64 == want["skipped"], format!("пропущено {} замість {}: {:?}", r.skipped, want["skipped"], r.items));
        check(r.of(Level::Skipped).map(|i| i.count).sum::<usize>() == r.skipped, "не кожен пропущений об'єкт названо".into());
        check(i.units == Units::from_insunits(want["units"].as_i64().unwrap() as i16), format!("одиниці {:?}", i.units));
        if let Some(b) = want["bounds"].as_array() {
            let got = i.doc.bounds().unwrap();
            for (g, w) in [got.min.x, got.min.y, got.max.x, got.max.y].iter().zip(b) {
                check((g - w.as_f64().unwrap()).abs() < 0.001, format!("габарит {got:?} замість {b:?}"));
            }
        }
        let mut length = BTreeMap::<&str, f64>::new();
        for o in &i.doc.objects {
            *length.entry(&i.doc.layers[o.layer].name).or_default() += o.shape.length();
        }
        let want = want["length"].as_object().unwrap();
        check(length.keys().copied().collect::<Vec<_>>().len() == want.len(), format!("шари {:?} замість {:?}", length.keys(), want.keys().collect::<Vec<_>>()));
        for (layer, w) in want {
            let (g, w) = (length.get(layer.as_str()).copied().unwrap_or(0.0), w.as_f64().unwrap());
            check((g - w).abs() < 0.001, format!("довжина на шарі «{layer}» {g} замість {w}"));
        }
    }
    assert!(errors.is_empty(), "\n{}", errors.join("\n"));
}

#[test]
fn units_are_never_guessed() {
    let open = |n: &str| read_dxf(fs::read(dir().join(n)).unwrap()).unwrap();
    assert!(open("unitless.dxf").doubt().is_some());
    let inch = open("inches.dxf");
    assert!(inch.doubt().is_none());
    let b = inch.into_mm(Units::Inch).0.bounds().unwrap();
    assert!((b.width() - 50.8).abs() < 1e-9);
}

/// Відрізки (шар, код кольору); 256 — колір шару. Шар «Різ» червоний.
fn colored(lines: &[(&str, i32)]) -> Vec<u8> {
    let mut s = String::from("0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n70\n1\n0\nLAYER\n2\nРіз\n70\n0\n62\n1\n6\nCONTINUOUS\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    for (i, (layer, color)) in lines.iter().enumerate() {
        s += &format!("0\nLINE\n8\n{layer}\n62\n{color}\n10\n0\n20\n{i}\n11\n10\n21\n{i}\n");
    }
    (s + "0\nENDSEC\n0\nEOF\n").into_bytes()
}

/// Шар кожного об'єкта: назва й колір.
fn layers_of(bytes: Vec<u8>) -> Vec<(String, [u8; 3])> {
    let i = read_dxf(bytes).unwrap();
    i.doc.objects.iter().map(|o| (i.doc.layers[o.layer].name.clone(), i.doc.layers[o.layer].color)).collect()
}

#[test]
fn colors_become_layers() {
    let got = layers_of(colored(&[("Різ", 250), ("Різ", 30), ("Різ", 114), ("Різ", 30)]));
    let names: Vec<&str> = got.iter().map(|l| l.0.as_str()).collect();
    assert_eq!(names, ["Різ — чорний", "Різ — помаранчевий", "Різ — зелений", "Різ — помаранчевий"]);
    assert_eq!((got[0].1, got[1].1), ([51, 51, 51], [255, 127, 0]));
    // частина об'єктів має колір шару: шар лишається собою
    let got = layers_of(colored(&[("Різ", 256), ("Різ", 30), ("Різ", 1)]));
    assert_eq!(got.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["Різ", "Різ — помаранчевий", "Різ"]);
    // один колір на весь шар: ділити нема чого
    assert_eq!(layers_of(colored(&[("Різ", 114), ("Різ", 114)])), vec![("Різ".to_owned(), [0, 153, 76]); 2]);
    // зайняту назву не беремо, схожі кольори не зливаємо
    let got = layers_of(colored(&[("різ — помаранчевий", 256), ("Різ", 250), ("Різ", 30), ("Різ", 40)]));
    let mut names: Vec<String> = got.iter().map(|l| l.0.to_lowercase()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 4, "{names:?}");
}

#[test]
fn colors_survive_saving() {
    let doc = read_dxf(colored(&[("Різ", 250), ("Різ", 30), ("Різ", 114)])).unwrap().doc;
    let bytes = rizak_formats::Format::Dxf.write(&doc).unwrap().bytes;
    // верстат розрізняє кольори за номером: він має лишитися тим самим
    let text = String::from_utf8_lossy(&bytes).replace('\r', "");
    assert!([250, 30, 114].iter().all(|n| text.contains(&format!("\n 62\n{n:>6}\n"))), "номери кольорів змінилися");
    let again = layers_of(bytes);
    assert_eq!(again.iter().map(|l| l.1).collect::<Vec<_>>(), [[51, 51, 51], [255, 127, 0], [0, 153, 76]]);
}

#[test]
fn many_colors_do_not_make_endless_layers() {
    let lines: Vec<_> = (0..2550).map(|i| ("Різ", i % 255 + 1)).collect();
    let i = read_dxf(colored(&lines)).unwrap();
    assert!(i.doc.objects.len() == 2550 && i.doc.layers.len() < 80, "{}", i.doc.layers.len());
    assert!(i.report.items.iter().any(|n| n.text.contains("забагато")), "{:?}", i.report.items);
}

//! Чужий файл може бути зіпсований як завгодно: чекаємо помилку або звіт, але не падіння й не зависання.
use rizak_formats::read_dxf;
use std::{fs, path::Path, time::Instant};

#[test]
fn damaged_files_never_crash() {
    std::panic::set_hook(Box::new(|_| {})); // паніки бібліотеки ловить read_dxf, у журналі вони зайві
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/dxf"));
    let files = ["all_R2018", "all_R12", "insert_array", "spline_weights"].map(|f| fs::read(dir.join(format!("{f}.dxf"))).unwrap());
    let mut seed = 0x9e3779b97f4a7c15u64;
    let mut random = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as usize
    };
    let nasty: [&[u8]; 8] = [b"NaN", b"1e308", b"-1", b"0", b"99999999999", b"inf", b"", b"\xff\xfe"];
    let start = Instant::now();
    for round in 0..160 {
        let src = &files[round % files.len()];
        let mut lines: Vec<&[u8]> = src.split(|b| *b == b'\n').collect();
        match round % 3 {
            0 => lines.truncate(random(lines.len())),
            _ => {
                // псуємо переважно кінець файла: там об'єкти, а не заголовок
                for _ in 0..1 + random(12) {
                    let i = lines.len() - 1 - random(lines.len() / 3);
                    lines[i] = nasty[random(nasty.len())];
                }
            }
        }
        if let Ok(i) = read_dxf(lines.join(&b'\n')) {
            assert_eq!(i.report.seen, i.report.imported + i.report.skipped);
            assert!(i.doc.objects.iter().all(|o| o.shape.is_finite()));
            i.doc.objects.iter().for_each(|o| assert!(o.shape.flatten(0.1).iter().all(|p| p.x.is_finite() && p.y.is_finite())));
        }
    }
    assert!(start.elapsed().as_secs() < 60, "надто довго: {:?}", start.elapsed());
}

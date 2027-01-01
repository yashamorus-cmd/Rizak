//! Звірка зі справжніми файлами RDWorks (github.com/jnweiger/ruida-laser). Через їхню ліцензію в репозиторії їх немає,
//! тож звичайний `cargo test` ці тести пропускає й чесно показує їх як ignored. Запуск зі зразками:
//! `RIZAK_RD_SAMPLES=<тека> cargo test -p rizak-rd --test samples --test write -- --include-ignored`.
use rizak_core::pt;
use rizak_rd::codec::power_from_percent;
use rizak_rd::*;
use std::path::PathBuf;

/// Без теки зразків тест падає, а не «проходить»: пропущена звірка не має виглядати зробленою.
fn sample(name: &str) -> Vec<u8> {
    let dir = std::env::var_os("RIZAK_RD_SAMPLES").expect("задайте теку зі зразками RDWorks у RIZAK_RD_SAMPLES");
    let path = PathBuf::from(dir).join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn job(name: &str) -> Job {
    let data = sample(name);
    let file = RdFile::parse(&data).unwrap();
    assert_eq!(file.magic(), 0x88);
    assert_eq!(assemble(file.commands(), file.magic()).unwrap(), data, "{name}: байт у байт");
    assert!(compare(&file, &file).same());
    let job = file.job().unwrap();
    // рухи не виходять за межі свого шару більше, ніж на округлення самого RDWorks
    for m in &job.moves {
        let l = job.layer(m.layer).unwrap();
        let (a, b) = (l.min.unwrap(), l.max.unwrap());
        assert!(m.to.x > a.x - 0.01 && m.to.x < b.x + 0.01 && m.to.y > a.y - 0.01 && m.to.y < b.y + 0.01, "{name}: {m:?}");
    }
    assert!(job.layers.iter().all(|l| l.header == l.body && l.mode == Some(0) && l.air == Some(true)));
    job
}

#[test]
#[ignore = "потрібні зразки RDWorks у RIZAK_RD_SAMPLES"]
fn square_and_triangle() {
    let job = job("square_tri_test_rdworks.rd");
    let l = job.layer(0).unwrap();
    assert_eq!((job.layers.len(), l.rgb, l.header.speed), (1, Some([0, 0, 0]), Some(30.0)));
    assert_eq!([l.header.power[0].min, l.header.power[0].max].map(|p| p.unwrap().round()), [40.0, 70.0]);
    let ends: Vec<_> = job.moves_of(0).map(|m| (m.cut, m.to)).collect();
    let square = [(0.0, 0.0), (50.0, 0.0), (50.0, 50.0), (0.0, 50.0), (0.0, 0.0)];
    let triangle = [(12.0, 10.0), (38.0, 25.0), (12.0, 40.0), (12.0, 10.0)];
    // відносні рухи: контур замикається лише тоді, коли AA — це рух по X
    let small = [(16.0, 6.0), (10.0, 6.0), (13.0, 3.0), (16.0, 6.0)];
    let path = |p: &[(f64, f64)]| p.iter().enumerate().map(|(i, p)| (i > 0, pt(p.0, p.1))).collect::<Vec<_>>();
    assert_eq!(ends, [path(&square), path(&triangle), path(&small)].concat());
}

#[test]
#[ignore = "потрібні зразки RDWorks у RIZAK_RD_SAMPLES"]
fn known_percents() {
    let job = job("percent-1-32.rd");
    let readme = String::from_utf8(sample("README.txt")).unwrap();
    let mut seen = 0;
    for line in readme.lines().filter(|l| l.contains("Laser")) {
        let numbers: Vec<usize> = line.split(|c: char| !c.is_ascii_digit()).filter_map(|w| w.parse().ok()).collect();
        let [layer, laser, min, max] = numbers[..] else { panic!("{line}") };
        let l = job.layer(layer as u8 - 1).unwrap();
        let p = l.header.power[laser - 1];
        for (got, want) in [(p.min, min), (p.max, max)] {
            assert_eq!(got.map(f64::round), Some(want as f64), "{line}");
            assert_eq!(got, power_from_percent(want as f64).ok().map(rizak_rd::codec::power_to_percent), "{line}");
            seen += 1;
        }
        let color = [("Black", [0, 0, 0]), ("Blue", [0, 0, 255]), ("Red", [255, 0, 0]), ("Green", [0, 255, 0])];
        assert_eq!(l.rgb, color.iter().find(|c| line.starts_with(c.0)).map(|c| c.1), "{line}");
    }
    assert_eq!((seen, job.layers.len()), (32, 4));
}

#[test]
#[ignore = "потрібні зразки RDWorks у RIZAK_RD_SAMPLES"]
fn curves() {
    let job = job("Hart.rd");
    assert_eq!((job.layers.len(), job.moves.len()), (1, 26_282));
    let cut = |cut| job.moves.iter().filter(|m| m.cut == cut).count();
    assert_eq!((cut(false), cut(true)), (160, 26_122));
}

/// Число в DA 01 06 20 — |dx| + |dy| усього різу, цілі мм. Це правило виведене зі зразків, тож тут і доведення.
#[test]
#[ignore = "потрібні зразки RDWorks у RIZAK_RD_SAMPLES"]
fn total_in_the_tail() {
    for (name, want) in [("square_tri_test_rdworks.rd", 330), ("percent-1-32.rd", 4914), ("Hart.rd", 25_186)] {
        let data = sample(name);
        let file = RdFile::parse(&data).unwrap();
        let um = |v: f64| (v * 1000.0).round() as i64;
        let moves = file.job().unwrap().moves;
        let cut = moves.windows(2).filter(|w| w[1].cut).map(|w| um((w[1].to.x - w[0].to.x).abs()) + um((w[1].to.y - w[0].to.y).abs()));
        assert_eq!(cut.sum::<i64>() / 1000, want, "{name}");
        let number = rizak_rd::codec::encode_i35(want).unwrap();
        let tail = [&[0xDA, 0x01, 0x06, 0x20][..], &number, &number].concat();
        assert!(file.commands().any(|c| c == Command::Raw(&tail)), "{name}");
    }
}

/// Попри розширення .rd це текстова нотатка про встановлення RDWorks, тож правильна відповідь — помилка.
#[test]
#[ignore = "потрібні зразки RDWorks у RIZAK_RD_SAMPLES"]
fn text_with_rd_extension_is_refused() {
    let data = sample("rdworks-wine.rd");
    assert!(data.is_ascii());
    assert!(RdFile::parse(&data).is_err());
}

#[test]
#[ignore = "потрібні зразки RDWorks у RIZAK_RD_SAMPLES"]
fn two_real_files_differ() {
    let (a, b) = (sample("square_tri_test_rdworks.rd"), sample("percent-1-32.rd"));
    let [a, b] = [a, b].map(|d| RdFile::parse(&d).unwrap());
    let c = compare(&a, &b);
    println!("{c}");
    assert!(!c.same());
    let text = c.to_string();
    assert!(text.contains("Шар 0: швидкість 30 мм/с") && text.contains("Шар 0: швидкість 100 мм/с"));
}

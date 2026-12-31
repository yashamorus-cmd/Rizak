use rizak_core::pt;
use rizak_rd::codec::*;
use rizak_rd::*;

/// Малий файл: квадрат 10×10, один шар 30 мм/с, 40/70 %, обдув; рухи всіх видів.
fn sample() -> Vec<Command<'static>> {
    let to = |cut, x, y| Command::Motion { cut, step: Step::To { x, y } };
    let corner = |code, v| Command::LayerCorner { code, layer: 0, x: v, y: v };
    vec![
        Command::Origin(0x12),
        Command::Raw(&[0xF0]),
        Command::Raw(&[0xF1, 0x02, 0x00]),
        Command::LayerSpeed { layer: 0, um_s: 30_000 },
        Command::LayerPower { layer: 0, laser: 0, max: false, raw: 6553 },
        Command::LayerPower { layer: 0, laser: 0, max: true, raw: 11468 },
        Command::LayerColor { layer: 0, bgr: 0xFF },
        Command::LayerMode { layer: 0, mode: 0 },
        corner(0x52, 0),
        corner(0x53, 10_000),
        Command::LastLayer(0),
        Command::Array { code: [0xF2, 0x05], columns: 1, rows: 1, x: 10_000, y: -10_000 },
        Command::BeginLayer(0),
        Command::Flag(0x13),
        Command::Speed(30_000),
        Command::Power { laser: 0, max: true, raw: 11468 },
        to(false, 0, 0),
        to(true, 10_000, 0),
        Command::Motion { cut: true, step: Step::ByY(8191) },
        Command::Motion { cut: true, step: Step::By { dx: -8192, dy: 1809 } },
        Command::Motion { cut: true, step: Step::ByX(-1808) },
        to(true, 0, 0),
        Command::End,
    ]
}

fn bytes(magic: u8) -> Vec<u8> {
    assemble(sample(), magic).unwrap()
}

fn scrambled(plain: &[u8]) -> Vec<u8> {
    plain.iter().map(|b| scramble(*b, DEFAULT_MAGIC)).collect()
}

/// Псевдовипадкові байти без зовнішніх залежностей.
fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 32) as u8
    };
    (0..len).map(|_| next()).collect()
}

#[test]
fn scrambling_is_reversible_for_every_magic() {
    for magic in 0..=255 {
        assert!((0..=255).all(|b| unscramble(scramble(b, magic), magic) == b));
    }
    // за формулою RDWorks нуль стає 0x89, а перші байти D8 12 — D2 9B
    assert_eq!([0x00, 0xD8, 0x12].map(|b| scramble(b, DEFAULT_MAGIC)), [0x89, 0xD2, 0x9B]);
}

#[test]
fn numbers_round_trip_and_refuse_overflow() {
    for v in [0, 1, -1, 50_000, -50_000, (1 << 34) - 1, -(1 << 34)] {
        assert_eq!(decode_i35(encode_i35(v).unwrap()), v);
    }
    assert_eq!(encode_i35(50_000).unwrap(), [0, 0, 0x03, 0x06, 0x50]);
    assert_eq!(encode_i35(-50_000).unwrap(), [0x7F, 0x7F, 0x7C, 0x79, 0x30]);
    assert!(encode_i35(1 << 34).is_err() && encode_i35(-(1 << 34) - 1).is_err());
    assert!((-8192..8192).all(|v| decode_i14(encode_i14(v).unwrap()) == v));
    assert!(encode_i14(8192).is_err() && encode_i14(-8193).is_err());
    assert_eq!(decode_u14(encode_u14(POWER_MAX).unwrap()), POWER_MAX);
    assert!(encode_u14(POWER_MAX + 1).is_err());
}

#[test]
fn units() {
    let raw = [(0.0, 0), (1.0, 163), (40.0, 6553), (70.0, 11468), (100.0, 16383)];
    assert!(raw.iter().all(|(p, v)| power_from_percent(*p) == Ok(*v)));
    assert!([-0.1, 100.1, f64::NAN, f64::INFINITY].iter().all(|p| power_from_percent(*p).is_err()));
    assert_eq!(speed_from_mm(30.0), Ok(30_000));
    assert!([0.0, -1.0, 0.0001, f64::NAN, f64::INFINITY].iter().all(|v| speed_from_mm(*v).is_err()));
    assert_eq!(um_from_mm(-12.3456), Ok(-12_346));
    assert!([f64::NAN, f64::INFINITY, 1e9, -1e9].iter().all(|v| um_from_mm(*v).is_err()));
}

#[test]
fn reads_layers_and_moves() {
    let data = bytes(DEFAULT_MAGIC);
    let job = RdFile::parse(&data).unwrap().job().unwrap();
    assert_eq!(job.layers.len(), 1);
    let l = job.layer(0).unwrap();
    assert_eq!((l.rgb, l.mode, l.air), (Some([255, 0, 0]), Some(0), Some(true)));
    assert_eq!((l.min, l.max), (Some(pt(0.0, 0.0)), Some(pt(10.0, 10.0))));
    assert_eq!((l.header.speed, l.body.speed), (Some(30.0), Some(30.0)));
    assert_eq!(l.header.power[0].min.map(f64::round), Some(40.0));
    assert_eq!(l.body.power[0], Power { min: None, max: l.header.power[0].max });
    let ends: Vec<_> = job.moves_of(0).map(|m| (m.cut, m.to)).collect();
    let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 8.191), (1.808, 10.0), (0.0, 10.0), (0.0, 0.0)];
    assert_eq!(ends, square.iter().enumerate().map(|(i, p)| (i > 0, pt(p.0, p.1))).collect::<Vec<_>>());
}

#[test]
fn round_trip_and_magic() {
    for magic in 0..=255 {
        let data = bytes(magic);
        let file = RdFile::parse(&data).unwrap();
        assert_eq!((file.magic(), detect_magic(&data)), (magic, Some(magic)));
        assert_eq!(file.commands().collect::<Vec<_>>(), sample());
        assert_eq!(assemble(file.commands(), magic).unwrap(), data);
    }
    assert!(RdFile::parse_with(&bytes(0x11), DEFAULT_MAGIC).is_err());
}

#[test]
fn refuses_to_write_bad_commands() {
    let far = Command::Motion { cut: true, step: Step::ByX(9000) };
    let bad = [
        far,
        Command::BeginLayer(0x80),
        Command::Raw(&[]),
        Command::Raw(&[0x12]),
        Command::Raw(&[0xE7, 0xE7]),
        Command::Power { laser: 4, max: true, raw: 0 },
        Command::Speed(1 << 40),
    ];
    for c in bad {
        let mut out = vec![0xD7];
        assert!(c.encode(&mut out).is_err(), "{c:?}");
        assert_eq!(out, [0xD7]);
    }
}

#[test]
fn damaged_files_are_errors() {
    let data = bytes(DEFAULT_MAGIC);
    for n in 0..data.len() {
        assert!(RdFile::parse(&data[..n]).is_err(), "обрізано до {n}");
        assert!(RdFile::parse_with(&data[..n], DEFAULT_MAGIC).is_err(), "обрізано до {n}");
    }
    assert!(RdFile::parse(&[data.clone(), data.clone()].concat()).is_err());
    assert!(RdFile::parse(&vec![0; (64 << 20) + 1]).is_err());
    assert!(RdFile::parse("звичайний текст, не файл станка".as_bytes()).is_err());
    // загублений байт координати: файл читається, а робота — ні
    let short = scrambled(&[0xD8, 0x12, 0xCA, 0x02, 0, 0x88, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xD7]);
    assert!(RdFile::parse(&short).unwrap().job().unwrap_err().contains("довжину"));
    // рух до вибору шару і відносний рух без початку
    let no_layer = scrambled(&[0xD8, 0x12, 0x88, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xD7]);
    assert!(RdFile::parse(&no_layer).unwrap().job().is_err());
    let no_start = scrambled(&[0xD8, 0x12, 0xCA, 0x02, 0, 0xAA, 0, 1, 0xD7]);
    assert!(RdFile::parse(&no_start).unwrap().job().is_err());
}

#[test]
fn noise_never_panics() {
    for seed in 0..3000 {
        let mut data = noise(seed, 1 + seed as usize % 700);
        assert_eq!(detect_magic(&data), None);
        // з правильними краями випадкова середина теж не має зійти за справжній файл
        data.splice(..0, scrambled(&[0xD8, 0x12]));
        data.push(scramble(0xD7, DEFAULT_MAGIC));
        if data.len() > 40 {
            assert_eq!(detect_magic(&data), None);
        }
        // справжній файл з одним зіпсованим байтом: результат будь-який, але без паніки
        let mut hurt = bytes(DEFAULT_MAGIC);
        let at = seed as usize % hurt.len();
        hurt[at] = data[data.len() / 2];
        if let Ok(f) = RdFile::parse(&hurt) {
            let _ = f.job();
            assert_eq!(assemble(f.commands(), f.magic()).unwrap(), hurt);
        }
    }
}

#[test]
fn comparison_lists_each_difference_once() {
    let first = RdFile::parse(&bytes(DEFAULT_MAGIC)).unwrap();
    assert!(compare(&first, &first).same());
    let mut other = sample();
    other[3] = Command::LayerSpeed { layer: 0, um_s: 40_000 };
    other.remove(13);
    other.insert(18, Command::Motion { cut: true, step: Step::ByY(5) });
    other.insert(1, Command::Raw(&[0xE6, 0x01]));
    let second = RdFile::parse(&assemble(other, DEFAULT_MAGIC).unwrap()).unwrap();
    let c = compare(&first, &second);
    let text = c.to_string();
    assert_eq!(c.differences.len(), 4, "{text}");
    assert!(text.contains("Шар 0: швидкість 30 мм/с") && text.contains("Шар 0: швидкість 40 мм/с"), "{text}");
    assert!(text.contains("лише в першому: Обдув увімкнено [CA 01 13]"), "{text}");
    assert!(text.contains("лише в другому: Невідома команда [E6 01]"), "{text}");
    assert!(text.contains("лише в другому: Різ на 0.005 мм по Y"), "{text}");
}

#[test]
fn comparison_is_limited_and_sees_magic() {
    let long = |v| {
        let moves = (0..5000).map(move |i| Command::Motion { cut: true, step: Step::By { dx: i, dy: v } });
        let all = [Command::Origin(0x12)].into_iter().chain(moves).chain([Command::End]);
        RdFile::parse(&assemble(all, DEFAULT_MAGIC).unwrap()).unwrap()
    };
    let (a, b) = (long(1), long(2));
    let c = compare(&a, &b);
    assert!(c.more && c.differences.len() == 200);
    let [x, y] = [0x88, 0x11].map(|m| RdFile::parse(&bytes(m)).unwrap());
    assert!(!compare(&x, &y).same() && compare(&x, &y).differences.is_empty());
}

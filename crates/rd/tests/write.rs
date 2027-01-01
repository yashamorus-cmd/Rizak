use rizak_core::{Bounds, LaserMode, Pt, Stage, Task, pt};
use rizak_rd::*;
use std::time::Instant;

const MODE: LaserMode = LaserMode { power: 70.0, min_power: 40.0, speed: 30.0, passes: 1, air: Some(true) };

fn stage(strokes: Vec<Vec<Pt>>) -> Stage {
    Stage { layers: vec![0], mode: Some(MODE), strokes }
}

/// Старт — ліворуч угорі, як у типових Options.
fn task(stages: Vec<Stage>) -> Task {
    let bounds = Bounds::of(stages.iter().flat_map(|s| s.strokes.iter().flatten().copied())).unwrap();
    Task { origin: pt(bounds.min.x, bounds.max.y), stages, bounds, early: 0, doubled: 0, dots: 0, tight: 0 }
}

/// Креслення зі square_tri: точки файла, перевернуті в Y угору.
fn square_tri() -> Task {
    let path = |p: &[(f64, f64)]| p.iter().map(|p| pt(p.0, 50.0 - p.1)).collect();
    task(vec![stage(vec![
        path(&[(0.0, 0.0), (50.0, 0.0), (50.0, 50.0), (0.0, 50.0), (0.0, 0.0)]),
        path(&[(12.0, 10.0), (38.0, 25.0), (12.0, 40.0), (12.0, 10.0)]),
        path(&[(16.0, 6.0), (10.0, 6.0), (13.0, 3.0), (16.0, 6.0)]),
    ])])
}

fn read(task: &Task) -> (RdFile, Job) {
    let data = write(task, &vec![[0, 0, 0]; task.stages.len()], &Options::default()).unwrap();
    let file = RdFile::parse(&data).unwrap();
    let job = file.job().unwrap();
    (file, job)
}

fn refusal(task: &Task) -> String {
    write(task, &vec![[0, 0, 0]; task.stages.len()], &Options::default()).unwrap_err()
}

fn with(f: impl Fn(&mut LaserMode)) -> Task {
    let mut t = square_tri();
    f(t.stages[0].mode.as_mut().unwrap());
    t
}

#[test]
fn reads_back_as_written() {
    let mut t = square_tri();
    let other = LaserMode { power: 20.0, min_power: 10.0, speed: 250.5, passes: 1, air: Some(false) };
    t.stages.push(Stage { layers: vec![1], mode: Some(other), strokes: vec![vec![pt(5.0, 5.0), pt(9.0, 5.0)]] });
    let data = write(&t, &[[1, 2, 3], [255, 0, 128]], &Options { magic: 0x11, ..Options::default() }).unwrap();
    let file = RdFile::parse(&data).unwrap();
    assert_eq!(file.magic(), 0x11);
    let job = file.job().unwrap();
    let l = job.layer(1).unwrap();
    assert_eq!((job.layers.len(), l.rgb, l.air, l.header.speed), (2, Some([255, 0, 128]), Some(false), Some(250.5)));
    assert_eq!((l.min, l.max), (Some(pt(5.0, 45.0)), Some(pt(9.0, 45.0))));
    assert!(job.layers.iter().all(|l| l.header == l.body));
    assert_eq!(l.header.power[0].max.map(f64::round), Some(20.0));
    let strokes = t.stages.iter().enumerate().flat_map(|(n, s)| s.strokes.iter().map(move |p| (n as u8, p)));
    let want: Vec<Move> = strokes.flat_map(|(layer, s)| s.iter().enumerate().map(move |(i, p)| Move { layer, cut: i > 0, to: pt(p.x, 50.0 - p.y) })).collect();
    assert_eq!(job.moves, want);
}

#[test]
fn passes_repeat_the_moves() {
    let (_, once) = read(&square_tri());
    let (_, thrice) = read(&with(|m| m.passes = 3));
    assert_eq!(thrice.moves, [once.moves.clone(), once.moves.clone(), once.moves].concat());
}

#[test]
fn axes() {
    let line = vec![vec![pt(10.0, 20.0), pt(13.0, 27.0)]];
    for (flip_x, flip_y, origin, first) in [
        (false, true, pt(10.0, 27.0), pt(0.0, 7.0)),
        (false, false, pt(10.0, 20.0), pt(0.0, 0.0)),
        (true, true, pt(13.0, 27.0), pt(3.0, 7.0)),
        (true, false, pt(13.0, 20.0), pt(3.0, 0.0)),
    ] {
        let t = Task { origin, ..task(vec![stage(line.clone())]) };
        let o = Options { flip_x, flip_y, ..Options::default() };
        let job = RdFile::parse(&write(&t, &[[0; 3]], &o).unwrap()).unwrap().job().unwrap();
        assert_eq!(job.moves[0].to, first);
        // старт у центрі
        let middle = Task { origin: pt(11.5, 23.5), ..t };
        assert!(write(&middle, &[[0; 3]], &o).unwrap_err().contains("Поки що старт"));
    }
}

#[test]
fn long_negative_and_tiny_steps() {
    let xs = [0.0, 8.191, 16.383, 8.192, 0.0, 0.0003, 100.0, 1500.0, 0.0];
    let (file, job) = read(&task(vec![stage(vec![xs.iter().map(|x| pt(*x, 0.0)).collect()])]));
    let steps: Vec<Step> = file.commands().filter_map(|c| if let Command::Motion { step, .. } = c { Some(step) } else { None }).collect();
    let to = |x| Step::To { x, y: 0 };
    let want = [to(0), Step::ByX(8191), to(16383), Step::ByX(-8191), to(0), to(100_000), to(1_500_000), to(0)];
    assert_eq!(steps, want);
    assert_eq!(job.moves.last().unwrap().to, pt(0.0, 0.0));
}

#[test]
fn rounding_does_not_accumulate() {
    let step = 0.0014;
    let points = (0..=100_000).map(|i| pt(f64::from(i) * step, 0.0)).collect();
    let (_, job) = read(&task(vec![stage(vec![points])]));
    assert_eq!(job.moves.last().unwrap().to, pt(140.0, 0.0));
}

#[test]
fn refusals() {
    let mut none = square_tri();
    none.stages[0].mode = None;
    assert_eq!(refusal(&none), "Етап 1: не вписано режим");
    assert_eq!(refusal(&with(|m| m.air = None)), "Етап 1: вкажіть обдув");
    let wrong: [fn(&mut LaserMode); 8] = [
        |m| m.power = 100.5,
        |m| m.power = f64::NAN,
        |m| m.min_power = -1.0,
        |m| m.min_power = 80.0,
        |m| m.speed = 0.0,
        |m| m.speed = f64::INFINITY,
        |m| m.passes = 0,
        |m| m.passes = u32::MAX,
    ];
    wrong.iter().for_each(|f| assert!(!refusal(&with(f)).is_empty()));
    let corner = Task { origin: pt(0.0, 0.0), ..square_tri() };
    assert_eq!(refusal(&corner), "Поки що старт — лише «ліворуч угорі»");
    for bad in [f64::NAN, 2e7] {
        refusal(&task(vec![stage(vec![vec![pt(0.0, 0.0), pt(bad, 0.0)]])]));
    }
    refusal(&Task { stages: vec![], ..square_tri() });
    refusal(&Task { stages: vec![stage(vec![])], ..square_tri() });
    assert!(write(&square_tri(), &[], &Options::default()).is_err());
}

#[test]
fn many_layers() {
    let line = |i: usize| stage(vec![vec![pt(0.0, i as f64), pt(5.0, i as f64)]]);
    let (_, job) = read(&task((0..128).map(line).collect()));
    assert_eq!((job.layers.len(), job.moves_of(127).count()), (128, 2));
    refusal(&task((0..129).map(line).collect()));
}

#[test]
fn many_lines() {
    let lines = (0..150_000).map(|i| (f64::from(i % 1000), f64::from(i / 1000))).map(|(x, y)| vec![pt(x, y), pt(x + 0.7, y + 0.3)]).collect();
    let t = task(vec![stage(lines)]);
    let start = Instant::now();
    let data = write(&t, &[[0; 3]], &Options::default()).unwrap();
    println!("запис 150 000 ліній: {:?}, {} байтів", start.elapsed(), data.len());
    assert_eq!(RdFile::parse(&data).unwrap().job().unwrap().moves.len(), 300_000);
}

/// Наш файл проти справжнього: різниця лише в потужності лазерів 2–4 (у зразку там 71–76 %, у нас — як у першого).
#[test]
fn matches_rdworks() {
    let Some(dir) = std::env::var_os("RIZAK_RD_SAMPLES") else {
        let _ = std::io::Write::write_all(&mut std::io::stderr(), "пропущено: звірка запису — не задано RIZAK_RD_SAMPLES\n".as_bytes());
        return;
    };
    let real = std::fs::read(std::path::Path::new(&dir).join("square_tri_test_rdworks.rd")).unwrap();
    let (real, (ours, _)) = (RdFile::parse(&real).unwrap(), read(&square_tri()));
    let c = compare(&real, &ours);
    println!("{c}");
    let other_laser = |b: &[u8]| matches!(Command::decode(b), Command::LayerPower { laser: 1.., .. } | Command::Power { laser: 1.., .. });
    assert!(c.differences.iter().all(|d| d.first.is_some_and(|b| other_laser(b.1)) && d.second.is_some_and(|b| other_laser(b.1))));
    assert_eq!((c.differences.len(), c.more), (12, false));
}
